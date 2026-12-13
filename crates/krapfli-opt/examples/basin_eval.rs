// SPDX-License-Identifier: MIT
//! Escapes from the (model, parse) fixed point by structurally different
//! first parses: a minimum copy length for explicit matches.
//!
//! Usage: `cargo run --release -p krapfli-opt --example basin_eval INPUT START.br OUT.br`
//!
//! For every compressed meta-block of `START.br` (for example the effort 10
//! result), each variant re-parses once with explicit matches shorter than
//! its minimum length removed from the match table (short distance codes and
//! dictionary references stay), runs the level-10 entropy stage, then does
//! `RE_ROUNDS` (default 3) ordinary level-10 parse and entropy rounds with
//! all matches. The best of the start and every variant is kept per block.
//! Prints the exact bits of the start and of each variant summed over the
//! blocks, and writes the stream of the per-block best to `OUT.br` after
//! checking that it decodes to the input.
#![allow(
    clippy::print_stdout,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::disallowed_types,
    clippy::excessive_nesting,
    clippy::print_stderr,
    reason = "a command-line measurement tool"
)]

use krapfli::ir::{CompressedMetaBlock, MetaBlock};
use krapfli::{Limits, MetaBlockEnv, SerializeOptions};
use krapfli_lz::{Config, MatchTable};
use krapfli_opt::Effort;
use krapfli_opt::dict::DictIndex;
use krapfli_opt::entropy::{exact_bits, optimize_entropy};
use krapfli_opt::parse::{
    MatchSource, ParseConfig, SourcedInputs, build_match_table, end_cache, meta_block_len,
    rebase_start_cache, reparse_sourced,
};
use std::error::Error;

type Res<T> = Result<T, Box<dyn Error>>;

const MIN_LENS: [u32; 6] = [4, 6, 8, 12, 16, 32];

fn rounds() -> u32 {
    std::env::var("RE_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3)
}

/// One variant from `start`: the restricted first parse, then full rounds.
fn variant(
    start: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    cache: [u32; 4],
    first: &MatchTable,
    full: &MatchTable,
) -> Res<(u64, CompressedMetaBlock)> {
    let effort = Effort { level: 10, seed: 0 };
    let base = ParseConfig::from_effort(&effort);
    let dict = DictIndex::shared()?;
    let mut mb = start.clone();
    let forced = ParseConfig {
        perturb: Some((0, 0.0)),
        ..base
    };
    let inputs = |t| SourcedInputs {
        start_cache: cache,
        matches: MatchSource::Table(t),
        dict: Some(dict),
    };
    reparse_sourced(&mut mb, env, &forced, &inputs(first))?;
    optimize_entropy(&mut mb, env, &effort)?;
    let mut best = (exact_bits(&mb, env)?, mb.clone());
    for _ in 0..rounds() {
        reparse_sourced(&mut mb, env, &base, &inputs(full))?;
        optimize_entropy(&mut mb, env, &effort)?;
        let bits = exact_bits(&mb, env)?;
        if bits < best.0 {
            best = (bits, mb.clone());
        }
    }
    Ok(best)
}

fn run(input: &str, br: &str, out: &str) -> Res<()> {
    let data = std::fs::read(input)?;
    let bytes = std::fs::read(br)?;
    let mut stream = krapfli::parse(&bytes, &Limits::unlimited())?;
    let (_, traces) = krapfli::interpret::execute(&stream, &Limits::unlimited())?;
    let window_bits = stream.window_bits;
    let mut totals = vec![0u64; MIN_LENS.len().saturating_add(2)];
    let mut cache = krapfli::distance::DistanceCache::default().0;
    for (block, trace) in stream.meta_blocks.iter_mut().zip(&traces) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data: &data,
            start: trace.start,
            window_bits,
        };
        rebase_start_cache(mb, &env, cache)?;
        let len = meta_block_len(mb, &env)?;
        let full = build_match_table(&env, len, Config::practical())?;
        let start_bits = exact_bits(mb, &env)?;
        let mut best = (start_bits, (**mb).clone());
        let mut row = vec![start_bits];
        for &min_len in &MIN_LENS {
            let cfg = Config {
                min_len,
                ..Config::practical()
            };
            let first = build_match_table(&env, len, cfg)?;
            let (bits, cand) = variant(mb, &env, cache, &first, &full)?;
            row.push(bits);
            if bits < best.0 {
                best = (bits, cand);
            }
        }
        row.push(best.0);
        for (t, v) in totals.iter_mut().zip(row) {
            *t = t.saturating_add(v);
        }
        **mb = best.1;
        cache = end_cache(mb, &env, cache)?;
    }
    let enc = krapfli::serialize_with(&stream, &SerializeOptions::strongest())?;
    if krapfli::decode(&enc, &Limits::unlimited())? != data {
        return Err("result does not decode to the input".into());
    }
    std::fs::write(out, &enc)?;
    let names = std::iter::once("start".to_string())
        .chain(MIN_LENS.iter().map(|l| format!("min{l}")))
        .chain(std::iter::once("best".to_string()));
    let fields: Vec<String> = names
        .zip(&totals)
        .map(|(n, t)| format!("{n}={t}"))
        .collect();
    println!(
        "{input} in={} out={} {}",
        bytes.len(),
        enc.len(),
        fields.join(" ")
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [input, br, out] = args.as_slice() {
        if let Err(e) = run(input, br, out) {
            eprintln!("{input}: {e}");
        }
    } else {
        eprintln!("usage: basin_eval INPUT START.br OUT.br");
    }
}
