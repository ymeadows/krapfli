// SPDX-License-Identifier: MIT
//! Human-readable output on standard error: per-file lines, the batch
//! summary, color, and the progress line. The wording here is for people and
//! may change between releases; scripts should use `--json`.

use super::Totals;
use super::job::{Outcome, Report, SkipReason};
use super::plan::Job;
use super::records::percent_hundredths;
use crate::args::{ColorChoice, Env};
use crate::pipeline::Stage;
use std::fmt::Write as _;
use std::io::Write;
use std::time::Duration;

const RED: &str = "31";
const GREEN: &str = "32";
const YELLOW: &str = "33";
const BOLD: &str = "1";

/// Whether to color standard error: `--color always` and `never` win;
/// `auto` colors only a terminal, with `NO_COLOR` unset or empty and `TERM`
/// not `dumb`.
#[must_use]
pub fn use_color(choice: ColorChoice, stderr_is_terminal: bool, env: Env<'_>) -> bool {
    match choice {
        ColorChoice::Always => true,
        ColorChoice::Never => false,
        ColorChoice::Auto => {
            stderr_is_terminal && env("NO_COLOR").is_none_or(|v| v.is_empty()) && !is_dumb(env)
        }
    }
}

/// Whether `TERM` is `dumb` (no cursor control).
#[must_use]
pub fn is_dumb(env: Env<'_>) -> bool {
    env("TERM").is_some_and(|t| t == "dumb")
}

/// Text styling for standard error.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    /// Whether to emit color escape sequences.
    pub color: bool,
}

impl Style {
    fn paint(self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    /// `krapfli: error: ` with `error` in bold red when coloring.
    #[must_use]
    pub fn error_prefix(self) -> String {
        format!(
            "krapfli: {}: ",
            self.paint(&format!("{BOLD};{RED}"), "error")
        )
    }
}

/// `1234567` as `1,234,567`.
#[must_use]
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    let len = digits.len();
    for (i, c) in digits.chars().enumerate() {
        let left = len.saturating_sub(i);
        if i > 0 && left.checked_rem(3) == Some(0) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `1 byte` or `1,024 bytes`.
fn byte_count(n: u64) -> String {
    format!("{} {}", grouped(n), if n == 1 { "byte" } else { "bytes" })
}

/// `12.3% smaller` or `2.0% larger`, from `from` to `to` bytes.
fn change(from: u64, to: u64) -> Option<String> {
    let h = percent_hundredths(from, to)?;
    // Round half away from zero to tenths.
    let tenths = h
        .saturating_add(5i64.saturating_mul(h.signum()))
        .checked_div(10)
        .unwrap_or(0);
    let word = if tenths < 0 { "larger" } else { "smaller" };
    let abs = tenths.unsigned_abs();
    Some(format!(
        "{}.{}% {word}",
        abs.checked_div(10).unwrap_or(0),
        abs.checked_rem(10).unwrap_or(0)
    ))
}

fn sizes(report: &Report) -> String {
    match (report.input_bytes, report.output_bytes) {
        (Some(i), Some(o)) => format!("{} -> {}", grouped(i), byte_count(o)),
        (Some(i), None) => byte_count(i),
        _ => String::new(),
    }
}

fn written_line(style: Style, job: &Job, report: &Report, recompress: bool) -> String {
    let mut notes = Vec::new();
    if let (Some(i), Some(o)) = (report.input_bytes, report.output_bytes)
        && let Some(text) = change(i, o)
    {
        notes.push(style.paint(GREEN, &text));
    }
    if !recompress
        && let (Some(b), Some(o)) = (report.baseline_bytes, report.output_bytes)
        && let Some(text) = change(b, o)
    {
        notes.push(format!("{text} than brotli -q 11"));
    }
    if report.time_limit_hit {
        notes.push("time limit reached".to_string());
    }
    let notes = if notes.is_empty() {
        String::new()
    } else {
        format!(" ({})", crate::checked::join(notes, "; "))
    };
    format!(
        "{} -> {}  {}{notes}\n",
        job.shown_input(),
        job.shown_output(),
        sizes(report)
    )
}

/// The line for a file that did not fail; `None` for a failure (see
/// [`error_line`]).
#[must_use]
pub fn file_line(style: Style, job: &Job, report: &Report, recompress: bool) -> Option<String> {
    let input = job.shown_input();
    Some(match &report.outcome {
        Outcome::Written => written_line(style, job, report, recompress),
        Outcome::Skipped(SkipReason::NotSmaller) => format!(
            "{input}: {}, the .br would not be smaller ({})\n",
            style.paint(YELLOW, "skipped"),
            sizes(report)
        ),
        Outcome::Skipped(SkipReason::OutputExists) => format!(
            "{input}: {}, {} already exists\n",
            style.paint(YELLOW, "skipped"),
            job.shown_output()
        ),
        Outcome::Skipped(SkipReason::BelowMinSize) => format!(
            "{input}: {}, smaller than --min-size ({})\n",
            style.paint(YELLOW, "skipped"),
            sizes(report)
        ),
        Outcome::Planned => {
            let size = report
                .input_bytes
                .map_or_else(String::new, |n| format!(" ({})", byte_count(n)));
            format!("would compress {input} -> {}{size}\n", job.shown_output())
        }
        Outcome::Failed(_) => return None,
    })
}

/// The error line for a failed file; in a batch it names the input first.
#[must_use]
pub fn error_line(style: Style, job: &Job, report: &Report, batch: bool) -> Option<String> {
    let Outcome::Failed(error) = &report.outcome else {
        return None;
    };
    let mut line = style.error_prefix();
    if batch {
        write!(line, "{}: ", job.shown_input()).ok();
    }
    writeln!(line, "{error}").ok();
    Some(line)
}

/// The closing line of a batch.
#[must_use]
pub fn summary_line(totals: &Totals, elapsed: Duration, dry_run: bool) -> String {
    let files = if totals.files == 1 { "file" } else { "files" };
    let mut parts = Vec::new();
    for (n, word) in [
        (totals.written, "written"),
        (totals.planned, "to compress"),
        (totals.skipped, "skipped"),
        (totals.failed, "failed"),
    ] {
        if n > 0 || (word == "failed" && !dry_run) {
            parts.push(format!("{n} {word}"));
        }
    }
    let mut line = format!(
        "krapfli: {} {files}: {}",
        totals.files,
        crate::checked::join(parts, ", ")
    );
    if totals.written > 0 {
        write!(
            line,
            "; {} -> {} bytes",
            grouped(totals.input_bytes),
            grouped(totals.output_bytes)
        )
        .ok();
        if let Some(text) = change(totals.input_bytes, totals.output_bytes) {
            write!(line, " ({text})").ok();
        }
    }
    writeln!(line, " in {:.1} s", elapsed.as_secs_f64()).ok();
    line
}

/// The progress line, redrawn in place on a terminal.
#[derive(Debug, Default)]
pub struct Progress {
    /// Whether to draw at all (standard error is a terminal, not `--quiet`,
    /// and `TERM` is not `dumb`).
    pub enabled: bool,
    ticks: usize,
    drawn: bool,
}

/// What the progress line shows.
pub struct ProgressView<'a> {
    /// Files finished.
    pub done: usize,
    /// Files in total.
    pub total: usize,
    /// The newest file started, if any.
    pub current: Option<&'a str>,
    /// Its stage.
    pub stage: Stage,
    /// Time since the run started.
    pub elapsed: Duration,
}

const SPINNER: [char; 4] = ['|', '/', '-', '\\'];
const MAX_NAME: usize = 48;

impl Progress {
    /// A progress line that draws only when `enabled`.
    #[must_use]
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }

    /// Redraws the progress line.
    pub fn draw(&mut self, out: &mut dyn Write, view: &ProgressView<'_>) {
        if !self.enabled {
            return;
        }
        self.ticks = self.ticks.wrapping_add(1);
        let spin = SPINNER
            .get(self.ticks.checked_rem(SPINNER.len()).unwrap_or(0))
            .copied()
            .unwrap_or('-');
        let mut text = format!("\r\x1b[2K{spin} [{}/{}] ", view.done, view.total);
        if let Some(name) = view.current {
            let shown: String = name.chars().take(MAX_NAME).collect();
            let more = if name.chars().count() > MAX_NAME {
                "..."
            } else {
                ""
            };
            write!(text, "{shown}{more}: {}, ", view.stage.label()).ok();
        }
        write!(text, "{:.1} s", view.elapsed.as_secs_f64()).ok();
        out.write_all(text.as_bytes()).ok();
        out.flush().ok();
        self.drawn = true;
    }

    /// Erases the progress line so ordinary output can follow.
    pub fn clear(&mut self, out: &mut dyn Write) {
        if self.drawn {
            out.write_all(b"\r\x1b[2K").ok();
            out.flush().ok();
            self.drawn = false;
        }
    }
}

#[cfg(test)]
mod tests;
