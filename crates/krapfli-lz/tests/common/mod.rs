// SPDX-License-Identifier: MIT
//! Shared helpers for the integration tests: a brute-force oracle, invariant checks,
//! and input generators.

#![allow(
    dead_code,
    unreachable_pub,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::missing_panics_doc,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use krapfli_lz::{Config, Match, MatchFinder, longest_match_at_distance};

/// Brute-force longest match, byte by byte.
pub fn naive_len(data: &[u8], i: usize, d: usize, max_len: usize) -> usize {
    let mut l = 0;
    while l < max_len && i + l < data.len() && data[i + l] == data[i - d + l] {
        l += 1;
    }
    l
}

/// The exact Pareto frontier at every position, by brute force over every distance.
pub fn oracle(data: &[u8], cfg: &Config) -> Vec<Vec<Match>> {
    let max_len = cfg.max_len as usize;
    (0..data.len())
        .map(|i| {
            let mut out = Vec::new();
            let mut best = 0;
            for d in 1..=i.min(cfg.max_distance) {
                let l = naive_len(data, i, d, max_len);
                if l >= cfg.min_len as usize && l > best {
                    out.push(Match {
                        len: l as u32,
                        dist: d as u32,
                    });
                    best = l;
                }
            }
            out
        })
        .collect()
}

/// What nice mode (unlimited depth) must report: the exact frontier cut after its
/// first entry with `len >= min(nice_len, max_len)`.
pub fn nice_prefix(exact: &[Match], key_len: u32) -> Vec<Match> {
    let mut out = Vec::new();
    for m in exact {
        out.push(*m);
        if m.len >= key_len {
            break;
        }
    }
    out
}

/// Every position's frontier from a streaming finder.
pub fn stream(data: &[u8], cfg: Config) -> Vec<Vec<Match>> {
    let mut f = MatchFinder::new(data, cfg).unwrap();
    let mut all = Vec::with_capacity(data.len());
    while !f.is_finished() {
        let mut out = Vec::new();
        f.next_matches(&mut out).unwrap();
        all.push(out);
    }
    all
}

/// Structural invariants that hold in every mode.
pub fn check_invariants(data: &[u8], cfg: &Config, pos: usize, ms: &[Match]) {
    let window = pos.min(cfg.max_distance);
    let cap = (cfg.max_len as usize).min(data.len() - pos);
    for (k, m) in ms.iter().enumerate() {
        let (len, dist) = (m.len as usize, m.dist as usize);
        assert!(
            dist >= 1 && dist <= window,
            "pos {pos}: dist {dist} outside window {window}"
        );
        assert!(
            len >= cfg.min_len as usize && len <= cap,
            "pos {pos}: len {len} cap {cap}"
        );
        assert_eq!(
            longest_match_at_distance(data, pos, dist, cfg.max_len as usize),
            len,
            "pos {pos}: reported len is not the true length at dist {dist}"
        );
        if k > 0 {
            assert!(
                ms[k - 1].len < m.len && ms[k - 1].dist < m.dist,
                "pos {pos}: not increasing"
            );
        }
    }
}

/// Builds data from a script of literal runs and back-copies (with overlap), which
/// produces long and nested repeats that random bytes never do.
pub fn lz_like(ops: &[(bool, u16, u16, u8)], alphabet: u8) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    for &(copy, a, b, seed) in ops {
        if copy && !out.is_empty() {
            let dist = 1 + (a as usize % out.len());
            let len = b as usize % 300;
            for _ in 0..len {
                out.push(out[out.len() - dist]);
            }
        } else {
            let mut x = u32::from(seed)
                .wrapping_mul(2_654_435_761)
                .wrapping_add(u32::from(a));
            for _ in 0..(b % 16) {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                out.push(((x >> 16) % u32::from(alphabet.max(1))) as u8);
            }
        }
    }
    out
}

/// A deterministic pseudo-random byte stream (xorshift).
pub fn pseudo_random(n: usize, alphabet: u32, mut seed: u64) -> Vec<u8> {
    (0..n)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            ((seed >> 32) % u64::from(alphabet)) as u8
        })
        .collect()
}
