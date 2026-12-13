// SPDX-License-Identifier: MIT
//! Compiles the upstream C decoder (third_party/brotli-upstream v1.2.1) as a
//! differential oracle. Fuzz-only: never linked into the shipped workspace.
fn main() {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../third_party/brotli-upstream/c");
    let mut b = cc::Build::new();
    b.include(root.join("include"));
    for dir in ["dec", "common"] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let p = entry.unwrap().path();
            if p.extension().is_some_and(|e| e == "c") {
                println!("cargo:rerun-if-changed={}", p.display());
                b.file(p);
            }
        }
    }
    b.file("src/ref_shim.c");
    b.opt_level(2).warnings(false);
    b.compile("brotli_ref");
    println!("cargo:rerun-if-changed=src/ref_shim.c");
}
