// SPDX-License-Identifier: MIT
//! Contract tests of the optimal re-parser on random and crafted meta-blocks.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build small fixtures with `vec!` and sort and slice them directly"
)]
#![allow(
    missing_docs,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::panic
)]

mod parse_support;

use krapfli::interpret::execute;
use krapfli::ir::{Command, DistSymbol, MetaBlock, Stream};

use krapfli::{Limits, MetaBlockEnv, meta_block_cost};
use krapfli_lz::{Config, MatchTable};
use krapfli_opt::Effort;
use krapfli_opt::parse::{
    CostMode, DictMatch, DictMatcher, ParseConfig, ParseInputs, rebase_start_cache, reparse,
    reparse_stream,
};
use parse_support::{assert_decodes, block_cost, bytes, exact, ir_gen, literal_block, table};

fn configs() -> Vec<ParseConfig> {
    let base = ParseConfig::from_effort(&Effort::default());
    vec![
        ParseConfig {
            starts: 1,
            labels: 1,
            iterations: 1,
            length_cap: 4,
            skip_len: 8,
            ..base
        },
        ParseConfig {
            labels: 3,
            iterations: 2,
            cost_mode: CostMode::CodeLengths,
            ..base
        },
        ParseConfig {
            starts: 16,
            labels: 2,
            cost_mode: CostMode::ShannonFloor,
            ..base
        },
    ]
}

/// Re-parses every block of random streams: the stream stays valid, each
/// block's exact cost never grows, and the result is deterministic.
#[test]
fn random_streams() {
    for seed in 0..400u64 {
        let (stream, data) = ir_gen::stream(seed);
        if data.is_empty() {
            continue;
        }
        let t = table(&data, stream.window_bits);
        for cfg in configs() {
            let mut a = stream.clone();
            let out = reparse_stream(&mut a, &data, &cfg, &t, None).unwrap();
            assert!(out.bits_after <= out.bits_before, "seed {seed}");
            assert_decodes(&a, &data);
            let mut b = stream.clone();
            reparse_stream(&mut b, &data, &cfg, &t, None).unwrap();
            assert_eq!(a, b, "seed {seed} not deterministic");
        }
    }
}

/// Re-parses single blocks in place: unchanged blocks are bit-identical, and
/// changed blocks report their exact cost.
#[test]
fn single_block_contract() {
    for seed in 0..300u64 {
        let (stream, data) = ir_gen::stream(seed);
        let Ok((_, traces)) = execute(&stream, &Limits::unlimited()) else {
            continue;
        };
        if data.is_empty() {
            continue;
        }
        let t = table(&data, stream.window_bits);
        for (i, tr) in traces.iter().enumerate() {
            let MetaBlock::Compressed(orig) = &stream.meta_blocks[i] else {
                continue;
            };
            let env = MetaBlockEnv {
                data: &data,
                start: tr.start,
                window_bits: stream.window_bits,
            };
            let inputs = ParseInputs {
                start_cache: tr.cache_before.0,
                matches: &t,
                dict: None,
            };
            let mut mb = orig.clone();
            let out = reparse(&mut mb, &env, &Effort::default(), &inputs).unwrap();
            let before = meta_block_cost(orig, &env, &exact()).unwrap().total();
            assert_eq!(out.bits_before, before);
            if out.bits_after == out.bits_before {
                assert_eq!(&mb, orig);
                continue;
            }
            assert!(out.bits_after < out.bits_before);
            assert!(mb.codes.is_none());
            assert_eq!(
                meta_block_cost(&mb, &env, &exact()).unwrap().total(),
                out.bits_after
            );
            // The block decodes to the same bytes after the same prefix.
            let mut prefix = Stream {
                window_bits: stream.window_bits,
                meta_blocks: stream.meta_blocks[..i].to_vec(),
            };
            prefix
                .meta_blocks
                .push(MetaBlock::Compressed(Box::new(*mb)));
            let got = krapfli::interpret(&prefix, &Limits::unlimited()).unwrap();
            assert_eq!(got, data[..tr.end], "seed {seed} block {i}");
        }
    }
}

/// A stream holding one literal-only meta-block of `data`.
fn literal_stream(window_bits: u8, data: &[u8]) -> Stream {
    Stream {
        window_bits,
        meta_blocks: vec![MetaBlock::Compressed(Box::new(literal_block(data)))],
    }
}

fn compressed(stream: &Stream, i: usize) -> &krapfli::ir::CompressedMetaBlock {
    match &stream.meta_blocks[i] {
        MetaBlock::Compressed(mb) => mb,
        MetaBlock::Uncompressed(_) => panic!("not compressed"),
    }
}

/// Repetitive text gets much cheaper and ends with an insert-only command
/// when its tail is not repeated.
#[test]
fn literal_seed_and_final_insert() {
    let unit = b"the quick brown fox jumps over the lazy dog. ";
    let mut data: Vec<u8> = unit.repeat(40);
    data.extend_from_slice(b"#%&!~^");
    let mut s = literal_stream(16, &data);
    let before = block_cost(&s, &data, 0);
    let t = table(&data, 16);
    let cfg = ParseConfig::from_effort(&Effort::default());
    reparse_stream(&mut s, &data, &cfg, &t, None).unwrap();
    assert_decodes(&s, &data);
    assert!(block_cost(&s, &data, 0) * 3 < before);
    let last = compressed(&s, 0).commands.last().copied().unwrap();
    assert_eq!(last.copy_len, 0);
    assert!(last.insert_len >= 6);
}

/// Window boundary with the smallest window: distances above `2^10 - 16`
/// would be dictionary references, so they must never be used for copies,
/// even when the match table reports them.
#[test]
fn tiny_window_boundary() {
    let block = bytes(7, 1009, 256);
    let mut data = block.clone();
    data.extend_from_slice(&block); // repeats at distance 1009 (outside)
    data.extend_from_slice(&block[..300]); // and at distance 1009 again
    let mut tail = data[data.len() - 1008..data.len() - 900].to_vec();
    tail.extend_from_slice(b"end"); // repeats at distance 1008 (inside)
    data.extend_from_slice(&tail);
    let wide = MatchTable::build(&data, 0..data.len(), Config::exact()).unwrap();
    for t in [table(&data, 10), wide] {
        let mut s = literal_stream(10, &data);
        let cfg = ParseConfig::from_effort(&Effort::default());
        let out = reparse_stream(&mut s, &data, &cfg, &t, None).unwrap();
        assert!(out.bits_after < out.bits_before);
        assert_decodes(&s, &data);
        let mb = compressed(&s, 0);
        let max = mb.commands.iter().map(|c| c.distance).max().unwrap();
        assert!(
            max <= 1008 || max > 2000,
            "distance {max} at the window edge"
        );
    }
}

/// Appends 20 bytes copied from `dist` back plus one marker byte, `count` times.
fn repeat_pattern(data: &mut Vec<u8>, dists: &[usize], marker: u8) {
    for &d in dists {
        for _ in 0..20 {
            data.push(data[data.len() - d]);
        }
        data.push(marker);
    }
}

/// Meta-blocks after the stream start: non-zero start, a distance cache left
/// by the previous (re-parsed) block, and copies reaching into earlier blocks.
#[test]
fn later_meta_blocks_with_cache() {
    let mut data = bytes(3, 300, 16);
    repeat_pattern(&mut data, &[37, 211, 37, 211, 37], 250);
    let first_end = data.len();
    repeat_pattern(&mut data, &[37, 211, 37, 5, 211, 37], 251);
    let mut s = Stream {
        window_bits: 16,
        meta_blocks: vec![
            MetaBlock::Uncompressed(data[..100].to_vec()),
            MetaBlock::Compressed(Box::new(literal_block(&data[100..first_end]))),
            MetaBlock::Compressed(Box::new(literal_block(&data[first_end..]))),
        ],
    };
    let t = table(&data, 16);
    let cfg = ParseConfig::from_effort(&Effort::default());
    let out = reparse_stream(&mut s, &data, &cfg, &t, None).unwrap();
    assert!(out.bits_after < out.bits_before);
    assert_decodes(&s, &data);
    let (_, traces) = execute(&s, &Limits::unlimited()).unwrap();
    assert_eq!(traces[2].start, first_end);
    assert_ne!(traces[2].cache_before.0, [4, 11, 15, 16]);
    let uses_cache = compressed(&s, 2).commands.iter().any(|c| {
        c.copy_len > 0 && matches!(c.dist_symbol, DistSymbol::Cache(_) | DistSymbol::Implicit)
    });
    assert!(uses_cache, "repeated distances should use the cache");
}

/// A dictionary matcher that knows a fixed list of (position, match).
struct Stub(Vec<(usize, DictMatch)>);

impl DictMatcher for Stub {
    fn matches_at(&self, _data: &[u8], pos: usize, out: &mut Vec<DictMatch>) {
        out.extend(self.0.iter().filter(|(p, _)| *p == pos).map(|(_, m)| *m));
    }
}

/// A matcher that returns references that do not match the data.
struct Liar;

impl DictMatcher for Liar {
    fn matches_at(&self, _data: &[u8], pos: usize, out: &mut Vec<DictMatch>) {
        out.push(DictMatch {
            len: 4,
            copy_len: 4,
            word_offset: (pos % 1000) as u32,
        });
        out.push(DictMatch {
            len: 5,
            copy_len: 9,
            word_offset: u32::MAX - 3,
        });
    }
}

/// Distinct dictionary words of length 10, their offsets and positions.
fn dictionary_text() -> (Vec<u8>, Vec<(usize, DictMatch)>) {
    let mut data = Vec::new();
    let mut known = Vec::new();
    for i in 0..60u32 {
        let index = i * 16 + 5;
        let word = krapfli::dictionary::word(10, index).unwrap();
        known.push((
            data.len(),
            DictMatch {
                len: 10,
                copy_len: 10,
                word_offset: index,
            },
        ));
        data.extend_from_slice(word);
    }
    (data, known)
}

#[test]
fn dictionary_matches_are_used() {
    let (data, known) = dictionary_text();
    let t = table(&data, 18);
    let cfg = ParseConfig::from_effort(&Effort::default());
    let stub = Stub(known);
    let mut with = literal_stream(18, &data);
    let out = reparse_stream(&mut with, &data, &cfg, &t, Some(&stub)).unwrap();
    assert_decodes(&with, &data);
    let refs = compressed(&with, 0)
        .commands
        .iter()
        .filter(|c| c.copy_len == 10 && c.dist_symbol == DistSymbol::Explicit)
        .count();
    assert!(refs >= 30, "only {refs} dictionary references");
    let mut without = literal_stream(18, &data);
    let plain = reparse_stream(&mut without, &data, &cfg, &t, None).unwrap();
    assert!(out.bits_after < plain.bits_after);
    // Lying matchers are ignored.
    let mut lied = literal_stream(18, &data);
    reparse_stream(&mut lied, &data, &cfg, &t, Some(&Liar)).unwrap();
    assert_decodes(&lied, &data);
    assert_eq!(lied, without);
}

/// Dictionary references of the seed parse are offered again, also when the
/// meta-block does not start at the stream start.
#[test]
fn seed_dictionary_references_survive() {
    let (words, known) = dictionary_text();
    let prefix = bytes(11, 100, 256);
    let mut data = prefix.clone();
    data.extend_from_slice(&words);
    let window_bits = 16u8;
    let mut commands = Vec::new();
    for (pos, m) in &known {
        let max = (prefix.len() + pos) as u32;
        commands.push(Command {
            insert_len: 0,
            copy_len: m.copy_len,
            distance: max + 1 + m.word_offset,
            dist_symbol: DistSymbol::Explicit,
        });
    }
    let mut mb = literal_block(&[]);
    mb.commands = commands;
    mb.literals.clear();
    mb.literal_split = krapfli::ir::BlockSplit::single(0);
    mb.command_split = krapfli::ir::BlockSplit::single(known.len() as u32);
    mb.distance_split = krapfli::ir::BlockSplit::single(known.len() as u32);
    let mut s = Stream {
        window_bits,
        meta_blocks: vec![
            MetaBlock::Uncompressed(prefix.clone()),
            MetaBlock::Compressed(Box::new(mb)),
        ],
    };
    assert_decodes(&s, &data);
    let t = table(&data, window_bits);
    let cfg = ParseConfig::from_effort(&Effort::default());
    reparse_stream(&mut s, &data, &cfg, &t, None).unwrap();
    assert_decodes(&s, &data);
    let refs = compressed(&s, 1)
        .commands
        .iter()
        .filter(|c| c.copy_len == 10 && c.distance > 100)
        .count();
    assert!(refs >= 30, "only {refs} dictionary references kept");
}

/// Replays `mb` against `data` from `cache` like a decoder; returns whether
/// every copy reproduces the data.
fn replays(
    mb: &krapfli::ir::CompressedMetaBlock,
    data: &[u8],
    start: usize,
    wb: u8,
    cache: [u32; 4],
) -> bool {
    let mut cache = krapfli::distance::DistanceCache(cache);
    let mut pos = start;
    for c in &mb.commands {
        pos += c.insert_len as usize;
        if c.copy_len == 0 {
            continue;
        }
        let want = match c.dist_symbol {
            DistSymbol::Implicit => cache.resolve(0),
            DistSymbol::Cache(k) => cache.resolve(k),
            DistSymbol::Explicit => Some(c.distance),
        };
        if want != Some(c.distance) {
            return false;
        }
        let max = (pos as u32).min((1 << wb) - 16);
        if c.distance > max {
            let offset = c.distance - max - 1;
            let bits = krapfli::dictionary::size_bits(c.copy_len).unwrap();
            let id = offset >> bits;
            let word = krapfli::dictionary::word(c.copy_len, offset & ((1 << bits) - 1)).unwrap();
            pos += krapfli::transform::apply(word, id).unwrap().bytes().len();
            continue;
        }
        let d = c.distance as usize;
        if (0..c.copy_len as usize).any(|q| data[pos + q] != data[pos + q - d]) {
            return false;
        }
        pos += c.copy_len as usize;
        if !matches!(c.dist_symbol, DistSymbol::Implicit | DistSymbol::Cache(0)) {
            cache.push(c.distance);
        }
    }
    true
}

/// After the cache at a block's start changes, short codes are repaired.
#[test]
fn rebase_repairs_short_codes() {
    let mut repaired = 0;
    for seed in 0..400u64 {
        let (stream, data) = ir_gen::stream(seed);
        let Ok((_, traces)) = execute(&stream, &Limits::unlimited()) else {
            continue;
        };
        for (i, tr) in traces.iter().enumerate() {
            let MetaBlock::Compressed(orig) = &stream.meta_blocks[i] else {
                continue;
            };
            let env = MetaBlockEnv {
                data: &data,
                start: tr.start,
                window_bits: stream.window_bits,
            };
            let mut mb = orig.clone();
            let changed = rebase_start_cache(&mut mb, &env, tr.cache_before.0).unwrap();
            assert!(!changed, "seed {seed}: a consistent block was changed");
            let other = [tr.cache_before.0[0] + 1, 1, 2, 3];
            let wb = stream.window_bits;
            if rebase_start_cache(&mut mb, &env, other).unwrap() {
                repaired += 1;
                assert!(!replays(orig, &data, tr.start, wb, other) || orig == &mb);
            }
            assert!(
                replays(&mb, &data, tr.start, wb, other),
                "seed {seed} block {i}"
            );
            let opts = exact();
            meta_block_cost(&mb, &env, &opts).unwrap();
        }
    }
    assert!(repaired > 20);
}

/// Effort levels map to sane settings.
#[test]
fn effort_settings() {
    for level in [0, 1, 5, 10, 50, 100, 1000] {
        let c = ParseConfig::from_effort(&Effort { level, seed: 0 });
        assert!(c.starts >= 1 && c.labels >= 1 && c.iterations >= 1);
        assert!(c.skip_len >= c.length_cap);
    }
}
