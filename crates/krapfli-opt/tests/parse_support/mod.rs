// SPDX-License-Identifier: MIT
//! Shared helpers of the parser tests.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build small fixtures with `vec!` and sort and slice them directly"
)]
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing
)]

pub(crate) mod ir_gen;

use krapfli::interpret::execute;
use krapfli::ir::{
    BlockSplit, Command, CompressedMetaBlock, ContextMode, DistSymbol, DistanceParams, MetaBlock,
    Stream,
};
use krapfli::{Limits, MetaBlockEnv, SerializeOptions, meta_block_cost};
use krapfli_lz::{Config, MatchTable};

/// Exact cost options used by the parser contract.
pub(crate) fn exact() -> SerializeOptions {
    SerializeOptions {
        keep_codes: false,
        ..SerializeOptions::default()
    }
}

/// A meta-block holding `bytes` as one insert-only command.
pub(crate) fn literal_block(bytes: &[u8]) -> CompressedMetaBlock {
    CompressedMetaBlock {
        commands: vec![Command {
            insert_len: bytes.len() as u32,
            copy_len: 0,
            distance: 0,
            dist_symbol: DistSymbol::Implicit,
        }],
        literals: bytes.to_vec(),
        distance_params: DistanceParams::default(),
        literal_split: BlockSplit::single(bytes.len() as u32),
        command_split: BlockSplit::single(1),
        distance_split: BlockSplit::single(0),
        context_modes: vec![ContextMode::Utf8],
        literal_context_map: vec![0; 64],
        distance_context_map: vec![0; 4],
        codes: None,
    }
}

/// An exact match table over all of `data` for a window.
pub(crate) fn table(data: &[u8], window_bits: u8) -> MatchTable {
    let config = Config {
        max_distance: (1usize << window_bits) - 16,
        ..Config::exact()
    };
    MatchTable::build(data, 0..data.len(), config).unwrap()
}

/// Exact cost of compressed meta-block `index` of `stream`.
pub(crate) fn block_cost(stream: &Stream, data: &[u8], index: usize) -> u64 {
    let (_, traces) = execute(stream, &Limits::unlimited()).unwrap();
    let MetaBlock::Compressed(mb) = &stream.meta_blocks[index] else {
        return 0;
    };
    let env = MetaBlockEnv {
        data,
        start: traces[index].start,
        window_bits: stream.window_bits,
    };
    meta_block_cost(mb, &env, &exact()).unwrap().total()
}

/// Asserts that `stream` decodes to `data`, also after serializing.
pub(crate) fn assert_decodes(stream: &Stream, data: &[u8]) {
    let out = krapfli::interpret(stream, &Limits::unlimited()).unwrap();
    assert_eq!(out, data, "interpreted output differs");
    let bytes = krapfli::serialize_with(stream, &exact()).unwrap();
    let back = krapfli::decode(&bytes, &Limits::unlimited()).unwrap();
    assert_eq!(back, data, "decoded output differs");
}

/// Small deterministic byte generator.
pub(crate) fn bytes(seed: u64, len: usize, alphabet: u32) -> Vec<u8> {
    let mut rng = ir_gen::Rng::new(seed);
    (0..len).map(|_| rng.range(0, alphabet - 1) as u8).collect()
}
