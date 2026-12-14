// SPDX-License-Identifier: MIT
//! Offline byte-identity comparison of krapfli-seed with the C reference
//! encoder over a list of files.
//!
//! `corpus_diff SET MAX_BYTES LIST` reads one path per line from `LIST`
//! (relative to the current directory), keeps files of at most `MAX_BYTES`,
//! and compares every file at every configuration of `SET`: `default` (the
//! seeds of efforts 1 to 10), `extended` (the extra seeds of efforts 11 and
//! up), or `all` (every window, mode, block size, hint, and quality 10). It
//! prints one line per configuration label with match and mismatch counts.
//! Threads: `KRAPFLI_SEED_THREADS` (default at most 3).
#![allow(missing_docs, reason = "example")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "offline measurement tool"
)]

#[path = "../tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::sync::Mutex;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, set, max, list] = args.as_slice() else {
        eprintln!("usage: corpus_diff default|extended|all MAX_BYTES LIST");
        std::process::exit(2);
    };
    let max: u64 = max.parse().unwrap();
    let files: Vec<String> = std::fs::read_to_string(list)
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .filter(|p| std::fs::metadata(p).unwrap().len() <= max)
        .collect();
    let jobs: Vec<(usize, common::Config)> = files
        .iter()
        .enumerate()
        .flat_map(|(i, f)| {
            let len = std::fs::metadata(f).unwrap().len() as usize;
            let configs = match set.as_str() {
                "default" => common::default_configs(len),
                "extended" => common::extended_configs(len),
                "all" => common::all_configs(),
                other => panic!("unknown set {other}"),
            };
            configs.into_iter().map(move |c| (i, c))
        })
        .collect();
    let tally: Mutex<BTreeMap<String, (u64, u64)>> = Mutex::new(BTreeMap::new());
    let done = std::sync::atomic::AtomicUsize::new(0);
    let failures = common::run_parallel(&jobs, common::threads(), |(i, config)| {
        let data = std::fs::read(&files[*i]).unwrap();
        let result = common::compare(&data, *config);
        {
            let mut t = tally.lock().unwrap();
            let entry = t.entry(config.label()).or_default();
            if result.is_ok() {
                entry.0 += 1;
            } else {
                entry.1 += 1;
            }
        }
        let n = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n.is_multiple_of(500) {
            eprintln!("{n} of {} done", jobs.len());
        }
        result.map(drop).map_err(|e| format!("{}: {e}", files[*i]))
    });
    for (label, (ok, bad)) in tally.into_inner().unwrap() {
        println!("{label}: {ok} identical, {bad} different");
    }
    println!(
        "set {set}: {} files, {} encodings per encoder, {} different",
        files.len(),
        jobs.len(),
        failures.len()
    );
    for f in &failures {
        println!("MISMATCH {f}");
    }
}
