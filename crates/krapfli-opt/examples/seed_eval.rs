// SPDX-License-Identifier: MIT
//! Runs the full optimizer on an arbitrary seed stream, with no screening.
//!
//! Usage: `cargo run --release -p krapfli-opt --example seed_eval LEVEL INPUT SEED.br OUT.br`
//!
//! The seed may come from any encoder (another quality, window, block size,
//! another implementation, or a stream built by hand). The seed goes through
//! `optimize_stream` at `LEVEL` (the whole tier chain), the strongest
//! serialization that decodes to the input is written to `OUT.br`, and one
//! line `INPUT seed=BYTES out=BYTES` is printed. This tells whether a
//! different starting parse ends in a different (better or worse) fixed point
//! of the pipeline.
//!
//! `SEED.br` may be the word `LITERALS`: the seed is then one meta-block of
//! literals only (one insert-only command, one tree, UTF-8 context mode), so
//! the first parse starts from pure literal statistics.
#![allow(
    clippy::print_stdout,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::disallowed_types,
    clippy::excessive_nesting,
    clippy::print_stderr,
    reason = "a command-line measurement tool"
)]

use krapfli::ir::{
    BlockSplit, Command, CompressedMetaBlock, ContextMode, DistSymbol, DistanceParams, MetaBlock,
    Stream,
};
use krapfli::{Limits, SerializeOptions};
use krapfli_opt::{Effort, optimize_stream};
use std::error::Error;

type Res<T> = Result<T, Box<dyn Error>>;

/// One meta-block of literals only, with the smallest covering window.
fn literals_seed(data: &[u8]) -> Res<Stream> {
    let n = u32::try_from(data.len())?;
    let window_bits = (10u8..=24)
        .find(|&w| (1usize << w).saturating_sub(16) >= data.len())
        .unwrap_or(24);
    let mb = CompressedMetaBlock {
        commands: vec![Command {
            insert_len: n,
            copy_len: 0,
            distance: 0,
            dist_symbol: DistSymbol::Implicit,
        }],
        literals: data.to_vec(),
        distance_params: DistanceParams::default(),
        literal_split: BlockSplit::single(n),
        command_split: BlockSplit::single(1),
        distance_split: BlockSplit::single(0),
        context_modes: vec![ContextMode::Utf8],
        literal_context_map: vec![0; 64],
        distance_context_map: vec![0; 4],
        codes: None,
    };
    Ok(Stream {
        window_bits,
        meta_blocks: vec![MetaBlock::Compressed(Box::new(mb))],
    })
}

fn run(level: u32, input: &str, seed: &str, out: &str) -> Res<()> {
    let data = std::fs::read(input)?;
    let (stream, bytes) = if seed == "LITERALS" {
        let s = literals_seed(&data)?;
        let b = krapfli::serialize(&s)?;
        (s, b)
    } else {
        let b = std::fs::read(seed)?;
        (krapfli::parse(&b, &Limits::unlimited())?, b)
    };
    let best = optimize_stream(&stream, &data, &Effort { level, seed: 0 })?;
    let mut enc = krapfli::serialize_with(&best, &SerializeOptions::strongest())?;
    if krapfli::decode(&enc, &Limits::unlimited())? != data {
        enc = krapfli::serialize(&best)?;
    }
    if krapfli::decode(&enc, &Limits::unlimited())? != data {
        return Err("result does not decode to the input".into());
    }
    std::fs::write(out, &enc)?;
    println!("{input} seed={} out={}", bytes.len(), enc.len());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let level: u32 = args.first().and_then(|l| l.parse().ok()).unwrap_or(10);
    if let [_, input, seed, out] = args.as_slice() {
        if let Err(e) = run(level, input, seed, out) {
            eprintln!("{input}: {e}");
        }
    } else {
        eprintln!("usage: seed_eval LEVEL INPUT SEED.br OUT.br");
    }
}
