// SPDX-License-Identifier: MIT
//! Integration tests that run the built `krapfli` binary.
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
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn corpus(name: &str) -> PathBuf {
    repo_root()
        .join("tests/conformance/google-brotli")
        .join(name)
}

fn ref_brotli() -> PathBuf {
    let path = std::env::var_os("KRAPFLI_REF_BROTLI").map_or_else(
        || repo_root().join("third_party/build/ref/brotli"),
        PathBuf::from,
    );
    assert!(
        path.is_file(),
        "reference brotli not found at {}; build it (third_party/build/ref/brotli) or set KRAPFLI_REF_BROTLI",
        path.display()
    );
    path
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "krapfli-it-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn copy_in(&self, name: &str) -> PathBuf {
        let dest = self.path(name);
        fs::copy(corpus(name), &dest).unwrap();
        dest
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn krapfli(args: &[&std::ffi::OsStr], stdin: Option<&[u8]>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_krapfli"))
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let writer = stdin.map(|data| {
        let mut pipe = child.stdin.take().unwrap();
        let data = data.to_vec();
        std::thread::spawn(move || {
            pipe.write_all(&data).ok();
        })
    });
    let out = child.wait_with_output().unwrap();
    if let Some(w) = writer {
        w.join().unwrap();
    }
    out
}

fn kr(args: &[&str]) -> Output {
    let os: Vec<&std::ffi::OsStr> = args.iter().map(std::ffi::OsStr::new).collect();
    krapfli(&os, None)
}

fn p(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn code(out: &Output) -> i32 {
    out.status.code().unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn ref_decode(br: &Path) -> Vec<u8> {
    let out = Command::new(ref_brotli())
        .args(["-d", "-c"])
        .arg(br)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "reference decoder rejected {}",
        br.display()
    );
    out.stdout
}

fn ref_encode(input: &Path, quality: u32, out: &Path) -> u64 {
    let status = Command::new(ref_brotli())
        .arg(format!("--quality={quality}"))
        .arg("-f")
        .arg("-o")
        .arg(out)
        .arg(input)
        .status()
        .unwrap();
    assert!(status.success());
    fs::metadata(out).unwrap().len()
}

const FILES: [&str; 5] = ["alice29.txt", "empty", "x", "64x", "random_org_10k.bin"];

#[test]
fn output_decodes_and_is_no_larger_than_reference_q11() {
    let dir = Scratch::new();
    for name in FILES {
        let input = dir.copy_in(name);
        let out = dir.path(&format!("{name}.krapfli.br"));
        let run = kr(&["-o", p(&out), p(&input)]);
        assert_eq!(code(&run), 0, "{name}: {}", stderr(&run));
        assert_eq!(ref_decode(&out), fs::read(&input).unwrap(), "{name}");
        let ref_out = dir.path(&format!("{name}.ref.br"));
        let ref_size = ref_encode(&input, 11, &ref_out);
        let size = fs::metadata(&out).unwrap().len();
        if cfg!(feature = "seed") {
            assert!(size <= ref_size, "{name}: {size} > {ref_size}");
        }
    }
}

#[test]
fn default_output_name_is_input_plus_br() {
    let dir = Scratch::new();
    let input = dir.copy_in("64x");
    let run = kr(&["--effort", "1", p(&input)]);
    assert_eq!(code(&run), 0, "{}", stderr(&run));
    assert_eq!(ref_decode(&dir.path("64x.br")), fs::read(&input).unwrap());
}

#[test]
fn stdin_and_stdout_modes() {
    let data = fs::read(corpus("alice29.txt")).unwrap();
    let run = krapfli(&["-c".as_ref(), "-".as_ref()], Some(&data));
    assert_eq!(code(&run), 0, "{}", stderr(&run));
    let dir = Scratch::new();
    let br = dir.path("stdin.br");
    fs::write(&br, &run.stdout).unwrap();
    assert_eq!(ref_decode(&br), data);
    // Standard input with no -c also writes to standard output.
    let run2 = krapfli(
        &["--effort".as_ref(), "1".as_ref(), "-".as_ref()],
        Some(&data),
    );
    assert_eq!(code(&run2), 0);
    fs::write(&br, &run2.stdout).unwrap();
    assert_eq!(ref_decode(&br), data);
    // -c with a file argument.
    let input = dir.copy_in("alice29.txt");
    let run3 = kr(&["-c", "--effort", "1", p(&input)]);
    assert_eq!(code(&run3), 0);
    assert!(!dir.path("alice29.txt.br").exists());
    fs::write(&br, &run3.stdout).unwrap();
    assert_eq!(ref_decode(&br), data);
}

#[test]
fn refuses_to_overwrite_without_force() {
    let dir = Scratch::new();
    let input = dir.copy_in("x");
    let out = dir.path("x.br");
    fs::write(&out, b"precious").unwrap();
    let run = kr(&[p(&input)]);
    assert_eq!(code(&run), 1);
    assert!(stderr(&run).contains("already exists"), "{}", stderr(&run));
    assert_eq!(fs::read(&out).unwrap(), b"precious");
    let run = kr(&["--force", p(&input)]);
    assert_eq!(code(&run), 0, "{}", stderr(&run));
    assert_eq!(ref_decode(&out), fs::read(&input).unwrap());
}

#[test]
fn never_overwrites_or_aliases_the_input() {
    let dir = Scratch::new();
    let input = dir.copy_in("alice29.txt");
    let original = fs::read(&input).unwrap();
    for force in [false, true] {
        let mut args = vec!["-o", p(&input), p(&input)];
        if force {
            args.insert(0, "--force");
        }
        let run = kr(&args);
        assert_eq!(code(&run), 1, "{}", stderr(&run));
        assert_eq!(fs::read(&input).unwrap(), original);
    }
    // A different spelling of the same path.
    let spelled = format!("{}/./alice29.txt", p(&dir.0));
    let run = kr(&["--force", "-o", &spelled, p(&input)]);
    assert_eq!(code(&run), 1);
    assert_eq!(fs::read(&input).unwrap(), original);
    // Hard link and symbolic link aliases.
    #[cfg(unix)]
    {
        let hard = dir.path("hard.txt");
        fs::hard_link(&input, &hard).unwrap();
        let run = kr(&["--force", "-o", p(&hard), p(&input)]);
        assert_eq!(code(&run), 1, "{}", stderr(&run));
        let soft = dir.path("soft.txt");
        std::os::unix::fs::symlink(&input, &soft).unwrap();
        let run = kr(&["--force", "-o", p(&soft), p(&input)]);
        assert_eq!(code(&run), 1, "{}", stderr(&run));
        assert_eq!(fs::read(&input).unwrap(), original);
    }
}

#[test]
fn failed_runs_leave_no_temporary_files() {
    let dir = Scratch::new();
    let bad = dir.path("bad.br");
    fs::write(&bad, b"definitely not brotli").unwrap();
    let run = kr(&["--recompress", p(&bad)]);
    assert_eq!(code(&run), 1);
    let names: Vec<String> = fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["bad.br"]);
}

#[test]
fn recompress_of_q5_stream_is_no_larger_and_decodes() {
    let dir = Scratch::new();
    let input = dir.copy_in("alice29.txt");
    let q5 = dir.path("q5.br");
    let q5_size = ref_encode(&input, 5, &q5);
    let out = dir.path("re.br");
    let run = kr(&["--recompress", "-o", p(&out), p(&q5)]);
    assert_eq!(code(&run), 0, "{}", stderr(&run));
    assert!(fs::metadata(&out).unwrap().len() <= q5_size);
    assert_eq!(ref_decode(&out), fs::read(&input).unwrap());
}

#[test]
fn recompress_of_corrupted_stream_fails_cleanly() {
    let dir = Scratch::new();
    let input = dir.copy_in("alice29.txt");
    let q5 = dir.path("q5.br");
    ref_encode(&input, 5, &q5);
    let good = fs::read(&q5).unwrap();
    let mut truncated = good.clone();
    truncated.truncate(good.len() / 2);
    let mut flipped = good.clone();
    for i in [3usize, 20, 100, 1000] {
        if let Some(b) = flipped.get_mut(i) {
            *b ^= 0xA5;
        }
    }
    for (name, bytes) in [
        ("trunc.br", truncated),
        ("flip.br", flipped),
        ("junk.br", vec![0xFF; 64]),
    ] {
        let path = dir.path(name);
        fs::write(&path, bytes).unwrap();
        let out = dir.path(&format!("{name}.out"));
        let run = kr(&["--recompress", "-o", p(&out), p(&path)]);
        assert_eq!(code(&run), 1, "{name}: {}", stderr(&run));
        assert!(!out.exists(), "{name}");
        assert!(!stderr(&run).contains("panicked"), "{name}");
    }
}

#[test]
fn output_is_deterministic_across_runs_and_thread_counts() {
    let dir = Scratch::new();
    let data = fs::read(corpus("alice29.txt")).unwrap();
    let input = dir.path("part.txt");
    // Effort 100 has many seeds, screening on several threads, and two
    // finalists; 8 KB keeps all of that while staying fast under coverage.
    fs::write(&input, &data[..8_000]).unwrap();
    let mut outputs = Vec::new();
    for (i, threads) in ["1", "4", "4", "2"].into_iter().enumerate() {
        let out = dir.path(&format!("det{i}.br"));
        let run = kr(&[
            "--effort",
            "100",
            "--seed",
            "7",
            "--threads",
            threads,
            "-o",
            p(&out),
            p(&input),
        ]);
        assert_eq!(code(&run), 0, "{}", stderr(&run));
        outputs.push(fs::read(&out).unwrap());
    }
    assert!(outputs.windows(2).all(|w| w[0] == w[1]));
}

#[test]
fn time_limit_zero_still_returns_a_valid_result() {
    let dir = Scratch::new();
    let input = dir.copy_in("alice29.txt");
    let out = dir.path("t0.br");
    let run = kr(&[
        "--time-limit",
        "0",
        "--effort",
        "1000",
        "-o",
        p(&out),
        p(&input),
    ]);
    assert_eq!(code(&run), 0, "{}", stderr(&run));
    assert_eq!(ref_decode(&out), fs::read(&input).unwrap());
    let ref_out = dir.path("ref.br");
    if cfg!(feature = "seed") {
        assert!(fs::metadata(&out).unwrap().len() <= ref_encode(&input, 11, &ref_out));
    }
}

#[test]
fn decompression_bomb_is_rejected_under_memory_limit() {
    let dir = Scratch::new();
    let zeros = dir.path("zeros");
    fs::write(&zeros, vec![0u8; 64 << 20]).unwrap();
    let bomb = dir.path("bomb.br");
    let bomb_size = ref_encode(&zeros, 1, &bomb);
    assert!(bomb_size < 100_000, "bomb should be tiny, got {bomb_size}");
    fs::remove_file(&zeros).unwrap();
    let out = dir.path("bomb.out.br");
    let run = kr(&[
        "--recompress",
        "--memory-limit",
        "16M",
        "-o",
        p(&out),
        p(&bomb),
    ]);
    assert_eq!(code(&run), 1, "{}", stderr(&run));
    assert!(stderr(&run).contains("limit"), "{}", stderr(&run));
    assert!(!out.exists());
}

#[test]
fn memory_limit_refuses_inputs_whose_working_set_is_too_big() {
    let dir = Scratch::new();
    let input = dir.copy_in("alice29.txt");
    let run = kr(&[
        "--memory-limit",
        "1M",
        "-o",
        p(&dir.path("o.br")),
        p(&input),
    ]);
    assert_eq!(code(&run), 1);
    assert!(stderr(&run).contains("memory-limit"));
}

#[test]
fn usage_errors_exit_2_and_help_exits_0() {
    assert_eq!(code(&kr(&[])), 2);
    assert_eq!(code(&kr(&["--effort", "0", "x"])), 2);
    assert_eq!(code(&kr(&["--bogus"])), 2);
    assert_eq!(code(&kr(&["-c", "-o", "x", "y"])), 2);
    let help = kr(&["--help"]);
    assert_eq!(code(&help), 0);
    assert!(String::from_utf8_lossy(&help.stdout).contains("--stats-json"));
    let version = kr(&["--version"]);
    assert_eq!(code(&version), 0);
    assert!(String::from_utf8_lossy(&version.stdout).contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn error_output_escapes_untrusted_file_names() {
    let run = kr(&["/no/such/dir/\u{1b}[2Jevil\u{7}name"]);
    assert_eq!(code(&run), 1);
    let text = stderr(&run);
    assert!(
        !text.contains('\u{1b}') && !text.contains('\u{7}'),
        "{text:?}"
    );
}

#[test]
fn verbose_prints_candidate_statistics_to_stderr() {
    let dir = Scratch::new();
    let input = dir.copy_in("x");
    let run = kr(&[
        "-v",
        "--effort",
        "10",
        "-o",
        p(&dir.path("v.br")),
        p(&input),
    ]);
    assert_eq!(code(&run), 0);
    let text = stderr(&run);
    assert!(
        text.contains("candidate") && text.contains("wrote"),
        "{text}"
    );
    assert_eq!(run.stdout.len(), 0);
}

#[test]
fn stats_json_is_valid_json_with_documented_fields() {
    let dir = Scratch::new();
    let input = dir.copy_in("alice29.txt");
    let json_path = dir.path("stats.json");
    let out = dir.path("s.br");
    let run = kr(&[
        "--effort",
        "10",
        "--seed",
        "5",
        "--stats-json",
        p(&json_path),
        "-o",
        p(&out),
        p(&input),
    ]);
    assert_eq!(code(&run), 0, "{}", stderr(&run));
    let doc = json::parse(&fs::read_to_string(&json_path).unwrap());
    let size = |name: &str| doc.get(name).as_u64();
    assert_eq!(size("input_bytes"), fs::metadata(&input).unwrap().len());
    assert_eq!(size("output_bytes"), fs::metadata(&out).unwrap().len());
    let ref_out = dir.path("ref.br");
    assert!(size("baseline_bytes") >= size("output_bytes"));
    if cfg!(feature = "seed") {
        assert_eq!(size("baseline_bytes"), ref_encode(&input, 11, &ref_out));
    }
    assert_eq!(size("effort"), 10);
    assert_eq!(size("seed"), 5);
    assert_eq!(doc.get("version").as_str(), env!("CARGO_PKG_VERSION"));
    assert!(doc.get("percent_saved_vs_baseline").is_number());
    assert!(doc.get("elapsed_ms").is_number());
    assert!(!doc.get("time_limit_reached").as_bool());
    check_candidates(&doc, size("output_bytes"));
}

fn check_candidates(doc: &json::Value, output_bytes: u64) {
    let candidates = doc.get("candidates").as_array();
    assert!(candidates.len() >= 2);
    for c in candidates {
        for key in [
            "index",
            "label",
            "status",
            "seed_bytes",
            "best_bytes",
            "elapsed_ms",
        ] {
            c.get(key);
        }
    }
    let best = candidates
        .iter()
        .filter_map(|c| c.get("best_bytes").try_u64())
        .min()
        .unwrap();
    assert_eq!(best, output_bytes);
    let winner = doc.get("winner").get("index").as_u64();
    assert!(winner < u64::try_from(candidates.len()).unwrap());
}

#[test]
fn stats_json_to_stdout_is_valid_json() {
    let dir = Scratch::new();
    let input = dir.copy_in("x");
    let run = kr(&[
        "--effort",
        "1",
        "--stats-json",
        "-",
        "-o",
        p(&dir.path("o.br")),
        p(&input),
    ]);
    assert_eq!(code(&run), 0, "{}", stderr(&run));
    let doc = json::parse(&String::from_utf8(run.stdout).unwrap());
    assert_eq!(doc.get("mode").as_str(), "compress");
}

#[path = "support/json.rs"]
mod json;

#[test]
fn output_never_replaces_the_file_standard_input_is_redirected_from() {
    let dir = Scratch::new();
    let victim = dir.0.join("victim.txt");
    let original = b"the same line, again and again\n".repeat(200);
    fs::write(&victim, &original).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_krapfli"))
        .args(["--effort", "1", "--force", "-o"])
        .arg(&victim)
        .arg("-")
        .stdin(Stdio::from(fs::File::open(&victim).unwrap()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert_eq!(fs::read(&victim).unwrap(), original);
}
