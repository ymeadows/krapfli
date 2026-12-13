// SPDX-License-Identifier: MIT
//! Random hostile inputs to public helper functions must not panic.
use krapfli::ir::PrefixCode;

#[test]
fn helpers_never_panic() {
    let mut x = 0x1234_5678_9abc_def1u64;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for _ in 0..200_000 {
        let n = (next() % 800) as usize;
        let lens: Vec<u8> = (0..n).map(|_| (next() % 20) as u8).collect();
        let alphabet = (next() % 1000) as u32;
        let code = if next() % 4 == 0 {
            PrefixCode::Single((next() % 70000) as u16)
        } else {
            PrefixCode::Lengths(lens.clone())
        };
        let _ = krapfli::prefix::choose_encoding(&code, alphabet);
        let _ = krapfli::prefix::encoded_code_cost(&code, alphabet);
        let _ = krapfli::prefix::canonical_codes(&lens);
        let _ = krapfli::prefix::kraft_sum(&lens);
        let _ = krapfli::prefix::is_valid_code(&code, alphabet as usize);
        let hist: Vec<u32> = (0..n)
            .map(|_| {
                if next() % 3 == 0 {
                    0
                } else {
                    (next() % 5000) as u32
                }
            })
            .collect();
        let _ = krapfli::prefix::optimal_code(&hist, (next() % 18) as u8);
        let _ = krapfli::prefix::smooth_for_rle(&hist);
        let p = krapfli::ir::DistanceParams {
            npostfix: (next() % 256) as u8,
            ndirect: (next() % 256) as u8,
        };
        let _ = p.alphabet_size();
        let _ = p.symbol_base((next() % 2000) as u32);
        let _ = p.encode(next() as u32);
        let _ = krapfli::tables::split_command((next() % 1000) as u32);
    }
}
