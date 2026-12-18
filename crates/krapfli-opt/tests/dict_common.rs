// SPDX-License-Identifier: MIT
//! Shared helpers for the dictionary tests: a brute-force oracle built
//! independently of the index, match verification through the core
//! transform function, and test data access.
#![allow(
    dead_code,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    missing_docs,
    unreachable_pub
)]

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::OnceLock;

use krapfli::dictionary;
use krapfli::transform;
use krapfli_opt::dict::{DictMatch, MIN_MATCH_LEN};

/// Workspace root.
pub(crate) fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Reads a file relative to the workspace root.
pub(crate) fn read(rel: &str) -> Vec<u8> {
    let path = workspace_root().join(rel);
    std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// Reads a file from the downloaded corpus (`corpus/data`, which is not in the repository).
/// Returns `None` with a printed note when the corpus has not been fetched, so the test that
/// asked is skipped instead of failing.
pub(crate) fn read_corpus(rel: &str) -> Option<Vec<u8>> {
    let path = workspace_root().join(rel);
    let data = std::fs::read(&path).ok();
    if data.is_none() {
        println!(
            "note: {} is not present (corpus not fetched); skipping",
            path.display()
        );
    }
    data
}

pub(crate) const ALICE: &str = "tests/conformance/google-brotli/alice29.txt";
pub(crate) const ASYOULIK: &str = "tests/conformance/google-brotli/asyoulik.txt";
pub(crate) const HTML: &str = "corpus/data/web/html/rfc7932-brotli.html";
pub(crate) const JS: &str = "corpus/data/web/js/jquery-3.7.1.js";

/// Every (word length, index) pair of the dictionary.
pub(crate) fn all_words() -> impl Iterator<Item = (u32, u32, &'static [u8])> {
    (dictionary::MIN_WORD_LEN..=dictionary::MAX_WORD_LEN).flat_map(|len| {
        let bits = dictionary::size_bits(len).unwrap();
        (0..1u32 << bits).map(move |i| (len, i, dictionary::word(len, i).unwrap()))
    })
}

/// Packs (`copy_len`, transform, index) into one value.
fn pack(copy_len: u32, t: u32, index: u32) -> u32 {
    (copy_len << 24) | (t << 16) | index
}

/// Builds the brute-force oracle.
fn build_oracle() -> HashMap<Box<[u8]>, Vec<u32>> {
    let mut map: HashMap<Box<[u8]>, Vec<u32>> = HashMap::new();
    for (len, index, word) in all_words() {
        for t in 0..transform::NUM_TRANSFORMS {
            let out = transform::apply(word, t).unwrap();
            if out.bytes().len() < MIN_MATCH_LEN as usize {
                continue;
            }
            map.entry(out.bytes().into())
                .or_default()
                .push(pack(len, t, index));
        }
    }
    map
}

/// Brute-force oracle: every transformed word of at least `MIN_MATCH_LEN`
/// bytes mapped to every (`copy_len`, transform, index) producing it.
pub(crate) fn oracle() -> &'static HashMap<Box<[u8]>, Vec<u32>> {
    static ORACLE: OnceLock<HashMap<Box<[u8]>, Vec<u32>>> = OnceLock::new();
    ORACLE.get_or_init(build_oracle)
}

/// Oracle matches at `pos`: smallest word offset per (`len`, `copy_len`, transform).
pub(crate) fn oracle_per_transform(data: &[u8], pos: usize) -> Vec<DictMatch> {
    let mut best: BTreeMap<(u32, u32, u32), u32> = BTreeMap::new();
    let rest = data.get(pos..).unwrap_or(&[]);
    for len in MIN_MATCH_LEN as usize..=rest.len().min(transform::MAX_TRANSFORMED_LEN) {
        let Some(list) = oracle().get(&rest[..len]) else {
            continue;
        };
        for &p in list {
            let (copy_len, t, index) = (p >> 24, (p >> 16) & 0xFF, p & 0xFFFF);
            let offset = (t << dictionary::size_bits(copy_len).unwrap()) | index;
            let slot = best.entry((len as u32, copy_len, t)).or_insert(u32::MAX);
            *slot = (*slot).min(offset);
        }
    }
    best.into_iter()
        .map(|((len, copy_len, _), word_offset)| DictMatch {
            len,
            copy_len,
            word_offset,
        })
        .collect()
}

/// Oracle matches at `pos`: smallest word offset per (`len`, `copy_len`).
pub(crate) fn oracle_matches(data: &[u8], pos: usize) -> Vec<DictMatch> {
    let mut all = oracle_per_transform(data, pos);
    all.sort_unstable();
    all.dedup_by_key(|m| (m.len, m.copy_len));
    all
}

/// Re-derives a match through the core crate and checks it against the input.
pub(crate) fn verify(data: &[u8], pos: usize, m: &DictMatch) {
    assert!(m.len >= MIN_MATCH_LEN, "{m:?}");
    let bits = dictionary::size_bits(m.copy_len).expect("copy_len out of range");
    let t = m.word_offset >> bits;
    let index = m.word_offset & ((1 << bits) - 1);
    assert!(t < transform::NUM_TRANSFORMS, "{m:?}");
    assert_eq!((m.transform_id(), m.word_index()), (t, index));
    let word = dictionary::word(m.copy_len, index).unwrap();
    let out = transform::apply(word, t).unwrap();
    let end = pos + m.len as usize;
    assert!(end <= data.len(), "match past end: {m:?} at {pos}");
    assert_eq!(out.bytes(), &data[pos..end], "{m:?} at {pos}");
}

/// Small deterministic PRNG (xorshift64*).
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub(crate) fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A piece of synthetic input: the (word, transform) that produced it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Piece {
    pub(crate) start: usize,
    pub(crate) len: u32,
    pub(crate) copy_len: u32,
    pub(crate) index: u32,
    pub(crate) transform: u32,
}

/// Concatenates `count` random transformed words (each at least
/// `MIN_MATCH_LEN` bytes), cycling through all 121 transforms.
pub(crate) fn synthetic(seed: u64, count: usize) -> (Vec<u8>, Vec<Piece>) {
    let mut rng = Rng(seed | 1);
    let mut data = Vec::new();
    let mut pieces = Vec::new();
    let mut t = 0u32;
    while pieces.len() < count {
        let copy_len = 4 + rng.below(21) as u32;
        let bits = dictionary::size_bits(copy_len).unwrap();
        let index = rng.below(1 << bits) as u32;
        let out = transform::apply(dictionary::word(copy_len, index).unwrap(), t).unwrap();
        let transform = t;
        t = (t + 1) % transform::NUM_TRANSFORMS;
        if out.bytes().len() < MIN_MATCH_LEN as usize {
            continue;
        }
        pieces.push(Piece {
            start: data.len(),
            len: out.bytes().len() as u32,
            copy_len,
            index,
            transform,
        });
        data.extend_from_slice(out.bytes());
    }
    (data, pieces)
}
