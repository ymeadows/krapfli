// SPDX-License-Identifier: MIT
//! Diagnoses where krapfli gains bits over stock `brotli -q 11`.
//!
//! Usage: `cargo run --release -p krapfli-opt --example parse_diag FILES...`
//! (`DIAG_EFFORT` sets the effort level, default 1).
//!
//! For each file: compress with the reference encoder as the stock command
//! line does (covering window, size hint), run [`optimize_stream`], and print
//! the exact bits of both streams by category: headers (meta-block headers,
//! prefix codes, context maps, block switches), literals, commands (symbols
//! and extra bits), and distances (symbols and extra bits). Every result is
//! serialized and decoded back before its size is reported.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "an experiment tool for local runs, not library code; it builds buffers and sorts results directly"
)]

use krapfli::ir::{MetaBlock, Stream};
use krapfli::{CostBreakdown, Limits, MetaBlockEnv, SerializeOptions, meta_block_cost};
use krapfli_opt::{Effort, optimize_stream};
use std::error::Error;
use std::time::Instant;

type Res<T> = Result<T, Box<dyn Error>>;

/// Bits by category: headers, literals, commands, distances.
#[derive(Default, Clone, Copy)]
struct Split {
    header: u64,
    lit: u64,
    cmd: u64,
    dist: u64,
}

impl Split {
    fn add(&mut self, c: &CostBreakdown) {
        let head = [c.header, c.prefix_codes, c.context_maps, c.block_switches];
        self.header = self.header.saturating_add(head.iter().sum::<u64>());
        self.lit = self.lit.saturating_add(c.literals);
        self.cmd = self
            .cmd
            .saturating_add(c.commands.saturating_add(c.command_extra));
        self.dist = self
            .dist
            .saturating_add(c.distances.saturating_add(c.distance_extra));
    }

    fn bytes(self) -> [u64; 4] {
        [self.header, self.lit, self.cmd, self.dist].map(|b| b.div_ceil(8))
    }
}

/// Smallest window whose backward limit covers `len` bytes (10..=24).
fn covering_lgwin(len: usize) -> u8 {
    (10u8..=24)
        .find(|&w| (1usize << w).saturating_sub(16) >= len)
        .unwrap_or(24)
}

fn breakdown(stream: &Stream, data: &[u8]) -> Res<Split> {
    let (_, traces) = krapfli::interpret::execute(stream, &Limits::unlimited())?;
    let opts = SerializeOptions::default();
    let mut s = Split::default();
    for (b, t) in stream.meta_blocks.iter().zip(&traces) {
        if let MetaBlock::Compressed(mb) = b {
            let env = MetaBlockEnv {
                data,
                start: t.start,
                window_bits: stream.window_bits,
            };
            s.add(&meta_block_cost(mb, &env, &opts)?);
        }
    }
    Ok(s)
}

fn checked_len(stream: &Stream, data: &[u8]) -> Res<usize> {
    let bytes = krapfli::serialize(stream)?;
    if krapfli::decode(&bytes, &Limits::unlimited())? != data {
        return Err("decoded output differs".into());
    }
    Ok(bytes.len())
}

fn run_file(path: &str, effort: &Effort) -> Res<()> {
    let data = std::fs::read(path)?;
    let params = krapfli_cref::Params {
        lgwin: covering_lgwin(data.len()),
        size_hint: Some(u64::try_from(data.len())?),
        ..krapfli_cref::Params::default()
    };
    let reference = krapfli_cref::compress(&data, &params)?;
    let seed = krapfli::parse(&reference, &Limits::unlimited())?;
    let started = Instant::now();
    let out = optimize_stream(&seed, &data, effort)?;
    let secs = started.elapsed().as_secs_f64();
    let size = checked_len(&out, &data)?;
    let a = breakdown(&seed, &data)?.bytes();
    let b = breakdown(&out, &data)?.bytes();
    let name = path.rsplit('/').next().unwrap_or(path);
    let delta = |i: usize| {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        i128::from(y).saturating_sub(i128::from(x))
    };
    println!(
        "{name:<32} q11 {:>8} out {size:>8} ({:+.3}%) {secs:>6.2}s | hdr {:>6} {:+6} | lit {:>8} {:+7} | cmd {:>7} {:+7} | dist {:>7} {:+7}",
        reference.len(),
        pct(size, reference.len()),
        a[0],
        delta(0),
        a[1],
        delta(1),
        a[2],
        delta(2),
        a[3],
        delta(3)
    );
    Ok(())
}

#[allow(clippy::cast_precision_loss, clippy::as_conversions)]
fn pct(new: usize, reference: usize) -> f64 {
    100.0 * (new as f64 - reference as f64) / (reference as f64).max(1.0)
}

fn main() {
    let level = std::env::var("DIAG_EFFORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let effort = Effort { level, seed: 0 };
    for path in std::env::args().skip(1) {
        if let Err(e) = run_file(&path, &effort) {
            println!("{path}: error {e}");
        }
    }
}
