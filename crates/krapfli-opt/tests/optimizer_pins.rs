// SPDX-License-Identifier: MIT
//! Exact results of the entropy optimizer and of the whole pipeline.
//!
//! The other tests of this crate check contracts (the output decodes, is never larger than the
//! input, is deterministic). These pin what the search finds, so that a change that makes the
//! result worse, or only different, shows up: the choices of each effort tier, the acceptance
//! comparisons of the searches, and the cost model terms all move the numbers below.
//!
//! The expected values are pins, not derivations: each was produced by running this code once.
//! A change that moves them must update them deliberately after checking that the new sizes are
//! not worse; the command line tool has an `OUTPUT_EPOCH` constant in
//! `crates/krapfli-cli/src/version.rs` to bump when its output changes. A pin that moves
//! without such a change is a regression.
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

#[path = "entropy_common/ir_gen.rs"]
mod ir_gen;

use krapfli::ir::{CompressedMetaBlock, DistSymbol, MetaBlock, Stream};
use krapfli::{Limits, MetaBlockEnv, SerializeOptions, serialize, serialize_with, stream_bits};
use krapfli_opt::entropy::{
    EntropyOptions, Pass, Passes, exact_bits, optimize_commands, optimize_distance_params,
    optimize_distances, optimize_entropy, optimize_entropy_opts, optimize_literals,
};
use krapfli_opt::{Effort, Options, optimize_stream, optimize_stream_with_options};

/// FNV-1a over a sequence of integers.
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn put(&mut self, v: u64) {
        self.0 ^= v;
        self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
    }

    fn block(&mut self, mb: &CompressedMetaBlock) {
        for c in &mb.commands {
            self.put(u64::from(c.insert_len));
            self.put(u64::from(c.copy_len));
            self.put(u64::from(c.distance));
            self.put(match c.dist_symbol {
                DistSymbol::Implicit => 0,
                DistSymbol::Explicit => 1,
                DistSymbol::Cache(k) => 2 + u64::from(k),
            });
        }
        for &b in &mb.literals {
            self.put(u64::from(b));
        }
        for l in [&mb.literal_split, &mb.command_split, &mb.distance_split] {
            self.put(u64::from(l.num_types));
            for (&t, &n) in l.types.iter().zip(&l.lengths) {
                self.put(u64::from(t) << 32 | u64::from(n));
            }
        }
        for &m in &mb.context_modes {
            self.put(m as u64);
        }
        for &m in mb
            .literal_context_map
            .iter()
            .chain(&mb.distance_context_map)
        {
            self.put(u64::from(m));
        }
        self.put(u64::from(mb.distance_params.npostfix));
        self.put(u64::from(mb.distance_params.ndirect));
    }
}

/// Runs the entropy optimizer on every compressed block of `stream`; returns the summed exact
/// bits before and after, and a digest of the optimized blocks.
fn entropy_run(stream: &Stream, effort: Effort, passes: Passes, threads: u32) -> (u64, u64, u64) {
    let (data, traces) = krapfli::interpret::execute(stream, &Limits::unlimited()).unwrap();
    let (mut before, mut after) = (0, 0);
    let mut digest = Fnv::new();
    for (block, trace) in stream.meta_blocks.iter().zip(&traces) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data: &data,
            start: trace.start,
            window_bits: stream.window_bits,
        };
        let mut out = (**mb).clone();
        let options = EntropyOptions { passes, threads };
        let outcome = optimize_entropy_opts(&mut out, &env, &effort, options).unwrap();
        assert_eq!(outcome.bits_after, exact_bits(&out, &env).unwrap());
        assert!(outcome.bits_after <= outcome.bits_before);
        if outcome.bits_after == outcome.bits_before {
            assert_eq!(out, **mb, "no gain must leave the block alone");
        }
        before += outcome.bits_before;
        after += outcome.bits_after;
        digest.block(&out);
    }
    (before, after, digest.0)
}

fn only(pass: Pass) -> Passes {
    let all = [
        Pass::Literals,
        Pass::Commands,
        Pass::Distances,
        Pass::DistanceParams,
    ];
    all.into_iter()
        .filter(|&p| p != pass)
        .fold(Passes::all(), Passes::without)
}

#[test]
fn entropy_results_are_pinned() {
    let settings: Vec<(String, u32, Passes)> = {
        let mut v: Vec<(String, u32, Passes)> = [0, 1, 4, 5, 49, 50]
            .into_iter()
            .map(|l| (format!("level {l}"), l, Passes::all()))
            .collect();
        for (name, pass) in [
            ("literals", Pass::Literals),
            ("commands", Pass::Commands),
            ("distances", Pass::Distances),
            ("distance params", Pass::DistanceParams),
        ] {
            v.push((format!("{name} only, level 5"), 5, only(pass)));
        }
        v.push((
            "no fresh, level 50".to_string(),
            50,
            Passes::all().without(Pass::Fresh),
        ));
        v
    };
    let mut actual = Vec::new();
    for seed in [2u64, 6, 16, 26, 40, 53, 102, 466] {
        let (stream, _) = ir_gen::stream(seed);
        for (name, level, passes) in &settings {
            let effort = Effort {
                level: *level,
                seed: 3,
            };
            let one = entropy_run(&stream, effort, *passes, 1);
            // The thread count never changes the result.
            assert_eq!(
                one,
                entropy_run(&stream, effort, *passes, 3),
                "seed {seed} {name}"
            );
            actual.push(format!(
                "({seed}, \"{name}\", {}, {}, {:#x}),",
                one.0, one.1, one.2
            ));
        }
    }
    assert!(
        actual.join("\n") == ENTROPY_PINS.join("\n"),
        "actual pins:\n{}",
        actual.join("\n")
    );
}

type PassFn = fn(
    &mut CompressedMetaBlock,
    &MetaBlockEnv<'_>,
    &Effort,
) -> Result<krapfli_opt::Outcome, krapfli_opt::Error>;

/// Like [`entropy_run`], through one of the convenience functions of the crate.
fn wrapper_run(stream: &Stream, effort: Effort, f: PassFn) -> (u64, u64, u64) {
    let (data, traces) = krapfli::interpret::execute(stream, &Limits::unlimited()).unwrap();
    let (mut before, mut after) = (0, 0);
    let mut digest = Fnv::new();
    for (block, trace) in stream.meta_blocks.iter().zip(&traces) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data: &data,
            start: trace.start,
            window_bits: stream.window_bits,
        };
        let mut out = (**mb).clone();
        let outcome = f(&mut out, &env, &effort).unwrap();
        before += outcome.bits_before;
        after += outcome.bits_after;
        digest.block(&out);
    }
    (before, after, digest.0)
}

/// Each convenience function runs exactly its own set of passes.
#[test]
fn entropy_wrappers_run_their_passes() {
    let wrappers: [(&str, PassFn, Passes); 5] = [
        ("all", optimize_entropy, Passes::all()),
        ("literals", optimize_literals, only(Pass::Literals)),
        ("commands", optimize_commands, only(Pass::Commands)),
        ("distances", optimize_distances, only(Pass::Distances)),
        (
            "distance params",
            optimize_distance_params,
            only(Pass::DistanceParams),
        ),
    ];
    let mut differing = 0;
    for seed in [2u64, 16, 26, 40] {
        let (stream, _) = ir_gen::stream(seed);
        let effort = Effort { level: 5, seed: 3 };
        let all = entropy_run(&stream, effort, Passes::all(), 1);
        for (name, f, passes) in wrappers {
            let want = entropy_run(&stream, effort, passes, 1);
            assert_eq!(wrapper_run(&stream, effort, f), want, "seed {seed} {name}");
            differing += usize::from(want != all);
        }
    }
    // The pass sets are not all the same as running everything.
    assert!(differing >= 8, "{differing}");
}

/// A 20 KB input of several kinds of content: text, little-endian counters, and bytes of a
/// small alphabet, so that the best block splits and context maps are not trivial.
fn varied_input() -> Vec<u8> {
    let mut data = text(7000, 31);
    data.extend((0u32..1500).flat_map(|i| (i * 7).to_le_bytes()));
    data.extend(noise(3000, 5).into_iter().map(|b| b'a' + b % 6));
    data.extend(text(4000, 32));
    data.extend(noise(1500, 9));
    data
}

/// A 23 KB input of text, counters, a small alphabet, and noise: the from-scratch literal
/// context map clustering that ends an entropy run at level 5 and up finds a smaller context map
/// than the earlier search steps on it (36797 bits instead of 38073).
fn clustered_input() -> Vec<u8> {
    let u = 7usize;
    let mut data = text(1500 + 700 * u, 58);
    data.extend((0u32..120 * 7).flat_map(|i| (i * 14).to_le_bytes()));
    data.extend(noise(500 * u, 32).into_iter().map(|b| b'a' + b % 10));
    data.extend(text(500 * u, 59));
    data.extend(noise(100 * u, 36));
    data.extend((0..800u32 * 7).map(|i| ((i * i * 28) >> 3) as u8));
    data
}

/// The entropy optimizer on re-parsed realistic blocks, at several tiers and pass sets.
#[test]
fn entropy_results_on_realistic_blocks_are_pinned() {
    let all = [
        (1, Passes::all()),
        (4, Passes::all()),
        (5, Passes::all()),
        (49, Passes::all()),
        (50, Passes::all()),
        (5, only(Pass::Literals)),
        (50, only(Pass::Commands)),
        (50, only(Pass::Distances)),
        (50, only(Pass::DistanceParams)),
    ];
    let mut actual = Vec::new();
    for (name, data, settings) in [
        ("varied", varied_input(), &all[..]),
        ("clustered", clustered_input(), &all[2..3]),
    ] {
        let stream = reference(&data);
        let (out, traces) = krapfli::interpret::execute(&stream, &Limits::unlimited()).unwrap();
        assert_eq!(out, data);
        let (Some(MetaBlock::Compressed(first)), Some(trace)) =
            (stream.meta_blocks.first(), traces.first())
        else {
            panic!("expected a compressed meta-block");
        };
        let env = MetaBlockEnv {
            data: &out,
            start: trace.start,
            window_bits: stream.window_bits,
        };
        let mut seed_block: CompressedMetaBlock = (**first).clone();
        seed_block.codes = None;
        let len = krapfli_opt::parse::meta_block_len(&seed_block, &env).unwrap();
        let table =
            krapfli_opt::parse::build_match_table(&env, len, krapfli_lz::Config::practical())
                .unwrap();
        let inputs = krapfli_opt::parse::ParseInputs {
            start_cache: [4, 11, 15, 16],
            matches: &table,
            dict: None,
        };
        let cfg = krapfli_opt::parse::ParseConfig::from_effort(&Effort { level: 1, seed: 0 });
        krapfli_opt::parse::reparse_with(&mut seed_block, &env, &cfg, &inputs).unwrap();
        for (i, &(level, passes)) in settings.iter().enumerate() {
            let mut mb = seed_block.clone();
            let effort = Effort { level, seed: 7 };
            let options = EntropyOptions { passes, threads: 2 };
            let outcome = optimize_entropy_opts(&mut mb, &env, &effort, options).unwrap();
            let mut digest = Fnv::new();
            digest.block(&mb);
            actual.push(format!(
                "(\"{name}\", {i}, {level}, {}, {}, {:#x}),",
                outcome.bits_before, outcome.bits_after, digest.0
            ));
        }
    }
    assert!(
        actual.join("\n") == REALISTIC_ENTROPY_PINS.join("\n"),
        "actual pins:\n{}",
        actual.join("\n")
    );
}

const REALISTIC_ENTROPY_PINS: &[&str] = &[
    "(\"varied\", 0, 1, 48609, 45334, 0x74913f6333ad338b),",
    "(\"varied\", 1, 4, 48609, 45334, 0x74913f6333ad338b),",
    "(\"varied\", 2, 5, 48609, 45285, 0x110fed0ddf146c5e),",
    "(\"varied\", 3, 49, 48609, 45285, 0x110fed0ddf146c5e),",
    "(\"varied\", 4, 50, 48609, 43769, 0x37b9dc432f988d78),",
    "(\"varied\", 5, 5, 48609, 47630, 0xbe4f32f6b1196ffb),",
    "(\"varied\", 6, 50, 48609, 46421, 0xd8735c3a6e29057a),",
    "(\"varied\", 7, 50, 48609, 48454, 0xe7d87823bd4b1cda),",
    "(\"varied\", 8, 50, 48609, 48467, 0x5e40b9f9c8dfbd63),",
    "(\"clustered\", 0, 5, 41573, 36797, 0x56a63f9d0ce69e7b),",
];

const ENTROPY_PINS: &[&str] = &[
    "(2, \"level 0\", 1570, 1570, 0x79081391bffc6bb4),",
    "(2, \"level 1\", 1570, 1020, 0x9da6d68656433a7b),",
    "(2, \"level 4\", 1570, 1020, 0x9da6d68656433a7b),",
    "(2, \"level 5\", 1570, 1018, 0x9d9c8c86563a6838),",
    "(2, \"level 49\", 1570, 1018, 0x9d9c8c86563a6838),",
    "(2, \"level 50\", 1570, 1018, 0x9d9c8c86563a6838),",
    "(2, \"literals only, level 5\", 1570, 1204, 0xb76b4dfd65603d5c),",
    "(2, \"commands only, level 5\", 1570, 1517, 0xcd4bd1de9651e5f6),",
    "(2, \"distances only, level 5\", 1570, 1467, 0xa3163623764218cc),",
    "(2, \"distance params only, level 5\", 1570, 1437, 0x18c4ded365023778),",
    "(2, \"no fresh, level 50\", 1570, 1018, 0x9d9c8c86563a6838),",
    "(6, \"level 0\", 3464, 3464, 0x96dbae22beac5fb3),",
    "(6, \"level 1\", 3464, 2558, 0x7d59b3b01ca39b),",
    "(6, \"level 4\", 3464, 2558, 0x7d59b3b01ca39b),",
    "(6, \"level 5\", 3464, 2558, 0x7d59b3b01ca39b),",
    "(6, \"level 49\", 3464, 2558, 0x7d59b3b01ca39b),",
    "(6, \"level 50\", 3464, 2558, 0x7d59b3b01ca39b),",
    "(6, \"literals only, level 5\", 3464, 2946, 0xdb4b952a19da9f12),",
    "(6, \"commands only, level 5\", 3464, 3313, 0x34a2b4e0d6bd43c3),",
    "(6, \"distances only, level 5\", 3464, 3272, 0xd2b324b3e5f4828b),",
    "(6, \"distance params only, level 5\", 3464, 3227, 0x1805d1b2336d3196),",
    "(6, \"no fresh, level 50\", 3464, 2558, 0x7d59b3b01ca39b),",
    "(16, \"level 0\", 1000, 1000, 0xb1f63d91dfcb34f),",
    "(16, \"level 1\", 1000, 880, 0xb0b509c409e899dd),",
    "(16, \"level 4\", 1000, 880, 0xb0b509c409e899dd),",
    "(16, \"level 5\", 1000, 880, 0xb0b509c409e899dd),",
    "(16, \"level 49\", 1000, 880, 0xb0b509c409e899dd),",
    "(16, \"level 50\", 1000, 880, 0xb0b509c409e899dd),",
    "(16, \"literals only, level 5\", 1000, 919, 0xee94f37a8801ee8f),",
    "(16, \"commands only, level 5\", 1000, 961, 0x712290c7b6951b7d),",
    "(16, \"distances only, level 5\", 1000, 1000, 0xb1f63d91dfcb34f),",
    "(16, \"distance params only, level 5\", 1000, 1000, 0xb1f63d91dfcb34f),",
    "(16, \"no fresh, level 50\", 1000, 880, 0xb0b509c409e899dd),",
    "(26, \"level 0\", 3833, 3833, 0xf0a49b021c9f7b1c),",
    "(26, \"level 1\", 3833, 2963, 0x63f0b4a112acd63e),",
    "(26, \"level 4\", 3833, 2963, 0x63f0b4a112acd63e),",
    "(26, \"level 5\", 3833, 2963, 0x63f0b4a112acd63e),",
    "(26, \"level 49\", 3833, 2963, 0x63f0b4a112acd63e),",
    "(26, \"level 50\", 3833, 2963, 0x63f0b4a112acd63e),",
    "(26, \"literals only, level 5\", 3833, 3228, 0xbd02455560bfb632),",
    "(26, \"commands only, level 5\", 3833, 3761, 0xe4c0779d792e9828),",
    "(26, \"distances only, level 5\", 3833, 3685, 0x1eec4450e2dccd93),",
    "(26, \"distance params only, level 5\", 3833, 3640, 0xa85d1fea92468ade),",
    "(26, \"no fresh, level 50\", 3833, 2963, 0x63f0b4a112acd63e),",
    "(40, \"level 0\", 3403, 3403, 0x239b502856c40831),",
    "(40, \"level 1\", 3403, 2464, 0x71fba36b5efbc599),",
    "(40, \"level 4\", 3403, 2464, 0x71fba36b5efbc599),",
    "(40, \"level 5\", 3403, 2454, 0x71ff0d6b5efeaf8e),",
    "(40, \"level 49\", 3403, 2454, 0x71ff0d6b5efeaf8e),",
    "(40, \"level 50\", 3403, 2454, 0x71ff0d6b5efeaf8e),",
    "(40, \"literals only, level 5\", 3403, 2746, 0x4414c7e74b7041a1),",
    "(40, \"commands only, level 5\", 3403, 3311, 0x5ebd3630c21eece8),",
    "(40, \"distances only, level 5\", 3403, 3239, 0x66724ac9ba7073a3),",
    "(40, \"distance params only, level 5\", 3403, 3203, 0xcebbda072280b1bb),",
    "(40, \"no fresh, level 50\", 3403, 2454, 0x71ff0d6b5efeaf8e),",
    "(53, \"level 0\", 0, 0, 0xcbf29ce484222325),",
    "(53, \"level 1\", 0, 0, 0xcbf29ce484222325),",
    "(53, \"level 4\", 0, 0, 0xcbf29ce484222325),",
    "(53, \"level 5\", 0, 0, 0xcbf29ce484222325),",
    "(53, \"level 49\", 0, 0, 0xcbf29ce484222325),",
    "(53, \"level 50\", 0, 0, 0xcbf29ce484222325),",
    "(53, \"literals only, level 5\", 0, 0, 0xcbf29ce484222325),",
    "(53, \"commands only, level 5\", 0, 0, 0xcbf29ce484222325),",
    "(53, \"distances only, level 5\", 0, 0, 0xcbf29ce484222325),",
    "(53, \"distance params only, level 5\", 0, 0, 0xcbf29ce484222325),",
    "(53, \"no fresh, level 50\", 0, 0, 0xcbf29ce484222325),",
    "(102, \"level 0\", 1447, 1447, 0x66bdb1202e7f853e),",
    "(102, \"level 1\", 1447, 1368, 0x37e642715d26caf2),",
    "(102, \"level 4\", 1447, 1368, 0x37e642715d26caf2),",
    "(102, \"level 5\", 1447, 1367, 0x37e644715d26ce58),",
    "(102, \"level 49\", 1447, 1367, 0x37e644715d26ce58),",
    "(102, \"level 50\", 1447, 1367, 0x37e644715d26ce58),",
    "(102, \"literals only, level 5\", 1447, 1447, 0x66bdb1202e7f853e),",
    "(102, \"commands only, level 5\", 1447, 1447, 0x66bdb1202e7f853e),",
    "(102, \"distances only, level 5\", 1447, 1378, 0x37e992715d2988b9),",
    "(102, \"distance params only, level 5\", 1447, 1367, 0x37e644715d26ce58),",
    "(102, \"no fresh, level 50\", 1447, 1367, 0x37e644715d26ce58),",
    "(466, \"level 0\", 4980, 4980, 0xea5345b9b930ef9b),",
    "(466, \"level 1\", 4980, 3971, 0x61903917af6c87ff),",
    "(466, \"level 4\", 4980, 3971, 0x61903917af6c87ff),",
    "(466, \"level 5\", 4980, 3953, 0x5ee26e297ff498fd),",
    "(466, \"level 49\", 4980, 3953, 0x5ee26e297ff498fd),",
    "(466, \"level 50\", 4980, 3953, 0x5ee26b297ff493e4),",
    "(466, \"literals only, level 5\", 4980, 4253, 0xdfe1a7c7b3f745ea),",
    "(466, \"commands only, level 5\", 4980, 4887, 0x868ec5d552f7376),",
    "(466, \"distances only, level 5\", 4980, 4848, 0x23a83aecc13d1b03),",
    "(466, \"distance params only, level 5\", 4980, 4773, 0x4fe7728e4db3ba5),",
    "(466, \"no fresh, level 50\", 4980, 3953, 0x5ee26b297ff493e4),",
];

/// Text-like bytes with near and far repeats.
fn text(len: usize, seed: u32) -> Vec<u8> {
    const WORDS: [&[u8]; 8] = [
        b"the ",
        b"parser ",
        b"segment ",
        b"of ",
        b"window ",
        b"0123",
        b"\n",
        b"{\"a\":1}",
    ];
    let mut out = Vec::with_capacity(len);
    let mut x = seed | 1;
    while out.len() < len {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let k = (x >> 16) as usize;
        if k.is_multiple_of(7) {
            out.push((k >> 3) as u8);
        } else {
            out.extend_from_slice(WORDS[k % WORDS.len()]);
        }
    }
    out.truncate(len);
    out
}

fn noise(len: usize, seed: u32) -> Vec<u8> {
    let mut x = seed | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 8) as u8
        })
        .collect()
}

/// Three small deterministic inputs: text-like, repetitive, and mixed.
fn inputs() -> Vec<(&'static str, Vec<u8>)> {
    let repetitive: Vec<u8> = b"abcabcabd-the-quick-brown-fox-0123456789\n"
        .iter()
        .copied()
        .cycle()
        .take(3000)
        .collect();
    let mut mixed = text(1200, 21);
    mixed.extend(noise(500, 3));
    mixed.extend_from_within(100..700);
    mixed.extend(text(700, 22));
    vec![
        ("text", text(3000, 7)),
        ("repetitive", repetitive),
        ("mixed", mixed),
    ]
}

fn reference(data: &[u8]) -> Stream {
    let params = krapfli_cref::Params::new(9, 18).unwrap();
    let bytes = krapfli_cref::compress(data, &params).unwrap();
    krapfli::parse(&bytes, &Limits::unlimited()).unwrap()
}

fn digest_bytes(bytes: &[u8]) -> u64 {
    let mut h = Fnv::new();
    for &b in bytes {
        h.put(u64::from(b));
    }
    h.0
}

#[test]
fn pipeline_results_are_pinned() {
    let mut actual = Vec::new();
    for (name, data) in inputs() {
        let seed = reference(&data);
        let before = stream_bits(&seed, &SerializeOptions::default()).unwrap();
        // The top tiers are slow on repetitive data, so only some inputs reach them.
        let levels: &[u32] = match name {
            "text" => &[1, 2, 5, 10, 11, 100, 101],
            "mixed" => &[1, 2, 5, 10, 11],
            _ => &[1, 2, 5, 10],
        };
        for &level in levels {
            let effort = Effort { level, seed: 0 };
            let out = optimize_stream(&seed, &data, &effort).unwrap();
            let bytes = serialize(&out).unwrap();
            assert_eq!(krapfli::decode(&bytes, &Limits::default()).unwrap(), data);
            let bits = stream_bits(&out, &SerializeOptions::default()).unwrap();
            assert!(bits <= before);
            actual.push(format!(
                "(\"{name}\", {level}, {before}, {bits}, {:#x}),",
                digest_bytes(&bytes)
            ));
        }
    }
    assert!(
        actual.join("\n") == PIPELINE_PINS.join("\n"),
        "actual pins:\n{}",
        actual.join("\n")
    );
}

const PIPELINE_PINS: &[&str] = &[
    "(\"text\", 1, 5432, 5136, 0xff8d5dbaebd9d094),",
    "(\"text\", 2, 5432, 5096, 0x87d577be563f9ac3),",
    "(\"text\", 5, 5432, 5096, 0x87d577be563f9ac3),",
    "(\"text\", 10, 5432, 5096, 0x87d577be563f9ac3),",
    "(\"text\", 11, 5432, 5096, 0x87d577be563f9ac3),",
    "(\"text\", 100, 5432, 5096, 0x87d577be563f9ac3),",
    "(\"text\", 101, 5432, 5096, 0x87d577be563f9ac3),",
    "(\"repetitive\", 1, 392, 384, 0x149da92de1957164),",
    "(\"repetitive\", 2, 392, 384, 0x149da92de1957164),",
    "(\"repetitive\", 5, 392, 384, 0x149da92de1957164),",
    "(\"repetitive\", 10, 392, 384, 0x149da92de1957164),",
    "(\"mixed\", 1, 8056, 7864, 0x6789c33e52aa070a),",
    "(\"mixed\", 2, 8056, 7864, 0x6789c33e52aa070a),",
    "(\"mixed\", 5, 8056, 7864, 0x6789c33e52aa070a),",
    "(\"mixed\", 10, 8056, 7864, 0x6789c33e52aa070a),",
    "(\"mixed\", 11, 8056, 7856, 0x2ba52a2a3892f8e0),",
];

/// A memory budget changes how the work is done, never the result.
#[test]
fn memory_budgets_do_not_change_the_pipeline_result() {
    let (_, data) = inputs().remove(0);
    let seed = reference(&data);
    let effort = Effort { level: 10, seed: 0 };
    let want = serialize(&optimize_stream(&seed, &data, &effort).unwrap()).unwrap();
    let need = krapfli_opt::memory_need(data.len(), 10);
    for memory in [need, need / 2, krapfli_opt::MEMORY_SLACK + (1 << 20)] {
        let options = Options {
            memory_bytes: Some(memory),
            ..Options::default()
        };
        let got = optimize_stream_with_options(&seed, &data, &effort, &options).unwrap();
        assert!(!got.stopped);
        assert_eq!(serialize(&got.stream).unwrap(), want, "memory {memory}");
    }
}

/// Prefix codes kept in a meta-block never count in the costs the optimizers compare: the
/// entropy and parse outcomes use the cost with the codes rebuilt, as `exact_bits` does.
#[test]
fn kept_codes_do_not_count_in_exact_costs() {
    let rebuilt = SerializeOptions {
        keep_codes: false,
        ..SerializeOptions::default()
    };
    let kept = SerializeOptions {
        keep_codes: true,
        ..SerializeOptions::default()
    };
    let mut checked = 0;
    for seed in 1..=61u64 {
        let (generated, _) = ir_gen::stream(seed);
        // Codes from a serialization without refinement are not the best ones.
        let plain = SerializeOptions {
            keep_codes: false,
            refine_rounds: 0,
            ..SerializeOptions::default()
        };
        let bytes = serialize_with(&generated, &plain).unwrap();
        let mut stream = krapfli::parse(&bytes, &Limits::default()).unwrap();
        let (data, traces) = krapfli::interpret::execute(&stream, &Limits::unlimited()).unwrap();
        let compressed = stream
            .meta_blocks
            .iter()
            .filter(|b| matches!(b, MetaBlock::Compressed(_)))
            .count();
        let Some((mb, trace)) = stream
            .meta_blocks
            .iter()
            .zip(&traces)
            .find_map(|(b, t)| match b {
                MetaBlock::Compressed(mb) => Some((mb, t)),
                MetaBlock::Uncompressed(_) => None,
            })
        else {
            continue;
        };
        let env = MetaBlockEnv {
            data: &data,
            start: trace.start,
            window_bits: stream.window_bits,
        };
        let cost = |opts| krapfli::meta_block_cost(mb, &env, opts).unwrap().total();
        if compressed != 1 || mb.codes.is_none() || cost(&kept) == cost(&rebuilt) {
            continue;
        }
        checked += 1;
        let want = cost(&rebuilt);
        let mut copy = (**mb).clone();
        let len = trace.end - trace.start;
        assert_eq!(exact_bits(&copy, &env).unwrap(), want);
        let effort = Effort { level: 0, seed: 0 };
        let options = EntropyOptions::default();
        let outcome = optimize_entropy_opts(&mut copy, &env, &effort, options).unwrap();
        assert_eq!((outcome.bits_before, outcome.bits_after), (want, want));
        let table =
            krapfli_opt::parse::build_match_table(&env, len, krapfli_lz::Config::practical())
                .unwrap();
        let cfg = krapfli_opt::parse::ParseConfig::from_effort(&Effort { level: 1, seed: 0 });
        let outcome =
            krapfli_opt::parse::reparse_stream(&mut stream, &data, &cfg, &table, None).unwrap();
        assert_eq!(outcome.bits_before, want);
    }
    assert!(checked >= 3, "only {checked} streams kept distinct codes");
}
