// SPDX-License-Identifier: MIT
//! Re-serialization benchmark for the serializer's code search.
//!
//! For each input (a `.br` stream, or a raw file compressed here with the
//! reference encoder at quality 11), parse it, re-serialize with the old
//! default options and with the strongest options, verify that both decode
//! to the original bytes, and print sizes plus the change per cost category.
//!
//! Usage:
//! `cargo run --release -p krapfli --example reser_eval -- [--baseline] [--tag NAME] FILES...`
//!
//! `--baseline` prints only the default-option sizes and an FNV-1a hash of
//! the default output (to check that the default path is unchanged).
//! `--tag NAME` labels the following files (for per-category totals).
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use krapfli::ir::{MetaBlock, Stream};
use krapfli::{CodeEffort, CostBreakdown, Limits, MetaBlockEnv, SerializeOptions};
use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

type Res<T> = Result<T, Box<dyn Error>>;

/// The options under test (`KRAPFLI_EVAL_EFFORT=exact` measures the exact
/// encodings without the code length search).
fn strong() -> SerializeOptions {
    let effort = match std::env::var("KRAPFLI_EVAL_EFFORT").as_deref() {
        Ok("exact") => CodeEffort::Exact,
        Ok("fast") => CodeEffort::Fast,
        _ => CodeEffort::Search,
    };
    SerializeOptions {
        code_effort: effort,
        ..SerializeOptions::strongest()
    }
}

/// Sizes of one file, in bytes.
#[derive(Default, Clone, Copy)]
struct Row {
    input: u64,
    old: u64,
    built: u64,
    new: u64,
    delta: [i64; 4],
    millis: u64,
}

impl Row {
    fn add(&mut self, o: &Self) {
        self.input = self.input.saturating_add(o.input);
        self.old = self.old.saturating_add(o.old);
        self.built = self.built.saturating_add(o.built);
        self.new = self.new.saturating_add(o.new);
        self.millis = self.millis.saturating_add(o.millis);
        for (a, b) in self.delta.iter_mut().zip(o.delta) {
            *a = a.saturating_add(b);
        }
    }
}

fn reference_binary() -> PathBuf {
    std::env::var_os("KRAPFLI_REF_BROTLI").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../third_party/build/ref/brotli"),
        PathBuf::from,
    )
}

/// The Brotli stream and original bytes of `path`.
fn load(path: &Path) -> Res<(Vec<u8>, Vec<u8>)> {
    let bytes = std::fs::read(path)?;
    if path.extension().is_some_and(|e| e == "br") {
        let original = krapfli::decode(&bytes, &Limits::default())?;
        return Ok((bytes, original));
    }
    let out = Command::new(reference_binary())
        .args(["-q", "11", "-c"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(format!("reference encoder failed on {}", path.display()).into());
    }
    Ok((out.stdout, bytes))
}

/// FNV-1a hash.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Sum of the cost breakdowns of every compressed meta-block.
fn breakdown(stream: &Stream, opts: SerializeOptions) -> Res<CostBreakdown> {
    let (data, traces) = krapfli::interpret::execute(stream, &Limits::default())?;
    let mut sum = CostBreakdown::default();
    for (mb, trace) in stream.meta_blocks.iter().zip(&traces) {
        let MetaBlock::Compressed(c) = mb else {
            continue;
        };
        if trace.end == trace.start {
            continue;
        }
        let env = MetaBlockEnv {
            data: &data,
            start: trace.start,
            window_bits: stream.window_bits,
        };
        let b = krapfli::meta_block_cost(c, &env, &opts)?;
        sum.header = sum.header.saturating_add(b.header);
        sum.prefix_codes = sum.prefix_codes.saturating_add(b.prefix_codes);
        sum.context_maps = sum.context_maps.saturating_add(b.context_maps);
        sum.block_switches = sum.block_switches.saturating_add(b.block_switches);
    }
    Ok(sum)
}

fn diff(a: u64, b: u64) -> i64 {
    i64::try_from(b)
        .unwrap_or(i64::MAX)
        .saturating_sub(i64::try_from(a).unwrap_or(i64::MAX))
}

fn len64(v: &[u8]) -> u64 {
    u64::try_from(v.len()).unwrap_or(u64::MAX)
}

fn verify(bytes: &[u8], original: &[u8], what: &str) -> Res<()> {
    let back = krapfli::decode(bytes, &Limits::default())?;
    if back != original {
        return Err(format!("{what}: decoded output differs").into());
    }
    Ok(())
}

/// Measures one file.
fn measure(path: &Path, baseline: bool) -> Res<Row> {
    let (br, original) = load(path)?;
    let stream = krapfli::parse(&br, &Limits::default())?;
    let old_opts = SerializeOptions::default();
    let old = krapfli::serialize_with(&stream, &old_opts)?;
    let built_opts = SerializeOptions {
        keep_codes: false,
        ..SerializeOptions::default()
    };
    let built = krapfli::serialize_with(&stream, &built_opts)?;
    if baseline {
        println!(
            "{}\t{}\t{}\t{:016x}\t{:016x}",
            path.display(),
            old.len(),
            built.len(),
            fnv(&old),
            fnv(&built)
        );
        return Ok(Row::default());
    }
    let started = Instant::now();
    let new = krapfli::serialize_with(&stream, &strong())?;
    let millis = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    verify(&old, &original, "old")?;
    verify(&new, &original, "new")?;
    let (bo, bn) = (breakdown(&stream, old_opts)?, breakdown(&stream, strong())?);
    let row = Row {
        input: len64(&br),
        old: len64(&old),
        built: len64(&built),
        new: len64(&new),
        delta: [
            diff(bo.header, bn.header),
            diff(bo.prefix_codes, bn.prefix_codes),
            diff(bo.context_maps, bn.context_maps),
            diff(bo.block_switches, bn.block_switches),
        ],
        millis,
    };
    if row.new > row.old {
        return Err(format!("{}: new output is larger", path.display()).into());
    }
    print_row(&path.display().to_string(), &row);
    Ok(row)
}

fn percent(old: u64, new: u64) -> f64 {
    let o = u32::try_from(old).map_or(f64::MAX, f64::from);
    let n = u32::try_from(new).map_or(f64::MAX, f64::from);
    if o == 0.0 { 0.0 } else { (o - n) / o * 100.0 }
}

fn print_row(name: &str, r: &Row) {
    println!(
        "{name:<60} {:>9} {:>9} {:>9} {:>9} {:>7.3}% {:>7.3}% hdr {:>6} pc {:>7} cm {:>6} bs {:>6} {:>6}ms",
        r.input,
        r.old,
        r.built,
        r.new,
        percent(r.old, r.new),
        percent(r.old.min(r.built), r.new),
        r.delta[0],
        r.delta[1],
        r.delta[2],
        r.delta[3],
        r.millis
    );
}

fn main() -> Res<()> {
    let mut baseline = false;
    let mut tag = String::from("all");
    let mut totals: BTreeMap<String, Row> = BTreeMap::new();
    if std::env::args().len() > 1 {
        println!(
            "{:<60} {:>9} {:>9} {:>9} {:>9} {:>8} {:>8} (bit deltas new - old)",
            "file", "input", "old", "built", "new", "vs old", "vs best"
        );
    }
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--baseline" => baseline = true,
            "--tag" => tag = String::from("?"),
            _ if tag == "?" => tag = a,
            _ => {
                let row = measure(Path::new(&a), baseline)?;
                totals.entry(tag.clone()).or_default().add(&row);
                totals.entry(String::from("TOTAL")).or_default().add(&row);
            }
        }
    }
    if !baseline {
        for (name, row) in &totals {
            print_row(&format!("== {name}"), row);
        }
    }
    Ok(())
}
