// SPDX-License-Identifier: MIT
//! Contract tests of the meta-block structure stage: merging and splitting
//! preserve the decoded bytes exactly, and the stage never makes a stream
//! larger.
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
    clippy::indexing_slicing,
    clippy::panic
)]

#[path = "parse_support/ir_gen.rs"]
mod ir_gen;

use krapfli::ir::{
    BlockSplit, Command, CompressedMetaBlock, ContextMode, DistSymbol, DistanceParams, MetaBlock,
    Stream,
};
use krapfli::{Limits, MetaBlockEnv};
use krapfli_opt::Effort;
use krapfli_opt::dict::DictIndex;
use krapfli_opt::meta::surgery::{merge, split};
use krapfli_opt::meta::{Stages, optimize, restructure};
use proptest::prelude::*;

fn decodes(stream: &Stream) -> Option<Vec<u8>> {
    krapfli::interpret(stream, &Limits::unlimited()).ok()
}

fn size(stream: &Stream) -> usize {
    krapfli::serialize(stream).unwrap().len()
}

fn compressed(stream: &Stream, i: usize) -> Option<&CompressedMetaBlock> {
    match stream.meta_blocks.get(i)? {
        MetaBlock::Compressed(mb) => Some(mb),
        MetaBlock::Uncompressed(_) => None,
    }
}

/// Replaces blocks `i` and `i + 1` by their merge, if both are compressed.
fn merged_at(stream: &Stream, i: usize) -> Option<Stream> {
    let m = merge(compressed(stream, i)?, compressed(stream, i + 1)?)?;
    let mut out = stream.clone();
    out.meta_blocks
        .splice(i..i + 2, [MetaBlock::Compressed(Box::new(m))]);
    Some(out)
}

/// Replaces block `i` by its two halves cut before command `at`.
fn split_at(stream: &Stream, i: usize, at: usize) -> Option<Stream> {
    let (_, traces) = krapfli::interpret::execute(stream, &Limits::unlimited()).ok()?;
    let env = MetaBlockEnv {
        data: &[],
        start: traces.get(i)?.start,
        window_bits: stream.window_bits,
    };
    let (l, r, _) = split(compressed(stream, i)?, at, &env)?;
    let mut out = stream.clone();
    out.meta_blocks.splice(
        i..=i,
        [
            MetaBlock::Compressed(Box::new(l)),
            MetaBlock::Compressed(Box::new(r)),
        ],
    );
    Some(out)
}

/// Splits block `i` at its first, middle, and last command; checks each
/// split and its re-merge. Returns the number of splits checked.
fn check_splits(stream: &Stream, data: &[u8], i: usize) -> usize {
    let n = compressed(stream, i).map_or(0, |mb| mb.commands.len());
    let mut count = 0;
    for at in [1, n / 2, n.saturating_sub(1)] {
        let Some(s) = split_at(stream, i, at) else {
            continue;
        };
        assert_eq!(decodes(&s).as_deref(), Some(data));
        let back = merged_at(&s, i).unwrap();
        assert_eq!(decodes(&back).as_deref(), Some(data));
        assert_eq!(
            compressed(&back, i).unwrap().commands,
            compressed(stream, i).unwrap().commands
        );
        count += 1;
    }
    count
}

/// Random valid streams (random windows down to 10 bits, dictionary
/// references, non-default distance parameters, many block types,
/// uncompressed neighbors, final insert-only commands).
#[test]
fn merge_and_split_preserve_bytes_on_random_streams() {
    let mut merges = 0;
    let mut splits = 0;
    for seed in 0..600u64 {
        let (stream, data) = ir_gen::stream(seed);
        for i in 0..stream.meta_blocks.len() {
            if let Some(m) = merged_at(&stream, i) {
                assert_eq!(decodes(&m).as_deref(), Some(&data[..]), "merge seed {seed}");
                merges += 1;
            }
            splits += check_splits(&stream, &data, i);
        }
    }
    assert!(
        merges > 100 && splits > 100,
        "{merges} merges, {splits} splits"
    );
}

fn cmd(insert_len: u32, copy_len: u32, distance: u32, dist_symbol: DistSymbol) -> Command {
    Command {
        insert_len,
        copy_len,
        distance,
        dist_symbol,
    }
}

fn block(commands: Vec<Command>, literals: &[u8], params: DistanceParams) -> CompressedMetaBlock {
    let explicit = commands
        .iter()
        .filter(|c| c.copy_len != 0 && c.dist_symbol != DistSymbol::Implicit)
        .count();
    CompressedMetaBlock {
        literal_split: BlockSplit::single(literals.len() as u32),
        command_split: BlockSplit::single(commands.len() as u32),
        distance_split: BlockSplit::single(explicit as u32),
        commands,
        literals: literals.to_vec(),
        distance_params: params,
        context_modes: vec![ContextMode::Utf8],
        literal_context_map: vec![0; 64],
        distance_context_map: vec![0; 4],
        codes: None,
    }
}

/// A final insert-only command fused into an implicit-distance command whose
/// longer insert no longer allows the implicit distance; the blocks use
/// different distance parameters.
#[test]
fn fused_tail_with_implicit_distance() {
    let a = block(
        vec![
            cmd(4, 4, 4, DistSymbol::Explicit),
            cmd(20, 0, 0, DistSymbol::Implicit),
        ],
        &[b"abcd".as_slice(), &[b'x'; 20]].concat(),
        DistanceParams::new(2, 8).unwrap(),
    );
    let b = block(
        vec![
            cmd(0, 4, 4, DistSymbol::Implicit),
            cmd(2, 6, 9, DistSymbol::Explicit),
        ],
        b"yz",
        DistanceParams::default(),
    );
    let stream = Stream {
        window_bits: 10,
        meta_blocks: vec![
            MetaBlock::Compressed(Box::new(a)),
            MetaBlock::Compressed(Box::new(b)),
        ],
    };
    let data = decodes(&stream).unwrap();
    let m = merged_at(&stream, 0).unwrap();
    assert_eq!(decodes(&m), Some(data));
    let mb = compressed(&m, 0).unwrap();
    assert_eq!(mb.commands.len(), 3);
    assert_eq!(mb.commands[1].insert_len, 20);
    assert_eq!(mb.commands[1].dist_symbol, DistSymbol::Cache(0));
    assert_eq!(mb.distance_split.total(), 3);
}

/// The whole stage keeps random streams decodable at several effort levels.
#[test]
fn restructure_keeps_random_streams_valid() {
    let dict = DictIndex::shared().unwrap();
    for seed in 0..120u64 {
        let (stream, data) = ir_gen::stream(seed);
        for level in [1, 3] {
            let effort = Effort { level, seed };
            let out = restructure(&stream, &data, &effort, dict).unwrap();
            assert_eq!(decodes(&out).as_deref(), Some(&data[..]), "seed {seed}");
        }
    }
}

fn reference(data: &[u8], lgwin: u8, lgblock: u8) -> Stream {
    let mut params = krapfli_cref::Params::new(11, lgwin).unwrap();
    params.lgblock = lgblock;
    let bytes = krapfli_cref::compress(data, &params).unwrap();
    krapfli::parse(&bytes, &Limits::unlimited()).unwrap()
}

/// Text-like bytes from a seed: words from a small vocabulary, so that the
/// reference encoder emits copies and dictionary references.
fn text(seed: u64, len: usize) -> Vec<u8> {
    const WORDS: [&str; 12] = [
        "the ",
        "brotli ",
        "window ",
        "meta-block ",
        "of ",
        "and ",
        "a ",
        "time ",
        "people ",
        "<div>",
        "{\"id\":",
        "\n",
    ];
    let mut rng = ir_gen::Rng::new(seed);
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        if rng.chance(10) {
            out.push(rng.range(0, 255) as u8);
        } else {
            out.extend_from_slice(WORDS[rng.range(0, 11) as usize].as_bytes());
        }
    }
    out.truncate(len);
    out
}

/// Small-window reference streams have several meta-blocks; merging every
/// adjacent pair and the full stage preserve the bytes.
#[test]
fn reference_streams_with_small_windows() {
    for (seed, lgwin) in [(1u64, 10u8), (2, 12), (3, 16)] {
        let data = text(seed, 200_000);
        let stream = reference(&data, lgwin, 16);
        assert!(stream.meta_blocks.len() > 1, "lgwin {lgwin}");
        let mut all = stream.clone();
        while all.meta_blocks.len() > 1 {
            all = merged_at(&all, 0).unwrap();
            assert_eq!(decodes(&all).as_deref(), Some(&data[..]));
        }
        let effort = Effort { level: 1, seed: 0 };
        let base = optimize(
            &stream,
            &data,
            &effort,
            Stages {
                structure: false,
                level_one_guard: false,
            },
        )
        .unwrap();
        let full = optimize(&stream, &data, &effort, Stages::default()).unwrap();
        assert_eq!(decodes(&full).as_deref(), Some(&data[..]));
        assert!(size(&full) <= size(&base), "lgwin {lgwin}");
    }
}

/// 1 MiB of consecutive little-endian u32 values.
fn counter() -> Vec<u8> {
    (0u32..262_144).flat_map(u32::to_le_bytes).collect()
}

/// A higher effort level is never larger than level 1.
#[test]
fn level_ten_never_larger_than_level_one() {
    let inputs = [
        counter(),
        text(7, 30_000),
        b"tiny".to_vec(),
        (0..5000u32).map(|i| (i * i % 251) as u8).collect(),
    ];
    for data in inputs {
        let stream = reference(&data, 22, 0);
        let one =
            krapfli_opt::optimize_stream(&stream, &data, &Effort { level: 1, seed: 0 }).unwrap();
        let ten = krapfli_opt::optimize_stream(&stream, &data, &Effort::default()).unwrap();
        assert_eq!(decodes(&ten).as_deref(), Some(&data[..]));
        assert!(size(&ten) <= size(&one), "{} > {}", size(&ten), size(&one));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Random data compressed by the reference encoder with tiny windows and
    /// small input blocks: merging all meta-blocks and splitting the result
    /// anywhere preserve the bytes.
    #[test]
    fn merge_all_then_split(seed in any::<u64>(), len in 1usize..60_000, lgwin in 10u8..=14, cut in 0usize..1000) {
        let data = text(seed, len);
        let stream = reference(&data, lgwin, 16);
        let mut all = stream;
        while all.meta_blocks.len() > 1 {
            match merged_at(&all, 0) {
                Some(m) => all = m,
                None => break,
            }
        }
        prop_assert_eq!(decodes(&all), Some(data.clone()));
        if let Some(mb) = compressed(&all, 0) {
            let at = mb.commands.len() * cut / 1000;
            if let Some(s) = split_at(&all, 0, at) {
                prop_assert_eq!(decodes(&s), Some(data.clone()));
            }
        }
    }
}
