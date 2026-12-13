#![no_main]
// SPDX-License-Identifier: MIT
//! Differential decoding against the upstream C decoder.
use krapfli::{Error, Limits};
use krapfli_fuzz::{RefResult, ref_decode};
use libfuzzer_sys::fuzz_target;

const CAP: usize = 1 << 22;

fuzz_target!(|data: &[u8]| {
    let limits = Limits {
        max_output_bytes: CAP,
        max_memory_bytes: 1 << 28,
    };
    let mine = krapfli::decode(data, &limits);
    let theirs = ref_decode(data, CAP);
    match (&mine, &theirs) {
        (Err(Error::OutputLimit | Error::MemoryLimit), _) | (_, RefResult::TooBig) => {}
        (Ok(a), RefResult::Ok(b)) => assert!(a == b, "outputs differ"),
        (Err(_), RefResult::Err(_)) => {}
        (Ok(_), RefResult::Err(code)) => panic!("krapfli accepts, reference rejects with {code}"),
        (Err(e), RefResult::Ok(_)) => panic!("krapfli rejects with {e:?}, reference accepts"),
    }
});
