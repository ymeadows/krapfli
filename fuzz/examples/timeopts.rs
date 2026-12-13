// SPDX-License-Identifier: MIT
//! Times each phase of the roundtrip check for one input file.
use krapfli::ir::MetaBlock;
use krapfli::{BlockEncoding, Limits, MetaBlockEnv};
use krapfli_fuzz::ref_decode;
use std::time::Instant;

fn main() {
    let path = std::env::args().nth(1).expect("path");
    let data = std::fs::read(path).unwrap();
    let limits = Limits {
        max_output_bytes: 1 << 22,
        max_memory_bytes: 1 << 28,
    };
    let t = Instant::now();
    let (stream, out) = krapfli::parse_with_output(&data, &limits).unwrap();
    eprintln!(
        "{:8.2}s parse, out {} bytes",
        t.elapsed().as_secs_f64(),
        out.len()
    );
    let t = Instant::now();
    let (_, traces) = krapfli::interpret::execute(&stream, &limits).unwrap();
    eprintln!("{:8.2}s execute", t.elapsed().as_secs_f64());
    let t = Instant::now();
    krapfli_fuzz::assert_strongest_not_larger(&stream);
    eprintln!("{:8.2}s strongest_vs_default", t.elapsed().as_secs_f64());
    for opts in krapfli_fuzz::all_options().into_iter().take(3) {
        let t = Instant::now();
        let (bytes, reports) = krapfli::serialize_report(&stream, &opts).unwrap();
        eprintln!("{:8.2}s serialize {opts:?}", t.elapsed().as_secs_f64());
        let t = Instant::now();
        let _ = krapfli::decode(&bytes, &limits).unwrap();
        eprintln!("{:8.2}s decode", t.elapsed().as_secs_f64());
        let t = Instant::now();
        let _ = ref_decode(&bytes, 1 << 22);
        eprintln!("{:8.2}s ref_decode", t.elapsed().as_secs_f64());
        let t = Instant::now();
        let _ = krapfli::stream_bits(&stream, &opts).unwrap();
        eprintln!("{:8.2}s stream_bits", t.elapsed().as_secs_f64());
        let t = Instant::now();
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
            krapfli::meta_block_cost(c, &env, &opts).unwrap();
        }
        eprintln!("{:8.2}s meta_block_cost", t.elapsed().as_secs_f64());
        let t = Instant::now();
        let (again, _) = krapfli::parse_with_output(&bytes, &limits).unwrap();
        let _ = krapfli::interpret(&again, &limits).unwrap();
        eprintln!("{:8.2}s reparse+interpret", t.elapsed().as_secs_f64());
    }
}
