// SPDX-License-Identifier: MIT
//! Integration tests for the command-line experience: batches, `--json`,
//! dry runs, recursion, help, environment defaults, interrupts, and output
//! stability against an earlier build.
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

#[path = "support/json.rs"]
#[allow(dead_code, reason = "shared test helper; this file uses part of it")]
mod json;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn corpus(name: &str) -> PathBuf {
    repo_root()
        .join("tests/conformance/google-brotli")
        .join(name)
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "krapfli-ux-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn copy_in(&self, name: &str, as_name: &str) -> PathBuf {
        let dest = self.path(as_name);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::copy(corpus(name), &dest).unwrap();
        dest
    }

    fn names(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut stack = Vec::from([self.0.clone()]);
        while let Some(dir) = stack.pop() {
            for path in fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()) {
                out.insert(path.strip_prefix(&self.0).unwrap().display().to_string());
                stack.extend(
                    fs::symlink_metadata(&path)
                        .unwrap()
                        .is_dir()
                        .then_some(path),
                );
            }
        }
        out
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn bin() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_krapfli"));
    for var in [
        "KRAPFLI_EFFORT",
        "KRAPFLI_THREADS",
        "KRAPFLI_JOBS",
        "KRAPFLI_MEMORY_LIMIT",
        "NO_COLOR",
    ] {
        cmd.env_remove(var);
    }
    cmd.stdin(Stdio::null());
    cmd
}

fn kr(args: &[&str]) -> Output {
    bin().args(args).output().unwrap()
}

fn kr_in(dir: &Scratch, args: &[&str]) -> Output {
    bin().current_dir(&dir.0).args(args).output().unwrap()
}

fn code(out: &Output) -> i32 {
    out.status.code().unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn records(out: &Output) -> Vec<json::Value> {
    String::from_utf8(out.stdout.clone())
        .unwrap()
        .lines()
        .map(json::parse)
        .collect()
}

fn decode(br: &Path) -> Vec<u8> {
    let bytes = fs::read(br).unwrap();
    let limits = krapfli::Limits {
        max_output_bytes: 64 << 20,
        max_memory_bytes: krapfli::Limits::DEFAULT_MAX_MEMORY,
    };
    krapfli::decode(&bytes, &limits).unwrap()
}

#[test]
fn bare_invocation_prints_short_usage_on_stderr_and_exits_2() {
    let out = kr(&[]);
    assert_eq!(code(&out), 2);
    assert_eq!(out.stdout.len(), 0);
    let text = stderr(&out);
    assert!(
        text.contains("Examples:") && text.contains("krapfli --help"),
        "{text}"
    );
}

#[test]
fn help_anywhere_suggestions_and_equals_forms() {
    let out = kr(&["some-file", "--bogus", "-h"]);
    assert_eq!(code(&out), 0);
    let help = String::from_utf8(out.stdout).unwrap();
    assert!(help.starts_with("krapfli: "));
    assert!(
        help.trim_end()
            .ends_with("https://github.com/ymeadows/krapfli/issues")
    );
    assert!(help.lines().count() <= 60);
    let out = kr(&["--efort", "3", "x"]);
    assert_eq!(code(&out), 2);
    assert!(
        stderr(&out).contains("did you mean '--effort'?"),
        "{}",
        stderr(&out)
    );
    let dir = Scratch::new();
    dir.copy_in("64x", "64x");
    let out = kr_in(&dir, &["--effort=1", "-fq", "--", "64x"]);
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    assert_eq!(stderr(&out), "");
    assert_eq!(
        decode(&dir.path("64x.br")),
        fs::read(corpus("64x")).unwrap()
    );
}

#[test]
fn single_file_prints_one_concise_line() {
    let dir = Scratch::new();
    dir.copy_in("alice29.txt", "a.txt");
    let out = kr_in(&dir, &["--effort", "1", "a.txt"]);
    assert_eq!(code(&out), 0);
    assert_eq!(out.stdout.len(), 0);
    let text = stderr(&out);
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.starts_with("a.txt -> a.txt.br  152,089 -> "), "{text}");
    assert!(text.contains("% smaller"), "{text}");
}

#[test]
fn batch_partial_failure_reports_every_file_and_exits_1() {
    let dir = Scratch::new();
    dir.copy_in("alice29.txt", "a.txt");
    dir.copy_in("64x", "b.txt");
    fs::write(dir.path("b.txt.br"), b"precious").unwrap();
    let out = kr_in(
        &dir,
        &[
            "--json",
            "--quiet",
            "--effort",
            "1",
            "a.txt",
            "b.txt",
            "missing.txt",
        ],
    );
    assert_eq!(code(&out), 1);
    let recs = records(&out);
    assert_eq!(recs.len(), 4);
    let status: Vec<&str> = recs[..3].iter().map(|r| r.get("status").as_str()).collect();
    assert_eq!(status, ["written", "failed", "failed"]);
    assert_eq!(recs[1].get("error").get("code").as_str(), "output_exists");
    assert_eq!(recs[2].get("error").get("code").as_str(), "not_found");
    let summary = &recs[3];
    assert_eq!(summary.get("type").as_str(), "summary");
    assert_eq!(
        ["files", "written", "failed", "exit_code"].map(|k| summary.get(k).as_u64()),
        [3, 1, 2, 1]
    );
    assert_eq!(fs::read(dir.path("b.txt.br")).unwrap(), b"precious");
    assert_eq!(
        decode(&dir.path("a.txt.br")),
        fs::read(dir.path("a.txt")).unwrap()
    );
    // --quiet leaves only the two error lines on stderr.
    let text = stderr(&out);
    assert_eq!(text.lines().count(), 2, "{text}");
    assert!(
        text.lines().all(|l| l.starts_with("krapfli: error: ")),
        "{text}"
    );
}

/// Checks a record against the documented field set and types.
fn check_against_schema(record: &json::Value, schema: &json::Value) {
    let kind = record.get("type").as_str();
    let def = schema.get("$defs").get(kind);
    let json::Value::Object(fields) = record else {
        panic!()
    };
    let keys: BTreeSet<&str> = fields.iter().map(|(k, _)| k.as_str()).collect();
    let required: BTreeSet<&str> = def
        .get("required")
        .as_array()
        .iter()
        .map(json::Value::as_str)
        .collect();
    let json::Value::Object(known) = def.get("properties") else {
        panic!()
    };
    let known: BTreeSet<&str> = known.iter().map(|(k, _)| k.as_str()).collect();
    assert!(
        keys.is_superset(&required) && keys.is_subset(&known),
        "{kind} record fields differ from the schema: {keys:?}"
    );
    for (key, value) in fields {
        let prop = def.get("properties").get(key);
        let json::Value::Object(spec) = prop else {
            panic!()
        };
        if let Some((_, json::Value::Array(choices))) = spec.iter().find(|(k, _)| k == "enum") {
            assert!(
                choices.contains(value),
                "{kind}.{key}: {value:?} not in {choices:?}"
            );
        }
        let Some((_, types)) = spec.iter().find(|(k, _)| k == "type") else {
            continue;
        };
        let allowed: Vec<&str> = match types {
            json::Value::Str(t) => Vec::from([t.as_str()]),
            json::Value::Array(a) => a.iter().map(json::Value::as_str).collect(),
            other => panic!("{other:?}"),
        };
        let actual = match value {
            json::Value::Null => "null",
            json::Value::Bool(_) => "boolean",
            json::Value::Number(n) if n.contains('.') => "number",
            json::Value::Number(_) => "integer",
            json::Value::Str(_) => "string",
            json::Value::Array(_) => "array",
            json::Value::Object(_) => "object",
        };
        let ok = allowed.contains(&actual) || (actual == "integer" && allowed.contains(&"number"));
        assert!(ok, "{kind}.{key}: {actual} not in {allowed:?}");
    }
}

#[test]
fn json_output_matches_the_committed_schema() {
    let schema = json::parse(
        &fs::read_to_string(repo_root().join("docs/krapfli-json.schema.json")).unwrap(),
    );
    let dir = Scratch::new();
    dir.copy_in("alice29.txt", "a.txt");
    dir.copy_in("random_org_10k.bin", "r.bin");
    dir.copy_in("x", "tiny");
    let out = kr_in(
        &dir,
        &[
            "--json",
            "--effort",
            "1",
            "--if-smaller",
            "--min-size",
            "2",
            "a.txt",
            "r.bin",
            "tiny",
            "nope",
        ],
    );
    let recs = records(&out);
    let status: Vec<&str> = recs[..4].iter().map(|r| r.get("status").as_str()).collect();
    assert_eq!(status, ["written", "skipped", "skipped", "failed"]);
    assert_eq!(recs[1].get("skip_reason").as_str(), "not_smaller");
    assert_eq!(recs[2].get("skip_reason").as_str(), "below_min_size");
    assert!(!dir.path("r.bin.br").exists() && !dir.path("tiny.br").exists());
    let mut all = recs;
    all.push(records(&kr(&["--version", "--json"])).remove(0));
    all.push(records(&kr(&["--json", "--bogus"])).remove(0));
    let mut kinds = BTreeSet::new();
    for record in &all {
        check_against_schema(record, &schema);
        kinds.insert(record.get("type").as_str().to_string());
    }
    assert_eq!(kinds.len(), 4, "{kinds:?}");
}

/// Runs `--json --skip-existing -r site` (plus `extra`): `site/a.txt` is skipped as
/// `output_exists` and `site/sub/b.js` gets `other`.
fn check_skip_existing_records(dir: &Scratch, schema: &json::Value, extra: &[&str], other: &str) {
    let mut argv = Vec::from(["--json", "--skip-existing", "--effort", "1", "-r", "site"]);
    argv.extend_from_slice(extra);
    let out = kr_in(dir, &argv);
    assert_eq!(code(&out), 0, "{extra:?}: {}", stderr(&out));
    let recs = records(&out);
    assert_eq!(recs[0].get("input").as_str(), "site/a.txt");
    assert_eq!(recs[0].get("status").as_str(), "skipped");
    assert_eq!(recs[0].get("skip_reason").as_str(), "output_exists");
    assert_eq!(recs[1].get("status").as_str(), other);
    for record in &recs {
        check_against_schema(record, schema);
    }
}

#[test]
fn skip_existing_keeps_outputs_and_reports_them() {
    let schema = json::parse(
        &fs::read_to_string(repo_root().join("docs/krapfli-json.schema.json")).unwrap(),
    );
    let dir = Scratch::new();
    dir.copy_in("alice29.txt", "site/a.txt");
    dir.copy_in("64x", "site/sub/b.js");
    fs::write(dir.path("site/a.txt.br"), b"kept").unwrap();
    // Without the flag (or -f), an existing output is still a failure.
    let out = kr_in(&dir, &["--effort", "1", "-r", "site"]);
    assert_eq!(code(&out), 1, "{}", stderr(&out));
    fs::remove_file(dir.path("site/sub/b.js.br")).unwrap();
    check_skip_existing_records(&dir, &schema, &["-n"], "planned");
    check_skip_existing_records(&dir, &schema, &[], "written");
    assert_eq!(fs::read(dir.path("site/a.txt.br")).unwrap(), b"kept");
    assert_eq!(
        decode(&dir.path("site/sub/b.js.br")),
        fs::read(corpus("64x")).unwrap()
    );
    // Human output names the kept file; a single file works the same way.
    let out = kr_in(&dir, &["--skip-existing", "site/a.txt"]);
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    assert!(
        stderr(&out).contains("site/a.txt: skipped, site/a.txt.br already exists"),
        "{}",
        stderr(&out)
    );
    let out = kr_in(&dir, &["--skip-existing", "-f", "site/a.txt"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("pick one"), "{}", stderr(&out));
}

#[test]
fn recursive_walk_skips_symlinks_br_and_temporaries_and_dry_run_writes_nothing() {
    let dir = Scratch::new();
    dir.copy_in("alice29.txt", "site/index.html");
    dir.copy_in("64x", "site/js/app.js");
    dir.copy_in("x", "site/js/old.js.br");
    fs::write(dir.path("site/.krapfli-1-2-3.tmp"), b"x").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.path("site/index.html"), dir.path("site/link.html")).unwrap();
    let before = dir.names();
    let out = kr_in(&dir, &["-n", "-r", "--json", "site"]);
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    assert_eq!(dir.names(), before, "a dry run must not write");
    let recs = records(&out);
    let inputs: Vec<&str> = recs[..recs.len() - 1]
        .iter()
        .map(|r| r.get("input").as_str())
        .collect();
    assert_eq!(inputs, ["site/index.html", "site/js/app.js"]);
    assert!(
        recs[..2]
            .iter()
            .all(|r| r.get("status").as_str() == "planned")
    );
    let out = kr_in(&dir, &["-r", "-j", "2", "--effort", "1", "site"]);
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    assert!(
        stderr(&out).contains("krapfli: 2 files: 2 written"),
        "{}",
        stderr(&out)
    );
    assert!(dir.path("site/js/app.js.br").exists() && !dir.path("site/link.html.br").exists());
}

#[test]
fn output_does_not_depend_on_jobs() {
    let dir = Scratch::new();
    for name in ["alice29.txt", "64x", "x", "asyoulik.txt"] {
        dir.copy_in(name, &format!("one/{name}"));
        dir.copy_in(name, &format!("three/{name}"));
    }
    for (sub, jobs) in [("one", "1"), ("three", "3")] {
        let out = kr_in(&dir, &["-r", "-j", jobs, "--effort", "1", sub]);
        assert_eq!(code(&out), 0, "{}", stderr(&out));
    }
    for name in ["alice29.txt", "64x", "x", "asyoulik.txt"] {
        let a = fs::read(dir.path(&format!("one/{name}.br"))).unwrap();
        assert_eq!(
            a,
            fs::read(dir.path(&format!("three/{name}.br"))).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn no_color_or_progress_when_stderr_is_not_a_terminal() {
    let dir = Scratch::new();
    dir.copy_in("alice29.txt", "a.txt");
    let out = kr_in(&dir, &["--effort", "1", "a.txt", "missing"]);
    let text = stderr(&out);
    assert!(!text.contains('\x1b') && !text.contains('\r'), "{text:?}");
    let out = bin()
        .current_dir(&dir.0)
        .env("NO_COLOR", "1")
        .args(["--color", "always", "missing"])
        .output()
        .unwrap();
    assert!(
        stderr(&out).contains("\x1b[1;31merror"),
        "--color always wins over NO_COLOR"
    );
}

#[test]
fn environment_defaults_and_their_errors() {
    let dir = Scratch::new();
    dir.copy_in("64x", "a");
    let out = bin()
        .current_dir(&dir.0)
        .env("KRAPFLI_EFFORT", "0")
        .args(["a"])
        .output()
        .unwrap();
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("KRAPFLI_EFFORT"), "{}", stderr(&out));
    let out = bin()
        .current_dir(&dir.0)
        .env("KRAPFLI_EFFORT", "0")
        .args(["--effort", "1", "--json", "a"])
        .output()
        .unwrap();
    assert_eq!(
        code(&out),
        0,
        "a flag overrides the variable: {}",
        stderr(&out)
    );
    assert_eq!(records(&out)[0].get("effort").as_u64(), 1);
    let out = bin()
        .current_dir(&dir.0)
        .env("KRAPFLI_EFFORT", "10")
        .args(["--json", "-f", "a"])
        .output()
        .unwrap();
    assert_eq!(records(&out)[0].get("effort").as_u64(), 10);
}

#[cfg(unix)]
#[test]
fn interrupt_removes_temporary_files_and_leaves_no_output() {
    let dir = Scratch::new();
    let mut big = fs::read(corpus("alice29.txt")).unwrap();
    big.extend(fs::read(corpus("asyoulik.txt")).unwrap());
    fs::write(dir.path("big.txt"), &big).unwrap();
    let child = bin()
        .current_dir(&dir.0)
        .args(["--json", "--effort", "1000", "big.txt"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let started = Instant::now();
    let status = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let out = child.wait_with_output().unwrap();
    assert!(started.elapsed() < Duration::from_secs(5), "slow to stop");
    assert_eq!(code(&out), 130, "{}", stderr(&out));
    assert!(stderr(&out).contains("interrupted"), "{}", stderr(&out));
    let recs = records(&out);
    assert_eq!(
        recs.last().unwrap().get("error").get("code").as_str(),
        "interrupted"
    );
    assert_eq!(dir.names(), BTreeSet::from(["big.txt".to_string()]));
}

/// The pre-change build, if present (see the task notes in CHANGELOG.md).
fn snapshot() -> Option<PathBuf> {
    let path = repo_root().join("third_party/build/krapfli-snap6/krapfli");
    path.is_file().then_some(path)
}

// The earlier build used the reference seeds, so this holds only with the `seed` feature.
#[cfg(feature = "seed")]
#[test]
fn output_is_byte_identical_to_the_earlier_build() {
    let Some(snap) = snapshot() else {
        eprintln!("skipping: third_party/build/krapfli-snap6/krapfli not found");
        return;
    };
    for (name, effort) in [
        ("64x", "1"),
        ("x", "5"),
        ("alice29.txt", "1"),
        ("alice29.txt", "5"),
        ("asyoulik.txt", "10"),
    ] {
        let args = ["-c", "--effort", effort];
        let new = bin().args(args).arg(corpus(name)).output().unwrap();
        let old = Command::new(&snap)
            .args(args)
            .arg(corpus(name))
            .output()
            .unwrap();
        assert_eq!(code(&new), 0);
        assert!(
            new.stdout == old.stdout,
            "{name} at effort {effort} changed"
        );
    }
}
