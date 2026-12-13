// SPDX-License-Identifier: MIT
//! Measures the entropy optimizer against the reference encoder.
//!
//! For each file: compress with the reference C encoder at quality 11,
//! parse, run `optimize_entropy` on every compressed meta-block at several
//! effort levels, serialize, verify the decoded output, and print sizes.
//!
//! Usage:
//! `cargo run --release -p krapfli-opt --example entropy_eval -- [--levels 1,10,100] [--ablate LEVEL] [--breakdown] [--hash] [--threads N] [FILES...]`
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "an experiment tool for local runs, not library code; it builds buffers and sorts results directly"
)]

use krapfli::ir::{MetaBlock, Stream};
use krapfli::{CostBreakdown, Limits, MetaBlockEnv, SerializeOptions};
use krapfli_opt::Effort;
use krapfli_opt::entropy::{EntropyOptions, Pass, Passes, optimize_entropy_opts};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Instant;

type Res<T> = Result<T, Box<dyn Error>>;

/// Command line options.
struct Args {
    levels: Vec<u32>,
    ablate: Option<u32>,
    breakdown: bool,
    hash: bool,
    threads: u32,
    files: Vec<PathBuf>,
}

fn parse_args() -> Res<Args> {
    let mut args = Args {
        levels: vec![1, 10, 100],
        ablate: None,
        breakdown: false,
        hash: false,
        threads: 0,
        files: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--levels" => {
                let v = it.next().ok_or("--levels needs a value")?;
                args.levels = v.split(',').map(str::parse).collect::<Result<_, _>>()?;
            }
            "--ablate" => args.ablate = Some(it.next().ok_or("--ablate needs a level")?.parse()?),
            "--breakdown" => args.breakdown = true,
            "--hash" => args.hash = true,
            "--threads" => args.threads = it.next().ok_or("--threads needs a value")?.parse()?,
            _ => args.files.push(PathBuf::from(a)),
        }
    }
    if args.files.is_empty() {
        args.files = default_files();
    }
    Ok(args)
}

fn default_files() -> Vec<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let conformance = [
        "alice29.txt",
        "asyoulik.txt",
        "lcet10.txt",
        "plrabn12.txt",
        "mapsdatazrh",
        "ukkonooa",
        "monkey",
        "compressed_file",
        "random_org_10k.bin",
        "quickfox_repeated",
        "x",
        "xyzzy",
    ];
    let corpus = [
        "canterbury/cp.html",
        "canterbury/fields.c",
        "canterbury/sum",
        "canterbury/xargs.1",
        "canterbury/kennedy.xls",
        "calgary/obj1",
        "calgary/geo",
        "synthetic/json-512k",
        "synthetic/small-json-1k",
        "synthetic/tiny-text-200",
    ];
    let mut out: Vec<PathBuf> = conformance
        .iter()
        .map(|f| root.join("tests/conformance/google-brotli").join(f))
        .chain(corpus.iter().map(|f| root.join("corpus/data").join(f)))
        .filter(|p| p.is_file())
        .collect();
    for dir in [
        "corpus/data/web/js",
        "corpus/data/web/css",
        "corpus/data/web/html",
    ] {
        if let Some(p) = first_file(&root.join(dir)) {
            out.push(p);
        }
    }
    out
}

fn first_file(dir: &Path) -> Option<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    files.into_iter().next()
}

fn reference(data: &[u8]) -> Res<Vec<u8>> {
    let params = krapfli_cref::Params::default();
    Ok(krapfli_cref::compress(data, &params)?)
}

fn drop_codes(stream: &mut Stream) {
    for mb in &mut stream.meta_blocks {
        if let MetaBlock::Compressed(c) = mb {
            c.codes = None;
        }
    }
}

fn add(a: &mut CostBreakdown, b: &CostBreakdown) {
    a.header = a.header.saturating_add(b.header);
    a.prefix_codes = a.prefix_codes.saturating_add(b.prefix_codes);
    a.context_maps = a.context_maps.saturating_add(b.context_maps);
    a.block_switches = a.block_switches.saturating_add(b.block_switches);
    a.literals = a.literals.saturating_add(b.literals);
    a.commands = a.commands.saturating_add(b.commands);
    a.command_extra = a.command_extra.saturating_add(b.command_extra);
    a.distances = a.distances.saturating_add(b.distances);
    a.distance_extra = a.distance_extra.saturating_add(b.distance_extra);
}

/// Summed exact cost breakdown of the compressed meta-blocks of `stream`.
fn breakdown(stream: &Stream) -> Res<CostBreakdown> {
    let (data, traces) = krapfli::interpret::execute(stream, &Limits::unlimited())?;
    let opts = SerializeOptions {
        keep_codes: false,
        ..SerializeOptions::default()
    };
    let mut sum = CostBreakdown::default();
    for (mb, t) in stream.meta_blocks.iter().zip(&traces) {
        if let MetaBlock::Compressed(c) = mb {
            let env = MetaBlockEnv {
                data: &data,
                start: t.start,
                window_bits: stream.window_bits,
            };
            add(&mut sum, &krapfli::meta_block_cost(c, &env, &opts)?);
        }
    }
    Ok(sum)
}

/// Optimizes every compressed meta-block; returns the new stream and seconds.
fn optimize(stream: &Stream, effort: &Effort, options: EntropyOptions) -> Res<(Stream, f64)> {
    let (data, traces) = krapfli::interpret::execute(stream, &Limits::unlimited())?;
    let mut out = stream.clone();
    let start = Instant::now();
    for (mb, t) in out.meta_blocks.iter_mut().zip(&traces) {
        if let MetaBlock::Compressed(c) = mb {
            let env = MetaBlockEnv {
                data: &data,
                start: t.start,
                window_bits: stream.window_bits,
            };
            optimize_entropy_opts(c, &env, effort, options)?;
        }
    }
    Ok((out, start.elapsed().as_secs_f64()))
}

/// Serializes `stream` and checks that it decodes to `original`.
fn checked_bytes(stream: &Stream, original: &[u8]) -> Res<usize> {
    Ok(checked_output(stream, original)?.0)
}

/// Like [`checked_bytes`], also returning an FNV-1a hash of the output.
fn checked_output(stream: &Stream, original: &[u8]) -> Res<(usize, u64)> {
    let bytes = krapfli::serialize(stream)?;
    let back = krapfli::decode(&bytes, &Limits::default())?;
    if back != original {
        return Err("decoded output differs".into());
    }
    let hash = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3)
    });
    Ok((bytes.len(), hash))
}

fn pct(new: usize, base: usize) -> f64 {
    let (n, b) = (
        f64::from(u32::try_from(new).unwrap_or(u32::MAX)),
        f64::from(u32::try_from(base).unwrap_or(u32::MAX)),
    );
    if b == 0.0 { 0.0 } else { 100.0 * (n - b) / b }
}

/// Per-file results.
struct Row {
    name: String,
    original: usize,
    reference: usize,
    reserialized: usize,
    levels: Vec<(usize, f64)>,
    hashes: Vec<u64>,
    delta: Option<(CostBreakdown, CostBreakdown)>,
}

fn evaluate(path: &Path, args: &Args) -> Res<Row> {
    let data = std::fs::read(path)?;
    let reference = reference(&data)?;
    let mut stream = krapfli::parse(&reference, &Limits::default())?;
    drop_codes(&mut stream);
    let reserialized = checked_bytes(&stream, &data)?;
    let mut levels = Vec::new();
    let mut hashes = Vec::new();
    let mut last = stream.clone();
    for &level in &args.levels {
        let effort = Effort { level, seed: 0 };
        let options = EntropyOptions {
            passes: Passes::all(),
            threads: args.threads,
        };
        let (opt, secs) = optimize(&stream, &effort, options)?;
        let (len, hash) = checked_output(&opt, &data)?;
        levels.push((len, secs));
        hashes.push(hash);
        last = opt;
    }
    let delta = if args.breakdown {
        Some((breakdown(&stream)?, breakdown(&last)?))
    } else {
        None
    };
    Ok(Row {
        name: path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        original: data.len(),
        reference: reference.len(),
        reserialized,
        levels,
        hashes,
        delta,
    })
}

fn print_row(r: &Row) {
    let cells: Vec<String> = r
        .levels
        .iter()
        .map(|(bytes, secs)| {
            format!(
                " {} ({:+.2}%, {:.2}s) |",
                bytes,
                pct(*bytes, r.reference),
                secs
            )
        })
        .collect();
    println!(
        "| {} | {} | {} | {} ({:+.2}%) |{}",
        r.name,
        r.original,
        r.reference,
        r.reserialized,
        pct(r.reserialized, r.reference),
        cells.concat()
    );
}

fn print_delta(name: &str, before: &CostBreakdown, after: &CostBreakdown) {
    let d = |a: u64, b: u64| i128::from(b).saturating_sub(i128::from(a));
    println!(
        "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
        name,
        d(before.header, after.header),
        d(before.prefix_codes, after.prefix_codes),
        d(before.context_maps, after.context_maps),
        d(before.block_switches, after.block_switches),
        d(before.literals, after.literals),
        d(before.commands, after.commands),
        d(before.command_extra, after.command_extra),
        d(before.distances, after.distances),
        d(before.distance_extra, after.distance_extra),
        d(before.total(), after.total()),
    );
}

fn ablations() -> Vec<(&'static str, Passes)> {
    let only = |p: Pass| {
        Passes::none()
            .with(p)
            .with(Pass::Modes)
            .with(Pass::Resplit)
            .with(Pass::Fresh)
            .with(Pass::Scratch)
    };
    vec![
        ("all", Passes::all()),
        ("literals only", only(Pass::Literals)),
        ("commands only", only(Pass::Commands)),
        ("distances only", only(Pass::Distances)),
        ("distance params only", only(Pass::DistanceParams)),
        ("all without modes", Passes::all().without(Pass::Modes)),
        ("all without resplit", Passes::all().without(Pass::Resplit)),
        (
            "all without fresh splits",
            Passes::all().without(Pass::Fresh),
        ),
        (
            "all without scratch clustering",
            Passes::all().without(Pass::Scratch),
        ),
    ]
}

fn run_ablation(files: &[PathBuf], level: u32) -> Res<()> {
    let mut streams = Vec::new();
    let mut base = 0usize;
    for path in files {
        let data = std::fs::read(path)?;
        let mut stream = krapfli::parse(&reference(&data)?, &Limits::default())?;
        drop_codes(&mut stream);
        base = base.saturating_add(checked_bytes(&stream, &data)?);
        streams.push((stream, data));
    }
    println!("\nAblation at level {level} (re-serialized total {base} bytes)\n");
    println!("| variant | bytes | vs re-serialized | seconds |\n|---|---|---|---|");
    for (name, passes) in ablations() {
        let mut total = 0usize;
        let mut secs = 0.0;
        for (stream, data) in &streams {
            let options = EntropyOptions {
                passes,
                ..EntropyOptions::default()
            };
            let (opt, s) = optimize(stream, &Effort { level, seed: 0 }, options)?;
            total = total.saturating_add(checked_bytes(&opt, data)?);
            secs += s;
        }
        println!(
            "| {name} | {total} | {:+.3}% | {secs:.1} |",
            pct(total, base)
        );
    }
    Ok(())
}

fn main() -> Res<()> {
    let args = parse_args()?;
    let mut header = String::from("| file | original | ref q11 | re-serialized |");
    let mut rule = String::from("|---|---|---|---|");
    for l in &args.levels {
        header = format!("{header} level {l} |");
        rule.push_str("---|");
    }
    println!("{header}\n{rule}");
    let mut rows = Vec::new();
    for path in &args.files {
        match evaluate(path, &args) {
            Ok(r) => {
                print_row(&r);
                rows.push(r);
            }
            Err(e) => println!("| {} | error: {e} |", path.display()),
        }
    }
    let sum = |f: &dyn Fn(&Row) -> usize| rows.iter().map(f).fold(0usize, usize::saturating_add);
    let total = Row {
        name: "TOTAL".into(),
        original: sum(&|r| r.original),
        reference: sum(&|r| r.reference),
        reserialized: sum(&|r| r.reserialized),
        levels: (0..args.levels.len())
            .map(|i| {
                let b = sum(&|r| r.levels.get(i).map_or(0, |x| x.0));
                let s = rows
                    .iter()
                    .map(|r| r.levels.get(i).map_or(0.0, |x| x.1))
                    .sum();
                (b, s)
            })
            .collect(),
        hashes: Vec::new(),
        delta: None,
    };
    print_row(&total);
    if args.hash {
        println!("\nOutput hashes (FNV-1a) per level\n");
        for r in &rows {
            let h: Vec<String> = r.hashes.iter().map(|h| format!("{h:016x}")).collect();
            println!("{} {}", r.name, h.join(" "));
        }
    }
    if args.breakdown {
        println!("\nBit deltas at the last level vs re-serialized (negative = saved)\n");
        println!(
            "| file | header | prefix codes | context maps | block switches | literals | commands | cmd extra | distances | dist extra | total |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|---|");
        for r in &rows {
            if let Some((b, a)) = &r.delta {
                print_delta(&r.name, b, a);
            }
        }
    }
    if let Some(level) = args.ablate {
        run_ablation(&args.files, level)?;
    }
    Ok(())
}
