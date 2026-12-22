// SPDX-License-Identifier: MIT
//! Newline-delimited JSON records for `--json` (schema in `docs/CLI.md` and
//! `docs/krapfli-json.schema.json`).

use super::Totals;
use super::job::{Outcome, Report, SkipReason};
use super::plan::Job;
use crate::json::Json;
use std::time::Duration;

/// Version of the `--json` record format. Adding fields keeps the version;
/// removing or changing the meaning of a field bumps it.
pub const SCHEMA: u64 = 1;

fn millis(d: Duration) -> Json {
    Json::Uint(u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn opt(n: Option<u64>) -> Json {
    n.map_or(Json::Null, Json::Uint)
}

fn string(text: &str) -> Json {
    Json::Str(text.to_string())
}

/// `{"code": ..., "message": ...}`.
#[must_use]
pub fn error_object(code: &str, message: &str) -> Json {
    Json::Obj(Vec::from([
        ("code", string(code)),
        ("message", string(message)),
    ]))
}

/// Signed difference `from - to`.
fn saved(from: u64, to: u64) -> i64 {
    let diff = i128::from(from).saturating_sub(i128::from(to));
    i64::try_from(diff).unwrap_or(if diff < 0 { i64::MIN } else { i64::MAX })
}

/// `(from - to) / from` in signed hundredths of a percent.
#[must_use]
pub fn percent_hundredths(from: u64, to: u64) -> Option<i64> {
    if from == 0 {
        return None;
    }
    let diff = i128::from(from).checked_sub(i128::from(to))?;
    let scaled = diff.checked_mul(10_000)?;
    i64::try_from(scaled.checked_div(i128::from(from))?).ok()
}

fn percent(from: Option<u64>, to: Option<u64>) -> Json {
    match (from, to) {
        (Some(f), Some(t)) => percent_hundredths(f, t).map_or(Json::Null, Json::SignedHundredths),
        _ => Json::Null,
    }
}

/// The status word and skip reason of an outcome.
#[must_use]
pub const fn status_words(outcome: &Outcome) -> (&'static str, Option<&'static str>) {
    match outcome {
        Outcome::Written => ("written", None),
        Outcome::Skipped(SkipReason::NotSmaller) => ("skipped", Some("not_smaller")),
        Outcome::Skipped(SkipReason::BelowMinSize) => ("skipped", Some("below_min_size")),
        Outcome::Skipped(SkipReason::OutputExists) => ("skipped", Some("output_exists")),
        Outcome::Planned => ("planned", None),
        Outcome::Failed(_) => ("failed", None),
    }
}

/// One `"type": "file"` record.
#[must_use]
pub fn file_record(job: &Job, report: &Report, effort: u32) -> String {
    let (status, reason) = status_words(&report.outcome);
    let error = match &report.outcome {
        Outcome::Failed(e) => error_object(e.code(), &e.to_string()),
        _ => Json::Null,
    };
    let saved_bytes = match (report.input_bytes, report.output_bytes) {
        (Some(i), Some(o)) => Json::Int(saved(i, o)),
        _ => Json::Null,
    };
    let mut fields = Vec::from([
        ("schema", Json::Uint(SCHEMA)),
        ("type", string("file")),
        ("input", string(&job.json_input())),
        ("output", string(&job.json_output())),
        ("status", string(status)),
        ("skip_reason", reason.map_or(Json::Null, string)),
        ("input_bytes", opt(report.input_bytes)),
        ("output_bytes", opt(report.output_bytes)),
        ("baseline_bytes", opt(report.baseline_bytes)),
        ("saved_bytes", saved_bytes),
        (
            "percent_saved",
            percent(report.input_bytes, report.output_bytes),
        ),
        (
            "percent_saved_vs_baseline",
            percent(report.baseline_bytes, report.output_bytes),
        ),
        ("effort", Json::Uint(u64::from(effort))),
        ("elapsed_ms", millis(report.elapsed)),
        ("time_limit_reached", Json::Bool(report.time_limit_hit)),
        ("error", error),
    ]);
    if let Some(raw) = job.json_input_b64() {
        fields.push(("input_path_b64", Json::Str(raw)));
    }
    if let Some(raw) = job.json_output_b64() {
        fields.push(("output_path_b64", Json::Str(raw)));
    }
    line(&Json::Obj(fields))
}

/// The final `"type": "summary"` record.
#[must_use]
pub fn summary_record(totals: &Totals, elapsed: Duration, exit_code: u8) -> String {
    let doc = Json::Obj(Vec::from([
        ("schema", Json::Uint(SCHEMA)),
        ("type", string("summary")),
        ("files", Json::Uint(totals.files)),
        ("written", Json::Uint(totals.written)),
        ("skipped", Json::Uint(totals.skipped)),
        ("failed", Json::Uint(totals.failed)),
        ("planned", Json::Uint(totals.planned)),
        ("input_bytes", Json::Uint(totals.input_bytes)),
        ("output_bytes", Json::Uint(totals.output_bytes)),
        ("elapsed_ms", millis(elapsed)),
        ("exit_code", Json::Uint(u64::from(exit_code))),
    ]));
    line(&doc)
}

/// A `"type": "error"` record for a failure that ends the whole run.
#[must_use]
pub fn error_record(code: &str, message: &str, exit_code: u8) -> String {
    let doc = Json::Obj(Vec::from([
        ("schema", Json::Uint(SCHEMA)),
        ("type", string("error")),
        ("error", error_object(code, message)),
        ("exit_code", Json::Uint(u64::from(exit_code))),
    ]));
    line(&doc)
}

fn line(doc: &Json) -> String {
    let mut text = doc.render();
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn names_that_are_not_utf8_get_their_bytes_in_base64() {
        use crate::args::InputSpec;
        use crate::batch::job::Outcome;
        use crate::batch::plan::Target;
        use std::os::unix::ffi::OsStrExt;
        let raw = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
        let mut job = Job {
            input: InputSpec::Path(raw.to_os_string()),
            target: Target::File(std::path::PathBuf::from(raw).with_extension("txt.br")),
            walked: None,
        };
        let report = Report {
            outcome: Outcome::Planned,
            input_bytes: None,
            output_bytes: None,
            baseline_bytes: None,
            elapsed: Duration::ZERO,
            time_limit_hit: false,
            verbose: None,
            stdout_data: None,
            stats_stdout: None,
        };
        let text = file_record(&job, &report, 1);
        assert!(text.contains("\"input\":\"caf\u{fffd}.txt\""), "{text}");
        assert!(
            text.contains("\"input_path_b64\":\"Y2Fm6S50eHQ=\""),
            "{text}"
        );
        assert!(
            text.contains("\"output_path_b64\":\"Y2Fm6S50eHQuYnI=\""),
            "{text}"
        );
        job.input = InputSpec::Path("plain.txt".into());
        job.target = Target::Stdout;
        let text = file_record(&job, &report, 1);
        assert!(!text.contains("_b64"), "{text}");
    }

    #[test]
    fn percentages_are_signed_and_safe() {
        assert_eq!(percent_hundredths(200, 150), Some(2500));
        assert_eq!(percent_hundredths(100, 102), Some(-200));
        assert_eq!(percent_hundredths(0, 5), None);
        assert_eq!(percent_hundredths(u64::MAX, 0), Some(10_000));
    }

    #[test]
    fn error_record_shape() {
        let text = error_record("unknown_option", "bad \"x\"", 2);
        assert_eq!(
            text,
            "{\"schema\":1,\"type\":\"error\",\"error\":{\"code\":\"unknown_option\",\"message\":\"bad \\\"x\\\"\"},\"exit_code\":2}\n"
        );
    }

    #[test]
    fn a_file_record_gives_the_savings_when_both_sizes_are_known() {
        use crate::args::InputSpec;
        use crate::batch::job::Outcome;
        use crate::batch::plan::Target;
        let job = Job {
            input: InputSpec::Path("a".into()),
            target: Target::Stdout,
            walked: None,
        };
        let record = |input_bytes, output_bytes, baseline_bytes| {
            let report = Report {
                outcome: Outcome::Written,
                input_bytes,
                output_bytes,
                baseline_bytes,
                elapsed: Duration::ZERO,
                time_limit_hit: false,
                verbose: None,
                stdout_data: None,
                stats_stdout: None,
            };
            file_record(&job, &report, 1)
        };
        let text = record(Some(200), Some(150), Some(160));
        for needle in [
            "\"saved_bytes\":50,",
            "\"percent_saved\":25.00,",
            "\"percent_saved_vs_baseline\":6.25,",
        ] {
            assert!(text.contains(needle), "{needle}: {text}");
        }
        let text = record(Some(150), Some(200), None);
        assert!(text.contains("\"saved_bytes\":-50,"), "{text}");
        assert!(
            text.contains("\"percent_saved_vs_baseline\":null,"),
            "{text}"
        );
        let text = record(Some(200), None, None);
        assert!(text.contains("\"saved_bytes\":null,"), "{text}");
        assert!(text.contains("\"percent_saved\":null,"), "{text}");
    }

    #[test]
    fn differences_saturate_toward_their_sign() {
        assert_eq!(saved(u64::MAX, 0), i64::MAX);
        assert_eq!(saved(0, u64::MAX), i64::MIN);
        assert_eq!(saved(7, 7), 0);
    }
}
