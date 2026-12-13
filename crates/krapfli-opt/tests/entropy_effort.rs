// SPDX-License-Identifier: MIT
//! Regression: a higher effort level must not miss a block split a lower
//! level finds. On a stream of consecutive 32-bit counters (reference
//! encoder, then a level-1 re-parse), level 1 finds a 4-type command split
//! that once was out of reach of levels 5 and up, whose fresh splits were
//! always Lloyd-refined.
#![allow(clippy::unwrap_used)]

use krapfli::ir::{CompressedMetaBlock, MetaBlock};
use krapfli::{Limits, MetaBlockEnv};
use krapfli_opt::Effort;
use krapfli_opt::entropy::{exact_bits, optimize_commands};
use krapfli_opt::parse::{
    ParseConfig, ParseInputs, build_match_table, meta_block_len, reparse_with,
};

/// Little-endian consecutive `u32` values.
fn counters(count: u32) -> Vec<u8> {
    (0..count).flat_map(u32::to_le_bytes).collect()
}

#[test]
fn higher_effort_finds_the_command_split_of_level_one() {
    let data = counters(1 << 18);
    let params = krapfli_cref::Params::new(11, 22).unwrap();
    let compressed = krapfli_cref::compress(&data, &params).unwrap();
    let stream = krapfli::parse(&compressed, &Limits::default()).unwrap();
    let (out, traces) = krapfli::interpret::execute(&stream, &Limits::unlimited()).unwrap();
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
    let mut mb: CompressedMetaBlock = (**first).clone();
    mb.codes = None;
    let len = meta_block_len(&mb, &env).unwrap();
    let table = build_match_table(&env, len, krapfli_lz::Config::practical()).unwrap();
    let inputs = ParseInputs {
        start_cache: [4, 11, 15, 16],
        matches: &table,
        dict: None,
    };
    let cfg = ParseConfig::from_effort(&Effort { level: 1, seed: 0 });
    reparse_with(&mut mb, &env, &cfg, &inputs).unwrap();
    let bits_at = |level: u32| -> u64 {
        let mut m = mb.clone();
        optimize_commands(&mut m, &env, &Effort { level, seed: 0 }).unwrap();
        exact_bits(&m, &env).unwrap()
    };
    let one = bits_at(1);
    for level in [5u32, 10, 60] {
        let bits = bits_at(level);
        assert!(bits <= one, "level {level}: {bits} bits > level 1: {one}");
    }
}
