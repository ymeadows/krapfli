// SPDX-License-Identifier: MIT
//! Shared helpers for integration tests: locating test data and driving the
//! reference `brotli` command line tool.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

pub(crate) mod ir_gen;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Workspace root.
pub(crate) fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Directory of the Google Brotli conformance vectors.
pub(crate) fn testdata_dir() -> PathBuf {
    workspace_root().join("tests/conformance/google-brotli")
}

/// Original (uncompressed) test files, sorted by name.
pub(crate) fn original_files() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(testdata_dir())
        .expect("conformance directory missing")
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            !name.contains(".compressed") && name != "LICENSE" && name != "SOURCE.txt"
        })
        .collect();
    out.sort();
    out
}

/// Path of the reference `brotli` binary; panics with a clear message if absent.
pub(crate) fn reference_binary() -> PathBuf {
    let path = std::env::var_os("KRAPFLI_REF_BROTLI").map_or_else(
        || workspace_root().join("third_party/build/ref/brotli"),
        PathBuf::from,
    );
    assert!(
        path.is_file(),
        "reference brotli binary not found at {} (set KRAPFLI_REF_BROTLI or build third_party/build/ref/brotli)",
        path.display()
    );
    path
}

fn run(args: &[&str], input: &[u8]) -> (bool, Vec<u8>) {
    let mut child = Command::new(reference_binary())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to start reference brotli");
    let mut stdin = child.stdin.take().unwrap();
    let data = input.to_vec();
    let writer = std::thread::spawn(move || {
        // A rejected stream may close stdin early; ignore broken pipes.
        let _ignored = stdin.write_all(&data);
    });
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    (out.status.success(), out.stdout)
}

/// Compresses with the reference encoder.
pub(crate) fn ref_compress(data: &[u8], quality: u32, window: u32) -> Vec<u8> {
    let q = quality.to_string();
    let w = window.to_string();
    let (ok, out) = run(&["-c", "-q", &q, "-w", &w], data);
    assert!(ok, "reference compression failed (q={quality}, w={window})");
    out
}

/// Decompresses with the reference decoder; `None` if it rejects the stream.
pub(crate) fn ref_decompress(stream: &[u8]) -> Option<Vec<u8>> {
    let (ok, out) = run(&["-d", "-c"], stream);
    ok.then_some(out)
}
