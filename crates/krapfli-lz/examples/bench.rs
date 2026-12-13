// SPDX-License-Identifier: MIT
//! Throughput benchmark for the match finder (`std::time` only, no criterion).
//!
//! Run with `cargo run --release -p krapfli-lz --example bench [-- <testdata dir>]`.
//! The default testdata directory is `third_party/brotli-upstream/tests/testdata`.
//! An optional second argument sets the size in MiB of the repeated-English input
//! (default 10), for example `-- third_party/brotli-upstream/tests/testdata 100`.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Instant;

use krapfli_lz::{Config, MatchFinder};

/// Statistics for one run.
struct Stats {
    seconds: f64,
    matches: usize,
    longest_frontier: usize,
    heap_bytes: usize,
}

/// Streams every position of `data` through a finder.
fn run(data: &[u8], config: Config) -> Result<Stats, Box<dyn Error>> {
    let start = Instant::now();
    let mut finder = MatchFinder::new(data, config)?;
    let heap_bytes = finder.heap_bytes();
    let mut out = Vec::new();
    let mut matches = 0usize;
    let mut longest_frontier = 0usize;
    while !finder.is_finished() {
        out.clear();
        finder.next_matches(&mut out)?;
        matches = matches.saturating_add(out.len());
        longest_frontier = longest_frontier.max(out.len());
    }
    Ok(Stats {
        seconds: start.elapsed().as_secs_f64(),
        matches,
        longest_frontier,
        heap_bytes,
    })
}

/// Converts a byte count to f64 (exact below 2^53).
fn to_f64(n: usize) -> f64 {
    u32::try_from(n).map_or(f64::from(u32::MAX), f64::from)
}

/// Deterministic pseudo-random bytes (xorshift64).
fn random_bytes(n: usize) -> Vec<u8> {
    let mut s = 0x9E37_79B9_7F4A_7C15_u64;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s.to_le_bytes()[3]
        })
        .collect()
}

/// The three Canterbury/Gutenberg texts concatenated.
fn english(dir: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut text = Vec::new();
    for name in ["lcet10.txt", "plrabn12.txt", "alice29.txt"] {
        text.extend(std::fs::read(dir.join(name))?);
    }
    Ok(text)
}

/// Repeats `base` until it is `n` bytes long.
fn repeat_to(base: &[u8], n: usize) -> Vec<u8> {
    base.iter().copied().cycle().take(n).collect()
}

/// The Fibonacci word over {a, b}, truncated to `n` bytes (highly repetitive).
fn fibonacci_word(n: usize) -> Vec<u8> {
    let (mut cur, mut prev) = (vec![b'a'], vec![b'b']);
    while cur.len() < n {
        let next = [cur.as_slice(), prev.as_slice()].concat();
        prev = core::mem::replace(&mut cur, next);
    }
    cur.truncate(n);
    cur
}

/// Thue-Morse sequence bytes (cube-free, many long near-repeats).
fn thue_morse(n: usize) -> Vec<u8> {
    (0..n).map(|i| u8::from(i.count_ones() % 2 == 1)).collect()
}

/// Random bytes, then the same block again with one byte changed every 1000 bytes.
fn mutated_repeat(n: usize) -> Vec<u8> {
    let half = random_bytes(n / 2);
    let mut copy = half.clone();
    for b in copy.iter_mut().step_by(1000) {
        *b ^= 0x55;
    }
    [half, copy].concat()
}

fn report(name: &str, data: &[u8]) -> Result<(), Box<dyn Error>> {
    let configs = [
        ("exact", Config::exact()),
        ("practical", Config::practical()),
    ];
    for (label, config) in configs {
        let s = run(data, config)?;
        let mib = to_f64(data.len()) / f64::from(1u32 << 20);
        println!(
            "{name:<28} {label:<10} {mib:>7.2} MiB {:>8.2} s {:>8.2} MiB/s  avg frontier {:>5.2}  max {:>3}  index {:>5.2} B/byte",
            s.seconds,
            mib / s.seconds,
            to_f64(s.matches) / to_f64(data.len().max(1)),
            s.longest_frontier,
            to_f64(s.heap_bytes) / to_f64(data.len().max(1)),
        );
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let dir = std::env::args_os().nth(1).map_or_else(
        || PathBuf::from("third_party/brotli-upstream/tests/testdata"),
        PathBuf::from,
    );
    let english_mib: usize = match std::env::args().nth(2) {
        Some(arg) => arg.parse()?,
        None => 10,
    };
    report("zeros", &vec![0u8; 1 << 20])?;
    match english(&dir) {
        Ok(text) => {
            report("english (3 texts)", &text)?;
            let size = english_mib.saturating_mul(1 << 20);
            report("english repeated", &repeat_to(&text, size))?;
        }
        Err(e) => println!("english: skipped ({e}); pass the testdata directory as an argument"),
    }
    report("random", &random_bytes(4 << 20))?;
    report(
        "random binary alphabet",
        &random_bytes(4 << 20)
            .iter()
            .map(|b| b & 1)
            .collect::<Vec<_>>(),
    )?;
    report("fibonacci word", &fibonacci_word(4 << 20))?;
    report("thue-morse", &thue_morse(4 << 20))?;
    report("mutated repeat", &mutated_repeat(4 << 20))?;
    Ok(())
}
