// SPDX-License-Identifier: MIT
//! Exactness of the static dictionary index against a brute-force oracle.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build small fixtures with `vec!` and sort and slice them directly"
)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    missing_docs
)]

#[path = "dict_common.rs"]
mod common;

use common::{ALICE, ASYOULIK, HTML, JS, oracle_matches, oracle_per_transform, read, verify};
use krapfli_opt::dict::{DictIndex, DictMatch};
use proptest::prelude::*;

fn index() -> &'static DictIndex {
    DictIndex::shared().unwrap()
}

/// Checks both query modes at `pos` against the oracle and the core crate.
fn check_position(data: &[u8], pos: usize, out: &mut Vec<DictMatch>) -> usize {
    out.clear();
    index().matches_at_per_transform(data, pos, out);
    for m in out.iter() {
        verify(data, pos, m);
    }
    assert_eq!(
        *out,
        oracle_per_transform(data, pos),
        "per transform at {pos}"
    );
    out.clear();
    index().matches_at(data, pos, out);
    assert_eq!(*out, oracle_matches(data, pos), "deduplicated at {pos}");
    out.len()
}

fn check_positions(data: &[u8], step: usize) -> (usize, usize) {
    let mut out = Vec::new();
    let mut with_matches = 0;
    let mut total = 0;
    for pos in (0..data.len()).step_by(step) {
        let n = check_position(data, pos, &mut out);
        with_matches += usize::from(n > 0);
        total += n;
    }
    (with_matches, total)
}

#[test]
fn alice_every_position() {
    let data = read(ALICE);
    let (with_matches, total) = check_positions(&data, 1);
    assert!(with_matches > data.len() / 4, "{with_matches}");
    assert!(total > with_matches);
}

#[test]
fn asyoulik_sampled() {
    check_positions(&read(ASYOULIK), 3);
}

#[test]
fn html_and_js_sampled() {
    for rel in [HTML, JS] {
        if let Some(data) = common::read_corpus(rel) {
            check_positions(&data[..data.len().min(150_000)], 5);
        }
    }
}

#[test]
fn synthetic_concatenations() {
    let mut out = Vec::new();
    for seed in 1..=4u64 {
        let (data, pieces) = common::synthetic(seed, 1500);
        for pos in 0..data.len() {
            check_position(&data, pos, &mut out);
        }
        // The generating (word, transform) pair is found with an offset no larger.
        for p in &pieces {
            out.clear();
            index().matches_at_per_transform(&data, p.start, &mut out);
            let bits = krapfli::dictionary::size_bits(p.copy_len).unwrap();
            let offset = (p.transform << bits) | p.index;
            let found = out.iter().find(|m| {
                m.len == p.len && m.copy_len == p.copy_len && m.transform_id() == p.transform
            });
            let found = found.unwrap_or_else(|| panic!("{p:?} not found"));
            assert!(found.word_offset <= offset, "{p:?} {found:?}");
        }
    }
}

#[test]
fn every_transform_found() {
    let (data, pieces) = common::synthetic(99, 121 * 3);
    let mut seen = [false; 121];
    let mut out = Vec::new();
    for p in &pieces {
        out.clear();
        index().matches_at_per_transform(&data, p.start, &mut out);
        for m in &out {
            seen[m.transform_id() as usize] |= m.transform_id() == p.transform;
        }
    }
    assert!(seen.iter().all(|&s| s), "{seen:?}");
}

#[test]
fn truncation_at_end_of_input() {
    let text = b" the time of the WORLD, and Instructions=\"";
    let mut out = Vec::new();
    for cut in 0..=text.len() {
        let data = &text[..cut];
        for pos in 0..=cut + 2 {
            check_position(data, pos, &mut out);
            assert!(out.iter().all(|m| pos + m.len as usize <= cut));
        }
    }
    out.clear();
    index().matches_at(text, 0, &mut out);
    // " the " + "time" + " of the " is transform 73.
    assert!(out.iter().any(|m| m.len == 17 && m.copy_len == 4));
}

#[test]
fn utf8_uppercase_semantics() {
    // Find a word with a multi-byte character and check its uppercase forms.
    let (len, idx, word) = common::all_words()
        .find(|(_, _, w)| w.first().is_some_and(|&b| (0xC0..0xE0).contains(&b)))
        .unwrap();
    let mut out = Vec::new();
    for t in [9u32, 44] {
        let transformed = krapfli::transform::apply(word, t).unwrap();
        let data = transformed.bytes();
        check_position(data, 0, &mut out);
        out.clear();
        index().matches_at_per_transform(data, 0, &mut out);
        assert!(
            out.iter().any(|m| m.copy_len == len
                && m.len as usize == data.len()
                && m.transform_id() == t
                && m.word_index() <= idx),
            "{t} {out:?}"
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn arbitrary_bytes(data in proptest::collection::vec(any::<u8>(), 0..64), pos in 0usize..80) {
        let mut out = Vec::new();
        check_position(&data, pos, &mut out);
    }

    #[test]
    fn text_like_bytes(
        data in proptest::collection::vec(
            prop::sample::select(b" .,'\"=()ethaoinsrTHE\n\xc2\xa0".to_vec()), 0..80),
        pos in 0usize..80,
    ) {
        let mut out = Vec::new();
        check_position(&data, pos, &mut out);
    }
}

#[test]
fn appends_without_touching_existing_contents() {
    let data = b"the time of the World, and \"Instructions\"";
    let sentinel = DictMatch {
        len: 999,
        copy_len: 0,
        word_offset: 7,
    };
    for pos in 0..data.len() {
        let mut out = vec![sentinel];
        index().matches_at(data, pos, &mut out);
        index().matches_at(data, pos, &mut out);
        let expected = oracle_matches(data, pos);
        assert_eq!(out[0], sentinel);
        assert_eq!(out[1..=expected.len()], expected[..]);
        assert_eq!(out[1 + expected.len()..], expected[..]);
    }
}
