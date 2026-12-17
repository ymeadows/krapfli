// SPDX-License-Identifier: MIT
//! Tests of the all-matches dictionary search.

fn agreeing_lanes_vector<S: Simd>(simd: S, offset: usize, data: &[u8], case: Case) -> Option<u32> {
    let word = BUILTIN_WORDS.get(offset..)?.first_chunk::<32>()?;
    let data = data.first_chunk::<32>()?;
    let mut word = u8x32::load_array_ref(simd, word);
    if case != Case::Identity {
        // ASCII lowercase letters gain the uppercase bit; the lookup table
        // pairs the case transforms only with words this is exact for.
        let lowercase =
            word.simd_ge(u8x32::splat(simd, b'a')) & word.simd_le(u8x32::splat(simd, b'z'));
        let flip = if case == Case::UppercaseAll {
            u8x32::splat(simd, 32)
        } else {
            let mut first = [0u8; 32];
            first[0] = 32;
            u8x32::load_array(simd, first)
        };
        word ^= lowercase.select(flip, u8x32::splat(simd, 0));
    }
    Some(word.simd_eq(u8x32::load_array_ref(simd, data)).to_bitmask() as u32)
}

/// The SWAR `agreeing_lanes` agrees with mbrotli's vector form on every
/// byte value, case and alignment.
#[test]
fn swar_agreeing_lanes_matches_the_vector_form() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for round in 0..20_000usize {
        let offset = (next() as usize) % (BUILTIN_WORDS.len() - 31);
        let mut data: Vec<u8> = BUILTIN_WORDS[offset..offset + 32].to_vec();
        for byte in &mut data {
            match next() % 6 {
                0 => *byte = next() as u8,
                1 => *byte ^= 0x20,
                _ => {}
            }
        }
        if round % 3 == 0 {
            for byte in &mut data {
                *byte = byte.to_ascii_uppercase();
            }
        }
        for case in [Case::Identity, Case::UppercaseFirst, Case::UppercaseAll] {
            assert_eq!(
                agreeing_lanes(crate::simd::Scalar, offset, &data, case),
                agreeing_lanes_vector(crate::simd::Scalar, offset, &data, case),
                "offset {offset} case {case:?}",
            );
        }
    }
    for byte in 0..=255u8 {
        let lower = lowercase_bits(u64::from(byte)) & 0x80 != 0;
        assert_eq!(lower, byte.is_ascii_lowercase(), "byte {byte}");
    }
}

use super::*;
use crate::simd::dispatch;
use alloc::vec::Vec;

/// Runs the search on the host's SIMD level and on the scalar fallback,
/// over `data` and over `data` followed by bytes past `max_length` — the
/// vector comparison engages only with 32 readable bytes — and returns
/// the table once every run has agreed on it.
fn search(
    data: &[u8],
    min_length: usize,
    max_length: usize,
) -> [u32; MAX_STATIC_DICTIONARY_MATCH_LEN + 1] {
    let mut padded = data[..max_length.min(data.len())].to_vec();
    while padded.len() < max_length + 40 {
        padded.extend_from_slice(b" ing the .com/ of ");
    }
    let mut tables = Vec::new();
    for level in crate::backend::Backend::levels() {
        for input in [data, &padded[..]] {
            let mut matches = [INVALID_MATCH; MAX_STATIC_DICTIONARY_MATCH_LEN + 1];
            dispatch!(level, simd => find_all(simd, input, min_length, max_length, &mut matches));
            tables.push(matches);
        }
    }
    for table in &tables[1..] {
        assert_eq!(*table, tables[0], "data {:?}", &data[..data.len().min(24)]);
    }
    tables[0]
}

/// Runs the search over `data`, returning the per-length match table.
fn find(data: &[u8]) -> [u32; MAX_STATIC_DICTIONARY_MATCH_LEN + 1] {
    search(data, 4, data.len())
}

/// Returns the lengths at which anything matched.
fn lengths(matches: &[u32; MAX_STATIC_DICTIONARY_MATCH_LEN + 1]) -> Vec<usize> {
    matches
        .iter()
        .enumerate()
        .filter(|&(_, &packed)| packed < INVALID_MATCH)
        .map(|(length, _)| length)
        .collect()
}

#[test]
fn the_lookup_tables_have_the_reference_shape() {
    assert_eq!(BUCKETS.len(), 2 * NUM_BUCKETS);
    assert_eq!(WORD_ITEMS.len(), 4 * NUM_ITEMS);
    // Entry zero is the sentinel an empty bucket points at.
    let head = item(0).expect("entry zero");
    assert_eq!((head.len, head.transform, head.idx), (0, 0, 0));
}

#[test]
fn every_word_entry_points_inside_the_dictionary() {
    for index in 1..NUM_ITEMS {
        let w = item(index).expect("entry in range");
        assert!(
            (4..=24).contains(&w.len),
            "entry {index} has length {}",
            w.len
        );
        assert!(
            w.idx < words_of_length(w.len),
            "entry {index} points past the words of its length"
        );
        assert!(word(w.len, w.idx).is_some(), "entry {index} has no bytes");
    }
}

#[test]
fn every_bucket_head_is_in_range() {
    for bucket in 0..NUM_BUCKETS {
        let chunk = [BUCKETS[2 * bucket], BUCKETS[2 * bucket + 1]];
        let head = usize::from(u16::from_le_bytes(chunk));
        assert!(head < NUM_ITEMS, "bucket {bucket} points at {head}");
    }
}

#[test]
#[cfg_attr(
    all(miri, target_arch = "aarch64"),
    ignore = "Miri has no shim for the Neon intrinsics this reaches; see CONTRIBUTING.md"
)]
fn a_plain_dictionary_word_matches_at_its_own_length() {
    // "time" is the first four-letter word of the dictionary.
    let matches = find(b"time and again");
    assert!(
        matches[4] < INVALID_MATCH,
        "no four-byte match: {:?}",
        lengths(&matches)
    );
    // Word index zero, identity transform, so the code is the length.
    assert_eq!(matches[4] & 31, 4);
}

#[test]
#[cfg_attr(
    all(miri, target_arch = "aarch64"),
    ignore = "Miri has no shim for the Neon intrinsics this reaches; see CONTRIBUTING.md"
)]
fn a_suffix_transform_extends_the_match_past_the_word() {
    // "time" followed by a space is the "" + IDENTITY + " " transform, so a
    // five-byte match exists that the bare word cannot give.
    let matches = find(b"time to go");
    assert!(matches[4] < INVALID_MATCH);
    assert!(
        matches[5] < INVALID_MATCH,
        "the trailing-space transform was missed: {:?}",
        lengths(&matches)
    );
}

#[test]
#[cfg_attr(
    all(miri, target_arch = "aarch64"),
    ignore = "Miri has no shim for the Neon intrinsics this reaches; see CONTRIBUTING.md"
)]
fn an_uppercase_first_word_is_found() {
    // The dictionary holds "time" in lower case only; the uppercase-first
    // transform is what makes "Time" match.
    let matches = find(b"Time flies");
    assert!(
        matches[4] < INVALID_MATCH,
        "the uppercase transform was missed"
    );
}

#[test]
#[cfg_attr(
    all(miri, target_arch = "aarch64"),
    ignore = "Miri has no shim for the Neon intrinsics this reaches; see CONTRIBUTING.md"
)]
fn an_omit_last_transform_shortens_a_longer_word() {
    // "download" with its last byte omitted is a seven-byte match, which
    // only the OMIT_LAST_1 transform can produce.
    let table = search(b"downloa!!!!!!!!", 4, 15);
    assert!(
        table[7] < INVALID_MATCH,
        "omit-last-1 was missed: {:?}",
        lengths(&table)
    );
}

#[test]
#[cfg_attr(
    all(miri, target_arch = "aarch64"),
    ignore = "Miri has no shim for the Neon intrinsics this reaches; see CONTRIBUTING.md"
)]
fn a_space_prefixed_word_is_found() {
    let matches = find(b" the quick brown");
    assert!(
        lengths(&matches).iter().any(|&len| len >= 4),
        "no prefixed match: {:?}",
        lengths(&matches)
    );
}

#[test]
#[cfg_attr(
    all(miri, target_arch = "aarch64"),
    ignore = "Miri has no shim for the Neon intrinsics this reaches; see CONTRIBUTING.md"
)]
fn a_binary_run_matches_the_words_the_reference_finds() {
    // The dictionary holds binary sequences as well as words, and an
    // ascending byte run is one of them. These are the exact matches
    // `BrotliFindAllStaticDictionaryMatches` reports for this input: one
    // eight-byte word plus its omit-last cuts, all with length code eight.
    let matches = find(&[0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09]);
    assert_eq!(lengths(&matches), vec![4, 5, 6, 7, 8]);
    let expected = [
        (4usize, 44014u32),
        (5, 24558),
        (6, 28654),
        (7, 13294),
        (8, 1006),
    ];
    for (length, distance) in expected {
        assert_eq!(matches[length] >> 5, distance, "length {length}");
        assert_eq!(matches[length] & 31, 8, "length {length}");
    }
}

#[test]
fn nothing_matches_bytes_no_word_starts_with() {
    let matches = find(&[0xF7, 0xE3, 0xD1, 0xC5, 0xB9, 0xAD, 0x9B, 0x8F, 0x83, 0xF1]);
    assert!(lengths(&matches).is_empty(), "{:?}", lengths(&matches));
}

#[test]
fn the_nearest_word_wins_at_a_given_length() {
    // `add_match` keeps the minimum packed value, so a second word at the
    // same length only replaces the first when it is nearer.
    let mut matches = [INVALID_MATCH; MAX_STATIC_DICTIONARY_MATCH_LEN + 1];
    add_match(500, 6, 6, &mut matches);
    add_match(100, 6, 6, &mut matches);
    assert_eq!(matches[6] >> 5, 100);
    add_match(900, 6, 6, &mut matches);
    assert_eq!(matches[6] >> 5, 100);
}
