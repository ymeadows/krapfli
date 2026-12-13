// SPDX-License-Identifier: MIT
//! Build script: compiles the vendored, unmodified Google Brotli C encoder.
//!
//! No network access, no downloads. Only `vendor/brotli/c/common` and
//! `vendor/brotli/c/enc` are compiled; the decoder is intentionally absent.
//!
//! Set `KRAPFLI_CREF_ASAN=1` to compile the C code with `AddressSanitizer`.

use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;

/// Collects every `.c` file directly inside `dir`, sorted for reproducibility.
fn c_files(dir: &Path) -> Result<Vec<std::path::PathBuf>, Box<dyn Error>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "c") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new("vendor/brotli/c");
    println!("cargo::rerun-if-changed=vendor");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=KRAPFLI_CREF_ASAN");

    let mut build = cc::Build::new();
    build
        .include(root.join("include"))
        .opt_level(2)
        .define("NDEBUG", None)
        // Strict IEEE floating point: no fused multiply-add contraction. Clang
        // and GCC contract `a * b + c` by default where the target has FMA
        // (arm64), which rounds the encoder's cost estimates differently and
        // occasionally changes its output; x86-64 builds without FMA never
        // contract. With contraction off the output is the same on every
        // platform, and it is what krapfli-seed reproduces byte for byte.
        .flag_if_supported("-ffp-contract=off")
        .warnings(false)
        .extra_warnings(false);
    for dir in ["common", "enc"] {
        for file in c_files(&root.join(dir))? {
            build.file(file);
        }
    }
    if env::var("KRAPFLI_CREF_ASAN").is_ok_and(|v| v == "1") {
        build
            .flag("-fsanitize=address")
            .flag("-fno-omit-frame-pointer");
    }
    build.try_compile("brotli_enc_vendored")?;

    // The encoder calls libm (log2, etc.); macOS and Windows link it implicitly.
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os != "macos" && os != "windows" && os != "ios" {
        println!("cargo::rustc-link-lib=m");
    }
    Ok(())
}
