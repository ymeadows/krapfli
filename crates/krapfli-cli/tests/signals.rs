// SPDX-License-Identifier: MIT
//! SIGINT, SIGTERM, and SIGHUP: exit code, message, JSON error record, and no partial output.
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
#![cfg(unix)]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "krapfli-signals-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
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
    let words: [&[u8]; 8] = [
        b"the ",
        b"window ",
        b"stream ",
        b"brotli ",
        b"of ",
        b"{\"id\": 42, ",
        b"\"name\": ",
        b"\"value\"}\n",
    ];
    let mut out = Vec::new();
    while out.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.extend_from_slice(words[usize::try_from(state % 8).unwrap()]);
    }
    out.truncate(len);
    out
}

/// Runs `krapfli` with `extra` options on a large input, sends it `signal`
/// (for example `-TERM`) once it is busy optimizing, and returns what it
/// printed. The input grows when the child finishes before it can be signaled.
fn interrupted(extra: &[&str], signal: &str) -> (Output, Scratch) {
    let mut size = 300_000;
    for _ in 0..4 {
        let dir = Scratch::new();
        let input = dir.0.join("t");
        fs::write(&input, text(size, 6)).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_krapfli"))
            .args(["--effort", "10", "--threads", "1"])
            .args(extra)
            .arg(&input)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut finished = false;
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(50));
            if child.try_wait().unwrap().is_some() {
                finished = true;
                break;
            }
        }
        if finished {
            size *= 4;
            continue;
        }
        let sent = Command::new("kill")
            .args([signal, &child.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
        return (child.wait_with_output().unwrap(), dir);
    }
    panic!("the child always finished before it could be signaled");
}

#[test]
fn sigint_exits_130_and_says_so_without_leaving_files() {
    let (out, dir) = interrupted(&[], "-INT");
    assert_eq!(out.status.code(), Some(130));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.ends_with(
            "krapfli: interrupted; removed 0 temporary file(s); no partial output was left\n"
        ),
        "{stderr}"
    );
    assert_eq!(out.stdout, b"");
    assert_eq!(dir.names(), ["t"]);
}

#[test]
fn sigterm_exits_143_and_says_terminated() {
    let (out, dir) = interrupted(&[], "-TERM");
    assert_eq!(out.status.code(), Some(143));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.ends_with(
            "krapfli: terminated; removed 0 temporary file(s); no partial output was left\n"
        ),
        "{stderr}"
    );
    assert_eq!(dir.names(), ["t"]);
}

#[test]
fn sighup_exits_129_and_cleans_up_like_sigterm() {
    let (out, dir) = interrupted(&[], "-HUP");
    assert_eq!(out.status.code(), Some(129));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.ends_with(
            "krapfli: hung up; removed 0 temporary file(s); no partial output was left\n"
        ),
        "{stderr}"
    );
    assert_eq!(dir.names(), ["t"]);
}

#[test]
fn json_mode_reports_the_interrupt_as_an_error_record_on_standard_output() {
    let (out, dir) = interrupted(&["--json"], "-TERM");
    assert_eq!(out.status.code(), Some(143));
    let stdout = String::from_utf8(out.stdout).unwrap();
    let last = stdout.lines().last().unwrap();
    assert_eq!(
        last,
        "{\"schema\":1,\"type\":\"error\",\"error\":{\"code\":\"interrupted\",\"message\":\"terminated; removed 0 temporary file(s); no partial output was left\"},\"exit_code\":143}"
    );
    assert_eq!(dir.names(), ["t"]);
    let (out, _dir) = interrupted(&["--json"], "-INT");
    assert_eq!(out.status.code(), Some(130));
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.lines().last().unwrap().contains("\"exit_code\":130"),
        "{stdout}"
    );
}
