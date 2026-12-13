// SPDX-License-Identifier: MIT
//! Parser experiments: the per-block parse and entropy loop with parser
//! settings from the environment, reporting exact sizes.
//!
//! Usage: `cargo run --release -p krapfli-opt --example parse_rounds FILES...`
//!
//! Environment: `PR_EFFORT` (effort level for the defaults and the entropy
//! stage, default 1), `PR_ROUNDS` (parse and entropy rounds, default from
//! the effort), `PR_STARTS`, `PR_LABELS`, `PR_ITERS`, `PR_CAP` (parser
//! overrides), and `PR_FULL=1` to run the whole [`optimize_stream`] instead.
//! The seed is the stock command line stream (covering window, size hint).
//! Every result is serialized and decoded back before its size is reported.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "an experiment tool for local runs, not library code; it builds buffers and sorts results directly"
)]

use krapfli::ir::{CompressedMetaBlock, DistSymbol, MetaBlock, Stream};
use krapfli::{Limits, MetaBlockEnv, SerializeOptions, meta_block_cost};
use krapfli_lz::Config;
use krapfli_opt::Effort;
use krapfli_opt::dict::DictIndex;
use krapfli_opt::entropy::{exact_bits, optimize_entropy};
use krapfli_opt::parse::{
    CostMode, MatchSource, ParseConfig, SourcedInputs, build_match_table, end_cache,
    meta_block_len, predict, rebase_start_cache, reparse_sourced,
};
use std::error::Error;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

type Res<T> = Result<T, Box<dyn Error>>;

/// Microseconds spent building tables, parsing, and in the entropy stage.
static TIMES: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

fn add_secs(slot: &AtomicU64, since: Instant) {
    let us = u64::try_from(since.elapsed().as_micros()).unwrap_or(u64::MAX);
    slot.fetch_add(us, Ordering::Relaxed);
}

fn env_num(name: &str) -> Option<u32> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

fn covering_lgwin(len: usize) -> u8 {
    (10u8..=24)
        .find(|&w| (1usize << w).saturating_sub(16) >= len)
        .unwrap_or(24)
}

struct Setup {
    effort: Effort,
    cfg: ParseConfig,
    rounds: u32,
}

fn setup() -> Setup {
    let level = env_num("PR_EFFORT").unwrap_or(1);
    let effort = Effort { level, seed: 0 };
    let mut cfg = ParseConfig::from_effort(&effort);
    let to_usize = |v: u32| usize::try_from(v).unwrap_or(1);
    if let Some(v) = env_num("PR_STARTS") {
        cfg.starts = to_usize(v);
    }
    if let Some(v) = env_num("PR_LABELS") {
        cfg.labels = to_usize(v);
    }
    if let Some(v) = env_num("PR_ITERS") {
        cfg.iterations = v;
    }
    if let Some(v) = env_num("PR_CAP") {
        cfg.length_cap = v;
    }
    if let Some(v) = env_num("PR_SEGMENT") {
        cfg.segment = to_usize(v);
    }
    if let Some(v) = env_num("PR_PEN") {
        cfg.missing_penalty = f64::from(v) / 10.0;
    }
    if let Some(v) = env_num("PR_MODE") {
        cfg.cost_mode = match v {
            1 => CostMode::ShannonFloor,
            2 => CostMode::CodeLengths,
            _ => CostMode::Shannon,
        };
    }
    let default_rounds = match level {
        0..=1 => 1,
        2..=10 => 2,
        11..=100 => 4,
        _ => 8,
    };
    let rounds = env_num("PR_ROUNDS").unwrap_or(default_rounds);
    Setup {
        effort,
        cfg,
        rounds,
    }
}

/// Runs the per-block loop; returns the stream and the summed exact bits
/// after each round.
fn blocks(seed: &Stream, data: &[u8], s: &Setup) -> Res<(Stream, Vec<u64>)> {
    let (_, traces) = krapfli::interpret::execute(seed, &Limits::unlimited())?;
    let mut out = seed.clone();
    let mut per_round = vec![0u64; usize::try_from(s.rounds)?.saturating_add(1)];
    let mut cache = krapfli::distance::DistanceCache::default().0;
    let dict = DictIndex::shared()?;
    let window_bits = out.window_bits;
    for (block, t) in out.meta_blocks.iter_mut().zip(&traces) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data,
            start: t.start,
            window_bits,
        };
        rebase_start_cache(mb, &env, cache)?;
        let len = meta_block_len(mb, &env)?;
        let t0 = Instant::now();
        let finder = std::env::var("PR_FINDER").is_ok();
        let table = build_match_table(&env, if finder { 0 } else { len }, Config::practical())?;
        add_secs(&TIMES[0], t0);
        if std::env::var("PR_TABLE").is_ok() {
            println!(
                "  block {len}: {} matches, {} heap bytes",
                table.total_matches(),
                table.heap_bytes()
            );
        }
        let inputs = SourcedInputs {
            start_cache: cache,
            matches: if finder {
                MatchSource::Finder(Config::practical())
            } else {
                MatchSource::Table(&table)
            },
            dict: Some(dict),
        };
        for (r, slot) in per_round.iter_mut().enumerate() {
            if r > 0 {
                round(mb, &env, s, (&inputs, r == 1))?;
            }
            *slot = slot.saturating_add(exact_bits(mb, &env)?);
        }
        cache = end_cache(mb, &env, cache)?;
    }
    Ok((out, per_round))
}

/// One reparse and entropy round; `first` records the prediction if asked.
fn round(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    s: &Setup,
    (inputs, first): (&SourcedInputs<'_>, bool),
) -> Res<()> {
    let source = mb.clone();
    let t1 = Instant::now();
    reparse_sourced(mb, env, &s.cfg, inputs)?;
    add_secs(&TIMES[1], t1);
    if first && std::env::var("PR_PREDICT").is_ok_and(|v| v == "1") {
        record_prediction(&source, mb, env, &s.cfg)?;
    }
    let t2 = Instant::now();
    if std::env::var("PR_NOENT").is_err() {
        optimize_entropy(mb, env, &s.effort)?;
    }
    add_secs(&TIMES[2], t2);
    Ok(())
}

/// Command counts: literals, commands, implicit, code 0, codes 1..=15, explicit.
fn composition(stream: &Stream) -> [usize; 6] {
    let mut c = [0usize; 6];
    for b in &stream.meta_blocks {
        let MetaBlock::Compressed(mb) = b else {
            continue;
        };
        c[0] = c[0].saturating_add(mb.literals.len());
        for cmd in &mb.commands {
            c[1] = c[1].saturating_add(1);
            let k = match cmd.dist_symbol {
                _ if cmd.copy_len == 0 => continue,
                DistSymbol::Implicit => 2,
                DistSymbol::Cache(0) => 3,
                DistSymbol::Cache(_) => 4,
                DistSymbol::Explicit => 5,
            };
            if let Some(x) = c.get_mut(k) {
                *x = x.saturating_add(1);
            }
        }
    }
    c
}

/// Predicted (source model) and exact bits: [self, new] x [lit, cmd, dist].
static PRED: [[AtomicU64; 6]; 2] = [
    [const { AtomicU64::new(0) }; 6],
    [const { AtomicU64::new(0) }; 6],
];

fn add_bits(slot: &AtomicU64, bits: f64) {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::as_conversions
    )]
    let b = bits.max(0.0).round() as u64;
    slot.fetch_add(b, Ordering::Relaxed);
}

fn record_prediction(
    source: &CompressedMetaBlock,
    new: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    cfg: &ParseConfig,
) -> Res<()> {
    let opts = SerializeOptions {
        keep_codes: false,
        ..SerializeOptions::default()
    };
    for (row, mb) in PRED.iter().zip([source, new]) {
        let p = predict(source, mb, env, cfg)?;
        let c = meta_block_cost(mb, env, &opts)?;
        let exact = [
            c.literals,
            c.commands.saturating_add(c.command_extra),
            c.distances.saturating_add(c.distance_extra),
        ];
        for (k, v) in [p.literals, p.commands, p.distances]
            .into_iter()
            .enumerate()
        {
            if let Some(slot) = row.get(k) {
                add_bits(slot, v);
            }
        }
        for (k, v) in exact.into_iter().enumerate() {
            if let Some(slot) = row.get(k.saturating_add(3)) {
                slot.fetch_add(v, Ordering::Relaxed);
            }
        }
    }
    Ok(())
}

fn print_prediction() {
    let names = ["source", "new"];
    for (row, name) in PRED.iter().zip(names) {
        let v = row
            .each_ref()
            .map(|x| x.swap(0, Ordering::Relaxed).div_ceil(8));
        println!(
            "  {name:<6} predicted lit {:>8} cmd {:>8} dist {:>8} | exact lit {:>8} cmd {:>8} dist {:>8}",
            v[0], v[1], v[2], v[3], v[4], v[5]
        );
    }
}

fn checked_len(stream: &Stream, data: &[u8]) -> Res<usize> {
    let bytes = krapfli::serialize(stream)?;
    if krapfli::decode(&bytes, &Limits::unlimited())? != data {
        return Err("decoded output differs".into());
    }
    Ok(bytes.len())
}

#[allow(clippy::cast_precision_loss, clippy::as_conversions)]
fn pct(new: usize, reference: usize) -> f64 {
    100.0 * (new as f64 - reference as f64) / (reference as f64).max(1.0)
}

fn run_file(path: &str, s: &Setup) -> Res<()> {
    let data = std::fs::read(path)?;
    let params = krapfli_cref::Params {
        lgwin: covering_lgwin(data.len()),
        size_hint: Some(u64::try_from(data.len())?),
        ..krapfli_cref::Params::default()
    };
    let reference = krapfli_cref::compress(&data, &params)?;
    let seed = krapfli::parse(&reference, &Limits::unlimited())?;
    if std::env::var("PR_ONLYSEED").is_ok() {
        println!("seed only: {} bytes", reference.len());
        return Ok(());
    }
    let t = Instant::now();
    let (out, rounds) = if std::env::var("PR_FULL").is_ok_and(|v| v == "1") {
        (
            krapfli_opt::optimize_stream(&seed, &data, &s.effort)?,
            Vec::new(),
        )
    } else {
        blocks(&seed, &data, s)?
    };
    let secs = t.elapsed().as_secs_f64();
    let size = checked_len(&out, &data)?;
    if std::env::var("PR_HASH").is_ok() {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        krapfli::serialize(&out)?.hash(&mut h);
        println!("hash {:016x}", h.finish());
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let rounds: Vec<String> = rounds.iter().map(|b| b.div_ceil(8).to_string()).collect();
    let ms = TIMES
        .each_ref()
        .map(|t| t.swap(0, Ordering::Relaxed).div_ceil(1000));
    println!(
        "{name:<32} q11 {:>8} out {size:>8} ({:+.3}%) {secs:>6.2}s (tbl {} parse {} ent {} ms) rounds {}",
        reference.len(),
        pct(size, reference.len()),
        ms[0],
        ms[1],
        ms[2],
        rounds.join(" ")
    );
    if std::env::var("PR_PREDICT").is_ok_and(|v| v == "1") {
        print_prediction();
    }
    if std::env::var("PR_STATS").is_ok_and(|v| v == "1") {
        println!(
            "  seed {:?}\n  out  {:?}",
            composition(&seed),
            composition(&out)
        );
    }
    Ok(())
}

fn main() {
    let s = setup();
    for path in std::env::args().skip(1) {
        if let Err(e) = run_file(&path, &s) {
            println!("{path}: error {e}");
        }
    }
}
