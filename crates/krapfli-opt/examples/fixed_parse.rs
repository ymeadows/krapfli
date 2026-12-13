// SPDX-License-Identifier: MIT
//! Entropy-stage optimization of a stream with its parse held fixed.
//!
//! Usage: `cargo run --release -p krapfli-opt --example fixed_parse LEVEL INPUT STREAM.br ...`
//!
//! For each pair of an input file and a Brotli stream of it, every compressed
//! meta-block goes through `optimize_entropy` at `LEVEL` twice (commands and
//! literals unchanged), and the strongest serialization is decoded back and
//! compared with the input. Prints the stream size before and after, so the
//! parse of one encoder can be compared with another's under the same
//! entropy stage, and the convergence of the entropy stage can be checked.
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

use krapfli::ir::{MetaBlock, Stream};
use krapfli::{Limits, MetaBlockEnv, SerializeOptions};
use krapfli_opt::Effort;
use krapfli_opt::entropy::optimize_entropy;
use std::error::Error;

type Res<T> = Result<T, Box<dyn Error>>;

fn polish(stream: &mut Stream, data: &[u8], level: u32) -> Res<()> {
    let (_, traces) = krapfli::interpret::execute(stream, &Limits::unlimited())?;
    let window_bits = stream.window_bits;
    let effort = Effort { level, seed: 0 };
    for (block, trace) in stream.meta_blocks.iter_mut().zip(&traces) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data,
            start: trace.start,
            window_bits,
        };
        for _ in 0..2 {
            optimize_entropy(mb, &env, &effort)?;
        }
    }
    Ok(())
}

fn run(level: u32, input: &str, br: &str) -> Res<()> {
    let data = std::fs::read(input)?;
    let bytes = std::fs::read(br)?;
    let mut stream = krapfli::parse(&bytes, &Limits::unlimited())?;
    polish(&mut stream, &data, level)?;
    let out = krapfli::serialize_with(&stream, &SerializeOptions::strongest())?;
    if krapfli::decode(&out, &Limits::unlimited())? != data {
        return Err("result does not decode to the input".into());
    }
    let kept = out.len().min(bytes.len());
    println!("{input} before={} after={kept}", bytes.len());
    Ok(())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level: u32 = args.next().and_then(|l| l.parse().ok()).unwrap_or(10);
    let rest: Vec<String> = args.collect();
    for pair in rest.chunks(2) {
        if let [input, br] = pair
            && let Err(e) = run(level, input, br)
        {
            eprintln!("{input}: {e}");
        }
    }
}
