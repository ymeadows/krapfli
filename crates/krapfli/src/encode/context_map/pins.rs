//! Exact sizes of context map encodings on generated maps, at every effort and work limit.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    reason = "small test inputs"
)]

use super::*;

/// A deterministic map of `len` values over `trees` trees; `kind` picks the structure.
fn map_of(kind: u32, len: usize, trees: u32) -> Vec<u8> {
    let mut seed = u64::from(kind) * 7919 + len as u64;
    let mut next = move |m: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % m
    };
    let t = u64::from(trees);
    let mut out = Vec::with_capacity(len);
    let mut cur = 0u64;
    while out.len() < len {
        let run = 1 + match kind % 4 {
            0 => next(3) as usize,
            1 => next(40) as usize,
            2 => next(9) as usize,
            _ => 64 + next(64) as usize,
        };
        cur = match kind % 3 {
            0 => next(t),
            1 => (cur + 1 + next(2)) % t,
            _ => {
                if next(3) == 0 {
                    next(t)
                } else {
                    0
                }
            }
        };
        out.extend(std::iter::repeat_n(cur as u8, run));
    }
    out.truncate(len);
    out
}

fn encode(map: &[u8], trees: u32, effort: CodeEffort, limit: u64) -> (u64, u64) {
    let mut work = Work::new(limit);
    let enc = encode_context_map(map, trees, effort, &mut work).unwrap();
    (enc.bits(), work.spent())
}

/// Per map: `(bits, work spent)` of `Fast`, `Exact`, then `Search` with work limits 2000, 20000
/// and unlimited. The maps differ in run structure, tree count, and how well their trees are
/// numbered, so move-to-front, run-length limits, renumbering, and the code search all matter.
const PINS: [[(u64, u64); 5]; 8] = [
    [(72, 0), (72, 0), (72, 2000), (72, 20000), (72, 36608)],
    [(89, 0), (89, 0), (89, 2000), (89, 20000), (87, 84528)],
    [(244, 0), (244, 0), (244, 2000), (244, 20000), (242, 139044)],
    [(40, 0), (40, 0), (40, 2000), (40, 20000), (33, 42112)],
    [
        (1569, 0),
        (1569, 0),
        (1569, 2000),
        (1566, 20000),
        (1548, 337172),
    ],
    [(149, 0), (149, 0), (149, 2000), (142, 20000), (126, 193310)],
    [
        (1030, 0),
        (1029, 0),
        (1029, 2000),
        (1029, 20000),
        (1029, 139924),
    ],
    [(109, 0), (109, 0), (109, 2000), (102, 20000), (97, 193626)],
];

#[test]
fn encoding_sizes_and_work_are_pinned() {
    for kind in 0..8u32 {
        let trees = [2u32, 3, 5, 8, 13, 16, 4, 7][kind as usize];
        let len = [64usize, 128, 256, 192, 640, 320, 900, 512][kind as usize];
        let map = map_of(kind, len, trees);
        let used = u32::from(*map.iter().max().unwrap()) + 1;
        let got = [
            (CodeEffort::Fast, u64::MAX),
            (CodeEffort::Exact, u64::MAX),
            (CodeEffort::Search, 2_000),
            (CodeEffort::Search, 20_000),
            (CodeEffort::Search, u64::MAX),
        ]
        .map(|(effort, limit)| encode(&map, used, effort, limit));
        assert_eq!(got, PINS[kind as usize], "map kind {kind}");
    }
}
