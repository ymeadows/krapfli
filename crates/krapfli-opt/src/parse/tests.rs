// SPDX-License-Identifier: MIT
//! Unit tests of the parser entry points: segmented parses, frontiers from a
//! sliding finder window, empty dictionary words, and model predictions.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build small fixtures with `vec!` and sort and slice them directly"
)]
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::indexing_slicing
)]

use super::*;
use krapfli::Limits;
use krapfli::ir::{BlockSplit, Command, ContextMode, DistSymbol, DistanceParams, MetaBlock};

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

/// The first compressed meta-block of the reference quality 9 stream of `data`.
fn reference_block(data: &[u8]) -> (CompressedMetaBlock, u8) {
    let params = krapfli_cref::Params {
        quality: 9,
        lgwin: 18,
        ..krapfli_cref::Params::default()
    };
    let bytes = krapfli_cref::compress(data, &params).unwrap();
    let stream = krapfli::parse(&bytes, &Limits::unlimited()).unwrap();
    let mb = stream
        .meta_blocks
        .iter()
        .find_map(|b| match b {
            MetaBlock::Compressed(mb) => Some((**mb).clone()),
            MetaBlock::Uncompressed(_) => None,
        })
        .unwrap();
    (mb, stream.window_bits)
}

fn reparsed(
    mb: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    cfg: &ParseConfig,
    matches: MatchSource<'_>,
) -> (CompressedMetaBlock, Outcome) {
    let mut out = mb.clone();
    let inputs = SourcedInputs {
        start_cache: [4, 11, 15, 16],
        matches,
        dict: None,
    };
    let outcome = reparse_sourced(&mut out, env, cfg, &inputs).unwrap();
    let len = meta_block_len(&out, env).unwrap();
    verify::replay(&out, env, len, [4, 11, 15, 16]).unwrap();
    (out, outcome)
}

/// Small segments give valid parses close to the whole-block parse, and a
/// sliding finder window gives exactly the parse of a prebuilt table.
#[test]
fn segments_and_windows() {
    let data = text(40_000, 3);
    let (mb, window_bits) = reference_block(&data);
    let env = MetaBlockEnv {
        data: &data,
        start: 0,
        window_bits,
    };
    let len = meta_block_len(&mb, &env).unwrap();
    let config = Config::practical();
    let table = build_match_table(&env, len, config).unwrap();
    let base = ParseConfig::from_effort(&Effort { level: 1, seed: 0 });
    let whole = ParseConfig { segment: 0, ..base };
    let (_, full) = reparsed(&mb, &env, &whole, MatchSource::Table(&table));
    assert!(full.bits_after < full.bits_before);
    for segment in [1usize, 7, 300, 4096] {
        let cfg = ParseConfig { segment, ..base };
        let (a, out) = reparsed(&mb, &env, &cfg, MatchSource::Table(&table));
        let (b, _) = reparsed(&mb, &env, &cfg, MatchSource::Finder(config));
        assert_eq!(a, b, "segment {segment}");
        // Tiny segments lose context; from a few hundred bytes on the
        // parse is within 2% of the whole-block parse.
        let slack = if segment < 300 { 10 } else { 2 };
        assert!(
            out.bits_after * 100 <= full.bits_after * (100 + slack),
            "segment {segment}: {} vs {}",
            out.bits_after,
            full.bits_after
        );
    }
    let labels = ParseConfig {
        segment: 512,
        labels: 3,
        iterations: 2,
        ..base
    };
    let (a, _) = reparsed(&mb, &env, &labels, MatchSource::Table(&table));
    let (b, _) = reparsed(&mb, &env, &labels, MatchSource::Finder(config));
    assert_eq!(a, b);
}

/// A meta-block whose middle command copies an empty dictionary word.
fn empty_word_block() -> (CompressedMetaBlock, Vec<u8>) {
    let id = (0..krapfli::transform::NUM_TRANSFORMS)
        .find(|&id| krapfli::transform::transformed_len(4, id) == Some(0))
        .unwrap();
    // Window 10 bits; at position 2 the largest backward distance is 2.
    let distance = 2 + 1 + (id << krapfli::dictionary::size_bits(4).unwrap());
    let commands = vec![
        Command {
            insert_len: 2,
            copy_len: 4,
            distance,
            dist_symbol: DistSymbol::Explicit,
        },
        Command {
            insert_len: 1,
            copy_len: 0,
            distance: 0,
            dist_symbol: DistSymbol::Implicit,
        },
    ];
    let mb = CompressedMetaBlock {
        commands,
        literals: b"abc".to_vec(),
        distance_params: DistanceParams::default(),
        literal_split: BlockSplit::single(3),
        command_split: BlockSplit::single(2),
        distance_split: BlockSplit::single(1),
        context_modes: vec![ContextMode::Lsb6],
        literal_context_map: vec![0; 64],
        distance_context_map: vec![0; 4],
        codes: None,
    };
    (mb, b"abc".to_vec())
}

/// Regression: an empty transformed dictionary word is valid (the random
/// stream generator makes them); the replay used to reject it.
#[test]
fn empty_dictionary_word_replays() {
    let (mb, data) = empty_word_block();
    let stream = krapfli::ir::Stream {
        window_bits: 10,
        meta_blocks: vec![MetaBlock::Compressed(Box::new(mb.clone()))],
    };
    assert_eq!(
        krapfli::interpret(&stream, &Limits::unlimited()).unwrap(),
        data
    );
    let env = MetaBlockEnv {
        data: &data,
        start: 0,
        window_bits: 10,
    };
    let start = [4, 11, 15, 16];
    assert_eq!(meta_block_len(&mb, &env).unwrap(), 3);
    assert_eq!(end_cache(&mb, &env, start).unwrap(), start);
    let mut rebased = mb.clone();
    assert!(!rebase_start_cache(&mut rebased, &env, [1, 2, 3, 4]).unwrap());
    let table = build_match_table(&env, 3, Config::exact()).unwrap();
    let cfg = ParseConfig::from_effort(&Effort { level: 1, seed: 0 });
    let mut out = mb;
    let inputs = ParseInputs {
        start_cache: start,
        matches: &table,
        dict: None,
    };
    reparse_with(&mut out, &env, &cfg, &inputs).unwrap();
    end_cache(&out, &env, start).unwrap();
}

/// The model's prediction of a block's own parse is close to its exact cost.
#[test]
fn predictions_track_exact_costs() {
    let data = text(20_000, 9);
    let (mb, window_bits) = reference_block(&data);
    let env = MetaBlockEnv {
        data: &data,
        start: 0,
        window_bits,
    };
    let cfg = ParseConfig::from_effort(&Effort { level: 1, seed: 0 });
    let p = predict(&mb, &mb, &env, &cfg).unwrap();
    let exact = meta_block_cost(&mb, &env, &SerializeOptions::default()).unwrap();
    let pairs = [
        (p.literals, exact.literals),
        (p.commands, exact.commands + exact.command_extra),
        (p.distances, exact.distances + exact.distance_extra),
    ];
    for (predicted, actual) in pairs {
        let actual = actual as f64;
        assert!(predicted.is_finite() && predicted > 0.0);
        assert!(
            (predicted - actual).abs() <= 0.1 * actual + 64.0,
            "{predicted} vs {actual}"
        );
    }
}
