// SPDX-License-Identifier: MIT
//! Contract tests of `optimize_stream`: trivial efforts, error variants,
//! round trips through the public decoder, exact size monotonicity, and a
//! hang guard on small mixed inputs.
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
use krapfli_opt::meta::{Stages, optimize};
use krapfli_opt::{Effort, Error, optimize_stream};
use std::sync::mpsc;
use std::time::Duration;

fn reference(data: &[u8], lgwin: u8, lgblock: u8) -> Stream {
    let mut params = krapfli_cref::Params::new(11, lgwin).unwrap();
    params.lgblock = lgblock;
    let bytes = krapfli_cref::compress(data, &params).unwrap();
    krapfli::parse(&bytes, &Limits::unlimited()).unwrap()
}

fn bits(stream: &Stream) -> u64 {
    stream_bits(stream, &SerializeOptions::default()).unwrap()
}

fn text(seed: u64, len: usize) -> Vec<u8> {
    const WORDS: [&str; 10] = [
        "the ",
        "brotli ",
        "window ",
        "meta-block ",
        "of ",
        "and ",
        "a ",
        "time ",
        "<div>",
        "\n",
    ];
    let mut rng = ir_gen::Rng::new(seed);
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        out.extend_from_slice(WORDS[rng.range(0, 9) as usize].as_bytes());
    }
    out.truncate(len);
    out
}

fn random(seed: u64, len: usize) -> Vec<u8> {
    let mut rng = ir_gen::Rng::new(seed);
    (0..len).map(|_| rng.range(0, 255) as u8).collect()
}

fn counters(len: usize) -> Vec<u8> {
    (0u32..).flat_map(u32::to_le_bytes).take(len).collect()
}

fn assert_round_trip(stream: &Stream, data: &[u8]) {
    let bytes = krapfli::serialize(stream).unwrap();
    assert_eq!(krapfli::decode(&bytes, &Limits::default()).unwrap(), data);
}

#[test]
fn level_zero_and_empty_data_return_the_input_unchanged() {
    let data = text(1, 3000);
    let stream = reference(&data, 16, 0);
    let zero = optimize_stream(&stream, &data, &Effort { level: 0, seed: 0 }).unwrap();
    assert_eq!(zero, stream);
    let empty = reference(b"", 16, 0);
    let out = optimize_stream(&empty, b"", &Effort::default()).unwrap();
    assert_eq!(out, empty);
}

#[test]
fn mismatched_data_is_an_invariant_error() {
    let data = text(2, 2000);
    let stream = reference(&data, 16, 0);
    let mut wrong = data.clone();
    wrong[7] ^= 1;
    let err = optimize_stream(&stream, &wrong, &Effort::default()).unwrap_err();
    assert_eq!(
        err,
        Error::InvariantViolated("stream does not decode to the data")
    );
    let err = optimize_stream(&stream, &data[..data.len() - 1], &Effort::default()).unwrap_err();
    assert!(matches!(err, Error::InvariantViolated(_)));
}

#[test]
fn every_effort_band_round_trips_and_never_grows() {
    let inputs = [text(3, 6000), random(4, 3000), counters(5000)];
    for data in &inputs {
        let stream = reference(data, 18, 0);
        let start = bits(&stream);
        let mut previous = start;
        // Levels 1, 10, 11 and 100 cover each round budget and both match
        // finder modes; 1000 covers the research plan.
        for level in [1u32, 10, 11, 100, 1000] {
            let out = optimize_stream(&stream, data, &Effort { level, seed: 5 }).unwrap();
            assert_round_trip(&out, data);
            assert!(bits(&out) <= start, "level {level} grew the stream");
            if level == 1 {
                previous = bits(&out);
            } else {
                assert!(
                    bits(&out).div_ceil(8) <= previous.div_ceil(8),
                    "level {level}"
                );
            }
        }
    }
}

#[test]
fn output_is_deterministic() {
    let data = text(6, 8000);
    let stream = reference(&data, 16, 0);
    let effort = Effort { level: 10, seed: 9 };
    let a = optimize_stream(&stream, &data, &effort).unwrap();
    let b = optimize_stream(&stream, &data, &effort).unwrap();
    assert_eq!(a, b);
}

/// A stream whose every meta-block is already optimal is returned decodable
/// and no larger; re-optimizing the result never grows it.
#[test]
fn optimizing_twice_never_grows() {
    let data = text(7, 9000);
    let stream = reference(&data, 16, 0);
    let effort = Effort { level: 10, seed: 0 };
    let once = optimize_stream(&stream, &data, &effort).unwrap();
    let twice = optimize_stream(&once, &data, &effort).unwrap();
    assert_round_trip(&twice, &data);
    assert!(bits(&twice).div_ceil(8) <= bits(&once).div_ceil(8));
}

/// Runs `optimize_stream` at effort 1 and 10 on ~10 KiB inputs in a thread,
/// failing if it does not finish in two minutes.
#[test]
fn hang_guard_on_ten_kib_inputs() {
    let len = 10 * 1024;
    let inputs: Vec<(&str, Vec<u8>)> = vec![
        ("text", text(11, len)),
        ("random", random(12, len)),
        (
            "repetitive",
            b"abcabcabd".iter().copied().cycle().take(len).collect(),
        ),
        ("zeros", vec![0; len]),
        ("counters", counters(len)),
    ];
    for (name, data) in inputs {
        for level in [1u32, 10] {
            let (tx, rx) = mpsc::channel();
            let input = data.clone();
            std::thread::spawn(move || {
                let stream = reference(&input, 22, 0);
                let out = optimize_stream(&stream, &input, &Effort { level, seed: 0 });
                tx.send((stream, out)).ok();
            });
            let (stream, out) = rx
                .recv_timeout(Duration::from_secs(120))
                .unwrap_or_else(|_| panic!("{name} at level {level} did not finish"));
            let out = out.unwrap();
            assert_round_trip(&out, &data);
            assert!(bits(&out) <= bits(&stream), "{name} level {level}");
        }
    }
}

/// Bytes whose first 40 of every 64 are a ramp and the rest random. On this
/// input the level-10 tier alone ends 18 bytes larger than level 1, so the
/// level-one guard must take over.
fn ramp_with_noise() -> Vec<u8> {
    let mut rng = ir_gen::Rng::new(38);
    let n = 2000 + rng.range(0, 30000) as usize;
    (0..n)
        .map(|i| {
            if i % 64 < 40 {
                (i % 64) as u8
            } else {
                rng.range(0, 255) as u8
            }
        })
        .collect()
}

#[test]
fn level_one_guard_repairs_a_worse_higher_level() {
    let data = ramp_with_noise();
    let stream = reference(&data, 22, 0);
    let size = |s: &Stream| krapfli::serialize(s).unwrap().len();
    let stages = |level_one_guard| Stages {
        structure: false,
        level_one_guard,
    };
    let one = optimize(&stream, &data, &Effort { level: 1, seed: 0 }, stages(false)).unwrap();
    let ten = Effort { level: 10, seed: 0 };
    let unguarded = optimize(&stream, &data, &ten, stages(false)).unwrap();
    let guarded = optimize(&stream, &data, &ten, stages(true)).unwrap();
    assert!(
        size(&unguarded) > size(&one),
        "input no longer shows the gap"
    );
    assert!(size(&guarded) <= size(&one));
    assert_round_trip(&guarded, &data);
    let full = optimize_stream(&stream, &data, &ten).unwrap();
    assert!(size(&full) <= size(&guarded));
    assert_round_trip(&full, &data);
}
