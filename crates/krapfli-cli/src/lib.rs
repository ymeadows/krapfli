//! The `krapfli` command-line tool as a library, so it can be tested with
//! in-memory readers and writers.
//!
//! Compression reads the whole input, builds baseline candidates (the
//! unmodified reference encoder at quality 11 as the stock `brotli -q 11 FILE`
//! command line runs it, the lgwin 22 library default, and more at higher
//! effort), screens each distinct one with the cheapest optimizer tier, runs
//! the remaining tiers on the best, verifies every candidate by decoding it,
//! and writes the smallest verified stream. The unmodified baselines are
//! candidates, so the output is never larger than stock quality 11 (or, for
//! `--recompress`, than the input stream), and from effort 2 never larger
//! than the lgwin 22 library default either. At effort 1 the lgwin 22 stream
//! is a candidate only when it can be derived from the stock stream without
//! a second encoder run (see [`seeds`]); the statistics list the baselines
//! that were candidates.
//!
//! Interrupts: std offers no safe signal handling, so graceful interruption
//! relies on `--time-limit`. A hard interrupt leaves no partial output because
//! the result is written to a temporary file and renamed into place at the end.
#![forbid(unsafe_code)]

pub mod args;
mod checked;
pub mod error;
pub mod escape;
pub mod fsio;
pub mod json;
pub mod pipeline;
pub mod report;
pub mod seeds;
pub mod size;
pub mod window;

use args::{Command, InputSpec, Options, OutputSpec, StatsTarget, parse_args};
use error::{CliError, RunError, UsageError};
use fsio::{InputData, OutputGuard};
use krapfli::{Limits, parse_with_output};
use krapfli_opt::Effort;
use pipeline::{PipelineConfig, PipelineResult};
use report::RunSummary;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Instant;

/// The usage text printed by `--help`.
pub const USAGE: &str = "\
krapfli: ultra-high-effort Brotli encoder (emits standard RFC 7932 streams)

USAGE:
    krapfli [OPTIONS] INPUT          compress INPUT to INPUT.br
    krapfli [OPTIONS] -o OUT INPUT   compress INPUT to OUT
    krapfli [OPTIONS] -c INPUT       write the result to standard output
    krapfli --recompress IN.br       shrink an existing Brotli stream
    INPUT may be '-' for standard input.

OPTIONS:
    -o, --output FILE      output file (default: INPUT.br; never overwrites without --force)
    -c, --stdout           write to standard output
    -f, --force            replace an existing output file (never the input)
        --effort N         effort level; presets 1, 5, 10, 100, 1000 (default 10).
                           Levels 2 to 5, 6 to 10, and 11 to 100 each do the same
                           work; a higher preset is never larger than a lower one
        --iterations N     passes of the top effort tier (default from effort)
        --threads N        worker threads (default: available cores, at most 8)
        --time-limit SECS  start no new work after SECS seconds (checked between
                           seeds, tiers, meta-blocks, rounds, and restarts) and keep
                           the best verified candidate so far; output then depends
                           on timing
        --memory-limit SZ  memory budget, e.g. 512M or 2G; larger inputs are refused,
                           and each worker's parse graph and match tables are kept
                           within its share
        --seed N           seed for randomized decisions (default 0)
        --lgwin N          largest window size exponent to use, 10 to 24
        --recompress       treat INPUT as a Brotli stream and recompress it
    -v, --verbose          print per-candidate statistics to standard error
        --stats-json PATH  write machine-readable statistics (PATH '-' is standard output)
    -h, --help             print this help
    -V, --version          print the version

GUARANTEES:
    The output decodes to the input and is never larger than stock 'brotli -q 11'
    (with --recompress, than the input stream). From effort 2 it is also never
    larger than the reference library default (quality 11, lgwin 22). At effort 1
    that stream is a candidate only when it can be derived from the stock stream
    without running the encoder twice (inputs up to 4 MiB whose stock stream is a
    single meta-block); the 'guarantees' field of --stats-json lists the baselines
    that were candidates. Output is deterministic for a given --seed and does not
    depend on --threads, except under --time-limit. An interrupted run (Ctrl-C)
    never leaves a partial output file.

EXIT CODES:
    0 success, 1 runtime error, 2 usage error
";

/// Estimated working-set bytes per input byte for each worker thread.
const WORKING_SET_FACTOR: u64 = 64;
/// Upper bound on the default thread count.
const DEFAULT_MAX_THREADS: usize = 8;

/// The process streams a run uses.
pub struct Io<'a> {
    /// Standard input.
    pub stdin: &'a mut dyn Read,
    /// Standard output.
    pub stdout: &'a mut dyn Write,
    /// Standard error.
    pub stderr: &'a mut dyn Write,
    /// Whether standard output is a terminal.
    pub stdout_is_terminal: bool,
    /// Identity of the file standard input is redirected from, if any (see
    /// [`fsio::stdin_id`]); the output must not replace that file.
    pub stdin_id: Option<fsio::FileId>,
}

fn say(out: &mut dyn Write, text: &str) {
    // A closed stderr or stdout leaves nowhere to report the failure.
    out.write_all(text.as_bytes()).ok();
    out.flush().ok();
}

/// Runs the tool with `args` (without the program name) and returns the exit code.
pub fn run(args: &[OsString], io: &mut Io<'_>) -> u8 {
    match parse_args(args) {
        Ok(Command::Help) => {
            say(io.stdout, USAGE);
            0
        }
        Ok(Command::Version) => {
            say(
                io.stdout,
                &format!("krapfli {}\n", env!("CARGO_PKG_VERSION")),
            );
            0
        }
        Ok(Command::Run(opts)) => match execute(&opts, io) {
            Ok(()) => 0,
            Err(e) => fail(io, &e),
        },
        Err(e) => fail(io, &CliError::Usage(e)),
    }
}

fn fail(io: &mut Io<'_>, error: &CliError) -> u8 {
    say(io.stderr, &format!("krapfli: error: {error}\n"));
    if matches!(error, CliError::Usage(_)) {
        say(io.stderr, "Try 'krapfli --help' for usage.\n");
    }
    error.exit_code()
}

/// Resource budgets derived from `--memory-limit`.
struct Budget {
    memory_limit: Option<u64>,
    /// Largest input file read.
    read_cap: usize,
    /// Largest decoded size accepted.
    output_cap: usize,
    /// Memory budget for decoding.
    max_memory_bytes: usize,
}

impl Budget {
    fn new(memory_limit: Option<u64>) -> Self {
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
    fn optimizer_memory(&self, threads: usize) -> Option<usize> {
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
    fn threads(&self, requested: Option<usize>, data_len: usize) -> Result<usize, RunError> {
        let wanted = requested.unwrap_or_else(|| {
            std::thread::available_parallelism().map_or(1, |n| n.get().min(DEFAULT_MAX_THREADS))
        });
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

/// Where the result is written.
enum Sink {
    Stdout,
    File(PathBuf, OutputGuard),
}

/// The data to compress and the stream it came from, if any.
struct Loaded {
    data: Vec<u8>,
    original: Option<Vec<u8>>,
    window: Option<u8>,
}

fn execute(opts: &Options, io: &mut Io<'_>) -> Result<(), CliError> {
    let started = Instant::now();
    let budget = Budget::new(opts.memory_limit);
    if opts.writes_to_stdout() && io.stdout_is_terminal {
        return Err(UsageError::TerminalOutput.into());
    }
    let mut input = fsio::read_input(&opts.input, budget.read_cap, io.stdin)?;
    if input.path.is_none() {
        input.id = io.stdin_id;
    }
    let sink = open_sink(opts, &input)?;
    let stats_guard = stats_path_check(opts, &input)?;
    let input_len = input.bytes.len();
    let loaded = load(opts, input, &budget)?;
    let threads = budget.threads(opts.threads, loaded.data.len())?;
    let result = compress(opts, &loaded, &budget, threads, started)?;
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
    match &sink {
        Sink::Stdout => fsio::write_stream(io.stdout, &result.best)?,
        Sink::File(path, guard) => fsio::write_atomic(path, &result.best, guard)?,
    }
    if opts.verbose {
        say(io.stderr, &report::verbose_text(&summary));
    }
    write_stats(opts, io, stats_guard.as_ref(), &summary)
}

fn open_sink(opts: &Options, input: &InputData) -> Result<Sink, CliError> {
    let path = match &opts.output {
        OutputSpec::Stdout => return Ok(Sink::Stdout),
        OutputSpec::Path(p) => PathBuf::from(p),
        OutputSpec::Default => match &opts.input {
            InputSpec::Stdin => return Ok(Sink::Stdout),
            InputSpec::Path(p) => fsio::default_output(p),
        },
    };
    let guard = OutputGuard::new(input, opts.force);
    fsio::check_output(&path, &guard)?;
    Ok(Sink::File(path, guard))
}

/// Checks the statistics file early so a bad path fails before the long work.
fn stats_path_check(opts: &Options, input: &InputData) -> Result<Option<OutputGuard>, CliError> {
    let Some(StatsTarget::Path(path)) = &opts.stats_json else {
        return Ok(None);
    };
    let guard = OutputGuard::new(input, opts.force);
    fsio::check_output(&PathBuf::from(path), &guard)?;
    Ok(Some(guard))
}

fn write_stats(
    opts: &Options,
    io: &mut Io<'_>,
    guard: Option<&OutputGuard>,
    summary: &RunSummary<'_>,
) -> Result<(), CliError> {
    let text = report::stats_json(summary);
    match (&opts.stats_json, guard) {
        (Some(StatsTarget::Stdout), _) => fsio::write_stream(io.stdout, text.as_bytes())?,
        (Some(StatsTarget::Path(path)), Some(guard)) => {
            fsio::write_atomic(&PathBuf::from(path), text.as_bytes(), guard)?;
        }
        _ => {}
    }
    Ok(())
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

fn iterations(opts: &Options) -> u32 {
    opts.iterations.unwrap_or(match opts.effort {
        0..=99 => 1,
        100..=999 => 2,
        _ => 4,
    })
}

fn compress(
    opts: &Options,
    loaded: &Loaded,
    budget: &Budget,
    threads: usize,
    started: Instant,
) -> Result<PipelineResult, RunError> {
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
        max_memory_bytes: budget.max_memory_bytes,
        optimizer_memory: budget.optimizer_memory(threads),
    };
    pipeline::run(&cfg)
}

#[cfg(test)]
mod tests;
