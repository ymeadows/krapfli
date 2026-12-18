// SPDX-License-Identifier: MIT
//! Measurements of the static dictionary index (ignored by default).
//!
//! Run with
//! `cargo test --release -p krapfli-opt --test dict_stats -- --ignored --nocapture`.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build small fixtures with `vec!` and sort and slice them directly"
)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::print_stdout,
    missing_docs
)]

#[path = "dict_common.rs"]
mod common;

use std::time::Instant;

use krapfli::transform;
use krapfli_lz::{Config, MatchFinder};
use krapfli_opt::dict::{DictIndex, DictMatch};

const FAMILIES: [&str; 6] = [
    "identity (t=0)",
    "identity+affix",
    "uppercase-first",
    "uppercase-all",
    "omit-first (C never searches)",
    "omit-last",
];
const OMIT_FIRST: usize = 4;

/// Family of a transform, found by applying it to a probe word.
fn family(t: u32) -> usize {
    let lower = b"abcdefghijklmnopqrstuvwx";
    let out = transform::apply(lower, t).unwrap();
    let o = out.bytes();
    let has = |needle: &[u8]| o.windows(needle.len()).any(|w| w == needle);
    if t == 0 {
        0
    } else if has(lower) {
        1
    } else if has(b"Abcdefghijklmnopqrstuvwx") {
        2
    } else if has(b"ABCDEFGHIJKLMNOPQRSTUVWX") {
        3
    } else if o.first() == Some(&b'a') {
        5
    } else {
        OMIT_FIRST
    }
}

#[derive(Default)]
struct Stats {
    positions: usize,
    with_match: usize,
    with_match4: usize,
    dedup_matches: usize,
    per_transform_matches: [usize; 6],
    positions_by_family: [usize; 6],
    only_omit_first: usize,
    longest_needs_omit_first: usize,
    beats_lz: usize,
    beats_lz_needs_omit_first: usize,
    beats_lz4: usize,
    beats_lz4_needs_omit_first: usize,
}

impl Stats {
    fn add(&mut self, ms: &[DictMatch], lz_longest: u32) {
        self.positions += 1;
        if ms.is_empty() {
            return;
        }
        self.with_match += 1;
        self.with_match4 += usize::from(ms.iter().any(|m| m.len >= 4));
        let mut fams = [false; 6];
        for m in ms {
            let f = family(m.transform_id());
            fams[f] = true;
            self.per_transform_matches[f] += 1;
        }
        for (count, &seen) in self.positions_by_family.iter_mut().zip(&fams) {
            *count += usize::from(seen);
        }
        let only_of = |fam: usize| ms.iter().all(|m| family(m.transform_id()) == fam);
        self.only_omit_first += usize::from(only_of(OMIT_FIRST));
        let longest = ms.iter().map(|m| m.len).max().unwrap();
        let other_longest = ms
            .iter()
            .filter(|m| family(m.transform_id()) != OMIT_FIRST)
            .map(|m| m.len)
            .max()
            .unwrap_or(0);
        let needs = other_longest < longest;
        self.longest_needs_omit_first += usize::from(needs);
        if longest > lz_longest {
            self.beats_lz += 1;
            self.beats_lz_needs_omit_first += usize::from(other_longest <= lz_longest);
        }
        // The C encoder searches the dictionary for lengths >= max(4, best LZ + 1).
        if longest >= 4 && longest > lz_longest {
            self.beats_lz4 += 1;
            self.beats_lz4_needs_omit_first += usize::from(other_longest <= lz_longest.max(3));
        }
    }

    fn print(&self, name: &str) {
        println!("== {name}: {} positions", self.positions);
        println!("  positions with a match (len >= 3): {}", self.with_match);
        println!("  positions with a match (len >= 4): {}", self.with_match4);
        println!(
            "  deduplicated matches (len, copy_len): {}",
            self.dedup_matches
        );
        for (i, name) in FAMILIES.iter().enumerate() {
            println!(
                "  {name:32} positions {:7}  per-transform matches {:8}",
                self.positions_by_family[i], self.per_transform_matches[i]
            );
        }
        println!(
            "  positions whose matches are all omit-first: {}",
            self.only_omit_first
        );
        println!(
            "  positions whose longest match needs omit-first: {}",
            self.longest_needs_omit_first
        );
        println!(
            "  positions with a dict match longer than the longest LZ match: {} \
             (of which only via omit-first: {})",
            self.beats_lz, self.beats_lz_needs_omit_first
        );
        println!(
            "  same, dict match >= 4 bytes: {} (of which only via omit-first: {})",
            self.beats_lz4, self.beats_lz4_needs_omit_first
        );
    }
}

fn measure_file(index: &DictIndex, name: &str, data: &[u8]) {
    let mut out = Vec::new();
    let (mut secs, mut secs_pt, mut total) = (f64::MAX, f64::MAX, 0usize);
    for _ in 0..3 {
        let start = Instant::now();
        total = 0;
        for pos in 0..data.len() {
            out.clear();
            index.matches_at(data, pos, &mut out);
            total += out.len();
        }
        secs = secs.min(start.elapsed().as_secs_f64());
        let start = Instant::now();
        for pos in 0..data.len() {
            out.clear();
            index.matches_at_per_transform(data, pos, &mut out);
        }
        secs_pt = secs_pt.min(start.elapsed().as_secs_f64());
    }
    let mut stats = Stats {
        dedup_matches: total,
        ..Stats::default()
    };
    let mut finder = MatchFinder::new(data, Config::exact()).unwrap();
    let mut lz = Vec::new();
    for pos in 0..data.len() {
        finder.next_matches(&mut lz).unwrap();
        let lz_longest = lz.last().map_or(0, |m| m.len);
        out.clear();
        index.matches_at_per_transform(data, pos, &mut out);
        stats.add(&out, lz_longest);
    }
    let mib = data.len() as f64 / (1024.0 * 1024.0);
    stats.print(name);
    println!(
        "  throughput: matches_at {:.1} MiB/s, matches_at_per_transform {:.1} MiB/s",
        mib / secs,
        mib / secs_pt
    );
}

#[test]
#[ignore = "measurement; run with --release --ignored --nocapture"]
fn measure() {
    let start = Instant::now();
    let index = DictIndex::new().unwrap();
    println!(
        "index build {:.1} ms, heap {:.2} MiB, {} trie nodes",
        start.elapsed().as_secs_f64() * 1000.0,
        index.heap_bytes() as f64 / (1024.0 * 1024.0),
        index.node_count()
    );
    measure_file(&index, "alice29.txt", &common::read(common::ALICE));
    for (name, rel) in [
        ("rfc7932-brotli.html", common::HTML),
        ("jquery-3.7.1.js", common::JS),
    ] {
        if let Some(data) = common::read_corpus(rel) {
            measure_file(&index, name, &data);
        }
    }
}

#[test]
fn families_cover_rfc_counts() {
    let mut counts = [0usize; 6];
    for t in 0..transform::NUM_TRANSFORMS {
        counts[family(t)] += 1;
    }
    assert_eq!(counts[OMIT_FIRST], 8);
    assert_eq!(counts[5], 10);
    assert_eq!(counts.iter().sum::<usize>(), 121);
}
