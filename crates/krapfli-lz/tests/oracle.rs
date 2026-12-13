// SPDX-License-Identifier: MIT
//! Property tests: exact and nice modes against a brute-force oracle, and structural
//! invariants, skip equivalence, and table equivalence in every mode.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::indexing_slicing
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

mod common;

use common::{check_invariants, lz_like, nice_prefix, oracle, stream};
use krapfli_lz::{Config, DEFAULT_MAX_LEN, MAX_DISTANCE, MatchFinder, MatchTable};
use proptest::prelude::*;

fn alphabet() -> impl Strategy<Value = u8> {
    prop::sample::select(vec![1u8, 2, 4, 255])
}

/// Random bytes over a small alphabet, or LZ-like data with long repeats.
fn input() -> impl Strategy<Value = Vec<u8>> {
    let random = (alphabet(), prop::collection::vec(any::<u8>(), 0..2000)).prop_map(|(a, v)| {
        v.into_iter()
            .map(|b| if a == 255 { b } else { b % a })
            .collect()
    });
    let lz = (
        alphabet(),
        prop::collection::vec(any::<(bool, u16, u16, u8)>(), 0..60),
    )
        .prop_map(|(a, ops)| {
            let mut v = lz_like(&ops, a);
            v.truncate(2000);
            v
        });
    prop_oneof![random, lz]
}

fn exact_config() -> impl Strategy<Value = Config> {
    let dist = prop::sample::select(vec![1usize, 2, 3, 5, 16, 100, 1000, MAX_DISTANCE]);
    let min_len = prop::sample::select(vec![2u32, 3, 4, 7]);
    let extra = prop::sample::select(vec![0u32, 1, 5, 30, 200, DEFAULT_MAX_LEN]);
    (dist, min_len, extra).prop_map(|(max_distance, min_len, extra)| Config {
        max_distance,
        min_len,
        max_len: min_len.saturating_add(extra),
        depth: None,
        nice_len: None,
    })
}

fn any_config() -> impl Strategy<Value = Config> {
    let depth = prop::option::of(prop::sample::select(vec![1u32, 2, 3, 8, 64]));
    let nice = prop::option::of(prop::sample::select(vec![0u32, 1, 6, 40, 500]));
    (exact_config(), depth, nice).prop_map(|(c, depth, nice)| Config {
        depth,
        nice_len: nice.map(|n| c.min_len + n),
        ..c
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn exact_mode_equals_oracle(data in input(), cfg in exact_config()) {
        let got = stream(&data, cfg);
        let want = oracle(&data, &cfg);
        for (i, (g, w)) in got.iter().zip(&want).enumerate() {
            prop_assert_eq!(g, w, "position {}", i);
        }
        prop_assert_eq!(got.len(), data.len());
    }

    #[test]
    fn nice_mode_equals_oracle_prefix(data in input(), cfg in exact_config(), nice in 0u32..64) {
        let cfg = Config { nice_len: Some(cfg.min_len + nice), ..cfg };
        let key_len = (cfg.min_len + nice).min(cfg.max_len);
        let got = stream(&data, cfg);
        let want = oracle(&data, &Config { nice_len: None, ..cfg });
        for (i, (g, w)) in got.iter().zip(&want).enumerate() {
            prop_assert_eq!(g, &nice_prefix(w, key_len), "position {}", i);
        }
    }

    #[test]
    fn invariants_hold_in_every_mode(data in input(), cfg in any_config()) {
        for (i, ms) in stream(&data, cfg).iter().enumerate() {
            check_invariants(&data, &cfg, i, ms);
        }
    }

    #[test]
    fn skip_is_equivalent(data in input(), cfg in any_config(), split in any::<prop::sample::Index>()) {
        let all = stream(&data, cfg);
        let k = split.index(data.len() + 1);
        let mut f = MatchFinder::new(&data, cfg).unwrap();
        f.skip(k).unwrap();
        prop_assert_eq!(f.position(), k);
        for want in &all[k..] {
            let mut out = Vec::new();
            f.next_matches(&mut out).unwrap();
            prop_assert_eq!(&out, want);
        }
        prop_assert!(f.is_finished());
    }

    #[test]
    fn table_equals_stream(
        data in input(),
        cfg in any_config(),
        a in any::<prop::sample::Index>(),
        b in any::<prop::sample::Index>(),
    ) {
        let all = stream(&data, cfg);
        let (mut lo, mut hi) = (a.index(data.len() + 1), b.index(data.len() + 1));
        if lo > hi {
            core::mem::swap(&mut lo, &mut hi);
        }
        let t = MatchTable::build(&data, lo..hi, cfg).unwrap();
        prop_assert_eq!(t.range(), lo..hi);
        for (pos, want) in all.iter().enumerate() {
            let expect: &[_] = if (lo..hi).contains(&pos) { want } else { &[] };
            prop_assert_eq!(t.get(pos), expect);
        }
        prop_assert_eq!(t.total_matches(), all[lo..hi].iter().map(Vec::len).sum::<usize>());
    }

    #[test]
    fn deterministic(data in input(), cfg in any_config()) {
        prop_assert_eq!(stream(&data, cfg), stream(&data, cfg));
    }
}
