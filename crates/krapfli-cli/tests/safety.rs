// SPDX-License-Identifier: MIT
//! Integration tests for file safety rules checked through the binary.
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

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "krapfli-safety-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, data).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn text() -> Vec<u8> {
    b"the same line, again and again\n".repeat(50)
}

/// Runs krapfli at effort 1 with `args`, standard input from `stdin` (or
/// nothing) and standard output to `stdout` (or a pipe).
fn run(args: &[&OsStr], stdin: Option<fs::File>, stdout: Option<fs::File>) -> Output {
    Command::new(env!("CARGO_BIN_EXE_krapfli"))
        .args(["--effort", "1"])
        .args(args)
        .stdin(stdin.map_or_else(Stdio::null, Stdio::from))
        .stdout(stdout.map_or_else(Stdio::piped, Stdio::from))
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

fn os(path: &Path) -> &OsStr {
    path.as_os_str()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn outputs_get_the_input_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Scratch::new();
    for (name, bits) in [
        ("private.txt", 0o600),
        ("shared.txt", 0o644),
        ("group.txt", 0o640),
    ] {
        let input = dir.file(name, &text());
        fs::set_permissions(&input, fs::Permissions::from_mode(bits)).unwrap();
        let out = run(&[os(&input)], None, None);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
        assert_eq!(mode(&dir.0.join(format!("{name}.br"))), bits, "{name}");
    }
    // -f replaces an existing output and gives it the input's permissions too.
    let input = dir.0.join("private.txt");
    let existing = dir.0.join("private.txt.br");
    fs::set_permissions(&existing, fs::Permissions::from_mode(0o644)).unwrap();
    let out = run(&[OsStr::new("-f"), os(&input)], None, None);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(mode(&existing), 0o600);
}

#[cfg(unix)]
#[test]
fn standard_input_to_a_file_is_private() {
    let dir = Scratch::new();
    let input = dir.file("in.txt", &text());
    let output = dir.0.join("out.br");
    let stdin = fs::File::open(&input).unwrap();
    let out = run(
        &[OsStr::new("-o"), os(&output), OsStr::new("-")],
        Some(stdin),
        None,
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(mode(&output), 0o600);
}

#[test]
fn an_output_never_replaces_another_input_of_the_run() {
    let dir = Scratch::new();
    let a = dir.file("a", &text());
    let a_br = dir.file("a.br", b"another input, not an output");
    let out = run(&[OsStr::new("-f"), os(&a), os(&a_br)], None, None);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("another input of this run"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fs::read(&a_br).unwrap(), b"another input, not an output");
    // The other input itself was still compressed.
    assert!(dir.0.join("a.br.br").exists());
}

#[cfg(unix)]
#[test]
fn an_output_never_replaces_a_hard_link_to_another_input() {
    let dir = Scratch::new();
    let a = dir.file("a", &text());
    let b = dir.file("b", b"keep me");
    fs::hard_link(&b, dir.0.join("a.br")).unwrap();
    let out = run(&[OsStr::new("-f"), os(&a), os(&b)], None, None);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert_eq!(fs::read(&b).unwrap(), b"keep me");
    assert_eq!(fs::read(dir.0.join("a.br")).unwrap(), b"keep me");
}

fn append(path: &Path) -> fs::File {
    fs::OpenOptions::new().append(true).open(path).unwrap()
}

#[cfg(unix)]
#[test]
fn standard_output_redirected_to_an_input_is_refused() {
    let dir = Scratch::new();
    let a = dir.file("a.txt", &text());
    // krapfli -c a.txt >> a.txt
    let out = run(&[OsStr::new("-c"), os(&a)], None, Some(append(&a)));
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("standard output is the input file"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fs::read(&a).unwrap(), text());
    // krapfli -c - < a.txt >> a.txt
    let stdin = fs::File::open(&a).unwrap();
    let out = run(
        &[OsStr::new("-c"), OsStr::new("-")],
        Some(stdin),
        Some(append(&a)),
    );
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert_eq!(fs::read(&a).unwrap(), text());
    // --json records would land in the input too: refused, and no record is written.
    let b = dir.file("b.txt", &text());
    let out = run(
        &[OsStr::new("--json"), os(&b), os(&a)],
        None,
        Some(append(&a)),
    );
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert_eq!(fs::read(&a).unwrap(), text());
    assert!(!dir.0.join("b.txt.br").exists());
    // Standard output to an unrelated file is fine.
    let log = dir.file("log.br", b"");
    let out = run(&[OsStr::new("-c"), os(&a)], None, Some(append(&log)));
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_ne!(fs::read(&log).unwrap().len(), 0);
}

/// Linux file systems accept any bytes in a name (macOS ones require UTF-8),
/// so this runs only there.
#[cfg(target_os = "linux")]
#[test]
fn json_records_carry_names_that_are_not_utf8_in_base64() {
    use std::os::unix::ffi::OsStrExt;
    let dir = Scratch::new();
    let input = dir.0.join(OsStr::from_bytes(b"caf\xe9.txt"));
    fs::write(&input, text()).unwrap();
    let out = run(&[OsStr::new("--json"), os(&input)], None, None);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let first = String::from_utf8(out.stdout).unwrap();
    let first = first.lines().next().unwrap().to_string();
    assert!(first.contains("caf\u{fffd}.txt\""), "{first}");
    assert!(first.contains("\"input_path_b64\":\""), "{first}");
    assert!(first.contains("\"output_path_b64\":\""), "{first}");
    assert!(fs::exists(dir.0.join(OsStr::from_bytes(b"caf\xe9.txt.br"))).unwrap());
}
