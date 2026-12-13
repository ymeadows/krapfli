// SPDX-License-Identifier: MIT
//! The entropy optimizer gives the same output for every thread limit.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

#[path = "entropy_common/ir_gen.rs"]
mod ir_gen;

use krapfli::ir::{MetaBlock, Stream};
use krapfli::{Limits, MetaBlockEnv};
use krapfli_opt::Effort;
use krapfli_opt::entropy::{EntropyOptions, Passes, optimize_entropy_opts};

/// Optimizes every compressed meta-block of `stream` with `threads` threads.
fn optimized(stream: &Stream, level: u32, threads: u32) -> Stream {
    let (data, traces) = krapfli::interpret::execute(stream, &Limits::unlimited()).unwrap();
    let mut out = stream.clone();
    let options = EntropyOptions {
        passes: Passes::all(),
        threads,
    };
    for (block, t) in out.meta_blocks.iter_mut().zip(&traces) {
        if let MetaBlock::Compressed(mb) = block {
            let env = MetaBlockEnv {
                data: &data,
                start: t.start,
                window_bits: stream.window_bits,
            };
            let effort = Effort { level, seed: 7 };
            optimize_entropy_opts(mb, &env, &effort, options).unwrap();
        }
    }
    out
}

/// A reference-encoder stream of a slice of a real text file.
fn real_stream(len: usize) -> Option<Stream> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../corpus/data/canterbury/alice29.txt"
    );
    let data = std::fs::read(path).ok()?;
    let data = data.get(..len.min(data.len()))?;
    let params = krapfli_cref::Params::default();
    let compressed = krapfli_cref::compress(data, &params).ok()?;
    let mut stream = krapfli::parse(&compressed, &Limits::default()).ok()?;
    for mb in &mut stream.meta_blocks {
        if let MetaBlock::Compressed(c) = mb {
            c.codes = None;
        }
    }
    Some(stream)
}

#[test]
fn thread_count_does_not_change_output_on_generated_streams() {
    for seed in 0..12u64 {
        let (stream, _) = ir_gen::stream(seed);
        for level in [1u32, 10, 60] {
            let one = optimized(&stream, level, 1);
            assert_eq!(
                one,
                optimized(&stream, level, 4),
                "seed {seed} level {level}"
            );
            assert_eq!(
                one,
                optimized(&stream, level, 0),
                "seed {seed} level {level}"
            );
        }
    }
}

#[test]
fn thread_count_does_not_change_output_on_real_text() {
    let Some(stream) = real_stream(40_000) else {
        return;
    };
    for level in [1u32, 10] {
        let one = optimized(&stream, level, 1);
        assert_eq!(one, optimized(&stream, level, 4), "level {level}");
        assert_eq!(one, optimized(&stream, level, 3), "level {level}");
    }
}
