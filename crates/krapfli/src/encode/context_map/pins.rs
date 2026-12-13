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

/// Digest of everything that defines the written form: run limit, move-to-front, tree order, and
/// the symbols. Equal-size encodings can differ here, which pins how ties are resolved.
fn shape(enc: &ContextMapEncoding) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ u64::from(enc.rle_max) ^ (u64::from(enc.imtf) << 8);
    let words = enc.order.iter().map(|&o| o as u64).chain([u64::MAX]).chain(
        enc.symbols
            .iter()
            .map(|&(s, e)| u64::from(s) << 32 | u64::from(e)),
    );
    for w in words {
        h = (h ^ w).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn encode(map: &[u8], trees: u32, effort: CodeEffort, limit: u64) -> (u64, u64, u64) {
    let mut work = Work::new(limit);
    let enc = encode_context_map(map, trees, effort, &mut work).unwrap();
    (enc.bits(), work.spent(), shape(&enc))
}

/// Per map: `(bits, work spent, shape digest)` of `Fast`, `Exact`, then `Search` with work limits
/// 2000, 20000 and unlimited. The maps differ in run structure, tree count, and how well their
/// trees are numbered, so move-to-front, run-length limits, renumbering, and the code search all
/// matter. The digest covers the run limit, move-to-front, tree order, symbols, and code lengths,
/// so equal-size alternatives that differ in form are told apart.
const PINS: [[(u64, u64, u64); 5]; 16] = [
    [
        (72, 0, 14674425510830748782),
        (72, 0, 14674425510830748782),
        (72, 2000, 14674425510830748782),
        (72, 20000, 14674425510830748782),
        (72, 36608, 14674425510830748782),
    ],
    [
        (89, 0, 9127108216784363797),
        (89, 0, 9127108216784363797),
        (89, 2000, 9127108216784363797),
        (89, 20000, 9127108216784363797),
        (87, 84528, 12708174522985168527),
    ],
    [
        (244, 0, 12331372773379439467),
        (244, 0, 12331372773379439467),
        (244, 2000, 12331372773379439467),
        (244, 20000, 12331372773379439467),
        (242, 139044, 18135278618161416674),
    ],
    [
        (40, 0, 16294001973036716758),
        (40, 0, 16294001973036716758),
        (40, 2000, 16294001973036716758),
        (40, 20000, 16294001973036716758),
        (33, 42112, 367163909043073175),
    ],
    [
        (1569, 0, 13710249489956947310),
        (1569, 0, 13710249489956947310),
        (1569, 2000, 13710249489956947310),
        (1566, 20000, 13710249489956947310),
        (1548, 337172, 14935880642650523262),
    ],
    [
        (149, 0, 4612252628891392736),
        (149, 0, 4612252628891392736),
        (149, 2000, 4612252628891392736),
        (142, 20000, 4612252628891392736),
        (126, 193310, 7435804286165615404),
    ],
    [
        (1030, 0, 12002904481724054703),
        (1029, 0, 8734169948976559725),
        (1029, 2000, 8734169948976559725),
        (1029, 20000, 8734169948976559725),
        (1029, 139924, 8734169948976559725),
    ],
    [
        (109, 0, 16913812624775110402),
        (109, 0, 16913812624775110402),
        (109, 2000, 16913812624775110402),
        (102, 20000, 16913812624775110402),
        (97, 193626, 9758855558660318362),
    ],
    [
        (429, 0, 10615257088472494760),
        (429, 0, 10615257088472494760),
        (429, 2000, 10615257088472494760),
        (429, 20000, 10615257088472494760),
        (426, 145962, 13455040991664217736),
    ],
    [
        (232, 0, 18073745699712690529),
        (232, 0, 18073745699712690529),
        (232, 2000, 18073745699712690529),
        (225, 20000, 18073745699712690529),
        (219, 296859, 13468119788955239512),
    ],
    [
        (846, 0, 8486658679478909720),
        (846, 0, 8486658679478909720),
        (846, 2000, 8486658679478909720),
        (846, 20000, 8486658679478909720),
        (844, 72196, 9022718646405869464),
    ],
    [
        (6, 0, 8135150278938977358),
        (6, 0, 8135150278938977358),
        (6, 520, 8135150278938977358),
        (6, 520, 8135150278938977358),
        (6, 520, 8135150278938977358),
    ],
    [
        (701, 0, 9685614482209514894),
        (701, 0, 9685614482209514894),
        (701, 2000, 9685614482209514894),
        (701, 20000, 9685614482209514894),
        (699, 85972, 8492467674540100500),
    ],
    [
        (376, 0, 4074211167159892131),
        (376, 0, 4074211167159892131),
        (376, 2000, 4074211167159892131),
        (362, 20000, 4074211167159892131),
        (362, 491829, 4074211167159892131),
    ],
    [
        (116, 0, 5208709242551915680),
        (116, 0, 5208709242551915680),
        (116, 2000, 5208709242551915680),
        (116, 20000, 5208709242551915680),
        (116, 56558, 5208709242551915680),
    ],
    [
        (58, 0, 15376913135590441386),
        (58, 0, 15376913135590441386),
        (58, 2000, 15376913135590441386),
        (58, 20000, 15376913135590441386),
        (58, 55124, 15376913135590441386),
    ],
];

#[test]
fn encoding_sizes_and_work_are_pinned() {
    for kind in 0..16u32 {
        let trees = [2u32, 3, 5, 8, 13, 16, 4, 7, 6, 9, 3, 11, 5, 14, 2, 10][kind as usize];
        let len = [
            64usize, 128, 256, 192, 640, 320, 900, 512, 300, 450, 700, 260, 380, 600, 220, 420,
        ][kind as usize];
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
