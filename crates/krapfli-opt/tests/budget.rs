// SPDX-License-Identifier: MIT
//! Time limits, cancellation, and the tier chain of
//! `optimize_stream_with_options`.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build small fixtures with `vec!` and sort and slice them directly"
)]
#![allow(
    missing_docs,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing
)]

#[path = "parse_support/ir_gen.rs"]
mod ir_gen;

use krapfli::ir::Stream;
use krapfli::{Limits, SerializeOptions, stream_bits};
use krapfli_opt::{Effort, Options, optimize_stream, optimize_stream_with_options, tier_chain};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn reference(data: &[u8], lgwin: u8) -> Stream {
    let params = krapfli_cref::Params::new(11, lgwin).unwrap();
    let bytes = krapfli_cref::compress(data, &params).unwrap();
    krapfli::parse(&bytes, &Limits::unlimited()).unwrap()
}

fn bits(stream: &Stream) -> u64 {
    stream_bits(stream, &SerializeOptions::default()).unwrap()
}

fn text(seed: u64, len: usize) -> Vec<u8> {
    const WORDS: [&str; 8] = [
        "the ", "brotli ", "window ", "of ", "and ", "<div>", "\n", "42 ",
    ];
    let mut rng = ir_gen::Rng::new(seed);
    let mut out = Vec::new();
    while out.len() < len {
        out.extend_from_slice(WORDS[rng.range(0, 7) as usize].as_bytes());
    }
    out.truncate(len);
    out
}

fn assert_round_trip(stream: &Stream, data: &[u8]) {
    let bytes = krapfli::serialize(stream).unwrap();
    assert_eq!(krapfli::decode(&bytes, &Limits::default()).unwrap(), data);
}

#[test]
fn a_passed_deadline_returns_the_input() {
    let data = text(1, 20_000);
    let stream = reference(&data, 16);
    let options = Options {
        deadline: Some(Instant::now()),
        ..Options::default()
    };
    let out = optimize_stream_with_options(&stream, &data, &Effort::default(), &options).unwrap();
    assert!(out.stopped);
    assert_eq!(out.stream, stream);
}

/// Cancelling while the optimizer runs returns a valid stream no larger than
/// the input (with every meta-block after the stop kept as it was).
#[test]
fn cancel_returns_the_best_valid_stream_so_far() {
    // Window 16 and 600 KB give the stream many meta-blocks.
    let data = text(2, 600_000);
    let stream = reference(&data, 16);
    assert!(stream.meta_blocks.len() > 2);
    let flag = Arc::new(AtomicBool::new(false));
    let setter = Arc::clone(&flag);
    let timer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        setter.store(true, Ordering::Relaxed);
    });
    let options = Options {
        cancel: Some(flag),
        ..Options::default()
    };
    let effort = Effort {
        level: 100,
        seed: 0,
    };
    let out = optimize_stream_with_options(&stream, &data, &effort, &options).unwrap();
    timer.join().unwrap();
    assert!(out.stopped);
    assert_round_trip(&out.stream, &data);
    assert!(bits(&out.stream) <= bits(&stream));
}

/// Running the chain one tier at a time gives the same stream as one run.
#[test]
fn single_tiers_in_chain_order_equal_one_run() {
    let data = text(3, 6000);
    let stream = reference(&data, 22);
    let effort = Effort { level: 10, seed: 4 };
    assert_eq!(tier_chain(10), [1, 5, 10]);
    let mut staged = stream.clone();
    let single = Options {
        single_tier: true,
        ..Options::default()
    };
    let mut sizes = Vec::new();
    for level in tier_chain(effort.level) {
        let step = Effort { level, seed: 4 };
        let out = optimize_stream_with_options(&staged, &data, &step, &single).unwrap();
        assert!(!out.stopped);
        staged = out.stream;
        sizes.push(bits(&staged).div_ceil(8));
    }
    assert!(sizes.windows(2).all(|w| w[1] <= w[0]), "{sizes:?}");
    assert_eq!(optimize_stream(&stream, &data, &effort).unwrap(), staged);
}

/// A small memory budget (a few times the input's working set) still
/// optimizes.
#[test]
fn a_small_memory_budget_still_optimizes() {
    let data = text(5, 30_000);
    let stream = reference(&data, 22);
    let options = Options {
        memory_bytes: Some(8 << 20),
        ..Options::default()
    };
    let effort = Effort { level: 1, seed: 0 };
    let out = optimize_stream_with_options(&stream, &data, &effort, &options).unwrap();
    assert_round_trip(&out.stream, &data);
    assert!(bits(&out.stream) < bits(&stream));
}

/// A budget too small for any parse keeps every meta-block as it is instead
/// of failing or allocating past it; a larger one at a higher level skips
/// only what does not fit.
#[test]
fn a_budget_too_small_for_any_parse_keeps_the_stream() {
    let data = text(6, 70_000);
    let stream = reference(&data, 22);
    for level in [1, 10, 100] {
        let options = Options {
            memory_bytes: Some(64 << 10),
            ..Options::default()
        };
        let effort = Effort { level, seed: 0 };
        let out = optimize_stream_with_options(&stream, &data, &effort, &options).unwrap();
        assert!(!out.stopped);
        assert_eq!(out.stream, stream, "level {level}");
    }
    let tight = Options {
        memory_bytes: Some(3 << 20),
        ..Options::default()
    };
    let effort = Effort { level: 10, seed: 0 };
    let out = optimize_stream_with_options(&stream, &data, &effort, &tight).unwrap();
    assert_round_trip(&out.stream, &data);
    assert!(bits(&out.stream) <= bits(&stream));
    let again = optimize_stream_with_options(&stream, &data, &effort, &tight).unwrap();
    assert_eq!(again.stream, out.stream, "deterministic under a budget");
}
