// SPDX-License-Identifier: MIT
//! Shared helpers for the differential tests and the offline comparison
//! example: the seed configurations krapfli uses, and a byte-for-byte check
//! against the C reference encoder (`krapfli-cref`, google/brotli v1.2.1).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::disallowed_macros,
    clippy::excessive_nesting,
    reason = "test code may use plain arithmetic, indexing, and panicking std APIs"
)]
#![allow(
    missing_docs,
    dead_code,
    reason = "each test binary or example uses a subset of these helpers"
)]
#![allow(
    clippy::disallowed_methods,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use std::path::PathBuf;

/// One encoder configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Config {
    pub(crate) quality: u8,
    pub(crate) lgwin: u8,
    pub(crate) mode: krapfli_seed::Mode,
    pub(crate) lgblock: u8,
    /// Pass the input length as the size hint (the stock command line does).
    pub(crate) hint: bool,
}

pub(crate) const MODES: [krapfli_seed::Mode; 3] = [
    krapfli_seed::Mode::Generic,
    krapfli_seed::Mode::Text,
    krapfli_seed::Mode::Font,
];

/// Block sizes krapfli passes (0 is the encoder's own choice).
pub(crate) const LGBLOCKS: [u8; 6] = [0, 16, 18, 20, 22, 24];

impl Config {
    pub(crate) const fn q11(lgwin: u8) -> Self {
        Self {
            quality: 11,
            lgwin,
            mode: krapfli_seed::Mode::Generic,
            lgblock: 0,
            hint: false,
        }
    }

    pub(crate) fn label(self) -> String {
        let mode = match self.mode {
            krapfli_seed::Mode::Generic => "generic",
            krapfli_seed::Mode::Text => "text",
            krapfli_seed::Mode::Font => "font",
        };
        let hint = if self.hint { " hint" } else { "" };
        format!(
            "q{} lgwin{} {mode} lgblock{}{hint}",
            self.quality, self.lgwin, self.lgblock
        )
    }

    pub(crate) fn seed(self, len: usize) -> krapfli_seed::Params {
        krapfli_seed::Params {
            quality: self.quality,
            lgwin: self.lgwin,
            lgblock: self.lgblock,
            mode: self.mode,
            size_hint: self.size_hint(len),
            ..krapfli_seed::Params::default()
        }
    }

    pub(crate) fn cref(self, len: usize) -> krapfli_cref::Params {
        krapfli_cref::Params {
            quality: self.quality,
            lgwin: self.lgwin,
            lgblock: self.lgblock,
            mode: match self.mode {
                krapfli_seed::Mode::Generic => krapfli_cref::Mode::Generic,
                krapfli_seed::Mode::Text => krapfli_cref::Mode::Text,
                krapfli_seed::Mode::Font => krapfli_cref::Mode::Font,
            },
            size_hint: self.size_hint(len),
            ..krapfli_cref::Params::default()
        }
    }

    /// The stock command line's hint: the length, at most 1 GiB, none when
    /// empty (krapfli-cli `seeds::stock_size_hint`).
    fn size_hint(self, len: usize) -> Option<u64> {
        let len = u64::try_from(len).unwrap_or(u64::MAX);
        (self.hint && len > 0).then_some(len.min(1 << 30))
    }
}

/// Every configuration any krapfli effort level can request, as a superset:
/// quality 11 at every window, mode and block size; quality 11 with the
/// size hint (stock command line); quality 10 at every window (the basin
/// seed). Windows are clamped to `10..=24` by krapfli, so all are listed.
pub(crate) fn all_configs() -> Vec<Config> {
    let mut out = Vec::new();
    for lgwin in 10..=24 {
        for mode in MODES {
            for lgblock in LGBLOCKS {
                out.push(Config {
                    mode,
                    lgblock,
                    ..Config::q11(lgwin)
                });
            }
        }
        out.push(Config {
            hint: true,
            ..Config::q11(lgwin)
        });
        out.push(Config {
            quality: 10,
            ..Config::q11(lgwin)
        });
    }
    out
}

/// Smallest window exponent whose window (`2^w - 16` bytes) covers `len`
/// (krapfli-cli `seeds::covering_lgwin`).
pub(crate) fn covering_lgwin(len: usize) -> u8 {
    (10..=24u8)
        .find(|&w| (1usize << w) - 16 >= len)
        .unwrap_or(24)
}

/// The seeds krapfli encodes at efforts 1 to 10 for an input of `len` bytes:
/// the stock command line, the library default, lgwin 24, and the quality 10
/// basin seed.
pub(crate) fn default_configs(len: usize) -> Vec<Config> {
    let covering = covering_lgwin(len);
    vec![
        Config {
            hint: true,
            ..Config::q11(covering)
        },
        Config::q11(22),
        Config::q11(24),
        Config {
            quality: 10,
            ..Config::q11(covering)
        },
    ]
}

/// The extra seeds of efforts 11 and up (tiers 100 and 1000) for `len`.
pub(crate) fn extended_configs(len: usize) -> Vec<Config> {
    let covering = covering_lgwin(len);
    let mut out = Vec::new();
    for lgwin in 16..=24 {
        for mode in MODES {
            out.push(Config {
                mode,
                ..Config::q11(lgwin)
            });
        }
    }
    for lgwin in [covering, 22, 24] {
        for mode in MODES {
            out.push(Config {
                mode,
                ..Config::q11(lgwin)
            });
        }
        for mode in [krapfli_seed::Mode::Generic, krapfli_seed::Mode::Text] {
            for lgblock in [16, 18, 20, 22, 24] {
                out.push(Config {
                    mode,
                    lgblock,
                    ..Config::q11(lgwin)
                });
            }
        }
    }
    let mut unique: Vec<Config> = Vec::new();
    for c in out {
        if !unique.contains(&c) {
            unique.push(c);
        }
    }
    unique
}

/// Compresses `data` with both encoders; `Err` describes the first
/// difference.
pub(crate) fn compare(data: &[u8], config: Config) -> Result<usize, String> {
    let rust = krapfli_seed::compress(data, &config.seed(data.len()))
        .map_err(|e| format!("krapfli-seed failed: {e}"))?;
    let c = krapfli_cref::compress(data, &config.cref(data.len()))
        .map_err(|e| format!("krapfli-cref failed: {e}"))?;
    if rust == c {
        return Ok(rust.len());
    }
    let first = rust
        .iter()
        .zip(&c)
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| rust.len().min(c.len()));
    Err(format!(
        "{}: {} bytes (Rust) versus {} bytes (C), first difference at byte {first}",
        config.label(),
        rust.len(),
        c.len()
    ))
}

/// Runs `jobs` on `threads` worker threads and returns the failures.
pub(crate) fn run_parallel<J: Sync>(
    jobs: &[J],
    threads: usize,
    work: impl Fn(&J) -> Result<(), String> + Sync,
) -> Vec<String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failures = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { break };
                    if let Err(e) = work(job) {
                        failures.lock().unwrap().push(e);
                    }
                }
            });
        }
    });
    failures.into_inner().unwrap()
}

/// Worker threads: `KRAPFLI_SEED_THREADS`, else at most 3.
pub(crate) fn threads() -> usize {
    std::env::var("KRAPFLI_SEED_THREADS")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map_or(2, std::num::NonZero::get)
                .min(3)
        })
}

pub(crate) fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The google/brotli conformance originals, narrowed by `KRAPFLI_REF_FILTER`.
pub(crate) fn conformance_files() -> Vec<PathBuf> {
    let dir = workspace_root().join("tests/conformance/google-brotli");
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("conformance directory missing")
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            !name.contains(".compressed") && name != "LICENSE" && name != "SOURCE.txt"
        })
        .collect();
    out.sort();
    if let Ok(filter) = std::env::var("KRAPFLI_REF_FILTER") {
        out.retain(|f| f.to_string_lossy().contains(&filter));
    }
    out
}

/// Deterministic xorshift bytes.
pub(crate) fn random_bytes(len: usize, mut state: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[3]
        })
        .collect()
}

/// Text-like input: words from a small vocabulary with punctuation.
pub(crate) fn text_like(len: usize, mut state: u64) -> Vec<u8> {
    const WORDS: [&str; 16] = [
        "the", "seed", "window", "of", "a", "brotli", "stream", "and", "encoder", "block",
        "quality", "match", "literal", "distance", "context", "byte",
    ];
    let mut out = Vec::with_capacity(len + 16);
    while out.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.extend_from_slice(WORDS[usize::try_from(state % 16).unwrap()].as_bytes());
        out.push(match state % 23 {
            0 => b'\n',
            1 | 2 => b',',
            3 => b'.',
            _ => b' ',
        });
    }
    out.truncate(len);
    out
}

/// Small generated inputs: empty, one byte, runs, random, repetitive, text,
/// and mixtures that cross the 64 KiB smallest block size.
pub(crate) fn generated_inputs() -> Vec<(&'static str, Vec<u8>)> {
    let mut mixed = text_like(40_000, 7);
    mixed.extend(random_bytes(20_000, 9));
    mixed.extend(std::iter::repeat_n(b'z', 10_000));
    mixed.extend(text_like(30_000, 11));
    vec![
        ("empty", Vec::new()),
        ("one byte", vec![b'x']),
        ("two bytes", vec![0, 255]),
        ("run 5000", vec![0u8; 5000]),
        ("run 70000", vec![b'a'; 70_000]),
        ("random 3000", random_bytes(3000, 1)),
        ("random 66000", random_bytes(66_000, 2)),
        ("repetitive", b"abcabcabdabcabcabdXYZ0123456789".repeat(400)),
        ("text 5000", text_like(5000, 3)),
        ("mixed 100000", mixed),
    ]
}
