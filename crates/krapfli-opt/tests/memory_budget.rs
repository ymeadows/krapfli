// SPDX-License-Identifier: MIT
//! Peak heap memory of the optimizer under a memory budget, measured with a
//! counting global allocator on highly repetitive inputs. A run of zeros
//! once made the parser allocate literal cost sums spanning the whole
//! meta-block for every parse segment, and nothing but the parse graph and
//! the match tables was charged against the budget.
#![allow(
    missing_docs,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::indexing_slicing,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::print_stderr,
    reason = "a measuring test: fixtures, ratios, and a printed table"
)]

use krapfli::Limits;
use krapfli::ir::Stream;
use krapfli_opt::{Effort, MEMORY_SLACK, Options, optimize_stream_with_options};

#[global_allocator]
static ALLOC: krapfli_testalloc::Counting = krapfli_testalloc::Counting;

const MIB: usize = 1 << 20;

fn reference(data: &[u8]) -> Stream {
    let params = krapfli_cref::Params::new(11, 22).unwrap();
    let bytes = krapfli_cref::compress(data, &params).unwrap();
    krapfli::parse(&bytes, &Limits::unlimited()).unwrap()
}

/// 4 MiB of zeros, of a repeated 3-byte pattern, and of a repeated
/// pseudo-random 1 KiB block, plus 1 MiB of zeros (small enough for the
/// higher tiers to run under the budget).
fn inputs() -> Vec<(&'static str, Vec<u8>)> {
    let len = 4 * MIB;
    let mut x = 0x2545_f491_4f6c_dd1du64;
    let block: Vec<u8> = (0..1024)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 32) as u8
        })
        .collect();
    vec![
        ("zeros", vec![0u8; len]),
        ("abc", b"abc".iter().copied().cycle().take(len).collect()),
        ("block", block.iter().copied().cycle().take(len).collect()),
        ("zeros 1M", vec![0u8; MIB]),
    ]
}

/// Peak heap bytes of one optimizer run above what was allocated before it,
/// and the result.
fn measure(stream: &Stream, data: &[u8], level: u32, budget: usize) -> (usize, Stream) {
    let options = Options {
        memory_bytes: Some(budget),
        threads: 2,
        ..Options::default()
    };
    let effort = Effort { level, seed: 0 };
    let base = krapfli_testalloc::current();
    krapfli_testalloc::reset_peak();
    let out = optimize_stream_with_options(stream, data, &effort, &options).unwrap();
    let peak = krapfli_testalloc::peak().saturating_sub(base);
    (peak, out.stream)
}

#[test]
fn repetitive_inputs_stay_within_the_budget() {
    let budget = 256 * MIB;
    for (name, data) in inputs() {
        let stream = reference(&data);
        for level in [5, 10] {
            let (peak, out) = measure(&stream, &data, level, budget);
            eprintln!(
                "{name:9} effort {level:2}: peak {:6.1} MiB ({:4.1} bytes per byte)",
                peak as f64 / MIB as f64,
                peak as f64 / data.len() as f64
            );
            assert!(
                peak <= budget + MEMORY_SLACK,
                "{name} at effort {level}: peak {peak} bytes over a budget of {budget}"
            );
            let bytes = krapfli::serialize(&out).unwrap();
            assert_eq!(krapfli::decode(&bytes, &Limits::default()).unwrap(), data);
        }
    }
}
