// SPDX-License-Identifier: MIT
//! Measures the meta-block structure stage against Google Brotli quality 11.
//!
//! Usage: `cargo run --release -p krapfli-opt --example meta_eval [FILES...]`
//!
//! For each file: compress with the reference C encoder at quality 11
//! (window `META_EVAL_LGWIN`, default 22), parse it into the IR, and run
//! `optimize_stream` at each level of `META_EVAL_LEVELS` (default `1,10`)
//! with three stage choices: `base` (per-block pipeline only, the behavior
//! before this stage existed), `l1g` (with the level-1 guard, levels above
//! 1 only), and `meta` (everything, the default). Every result is serialized
//! with default options and decoded back before its size is reported.
//! Files run on up to `META_EVAL_THREADS` threads (default 1, at most 4).
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "an experiment tool for local runs, not library code; it builds buffers and sorts results directly"
)]

use krapfli::Limits;
use krapfli::ir::{MetaBlock, Stream};
use krapfli_opt::Effort;
use krapfli_opt::meta::{Stages, optimize};
use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

type Res<T> = Result<T, Box<dyn Error + Send + Sync>>;

const DEFAULT_FILES: [&str; 6] = [
    "corpus/data/canterbury/alice29.txt",
    "corpus/data/canterbury/cp.html",
    "corpus/data/calgary/paper1",
    "corpus/data/web/js/jquery-3.7.1.min.js",
    "corpus/data/web/css/bootstrap-5.3.2.min.css",
    "corpus/data/web/json/vega-cars.json",
];

fn env_u32(name: &str, default: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn levels() -> Vec<u32> {
    std::env::var("META_EVAL_LEVELS")
        .unwrap_or_else(|_| "1,10".to_owned())
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect()
}

fn files() -> Vec<PathBuf> {
    let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if !args.is_empty() {
        return args;
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    DEFAULT_FILES.iter().map(|f| root.join(f)).collect()
}

fn verified_len(stream: &Stream, data: &[u8]) -> Res<usize> {
    let bytes = krapfli::serialize(stream)?;
    if krapfli::decode(&bytes, &Limits::unlimited())? != data {
        return Err("decoded output differs".into());
    }
    Ok(bytes.len())
}

fn blocks(stream: &Stream) -> String {
    stream
        .meta_blocks
        .iter()
        .map(|b| match b {
            MetaBlock::Compressed(_) => 'C',
            MetaBlock::Uncompressed(_) => 'U',
        })
        .collect()
}

fn run_one(seed: &Stream, data: &[u8], level: u32, stages: Stages) -> Res<(usize, f64, String)> {
    let effort = Effort { level, seed: 0 };
    let t = Instant::now();
    let out = optimize(seed, data, &effort, stages)?;
    let secs = t.elapsed().as_secs_f64();
    Ok((verified_len(&out, data)?, secs, blocks(&out)))
}

fn run_file(path: &PathBuf, levels: &[u32], lgwin: u8) -> Res<String> {
    let data = std::fs::read(path)?;
    let reference = krapfli_cref::compress(&data, &krapfli_cref::Params::new(11, lgwin)?)?;
    let seed = krapfli::parse(&reference, &Limits::unlimited())?;
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let mut line = format!(
        "{name:<34} {:>9} {:>3} {:>8}",
        data.len(),
        blocks(&seed),
        reference.len()
    );
    for &level in levels {
        let mut choices = vec![(
            "base",
            Stages {
                structure: false,
                level_one_guard: false,
            },
        )];
        if level > 1 {
            choices.push((
                "l1g",
                Stages {
                    structure: false,
                    level_one_guard: true,
                },
            ));
        }
        choices.push(("meta", Stages::default()));
        for (label, stages) in choices {
            let (size, secs, shape) = run_one(&seed, &data, level, stages)?;
            write!(line, " | e{level} {label} {size} {secs:.2}s {shape}")?;
        }
    }
    Ok(line)
}

/// Runs files from the shared queue until it is empty.
fn worker(list: &[PathBuf], next: &AtomicUsize, print: &Mutex<()>, levels: &[u32], lgwin: u8) {
    while let Some(path) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
        let line = run_file(path, levels, lgwin)
            .unwrap_or_else(|e| format!("{}: error {e}", path.display()));
        let _guard = print.lock();
        println!("{line}");
    }
}

fn main() {
    let levels = levels();
    let lgwin = u8::try_from(env_u32("META_EVAL_LGWIN", 22)).unwrap_or(22);
    let threads = usize::try_from(env_u32("META_EVAL_THREADS", 1).clamp(1, 4)).unwrap_or(1);
    let list = files();
    let next = AtomicUsize::new(0);
    let print = Mutex::new(());
    println!("file size seedMBs q11 | level stages bytes seconds shape ...");
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| worker(&list, &next, &print, &levels, lgwin));
        }
    });
}
