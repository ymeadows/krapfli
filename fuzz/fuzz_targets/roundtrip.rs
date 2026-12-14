#![no_main]
// SPDX-License-Identifier: MIT
//! parse -> serialize (several option sets) -> decode equals the original,
//! the reference accepts the serialized stream, and costs equal bits.
use krapfli::ir::MetaBlock;
use krapfli::{BlockEncoding, Limits, MetaBlockEnv};
use krapfli_fuzz::{RefResult, assert_strongest_not_larger, ref_decode};
use libfuzzer_sys::fuzz_target;

/// Largest input processed (CI also passes `-max_len`).
const MAX_INPUT: usize = 16384;
/// Cap on decoded size; serialization cost grows with it.
const CAP: usize = 1 << 20;

fuzz_target!(|data: &[u8]| {
    let limits = Limits {
        max_output_bytes: CAP,
        max_memory_bytes: 1 << 28,
    };
    if data.len() > MAX_INPUT {
        return;
    }
    let Ok((stream, out)) = krapfli::parse_with_output(data, &limits) else {
        return;
    };
    let (_, traces) = krapfli::interpret::execute(&stream, &limits).expect("parsed IR executes");
    if krapfli_fuzz::one_in(data, 16, 2) && krapfli_fuzz::search_affordable(&stream, out.len()) {
        assert_strongest_not_larger(&stream);
    }
    // `stream_bits` and `meta_block_cost` each repeat the whole encoding plan, so those checks
    // run on one input in 4.
    let deep = krapfli_fuzz::one_in(data, 4, 3);
    for opts in krapfli_fuzz::options_for_stream(data, &stream, out.len()) {
        {
            {
                let (bytes, reports) = krapfli::serialize_report(&stream, &opts)
                    .unwrap_or_else(|e| panic!("serialize failed {e:?} {opts:?}"));
                let back = krapfli::decode(&bytes, &limits).expect("own decode of serialized");
                assert!(back == out, "round trip differs {opts:?}");
                match ref_decode(&bytes, out.len()) {
                    RefResult::Ok(r) => assert!(r == out, "reference output differs {opts:?}"),
                    other => panic!("reference rejects serialized stream: {other:?} {opts:?}"),
                }
                if deep {
                    let bits = krapfli::stream_bits(&stream, &opts).expect("stream_bits");
                    assert_eq!(
                        bits,
                        u64::try_from(bytes.len()).unwrap() * 8,
                        "stream_bits {opts:?}"
                    );
                }
                for ((mb, report), trace) in stream.meta_blocks.iter().zip(&reports).zip(&traces) {
                    if !deep {
                        break;
                    }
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
