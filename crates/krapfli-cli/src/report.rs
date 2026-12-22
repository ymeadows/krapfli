// SPDX-License-Identifier: MIT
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

    /// Size of the baseline stream (see `baseline`), if produced.
    #[must_use]
    pub fn baseline_bytes(&self) -> Option<usize> {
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

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
mod tests {
    use super::*;

    fn report(index: usize, role: Role, status: Status) -> CandidateReport {
        CandidateReport {
            index,
            label: format!("seed{index}"),
            role,
            seed_bytes: None,
            derived: false,
            duplicate_of: None,
            screened_bytes: None,
            finalist: false,
            best_bytes: None,
            optimized: false,
            elapsed: Duration::from_millis(7),
            status,
            note: None,
        }
    }

    fn summary(reports: &[CandidateReport], output_bytes: usize, hit: bool) -> RunSummary<'_> {
        RunSummary {
            recompress: false,
            input_bytes: 100,
            data_bytes: 100,
            output_bytes,
            effort: 3,
            seed: 9,
            iterations: 2,
            threads: 4,
            time_limit: None,
            time_limit_hit: hit,
            elapsed: Duration::from_millis(1500),
            winner: 0,
            reports,
        }
    }

    #[test]
    fn verbose_text_reports_every_candidate_detail() {
        let mut stock = report(0, Role::StockCli, Status::Verified);
        stock.seed_bytes = Some(200);
        stock.best_bytes = Some(150);
        stock.screened_bytes = Some(160);
        stock.finalist = true;
        stock.optimized = true;
        stock.note = Some("contained".to_string());
        let mut dup = report(1, Role::Extra, Status::Skipped("same as an earlier seed"));
        dup.derived = true;
        dup.duplicate_of = Some(0);
        let failed = report(2, Role::Extra, Status::Failed("bad stream".to_string()));
        let late = report(3, Role::Extra, Status::SkippedTimeLimit);
        let reports = [stock, dup, failed, late];
        let text = verbose_text(&summary(&reports, 150, true));
        let expected = "\
krapfli: 100 bytes in, 4 candidate(s), effort 3, seed 9, iterations 2, 4 thread(s)
* [0] seed0: seed 200 -> best 150 bytes, 7 ms, verified, screened 160, full effort (optimizer improved) [contained]
  [1] seed1: seed - -> best - bytes, 7 ms, skipped, derived from the stock seed, same stream as [0] [same as an earlier seed]
  [2] seed2: seed - -> best - bytes, 7 ms, failed [bad stream]
  [3] seed3: seed - -> best - bytes, 7 ms, skipped-time-limit
krapfli: wrote 150 bytes (baseline 200, saved 25.00%) in 1500 ms, time limit reached
";
        assert_eq!(text, expected);
    }

    #[test]
    fn verbose_text_without_a_baseline_says_so() {
        let reports = [report(0, Role::Extra, Status::Verified)];
        let text = verbose_text(&summary(&reports, 150, false));
        assert!(
            text.ends_with("krapfli: wrote 150 bytes (baseline -, saved n/a) in 1500 ms\n"),
            "{text}"
        );
    }

    #[test]
    fn stats_json_carries_status_detail_and_savings() {
        let mut stock = report(0, Role::StockCli, Status::Verified);
        stock.seed_bytes = Some(200);
        stock.best_bytes = Some(150);
        let mut lib = report(1, Role::LibraryDefault, Status::Verified);
        lib.seed_bytes = Some(210);
        let orig = report(2, Role::Extra, Status::Failed("oops".to_string()));
        let skipped = report(3, Role::Extra, Status::Skipped("why"));
        let reports = [stock, lib, orig, skipped];
        let json = stats_json(&summary(&reports, 150, false));
        assert!(json.ends_with("}\n"));
        for needle in [
            "\"mode\":\"compress\"",
            "\"baseline_bytes\":200",
            "\"baseline_source\":\"seed0\"",
            "\"lgwin22_bytes\":210",
            "\"guarantees\":[\"stock-cli-q11\",\"library-default-q11-lgwin22\"]",
            "\"output_bytes\":150",
            "\"percent_saved_vs_baseline\":25.00",
            "\"time_limit_ms\":null",
            "\"time_limit_reached\":false",
            "\"elapsed_ms\":1500",
            "\"winner\":{\"index\":0,\"label\":\"seed0\"}",
            "\"status\":\"failed\",\"detail\":\"oops\"",
            "\"status\":\"skipped\",\"detail\":\"why\"",
            "\"status\":\"verified\",\"detail\":null",
        ] {
            assert!(json.contains(needle), "missing {needle} in {json}");
        }
        let mut s = summary(&reports, 150, true);
        s.recompress = true;
        s.time_limit = Some(Duration::from_secs(2));
        s.winner = 99;
        let json = stats_json(&s);
        for needle in [
            "\"mode\":\"recompress\"",
            "\"time_limit_ms\":2000",
            "\"time_limit_reached\":true",
            "\"winner\":null",
        ] {
            assert!(json.contains(needle), "missing {needle} in {json}");
        }
    }

    #[test]
    fn savings_never_go_negative_or_divide_by_zero() {
        let mut stock = report(0, Role::StockCli, Status::Verified);
        stock.seed_bytes = Some(100);
        let reports = [stock];
        assert_eq!(summary(&reports, 120, false).saved_hundredths(), Some(0));
        assert_eq!(summary(&reports, 99, false).saved_hundredths(), Some(100));
        let mut empty = report(0, Role::StockCli, Status::Verified);
        empty.seed_bytes = Some(0);
        let reports = [empty];
        assert_eq!(summary(&reports, 0, false).saved_hundredths(), Some(0));
    }

    #[test]
    fn the_baseline_is_the_recompressed_stream_else_the_stock_one() {
        let sized = |index, role, bytes| {
            let mut r = report(index, role, Status::Verified);
            r.seed_bytes = Some(bytes);
            r
        };
        let mut reports = Vec::from([sized(0, Role::Extra, 999), sized(1, Role::StockCli, 200)]);
        assert_eq!(summary(&reports, 150, false).baseline_bytes(), Some(200));
        reports.push(sized(2, Role::Original, 300));
        assert_eq!(summary(&reports, 150, false).baseline_bytes(), Some(300));
    }
}
