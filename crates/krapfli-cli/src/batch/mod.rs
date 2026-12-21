// SPDX-License-Identifier: MIT
//! Running a compression: one file or many, in parallel, with per-file
//! results reported in input order.
//!
//! Worker threads take jobs from a shared list and send their reports to the
//! calling thread, which alone writes to standard output and standard error.
//! Results are emitted in input order, so output (including `--json`) does
//! not depend on `--jobs` or on timing. A failed file does not stop the
//! others; the exit code is 1 if any file failed.

pub mod console;
pub mod job;
pub mod memory;
pub mod plan;
pub mod records;

use crate::Io;
use crate::args::{InputSpec, Options, StatsTarget};
use crate::error::{CliError, EXIT_RUNTIME, RunError, UsageError};
use crate::fsio;
use crate::pipeline::Stage;
use console::{Progress, ProgressView, Style};
use job::{Budget, Outcome, Report, Shared};
use plan::{Job, Planned};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the progress line is redrawn.
const TICK: Duration = Duration::from_millis(100);
/// Upper bound on the default per-file thread count.
const DEFAULT_MAX_THREADS: usize = 8;

/// Counts for the summary.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Totals {
    /// Files reported.
    pub files: u64,
    /// Files written.
    pub written: u64,
    /// Files skipped on purpose.
    pub skipped: u64,
    /// Files that failed.
    pub failed: u64,
    /// Files a dry run would compress.
    pub planned: u64,
    /// Input bytes of the written files.
    pub input_bytes: u64,
    /// Output bytes of the written files.
    pub output_bytes: u64,
}

impl Totals {
    fn add(&mut self, report: &Report) {
        let bump = |n: &mut u64| *n = n.saturating_add(1);
        bump(&mut self.files);
        match report.outcome {
            Outcome::Written => {
                bump(&mut self.written);
                self.input_bytes = self
                    .input_bytes
                    .saturating_add(report.input_bytes.unwrap_or(0));
                self.output_bytes = self
                    .output_bytes
                    .saturating_add(report.output_bytes.unwrap_or(0));
            }
            Outcome::Skipped(_) => bump(&mut self.skipped),
            Outcome::Planned => bump(&mut self.planned),
            Outcome::Failed(_) => bump(&mut self.failed),
        }
    }
}

/// Available cores, at least 1.
fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
}

/// Files compressed at once and threads per file. By default the product
/// fits the cores; an explicit `--jobs` or `--threads` is honored as given.
#[must_use]
pub fn parallelism(
    jobs: Option<usize>,
    threads: Option<usize>,
    files: usize,
    cores: usize,
) -> (usize, usize) {
    let cores = cores.max(1);
    let jobs = jobs
        .unwrap_or_else(|| threads.map_or(cores, |t| cores.checked_div(t).unwrap_or(1)))
        .clamp(1, files.max(1));
    let threads = threads.unwrap_or_else(|| {
        cores
            .checked_div(jobs)
            .unwrap_or(1)
            .clamp(1, DEFAULT_MAX_THREADS)
    });
    (jobs, threads)
}

/// A finished job waiting to be emitted in order.
type Slot = Option<(Job, Report)>;

/// Messages from workers; the number is the position in [`Queue::jobs`].
enum Event {
    Started(usize),
    Done(usize, Report),
}

/// The jobs (with their position in the plan) and their progress cells,
/// shared with the workers.
struct Queue {
    jobs: Vec<(usize, Job)>,
    next: AtomicUsize,
    stages: Vec<AtomicU8>,
    workers: usize,
}

fn worker(shared: &Shared, queue: &Queue, tx: &Sender<Event>) {
    loop {
        let i = queue.next.fetch_add(1, Ordering::Relaxed);
        let (Some((_, job)), Some(cell)) = (queue.jobs.get(i), queue.stages.get(i)) else {
            return;
        };
        if tx.send(Event::Started(i)).is_err() {
            return;
        }
        let report = job::run(shared, job, cell);
        if tx.send(Event::Done(i, report)).is_err() {
            return;
        }
    }
}

/// Starts the workers; with none started, runs the jobs on this thread.
fn start_workers(shared: &Arc<Shared>, queue: &Arc<Queue>) -> Receiver<Event> {
    let (tx, rx) = mpsc::channel();
    let mut started = 0usize;
    for n in 0..queue.workers {
        let (s, q, t) = (Arc::clone(shared), Arc::clone(queue), tx.clone());
        let spawned = std::thread::Builder::new()
            .name(format!("krapfli-job-{n}"))
            .spawn(move || worker(&s, &q, &t));
        if spawned.is_ok() {
            started = started.saturating_add(1);
        }
    }
    if caller_runs_jobs(started) {
        worker(shared, queue, &tx);
    }
    rx
}

/// Whether the calling thread runs jobs too, given how many workers
/// started: only when none did. Jobs therefore run on at least one thread
/// and never on more threads than the workers that `--memory-limit` was
/// divided among, so each job stays within its share.
fn caller_runs_jobs(started: usize) -> bool {
    started == 0
}

/// Per-run state of the calling thread.
struct Emitter<'a, 'io> {
    io: &'a mut Io<'io>,
    opts: &'a Options,
    style: Style,
    progress: Progress,
    totals: Totals,
    failed: bool,
}

impl Emitter<'_, '_> {
    fn emit(&mut self, job: &Job, mut report: Report) {
        self.progress.clear(self.io.stderr);
        if let Some(text) = report.verbose.take() {
            crate::say(self.io.stderr, &text);
        }
        for data in [
            report.stdout_data.take(),
            report.stats_stdout.take().map(String::into_bytes),
        ]
        .into_iter()
        .flatten()
        {
            if let Err(e) = fsio::write_stream(self.io.stdout, &data) {
                report.outcome = Outcome::Failed(e.into());
            }
        }
        let batch = self.opts.is_batch();
        if let Some(line) = console::error_line(self.style, job, &report, batch) {
            crate::say(self.io.stderr, &line);
            self.failed = true;
        } else if !self.opts.quiet
            && let Some(line) = console::file_line(self.style, job, &report, self.opts.recompress)
        {
            crate::say(self.io.stderr, &line);
        }
        if self.opts.json {
            let line = records::file_record(job, &report, self.opts.effort);
            crate::say(self.io.stdout, &line);
        }
        self.totals.add(&report);
    }
}

/// Reads standard input up front when a job needs it.
fn preload_stdin(
    opts: &Options,
    budget: &Budget,
    io: &mut Io<'_>,
) -> Option<Result<Vec<u8>, RunError>> {
    let needs = !opts.dry_run && opts.inputs.first() == Some(&InputSpec::Stdin);
    needs.then(|| fsio::read_limited(io.stdin, budget.read_cap, None))
}

/// Splits the plan into the jobs to run and the slots already decided.
fn split(planned: Vec<Planned>) -> (Vec<(usize, Job)>, Vec<Slot>) {
    let mut jobs = Vec::new();
    let mut slots = Vec::new();
    for (index, item) in planned.into_iter().enumerate() {
        match item {
            Planned::Job(job) => {
                jobs.push((index, job));
                slots.push(None);
            }
            Planned::Failed(job, error) => slots.push(Some((job, failed_report(error.into())))),
        }
    }
    (jobs, slots)
}

fn failed_report(error: CliError) -> Report {
    Report {
        outcome: Outcome::Failed(error),
        input_bytes: None,
        output_bytes: None,
        baseline_bytes: None,
        elapsed: Duration::ZERO,
        time_limit_hit: false,
        verbose: None,
        stdout_data: None,
        stats_stdout: None,
    }
}

/// Whether anything at all is written to standard output.
fn uses_stdout(opts: &Options) -> bool {
    opts.writes_to_stdout() || opts.json || opts.stats_json == Some(StatsTarget::Stdout)
}

/// Refuses a run whose standard output is redirected to one of its input
/// files (`krapfli -c a >> a`), as `cat` does, before any work starts.
fn stdout_guard(
    opts: &Options,
    io: &Io<'_>,
    planned: &[Planned],
    inputs: &fsio::InputSet,
) -> Result<(), RunError> {
    let Some(out) = io.stdout_id.filter(|id| inputs.contains(*id)) else {
        return Ok(());
    };
    if !uses_stdout(opts) {
        return Ok(());
    }
    let input = planned
        .iter()
        .filter_map(|p| match p {
            Planned::Job(job) => Some(job),
            Planned::Failed(..) => None,
        })
        .find(|job| plan::job_id(job, io.stdin_id) == Some(out))
        .map_or_else(|| "(standard input)".to_string(), Job::shown_input);
    Err(RunError::StdoutIsInput { input })
}

/// Runs a compression and returns the exit code.
///
/// # Errors
///
/// Returns a usage error that must be reported before any work starts.
pub fn execute(opts: &Options, io: &mut Io<'_>, style: Style) -> Result<u8, CliError> {
    let started = Instant::now();
    if opts.writes_to_stdout() && io.stdout_is_terminal && !opts.dry_run {
        return Err(UsageError::TerminalOutput.into());
    }
    let planned = plan::plan(opts);
    let inputs = plan::input_set(&planned, io.stdin_id);
    stdout_guard(opts, io, &planned, &inputs)?;
    let (jobs, slots) = split(planned);
    let (workers, threads) = parallelism(opts.jobs, opts.threads, jobs.len(), cores());
    let per_job = opts.memory_limit.map(|m| {
        m.checked_div(u64::try_from(workers).unwrap_or(1))
            .unwrap_or(m)
            .max(1)
    });
    let budget = Budget::new(per_job);
    let stdin_data = preload_stdin(opts, &budget, io);
    let stages = jobs.iter().map(|_| AtomicU8::new(0)).collect();
    let queue = Arc::new(Queue {
        jobs,
        next: AtomicUsize::new(0),
        stages,
        workers,
    });
    let shared = Arc::new(Shared {
        opts: opts.clone(),
        threads,
        budget,
        stdin_id: io.stdin_id,
        inputs: Arc::new(inputs),
        stdin_data: Mutex::new(stdin_data),
    });
    let progress = Progress::new(io.stderr_is_terminal && !opts.quiet && !console::is_dumb(io.env));
    let mut out = Emitter {
        io,
        opts,
        style,
        progress,
        totals: Totals::default(),
        failed: false,
    };
    drive(&mut out, &shared, &queue, slots, started);
    Ok(finish(&mut out, started))
}

/// Collects reports and emits them in input order, redrawing the progress line.
fn drive(
    out: &mut Emitter<'_, '_>,
    shared: &Arc<Shared>,
    queue: &Arc<Queue>,
    mut slots: Vec<Slot>,
    started: Instant,
) {
    let total = slots.len();
    // (files done, newest job started)
    let mut view = (0usize, None::<usize>);
    draw(out, queue, view, total, started);
    let rx = start_workers(shared, queue);
    let mut next = flush_ready(out, &mut slots, 0);
    while next < total {
        let event = if out.progress.enabled {
            rx.recv_timeout(TICK)
        } else {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match event {
            Ok(Event::Started(i)) => view.1 = Some(i),
            Ok(Event::Done(i, report)) => {
                if let Some((index, job)) = queue.jobs.get(i)
                    && let Some(slot) = slots.get_mut(*index)
                {
                    *slot = Some((job.clone(), report));
                }
                view.0 = view.0.saturating_add(1);
                next = flush_ready(out, &mut slots, next);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        draw(out, queue, view, total, started);
    }
    fill_missing(&mut slots, queue);
    flush_ready(out, &mut slots, next);
}

/// Jobs whose worker died without reporting are failures.
fn fill_missing(slots: &mut [Slot], queue: &Queue) {
    for (index, job) in &queue.jobs {
        if let Some(slot) = slots.get_mut(*index)
            && slot.is_none()
        {
            let error = RunError::Worker("a worker thread stopped unexpectedly");
            *slot = Some((job.clone(), failed_report(error.into())));
        }
    }
}

fn draw(
    out: &mut Emitter<'_, '_>,
    queue: &Queue,
    view: (usize, Option<usize>),
    total: usize,
    started: Instant,
) {
    if !out.progress.enabled {
        return;
    }
    let name = view
        .1
        .and_then(|i| queue.jobs.get(i))
        .map(|(_, job)| job.shown_input());
    let stage = view
        .1
        .and_then(|i| queue.stages.get(i))
        .map_or(Stage::Queued, |c| Stage::from_u8(c.load(Ordering::Relaxed)));
    let pv = ProgressView {
        done: view.0,
        total,
        current: name.as_deref(),
        stage,
        elapsed: started.elapsed(),
    };
    out.progress.draw(out.io.stderr, &pv);
}

/// Emits every finished report from `next` on, in order; returns the new `next`.
fn flush_ready(out: &mut Emitter<'_, '_>, slots: &mut [Slot], mut next: usize) -> usize {
    while let Some(slot) = slots.get_mut(next) {
        let Some((job, report)) = slot.take() else {
            break;
        };
        out.emit(&job, report);
        next = next.saturating_add(1);
    }
    next
}

fn finish(out: &mut Emitter<'_, '_>, started: Instant) -> u8 {
    out.progress.clear(out.io.stderr);
    let code = if out.failed { EXIT_RUNTIME } else { 0 };
    if out.opts.is_batch() && !out.opts.quiet {
        let line = console::summary_line(&out.totals, started.elapsed(), out.opts.dry_run);
        crate::say(out.io.stderr, &line);
    }
    if out.opts.json {
        let line = records::summary_record(&out.totals, started.elapsed(), code);
        crate::say(out.io.stdout, &line);
    }
    code
}

#[cfg(test)]
mod tests;
