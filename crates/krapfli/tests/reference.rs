// SPDX-License-Identifier: MIT
//! Differential tests against the reference `brotli` 1.2.1 command line tool.
//!
//! For every conformance file, quality, and window size: the reference
//! stream parses and interprets to the original; re-serializing it (with the
//! parsed prefix codes kept, and with them dropped) is accepted by the
//! reference decoder; the size change is reported and bounded; and the exact
//! cost function agrees with the bits actually written.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

mod common;

use krapfli::ir::{MetaBlock, Stream};
use krapfli::{BlockEncoding, Limits, MetaBlockEnv, SerializeOptions};
use std::sync::Mutex;

const QUALITIES: [u32; 7] = [0, 1, 2, 5, 9, 10, 11];
const WINDOWS: [u32; 4] = [10, 16, 22, 24];

/// Size totals for one serializer configuration.
#[derive(Default, Clone)]
struct Totals {
    violations: Vec<String>,
    reference: u64,
    kept: u64,
    dropped: u64,
    strongest: u64,
    worst_kept: i64,
    worst_dropped: i64,
    cases: u64,
}

impl Totals {
    fn record(&mut self, name: &str, (reference, kept, dropped, strongest): Sizes) {
        self.reference += reference;
        self.kept += kept;
        self.dropped += dropped;
        self.strongest += strongest;
        self.worst_kept = self.worst_kept.max(kept as i64 - reference as i64);
        self.worst_dropped = self.worst_dropped.max(dropped as i64 - reference as i64);
        self.cases += 1;
        // Tight bound: never more than 0.5% + 8 bytes over the reference.
        let bound = reference + reference / 200 + 8;
        if kept > bound || dropped > bound {
            self.violations.push(format!(
                "{name}: reference {reference}, kept {kept}, dropped {dropped}"
            ));
        }
    }
}

type Job = (std::path::PathBuf, u32, u32);
/// Reference, kept codes, dropped codes, and strongest options, in bytes.
type Sizes = (u64, u64, u64, u64);

/// Runs jobs from the shared queue until it is empty.
fn worker(jobs: &Mutex<Vec<Job>>, totals: &Mutex<Totals>) {
    while let Some((file, quality, window)) = jobs.lock().unwrap().pop() {
        let data = std::fs::read(&file).unwrap();
        let base = file.file_name().unwrap().to_string_lossy().into_owned();
        let name = format!("{base} q{quality} w{window}");
        let sizes = run_case(&data, quality, window, &name);
        totals.lock().unwrap().record(&name, sizes);
    }
}

fn drop_codes(stream: &Stream) -> Stream {
    let mut s = stream.clone();
    for mb in &mut s.meta_blocks {
        if let MetaBlock::Compressed(c) = mb {
            c.codes = None;
        }
    }
    s
}

/// Checks that the per-meta-block cost equals the bits written for it.
fn check_costs(stream: &Stream, data: &[u8], opts: SerializeOptions, name: &str) -> Vec<u8> {
    let (bytes, reports) = krapfli::serialize_report(stream, &opts).unwrap();
    let (_, traces) = krapfli::interpret::execute(stream, &Limits::default()).unwrap();
    for ((mb, report), trace) in stream.meta_blocks.iter().zip(&reports).zip(&traces) {
        let MetaBlock::Compressed(c) = mb else {
            continue;
        };
        if report.encoding != BlockEncoding::Compressed {
            continue;
        }
        let env = MetaBlockEnv {
            data,
            start: trace.start,
            window_bits: stream.window_bits,
        };
        let cost = krapfli::meta_block_cost(c, &env, &opts).unwrap();
        assert_eq!(
            cost.total(),
            report.bits,
            "{name}: cost differs from written bits"
        );
    }
    let bits = krapfli::stream_bits(stream, &opts).unwrap();
    assert_eq!(bits, bytes.len() as u64 * 8, "{name}: stream_bits differs");
    bytes
}

fn run_case(data: &[u8], quality: u32, window: u32, name: &str) -> Sizes {
    let reference = common::ref_compress(data, quality, window);
    let (stream, out) = krapfli::parse_with_output(&reference, &Limits::default())
        .unwrap_or_else(|e| panic!("{name}: parse failed: {e}"));
    assert!(out == data, "{name}: parse output differs");
    let interpreted = krapfli::interpret(&stream, &Limits::default()).unwrap();
    assert!(interpreted == data, "{name}: interpret output differs");

    let opts = SerializeOptions::default();
    let kept = check_costs(&stream, data, opts, name);
    assert!(
        common::ref_decompress(&kept).as_deref() == Some(data),
        "{name}: kept rejected"
    );
    assert!(krapfli::decode(&kept, &Limits::default()).unwrap() == data);

    let dropped_ir = drop_codes(&stream);
    let dropped = check_costs(&dropped_ir, data, opts, name);
    assert!(
        common::ref_decompress(&dropped).as_deref() == Some(data),
        "{name}: dropped rejected"
    );
    // Strongest options: exact costs, accepted by the reference decoder, and
    // never larger than the default options on the same IR.
    let strong = check_costs(&stream, data, SerializeOptions::strongest(), name);
    assert!(
        common::ref_decompress(&strong).as_deref() == Some(data),
        "{name}: strongest rejected"
    );
    assert!(
        strong.len() <= kept.len(),
        "{name}: strongest larger than default"
    );
    (
        reference.len() as u64,
        kept.len() as u64,
        dropped.len() as u64,
        strong.len() as u64,
    )
}

#[test]
fn reference_streams_round_trip() {
    let mut files = common::original_files();
    assert!(files.len() >= 20, "conformance files missing");
    // Optional narrowing for local investigation; CI runs the full matrix.
    if let Ok(filter) = std::env::var("KRAPFLI_REF_FILTER") {
        files.retain(|f| f.to_string_lossy().contains(&filter));
    }
    let jobs: Vec<Job> = files
        .iter()
        .flat_map(|f| QUALITIES.iter().map(move |&q| (f.clone(), q)))
        .flat_map(|(f, q)| WINDOWS.iter().map(move |&w| (f.clone(), q, w)))
        .collect();
    let jobs = Mutex::new(jobs);
    let totals = Mutex::new(Totals::default());
    let threads = std::env::var("KRAPFLI_REF_THREADS")
        .ok()
        .and_then(|t| t.parse::<usize>().ok())
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map_or(4, std::num::NonZero::get)
                .min(12)
        })
        .max(1);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| worker(&jobs, &totals));
        }
    });
    let t = totals.into_inner().unwrap();
    let pct = |x: u64| (x as f64 - t.reference as f64) / t.reference as f64 * 100.0;
    println!(
        "{} cases: reference {} bytes; kept codes {} ({:+.3}%, worst {:+} bytes); dropped codes {} ({:+.3}%, worst {:+} bytes); strongest {} ({:+.3}%)",
        t.cases,
        t.reference,
        t.kept,
        pct(t.kept),
        t.worst_kept,
        t.dropped,
        pct(t.dropped),
        t.worst_dropped,
        t.strongest,
        pct(t.strongest)
    );
    for v in &t.violations {
        println!("over bound: {v}");
    }
    assert!(
        t.violations.is_empty(),
        "{} cases over the size bound",
        t.violations.len()
    );
    // In aggregate, re-serialization must not be larger than the reference.
    assert!(t.kept <= t.reference, "kept codes grew the corpus");
    assert!(t.dropped <= t.reference, "dropped codes grew the corpus");
}
