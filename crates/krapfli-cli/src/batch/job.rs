//! Compressing one file: read, build candidates, verify, write.

use super::plan::{Job, Target};
use crate::args::{InputSpec, Options, StatsTarget};
use crate::error::{CliError, RunError};
use crate::fsio::{self, Dest, FileId, InputData, InputSet, Kind, OutputGuard};
use crate::pipeline::{self, PipelineConfig, PipelineResult, Stage};
use crate::report::{self, RunSummary};
use crate::seeds;
use krapfli::{Limits, parse_with_output};
use krapfli_opt::Effort;
use std::path::Path;
use std::sync::atomic::AtomicU8;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Estimated working-set bytes per input byte for each worker thread.
const WORKING_SET_FACTOR: u64 = 64;

/// Resource budgets of one job, derived from `--memory-limit` and `--jobs`.
#[derive(Debug, Clone)]
pub struct Budget {
    memory_limit: Option<u64>,
    /// Largest input file read.
    pub read_cap: usize,
    /// Largest decoded size accepted.
    output_cap: usize,
    /// Memory budget for decoding.
    max_memory_bytes: usize,
}

impl Budget {
    /// The budget of one job given the whole `--memory-limit`.
    #[must_use]
    pub fn new(memory_limit: Option<u64>) -> Self {
        let default_cap = Limits::DEFAULT_MAX_OUTPUT;
        let cap = |bytes: Option<u64>| {
            bytes.map_or(default_cap, |b| {
                usize::try_from(b).unwrap_or(usize::MAX).min(default_cap)
            })
        };
        Self {
            memory_limit,
            read_cap: cap(memory_limit),
            output_cap: cap(memory_limit.map(|m| m.checked_div(WORKING_SET_FACTOR).unwrap_or(0))),
            max_memory_bytes: memory_limit.map_or(Limits::DEFAULT_MAX_MEMORY, |m| {
                usize::try_from(m).unwrap_or(usize::MAX)
            }),
        }
    }

    /// Memory budget of one optimizer run: an equal share of the limit per
    /// worker thread.
    #[must_use]
    pub fn optimizer_memory(&self, threads: usize) -> Option<usize> {
        let share = self
            .memory_limit?
            .checked_div(u64::try_from(threads.max(1)).ok()?)?;
        Some(usize::try_from(share).unwrap_or(usize::MAX))
    }

    /// Estimated working set for one worker.
    fn per_worker(data_len: usize) -> u64 {
        u64::try_from(data_len)
            .unwrap_or(u64::MAX)
            .saturating_mul(WORKING_SET_FACTOR)
            .max(1)
    }

    /// Thread count that fits the budget, refusing inputs that do not fit at all.
    ///
    /// # Errors
    ///
    /// Returns [`RunError::MemoryLimit`] when even one thread does not fit.
    pub fn threads(&self, wanted: usize, data_len: usize) -> Result<usize, RunError> {
        let Some(limit) = self.memory_limit else {
            return Ok(wanted);
        };
        let needed = Self::per_worker(data_len);
        let fit = limit.checked_div(needed).unwrap_or(0);
        if fit == 0 {
            return Err(RunError::MemoryLimit { needed, limit });
        }
        Ok(wanted.min(usize::try_from(fit).unwrap_or(usize::MAX)))
    }
}

/// Everything the jobs of one run share.
#[derive(Debug)]
pub struct Shared {
    /// The parsed options.
    pub opts: Options,
    /// Threads each job may use.
    pub threads: usize,
    /// Each job's resource budget.
    pub budget: Budget,
    /// Identity of the file standard input is redirected from, if any.
    pub stdin_id: Option<FileId>,
    /// Identities of every input of the run (no output may replace one).
    pub inputs: Arc<InputSet>,
    /// Standard input, read up front by the main thread (taken by its job).
    pub stdin_data: Mutex<Option<Result<Vec<u8>, RunError>>>,
}

/// Why a file was skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// The compressed stream would not be smaller than the input (`--if-smaller`).
    NotSmaller,
    /// The input is smaller than `--min-size`.
    BelowMinSize,
    /// The output file already exists (`--skip-existing`).
    OutputExists,
}

/// What happened to one file.
#[derive(Debug)]
pub enum Outcome {
    /// The output was written.
    Written,
    /// Nothing was written, on purpose.
    Skipped(SkipReason),
    /// `--dry-run`: the file would be compressed.
    Planned,
    /// The file failed.
    Failed(CliError),
}

/// The result of one job.
#[derive(Debug)]
pub struct Report {
    /// What happened.
    pub outcome: Outcome,
    /// Input size, if known.
    pub input_bytes: Option<u64>,
    /// Size of the best verified stream, if one was produced.
    pub output_bytes: Option<u64>,
    /// Size of the stock `brotli -q 11` stream (or the input stream for `--recompress`).
    pub baseline_bytes: Option<u64>,
    /// Wall-clock time spent on this file.
    pub elapsed: Duration,
    /// Whether `--time-limit` stopped any work.
    pub time_limit_hit: bool,
    /// The `--verbose` text.
    pub verbose: Option<String>,
    /// Compressed data for standard output.
    pub stdout_data: Option<Vec<u8>>,
    /// `--stats-json -` text for standard output.
    pub stats_stdout: Option<String>,
}

fn size(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// Runs one job; never panics on bad input, and reports every failure.
#[must_use]
pub fn run(shared: &Shared, job: &Job, stage: &AtomicU8) -> Report {
    let started = Instant::now();
    let mut report = Report {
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
    report.outcome =
        attempt(shared, job, stage, started, &mut report).unwrap_or_else(Outcome::Failed);
    report.elapsed = started.elapsed();
    report
}

fn guard_with(mut guard: OutputGuard, force: bool) -> OutputGuard {
    guard.force = force;
    guard
}

/// Where the main output goes: next to a walked input, in the directory the
/// input was opened in; otherwise at its path, whose directory is opened now.
fn main_dest(job: &Job, input: &InputData) -> Result<Option<Dest>, RunError> {
    let Target::File(path) = &job.target else {
        return Ok(None);
    };
    if let (Some(walked), Some(dir)) = (&job.walked, &input.dir) {
        let mut name = walked.name().to_os_string();
        name.push(".br");
        return Ok(Some(Dest::in_dir(Arc::clone(dir), name, path)));
    }
    Dest::at_path(path).map(Some)
}

/// Where `--stats-json PATH` goes.
fn stats_dest(opts: &Options) -> Result<Option<Dest>, RunError> {
    match &opts.stats_json {
        Some(StatsTarget::Path(p)) => Dest::at_path(Path::new(p)).map(Some),
        _ => Ok(None),
    }
}

/// Checks done before reading the input: `--min-size` and `--dry-run`.
fn precheck(shared: &Shared, job: &Job, report: &mut Report) -> Result<Option<Outcome>, CliError> {
    let opts = &shared.opts;
    let InputSpec::Path(path) = &job.input else {
        return Ok(opts.dry_run.then_some(Outcome::Planned));
    };
    if opts.min_size.is_none() && !opts.dry_run && !opts.skip_existing {
        return Ok(None);
    }
    let inspected = fsio::inspect_input(path, job.walked.as_deref())?;
    report.input_bytes = Some(inspected.len);
    if opts.min_size.is_some_and(|min| inspected.len < min) {
        return Ok(Some(Outcome::Skipped(SkipReason::BelowMinSize)));
    }
    let guard = OutputGuard::new(&inspected.data, Arc::clone(&shared.inputs), opts.force);
    let dest = main_dest(job, &inspected.data)?;
    if keep_existing(opts, dest.as_ref(), &guard)? {
        return Ok(Some(Outcome::Skipped(SkipReason::OutputExists)));
    }
    if !opts.dry_run {
        return Ok(None);
    }
    for dest in [dest, stats_dest(opts)?].iter().flatten() {
        fsio::check_output(dest, &guard)?;
    }
    Ok(Some(Outcome::Planned))
}

/// `--skip-existing`: whether the output file already exists and is kept.
/// The checks of `--force` still apply, so an output that is an input, a
/// symbolic link, or not a regular file is an error, never a skip.
fn keep_existing(
    opts: &Options,
    dest: Option<&Dest>,
    guard: &OutputGuard,
) -> Result<bool, RunError> {
    let Some(dest) = dest else {
        return Ok(false);
    };
    if !opts.skip_existing {
        return Ok(false);
    }
    let Ok(Some(kind)) = fsio::existing_kind(dest) else {
        // Missing (or not inspectable): compress, and let the usual checks report problems.
        return Ok(false);
    };
    fsio::check_output(dest, &guard_with(guard.clone(), true))?;
    Ok(kind == Kind::File)
}

fn read(shared: &Shared, job: &Job) -> Result<InputData, RunError> {
    if job.input != InputSpec::Stdin {
        return fsio::read_input(
            &job.input,
            job.walked.as_deref(),
            shared.budget.read_cap,
            &mut std::io::empty(),
        );
    }
    let taken = shared
        .stdin_data
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let bytes = taken.unwrap_or(Err(RunError::Worker("standard input was already used")))?;
    Ok(InputData::from_stdin(bytes, shared.stdin_id))
}

fn attempt(
    shared: &Shared,
    job: &Job,
    stage: &AtomicU8,
    started: Instant,
    report: &mut Report,
) -> Result<Outcome, CliError> {
    let opts = &shared.opts;
    if let Some(outcome) = precheck(shared, job, report)? {
        return Ok(outcome);
    }
    Stage::Reading.publish(Some(stage));
    let input = read(shared, job)?;
    let input_len = input.bytes.len();
    report.input_bytes = Some(size(input_len));
    let guard = OutputGuard::new(&input, Arc::clone(&shared.inputs), opts.force);
    let dest = main_dest(job, &input)?;
    if keep_existing(opts, dest.as_ref(), &guard)? {
        return Ok(Outcome::Skipped(SkipReason::OutputExists));
    }
    let stats = stats_dest(opts)?;
    for dest in [&dest, &stats].into_iter().flatten() {
        fsio::check_output(dest, &guard)?;
    }
    let loaded = load(opts, input, &shared.budget)?;
    let threads = shared.budget.threads(shared.threads, loaded.data.len())?;
    let result = compress(shared, &loaded, threads, started, stage)?;
    let summary = RunSummary {
        recompress: opts.recompress,
        input_bytes: input_len,
        data_bytes: loaded.data.len(),
        output_bytes: result.best.len(),
        effort: opts.effort,
        seed: opts.seed,
        iterations: iterations(opts),
        threads,
        time_limit: opts.time_limit,
        time_limit_hit: result.time_limit_hit,
        elapsed: started.elapsed(),
        winner: result.winner,
        reports: &result.reports,
    };
    report.output_bytes = Some(size(result.best.len()));
    report.baseline_bytes = summary.baseline_bytes().map(size);
    report.time_limit_hit = result.time_limit_hit;
    if opts.if_smaller && result.best.len() >= input_len {
        return Ok(Outcome::Skipped(SkipReason::NotSmaller));
    }
    Stage::Writing.publish(Some(stage));
    let place = Place {
        guard: &guard,
        dest: dest.as_ref(),
        stats: stats.as_ref(),
        summary: &summary,
    };
    finish(opts, &place, result.best, report)?;
    Ok(Outcome::Written)
}

/// Where and how a finished job writes.
struct Place<'a> {
    guard: &'a OutputGuard,
    /// The output file; `None` for standard output.
    dest: Option<&'a Dest>,
    stats: Option<&'a Dest>,
    summary: &'a RunSummary<'a>,
}

/// Writes the output and the statistics.
fn finish(
    opts: &Options,
    place: &Place<'_>,
    best: Vec<u8>,
    report: &mut Report,
) -> Result<(), CliError> {
    let Place {
        guard,
        dest,
        stats,
        summary,
    } = *place;
    match dest {
        None => report.stdout_data = Some(best),
        Some(dest) => fsio::write_atomic(dest, &best, guard)?,
    }
    if opts.verbose {
        report.verbose = Some(report::verbose_text(summary));
    }
    let text = || report::stats_json(summary);
    match (&opts.stats_json, stats) {
        (Some(StatsTarget::Stdout), _) => report.stats_stdout = Some(text()),
        (_, Some(path)) => fsio::write_atomic(path, text().as_bytes(), guard)?,
        _ => {}
    }
    Ok(())
}

/// The data to compress and the stream it came from, if any.
struct Loaded {
    data: Vec<u8>,
    original: Option<Vec<u8>>,
    window: Option<u8>,
}

fn load(opts: &Options, input: InputData, budget: &Budget) -> Result<Loaded, RunError> {
    if !opts.recompress {
        return Ok(Loaded {
            data: input.bytes,
            original: None,
            window: None,
        });
    }
    let limits = Limits {
        max_output_bytes: budget.output_cap,
        max_memory_bytes: budget.max_memory_bytes,
    };
    let (stream, data) =
        parse_with_output(&input.bytes, &limits).map_err(RunError::InvalidStream)?;
    Ok(Loaded {
        data,
        original: Some(input.bytes),
        window: Some(stream.window_bits),
    })
}

/// Optimizer passes per candidate: `--iterations`, or a default from the effort.
#[must_use]
pub fn iterations(opts: &Options) -> u32 {
    opts.iterations.unwrap_or(match opts.effort {
        0..=99 => 1,
        100..=999 => 2,
        _ => 4,
    })
}

fn compress(
    shared: &Shared,
    loaded: &Loaded,
    threads: usize,
    started: Instant,
    stage: &AtomicU8,
) -> Result<PipelineResult, RunError> {
    let opts = &shared.opts;
    let cap = opts.lgwin.unwrap_or(seeds::MAX_LGWIN);
    let seeds = seeds::plan(loaded.data.len(), opts.effort, cap, loaded.window);
    let cfg = PipelineConfig {
        data: &loaded.data,
        original: loaded.original.as_deref(),
        seeds: &seeds,
        effort: Effort {
            level: opts.effort,
            seed: opts.seed,
        },
        iterations: iterations(opts),
        threads,
        deadline: opts.time_limit.and_then(|d| started.checked_add(d)),
        cancel: None,
        max_memory_bytes: shared.budget.max_memory_bytes,
        optimizer_memory: shared.budget.optimizer_memory(threads),
        stage: Some(stage),
    };
    pipeline::run(&cfg)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod swap_tests;
