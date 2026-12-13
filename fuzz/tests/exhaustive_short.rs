// SPDX-License-Identifier: MIT
//! Every input of up to 3 bytes, plus random short inputs, against the reference.
use krapfli::Limits;
use krapfli_fuzz::{RefResult, ref_decode};

fn check(input: &[u8]) {
    let limits = Limits {
        max_output_bytes: 1 << 20,
        max_memory_bytes: 1 << 26,
    };
    let mine = krapfli::decode(input, &limits);
    let theirs = ref_decode(input, 1 << 20);
    match (&mine, &theirs) {
        (Ok(a), RefResult::Ok(b)) => assert_eq!(a, b, "{input:02x?}"),
        (Err(_), RefResult::Err(_)) => {}
        _ => panic!("{input:02x?}: mine {mine:?} theirs {theirs:?}"),
    }
}

#[test]
fn exhaustive_up_to_3_bytes() {
    check(&[]);
    for a in 0..=255u8 {
        check(&[a]);
        for b in 0..=255u8 {
            check(&[a, b]);
            for c in 0..=255u8 {
                check(&[a, b, c]);
            }
        }
    }
}

#[test]
fn random_short() {
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    for _ in 0..20_000_000u32 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let len = 4 + (x % 6) as usize;
        let bytes = x.to_le_bytes();
        let mut v = bytes[..len.min(8)].to_vec();
        v.resize(len, (x >> 40) as u8);
        check(&v);
    }
}
