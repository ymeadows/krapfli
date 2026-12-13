// SPDX-License-Identifier: MIT
//! Cross-decoder conformance (requirement 8.3): the effort 1 output for a handful of small
//! inputs must decode to the input with every independent decoder installed on this machine.
//! Each external decoder is skipped with a printed note when it is not available, so the test
//! passes on a bare machine. The vendored C reference decoder is used when it has been built.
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

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Small inputs: empty, one byte, text, a long run, and pseudo-random bytes.
fn inputs() -> Vec<(&'static str, Vec<u8>)> {
    let mut state = 0x1234_5678_u32;
    let random: Vec<u8> = (0..3000)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            state.to_le_bytes()[3]
        })
        .collect();
    vec![
        ("empty", Vec::new()),
        ("one-byte", vec![b'x']),
        (
            "text",
            b"the quick brown fox jumps over the lazy dog; the quick brown fox again. ".repeat(20),
        ),
        ("run", vec![0u8; 5000]),
        ("random", random),
    ]
}

fn compress_effort_1(data: &[u8]) -> Vec<u8> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_krapfli"))
        .args(["--effort", "1", "-c", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    let payload = data.to_vec();
    let writer = std::thread::spawn(move || {
        pipe.write_all(&payload).ok();
    });
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    assert!(
        out.status.success(),
        "krapfli failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

/// Runs `cmd`, feeding `stdin`, and returns its standard output when it succeeds. Returns
/// `None` when the program cannot be started (not installed).
fn run_with_stdin(mut cmd: Command, stdin: &[u8]) -> Option<(bool, Vec<u8>)> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut pipe = child.stdin.take()?;
    let payload = stdin.to_vec();
    let writer = std::thread::spawn(move || {
        pipe.write_all(&payload).ok();
    });
    let out = child.wait_with_output().ok()?;
    writer.join().ok()?;
    Some((out.status.success(), out.stdout))
}

fn available(mut cmd: Command) -> bool {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn ref_binary() -> Option<PathBuf> {
    let path = std::env::var_os("KRAPFLI_REF_BROTLI").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/build/ref/brotli"),
        PathBuf::from,
    );
    path.is_file().then_some(path)
}

fn check(decoder: &str, name: &str, expected: &[u8], result: Option<(bool, Vec<u8>)>) {
    let (accepted, output) = result.unwrap_or_else(|| panic!("{decoder} could not be run"));
    assert!(accepted, "{decoder} rejected the stream for {name}");
    assert_eq!(output, expected, "{decoder} decoded {name} differently");
}

#[test]
fn effort_1_output_decodes_with_every_available_decoder() {
    let cases = inputs();
    let streams: Vec<Vec<u8>> = cases.iter().map(|(_, d)| compress_effort_1(d)).collect();

    let mut used = 0_u32;

    if let Some(reference) = ref_binary() {
        used += 1;
        for ((name, data), stream) in cases.iter().zip(&streams) {
            let mut cmd = Command::new(&reference);
            cmd.args(["-d", "-c"]);
            check("reference brotli", name, data, run_with_stdin(cmd, stream));
        }
    } else {
        println!("note: reference brotli binary not built; skipping that decoder");
    }

    let mut cli = Command::new("brotli");
    cli.arg("--version");
    if available(cli) {
        used += 1;
        for ((name, data), stream) in cases.iter().zip(&streams) {
            let mut cmd = Command::new("brotli");
            cmd.args(["-d", "-c"]);
            check("brotli on PATH", name, data, run_with_stdin(cmd, stream));
        }
    } else {
        println!("note: brotli not found on PATH; skipping that decoder");
    }

    let mut py = Command::new("python3");
    py.args(["-c", "import brotli"]);
    if available(py) {
        used += 1;
        for ((name, data), stream) in cases.iter().zip(&streams) {
            let mut cmd = Command::new("python3");
            cmd.args([
                "-c",
                "import sys, brotli; sys.stdout.buffer.write(brotli.decompress(sys.stdin.buffer.read()))",
            ]);
            check("python brotli", name, data, run_with_stdin(cmd, stream));
        }
    } else {
        println!("note: python3 brotli module not installed; skipping that decoder");
    }

    let mut node = Command::new("node");
    node.args(["-e", "require('zlib').brotliDecompressSync"]);
    if available(node) {
        used += 1;
        for ((name, data), stream) in cases.iter().zip(&streams) {
            let mut cmd = Command::new("node");
            cmd.args([
                "-e",
                "const z=require('zlib');const c=[];process.stdin.on('data',d=>c.push(d)).on('end',()=>process.stdout.write(z.brotliDecompressSync(Buffer.concat(c))))",
            ]);
            check("node zlib", name, data, run_with_stdin(cmd, stream));
        }
    } else {
        println!("note: node not found; skipping that decoder");
    }

    println!("cross-decoder conformance: {used} external decoder(s) exercised");
}

#[test]
fn reference_decoder_does_not_accept_a_truncated_effort_1_stream() {
    // A stream with its tail removed must never decode to the original input in any decoder.
    let data = b"conformance truncation probe ".repeat(40);
    let stream = compress_effort_1(&data);
    assert!(stream.len() > 4);
    let truncated = &stream[..stream.len() - 2];
    if let Some(reference) = ref_binary() {
        let mut cmd = Command::new(reference);
        cmd.args(["-d", "-c"]);
        let (ok, out) = run_with_stdin(cmd, truncated).unwrap();
        assert!(!ok || out != data, "reference accepted a truncated stream");
    } else {
        println!("note: reference brotli binary not built; skipping truncation check");
    }
}
