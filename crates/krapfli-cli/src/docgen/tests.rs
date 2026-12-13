#![allow(
// SPDX-License-Identifier: MIT
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::*;
use std::path::PathBuf;

const BEGIN: &str = "<!-- BEGIN GENERATED OPTIONS (krapfli docgen; do not edit) -->\n";
const END: &str = "<!-- END GENERATED OPTIONS -->\n";

fn docs() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs")
}

fn bless() -> bool {
    std::env::var_os("KRAPFLI_BLESS").is_some_and(|v| v == "1")
}

#[test]
fn man_page_is_up_to_date() {
    let path = docs().join("krapfli.1");
    let want = man_page();
    if bless() {
        std::fs::write(&path, &want).unwrap();
    }
    let have = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        have == want,
        "docs/krapfli.1 is stale; regenerate it with KRAPFLI_BLESS=1 cargo test -p krapfli-cli docgen"
    );
}

#[test]
fn cli_reference_options_are_up_to_date() {
    let path = docs().join("CLI.md");
    let text = std::fs::read_to_string(&path).unwrap();
    let (head, rest) = text
        .split_once(BEGIN)
        .expect("CLI.md lacks the BEGIN marker");
    let (_, tail) = rest.split_once(END).expect("CLI.md lacks the END marker");
    let want = format!("{head}{BEGIN}{}{END}{tail}", markdown_options());
    if bless() {
        std::fs::write(&path, &want).unwrap();
    }
    assert!(
        text == want,
        "docs/CLI.md options are stale; regenerate them with KRAPFLI_BLESS=1 cargo test -p krapfli-cli docgen"
    );
}

#[test]
fn every_option_is_documented_everywhere() {
    let man = man_page();
    let md = markdown_options();
    for o in OPTIONS {
        assert!(man.contains(&roff(o.long)), "man page lacks {}", o.long);
        assert!(
            md.contains(&format!("`{}", names(o))),
            "CLI.md lacks {}",
            o.long
        );
    }
    for text in [&man, &md] {
        assert!(!text.contains('\u{2014}') && !text.contains('\u{2013}'));
    }
}

#[test]
fn roff_escapes() {
    assert_eq!(roff("a-b\\c"), "a\\-b\\ec");
    assert_eq!(roff(".x"), "\\&.x");
    assert_eq!(roff("'x"), "\\&'x");
}
