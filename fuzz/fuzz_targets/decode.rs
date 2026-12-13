#![no_main]
// SPDX-License-Identifier: MIT
//! Arbitrary bytes into parse and decode: no panic, bounded memory, and
//! parse and decode agree.
use krapfli::Limits;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let limits = Limits {
        max_output_bytes: 1 << 22,
        max_memory_bytes: 1 << 26,
    };
    let d = krapfli::decode(data, &limits);
    let p = krapfli::parse_with_output(data, &limits);
    match (&d, &p) {
        (Ok(a), Ok((stream, b))) => {
            assert_eq!(a, b, "decode and parse outputs differ");
            let i =
                krapfli::interpret(stream, &Limits::unlimited()).expect("parsed IR must interpret");
            assert_eq!(&i, a, "interpret differs from decode");
        }
        (Err(_), Err(_)) => {}
        (Ok(_), Err(e)) | (Err(e), Ok(_)) => {
            // Memory accounting differs between record and non-record modes.
            assert!(
                matches!(e, krapfli::Error::MemoryLimit),
                "decode/parse disagree: {d:?} vs {:?}",
                p.as_ref().map(|_| ())
            );
        }
    }
});
