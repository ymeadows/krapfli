#![allow(
// SPDX-License-Identifier: MIT
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::*;
use crate::args::InputSpec;
use crate::batch::plan::Target;
use crate::error::{CliError, RunError};
use std::ffi::OsString;
use std::path::PathBuf;

fn job() -> Job {
    Job {
        input: InputSpec::Path("app.js".into()),
        target: Target::File(PathBuf::from("app.js.br")),
        walked: None,
    }
}

fn report(
    outcome: Outcome,
    input: Option<u64>,
    output: Option<u64>,
    baseline: Option<u64>,
) -> Report {
    Report {
        outcome,
        input_bytes: input,
        output_bytes: output,
        baseline_bytes: baseline,
        elapsed: Duration::from_millis(5),
        time_limit_hit: false,
        verbose: None,
        stdout_data: None,
        stats_stdout: None,
    }
}

const PLAIN: Style = Style { color: false };

#[test]
fn grouping() {
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(999), "999");
    assert_eq!(grouped(1000), "1,000");
    assert_eq!(grouped(184_220), "184,220");
    assert_eq!(grouped(1_234_567), "1,234,567");
}

#[test]
fn written_line_matches_the_documented_shape() {
    let r = report(Outcome::Written, Some(184_220), Some(41_873), Some(42_684));
    assert_eq!(
        file_line(PLAIN, &job(), &r, false).unwrap(),
        "app.js -> app.js.br  184,220 -> 41,873 bytes (77.3% smaller; 1.9% smaller than brotli -q 11)\n"
    );
    let r = report(Outcome::Written, Some(1), Some(5), Some(5));
    assert_eq!(
        file_line(PLAIN, &job(), &r, true).unwrap(),
        "app.js -> app.js.br  1 -> 5 bytes (400.0% larger)\n"
    );
}

#[test]
fn skipped_planned_and_failed_lines() {
    let r = report(
        Outcome::Skipped(SkipReason::NotSmaller),
        Some(10),
        Some(14),
        None,
    );
    assert!(
        file_line(PLAIN, &job(), &r, false)
            .unwrap()
            .contains("skipped, the .br would not be smaller")
    );
    let r = report(
        Outcome::Skipped(SkipReason::BelowMinSize),
        Some(10),
        None,
        None,
    );
    assert!(
        file_line(PLAIN, &job(), &r, false)
            .unwrap()
            .contains("smaller than --min-size (10 bytes)")
    );
    let r = report(
        Outcome::Skipped(SkipReason::OutputExists),
        Some(10),
        None,
        None,
    );
    assert_eq!(
        file_line(PLAIN, &job(), &r, false).unwrap(),
        "app.js: skipped, app.js.br already exists\n"
    );
    let r = report(Outcome::Planned, Some(2048), None, None);
    assert_eq!(
        file_line(PLAIN, &job(), &r, false).unwrap(),
        "would compress app.js -> app.js.br (2,048 bytes)\n"
    );
    let r = report(Outcome::Planned, Some(1), None, None);
    assert!(
        file_line(PLAIN, &job(), &r, false)
            .unwrap()
            .ends_with("(1 byte)\n")
    );
    let err = CliError::Run(RunError::OutputExists {
        path: "app.js.br".into(),
    });
    let r = report(Outcome::Failed(err), None, None, None);
    assert!(file_line(PLAIN, &job(), &r, false).is_none());
    assert_eq!(
        error_line(PLAIN, &job(), &r, true).unwrap(),
        "krapfli: error: app.js: output 'app.js.br' already exists; pass --force to replace it\n"
    );
    assert!(
        error_line(PLAIN, &job(), &r, false)
            .unwrap()
            .starts_with("krapfli: error: output")
    );
}

#[test]
fn summary_lines() {
    let t = Totals {
        files: 3,
        written: 2,
        skipped: 1,
        failed: 0,
        planned: 0,
        input_bytes: 2000,
        output_bytes: 500,
    };
    assert_eq!(
        summary_line(&t, Duration::from_millis(1250), false),
        "krapfli: 3 files: 2 written, 1 skipped, 0 failed; 2,000 -> 500 bytes (75.0% smaller) in 1.2 s\n"
    );
    let t = Totals {
        files: 1,
        planned: 1,
        ..Totals::default()
    };
    assert_eq!(
        summary_line(&t, Duration::ZERO, true),
        "krapfli: 1 file: 1 to compress in 0.0 s\n"
    );
}

#[test]
fn color_rules() {
    let none = |_: &str| None::<OsString>;
    let set = |name: &str| (name == "NO_COLOR").then(|| OsString::from("1"));
    let empty = |name: &str| (name == "NO_COLOR").then(OsString::new);
    let dumb = |name: &str| (name == "TERM").then(|| OsString::from("dumb"));
    assert!(use_color(ColorChoice::Auto, true, &none));
    assert!(!use_color(ColorChoice::Auto, false, &none));
    assert!(!use_color(ColorChoice::Auto, true, &set));
    assert!(use_color(ColorChoice::Auto, true, &empty));
    assert!(!use_color(ColorChoice::Auto, true, &dumb));
    assert!(use_color(ColorChoice::Always, false, &set));
    assert!(!use_color(ColorChoice::Never, true, &none));
    assert_eq!(
        Style { color: true }.error_prefix(),
        "krapfli: \x1b[1;31merror\x1b[0m: "
    );
}

#[test]
fn progress_draws_only_when_enabled_and_clears() {
    let view = ProgressView {
        done: 1,
        total: 3,
        current: Some("dist/app.js"),
        stage: Stage::Optimizing,
        elapsed: Duration::from_millis(2500),
    };
    let mut out = Vec::new();
    Progress::new(false).draw(&mut out, &view);
    assert_eq!(out.len(), 0);
    let mut p = Progress::new(true);
    p.draw(&mut out, &view);
    let text = String::from_utf8(out.clone()).unwrap();
    assert!(text.starts_with("\r\x1b[2K"));
    assert!(
        text.ends_with("[1/3] dist/app.js: optimizing, 2.5 s"),
        "{text:?}"
    );
    out.clear();
    p.clear(&mut out);
    assert_eq!(out, b"\r\x1b[2K");
    out.clear();
    p.clear(&mut out);
    assert_eq!(out.len(), 0);
}

#[test]
fn an_unchanged_size_is_not_called_larger() {
    assert_eq!(change(100, 100).unwrap(), "0.0% smaller");
}

#[test]
fn progress_shortens_only_names_longer_than_the_limit() {
    let drawn = |name: &str| {
        let view = ProgressView {
            done: 0,
            total: 1,
            current: Some(name),
            stage: Stage::Optimizing,
            elapsed: Duration::ZERO,
        };
        let mut out = Vec::new();
        Progress::new(true).draw(&mut out, &view);
        String::from_utf8(out).unwrap()
    };
    let exact = "n".repeat(MAX_NAME);
    assert!(drawn(&exact).contains(&format!("{exact}: optimizing")));
    for extra in [1, 12] {
        let long = "n".repeat(MAX_NAME + extra);
        assert!(drawn(&long).contains(&format!("{exact}...: optimizing")));
    }
}
