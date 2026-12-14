#![no_main]
// SPDX-License-Identifier: MIT
//! Differential fuzzing of krapfli-seed against the vendored C encoder
//! (krapfli-cref, google/brotli v1.2.1): every input must encode without a
//! panic, and to the same bytes, at every configuration krapfli uses.
//!
//! The first two bytes pick the configuration (quality 10 or 11, lgwin 10 to
//! 24, mode, block size, size hint); the rest, up to 2 KiB, is the input. Both encoders at
//! quality 10 and 11 cost milliseconds per KiB under the fuzz build, so 64 KiB inputs (the
//! former limit) ran at about 50 executions per second.
use libfuzzer_sys::fuzz_target;

const MAX_INPUT: usize = 1 << 11;
const LGBLOCKS: [u8; 6] = [0, 16, 18, 20, 22, 24];

fuzz_target!(|data: &[u8]| {
    let [a, b, rest @ ..] = data else { return };
    let input = &rest[..rest.len().min(MAX_INPUT)];
    let quality = 10 + (a & 1);
    let lgwin = 10 + (a >> 1) % 15;
    let modes = [
        (krapfli_seed::Mode::Generic, krapfli_cref::Mode::Generic),
        (krapfli_seed::Mode::Text, krapfli_cref::Mode::Text),
        (krapfli_seed::Mode::Font, krapfli_cref::Mode::Font),
    ];
    let (mode, cmode) = modes[usize::from(b % 3)];
    let lgblock = LGBLOCKS[usize::from((b / 3) % 6)];
    let hint = (b / 18) & 1 == 1 && !input.is_empty();
    let size_hint = hint.then_some(input.len() as u64);
    let rust = krapfli_seed::compress(
        input,
        &krapfli_seed::Params {
            quality,
            lgwin,
            lgblock,
            mode,
            size_hint,
            ..krapfli_seed::Params::default()
        },
    )
    .expect("krapfli-seed rejected valid parameters");
    let c = krapfli_cref::compress(
        input,
        &krapfli_cref::Params {
            quality,
            lgwin,
            lgblock,
            mode: cmode,
            size_hint,
            ..krapfli_cref::Params::default()
        },
    )
    .expect("krapfli-cref rejected valid parameters");
    assert!(
        rust == c,
        "q{quality} lgwin{lgwin} lgblock{lgblock} mode {} hint {hint}: {} bytes (Rust) versus {} (C)",
        b % 3,
        rust.len(),
        c.len()
    );
});
