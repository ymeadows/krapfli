// SPDX-License-Identifier: MIT
//! Contract tests of the entropy optimizer: the result decodes identically,
//! its exact cost never increases (and matches the reported outcome), the
//! input is untouched when nothing improves, and runs are deterministic.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build small fixtures with `vec!` and sort and slice them directly"
)]
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation
)]

#[path = "entropy_common/ir_gen.rs"]
mod ir_gen;

use krapfli::ir::{
    BlockSplit, Command, CompressedMetaBlock, ContextMode, DistSymbol, DistanceParams, MetaBlock,
    Stream,
};
use krapfli::{Limits, MetaBlockEnv};
use krapfli_opt::Effort;
use krapfli_opt::entropy::{
    Pass, Passes, exact_bits, optimize_commands, optimize_distance_params, optimize_distances,
    optimize_entropy, optimize_entropy_with, optimize_literals,
};
use proptest::prelude::*;

type PassFn = fn(
    &mut CompressedMetaBlock,
    &MetaBlockEnv<'_>,
    &Effort,
) -> Result<krapfli_opt::Outcome, krapfli_opt::Error>;

/// Runs `f` on every compressed meta-block of `stream` and checks the contract.
fn check_stream(stream: &Stream, expected: &[u8], effort: &Effort, f: PassFn) -> Stream {
    let (data, traces) = krapfli::interpret::execute(stream, &Limits::unlimited()).unwrap();
    assert_eq!(data, expected);
    let mut out = stream.clone();
    for (block, t) in out.meta_blocks.iter_mut().zip(&traces) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data: &data,
            start: t.start,
            window_bits: stream.window_bits,
        };
        let before = exact_bits(mb, &env).unwrap();
        let original = mb.clone();
        let outcome = f(mb, &env, effort).unwrap();
        let after = exact_bits(mb, &env).unwrap();
        assert_eq!(outcome.bits_before, before);
        assert_eq!(outcome.bits_after, after);
        assert!(after <= before, "cost grew: {before} -> {after}");
        if after == before {
            assert_eq!(*mb, original, "input not restored");
        }
    }
    assert_eq!(
        krapfli::interpret(&out, &Limits::unlimited()).unwrap(),
        expected
    );
    let bytes = krapfli::serialize(&out).unwrap();
    assert_eq!(
        krapfli::decode(&bytes, &Limits::default()).unwrap(),
        expected
    );
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn contract_holds(seed in any::<u64>(), level in prop::sample::select(vec![1u32, 10])) {
        let (stream, expected) = ir_gen::stream(seed);
        let effort = Effort { level, seed };
        let a = check_stream(&stream, &expected, &effort, optimize_entropy);
        let b = check_stream(&stream, &expected, &effort, optimize_entropy);
        prop_assert_eq!(a, b);
    }

    #[test]
    fn sub_passes_hold(seed in any::<u64>()) {
        let (stream, expected) = ir_gen::stream(seed);
        let effort = Effort { level: 1, seed };
        let passes: [PassFn; 4] = [
            optimize_literals,
            optimize_commands,
            optimize_distances,
            optimize_distance_params,
        ];
        for f in passes {
            check_stream(&stream, &expected, &effort, f);
        }
    }
}

#[test]
fn high_effort_on_random_streams() {
    for seed in 1..6u64 {
        let (stream, expected) = ir_gen::stream(seed * 7919);
        check_stream(
            &stream,
            &expected,
            &Effort { level: 100, seed },
            optimize_entropy,
        );
    }
}

#[test]
fn level_zero_changes_nothing() {
    let (stream, expected) = ir_gen::stream(42);
    let out = check_stream(
        &stream,
        &expected,
        &Effort { level: 0, seed: 0 },
        optimize_entropy,
    );
    assert_eq!(out, stream);
}

/// A meta-block of literals only, with a wasteful 64-tree literal context map.
fn literal_only(text: &[u8]) -> (Stream, Vec<u8>) {
    let n = text.len() as u32;
    let mb = CompressedMetaBlock {
        commands: vec![Command {
            insert_len: n,
            copy_len: 0,
            distance: 0,
            dist_symbol: DistSymbol::Implicit,
        }],
        literals: text.to_vec(),
        distance_params: DistanceParams::default(),
        literal_split: BlockSplit::single(n),
        command_split: BlockSplit::single(1),
        distance_split: BlockSplit::single(0),
        context_modes: vec![ContextMode::Msb6],
        literal_context_map: (0..64).collect(),
        distance_context_map: vec![0; 4],
        codes: None,
    };
    let stream = Stream {
        window_bits: 22,
        meta_blocks: vec![MetaBlock::Compressed(Box::new(mb))],
    };
    (stream, text.to_vec())
}

fn total_bits(stream: &Stream) -> u64 {
    krapfli::stream_bits(stream, &krapfli::SerializeOptions::default()).unwrap()
}

#[test]
fn wasteful_context_map_shrinks() {
    let text: Vec<u8> = b"the quick brown fox jumps over the lazy dog; "
        .iter()
        .copied()
        .cycle()
        .take(3000)
        .collect();
    let (stream, expected) = literal_only(&text);
    let out = check_stream(
        &stream,
        &expected,
        &Effort { level: 1, seed: 0 },
        optimize_literals,
    );
    assert!(total_bits(&out) < total_bits(&stream));
}

#[test]
fn split_found_for_two_regimes() {
    // Lowercase text followed by digits: two block types beat one.
    let mut text: Vec<u8> = (0..4000u32).map(|i| b'a' + (i * 7 % 26) as u8).collect();
    text.extend((0..4000u32).map(|i| b'0' + (i * 3 % 10) as u8));
    let (mut stream, expected) = literal_only(&text);
    if let MetaBlock::Compressed(mb) = &mut stream.meta_blocks[0] {
        mb.literal_context_map = vec![0; 64];
    }
    let out = check_stream(
        &stream,
        &expected,
        &Effort { level: 10, seed: 0 },
        optimize_literals,
    );
    let MetaBlock::Compressed(mb) = &out.meta_blocks[0] else {
        panic!("expected a compressed meta-block");
    };
    assert!(mb.literal_split.num_types >= 2);
    assert!(total_bits(&out) < total_bits(&stream));
}

#[test]
fn distance_params_improve_when_wasteful() {
    // Distances that are all multiples of 8 waste three extra bits each
    // under NPOSTFIX 0; NPOSTFIX 3 moves those bits into the symbol.
    let mut state = 12345u32;
    let mut literals: Vec<u8> = (0..2000)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 16) as u8
        })
        .collect();
    let mut out = literals.clone();
    let mut commands = Vec::new();
    for i in 0..400u32 {
        let lit = b'b' + (i % 20) as u8;
        literals.push(lit);
        out.push(lit);
        let distance = 8 * (1 + (i * 37) % 200);
        let start = out.len() - distance as usize;
        for k in 0..4 {
            let b = out[start + k];
            out.push(b);
        }
        commands.push(Command {
            insert_len: 1 + if i == 0 { 2000 } else { 0 },
            copy_len: 4,
            distance,
            dist_symbol: DistSymbol::Explicit,
        });
    }
    let n_lit = literals.len() as u32;
    let mb = CompressedMetaBlock {
        commands,
        literals,
        distance_params: DistanceParams::new(0, 0).unwrap(),
        literal_split: BlockSplit::single(n_lit),
        command_split: BlockSplit::single(400),
        distance_split: BlockSplit::single(400),
        context_modes: vec![ContextMode::Lsb6],
        literal_context_map: vec![0; 64],
        distance_context_map: vec![0; 4],
        codes: None,
    };
    let stream = Stream {
        window_bits: 22,
        meta_blocks: vec![MetaBlock::Compressed(Box::new(mb))],
    };
    let after = check_stream(
        &stream,
        &out,
        &Effort { level: 1, seed: 0 },
        optimize_distance_params,
    );
    let MetaBlock::Compressed(mb) = &after.meta_blocks[0] else {
        panic!("expected a compressed meta-block");
    };
    assert_eq!(mb.distance_params.npostfix, 3);
    assert!(total_bits(&after) + 400 * 2 < total_bits(&stream));
}

#[test]
fn ablation_switches_are_respected() {
    let (stream, expected) = ir_gen::stream(99);
    let none = |mb: &mut CompressedMetaBlock, env: &MetaBlockEnv<'_>, e: &Effort| {
        optimize_entropy_with(mb, env, e, Passes::none().with(Pass::Modes))
    };
    let out = check_stream(&stream, &expected, &Effort { level: 10, seed: 0 }, none);
    assert_eq!(out, stream);
}

#[test]
fn reference_q11_stream() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/conformance/google-brotli/alice29.txt"
    );
    let text = std::fs::read(path).unwrap();
    let data = &text[..40_000];
    let compressed = krapfli_cref::compress(data, &krapfli_cref::Params::default()).unwrap();
    let stream = krapfli::parse(&compressed, &Limits::default()).unwrap();
    for level in [1, 10] {
        let effort = Effort { level, seed: 3 };
        let a = check_stream(&stream, data, &effort, optimize_entropy);
        let b = check_stream(&stream, data, &effort, optimize_entropy);
        assert_eq!(a, b);
    }
}

#[test]
fn deterministic_at_high_effort() {
    let (stream, expected) = ir_gen::stream(2024);
    let effort = Effort {
        level: 1000,
        seed: 77,
    };
    let a = check_stream(&stream, &expected, &effort, optimize_entropy);
    let b = check_stream(&stream, &expected, &effort, optimize_entropy);
    assert_eq!(a, b);
}
