// SPDX-License-Identifier: MIT
//! Edge cases and pathological inputs.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

mod common;

use common::{check_invariants, oracle, pseudo_random, stream};
use krapfli_lz::{Config, Error, Match, MatchFinder, MatchTable, longest_match_at_distance};

fn modes() -> [Config; 4] {
    [
        Config::exact(),
        Config::practical(),
        Config {
            depth: Some(4),
            ..Config::exact()
        },
        Config {
            nice_len: Some(8),
            ..Config::exact()
        },
    ]
}

/// Expected frontier for a sequence with exact period `p` whose bytes inside one
/// period are distinct: only multiples of `p` match, and the nearest runs to the end.
fn periodic_expect(n: usize, p: usize, i: usize, max_len: usize) -> Vec<Match> {
    if i >= p && n - i >= 2 {
        vec![Match {
            len: (n - i).min(max_len) as u32,
            dist: p as u32,
        }]
    } else {
        vec![]
    }
}

#[test]
fn empty_input() {
    for cfg in modes() {
        let mut f = MatchFinder::new(&[], cfg).unwrap();
        assert!(f.is_finished());
        assert_eq!(f.position(), 0);
        assert_eq!(f.next_matches(&mut Vec::new()), Err(Error::OutOfRange));
        assert_eq!(f.skip(1), Err(Error::OutOfRange));
        let t = MatchTable::build(&[], 0..0, cfg).unwrap();
        assert_eq!(t.total_matches(), 0);
    }
}

#[test]
fn one_and_two_bytes() {
    for cfg in modes() {
        assert_eq!(stream(b"x", cfg), [vec![]]);
        assert_eq!(stream(b"xx", cfg), [vec![], vec![]]);
        assert_eq!(
            stream(b"xxx", cfg),
            [vec![], vec![Match { len: 2, dist: 1 }], vec![]]
        );
    }
}

#[test]
fn bad_config_is_rejected() {
    let cfg = Config {
        depth: Some(0),
        ..Config::exact()
    };
    assert!(matches!(
        MatchFinder::new(b"abc", cfg),
        Err(Error::InvalidConfig(_))
    ));
    assert!(matches!(
        MatchTable::build(b"abc", 0..1, cfg),
        Err(Error::InvalidConfig(_))
    ));
}

#[test]
fn zeros_one_mib_all_modes() {
    let data = vec![0u8; 1 << 20];
    let n = data.len();
    for cfg in modes() {
        for (i, ms) in stream(&data, cfg).iter().enumerate() {
            let expect = if i >= 1 && n - i >= 2 {
                vec![Match {
                    len: (n - i) as u32,
                    dist: 1,
                }]
            } else {
                vec![]
            };
            assert_eq!(ms, &expect, "{cfg:?} position {i}");
        }
    }
}

#[test]
fn zeros_with_small_caps_and_windows() {
    let data = vec![0u8; 5000];
    let cfg = Config {
        max_len: 258,
        max_distance: 1,
        ..Config::exact()
    };
    let got = stream(&data, cfg);
    for (i, ms) in got.iter().enumerate() {
        assert_eq!(ms, &periodic_expect(data.len(), 1, i, 258), "position {i}");
    }
}

#[test]
fn periodic_patterns() {
    for p in [2usize, 3, 7] {
        let data: Vec<u8> = (0..100_000).map(|i| b"abcdefg"[i % p]).collect();
        for cfg in modes() {
            for (i, ms) in stream(&data, cfg).iter().enumerate() {
                assert_eq!(
                    ms,
                    &periodic_expect(data.len(), p, i, usize::MAX),
                    "p {p} position {i}"
                );
            }
        }
    }
}

#[test]
fn structured_inputs_match_oracle() {
    let mut fib = vec![b'a'];
    let mut prev = vec![b'b'];
    while fib.len() < 1500 {
        let next = [fib.clone(), prev].concat();
        prev = fib;
        fib = next;
    }
    fib.truncate(1500);
    let aab: Vec<u8> = (0..700).map(|i| b"aab"[i % 3]).collect();
    let thue: Vec<u8> = (0u32..1024).map(|i| (i.count_ones() % 2) as u8).collect();
    for data in [fib, aab, thue] {
        for max_distance in [1, 5, 64, 100_000] {
            let cfg = Config {
                max_distance,
                ..Config::exact()
            };
            assert_eq!(
                stream(&data, cfg),
                oracle(&data, &cfg),
                "window {max_distance}"
            );
        }
    }
}

#[test]
fn match_runs_to_end_of_data() {
    let data = b"hello world, hello";
    let got = stream(data, Config::exact());
    assert_eq!(got[13], [Match { len: 5, dist: 13 }]);
    assert_eq!(got[16], [Match { len: 2, dist: 13 }]);
    assert_eq!(got[17], []);
    assert_eq!(longest_match_at_distance(data, 13, 13, usize::MAX), 5);
}

#[test]
fn practical_mode_on_large_mixed_input_keeps_invariants() {
    let mut data = pseudo_random(200_000, 4, 7);
    let copy = data[1000..60_000].to_vec();
    data.extend_from_slice(&copy);
    data.extend(std::iter::repeat_n(9u8, 50_000));
    for cfg in [
        Config::practical(),
        Config {
            depth: Some(16),
            nice_len: Some(32),
            ..Config::exact()
        },
    ] {
        for (i, ms) in stream(&data, cfg).iter().enumerate() {
            check_invariants(&data, &cfg, i, ms);
        }
    }
}

#[test]
fn appends_to_existing_output() {
    let mut f = MatchFinder::new(b"abab", Config::exact()).unwrap();
    f.skip(2).unwrap();
    let sentinel = Match { len: 99, dist: 99 };
    let mut out = vec![sentinel];
    f.next_matches(&mut out).unwrap();
    assert_eq!(out, [sentinel, Match { len: 2, dist: 2 }]);
    assert_eq!(f.remaining(), 1);
}
