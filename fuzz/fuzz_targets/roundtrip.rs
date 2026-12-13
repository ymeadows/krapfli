#![no_main]
// SPDX-License-Identifier: MIT
//! parse -> serialize (several option sets) -> decode equals the original,
//! the reference accepts the serialized stream, and costs equal bits.
use krapfli::ir::MetaBlock;
use krapfli::{BlockEncoding, Limits, MetaBlockEnv};
use krapfli_fuzz::{RefResult, assert_strongest_not_larger, ref_decode};
use libfuzzer_sys::fuzz_target;

const CAP: usize = 1 << 22;

fuzz_target!(|data: &[u8]| {
    let limits = Limits {
        max_output_bytes: CAP,
        max_memory_bytes: 1 << 28,
    };
    let Ok((stream, out)) = krapfli::parse_with_output(data, &limits) else {
        return;
    };
    let (_, traces) = krapfli::interpret::execute(&stream, &limits).expect("parsed IR executes");
    assert_strongest_not_larger(&stream);
    for opts in krapfli_fuzz::options_for(data) {
        {
            {
                let (bytes, reports) = krapfli::serialize_report(&stream, &opts)
                    .unwrap_or_else(|e| panic!("serialize failed {e:?} {opts:?}"));
                let back = krapfli::decode(&bytes, &limits).expect("own decode of serialized");
                assert!(back == out, "round trip differs {opts:?}");
                match ref_decode(&bytes, CAP) {
                    RefResult::Ok(r) => assert!(r == out, "reference output differs {opts:?}"),
                    other => panic!("reference rejects serialized stream: {other:?} {opts:?}"),
                }
                let bits = krapfli::stream_bits(&stream, &opts).expect("stream_bits");
                assert_eq!(
                    bits,
                    u64::try_from(bytes.len()).unwrap() * 8,
                    "stream_bits {opts:?}"
                );
                for ((mb, report), trace) in stream.meta_blocks.iter().zip(&reports).zip(&traces) {
                    let MetaBlock::Compressed(c) = mb else {
                        continue;
                    };
                    if report.encoding != BlockEncoding::Compressed {
                        continue;
                    }
                    let env = MetaBlockEnv {
                        data: &out,
                        start: trace.start,
                        window_bits: stream.window_bits,
                    };
                    let cost = krapfli::meta_block_cost(c, &env, &opts).expect("cost");
                    assert_eq!(cost.total(), report.bits, "cost differs from bits {opts:?}");
                }
                // Serializing the re-parsed stream must be stable in output.
                let (again, _) = krapfli::parse_with_output(&bytes, &limits).expect("re-parse");
                let i = krapfli::interpret(&again, &limits).expect("re-interpret");
                assert!(i == out);
            }
        }
    }
});
