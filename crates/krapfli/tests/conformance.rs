// SPDX-License-Identifier: MIT
//! Conformance: every `X.compressed*` vector from Google Brotli's test data
//! decodes to `X`, and parse followed by interpret reproduces it as well.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

fn testdata_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/conformance/google-brotli")
}

/// All (compressed vector, expected output) path pairs.
fn vectors() -> Vec<(PathBuf, PathBuf)> {
    let dir = testdata_dir();
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("conformance directory missing") {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if let Some((base, _)) = name.split_once(".compressed") {
            out.push((path.clone(), dir.join(base)));
        }
    }
    out.sort();
    assert!(
        out.len() >= 40,
        "expected the full vector set, found {}",
        out.len()
    );
    out
}

#[test]
fn every_vector_decodes() {
    for (compressed, original) in vectors() {
        let input = std::fs::read(&compressed).unwrap();
        let expected = std::fs::read(&original).unwrap();
        let got = krapfli::decode(&input, &krapfli::Limits::default())
            .unwrap_or_else(|e| panic!("{}: {e}", compressed.display()));
        assert!(got == expected, "{}: output differs", compressed.display());
    }
}

#[test]
fn every_vector_parses_and_interprets() {
    for (compressed, original) in vectors() {
        let input = std::fs::read(&compressed).unwrap();
        let expected = std::fs::read(&original).unwrap();
        let stream = krapfli::parse(&input, &krapfli::Limits::default()).unwrap();
        let got = krapfli::interpret(&stream, &krapfli::Limits::default())
            .unwrap_or_else(|e| panic!("{}: {e}", compressed.display()));
        assert!(
            got == expected,
            "{}: interpreted output differs",
            compressed.display()
        );
    }
}
