// SPDX-License-Identifier: MIT
//! Exhaustive and property tests, cross-checked against the existing
//! implementations in the `krapfli` crate.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_lossless,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    missing_docs
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use krapfli::bit_reader::BitReader;
use krapfli::bit_writer::{BitSink, BitWriter};
use krapfli::context::{ContextMode, literal_context};
use krapfli::distance::DistanceCache;
use krapfli::ir::PrefixCode;
use krapfli::prefix::{is_valid_code, kraft_sum as krapfli_kraft_sum};
use krapfli::tables::{BLOCK_LENGTH, COPY_LENGTH, INSERT_LENGTH, find_code};
use krapfli_verified::bits::{consume_bits, peek_bits, refill_byte, write_bits};
use krapfli_verified::context::literal_context_id;
use krapfli_verified::distance::{INITIAL_CACHE, resolve_short_code, update_cache};
use krapfli_verified::kraft::{KRAFT_INVALID, MAX_ALPHABET_SIZE, is_complete_code, kraft_sum};
use krapfli_verified::tables::{
    BLOCK_MAX, CODE_INVALID, COPY_MAX, INSERT_MAX, VALUE_INVALID, block_count_decode,
    block_count_encode, copy_length_decode, copy_length_encode, insert_length_decode,
    insert_length_encode,
};
use proptest::prelude::*;

// ---------------------------------------------------------------- (c) context

#[test]
fn context_exhaustive_against_krapfli() {
    let modes = [
        ContextMode::Lsb6,
        ContextMode::Msb6,
        ContextMode::Utf8,
        ContextMode::Signed,
    ];
    for mode in modes {
        for p1 in 0..=255u8 {
            for p2 in 0..=255u8 {
                let ours = literal_context_id(mode.to_bits(), p1, p2);
                assert!(ours < 64);
                assert_eq!(ours, literal_context(mode, p1, p2), "{mode:?} {p1} {p2}");
                // Only the low two bits of the mode are used.
                assert_eq!(ours, literal_context_id(mode.to_bits() + 4, p1, p2));
            }
        }
    }
}

// ---------------------------------------------------------------- (b) distance

fn reference_resolve(cache: [u32; 4], code: u32) -> Option<u32> {
    DistanceCache(cache).resolve(u8::try_from(code).ok()?)
}

#[test]
fn distance_small_caches_exhaustive() {
    let vals = [0u32, 1, 2, 3, 4, 5, 6, 7, u32::MAX - 3, u32::MAX];
    for &a in &vals {
        for &b in &vals {
            let cache = [a, b, 7, u32::MAX];
            for code in 0..20u32 {
                let ours = resolve_short_code(cache, code);
                let theirs = reference_resolve(cache, code);
                match theirs {
                    Some(d) => assert_eq!(ours, i64::from(d), "{cache:?} {code}"),
                    // krapfli reports `None` for non-positive results and for
                    // results that do not fit in `u32`.
                    None => assert!(ours <= 0 || ours > i64::from(u32::MAX), "{cache:?} {code}"),
                }
            }
        }
    }
}

proptest! {
    #[test]
    fn distance_matches_krapfli(cache in any::<[u32; 4]>(), code in 0u32..40) {
        let ours = resolve_short_code(cache, code);
        match reference_resolve(cache, code) {
            Some(d) => prop_assert_eq!(ours, i64::from(d)),
            None => prop_assert!(ours <= 0 || ours > i64::from(u32::MAX)),
        }
    }

    #[test]
    fn cache_update_matches_krapfli(cache in any::<[u32; 4]>(), code in 0u32..16,
                                    d in any::<u32>(), dict in any::<bool>()) {
        let mut theirs = DistanceCache(cache);
        if code != 0 && !dict {
            theirs.push(d);
        }
        prop_assert_eq!(update_cache(cache, code, d, dict), theirs.0);
    }
}

#[test]
fn initial_cache_matches_krapfli() {
    assert_eq!(INITIAL_CACHE, DistanceCache::default().0);
}

// ---------------------------------------------------------------- (d) Kraft

fn reference_kraft(lengths: &[u8]) -> u32 {
    if lengths.len() > MAX_ALPHABET_SIZE {
        return KRAFT_INVALID;
    }
    match krapfli_kraft_sum(lengths) {
        Some(s) => u32::try_from(s).unwrap(),
        None => KRAFT_INVALID,
    }
}

#[test]
fn kraft_all_lengths_of_short_codes() {
    // Every length vector of size <= 3 over 0..=17.
    for n in 0..=3usize {
        let total = 18usize.pow(n as u32);
        for k in 0..total {
            let mut v = [0u8; 3];
            let mut r = k;
            for slot in v.iter_mut().take(n) {
                *slot = (r % 18) as u8;
                r /= 18;
            }
            let l = &v[..n];
            assert_eq!(kraft_sum(l), reference_kraft(l), "{l:?}");
            let valid = is_valid_code(&PrefixCode::Lengths(l.to_vec()), n);
            assert_eq!(is_complete_code(l, n), valid, "{l:?}");
        }
    }
}

proptest! {
    #[test]
    fn kraft_matches_krapfli(l in proptest::collection::vec(0u8..=16, 0..=720)) {
        prop_assert_eq!(kraft_sum(&l), reference_kraft(&l));
        if l.len() <= MAX_ALPHABET_SIZE {
            let valid = is_valid_code(&PrefixCode::Lengths(l.clone()), l.len());
            prop_assert_eq!(is_complete_code(&l, l.len()), valid);
        }
    }

    #[test]
    fn kraft_complete_codes(depths in proptest::collection::vec(1u8..=15, 1..=40)) {
        // Build a complete code by repeatedly splitting a leaf.
        let mut lens: Vec<u8> = vec![0];
        for d in depths {
            let i = (d as usize) % lens.len();
            if lens[i] < 15 {
                let l = lens[i] + 1;
                lens[i] = l;
                lens.push(l);
            }
        }
        if lens.len() >= 2 {
            prop_assert_eq!(kraft_sum(&lens), 1 << 15);
            prop_assert!(is_complete_code(&lens, lens.len()));
        }
    }
}

#[test]
fn kraft_worst_case_no_overflow() {
    let ones = vec![1u8; MAX_ALPHABET_SIZE];
    assert_eq!(kraft_sum(&ones), 704 << 14);
    assert_eq!(kraft_sum(&vec![15u8; MAX_ALPHABET_SIZE]), 704);
}

// ---------------------------------------------------------------- (e) tables

fn check_round_trip(
    value: u32,
    enc: fn(u32) -> (u32, u32, u32),
    dec: fn(u32, u32) -> u32,
    table: &[krapfli::tables::CodeRange],
) {
    let (code, nbits, extra) = enc(value);
    assert!((code as usize) < table.len(), "value {value}");
    assert!(nbits <= 24);
    assert!(u64::from(extra) < (1u64 << nbits));
    assert_eq!(dec(code, extra), value);
    // Same code and extra-bit count as krapfli's table search.
    let k = find_code(table, value).unwrap();
    assert_eq!(code as usize, k);
    assert_eq!(nbits, table[k].extra_bits);
    assert_eq!(extra, value - table[k].base);
}

#[test]
fn tables_round_trip_exhaustive_below_2_pow_17() {
    for v in 0..(1u32 << 17) {
        check_round_trip(
            v,
            insert_length_encode,
            insert_length_decode,
            &INSERT_LENGTH,
        );
        if v >= 2 {
            check_round_trip(v, copy_length_encode, copy_length_decode, &COPY_LENGTH);
        }
        if v >= 1 {
            check_round_trip(v, block_count_encode, block_count_decode, &BLOCK_LENGTH);
        }
    }
}

#[test]
fn tables_limits() {
    check_round_trip(
        INSERT_MAX,
        insert_length_encode,
        insert_length_decode,
        &INSERT_LENGTH,
    );
    check_round_trip(
        COPY_MAX,
        copy_length_encode,
        copy_length_decode,
        &COPY_LENGTH,
    );
    check_round_trip(
        BLOCK_MAX,
        block_count_encode,
        block_count_decode,
        &BLOCK_LENGTH,
    );
    assert_eq!(insert_length_encode(INSERT_MAX + 1).0, CODE_INVALID);
    assert_eq!(copy_length_encode(COPY_MAX + 1).0, CODE_INVALID);
    assert_eq!(block_count_encode(BLOCK_MAX + 1).0, CODE_INVALID);
    assert_eq!(copy_length_encode(0).0, CODE_INVALID);
    assert_eq!(block_count_encode(0).0, CODE_INVALID);
    assert_eq!(INSERT_LENGTH[23].max(), INSERT_MAX);
    assert_eq!(COPY_LENGTH[23].max(), COPY_MAX);
    assert_eq!(BLOCK_LENGTH[25].max(), BLOCK_MAX);
}

/// A krapfli code table paired with the matching decoder under test.
type TableAndDecoder = (&'static [krapfli::tables::CodeRange], fn(u32, u32) -> u32);

#[test]
fn tables_decode_all_codes() {
    let tables: [TableAndDecoder; 3] = [
        (&INSERT_LENGTH, insert_length_decode),
        (&COPY_LENGTH, copy_length_decode),
        (&BLOCK_LENGTH, block_count_decode),
    ];
    for (table, dec) in tables {
        for (code, r) in table.iter().enumerate() {
            let code = code as u32;
            assert_eq!(dec(code, 0), r.base);
            assert_eq!(dec(code, (1 << r.extra_bits) - 1), r.max());
            assert_eq!(dec(code, 1 << r.extra_bits), VALUE_INVALID);
        }
        assert_eq!(dec(table.len() as u32, 0), VALUE_INVALID);
    }
}

proptest! {
    #[test]
    fn tables_round_trip_random(v in 0u32..=(INSERT_MAX + 5)) {
        if v <= INSERT_MAX {
            check_round_trip(v, insert_length_encode, insert_length_decode, &INSERT_LENGTH);
        }
        if (2..=COPY_MAX).contains(&v) {
            check_round_trip(v, copy_length_encode, copy_length_decode, &COPY_LENGTH);
        }
        if (1..=BLOCK_MAX).contains(&v) {
            check_round_trip(v, block_count_encode, block_count_decode, &BLOCK_LENGTH);
        }
    }
}

// ---------------------------------------------------------------- (a) bits

/// A byte-vector writer built on `write_bits`, for comparison with krapfli.
struct VecWriter {
    out: Vec<u8>,
    acc: u64,
    n_acc: u32,
}

impl VecWriter {
    fn put(&mut self, n: u32, value: u64) {
        let (ok, out, n_out, acc, n_acc) = write_bits(self.acc, self.n_acc, n, value);
        assert!(ok);
        // Value preservation, checked numerically.
        let old_bits = u128::from(self.acc) | (u128::from(value) << self.n_acc);
        let new_bits = u128::from(out) | (u128::from(acc) << (8 * n_out));
        assert_eq!(old_bits, new_bits);
        assert_eq!(8 * n_out + n_acc, self.n_acc + n);
        assert!(n_acc <= 7 && acc >> n_acc == 0);
        for k in 0..n_out {
            self.out.push((out >> (8 * k)) as u8);
        }
        self.acc = acc;
        self.n_acc = n_acc;
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n_acc != 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

proptest! {
    #[test]
    fn writer_matches_krapfli(ops in proptest::collection::vec((0u32..=56, any::<u64>()), 0..64)) {
        let mut ours = VecWriter { out: Vec::new(), acc: 0, n_acc: 0 };
        let mut theirs = BitWriter::new();
        for &(n, v) in &ops {
            let v = if n == 64 { v } else { v & ((1u64 << n) - 1) };
            ours.put(n, v);
            theirs.put(n, v);
        }
        prop_assert_eq!(ours.finish(), theirs.finish());
    }

    #[test]
    fn writer_rejects_bad_input(acc in any::<u64>(), n_acc in 0u32..80, n in 0u32..80, v in any::<u64>()) {
        let r = write_bits(acc, n_acc, n, v);
        let valid = n_acc <= 7 && n <= 56 && acc >> n_acc == 0 && v >> n == 0;
        prop_assert_eq!(r.0, valid);
        if !valid {
            prop_assert_eq!(r, (false, 0, 0, acc, n_acc));
        }
    }

    #[test]
    fn reader_matches_krapfli(data in proptest::collection::vec(any::<u8>(), 0..64),
                              reads in proptest::collection::vec(0u32..=32, 0..64)) {
        let mut theirs = BitReader::new(&data);
        let (mut acc, mut n_acc, mut next) = (0u64, 0u32, 0usize);
        for &n in &reads {
            while n_acc <= 56 && next < data.len() {
                let (ok, a, m) = refill_byte(acc, n_acc, data[next]);
                prop_assert!(ok);
                prop_assert_eq!(u128::from(a), u128::from(acc) + (u128::from(data[next]) << n_acc));
                acc = a;
                n_acc = m;
                next += 1;
            }
            let expected = theirs.read(n);
            let value = peek_bits(acc, n);
            let (ok, a, m) = consume_bits(acc, n_acc, n);
            let Ok(v) = expected else {
                prop_assert!(!ok);
                break;
            };
            prop_assert!(ok);
            prop_assert_eq!(value, u64::from(v));
            prop_assert_eq!(u128::from(acc), u128::from(value) + (u128::from(a) << n));
            acc = a;
            n_acc = m;
        }
    }
}
