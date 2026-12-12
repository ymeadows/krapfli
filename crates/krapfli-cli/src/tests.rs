#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::*;
use std::io::Cursor;

struct Run {
    code: u8,
    stdout: Vec<u8>,
    stderr: String,
}

fn run_with(args: &[&str], stdin: &[u8], tty: bool) -> Run {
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
            stdin_id: None,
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
    assert!(String::from_utf8(r.stdout).unwrap().contains("USAGE"));
    let r = run_with(&["--version"], b"", false);
    assert_eq!(r.code, 0);
    assert!(String::from_utf8(r.stdout).unwrap().starts_with("krapfli "));
}

#[test]
fn usage_errors_exit_2() {
    let r = run_with(&["--nope"], b"", false);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("unknown option"));
    assert_eq!(run_with(&[], b"", false).code, 2);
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
fn budget_math() {
    let b = Budget::new(Some(6400));
    assert_eq!(b.output_cap, 100);
    assert_eq!(b.threads(Some(8), 100).unwrap(), 1);
    assert!(b.threads(Some(8), 101).is_err());
    let b = Budget::new(None);
    assert_eq!(b.threads(Some(5), 1 << 20).unwrap(), 5);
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

#[test]
fn optimizer_memory_is_an_equal_share_per_thread() {
    assert_eq!(Budget::new(None).optimizer_memory(4), None);
    let b = Budget::new(Some(6400));
    assert_eq!(b.optimizer_memory(4), Some(1600));
    assert_eq!(b.optimizer_memory(1), Some(6400));
    // Zero threads count as one.
    assert_eq!(b.optimizer_memory(0), Some(6400));
}
