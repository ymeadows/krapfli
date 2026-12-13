// SPDX-License-Identifier: MIT
//! Times the stages of the effort pipeline on the stock command line seed.
//!
//! Usage: `cargo run --release -p krapfli-opt --example tier_eval FILES...`
//!
//! For each file: the stock `brotli -q 11` stream (covering window, size
//! hint) is parsed and run through the tier chain of the largest level in
//! `TIER_EVAL_LEVELS` (default `1`), one tier at a time, each from the
//! previous result. Prints milliseconds for the dictionary index, the seed,
//! each tier, and the default and strongest serializations of each tier's
//! result, with the exact sizes. Every result is decoded back before it is
//! reported. `KRAPFLI_TIER_<level>` overrides a tier's settings (see
//! `krapfli_opt` tier docs) when that experiment hook is compiled in.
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

use krapfli::ir::Stream;
use krapfli::{Limits, SerializeOptions};
use krapfli_opt::dict::DictIndex;
use krapfli_opt::{Effort, Options, optimize_stream_with_options};
use std::error::Error;
use std::time::Instant;

type Res<T> = Result<T, Box<dyn Error>>;

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn covering_lgwin(len: usize) -> u8 {
    (10u8..=24)
        .find(|&w| (1usize << w).saturating_sub(16) >= len)
        .unwrap_or(24)
}

fn levels() -> Vec<u32> {
    std::env::var("TIER_EVAL_LEVELS")
        .unwrap_or_else(|_| "1".to_owned())
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect()
}

fn checked_len(stream: &Stream, data: &[u8], opts: SerializeOptions) -> Res<(usize, f64)> {
    let t = Instant::now();
    let bytes = krapfli::serialize_with(stream, &opts)?;
    let took = ms(t);
    let limits = Limits {
        max_output_bytes: data.len(),
        max_memory_bytes: Limits::DEFAULT_MAX_MEMORY,
    };
    if krapfli::decode(&bytes, &limits)? != data {
        return Err("result does not decode to the input".into());
    }
    Ok((bytes.len(), took))
}

fn run(path: &str) -> Res<()> {
    let data = std::fs::read(path)?;
    let t = Instant::now();
    DictIndex::shared()?;
    let dict_ms = ms(t);
    let mut params = krapfli_cref::Params::new(11, covering_lgwin(data.len()))?;
    params.size_hint = u64::try_from(data.len()).ok().filter(|&n| n > 0);
    let t = Instant::now();
    let seed_bytes = krapfli_cref::compress(&data, &params)?;
    let seed_ms = ms(t);
    let seed = krapfli::parse(&seed_bytes, &Limits::unlimited())?;
    println!(
        "{path}: {} bytes, seed {} bytes in {seed_ms:.1} ms, dictionary {dict_ms:.1} ms",
        data.len(),
        seed_bytes.len()
    );
    let top = levels().into_iter().max().unwrap_or(1);
    let mut stream = seed;
    for level in krapfli_opt::tier_chain(top) {
        let effort = Effort { level, seed: 0 };
        let options = Options {
            single_tier: true,
            ..Options::default()
        };
        let t = Instant::now();
        stream = optimize_stream_with_options(&stream, &data, &effort, &options)?.stream;
        let opt_ms = ms(t);
        let (plain, plain_ms) = checked_len(&stream, &data, SerializeOptions::default())?;
        let (strong, strong_ms) = checked_len(&stream, &data, SerializeOptions::strongest())?;
        println!(
            "  level {level} stage: {opt_ms:.1} ms; default {plain} bytes ({plain_ms:.1} ms); strongest {strong} bytes ({strong_ms:.1} ms)"
        );
    }
    Ok(())
}

fn main() {
    for path in std::env::args().skip(1) {
        if let Err(e) = run(&path) {
            eprintln!("{path}: {e}");
        }
    }
}
