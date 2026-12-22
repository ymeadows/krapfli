#![allow(
// SPDX-License-Identifier: MIT
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::*;
use crate::args::{Command, parse_args};
use std::ffi::OsString;

fn options(args: &[&str]) -> Options {
    let owned: Vec<OsString> = args.iter().map(OsString::from).collect();
    match parse_args(&owned) {
        Ok(Command::Run(o)) => *o,
        other => panic!("{other:?}"),
    }
}

#[test]
fn iteration_defaults_scale_with_effort() {
    let mut o = options(&["x"]);
    assert_eq!(iterations(&o), 1);
    o.effort = 100;
    assert_eq!(iterations(&o), 2);
    o.effort = 1000;
    assert_eq!(iterations(&o), 4);
    o.iterations = Some(9);
    assert_eq!(iterations(&o), 9);
}

#[test]
fn the_decoded_size_cap_is_a_share_of_the_limit() {
    assert!(Budget::new(Some(6400)).plan(4, (1, 0), 5).is_err());
    let b = Budget::new(Some(6400));
    assert_eq!(b.output_cap, 100);
}

fn shared(args: &[&str], stdin: Option<Vec<u8>>) -> Shared {
    Shared {
        opts: options(args),
        threads: 1,
        budget: Budget::new(None),
        stdin_id: None,
        inputs: Arc::default(),
        stdin_data: Mutex::new(stdin.map(Ok)),
    }
}

#[test]
fn dry_run_and_min_size_never_read_or_write() {
    let dir = std::env::temp_dir().join(format!("krapfli-job-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in.txt");
    std::fs::write(&input, b"0123456789").unwrap();
    let job = Job {
        input: InputSpec::Path(input.clone().into_os_string()),
        target: Target::File(dir.join("in.txt.br")),
        walked: None,
    };
    let cell = AtomicU8::new(0);
    let r = run(&shared(&["-n", "x"], None), &job, &cell);
    assert!(matches!(r.outcome, Outcome::Planned));
    assert_eq!(r.input_bytes, Some(10));
    let r = run(&shared(&["--min-size", "11", "x"], None), &job, &cell);
    assert!(matches!(
        r.outcome,
        Outcome::Skipped(SkipReason::BelowMinSize)
    ));
    assert!(!dir.join("in.txt.br").exists());
    // A dry run still reports what would fail.
    std::fs::write(dir.join("in.txt.br"), b"old").unwrap();
    let r = run(&shared(&["-n", "x"], None), &job, &cell);
    assert!(matches!(r.outcome, Outcome::Failed(_)));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn if_smaller_skips_incompressible_input_without_writing() {
    let job = Job {
        input: InputSpec::Stdin,
        target: Target::Stdout,
        walked: None,
    };
    let cell = AtomicU8::new(0);
    let s = shared(&["--effort", "1", "-"], Some(b"q".to_vec()));
    let mut s = s;
    s.opts.if_smaller = true;
    let r = run(&s, &job, &cell);
    assert!(
        matches!(r.outcome, Outcome::Skipped(SkipReason::NotSmaller)),
        "{:?}",
        r.outcome
    );
    assert!(r.stdout_data.is_none());
    // Standard input can be taken only once.
    let r = run(&s, &job, &cell);
    assert!(matches!(r.outcome, Outcome::Failed(_)));
}

#[test]
fn skip_existing_decides_before_compressing() {
    let dir = std::env::temp_dir().join(format!("krapfli-skip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in.txt");
    std::fs::write(&input, b"0123456789").unwrap();
    let out = dir.join("in.txt.br");
    let job = Job {
        input: InputSpec::Path(input.clone().into_os_string()),
        target: Target::File(out.clone()),
        walked: None,
    };
    let cell = AtomicU8::new(0);
    let skip = shared(&["--skip-existing", "x"], None);
    // No output yet: compressed as usual.
    let r = run(&skip, &job, &cell);
    assert!(matches!(r.outcome, Outcome::Written), "{:?}", r.outcome);
    // The output exists, even if older than the input: kept, reported as skipped.
    std::fs::write(&out, b"old").unwrap();
    std::fs::write(&input, b"changed input").unwrap();
    for args in [
        &["--skip-existing", "x"][..],
        &["--skip-existing", "-n", "x"][..],
    ] {
        let r = run(&shared(args, None), &job, &cell);
        assert!(
            matches!(r.outcome, Outcome::Skipped(SkipReason::OutputExists)),
            "{args:?}: {:?}",
            r.outcome
        );
        assert_eq!(r.input_bytes, Some(13));
    }
    assert_eq!(std::fs::read(&out).unwrap(), b"old");
    // Without the flag, an existing output is still a failure.
    let r = run(&shared(&["x"], None), &job, &cell);
    assert!(matches!(r.outcome, Outcome::Failed(_)));
    // Standard input with -o is decided before compressing too.
    let stdin_job = Job {
        input: InputSpec::Stdin,
        target: Target::File(out.clone()),
        walked: None,
    };
    let r = run(
        &shared(&["--skip-existing", "-o", "y", "-"], Some(b"abc".to_vec())),
        &stdin_job,
        &cell,
    );
    assert!(matches!(
        r.outcome,
        Outcome::Skipped(SkipReason::OutputExists)
    ));
    // An output that is the input itself is never silently skipped.
    let same = Job {
        input: InputSpec::Path(input.clone().into_os_string()),
        target: Target::File(input.clone()),
        walked: None,
    };
    let r = run(&skip, &same, &cell);
    assert!(matches!(r.outcome, Outcome::Failed(_)), "{:?}", r.outcome);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_checks_before_reading_apply_the_minimum_size_and_skip_existing() {
    let dir = std::env::temp_dir().join(format!("krapfli-precheck-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in.txt");
    std::fs::write(&input, b"0123456789").unwrap();
    let out = dir.join("in.txt.br");
    let job = Job {
        input: InputSpec::Path(input.into_os_string()),
        target: Target::File(out.clone()),
        walked: None,
    };
    let check = |args: &[&str]| {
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
        precheck(&shared(args, None), &job, &mut report).unwrap()
    };
    // A file of exactly the minimum size is compressed.
    assert!(check(&["--min-size", "10", "x"]).is_none());
    assert!(matches!(
        check(&["--min-size", "11", "x"]),
        Some(Outcome::Skipped(SkipReason::BelowMinSize))
    ));
    std::fs::write(&out, b"old").unwrap();
    assert!(matches!(
        check(&["--skip-existing", "x"]),
        Some(Outcome::Skipped(SkipReason::OutputExists))
    ));
    std::fs::remove_dir_all(dir).unwrap();
}
