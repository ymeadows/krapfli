// SPDX-License-Identifier: MIT
//! Anneal feasibility spike for krapfli.
//!
//! Small, pure functions of the kind a Brotli encoder needs, written in the
//! restricted style that Anneal (google/anneal, 0.2.0-alpha.18) can capture.
//! See `../../docs/development/VERIFICATION.md` for what is proven about each one.
//!
//! Style rules followed here (and recommended for krapfli's verifiable core):
//! no `unsafe`, no dependencies, no generics, no closures, no iterators
//! (`for` loops desugar to `Iterator::next`, which Anneal does not model),
//! no formatting or `panic!` with messages, explicit `while` loops with
//! index arithmetic, and fallible operations reported through return values
//! rather than panics.

#![forbid(unsafe_code)]
#![no_std]

extern crate alloc;

use alloc::vec::Vec;

/// Maximum Brotli prefix-code length (RFC 7932 section 3.2).
pub const MAX_CODE_LENGTH: u32 = 15;

/// Contribution of one code length to the Kraft sum, scaled by `2^15`.
///
/// A symbol with code length `len` in `1..=15` contributes `2^(15 - len)`;
/// an unused symbol (`len == 0`) and an out-of-range length contribute `0`.
/// A complete prefix code satisfies `sum == 1 << 15` (the Kraft equality).
///
/// Proven with Anneal (see `proofs/kraft_contribution/`): for every `u32`
/// input, under `-Coverflow-checks=yes`, the function returns without
/// panicking and the result equals `2^(15 - len)` for `1 <= len <= 15` and
/// `0` otherwise.
pub fn kraft_contribution(len: u32) -> u32 {
    if len == 0 || len > MAX_CODE_LENGTH {
        0
    } else {
        1 << (MAX_CODE_LENGTH - len)
    }
}

/// `floor(log2(x))` for `x != 0`; returns `0` for `x == 0`.
///
/// Branch-only binary search: no loops, no calls, no possible overflow.
pub fn log2_floor_nonzero(x: u32) -> u32 {
    let mut v = x;
    let mut r: u32 = 0;
    if v >= 1 << 16 {
        v >>= 16;
        r += 16;
    }
    if v >= 1 << 8 {
        v >>= 8;
        r += 8;
    }
    if v >= 1 << 4 {
        v >>= 4;
        r += 4;
    }
    if v >= 1 << 2 {
        v >>= 2;
        r += 2;
    }
    if v >= 1 << 1 {
        r += 1;
    }
    r
}

/// Kraft sum of a list of code lengths, scaled by `2^15`.
///
/// Returns `None` if any length exceeds 15 (the Brotli maximum) or if the
/// sum would overflow `u32` (impossible for fewer than `2^17` symbols, but
/// checked rather than assumed). A valid complete code has
/// `kraft_sum(lengths) == Some(1 << 15)`.
pub fn kraft_sum(lengths: &[u8]) -> Option<u32> {
    let mut sum: u32 = 0;
    let mut i: usize = 0;
    while i < lengths.len() {
        let len = lengths[i] as u32;
        if len > MAX_CODE_LENGTH {
            return None;
        }
        match sum.checked_add(kraft_contribution(len)) {
            Some(s) => sum = s,
            None => return None,
        }
        i += 1;
    }
    Some(sum)
}

/// Little-endian bit writer as used by Brotli (RFC 7932 section 1.5.1).
///
/// Invariant between calls: `n_acc <= 7` and `acc < 2^n_acc`.
pub struct BitWriter {
    /// Pending bits not yet flushed to `out`, least significant bit first.
    pub acc: u64,
    /// Number of valid bits in `acc`.
    pub n_acc: u32,
    /// Completed bytes.
    pub out: Vec<u8>,
}

/// Appends the low `n_bits` bits of `bits` to the writer.
///
/// Returns `false` (and changes nothing) if `n_bits > 56`, if `bits` has
/// bits set at or above position `n_bits`, or if the writer invariant is
/// broken. Never panics and never overflows: with `n_acc <= 7` and
/// `n_bits <= 56`, the shifted value fits in 63 bits.
pub fn write_bits(w: &mut BitWriter, n_bits: u32, bits: u64) -> bool {
    if n_bits > 56 || w.n_acc > 7 {
        return false;
    }
    if (bits >> n_bits) != 0 {
        return false;
    }
    w.acc |= bits << w.n_acc;
    w.n_acc += n_bits;
    while w.n_acc >= 8 {
        w.out.push(w.acc as u8);
        w.acc >>= 8;
        w.n_acc -= 8;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn kraft_contribution_matches_definition() {
        for len in 0..64u32 {
            let expected = if (1..=15).contains(&len) { 1u32 << (15 - len) } else { 0 };
            assert_eq!(kraft_contribution(len), expected);
        }
        assert_eq!(kraft_contribution(u32::MAX), 0);
    }

    #[test]
    fn log2_matches_ilog2() {
        let mut x: u32 = 1;
        while x < u32::MAX / 3 {
            assert_eq!(log2_floor_nonzero(x), x.ilog2());
            assert_eq!(log2_floor_nonzero(x + 1), (x + 1).ilog2());
            x = x * 3 + 1;
        }
        assert_eq!(log2_floor_nonzero(u32::MAX), 31);
        assert_eq!(log2_floor_nonzero(0), 0);
    }

    #[test]
    fn kraft_sum_complete_code() {
        assert_eq!(kraft_sum(&[1, 2, 3, 3]), Some(1 << 15));
        assert_eq!(kraft_sum(&[1, 16]), None);
        assert_eq!(kraft_sum(&[]), Some(0));
    }

    #[test]
    fn bit_writer_round_trip() {
        let mut w = BitWriter { acc: 0, n_acc: 0, out: vec![] };
        assert!(write_bits(&mut w, 3, 0b101));
        assert!(write_bits(&mut w, 56, (1u64 << 56) - 1));
        assert!(!write_bits(&mut w, 57, 0));
        assert!(!write_bits(&mut w, 2, 0b100));
        assert_eq!(w.n_acc, 3);
        assert_eq!(w.out.len(), 7);
        assert_eq!(w.out[0], 0b1111_1101);
    }
}
