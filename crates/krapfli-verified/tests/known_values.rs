// SPDX-License-Identifier: MIT
//! Known values from RFC 7932, checked without going through the `krapfli`
//! crate. `cross_check.rs` compares these functions with `krapfli`, but
//! `krapfli` calls some of them (for example `literal_context_id`), so a
//! cross-check alone cannot notice a change that both sides share.

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use krapfli_verified::context::{LUT0, LUT1, MODE_UTF8, literal_context_id};
use krapfli_verified::distance::resolve_short_code;
use krapfli_verified::kraft::{MAX_ALPHABET_SIZE, is_complete_code};

#[test]
fn utf8_context_ors_the_two_lookups() {
    // RFC 7932 section 7.1: UTF8 context id is `Lut0[p1] | Lut1[p2]`. After a
    // continuation byte with an odd `Lut0` value (0x81 gives 1), a punctuation
    // byte as `p2` (0x21 gives 1) overlaps it in the low bit.
    assert_eq!(LUT0.get(0x81), Some(&1));
    assert_eq!(LUT1.get(0x21), Some(&1));
    assert_eq!(literal_context_id(MODE_UTF8, 0x81, 0x21), 1);
    // 0xC3 gives 3, and a letter as `p2` (0x41 gives 2) overlaps it in bit 1.
    assert_eq!(literal_context_id(MODE_UTF8, 0xC3, 0x41), 3);
    assert_eq!(literal_context_id(MODE_UTF8, 0xC3, 0x61), 3);
}

#[test]
fn short_codes_subtract_from_the_last_distance() {
    // A last distance of 100 tells `last - k` apart from any other
    // arithmetic on it (the initial cache, whose last distance is 4, does not:
    // 4 - 2 is also 4 / 2).
    let cache = [100, 200, 300, 400];
    let expect = [
        100, 200, 300, 400, 99, 101, 98, 102, 97, 103, 199, 201, 198, 202, 197, 203,
    ];
    for (code, &want) in (0u32..).zip(expect.iter()) {
        assert_eq!(resolve_short_code(cache, code), want, "code {code}");
    }
}

#[test]
fn completeness_needs_both_two_symbols_and_kraft_one() {
    // Three used symbols whose Kraft sum is 7/8: not complete.
    assert!(!is_complete_code(&[1, 2, 3], 3));
    assert!(is_complete_code(&[1, 2, 2], 3));
}

#[test]
fn the_largest_alphabet_is_allowed() {
    // A complete code over all 704 command symbols: 320 lengths of 9 and 384
    // of 10, so the Kraft sum is 320 / 512 + 384 / 1024 = 1.
    let mut lengths = vec![9u8; 320];
    lengths.resize(MAX_ALPHABET_SIZE, 10);
    assert_eq!(lengths.len(), 704);
    assert!(is_complete_code(&lengths, MAX_ALPHABET_SIZE));
}
