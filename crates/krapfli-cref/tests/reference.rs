// SPDX-License-Identifier: MIT
//! Compares the wrapper's output byte-for-byte with the reference `brotli` CLI
//! built from the same upstream sources, and checks parameter validation.
//!
//! The CLI is located through `KRAPFLI_REF_BROTLI`, defaulting to
//! `third_party/build/ref/brotli` relative to the workspace root. The tests fail
//! (they do not skip) when it is missing.

// Test helpers outside `#[test]` fns are not covered by clippy.toml's allow-expect-in-tests.
#![allow(clippy::expect_used)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use krapfli_cref::{Error, Mode, Params, compress, version};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

fn ref_brotli() -> PathBuf {
    let path = std::env::var_os("KRAPFLI_REF_BROTLI").map_or_else(
        || workspace_root().join("third_party/build/ref/brotli"),
        PathBuf::from,
    );
    assert!(
        path.is_file(),
        "reference brotli binary not found at {}; build it or set KRAPFLI_REF_BROTLI",
        path.display()
    );
    path
}

/// Writes `data` to a unique scratch file (the CLI sets a size hint only for files).
fn scratch(name: &str, data: &[u8]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cref");
    fs::create_dir_all(&dir).expect("create scratch dir");
    let path = dir.join(format!("{}-{name}", std::process::id()));
    fs::write(&path, data).expect("write scratch file");
    path
}

fn reference_compress(file: &Path, quality: u8, lgwin: u8) -> Vec<u8> {
    let out = Command::new(ref_brotli())
        .arg("-q")
        .arg(quality.to_string())
        .arg(format!("--lgwin={lgwin}"))
        .arg("-c")
        .arg(file)
        .stderr(Stdio::inherit())
        .output()
        .expect("run reference brotli");
    assert!(
        out.status.success(),
        "reference brotli failed: {:?}",
        out.status
    );
    out.stdout
}

fn reference_decompress(data: &[u8]) -> Vec<u8> {
    let file = scratch("rt.br", data);
    let out = Command::new(ref_brotli())
        .arg("-d")
        .arg("-c")
        .arg(&file)
        .output()
        .expect("run -d");
    assert!(out.status.success(), "reference decode failed");
    out.stdout
}

/// Mirrors what the CLI does: size hint equals the file length when nonzero.
fn params_like_cli(len: usize, quality: u8, lgwin: u8) -> Params {
    let size_hint = (len > 0).then(|| u64::try_from(len.min(1 << 30)).expect("fits"));
    Params {
        quality,
        lgwin,
        size_hint,
        ..Params::default()
    }
}

fn assert_matches_reference(name: &str, data: &[u8], combos: &[(u8, u8)]) {
    let file = scratch(name, data);
    for &(q, w) in combos {
        let ours = compress(data, &params_like_cli(data.len(), q, w)).expect("compress");
        let theirs = reference_compress(&file, q, w);
        assert!(
            ours == theirs,
            "{name}: q={q} w={w}: output differs ({} vs {})",
            ours.len(),
            theirs.len()
        );
    }
}

const ALL_COMBOS: &[(u8, u8)] = &[
    (0, 16),
    (1, 18),
    (2, 22),
    (5, 18),
    (9, 22),
    (11, 22),
    (11, 24),
];
const FEW_COMBOS: &[(u8, u8)] = &[(1, 18), (6, 22), (11, 22)];

/// xorshift64* with a fixed seed.
fn pseudo_random(len: usize, seed: u64) -> Vec<u8> {
    let mut s = seed;
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        s ^= s >> 12;
        s ^= s << 25;
        s ^= s >> 27;
        out.extend_from_slice(&s.wrapping_mul(0x2545_F491_4F6C_DD1D).to_le_bytes());
    }
    out.truncate(len);
    out
}

#[test]
fn empty_input() {
    assert_matches_reference("empty", b"", ALL_COMBOS);
}

#[test]
fn one_byte() {
    assert_matches_reference("one", b"x", ALL_COMBOS);
}

#[test]
fn small_text() {
    let text =
        b"The quick brown fox jumps over the lazy dog. Pack my box with five dozen liquor jugs.";
    assert_matches_reference("text", text, ALL_COMBOS);
}

#[test]
fn pseudo_random_1mib() {
    assert_matches_reference(
        "rand",
        &pseudo_random(1 << 20, 0x9E37_79B9_7F4A_7C15),
        FEW_COMBOS,
    );
}

#[test]
fn repetitive() {
    let data: Vec<u8> = b"abcabcabd".iter().copied().cycle().take(300_000).collect();
    assert_matches_reference("rep", &data, ALL_COMBOS);
    assert_matches_reference("zeros", &vec![0u8; 1 << 20], FEW_COMBOS);
}

#[test]
fn upstream_testdata_files() {
    let dir = workspace_root().join("third_party/brotli-upstream/tests/testdata");
    assert!(dir.is_dir(), "missing {}", dir.display());
    let mut seen = 0;
    for entry in fs::read_dir(&dir).expect("read testdata") {
        let path = entry.expect("entry").path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .expect("utf8 name")
            .to_owned();
        if name.ends_with(".compressed") || !path.is_file() {
            continue;
        }
        let data = fs::read(&path).expect("read testdata file");
        // The 12 MB binast file is only run at fast qualities to keep the suite quick.
        let combos: &[(u8, u8)] = if data.len() > (4 << 20) {
            &[(1, 22), (5, 22)]
        } else {
            FEW_COMBOS
        };
        assert_matches_reference(&name, &data, combos);
        seen += 1;
    }
    assert!(seen > 10, "expected several testdata files, found {seen}");
}

#[test]
fn input_over_16_mib_is_multi_metablock_and_round_trips() {
    // Compressible but non-trivial: random words from a small vocabulary.
    let noise = pseudo_random(1 << 16, 42);
    let mut data = Vec::with_capacity(17 << 20);
    let mut i = 0usize;
    while data.len() < (17 << 20) + 12345 {
        let w = usize::from(noise[i % noise.len()]) % 200;
        data.extend_from_slice(format!("word{w} ").as_bytes());
        i += 1;
    }
    assert!(data.len() > (16 << 20));
    for &(q, w) in &[(1u8, 22u8), (5, 24)] {
        let ours = compress(&data, &params_like_cli(data.len(), q, w)).expect("compress");
        assert!(ours.len() < data.len() / 2);
        assert!(
            reference_decompress(&ours) == data,
            "round trip failed q={q}"
        );
    }
    let file = scratch("big", &data);
    let ours = compress(&data, &params_like_cli(data.len(), 5, 24)).expect("compress");
    assert!(
        ours == reference_compress(&file, 5, 24),
        "17 MiB output differs from reference"
    );
}

#[test]
fn version_is_1_2_1() {
    assert_eq!(version(), (1, 2, 1));
}

#[test]
fn defaults() {
    let p = Params::default();
    assert_eq!((p.quality, p.lgwin, p.lgblock), (11, 22, 0));
    assert_eq!(p.mode, Mode::Generic);
    assert!(p.size_hint.is_none() && p.npostfix.is_none() && p.ndirect.is_none());
    assert!(!p.disable_literal_context_modeling);
    assert_eq!(p.validate(), Ok(()));
}

#[test]
fn legal_extremes_compress() {
    for params in [
        Params::new(0, 10).unwrap(),
        Params::new(11, 24).unwrap(),
        Params {
            lgblock: 16,
            ..Params::new(5, 18).unwrap()
        },
        Params {
            lgblock: 24,
            ..Params::new(5, 24).unwrap()
        },
        Params {
            mode: Mode::Text,
            ..Params::new(9, 20).unwrap()
        },
        Params {
            mode: Mode::Font,
            ..Params::new(9, 20).unwrap()
        },
        Params {
            disable_literal_context_modeling: true,
            ..Params::new(9, 20).unwrap()
        },
        Params {
            npostfix: Some(3),
            ndirect: Some(120),
            ..Params::new(10, 20).unwrap()
        },
        Params {
            npostfix: Some(0),
            ndirect: Some(15),
            ..Params::new(10, 20).unwrap()
        },
        Params {
            size_hint: Some(u64::from(u32::MAX)),
            ..Params::new(3, 20).unwrap()
        },
    ] {
        let data = pseudo_random(5000, 7);
        let out = compress(&data, &params).expect("legal params must work");
        assert_eq!(reference_decompress(&out), data, "{params:?}");
    }
}

fn with(f: impl FnOnce(&mut Params)) -> Params {
    let mut p = Params::default();
    f(&mut p);
    p
}

fn assert_rejected(params: &Params, expected: &Error) {
    assert_eq!(params.validate(), Err(expected.clone()), "{params:?}");
    assert_eq!(compress(b"data", params).as_ref(), Err(expected));
}

#[test]
fn illegal_scalar_params_are_rejected() {
    assert_rejected(&with(|p| p.quality = 12), &Error::InvalidQuality(12));
    assert_rejected(&with(|p| p.lgwin = 9), &Error::InvalidLgwin(9));
    assert_rejected(&with(|p| p.lgwin = 25), &Error::InvalidLgwin(25));
    assert_rejected(&with(|p| p.lgwin = 30), &Error::InvalidLgwin(30));
    assert_rejected(&with(|p| p.lgblock = 1), &Error::InvalidLgblock(1));
    assert_rejected(&with(|p| p.lgblock = 15), &Error::InvalidLgblock(15));
    assert_rejected(&with(|p| p.lgblock = 25), &Error::InvalidLgblock(25));
    let big = u64::from(u32::MAX) + 1;
    assert_rejected(
        &with(|p| p.size_hint = Some(big)),
        &Error::InvalidSizeHint(big),
    );
    assert_eq!(Params::new(12, 22), Err(Error::InvalidQuality(12)));
    assert_eq!(Params::new(11, 31), Err(Error::InvalidLgwin(31)));
}

#[test]
fn illegal_distance_params_are_rejected() {
    assert_rejected(&with(|p| p.npostfix = Some(4)), &Error::InvalidNpostfix(4));
    assert_rejected(
        &with(|p| p.ndirect = Some(16)),
        &Error::InvalidNdirect {
            ndirect: 16,
            npostfix: 0,
        },
    );
    assert_rejected(
        &with(|p| {
            p.npostfix = Some(2);
            p.ndirect = Some(6);
        }),
        &Error::InvalidNdirect {
            ndirect: 6,
            npostfix: 2,
        },
    );
    assert_rejected(
        &with(|p| {
            p.npostfix = Some(1);
            p.ndirect = Some(32);
        }),
        &Error::InvalidNdirect {
            ndirect: 32,
            npostfix: 1,
        },
    );
}

#[test]
fn error_display_is_informative() {
    assert!(Error::InvalidQuality(12).to_string().contains("12"));
    assert!(Error::Stalled.to_string().contains("progress"));
}
