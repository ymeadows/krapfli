// SPDX-License-Identifier: MIT
//! Seed deduplication, screening, effort tiers, and budgets, end to end.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "integration test helpers fail the test by panicking"
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

#[path = "support/json.rs"]
mod json;

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "krapfli-effort-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, data).unwrap();
        path
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn text(len: usize, mut state: u64) -> Vec<u8> {
    let words: [&[u8]; 12] = [
        b"the ",
        b"window ",
        b"stream ",
        b"brotli ",
        b"of ",
        b"and ",
        b"{\"id\": ",
        b"42, ",
        b"\"name\": ",
        b"\"value\"}\n",
        b"encoder ",
        b"a ",
    ];
    let mut out = Vec::new();
    while out.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.extend_from_slice(words[usize::try_from(state % 12).unwrap()]);
    }
    out.truncate(len);
    out
}

fn run(args: &[&str], input: &Path) -> Output {
    let out = Command::new(env!("CARGO_BIN_EXE_krapfli"))
        .args(args)
        .arg(input)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn decode(stream: &[u8], len: usize) -> Vec<u8> {
    let limits = krapfli::Limits {
        max_output_bytes: len,
        max_memory_bytes: krapfli::Limits::DEFAULT_MAX_MEMORY,
    };
    krapfli::decode(stream, &limits).unwrap()
}

/// Compresses `input` to standard output at `effort` and checks the result.
fn compressed(input: &Path, effort: u32, threads: u32) -> Vec<u8> {
    let (e, t) = (effort.to_string(), threads.to_string());
    let out = run(
        &["--effort", &e, "--threads", &t, "--seed", "3", "-c"],
        input,
    );
    let data = fs::read(input).unwrap();
    assert_eq!(decode(&out.stdout, data.len()), data);
    out.stdout
}

fn stats(input: &Path, extra: &[&str]) -> json::Value {
    let mut args = Vec::from(["--threads", "2", "--stats-json", "-", "-o"]);
    let out_path = input.with_extension("br");
    args.push(out_path.to_str().unwrap());
    args.push("-f");
    args.extend_from_slice(extra);
    let out = run(&args, input);
    json::parse(&String::from_utf8(out.stdout).unwrap())
}

#[cfg(feature = "seed")]
#[test]
fn seeds_identical_up_to_the_window_are_optimized_once() {
    let dir = Scratch::new();
    let input = dir.write("t", &text(6000, 1));
    let doc = stats(&input, &["--effort", "5"]);
    let c = doc.get("candidates").as_array();
    assert_eq!(c.len(), 3);
    assert!(c[0].get("screened_bytes").try_u64().is_some());
    assert!(c[0].get("finalist").as_bool());
    for dup in &c[1..] {
        assert!(dup.get("derived").as_bool());
        assert_eq!(dup.get("duplicate_of").as_u64(), 0);
        assert_eq!(dup.get("screened_bytes").try_u64(), None);
        assert!(!dup.get("finalist").as_bool());
    }
    let guarantees: Vec<&str> = doc
        .get("guarantees")
        .as_array()
        .iter()
        .map(json::Value::as_str)
        .collect();
    assert_eq!(guarantees, ["stock-cli-q11", "library-default-q11-lgwin22"]);
}

#[cfg(feature = "seed")]
#[test]
fn screening_gives_full_effort_to_the_best_seed_of_each_group_only() {
    let dir = Scratch::new();
    let input = dir.write("t", &text(20_000, 2));
    let doc = stats(&input, &["--effort", "100", "--iterations", "1"]);
    let c = doc.get("candidates").as_array();
    let screened: Vec<(u64, bool)> = c
        .iter()
        .filter_map(|x| {
            Some((
                x.get("screened_bytes").try_u64()?,
                x.get("finalist").as_bool(),
            ))
        })
        .collect();
    assert!(screened.len() >= 2, "{screened:?}");
    let finalists = screened.iter().filter(|s| s.1).count();
    // One finalist per seed group up to effort 100 (groups 5 and 100).
    assert!((1..=2).contains(&finalists), "{screened:?}");
    // The best screened seed is a finalist.
    let best = screened.iter().map(|s| s.0).min().unwrap();
    assert!(screened.iter().any(|s| s.0 == best && s.1));
    let output = doc.get("output_bytes").as_u64();
    let smallest = c
        .iter()
        .filter_map(|x| x.get("best_bytes").try_u64())
        .min()
        .unwrap();
    assert_eq!(output, smallest);
}

/// Higher efforts are never larger, on inputs small enough for every tier.
#[test]
fn efforts_are_monotone_on_small_inputs() {
    let dir = Scratch::new();
    let inputs = [
        dir.write("text", &text(4000, 3)),
        dir.write("json", &text(1500, 4)),
        dir.write(
            "bytes",
            &(0..2500u32)
                .map(|i| u8::try_from(i * i % 251).unwrap())
                .collect::<Vec<_>>(),
        ),
    ];
    for input in &inputs {
        let mut previous = usize::MAX;
        for effort in [1u32, 2, 5, 6, 10] {
            let size = compressed(input, effort, 1).len();
            assert!(size <= previous, "{} effort {effort}", input.display());
            previous = size;
        }
    }
}

#[test]
fn time_limit_returns_a_valid_never_larger_output() {
    let dir = Scratch::new();
    let input = dir.write("t", &text(400_000, 5));
    let doc = stats(&input, &["--effort", "10", "--time-limit", "0.2"]);
    assert!(doc.get("time_limit_reached").as_bool());
    assert!(doc.get("percent_saved_vs_baseline").is_number());
    let out = fs::read(input.with_extension("br")).unwrap();
    assert_eq!(decode(&out, 400_000), fs::read(&input).unwrap());
    assert!(doc.get("output_bytes").as_u64() <= doc.get("baseline_bytes").as_u64());
}

/// An interrupt (SIGINT, default action) while the optimizer runs leaves no
/// output and no temporary file behind: the output is only ever renamed into
/// place when complete.
///
/// The child must still be running when the signal arrives. Rather than
/// trusting one fixed delay, the test polls the child and, if it already
/// finished (a fast machine or an optimized build), starts over with an input
/// four times larger.
#[cfg(unix)]
#[test]
fn interrupt_leaves_no_partial_output() {
    let mut size = 300_000;
    for _ in 0..4 {
        let dir = Scratch::new();
        let input = dir.write("t", &text(size, 6));
        let out = dir.0.join("t.br");
        let mut child = Command::new(env!("CARGO_BIN_EXE_krapfli"))
            .args(["--effort", "10", "--threads", "1", "-o"])
            .arg(&out)
            .arg(&input)
            .spawn()
            .unwrap();
        // Let the optimizer start, checking that the child is still busy.
        let mut finished = false;
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if child.try_wait().unwrap().is_some() {
                finished = true;
                break;
            }
        }
        if finished {
            size *= 4;
            continue;
        }
        let pid = child.id().to_string();
        let sent = Command::new("kill").args(["-INT", &pid]).status().unwrap();
        assert!(sent.success());
        let status = child.wait().unwrap();
        assert!(!status.success());
        assert!(!out.exists());
        assert_eq!(dir.names(), ["t"]);
        return;
    }
    panic!("the child always finished before it could be interrupted");
}

#[test]
fn output_does_not_depend_on_threads() {
    let dir = Scratch::new();
    let input = dir.write("t", &text(5000, 7));
    let one = compressed(&input, 10, 1);
    assert_eq!(compressed(&input, 10, 4), one);
}
