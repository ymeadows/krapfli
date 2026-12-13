// SPDX-License-Identifier: MIT
//! Deterministic generator of random valid IR streams, driven by a seed.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing
)]

use krapfli::dictionary;
use krapfli::distance::DistanceCache;
use krapfli::ir::{
    BlockSplit, Command, CompressedMetaBlock, ContextMode, DistSymbol, DistanceParams, MetaBlock,
    Stream,
};
use krapfli::transform;

/// Small xorshift generator.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Uniform in `lo..=hi`.
    pub(crate) fn range(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next() % u64::from(hi - lo + 1)) as u32
    }

    pub(crate) fn chance(&mut self, percent: u32) -> bool {
        self.range(0, 99) < percent
    }
}

/// Output position, distance cache, and window of the stream being built.
struct State {
    pos: u32,
    cache: DistanceCache,
    max_backward: u32,
}

/// A random partition of `count` symbols into blocks of `num_types` types.
fn split(rng: &mut Rng, count: u32, num_types: u16) -> BlockSplit {
    if count == 0 || num_types == 1 {
        let mut s = BlockSplit::single(count);
        s.num_types = num_types;
        return s;
    }
    let mut s = BlockSplit {
        num_types,
        types: Vec::new(),
        lengths: Vec::new(),
    };
    let mut left = count;
    while left > 0 {
        let len = rng.range(1, left.min(20));
        let t = if s.types.is_empty() {
            0
        } else {
            rng.range(0, u32::from(num_types) - 1) as u8
        };
        s.types.push(t);
        s.lengths.push(len);
        left -= len;
    }
    s
}

/// Picks a valid distance symbol for a backward `distance`.
fn backward_symbol(rng: &mut Rng, st: &State, distance: u32, short_ok: bool) -> DistSymbol {
    let matches: Vec<u8> = (0..16u8)
        .filter(|&k| st.cache.resolve(k) == Some(distance))
        .collect();
    if short_ok && st.cache.resolve(0) == Some(distance) && rng.chance(50) {
        return DistSymbol::Implicit;
    }
    if !matches.is_empty() && rng.chance(70) {
        return DistSymbol::Cache(matches[rng.range(0, matches.len() as u32 - 1) as usize]);
    }
    DistSymbol::Explicit
}

/// A random dictionary reference: (`copy_len`, distance, output bytes).
fn dictionary_ref(rng: &mut Rng, max_distance: u32) -> Option<(u32, u32, Vec<u8>)> {
    for _ in 0..8 {
        let len = rng.range(dictionary::MIN_WORD_LEN, dictionary::MAX_WORD_LEN);
        let bits = dictionary::size_bits(len)?;
        let index = rng.range(0, (1 << bits) - 1);
        let id = rng.range(0, transform::NUM_TRANSFORMS - 1);
        let word = dictionary::word(len, index)?;
        let out = transform::apply(word, id)?;
        let distance = max_distance + 1 + index + (id << bits);
        if out.bytes().is_empty() && distance <= 120 {
            continue;
        }
        return Some((len, distance, out.bytes().to_vec()));
    }
    None
}

/// Appends one command (and its literals) to `mb`; returns whether its copy
/// produced no bytes (an empty transformed dictionary word).
fn command(rng: &mut Rng, st: &mut State, mb: &mut CompressedMetaBlock, out: &mut Vec<u8>) -> bool {
    let min_insert = u32::from(st.pos == 0);
    let insert_len = if rng.chance(30) {
        min_insert
    } else {
        rng.range(min_insert, 12)
    };
    let alphabet = rng.range(2, 255);
    for _ in 0..insert_len {
        let b = if rng.chance(50) && !out.is_empty() {
            out[out.len() - 1]
        } else {
            rng.range(0, alphabet) as u8
        };
        mb.literals.push(b);
        out.push(b);
    }
    st.pos += insert_len;
    let max_distance = st.pos.min(st.max_backward);
    if rng.chance(15)
        && let Some((copy_len, distance, bytes)) = dictionary_ref(rng, max_distance)
    {
        out.extend_from_slice(&bytes);
        st.pos += bytes.len() as u32;
        mb.commands.push(Command {
            insert_len,
            copy_len,
            distance,
            dist_symbol: DistSymbol::Explicit,
        });
        return bytes.is_empty();
    }
    let distance = if rng.chance(40) {
        let k = rng.range(0, 3) as u8;
        st.cache
            .resolve(k)
            .filter(|&d| d <= max_distance)
            .unwrap_or(1)
    } else if rng.chance(10) {
        max_distance
    } else {
        rng.range(1, max_distance.min(64))
    };
    let copy_len = if rng.chance(5) {
        rng.range(2, 300)
    } else {
        rng.range(2, 12)
    };
    let short_ok = insert_len < 6 && copy_len < 10;
    let dist_symbol = backward_symbol(rng, st, distance, short_ok);
    for _ in 0..copy_len {
        out.push(out[out.len() - distance as usize]);
    }
    st.pos += copy_len;
    if !matches!(dist_symbol, DistSymbol::Implicit | DistSymbol::Cache(0)) {
        st.cache.push(distance);
    }
    mb.commands.push(Command {
        insert_len,
        copy_len,
        distance,
        dist_symbol,
    });
    false
}

/// Fills in the block splits, context modes, and maps of `mb`.
fn structure(rng: &mut Rng, mb: &mut CompressedMetaBlock) {
    let nl = rng.range(1, 3) as u16;
    let nc = rng.range(1, 3) as u16;
    let nd = rng.range(1, 3) as u16;
    let lit_count = mb.literals.len() as u32;
    let cmd_count = mb.commands.len() as u32;
    let dist_count = mb
        .commands
        .iter()
        .filter(|c| c.copy_len != 0 && c.dist_symbol != DistSymbol::Implicit)
        .count() as u32;
    mb.literal_split = split(rng, lit_count, nl);
    mb.command_split = split(rng, cmd_count, nc);
    mb.distance_split = split(rng, dist_count, nd);
    mb.context_modes = (0..nl)
        .map(|_| ContextMode::from_bits(rng.range(0, 3)))
        .collect();
    let lit_trees = rng.range(1, 4);
    let dist_trees = rng.range(1, 3);
    mb.literal_context_map = (0..64 * u32::from(nl))
        .map(|i| {
            if rng.chance(60) {
                (i / 64 % lit_trees) as u8
            } else {
                rng.range(0, lit_trees - 1) as u8
            }
        })
        .collect();
    mb.distance_context_map = (0..4 * u32::from(nd))
        .map(|_| rng.range(0, dist_trees - 1) as u8)
        .collect();
}

fn compressed(rng: &mut Rng, st: &mut State, out: &mut Vec<u8>) -> CompressedMetaBlock {
    let npostfix = rng.range(0, 3) as u8;
    let ndirect = (rng.range(0, 15) << npostfix) as u8;
    let mut mb = CompressedMetaBlock {
        commands: Vec::new(),
        literals: Vec::new(),
        distance_params: DistanceParams::new(npostfix, ndirect).unwrap(),
        literal_split: BlockSplit::default(),
        command_split: BlockSplit::default(),
        distance_split: BlockSplit::default(),
        context_modes: Vec::new(),
        literal_context_map: Vec::new(),
        distance_context_map: Vec::new(),
        codes: None,
    };
    let n = rng.range(1, 30);
    let mut last_empty = false;
    for _ in 0..n {
        last_empty = command(rng, st, &mut mb, out);
    }
    if last_empty || rng.chance(40) {
        let len = rng.range(1, 5);
        for _ in 0..len {
            let b = rng.range(0, 255) as u8;
            mb.literals.push(b);
            out.push(b);
        }
        st.pos += len;
        mb.commands.push(Command {
            insert_len: len,
            copy_len: 0,
            distance: 0,
            dist_symbol: DistSymbol::Implicit,
        });
    }
    structure(rng, &mut mb);
    mb
}

/// A random valid stream and its expected output.
pub(crate) fn stream(seed: u64) -> (Stream, Vec<u8>) {
    let mut rng = Rng::new(seed);
    let window_bits = rng.range(10, 24) as u8;
    let mut st = State {
        pos: 0,
        cache: DistanceCache::default(),
        max_backward: (1u32 << window_bits) - 16,
    };
    let mut out = Vec::new();
    let mut meta_blocks = Vec::new();
    for _ in 0..rng.range(0, 4) {
        if rng.chance(20) {
            let bytes: Vec<u8> = (0..rng.range(1, 40))
                .map(|_| rng.range(0, 255) as u8)
                .collect();
            st.pos += bytes.len() as u32;
            out.extend_from_slice(&bytes);
            meta_blocks.push(MetaBlock::Uncompressed(bytes));
        } else {
            meta_blocks.push(MetaBlock::Compressed(Box::new(compressed(
                &mut rng, &mut st, &mut out,
            ))));
        }
    }
    (
        Stream {
            window_bits,
            meta_blocks,
        },
        out,
    )
}
