//! Exact serialized sizes of generated IR streams at every code effort.
//!
//! Each row is `(seed, generated stream, the same stream after serialize and parse)`. The
//! second form carries the prefix codes of the stream, so it exercises the kept-codes path.
//! A row lists the bit sizes for `Fast`, `Exact`, and `Search` effort, each with
//! `keep_codes` true then false, each with 0, 1, and 4 refine rounds. The sizes are what the
//! optimizing choices (symbol refinement, kept codes, block type orders, context map and
//! code searches) produce, so a change that picks a worse option shows up here, and a higher
//! effort must never be larger.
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
use krapfli::ir::{MetaBlock, PrefixCode, Stream};
use krapfli::prefix::CodeEffort;
use krapfli::{Limits, SerializeOptions, serialize_report};

type Row = [u64; 18];

const PINS: [(u64, Row, Row); 10] = [
    (
        2,
        [
            1703, 1699, 1699, 1703, 1699, 1699, 1695, 1691, 1691, 1695, 1691, 1691, 1681, 1681,
            1681, 1681, 1681, 1681,
        ],
        [
            1699, 1699, 1699, 1703, 1699, 1699, 1691, 1691, 1691, 1695, 1691, 1691, 1681, 1681,
            1681, 1681, 1681, 1681,
        ],
    ),
    (
        6,
        [
            3472, 3464, 3464, 3472, 3464, 3464, 3469, 3461, 3461, 3469, 3461, 3461, 3393, 3387,
            3387, 3393, 3387, 3387,
        ],
        [
            3464, 3464, 3464, 3472, 3464, 3464, 3461, 3461, 3461, 3469, 3461, 3461, 3393, 3387,
            3387, 3393, 3387, 3387,
        ],
    ),
    (
        8,
        [
            1205, 1199, 1199, 1205, 1199, 1199, 1200, 1194, 1194, 1200, 1194, 1194, 1162, 1162,
            1162, 1162, 1162, 1162,
        ],
        [
            1199, 1199, 1199, 1205, 1199, 1199, 1194, 1194, 1194, 1200, 1194, 1194, 1162, 1162,
            1162, 1162, 1162, 1162,
        ],
    ),
    (
        16,
        [
            1013, 1002, 1000, 1013, 1002, 1000, 1011, 1000, 998, 1011, 1000, 998, 956, 956, 956,
            956, 956, 956,
        ],
        [
            1000, 1000, 1000, 1013, 1002, 1000, 998, 998, 998, 1011, 1000, 998, 956, 956, 956, 956,
            956, 956,
        ],
    ),
    (
        26,
        [
            3888, 3872, 3872, 3888, 3872, 3872, 3878, 3870, 3870, 3878, 3870, 3870, 3795, 3795,
            3795, 3795, 3795, 3795,
        ],
        [
            3871, 3871, 3871, 3888, 3872, 3872, 3869, 3869, 3869, 3878, 3870, 3870, 3795, 3795,
            3795, 3795, 3795, 3795,
        ],
    ),
    (
        34,
        [
            3986, 3979, 3979, 3986, 3979, 3979, 3980, 3973, 3973, 3980, 3973, 3973, 3932, 3925,
            3925, 3932, 3925, 3925,
        ],
        [
            3979, 3979, 3979, 3986, 3979, 3979, 3973, 3973, 3973, 3980, 3973, 3973, 3932, 3925,
            3925, 3932, 3925, 3925,
        ],
    ),
    (
        38,
        [
            2212, 2204, 2202, 2212, 2204, 2202, 2207, 2199, 2197, 2207, 2199, 2197, 2145, 2145,
            2145, 2145, 2145, 2145,
        ],
        [
            2202, 2202, 2202, 2212, 2204, 2202, 2198, 2198, 2197, 2207, 2199, 2197, 2145, 2145,
            2145, 2145, 2145, 2145,
        ],
    ),
    (
        40,
        [
            3413, 3403, 3403, 3413, 3403, 3403, 3410, 3400, 3400, 3410, 3400, 3400, 3324, 3323,
            3323, 3324, 3323, 3323,
        ],
        [
            3403, 3403, 3403, 3413, 3403, 3403, 3400, 3400, 3400, 3410, 3400, 3400, 3324, 3323,
            3323, 3324, 3323, 3323,
        ],
    ),
    (
        56,
        [
            5905, 5904, 5904, 5905, 5904, 5904, 5899, 5898, 5898, 5899, 5898, 5898, 5825, 5825,
            5825, 5825, 5825, 5825,
        ],
        [
            5903, 5903, 5903, 5905, 5904, 5904, 5897, 5897, 5897, 5899, 5898, 5898, 5825, 5825,
            5825, 5825, 5825, 5825,
        ],
    ),
    (
        58,
        [
            1644, 1644, 1644, 1644, 1644, 1644, 1628, 1628, 1628, 1628, 1628, 1628, 1612, 1612,
            1612, 1612, 1612, 1612,
        ],
        [
            1644, 1644, 1644, 1644, 1644, 1644, 1628, 1628, 1628, 1628, 1628, 1628, 1612, 1612,
            1612, 1612, 1612, 1612,
        ],
    ),
];

fn row(stream: &Stream) -> Row {
    let mut out = [0u64; 18];
    let mut slots = out.iter_mut();
    for effort in [CodeEffort::Fast, CodeEffort::Exact, CodeEffort::Search] {
        for keep_codes in [true, false] {
            for refine_rounds in [0u8, 1, 4] {
                let opts = SerializeOptions {
                    keep_codes,
                    allow_uncompressed: true,
                    refine_rounds,
                    code_effort: effort,
                };
                let (_, reports) = serialize_report(stream, &opts).unwrap();
                *slots.next().unwrap() = reports.iter().map(|r| r.bits).sum();
            }
        }
    }
    out
}

#[test]
fn sizes_are_pinned() {
    for (seed, generated, parsed) in PINS {
        let (stream, _) = ir_gen::stream(seed);
        assert_eq!(row(&stream), generated, "seed {seed}, generated");
        let bytes = krapfli::serialize(&stream).unwrap();
        let reparsed = krapfli::parse(&bytes, &Limits::default()).unwrap();
        assert_eq!(row(&reparsed), parsed, "seed {seed}, parsed");
    }
}

#[test]
fn higher_effort_is_never_larger() {
    for seed in (1..=61u64).step_by(2) {
        let (stream, _) = ir_gen::stream(seed);
        let bytes = krapfli::serialize(&stream).unwrap();
        let reparsed = krapfli::parse(&bytes, &Limits::default()).unwrap();
        for st in [&stream, &reparsed] {
            let r = row(st);
            for (i, &bits) in r.iter().enumerate() {
                let (effort, rest) = (i / 6, i % 6);
                if effort > 0 {
                    let lower = r[(effort - 1) * 6 + rest];
                    assert!(bits <= lower, "seed {seed} column {i}: {bits} > {lower}");
                }
            }
        }
    }
}

fn alphabet_of(code: &PrefixCode) -> usize {
    match code {
        PrefixCode::Single(s) => usize::from(*s) + 1,
        PrefixCode::Lengths(l) => l.len(),
    }
}

#[test]
fn parsing_keeps_the_block_switch_codes() {
    let mut with_switch = 0;
    for seed in (1..=61u64).step_by(2) {
        let (stream, _) = ir_gen::stream(seed);
        let bytes = krapfli::serialize(&stream).unwrap();
        let parsed = krapfli::parse(&bytes, &Limits::default()).unwrap();
        for block in &parsed.meta_blocks {
            let MetaBlock::Compressed(mb) = block else {
                continue;
            };
            let codes = mb.codes.as_ref().unwrap();
            let sides = [
                (&mb.literal_split, &codes.literal_switch),
                (&mb.command_split, &codes.command_switch),
                (&mb.distance_split, &codes.distance_switch),
            ];
            for (split, switch) in sides {
                assert_eq!(switch.is_some(), split.num_types >= 2, "seed {seed}");
                if let Some(sw) = switch {
                    with_switch += 1;
                    assert!(alphabet_of(&sw.types) <= usize::from(split.num_types) + 2);
                    assert!(alphabet_of(&sw.counts) <= 26);
                }
            }
        }
    }
    assert!(with_switch > 5, "{with_switch}");
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// `(seed, FNV-1a digest of the strongest serialization)`. Equal-size plans can differ in their
/// bytes, so this pins which of them wins a tie.
const DIGESTS: [(u64, u64); 10] = [
    (2, 0xb2b0_3187_3586_f853),
    (6, 0xdd2d_a5a8_ac14_33aa),
    (8, 0xbbcf_0442_0aee_36f0),
    (16, 0xedd2_ee8e_ed5c_a549),
    (26, 0xe586_da91_eafb_1219),
    (34, 0x1e05_1c44_fa24_e995),
    (38, 0x44a7_47c4_d839_849d),
    (40, 0x3ee6_7e38_a48f_66a8),
    (56, 0x7699_245c_0d04_207e),
    (58, 0xee12_48df_f89c_b1b6),
];

#[test]
fn strongest_output_is_pinned_and_decodes() {
    for (seed, digest) in DIGESTS {
        let (stream, data) = ir_gen::stream(seed);
        let bytes = krapfli::serialize_with(&stream, &SerializeOptions::strongest()).unwrap();
        assert_eq!(fnv(&bytes), digest, "seed {seed}");
        assert_eq!(krapfli::decode(&bytes, &Limits::default()).unwrap(), data);
    }
}
