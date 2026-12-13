// SPDX-License-Identifier: MIT
//! The structure stage splits a meta-block whose halves have very different
//! statistics when that is cheaper, and keeps the bytes and exact cost
//! contract while doing so.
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

use krapfli::Limits;
use krapfli::ir::Stream;
use krapfli_opt::Effort;
use krapfli_opt::dict::DictIndex;
use krapfli_opt::meta::restructure;

fn reference(data: &[u8]) -> Stream {
    let params = krapfli_cref::Params::new(11, 22).unwrap();
    let bytes = krapfli_cref::compress(data, &params).unwrap();
    krapfli::parse(&bytes, &Limits::unlimited()).unwrap()
}

fn size(stream: &Stream) -> usize {
    krapfli::serialize(stream).unwrap().len()
}

fn regimes(kind: u32, n: usize) -> Vec<u8> {
    let mut rng = ir_gen::Rng::new(77);
    let mut out = Vec::new();
    let words: [&[u8]; 6] = [b"the ", b"and ", b"brotli ", b"<div>", b"of ", b"\n"];
    let part = |out: &mut Vec<u8>, k: u32, rng: &mut ir_gen::Rng| match k % 4 {
        0 => {
            while !out.len().is_multiple_of(n) || out.is_empty() {
                out.extend_from_slice(words[rng.range(0, 5) as usize]);
            }
        }
        1 => out.extend((0..n).map(|_| rng.range(0, 255) as u8)),
        2 => out.extend(
            (0u32..)
                .flat_map(u32::to_le_bytes)
                .skip(4 * rng.range(0, 99999) as usize)
                .take(n),
        ),
        _ => out.extend(std::iter::repeat_n(7u8, n)),
    };
    for k in 0..4 {
        part(&mut out, kind + k, &mut rng);
    }
    out
}

/// Every plan band splits the mixed input into more meta-blocks that decode
/// to the same bytes and serialize strictly smaller than the single block.
#[test]
fn mixed_regimes_are_split_at_every_effort_band() {
    let dict = DictIndex::shared().unwrap();
    for kind in [0u32, 2] {
        let data = regimes(kind, 5000);
        let stream = reference(&data);
        assert_eq!(stream.meta_blocks.len(), 1);
        for level in [1u32, 10, 11, 101] {
            let effort = Effort { level, seed: 0 };
            let out = restructure(&stream, &data, &effort, dict).unwrap();
            assert_eq!(
                krapfli::interpret(&out, &Limits::unlimited()).unwrap(),
                data
            );
            assert!(out.meta_blocks.len() > 1, "kind {kind} level {level}");
            assert!(size(&out) < size(&stream), "kind {kind} level {level}");
            let bytes = krapfli::serialize(&out).unwrap();
            assert_eq!(krapfli::decode(&bytes, &Limits::default()).unwrap(), data);
        }
    }
}

/// The full pipeline is no larger than level 1 or than the split the
/// structure stage finds from the level-1 result. (Here the lower tiers make
/// the single meta-block smaller than any split, so the count is not fixed.)
#[test]
fn optimize_stream_keeps_the_split() {
    let data = regimes(0, 5000);
    let stream = reference(&data);
    let one = krapfli_opt::optimize_stream(&stream, &data, &Effort { level: 1, seed: 0 }).unwrap();
    let ten = krapfli_opt::optimize_stream(&stream, &data, &Effort::default()).unwrap();
    let split = restructure(
        &one,
        &data,
        &Effort::default(),
        DictIndex::shared().unwrap(),
    )
    .unwrap();
    assert!(split.meta_blocks.len() > 1);
    assert!(size(&ten) <= size(&split));
    assert!(size(&ten) <= size(&one));
    assert!(size(&ten) < size(&stream));
}
