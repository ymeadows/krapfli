// SPDX-License-Identifier: MIT
//! The re-parser on real quality 11 output of the reference encoder.
#![allow(missing_docs, clippy::unwrap_used, clippy::indexing_slicing)]

mod parse_support;

use krapfli::Limits;
use krapfli::ir::MetaBlock;
use krapfli_opt::Effort;
use krapfli_opt::parse::{ParseConfig, reparse_stream};
use parse_support::{assert_decodes, exact, table};
use std::path::PathBuf;

fn testdata(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/conformance/google-brotli")
        .join(name);
    std::fs::read(p).unwrap()
}

fn check(name: &str, len: usize, lgwin: u8) {
    let full = testdata(name);
    let data = &full[..len.min(full.len())];
    let params = krapfli_cref::Params::new(11, lgwin).unwrap();
    let reference = krapfli_cref::compress(data, &params).unwrap();
    let mut stream = krapfli::parse(&reference, &Limits::unlimited()).unwrap();
    for b in &mut stream.meta_blocks {
        if let MetaBlock::Compressed(mb) = b {
            mb.codes = None;
        }
    }
    let seed_bytes = krapfli::serialize_with(&stream, &exact()).unwrap().len();
    let t = table(data, stream.window_bits);
    let cfg = ParseConfig::from_effort(&Effort::default());
    let out = reparse_stream(&mut stream, data, &cfg, &t, None).unwrap();
    assert!(out.bits_after <= out.bits_before);
    assert_decodes(&stream, data);
    let new_bytes = krapfli::serialize_with(&stream, &exact()).unwrap().len();
    assert!(
        new_bytes <= seed_bytes,
        "{name}: {new_bytes} > {seed_bytes}"
    );
    assert!(
        new_bytes < reference.len(),
        "{name}: {new_bytes} >= {}",
        reference.len()
    );
}

#[test]
fn alice_beats_quality_11() {
    check("alice29.txt", usize::MAX, 22);
}

#[test]
fn small_window_binary_prefix() {
    check("mapsdatazrh", 60_000, 16);
}

#[test]
fn tiny_window_text() {
    check("asyoulik.txt", 20_000, 10);
}
