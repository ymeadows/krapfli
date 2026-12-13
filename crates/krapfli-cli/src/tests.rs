#![allow(
// SPDX-License-Identifier: MIT
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::*;
use crate::batch::job::{Budget, iterations};
use args::parse_args;
use krapfli::Limits;
use std::io::Cursor;

struct Run {
    code: u8,
    stdout: Vec<u8>,
    stderr: String,
}

fn run_with(args: &[&str], stdin: &[u8], tty: bool) -> Run {
    run_env(args, stdin, tty, &args::no_env)
}

fn run_env(args: &[&str], stdin: &[u8], tty: bool, env: Env<'_>) -> Run {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let mut input = Cursor::new(stdin.to_vec());
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run(
        &args,
        &mut Io {
            stdin: &mut input,
            stdout: &mut out,
            stderr: &mut err,
            stdout_is_terminal: tty,
            stderr_is_terminal: tty,
            stdin_id: None,
            stdout_id: None,
            env,
            signals: None,
        },
    );
    Run {
        code,
        stdout: out,
        stderr: String::from_utf8(err).unwrap(),
    }
}

fn decode_all(bytes: &[u8], len: usize) -> Vec<u8> {
    let limits = Limits {
        max_output_bytes: len,
        max_memory_bytes: Limits::DEFAULT_MAX_MEMORY,
    };
    krapfli::decode(bytes, &limits).unwrap()
}

#[test]
fn help_and_version() {
    let r = run_with(&["--help"], b"", false);
    assert_eq!(r.code, 0);
    assert!(String::from_utf8(r.stdout).unwrap().contains("Usage:"));
    let r = run_with(&["--version"], b"", false);
    assert_eq!(r.code, 0);
    assert!(String::from_utf8(r.stdout).unwrap().starts_with("krapfli "));
}

#[test]
fn usage_errors_exit_2() {
    let r = run_with(&["--nope"], b"", false);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("unknown option"));
    let bare = run_with(&[], b"", false);
    assert_eq!(bare.code, 2);
    assert_eq!(bare.stdout.len(), 0);
    assert!(bare.stderr.contains("Examples:") && bare.stderr.contains("--help"));
}

#[test]
fn usage_errors_are_json_on_stdout_with_json() {
    let r = run_with(&["--json", "--efort", "3", "x"], b"", false);
    assert_eq!(r.code, 2);
    let text = String::from_utf8(r.stdout).unwrap();
    assert!(
        text.starts_with("{\"schema\":1,\"type\":\"error\""),
        "{text}"
    );
    assert!(text.contains("\"code\":\"unknown_option\""));
    assert!(text.contains("did you mean '--effort'"));
    assert!(text.ends_with("\"exit_code\":2}\n"));
    assert!(r.stderr.contains("did you mean"));
}

#[test]
fn version_json_and_completions() {
    let r = run_with(&["--version", "--json"], b"", false);
    assert_eq!(r.code, 0);
    let text = String::from_utf8(r.stdout).unwrap();
    assert!(
        text.contains("\"encoder_fingerprint\":\"krapfli-"),
        "{text}"
    );
    let r = run_with(&["--completions", "bash"], b"", false);
    assert_eq!(r.code, 0);
    assert!(
        String::from_utf8(r.stdout)
            .unwrap()
            .contains("complete -o filenames")
    );
}

#[test]
fn single_file_success_prints_one_line_and_quiet_prints_none() {
    let data = b"hello hello hello hello hello hello, world".repeat(10);
    let r = run_with(&["-c", "-"], &data, false);
    assert_eq!(r.code, 0);
    assert_eq!(r.stderr.lines().count(), 1, "{}", r.stderr);
    assert!(
        r.stderr
            .starts_with("(standard input) -> (standard output)  420 -> "),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains("smaller than brotli -q 11") || !cfg!(feature = "cref"));
    let r = run_with(&["-q", "-c", "-"], &data, false);
    assert_eq!(r.code, 0);
    assert_eq!(r.stderr, "");
}

#[test]
fn color_follows_choice_no_color_and_term() {
    let data = b"abcabcabcabcabc".repeat(4);
    // Not a terminal: no color in auto mode.
    let r = run_with(&["--effort=1", "-c", "-", "--effort", "x"], &data, false);
    assert!(!r.stderr.contains('\x1b'));
    let r = run_with(
        &["--color", "always", "-o", "/nonexistent-dir/o.br", "-"],
        &data,
        false,
    );
    assert!(r.stderr.contains("\x1b[1;31merror"), "{}", r.stderr);
    let no_color = |name: &str| (name == "NO_COLOR").then(|| OsString::from("1"));
    let r = run_env(&["--effort", "x", "-"], &data, false, &no_color);
    assert!(!r.stderr.contains('\x1b'));
    // --color always overrides NO_COLOR.
    let r = run_env(
        &["--color=always", "-o", "/nonexistent-dir/o.br", "-"],
        &data,
        false,
        &no_color,
    );
    assert!(r.stderr.contains('\x1b'), "{}", r.stderr);
}

#[test]
fn stdin_to_stdout_round_trips() {
    let data = b"hello hello hello hello hello hello, world, world, world".repeat(20);
    let r = run_with(&["-c", "-"], &data, false);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(decode_all(&r.stdout, data.len()), data);
}

#[test]
fn empty_input_round_trips() {
    let r = run_with(&["-"], b"", false);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(decode_all(&r.stdout, 0), b"");
}

#[test]
fn refuses_terminal_output() {
    let r = run_with(&["-"], b"abc", true);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("terminal"));
    assert_eq!(r.stdout.len(), 0);
}

#[test]
fn missing_input_file_is_a_runtime_error_with_escaped_name() {
    let r = run_with(&["/nonexistent-dir/\x1b[31mfile"], b"", false);
    assert_eq!(r.code, 1);
    assert!(!r.stderr.contains('\x1b'));
    assert!(r.stderr.contains("\\u{1b}"));
}

#[test]
fn stats_json_on_stdout_with_file_output() {
    let dir = std::env::temp_dir().join(format!("krapfli-lib-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("o.br");
    let r = run_with(
        &["--stats-json", "-", "-o", out.to_str().unwrap(), "-"],
        b"abcabcabcabc",
        false,
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = String::from_utf8(r.stdout).unwrap();
    assert!(text.starts_with('{') && text.contains("\"candidates\""));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn recompress_rejects_garbage() {
    let r = run_with(
        &["--recompress", "-c", "-"],
        b"this is not brotli at all",
        false,
    );
    assert_eq!(r.code, 1);
    assert_eq!(r.stdout.len(), 0);
    assert!(r.stderr.contains("invalid"));
}

#[test]
fn memory_limit_refuses_large_working_set() {
    let r = run_with(&["--memory-limit", "1K", "-c", "-"], &[7u8; 100], false);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("memory-limit"));
}

#[test]
fn a_limit_too_small_for_the_stock_seed_is_refused_cleanly() {
    // 1 MiB of zeros holds 44 MiB and needs one 16 MiB encoder slot.
    let data = vec![0u8; 1 << 20];
    let r = run_with(&["--memory-limit", "59M", "-c", "-"], &data, false);
    assert_eq!(r.code, 1);
    assert_eq!(r.stdout.len(), 0);
    assert!(r.stderr.contains("exceeds --memory-limit"), "{}", r.stderr);
    let ok = run_with(
        &["--memory-limit", "60M", "--effort", "1", "-c", "-"],
        &data,
        false,
    );
    assert_eq!(ok.code, 0, "{}", ok.stderr);
    assert_eq!(decode_all(&ok.stdout, data.len()), data);
}

#[test]
fn budget_math() {
    let b = Budget::new(Some(64 << 20));
    assert_eq!(b.read_cap, 64 << 20);
    assert!(b.plan(8, (100, 0), 5).unwrap().optimizer.is_some());
    assert!(b.plan(8, (4 << 20, 0), 5).is_err());
    let b = Budget::new(None);
    let free = b.plan(5, (1 << 20, 0), 5).unwrap();
    assert_eq!((free.threads, free.optimizer), (5, None));
}

#[test]
fn iteration_defaults_scale_with_effort() {
    let Command::Run(o) = parse_args(&[OsString::from("x")]).unwrap() else {
        panic!("expected options");
    };
    let mut o = *o;
    assert_eq!(iterations(&o), 1);
    o.effort = 100;
    assert_eq!(iterations(&o), 2);
    o.effort = 1000;
    assert_eq!(iterations(&o), 4);
    o.iterations = Some(9);
    assert_eq!(iterations(&o), 9);
}
