// SPDX-License-Identifier: MIT
//! Escapes from the (model, parse) fixed point of an optimized stream.
//!
//! Usage: `cargo run --release -p krapfli-opt --example restart_eval INPUT STREAM.br ...`
//!
//! Starting from every compressed meta-block of an optimized stream (for
//! example the effort 10 result), each variant re-parses once with modified
//! parser settings, runs the entropy stage, then does `RE_ROUNDS` (default
//! 2) ordinary level-10 parse and entropy rounds. Prints the exact bits of
//! the start and of each variant (the best over the rounds), summed over
//! the meta-blocks, so the quality of the fixed point can be judged.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "an experiment tool for local runs, not library code; it builds buffers and sorts results directly"
)]
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command-line measurement tool"
)]

use krapfli::ir::{CompressedMetaBlock, MetaBlock};
use krapfli::{Limits, MetaBlockEnv};
use krapfli_lz::Config;
use krapfli_opt::Effort;
use krapfli_opt::dict::DictIndex;
use krapfli_opt::entropy::{exact_bits, optimize_entropy};
use krapfli_opt::parse::{
    CostMode, MatchSource, ParseConfig, SourcedInputs, build_match_table, meta_block_len,
    reparse_sourced,
};
use std::error::Error;

type Res<T> = Result<T, Box<dyn Error>>;

/// The variants: a name and the settings of the first parse.
fn variants() -> Vec<(&'static str, ParseConfig)> {
    let base = ParseConfig::from_effort(&Effort { level: 10, seed: 0 });
    let wide = ParseConfig::from_effort(&Effort {
        level: 100,
        seed: 0,
    });
    vec![
        ("again", base),
        (
            "codelen",
            ParseConfig {
                cost_mode: CostMode::CodeLengths,
                ..base
            },
        ),
        (
            "floor",
            ParseConfig {
                cost_mode: CostMode::ShannonFloor,
                ..base
            },
        ),
        (
            "miss0.5",
            ParseConfig {
                missing_penalty: 0.5,
                ..base
            },
        ),
        (
            "miss6",
            ParseConfig {
                missing_penalty: 6.0,
                ..base
            },
        ),
        (
            "perturb5",
            ParseConfig {
                perturb: Some((7, 0.05)),
                ..base
            },
        ),
        (
            "wide",
            ParseConfig {
                starts: wide.starts,
                labels: wide.labels,
                length_cap: wide.length_cap,
                skip_len: wide.skip_len,
                ..base
            },
        ),
    ]
}

struct Block<'a> {
    env: MetaBlockEnv<'a>,
    inputs: SourcedInputs<'a>,
}

fn rounds() -> u32 {
    std::env::var("RE_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2)
}

/// Runs one variant from `start`; returns the best exact bits seen.
fn variant(start: &CompressedMetaBlock, b: &Block<'_>, first: &ParseConfig) -> Res<u64> {
    let effort = Effort { level: 10, seed: 0 };
    let base = ParseConfig::from_effort(&effort);
    let mut mb = start.clone();
    let forced = ParseConfig {
        perturb: Some(first.perturb.unwrap_or((0, 0.0))),
        ..*first
    };
    reparse_sourced(&mut mb, &b.env, &forced, &b.inputs)?;
    optimize_entropy(&mut mb, &b.env, &effort)?;
    let mut best = exact_bits(&mb, &b.env)?;
    for _ in 0..rounds() {
        reparse_sourced(&mut mb, &b.env, &base, &b.inputs)?;
        optimize_entropy(&mut mb, &b.env, &effort)?;
        best = best.min(exact_bits(&mb, &b.env)?);
    }
    Ok(best)
}

fn run(input: &str, br: &str) -> Res<()> {
    let data = std::fs::read(input)?;
    let stream = krapfli::parse(&std::fs::read(br)?, &Limits::unlimited())?;
    let (_, traces) = krapfli::interpret::execute(&stream, &Limits::unlimited())?;
    let dict = DictIndex::shared()?;
    let vars = variants();
    let mut totals = vec![0u64; vars.len().saturating_add(1)];
    for (block, trace) in stream.meta_blocks.iter().zip(&traces) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data: &data,
            start: trace.start,
            window_bits: stream.window_bits,
        };
        let len = meta_block_len(mb, &env)?;
        let table = build_match_table(&env, len, Config::practical())?;
        let b = Block {
            env,
            inputs: SourcedInputs {
                start_cache: trace.cache_before.0,
                matches: MatchSource::Table(&table),
                dict: Some(dict),
            },
        };
        let mut row = vec![exact_bits(mb, &b.env)?];
        for (_, cfg) in &vars {
            row.push(variant(mb, &b, cfg)?);
        }
        for (t, v) in totals.iter_mut().zip(row) {
            *t = t.saturating_add(v);
        }
    }
    let names: Vec<String> = std::iter::once("start")
        .chain(vars.iter().map(|v| v.0))
        .zip(&totals)
        .map(|(n, t)| format!("{n}={t}"))
        .collect();
    println!("{input} {}", names.join(" "));
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    for pair in args.chunks(2) {
        if let [input, br] = pair
            && let Err(e) = run(input, br)
        {
            eprintln!("{input}: {e}");
        }
    }
}
