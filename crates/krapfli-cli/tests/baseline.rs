//! The guaranteed baseline is the stock `brotli -q 11 FILE` command line.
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

use krapfli::Limits;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn ref_brotli() -> PathBuf {
    let path = std::env::var_os("KRAPFLI_REF_BROTLI").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/build/ref/brotli"),
        PathBuf::from,
    );
    assert!(
        path.is_file(),
        "reference brotli not found at {}",
        path.display()
    );
    path
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "krapfli-base-{}-{}",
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
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn random_bytes(len: usize, mut state: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            u8::try_from((state >> 24) & 0xff).unwrap()
        })
        .collect()
}

fn text_like(len: usize) -> Vec<u8> {
    let words = [
        "the",
        "quick",
        "brown",
        "fox",
        "jumps",
        "over",
        "lazy",
        "dog",
        "and",
        "compression",
        "window",
        "stream",
        "brotli",
        "encoder",
        "of",
        "a",
        "to",
        "in",
        "is",
        "that",
    ];
    let picks = random_bytes(len, 0x9e37_79b9_7f4a_7c15);
    let mut out = Vec::with_capacity(len + 16);
    for pick in picks {
        out.extend_from_slice(words[usize::from(pick) % words.len()].as_bytes());
        out.push(if pick % 17 == 0 { b'\n' } else { b' ' });
        if out.len() >= len {
            break;
        }
    }
    out.truncate(len);
    out
}

fn stock_cli(path: &Path) -> Vec<u8> {
    let out = Command::new(ref_brotli())
        .args(["-q", "11", "-c"])
        .arg(path)
        .output()
        .unwrap();
    assert!(out.status.success());
    out.stdout
}

fn krapfli(path: &Path, effort: &str) -> Vec<u8> {
    let out = Command::new(env!("CARGO_BIN_EXE_krapfli"))
        .args(["--effort", effort, "--threads", "2", "-c"])
        .arg(path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

#[cfg(feature = "cref")]
#[test]
fn seed_zero_is_byte_identical_to_the_stock_command_line() {
    use krapfli_cli::seeds::{Role, SeedKind, plan, produce};
    let dir = Scratch::new();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("one", vec![b'x']),
        ("kib1", random_bytes(1024, 1)),
        ("kib100", text_like(100 * 1024)),
        ("rand5m", random_bytes(5 << 20, 2)),
        ("text5m", text_like(5 << 20)),
    ];
    for (name, data) in cases {
        let path = dir.write(name, &data);
        let seeds = plan(data.len(), 1, 24, None);
        let stock = seeds.first().unwrap();
        assert_eq!(stock.role, Role::StockCli);
        assert!(matches!(stock.kind, SeedKind::Reference(_)));
        let ours = produce(&stock.kind, &data, None).unwrap();
        assert!(
            ours == stock_cli(&path),
            "{name}: seed 0 differs from brotli -q 11"
        );
    }
}

#[cfg(feature = "cref")]
#[test]
fn output_is_never_larger_than_stock_around_the_four_mib_boundary() {
    let dir = Scratch::new();
    for len in [(1usize << 22) - 1, 1 << 22, (1 << 22) + 1] {
        let data = random_bytes(len, 0xdead_beef ^ u64::try_from(len).unwrap());
        let path = dir.write(&format!("r{len}"), &data);
        let stock = stock_cli(&path).len();
        let ours = krapfli(&path, "1").len();
        assert!(ours <= stock, "{len}: {ours} > {stock}");
    }
}

#[cfg(feature = "cref")]
#[test]
fn small_inputs_do_not_declare_a_large_window() {
    let dir = Scratch::new();
    for (name, data, max_bits) in [
        ("one", vec![b'x'], 10u8),
        ("kib10", text_like(10 * 1024), 14),
    ] {
        let path = dir.write(name, &data);
        for effort in ["1", "10"] {
            let out = krapfli(&path, effort);
            let stream = krapfli::parse(&out, &Limits::default()).unwrap();
            assert!(
                stream.window_bits <= max_bits.max(16),
                "{name} effort {effort}: window {}",
                stream.window_bits
            );
            assert_ne!(stream.window_bits, 22, "{name} effort {effort}");
        }
    }
}

#[cfg(feature = "cref")]
#[test]
fn stats_report_stock_baseline_and_lgwin22_sizes() {
    let dir = Scratch::new();
    let data = random_bytes(3000, 7);
    let path = dir.write("d", &data);
    let json = dir.0.join("s.json");
    let out = Command::new(env!("CARGO_BIN_EXE_krapfli"))
        .args(["--effort", "1", "--stats-json"])
        .arg(&json)
        .arg("-o")
        .arg(dir.0.join("o.br"))
        .arg(&path)
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = fs::read_to_string(&json).unwrap();
    let field = |key: &str| -> usize {
        text.split(&format!("\"{key}\":"))
            .nth(1)
            .unwrap()
            .trim_start()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .unwrap()
    };
    assert_eq!(field("baseline_bytes"), stock_cli(&path).len());
    assert!(field("lgwin22_bytes") > 0);
}
