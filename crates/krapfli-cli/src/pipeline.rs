//! The compression pipeline: seeds, optimization, verification, selection.
//!
//! Every candidate stream is decoded with [`krapfli::decode`] and compared
//! byte for byte with the input before it can be kept. The winner is the
//! smallest verified candidate, ties broken by seed order, so the result does
//! not depend on the thread count or on scheduling.

use crate::checked;
use crate::error::RunError;
use crate::seeds::{Role, Seed, produce};
use krapfli::{Limits, SerializeOptions, decode, parse, serialize, serialize_with};
use krapfli_opt::{Effort, optimize_stream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Stack size of every worker thread, fixed so behavior does not depend on the platform default.
const WORKER_STACK: usize = 32 << 20;

/// Everything a pipeline run needs.
pub struct PipelineConfig<'a> {
    /// The uncompressed data every candidate must decode to.
    pub data: &'a [u8],
    /// The stream being recompressed, if any.
    pub original: Option<&'a [u8]>,
    /// Candidate seeds in priority order (seed 0 is the baseline).
    pub seeds: &'a [Seed],
    /// Effort level and seed handed to the optimizer.
    pub effort: Effort,
    /// Optimizer passes per seed.
    pub iterations: u32,
    /// Worker threads to use.
    pub threads: usize,
    /// Do not start new work after this instant.
    pub deadline: Option<Instant>,
    /// Memory budget for decoding during verification.
    pub max_memory_bytes: usize,
}

/// What happened to one seed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// A verified candidate was produced.
    Verified,
    /// Not started because the time limit had passed.
    SkippedTimeLimit,
    /// The seed itself failed or did not verify.
    Failed(String),
}

/// The outcome for one seed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateReport {
    /// Position in seed order.
    pub index: usize,
    /// Description of the seed.
    pub label: String,
    /// Why the seed is in the plan.
    pub role: Role,
    /// Size of the unmodified seed stream, if it was produced and verified.
    pub seed_bytes: Option<usize>,
    /// Size of the best verified stream from this seed.
    pub best_bytes: Option<usize>,
    /// Whether the optimizer beat the seed stream.
    pub optimized: bool,
    /// Wall-clock time spent on this seed.
    pub elapsed: Duration,
    /// Final status.
    pub status: Status,
    /// An optimizer failure that was contained (the seed stream was kept).
    pub note: Option<String>,
}

/// The result of a pipeline run.
#[derive(Debug)]
pub struct PipelineResult {
    /// The winning stream.
    pub best: Vec<u8>,
    /// Index of the winning seed.
    pub winner: usize,
    /// One report per seed, in seed order.
    pub reports: Vec<CandidateReport>,
    /// Whether the time limit stopped any work.
    pub time_limit_hit: bool,
}

struct Shared {
    next: AtomicUsize,
    hit: AtomicBool,
    reports: Mutex<Vec<Option<CandidateReport>>>,
    best: Mutex<Option<(usize, Vec<u8>)>>,
}

impl PipelineConfig<'_> {
    fn expired(&self, shared: &Shared) -> bool {
        let expired = self.deadline.is_some_and(|d| Instant::now() >= d);
        if expired {
            shared.hit.store(true, Ordering::Relaxed);
        }
        expired
    }

    fn limits(&self) -> Limits {
        Limits {
            max_output_bytes: self.data.len(),
            max_memory_bytes: self.max_memory_bytes,
        }
    }

    /// Decodes `bytes` and requires the exact input.
    fn verify(&self, bytes: &[u8]) -> Result<(), String> {
        match decode(bytes, &self.limits()) {
            Ok(out) if out == self.data => Ok(()),
            Ok(_) => Err("decoded bytes differ from the input".to_string()),
            Err(e) => Err(format!("does not decode: {e}")),
        }
    }
}

/// Runs every seed and returns the smallest verified stream.
///
/// # Errors
///
/// Returns [`RunError::NoCandidate`] if nothing verified, or
/// [`RunError::Worker`] if threads could not be started or one panicked.
pub fn run(cfg: &PipelineConfig<'_>) -> Result<PipelineResult, RunError> {
    let shared = Shared {
        next: AtomicUsize::new(0),
        hit: AtomicBool::new(false),
        reports: Mutex::new(
            checked::filled(cfg.seeds.len(), None)
                .ok_or(RunError::Worker("out of memory for the candidate reports"))?,
        ),
        best: Mutex::new(None),
    };
    let workers = cfg.threads.clamp(1, cfg.seeds.len().max(1));
    spawn_workers(cfg, &shared, workers)?;
    let reports: Vec<CandidateReport> = lock(&shared.reports).iter().flatten().cloned().collect();
    let (winner, best) = lock(&shared.best).take().ok_or(RunError::NoCandidate)?;
    Ok(PipelineResult {
        best,
        winner,
        reports,
        time_limit_hit: shared.hit.load(Ordering::Relaxed),
    })
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn spawn_workers(
    cfg: &PipelineConfig<'_>,
    shared: &Shared,
    workers: usize,
) -> Result<(), RunError> {
    let mut failure: Option<RunError> = None;
    thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 0..workers {
            let spawned = thread::Builder::new()
                .stack_size(WORKER_STACK)
                .spawn_scoped(scope, || worker(cfg, shared));
            match spawned {
                Ok(handle) => handles.push(handle),
                Err(_) => break,
            }
        }
        if handles.is_empty() {
            failure = Some(RunError::Worker("could not start a worker thread"));
        }
        for handle in handles {
            if handle.join().is_err() && failure.is_none() {
                failure = Some(RunError::Worker("a worker thread panicked"));
            }
        }
    });
    failure.map_or(Ok(()), Err)
}

fn worker(cfg: &PipelineConfig<'_>, shared: &Shared) {
    loop {
        let index = shared.next.fetch_add(1, Ordering::Relaxed);
        let Some(seed) = cfg.seeds.get(index) else {
            return;
        };
        let (report, bytes) = evaluate(cfg, shared, index, seed);
        if let Some(bytes) = bytes {
            let mut best = lock(&shared.best);
            let better = best
                .as_ref()
                .is_none_or(|(i, b)| (bytes.len(), index) < (b.len(), *i));
            if better {
                *best = Some((index, bytes));
            }
        }
        if let Some(slot) = lock(&shared.reports).get_mut(index) {
            *slot = Some(report);
        }
    }
}

fn evaluate(
    cfg: &PipelineConfig<'_>,
    shared: &Shared,
    index: usize,
    seed: &Seed,
) -> (CandidateReport, Option<Vec<u8>>) {
    let started = Instant::now();
    let mut report = CandidateReport {
        index,
        label: seed.label.clone(),
        role: seed.role,
        seed_bytes: None,
        best_bytes: None,
        optimized: false,
        elapsed: Duration::ZERO,
        status: Status::Verified,
        note: None,
    };
    // Seed 0 is the guarantee baseline and always runs, even with a zero time limit.
    let bytes = if index > 0 && cfg.expired(shared) {
        report.status = Status::SkippedTimeLimit;
        None
    } else {
        evaluate_started(cfg, shared, seed, &mut report)
    };
    report.elapsed = started.elapsed();
    (report, bytes)
}

fn evaluate_started(
    cfg: &PipelineConfig<'_>,
    shared: &Shared,
    seed: &Seed,
    report: &mut CandidateReport,
) -> Option<Vec<u8>> {
    let raw = match produce(&seed.kind, cfg.data, cfg.original) {
        Ok(raw) => raw,
        Err(msg) => {
            report.status = Status::Failed(msg);
            return None;
        }
    };
    if let Err(msg) = cfg.verify(&raw) {
        report.status = Status::Failed(format!("seed stream rejected: {msg}"));
        return None;
    }
    report.seed_bytes = Some(raw.len());
    let (improved, note) = if !seed.optimize || cfg.expired(shared) {
        (None, None)
    } else {
        optimize_loop(cfg, shared, &raw)
    };
    report.note = note;
    report.optimized = improved.is_some();
    let best = improved.unwrap_or(raw);
    report.best_bytes = Some(best.len());
    Some(best)
}

/// Repeatedly optimizes `raw`, keeping the smallest verified result. Failures
/// are contained: they come back as a note and the best stream so far is kept.
fn optimize_loop(
    cfg: &PipelineConfig<'_>,
    shared: &Shared,
    raw: &[u8],
) -> (Option<Vec<u8>>, Option<String>) {
    let mut stream = match parse(raw, &cfg.limits()) {
        Ok(stream) => stream,
        Err(e) => return (None, Some(format!("seed stream not parseable: {e}"))),
    };
    let mut best: Option<Vec<u8>> = None;
    let mut best_len = raw.len();
    for pass in 0..cfg.iterations {
        if pass > 0 && cfg.expired(shared) {
            break;
        }
        let effort = Effort {
            level: cfg.effort.level,
            seed: cfg.effort.seed.wrapping_add(u64::from(pass)),
        };
        let attempt = optimize_stream(&stream, cfg.data, &effort)
            .map_err(|e| format!("optimizer failed: {e}"))
            .and_then(|opt| {
                let bytes = serialize(&opt).map_err(|e| format!("serializer failed: {e}"))?;
                cfg.verify(&bytes)
                    .map_err(|e| format!("optimized stream rejected: {e}"))?;
                Ok((opt, bytes))
            });
        match attempt {
            Ok((opt, bytes)) if bytes.len() < best_len => {
                best_len = bytes.len();
                best = Some(bytes);
                stream = opt;
            }
            Ok(_) => break,
            Err(note) => return (best, Some(note)),
        }
    }
    // Final serialization of the best stream with the strongest (slowest)
    // serializer settings; never larger than the default by construction.
    if let Ok(bytes) = serialize_with(&stream, &SerializeOptions::strongest())
        && bytes.len() < best_len
        && cfg.verify(&bytes).is_ok()
    {
        best = Some(bytes);
    }
    (best, None)
}
