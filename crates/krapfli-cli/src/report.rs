//! Human-readable and machine-readable statistics.

use crate::json::Json;
use crate::pipeline::{CandidateReport, Status};
use crate::seeds::Role;
use std::fmt::Write as _;
use std::time::Duration;

/// Everything reported about a finished run.
pub struct RunSummary<'a> {
    /// Whether this was a recompression.
    pub recompress: bool,
    /// Bytes read from the input.
    pub input_bytes: usize,
    /// Bytes of uncompressed data.
    pub data_bytes: usize,
    /// Bytes written.
    pub output_bytes: usize,
    /// Effort level.
    pub effort: u32,
    /// Seed.
    pub seed: u64,
    /// Optimizer passes per candidate.
    pub iterations: u32,
    /// Worker threads used.
    pub threads: usize,
    /// Time limit, if any.
    pub time_limit: Option<Duration>,
    /// Whether the time limit stopped any work.
    pub time_limit_hit: bool,
    /// Total elapsed time.
    pub elapsed: Duration,
    /// Index of the winning candidate.
    pub winner: usize,
    /// Per-candidate reports.
    pub reports: &'a [CandidateReport],
}

impl RunSummary<'_> {
    fn winner_report(&self) -> Option<&CandidateReport> {
        self.reports.iter().find(|r| r.index == self.winner)
    }

    /// The baseline, the reference for "percent saved": the stream being
    /// recompressed, otherwise the stock `brotli -q 11 FILE` equivalent.
    fn baseline(&self) -> Option<&CandidateReport> {
        let with = |role| self.reports.iter().find(|r| r.role == role);
        with(Role::Original).or_else(|| with(Role::StockCli))
    }

    /// Size of the unmodified lgwin 22 library default stream, if it was produced.
    fn library_default_bytes(&self) -> Option<usize> {
        self.reports
            .iter()
            .find(|r| r.role == Role::LibraryDefault)
            .and_then(|r| r.seed_bytes)
    }

    /// The baselines the output is guaranteed not to exceed: those whose
    /// unmodified stream was produced, verified, and kept as a candidate.
    fn guarantees(&self) -> Json {
        let names = self
            .reports
            .iter()
            .filter(|r| r.seed_bytes.is_some())
            .filter_map(|r| match r.role {
                Role::Original => Some("input-stream"),
                Role::StockCli => Some("stock-cli-q11"),
                Role::LibraryDefault => Some("library-default-q11-lgwin22"),
                Role::Extra => None,
            })
            .map(|n| Json::Str(n.to_string()))
            .collect();
        Json::Arr(names)
    }

    fn baseline_bytes(&self) -> Option<usize> {
        self.baseline().and_then(|r| r.seed_bytes)
    }

    /// Percent saved versus the baseline, in hundredths of a percent.
    fn saved_hundredths(&self) -> Option<u64> {
        let baseline = u128::try_from(self.baseline_bytes()?).ok()?;
        let saved = baseline.saturating_sub(u128::try_from(self.output_bytes).ok()?);
        let scaled = saved
            .checked_mul(10_000)?
            .checked_div(baseline)
            .unwrap_or(0);
        u64::try_from(scaled).ok()
    }
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

fn uint(n: usize) -> Json {
    Json::Uint(u64::try_from(n).unwrap_or(u64::MAX))
}

fn opt_uint(n: Option<usize>) -> Json {
    n.map_or(Json::Null, uint)
}

fn status_text(status: &Status) -> (&'static str, Option<&str>) {
    match status {
        Status::Verified => ("verified", None),
        Status::SkippedTimeLimit => ("skipped-time-limit", None),
        Status::Skipped(why) => ("skipped", Some(*why)),
        Status::Failed(msg) => ("failed", Some(msg.as_str())),
    }
}

fn candidate_json(r: &CandidateReport) -> Json {
    let (status, detail) = status_text(&r.status);
    Json::Obj(Vec::from([
        ("index", uint(r.index)),
        ("label", Json::Str(r.label.clone())),
        ("status", Json::Str(status.to_string())),
        (
            "detail",
            detail.map_or(Json::Null, |d| Json::Str(d.to_string())),
        ),
        ("seed_bytes", opt_uint(r.seed_bytes)),
        ("derived", Json::Bool(r.derived)),
        ("duplicate_of", opt_uint(r.duplicate_of)),
        ("screened_bytes", opt_uint(r.screened_bytes)),
        ("finalist", Json::Bool(r.finalist)),
        ("best_bytes", opt_uint(r.best_bytes)),
        ("optimized", Json::Bool(r.optimized)),
        ("note", r.note.clone().map_or(Json::Null, Json::Str)),
        ("elapsed_ms", Json::Uint(millis(r.elapsed))),
    ]))
}

/// Renders the machine-readable statistics as one JSON document ending in a newline.
#[must_use]
pub fn stats_json(s: &RunSummary<'_>) -> String {
    let winner = s.winner_report().map_or(Json::Null, |r| {
        Json::Obj(Vec::from([
            ("index", uint(r.index)),
            ("label", Json::Str(r.label.clone())),
        ]))
    });
    let baseline_source = s
        .baseline()
        .map_or(Json::Null, |r| Json::Str(r.label.clone()));
    let doc = Json::Obj(Vec::from([
        ("tool", Json::Str("krapfli".to_string())),
        ("version", Json::Str(env!("CARGO_PKG_VERSION").to_string())),
        (
            "mode",
            Json::Str(
                if s.recompress {
                    "recompress"
                } else {
                    "compress"
                }
                .to_string(),
            ),
        ),
        ("input_bytes", uint(s.input_bytes)),
        ("uncompressed_bytes", uint(s.data_bytes)),
        ("baseline_bytes", opt_uint(s.baseline_bytes())),
        ("baseline_source", baseline_source),
        ("lgwin22_bytes", opt_uint(s.library_default_bytes())),
        ("guarantees", s.guarantees()),
        ("output_bytes", uint(s.output_bytes)),
        (
            "percent_saved_vs_baseline",
            s.saved_hundredths().map_or(Json::Null, Json::Hundredths),
        ),
        ("effort", Json::Uint(u64::from(s.effort))),
        ("seed", Json::Uint(s.seed)),
        ("iterations", Json::Uint(u64::from(s.iterations))),
        ("threads", uint(s.threads)),
        (
            "time_limit_ms",
            s.time_limit.map_or(Json::Null, |d| Json::Uint(millis(d))),
        ),
        ("time_limit_reached", Json::Bool(s.time_limit_hit)),
        ("elapsed_ms", Json::Uint(millis(s.elapsed))),
        ("winner", winner),
        (
            "candidates",
            Json::Arr(s.reports.iter().map(candidate_json).collect()),
        ),
    ]));
    let mut text = doc.render();
    text.push('\n');
    text
}

fn size_text(n: Option<usize>) -> String {
    n.map_or_else(|| "-".to_string(), |n| n.to_string())
}

/// Renders per-candidate statistics for `--verbose`.
#[must_use]
pub fn verbose_text(s: &RunSummary<'_>) -> String {
    let mut out = String::new();
    writeln!(
        out,
        "krapfli: {} bytes in, {} candidate(s), effort {}, seed {}, iterations {}, {} thread(s)",
        s.input_bytes,
        s.reports.len(),
        s.effort,
        s.seed,
        s.iterations,
        s.threads
    )
    .ok();
    for r in s.reports {
        let (status, detail) = status_text(&r.status);
        let mark = if r.index == s.winner { '*' } else { ' ' };
        write!(
            out,
            "{mark} [{}] {}: seed {} -> best {} bytes, {} ms, {status}",
            r.index,
            r.label,
            size_text(r.seed_bytes),
            size_text(r.best_bytes),
            millis(r.elapsed)
        )
        .ok();
        if r.derived {
            out.push_str(", derived from the stock seed");
        }
        if let Some(first) = r.duplicate_of {
            write!(out, ", same stream as [{first}]").ok();
        }
        if let Some(n) = r.screened_bytes {
            write!(out, ", screened {n}").ok();
        }
        if r.finalist {
            out.push_str(", full effort");
        }
        if r.optimized {
            out.push_str(" (optimizer improved)");
        }
        for text in detail.into_iter().chain(r.note.as_deref()) {
            write!(out, " [{text}]").ok();
        }
        out.push('\n');
    }
    let saved = s.saved_hundredths().map_or_else(
        || "n/a".to_string(),
        |h| format!("{}.{:02}%", h / 100, h % 100),
    );
    writeln!(
        out,
        "krapfli: wrote {} bytes (baseline {}, saved {saved}) in {} ms{}",
        s.output_bytes,
        size_text(s.baseline_bytes()),
        millis(s.elapsed),
        if s.time_limit_hit {
            ", time limit reached"
        } else {
            ""
        }
    )
    .ok();
    out
}
