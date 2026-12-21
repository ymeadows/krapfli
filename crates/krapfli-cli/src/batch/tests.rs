// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn parallelism_shares_the_cores() {
    // One file: one job with all cores (at most 8 threads), as before batches existed.
    assert_eq!(parallelism(None, None, 1, 12), (1, 8));
    assert_eq!(parallelism(None, None, 1, 4), (1, 4));
    // Many files: one job per core, one thread each.
    assert_eq!(parallelism(None, None, 100, 8), (8, 1));
    // Fewer files than cores: the spare cores become threads.
    assert_eq!(parallelism(None, None, 2, 8), (2, 4));
    // Explicit values are honored; the other is derived.
    assert_eq!(parallelism(Some(2), None, 100, 8), (2, 4));
    assert_eq!(parallelism(None, Some(4), 100, 8), (2, 4));
    assert_eq!(parallelism(Some(3), Some(3), 100, 8), (3, 3));
    // Never more jobs than files, never zero.
    assert_eq!(parallelism(Some(16), None, 3, 8), (3, 2));
    assert_eq!(parallelism(None, None, 0, 0), (1, 1));
    assert_eq!(parallelism(None, Some(64), 10, 8), (1, 64));
}

#[test]
fn jobs_run_on_one_thread_or_only_on_the_workers() {
    // The memory limit is split among the workers, so the calling thread
    // must not run jobs alongside them; with no worker, it runs them alone.
    for started in 0..=8usize {
        let runners = started.saturating_add(usize::from(caller_runs_jobs(started)));
        assert_eq!(runners, started.max(1), "{started} workers started");
    }
}

#[test]
fn totals_count_each_outcome() {
    let mut t = Totals::default();
    let mut r = failed_report(CliError::Run(RunError::OutOfMemory));
    t.add(&r);
    r.outcome = Outcome::Written;
    r.input_bytes = Some(10);
    r.output_bytes = Some(4);
    t.add(&r);
    r.outcome = Outcome::Planned;
    t.add(&r);
    r.outcome = Outcome::Skipped(job::SkipReason::NotSmaller);
    t.add(&r);
    assert_eq!(
        t,
        Totals {
            files: 4,
            written: 1,
            skipped: 1,
            failed: 1,
            planned: 1,
            input_bytes: 10,
            output_bytes: 4
        }
    );
}

/// What one [`execute`] call printed.
struct Ran {
    result: Result<u8, CliError>,
    stderr: String,
}

/// Options of a compression run with `args`.
fn options(args: &[&str]) -> Options {
    let args: Vec<std::ffi::OsString> = args.iter().map(std::ffi::OsString::from).collect();
    match crate::args::parse_args(&args) {
        Ok(crate::args::Command::Run(o)) => *o,
        _ => panic!("{args:?} is not a compression run"),
    }
}

/// Runs `args` with `stdin`, standard error on a terminal if `tty`,
/// standard output redirected to the file `stdout_id`, and `env`.
fn exec(
    args: &[&str],
    stdin: &mut dyn std::io::Read,
    tty: bool,
    stdout_id: Option<fsio::FileId>,
    env: crate::args::Env<'_>,
) -> Ran {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let result = execute(
        &options(args),
        &mut Io {
            stdin,
            stdout: &mut out,
            stderr: &mut err,
            stdout_is_terminal: false,
            stderr_is_terminal: tty,
            stdin_id: None,
            stdout_id,
            env,
            signals: None,
        },
        Style { color: false },
    );
    Ran {
        result,
        stderr: String::from_utf8(err).unwrap(),
    }
}

/// Standard input that records whether it was read.
struct Watched<'a> {
    data: std::io::Cursor<&'a [u8]>,
    read: &'a std::cell::Cell<bool>,
}

impl std::io::Read for Watched<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.read.set(true);
        self.data.read(buf)
    }
}

/// A scratch directory holding the files `names`, each with some text.
fn scratch(tag: &str, names: &[&str]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("krapfli-batch-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in names {
        std::fs::write(dir.join(name), b"some text, some text, some text").unwrap();
    }
    dir
}

#[test]
fn standard_input_is_read_only_when_a_job_needs_it() {
    let read = std::cell::Cell::new(false);
    let mut stdin = Watched {
        data: std::io::Cursor::new(b"abcabcabc"),
        read: &read,
    };
    // A dry run never reads its input.
    let r = exec(
        &["--dry-run", "-"],
        &mut stdin,
        false,
        None,
        &crate::args::no_env,
    );
    assert_eq!(r.result.ok(), Some(0), "{}", r.stderr);
    assert!(!read.get(), "a dry run read standard input");
    let r = exec(&["-c", "-"], &mut stdin, false, None, &crate::args::no_env);
    assert_eq!(r.result.ok(), Some(0), "{}", r.stderr);
    assert!(read.get());
}

#[test]
fn standard_output_may_be_an_input_when_nothing_is_written_there() {
    let dir = scratch("stdout-unused", &["a"]);
    let a = dir.join("a");
    let id = fsio::path_id(&a);
    assert!(id.is_some());
    let a = a.to_str().unwrap();
    let mut stdin = std::io::empty();
    // Nothing goes to standard output, so it being the input is harmless.
    let r = exec(
        &["--dry-run", a],
        &mut stdin,
        false,
        id,
        &crate::args::no_env,
    );
    assert_eq!(r.result.ok(), Some(0), "{}", r.stderr);
    // With --json it is written to, and the run is refused.
    let r = exec(
        &["--dry-run", "--json", a],
        &mut stdin,
        false,
        id,
        &crate::args::no_env,
    );
    assert!(matches!(
        r.result,
        Err(CliError::Run(RunError::StdoutIsInput { .. }))
    ));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_refusal_names_the_input_that_is_standard_output() {
    let dir = scratch("stdout-input", &["first", "second"]);
    let (first, second) = (dir.join("first"), dir.join("second"));
    let id = fsio::path_id(&second);
    let args = [
        "--dry-run",
        "--json",
        first.to_str().unwrap(),
        second.to_str().unwrap(),
    ];
    let r = exec(
        &args,
        &mut std::io::empty(),
        false,
        id,
        &crate::args::no_env,
    );
    let Err(CliError::Run(RunError::StdoutIsInput { input })) = r.result else {
        panic!("not refused: {:?}", r.result.ok());
    };
    assert_eq!(input, crate::escape::escape_os(second.as_os_str()));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn progress_line_shows_on_a_terminal_unless_quiet_or_dumb() {
    let progress = |args: &[&str], env: crate::args::Env<'_>| {
        let r = exec(args, &mut &b"abcabcabc"[..], true, None, env);
        assert_eq!(r.result.ok(), Some(0), "{}", r.stderr);
        r.stderr.contains("\r\x1b[2K")
    };
    let dumb = |name: &str| (name == "TERM").then(|| std::ffi::OsString::from("dumb"));
    let xterm = |name: &str| (name == "TERM").then(|| std::ffi::OsString::from("xterm"));
    assert!(progress(&["-c", "-"], &crate::args::no_env));
    assert!(progress(&["-c", "-"], &xterm));
    assert!(!progress(&["-q", "-c", "-"], &crate::args::no_env));
    assert!(!progress(&["-c", "-"], &dumb));
}

#[test]
fn jobs_without_a_report_fail() {
    let job = |name: &str| Job {
        input: crate::args::InputSpec::Path(name.into()),
        target: plan::Target::Stdout,
        walked: None,
    };
    let queue = Queue {
        jobs: Vec::from([(0, job("lost")), (2, job("done"))]),
        next: AtomicUsize::new(0),
        stages: Vec::from([AtomicU8::new(0), AtomicU8::new(0)]),
        workers: 1,
    };
    let done = failed_report(CliError::Run(RunError::OutOfMemory));
    let mut slots: Vec<Slot> = Vec::from([None, None, Some((job("done"), done))]);
    fill_missing(&mut slots, &queue);
    let Some((lost, report)) = &slots[0] else {
        panic!("the lost job has no report");
    };
    assert_eq!(lost.shown_input(), "lost");
    assert!(matches!(
        report.outcome,
        Outcome::Failed(CliError::Run(RunError::Worker(_)))
    ));
    // A slot that no job owns, and a job that reported, are left alone.
    assert!(slots[1].is_none());
    let Some((_, report)) = &slots[2] else {
        panic!("the finished job lost its report");
    };
    assert!(matches!(
        report.outcome,
        Outcome::Failed(CliError::Run(RunError::OutOfMemory))
    ));
}

#[test]
fn one_file_gets_the_threads_of_every_core() {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let expected = parallelism(None, None, 1, cores).1;
    let r = exec(
        &["-v", "-c", "-"],
        &mut &b"abcabcabc"[..],
        false,
        None,
        &crate::args::no_env,
    );
    assert_eq!(r.result.ok(), Some(0), "{}", r.stderr);
    assert!(
        r.stderr.contains(&format!(", {expected} thread(s)\n")),
        "{expected} threads expected: {}",
        r.stderr
    );
}
