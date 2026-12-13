// SPDX-License-Identifier: MIT
//! Property tests: bit I/O, prefix code construction, IR round trips, and
//! decoder robustness against random and mutated input.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

mod common;

use common::ir_gen;
use krapfli::bit_reader::BitReader;
use krapfli::bit_writer::{BitSink, BitWriter};
use krapfli::ir::{MetaBlock, PrefixCode};
use krapfli::prefix::{
    CodeEffort, MAX_CODE_LEN, choose_encoding_with, kraft_sum, optimal_code, search_code,
};
use krapfli::{BlockEncoding, Limits, MetaBlockEnv, SerializeOptions};
use proptest::prelude::*;

fn small_limits() -> Limits {
    Limits {
        max_output_bytes: 1 << 20,
        max_memory_bytes: 1 << 26,
    }
}

/// Cost and maximum depth of an unrestricted Huffman code (two or more symbols).
fn huffman(hist: &[u32]) -> (u64, u32) {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mut heap: BinaryHeap<Reverse<(u64, u32)>> = hist
        .iter()
        .filter(|&&c| c != 0)
        .map(|&c| Reverse((u64::from(c), 0)))
        .collect();
    let mut cost = 0;
    while heap.len() > 1 {
        let Reverse((a, da)) = heap.pop().unwrap();
        let Reverse((b, db)) = heap.pop().unwrap();
        cost += a + b;
        heap.push(Reverse((a + b, da.max(db) + 1)));
    }
    let depth = heap.pop().map_or(0, |Reverse((_, d))| d);
    (cost, depth)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn bit_io_round_trip(fields in proptest::collection::vec((1u32..=32, any::<u64>()), 0..200)) {
        let mut w = BitWriter::new();
        for &(n, v) in &fields {
            w.put(n, v & ((1u64 << n) - 1));
        }
        let total = w.bit_len();
        let bytes = w.finish();
        prop_assert_eq!(bytes.len() as u64, total.div_ceil(8));
        let mut r = BitReader::new(&bytes);
        for &(n, v) in &fields {
            prop_assert_eq!(u64::from(r.read(n).unwrap()), v & ((1u64 << n) - 1));
        }
        prop_assert_eq!(r.bit_position(), total);
    }

    #[test]
    fn optimal_code_is_complete_and_limited(
        hist in proptest::collection::vec(prop_oneof![Just(0u32), 1u32..10, 1u32..1_000_000], 2..704),
    ) {
        let used = hist.iter().filter(|&&c| c != 0).count();
        let code = optimal_code(&hist, MAX_CODE_LEN);
        match code {
            None => prop_assert!(false, "no code built"),
            Some(PrefixCode::Single(s)) => {
                prop_assert!(used <= 1);
                prop_assert!(used == 0 || hist[usize::from(s)] != 0);
            }
            Some(PrefixCode::Lengths(lens)) => {
                prop_assert!(used >= 2);
                prop_assert!(lens.iter().all(|&l| l <= 15));
                prop_assert_eq!(kraft_sum(&lens), Some(1u64 << 15));
                for (&c, &l) in hist.iter().zip(&lens) {
                    prop_assert_eq!(c != 0, l != 0);
                }
                // Never worse than an unrestricted Huffman code when that
                // already fits in 15 bits (then both are optimal).
                let cost: u64 = hist.iter().zip(&lens).map(|(&c, &l)| u64::from(c) * u64::from(l)).sum();
                let (huff_cost, huff_max) = huffman(&hist);
                if huff_max <= 15 {
                    prop_assert_eq!(cost, huff_cost);
                }
            }
        }
    }

    #[test]
    fn random_ir_round_trips(seed in any::<u64>()) {
        let (stream, expected) = ir_gen::stream(seed);
        let out = krapfli::interpret(&stream, &Limits::default()).unwrap();
        prop_assert!(out == expected, "generator and interpreter disagree");
        for keep in [true, false] {
            let opts = SerializeOptions { keep_codes: keep, ..SerializeOptions::default() };
            let bytes = krapfli::serialize_with(&stream, &opts).unwrap();
            prop_assert_eq!(krapfli::stream_bits(&stream, &opts).unwrap(), bytes.len() as u64 * 8);
            let parsed = krapfli::parse(&bytes, &Limits::default()).unwrap();
            prop_assert!(krapfli::interpret(&parsed, &Limits::default()).unwrap() == expected);
            // Re-serializing the parsed stream with its codes is stable in size or smaller.
            let again = krapfli::serialize(&parsed).unwrap();
            prop_assert!(again.len() <= bytes.len());
        }
    }

    #[test]
    fn strongest_options_are_exact_and_never_larger(seed in any::<u64>()) {
        let (stream, expected) = ir_gen::stream(seed);
        let base = krapfli::serialize(&stream).unwrap();
        for effort in [CodeEffort::Exact, CodeEffort::Search] {
            let opts = SerializeOptions { code_effort: effort, ..SerializeOptions::strongest() };
            let (bytes, reports) = krapfli::serialize_report(&stream, &opts).unwrap();
            prop_assert!(bytes.len() <= base.len(), "{} > {}", bytes.len(), base.len());
            prop_assert_eq!(krapfli::stream_bits(&stream, &opts).unwrap(), bytes.len() as u64 * 8);
            prop_assert!(krapfli::decode(&bytes, &Limits::default()).unwrap() == expected);
            let (data, traces) = krapfli::interpret::execute(&stream, &Limits::default()).unwrap();
            for ((mb, report), trace) in stream.meta_blocks.iter().zip(&reports).zip(&traces) {
                let (MetaBlock::Compressed(c), BlockEncoding::Compressed) = (mb, report.encoding) else {
                    continue;
                };
                let env = MetaBlockEnv { data: &data, start: trace.start, window_bits: stream.window_bits };
                prop_assert_eq!(krapfli::meta_block_cost(c, &env, &opts).unwrap().total(), report.bits);
            }
        }
    }

    #[test]
    fn search_codes_are_complete_and_round_trip(
        hist in proptest::collection::vec(prop_oneof![Just(0u32), 1u32..4, 1u32..300, 1u32..100_000], 2..300),
    ) {
        let alphabet = hist.len() as u32;
        let Some(code) = search_code(&hist, alphabet) else {
            return Err(TestCaseError::fail("no code"));
        };
        let base = optimal_code(&hist, MAX_CODE_LEN).unwrap();
        let cost = |c: &PrefixCode, e: CodeEffort| -> u64 {
            let data: u64 = match c {
                PrefixCode::Single(_) => 0,
                PrefixCode::Lengths(l) => hist.iter().zip(l).map(|(&h, &x)| u64::from(h) * u64::from(x)).sum(),
            };
            data + choose_encoding_with(c, alphabet, e).bits()
        };
        prop_assert!(cost(&code, CodeEffort::Exact) <= cost(&base, CodeEffort::Fast));
        if let PrefixCode::Lengths(lens) = &code {
            prop_assert!(lens.iter().all(|&l| l <= 15));
            prop_assert_eq!(kraft_sum(lens), Some(1u64 << 15));
            prop_assert!(hist.iter().zip(lens).all(|(&c, &l)| c == 0 || l != 0));
        }
    }

    #[test]
    fn random_bytes_never_panic(input in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _decoded = krapfli::decode(&input, &small_limits());
        if let Ok(stream) = krapfli::parse(&input, &small_limits()) {
            prop_assert!(krapfli::interpret(&stream, &small_limits()).is_ok());
        }
    }

    #[test]
    fn mutated_streams_never_panic(
        seed in any::<u64>(),
        flips in proptest::collection::vec((any::<usize>(), 0u8..8), 1..4),
    ) {
        let (stream, _) = ir_gen::stream(seed);
        let mut bytes = krapfli::serialize(&stream).unwrap();
        if bytes.is_empty() {
            return Ok(());
        }
        for (pos, bit) in flips {
            let len = bytes.len();
            bytes[pos % len] ^= 1 << bit;
        }
        let decoded = krapfli::decode(&bytes, &small_limits());
        let parsed = krapfli::parse(&bytes, &small_limits());
        prop_assert_eq!(decoded.is_ok(), parsed.is_ok());
        if let (Ok(out), Ok(ir)) = (decoded, parsed) {
            prop_assert!(krapfli::interpret(&ir, &small_limits()).unwrap() == out);
            let re = krapfli::serialize(&ir).unwrap();
            prop_assert!(krapfli::decode(&re, &Limits::default()).unwrap() == out);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Mutated streams: krapfli accepts exactly what the reference decoder
    /// accepts, with the same output.
    #[test]
    fn mutated_streams_agree_with_reference(
        seed in any::<u64>(),
        flips in proptest::collection::vec((any::<usize>(), 0u8..8), 1..3),
        truncate in proptest::option::of(any::<usize>()),
    ) {
        let (stream, _) = ir_gen::stream(seed);
        let mut bytes = krapfli::serialize(&stream).unwrap();
        for (pos, bit) in flips {
            let len = bytes.len();
            bytes[pos % len] ^= 1 << bit;
        }
        if let Some(t) = truncate {
            bytes.truncate(t % (bytes.len() + 1));
        }
        let ours = krapfli::decode(&bytes, &Limits::default()).ok();
        let theirs = common::ref_decompress(&bytes);
        prop_assert_eq!(ours.is_some(), theirs.is_some(), "accept/reject differs for {:02x?}", bytes);
        prop_assert_eq!(ours, theirs);
    }
}

/// Feature counts over generated streams.
#[derive(Default, Debug)]
struct Coverage {
    compressed: u32,
    uncompressed: u32,
    dictionary: u32,
    cache: u32,
    implicit: u32,
    multi_type_splits: u32,
    final_inserts: u32,
}

impl Coverage {
    fn add_block(&mut self, mb: &krapfli::ir::CompressedMetaBlock, window_bits: u8, start: usize) {
        use krapfli::ir::DistSymbol;
        self.compressed += 1;
        let splits = [&mb.literal_split, &mb.command_split, &mb.distance_split];
        self.multi_type_splits += splits.iter().filter(|s| s.num_types > 1).count() as u32;
        let mut pos = start as u64;
        let max_backward = (1u64 << window_bits) - 16;
        for c in &mb.commands {
            pos += u64::from(c.insert_len);
            match (c.copy_len, c.dist_symbol) {
                (0, _) => self.final_inserts += 1,
                (_, DistSymbol::Implicit) => self.implicit += 1,
                (_, DistSymbol::Cache(_)) => self.cache += 1,
                _ => {}
            }
            if c.copy_len != 0 && u64::from(c.distance) > pos.min(max_backward) {
                self.dictionary += 1;
            }
            pos += u64::from(c.copy_len);
        }
    }
}

#[test]
fn generator_covers_features() {
    let mut cov = Coverage::default();
    for seed in 0..300 {
        let (stream, _) = ir_gen::stream(seed);
        let (_, traces) = krapfli::interpret::execute(&stream, &Limits::default()).unwrap();
        for (mb, t) in stream.meta_blocks.iter().zip(&traces) {
            match mb {
                MetaBlock::Compressed(c) => cov.add_block(c, stream.window_bits, t.start),
                MetaBlock::Uncompressed(_) => cov.uncompressed += 1,
            }
        }
    }
    println!("{cov:?}");
    let all = [
        cov.compressed,
        cov.uncompressed,
        cov.dictionary,
        cov.cache,
        cov.implicit,
        cov.multi_type_splits,
        cov.final_inserts,
    ];
    assert!(all.iter().all(|&n| n > 10), "{cov:?}");
}
