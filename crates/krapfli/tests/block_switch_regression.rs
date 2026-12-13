// SPDX-License-Identifier: MIT
//! Regression tests for the block-switch / insert-length class of bugs behind
//! CVE-2026-111497 (google/brotli commit b418fa8, v1.2.1).
//!
//! Upstream used a counter of `1 << 24` as "unbounded" for a block category
//! with a single block type. A malformed stream could make an insert length
//! exceed the bytes left in the meta-block; the literal loop then ran the
//! counter down to zero and the resulting invalid block switch was reported as
//! "need more input" instead of a format error.
//!
//! krapfli has two guards, and these tests pin both through the public decode
//! API on complete byte streams:
//!
//! 1. `decode_body` returns [`Error::BlockLength`] when an insert length
//!    exceeds the remaining meta-block length, before any literal is decoded.
//! 2. `SplitState::switch` returns [`Error::BlockSwitch`] for a category with a
//!    single block type (see the unit tests in `src/parse/body.rs`, which also
//!    explain why guard 2 is unreachable from a real stream).
//!
//! The streams are hand-built with the local bit writer below. Every field is
//! annotated with the RFC 7932 section that defines it. All prefix codes are
//! simple codes with one symbol, which cost zero bits per decoded symbol, so a
//! 16 MiB meta-block needs only a few bytes.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

mod common;

use krapfli::{Error, Limits};

/// Maximum meta-block length, RFC 7932 section 9.2 (MLEN is at most 2^24).
const MAX_MLEN: u32 = 1 << 24;

/// LSB-first bit writer (RFC 7932 section 1.5.1: bits fill each byte from the
/// least significant end).
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    nbits: usize,
}

impl Bits {
    /// Appends the low `n` bits of `value`, least significant bit first.
    fn put(&mut self, n: u32, value: u64) {
        for i in 0..n {
            if self.nbits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            let bit = u8::from((value >> i) & 1 == 1);
            *self.bytes.last_mut().unwrap() |= bit << (self.nbits % 8);
            self.nbits += 1;
        }
    }

    /// A simple prefix code with one symbol (RFC 7932 section 3.4): HSKIP = 1
    /// (2 bits), NSYM - 1 = 0 (2 bits), then the symbol in `alphabet_bits`
    /// bits. A one-symbol code uses zero bits per decoded symbol.
    fn simple_one_symbol(&mut self, alphabet_bits: u32, symbol: u64) {
        self.put(2, 1);
        self.put(2, 0);
        self.put(alphabet_bits, symbol);
    }

    /// The final partial byte is already zero padded (RFC 7932 section 9.2).
    fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

/// Insert length codes (RFC 7932 section 5): `(base, extra bits)` for codes 0..=23.
const INSERT: [(u32, u32); 24] = [
    (0, 0),
    (1, 0),
    (2, 0),
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 1),
    (8, 1),
    (10, 2),
    (14, 2),
    (18, 3),
    (26, 3),
    (34, 4),
    (50, 4),
    (66, 5),
    (98, 5),
    (130, 6),
    (194, 7),
    (322, 8),
    (578, 9),
    (1090, 10),
    (2114, 12),
    (6210, 14),
    (22594, 24),
];

/// Insert code, extra bit count, and extra bit value for `len`.
fn insert_code(len: u32) -> (usize, u32, u64) {
    let code = INSERT.iter().rposition(|&(base, _)| base <= len).unwrap();
    let (base, extra) = INSERT[code];
    let value = len - base;
    assert!(
        u64::from(value) < 1u64 << extra,
        "insert length {len} not representable"
    );
    (code, extra, u64::from(value))
}

/// Command symbol for `(insert code, copy code 0..=7)` (RFC 7932 section 5,
/// the cell table). Cells 0 and 1 use an implicit distance 0 and are not used here.
fn command_symbol(insert_code: usize, copy_code: usize) -> u64 {
    // (first insert code, first copy code, start symbol) of the explicit-distance cells
    // that cover copy codes 0..=7.
    let cells = [(0usize, 128u64), (8, 256), (16, 448)];
    let &(ilo, start) = cells.iter().rfind(|&&(lo, _)| lo <= insert_code).unwrap();
    assert!(copy_code < 8 && insert_code < ilo + 8);
    start + (((insert_code - ilo) as u64) << 3) + copy_code as u64
}

/// How the literal category is laid out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Literals {
    /// NBLTYPESL = 1: one tree, always `a`.
    OneType,
    /// NBLTYPESL = 2: type 0 uses tree 0 (`a`), type 1 uses tree 1 (`b`).
    /// Every block switch decodes type symbol 1 ("last type + 1"), and every
    /// block count is block count code 11 (base 97, 4 extra bits).
    TwoTypes,
}

/// A one-command single-meta-block stream. The command has the given insert
/// length and copy code 0 (copy length 2); `body_extra` is written after the
/// insert extra bits, so it can carry block-count extras of literal switches.
fn stream(mlen: u32, literals: Literals, insert_len: u32, body_extra: &[(u32, u64)]) -> Vec<u8> {
    let mut w = Bits::default();
    // 9.1 WBITS = 16 (single 0 bit).
    w.put(1, 0);
    // 9.2 ISLAST = 1, ISLASTEMPTY = 0.
    w.put(1, 1);
    w.put(1, 0);
    // 9.2 MNIBBLES (2 bits, value = nibbles - 4) and MLEN - 1.
    if mlen - 1 < 1 << 16 {
        w.put(2, 0);
        w.put(16, u64::from(mlen - 1));
    } else {
        assert!(mlen > 1 << 20, "top nibble must be nonzero");
        w.put(2, 2);
        w.put(24, u64::from(mlen - 1));
    }
    // 9.2 NBLTYPESL, then (when >= 2) HTREE_BTYPE_L, HTREE_BLEN_L, BLEN_L.
    match literals {
        Literals::OneType => w.put(1, 0),
        Literals::TwoTypes => {
            // Variable length code of section 9.2: 1, 3-bit n = 0 gives value 1; NBLTYPES = 2.
            w.put(1, 1);
            w.put(3, 0);
            // Block type code: alphabet NBLTYPES + 2 = 4 (2 bits), symbol 1.
            w.simple_one_symbol(2, 1);
            // Block count code: alphabet 26 (5 bits), symbol 11 (RFC 7932 section 6).
            w.simple_one_symbol(5, 11);
            // First block count: code 11 is base 97 with 4 extra bits; 97 literals.
            w.put(4, 0);
        }
    }
    // 9.2 NBLTYPESI = 1 and NBLTYPESD = 1.
    w.put(1, 0);
    w.put(1, 0);
    // 9.2 NPOSTFIX (2 bits) = 0 and NDIRECT >> NPOSTFIX (4 bits) = 0.
    w.put(2, 0);
    w.put(4, 0);
    // 9.2 context mode per literal block type (2 bits each).
    w.put(2, 0);
    if literals == Literals::TwoTypes {
        w.put(2, 0);
    }
    // 9.2 NTREESL and the literal context map (section 7.3).
    match literals {
        Literals::OneType => w.put(1, 0),
        Literals::TwoTypes => {
            // NTREESL = 2.
            w.put(1, 1);
            w.put(3, 0);
            // RLEMAX flag = 0, then a simple code over alphabet {0, 1}: HSKIP = 1,
            // NSYM - 1 = 1, symbols 0 and 1 in 1 bit each. Both get 1-bit codes.
            w.put(1, 0);
            w.put(2, 1);
            w.put(2, 1);
            w.put(1, 0);
            w.put(1, 1);
            // 128 entries: block type 0 (64 contexts) maps to tree 0, type 1 to tree 1.
            for _ in 0..64 {
                w.put(1, 0);
            }
            for _ in 0..64 {
                w.put(1, 1);
            }
            // IMTF flag = 0.
            w.put(1, 0);
        }
    }
    // 9.2 NTREESD = 1 (distance context map has a single tree).
    w.put(1, 0);
    // 9.2 literal prefix codes (alphabet 256, 8 bits).
    w.simple_one_symbol(8, u64::from(b'a'));
    if literals == Literals::TwoTypes {
        w.simple_one_symbol(8, u64::from(b'b'));
    }
    // 9.2 insert-and-copy prefix code (alphabet 704, 10 bits): one command symbol.
    let (icode, iextra, ivalue) = insert_code(insert_len);
    w.simple_one_symbol(10, command_symbol(icode, 0));
    // 9.2 distance prefix code (alphabet 16 + 48 = 64, 6 bits), symbol 0.
    w.simple_one_symbol(6, 0);
    // 9.3 command: insert extra bits, then (copy code 0 has none), then body extras.
    w.put(iextra, ivalue);
    for &(n, v) in body_extra {
        w.put(n, v);
    }
    w.finish()
}

fn decode(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    krapfli::decode(bytes, &Limits::default())
}

/// Every strict prefix of `bytes` must be rejected, never accepted or panic.
fn assert_all_prefixes_rejected(bytes: &[u8]) {
    for n in 0..bytes.len() {
        let r = decode(&bytes[..n]);
        assert!(
            r.is_err(),
            "prefix of {n} bytes was accepted: {:02x?}",
            &bytes[..n]
        );
    }
}

/// Outcome of feeding a stream to the stock decoder.
enum Reference {
    /// The binary is not built; the check is skipped.
    Absent,
    Rejected,
    Accepted(Vec<u8>),
}

/// Feeds `bytes` to the stock decoder (v1.2.1) when present.
fn reference(bytes: &[u8]) -> Reference {
    let path = std::env::var_os("KRAPFLI_REF_BROTLI").map_or_else(
        || common::workspace_root().join("third_party/build/ref/brotli"),
        std::path::PathBuf::from,
    );
    if !path.is_file() {
        eprintln!("skipping reference check: {} not found", path.display());
        return Reference::Absent;
    }
    common::ref_decompress(bytes).map_or(Reference::Rejected, Reference::Accepted)
}

/// Asserts the exact krapfli error, that every prefix is rejected, and that the
/// reference decoder rejects the stream too.
fn assert_malformed(bytes: &[u8], expected: Error) {
    assert_eq!(decode(bytes), Err(expected), "stream {bytes:02x?}");
    assert_all_prefixes_rejected(bytes);
    if let Reference::Accepted(_) = reference(bytes) {
        panic!("reference accepted {bytes:02x?}");
    }
}

/// Asserts the stream decodes to `expected` (in krapfli and the reference), and
/// that no strict prefix is accepted.
fn assert_valid(bytes: &[u8], expected: &[u8]) {
    assert_eq!(decode(bytes).as_deref(), Ok(expected));
    assert_all_prefixes_rejected(bytes);
    match reference(bytes) {
        Reference::Absent => {}
        Reference::Rejected => panic!("reference rejected {bytes:02x?}"),
        Reference::Accepted(out) => assert_eq!(out, expected, "reference disagrees"),
    }
}

// ---------------------------------------------------------------------------
// (b) insert length larger than the remaining meta-block length.
// ---------------------------------------------------------------------------

/// Control: the stream shape is valid when insert length equals MLEN.
#[test]
fn single_type_insert_equal_to_mlen_is_accepted() {
    assert_valid(&stream(98, Literals::OneType, 98, &[]), &[b'a'; 98]);
}

#[test]
fn single_type_insert_exceeds_mlen_is_block_length() {
    // Insert length 99 and 129 (largest for insert code 15) with MLEN 98.
    for insert in [99, 129] {
        assert_malformed(
            &stream(98, Literals::OneType, insert, &[]),
            Error::BlockLength,
        );
    }
}

/// The counter boundary: a meta-block of exactly 2^24 bytes consumes the
/// single-type literal counter (2^24) down to exactly zero and no further, and
/// is accepted. One literal more is rejected as `BlockLength` before any
/// literal is decoded (so no 16 MiB of work happens on the error path).
#[test]
fn single_type_counter_boundary_at_max_meta_block() {
    let ok = stream(MAX_MLEN, Literals::OneType, MAX_MLEN, &[]);
    let out = decode(&ok).unwrap();
    assert_eq!(out.len(), 1 << 24);
    assert!(out.iter().all(|&b| b == b'a'));
    assert_all_prefixes_rejected(&ok);
    match reference(&ok) {
        Reference::Absent => {}
        Reference::Rejected => panic!("reference rejected the boundary stream"),
        Reference::Accepted(out) => assert_eq!(out.len(), 1 << 24),
    }
    for insert in [MAX_MLEN + 1, 22594 + (1 << 24) - 1] {
        assert_malformed(
            &stream(MAX_MLEN, Literals::OneType, insert, &[]),
            Error::BlockLength,
        );
    }
}

// ---------------------------------------------------------------------------
// (c) two or more block types.
// ---------------------------------------------------------------------------

/// Control: 97 literals of type 0, a switch (type symbol 1 gives type 1), then
/// one literal of type 1.
#[test]
fn two_types_valid_switch_is_accepted() {
    let mut expected = vec![b'a'; 97];
    expected.push(b'b');
    // Body: the switch's block count extra bits (code 11, 4 bits) at literal 98.
    assert_valid(&stream(98, Literals::TwoTypes, 98, &[(4, 0)]), &expected);
}

/// Type symbol 1 means "last type + 1"; from type 1 that is 2, which wraps modulo
/// NBLTYPES (RFC 7932 section 6) back to type 0. It must not error or index out
/// of range.
#[test]
fn two_types_block_type_wraps_modulo() {
    let mut expected = vec![b'a'; 97];
    expected.extend([b'b'; 97]);
    expected.push(b'a');
    // Insert 195 = code 16 base 130 + 65. Two switches, 4 extra bits each.
    assert_valid(
        &stream(195, Literals::TwoTypes, 195, &[(4, 0), (4, 0)]),
        &expected,
    );
}

/// The CVE shape with block types: the first literal block (97 literals) is
/// shorter than the insert length, so a decoder that ran the literal loop before
/// checking the insert length would reach a block switch with no bytes left in
/// the meta-block. The insert-length check fires first.
#[test]
fn two_types_insert_exceeds_mlen_is_block_length() {
    for insert in [99, 129] {
        // The block switch extras are supplied so that missing input cannot explain the error.
        let s = stream(98, Literals::TwoTypes, insert, &[(4, 0), (4, 0), (4, 0)]);
        assert_malformed(&s, Error::BlockLength);
    }
}

/// An out-of-range block type or block count symbol in a block switch code is
/// rejected as a format error (the codes are simple codes whose symbols must
/// lie inside the alphabet, RFC 7932 section 3.4).
#[test]
fn block_switch_codes_with_out_of_range_symbols_are_format_errors() {
    // NBLTYPESL = 3 (variable length code: 1, n = 1 in 3 bits, extra 0 gives 2, plus 1).
    let prefix = |type_symbol: u64, count_symbol: u64| {
        let mut w = Bits::default();
        w.put(1, 0); // WBITS
        w.put(1, 1); // ISLAST
        w.put(1, 0); // ISLASTEMPTY
        w.put(2, 0); // MNIBBLES = 4
        w.put(16, 97); // MLEN - 1
        w.put(1, 1);
        w.put(3, 1);
        w.put(1, 0);
        // Block type alphabet is 3 + 2 = 5 symbols (3 bits), so symbols 5..=7 are out of range.
        w.simple_one_symbol(3, type_symbol);
        // Block count alphabet is 26 symbols (5 bits), so symbols 26..=31 are out of range.
        w.simple_one_symbol(5, count_symbol);
        w.put(8, 0);
        w.finish()
    };
    assert_malformed(&prefix(7, 0), Error::InvalidSimpleCode);
    assert_malformed(&prefix(0, 31), Error::InvalidSimpleCode);
    assert_malformed(&prefix(5, 26), Error::InvalidSimpleCode);
}
