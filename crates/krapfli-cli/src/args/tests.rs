#![allow(
// SPDX-License-Identifier: MIT
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::*;

fn parse(args: &[&str]) -> Result<Command, UsageError> {
    let owned: Vec<OsString> = args.iter().map(OsString::from).collect();
    parse_args(&owned)
}

fn opts(args: &[&str]) -> Options {
    match parse(args) {
        Ok(Command::Run(o)) => *o,
        other => panic!("expected options, got {other:?}"),
    }
}

#[test]
fn defaults() {
    let o = opts(&["in.js"]);
    assert_eq!(o.inputs, [InputSpec::Path("in.js".into())]);
    assert_eq!(o.output, OutputSpec::Default);
    assert_eq!(o.effort, DEFAULT_EFFORT);
    assert!(!o.force && !o.recompress && !o.verbose);
    assert_eq!(o.seed, 0);
    assert_eq!(o.iterations, None);
    assert_eq!(o.threads, None);
    assert_eq!(o.time_limit, None);
    assert_eq!(o.memory_limit, None);
    assert_eq!(o.stats_json, None);
    assert_eq!(o.lgwin, None);
    assert!(!o.writes_to_stdout() && !o.is_batch());
}

#[test]
fn defaults_of_batch_and_reporting_options() {
    let o = opts(&["in.js"]);
    assert_eq!(
        (o.jobs, o.min_size, o.color),
        (None, None, ColorChoice::Auto)
    );
    let switches = [o.quiet, o.json, o.recursive, o.dry_run, o.if_smaller];
    assert_eq!(switches, [false; 5]);
}

#[test]
fn every_flag() {
    let o = opts(&[
        "--force",
        "--recompress",
        "--verbose",
        "--effort",
        "100",
        "--iterations",
        "7",
        "--threads",
        "3",
        "--time-limit",
        "1.5",
        "--memory-limit",
        "2G",
        "--seed",
        "42",
        "--stats-json",
        "s.json",
        "--lgwin",
        "18",
        "-o",
        "out.br",
        "in.br",
    ]);
    assert!(o.force && o.recompress && o.verbose);
    assert_eq!(o.effort, 100);
    assert_eq!(o.iterations, Some(7));
    assert_eq!(o.threads, Some(3));
    assert_eq!(o.time_limit, Some(Duration::from_millis(1500)));
    assert_eq!(o.memory_limit, Some(2 << 30));
    assert_eq!(o.seed, 42);
    assert_eq!(o.stats_json, Some(StatsTarget::Path("s.json".into())));
    assert_eq!(o.lgwin, Some(18));
    assert_eq!(o.output, OutputSpec::Path("out.br".into()));
}

#[test]
fn short_forms_and_equals_syntax() {
    let o = opts(&[
        "-f",
        "-v",
        "--effort=1000",
        "--output=x.br",
        "--memory-limit=64M",
        "in",
    ]);
    assert!(o.force && o.verbose);
    assert_eq!(o.effort, 1000);
    assert_eq!(o.output, OutputSpec::Path("x.br".into()));
    assert_eq!(o.memory_limit, Some(64 << 20));
}

#[test]
fn stdin_stdout() {
    let o = opts(&["-c", "-"]);
    assert_eq!(o.inputs, [InputSpec::Stdin]);
    assert_eq!(o.output, OutputSpec::Stdout);
    assert!(o.writes_to_stdout());
    let o = opts(&["--stdout", "file"]);
    assert!(o.writes_to_stdout());
    let o = opts(&["-"]);
    assert!(o.writes_to_stdout());
    let o = opts(&["-", "-o", "out.br"]);
    assert!(!o.writes_to_stdout());
}

#[test]
fn stats_json_stdout() {
    let o = opts(&["--stats-json", "-", "-o", "o.br", "in"]);
    assert_eq!(o.stats_json, Some(StatsTarget::Stdout));
    assert!(matches!(
        parse(&["--stats-json", "-", "-c", "in"]),
        Err(UsageError::Conflict(_))
    ));
    assert!(matches!(
        parse(&["--stats-json", "-", "-"]),
        Err(UsageError::Conflict(_))
    ));
    assert!(matches!(
        parse(&["--stats-json", "o.br", "-o", "o.br", "in"]),
        Err(UsageError::Conflict(_))
    ));
}

#[test]
fn help_and_version() {
    assert_eq!(parse(&["--help"]), Ok(Command::Help));
    assert_eq!(parse(&["-h"]), Ok(Command::Help));
    assert_eq!(parse(&["-V"]), Ok(Command::Version { json: false }));
    assert_eq!(
        parse(&["x", "--version"]),
        Ok(Command::Version { json: false })
    );
    assert_eq!(
        parse(&["--version", "--json"]),
        Ok(Command::Version { json: true })
    );
    assert!(matches!(
        parse(&["--version=1"]),
        Err(UsageError::UnexpectedValue(_))
    ));
}

#[test]
fn help_wins_anywhere_before_double_dash() {
    for args in [
        &["in", "-h"][..],
        &["--bogus", "--help"],
        &["--effort", "0", "-h"],
        &["-o", "x", "--help", "a", "b"],
    ] {
        assert_eq!(parse(args), Ok(Command::Help), "{args:?}");
    }
    // After `--`, -h is a file name.
    assert_eq!(opts(&["--", "-h"]).inputs, [InputSpec::Path("-h".into())]);
}

#[test]
fn bare_invocation_and_completions() {
    assert_eq!(parse(&[]), Ok(Command::Bare));
    assert_eq!(
        parse(&["--completions", "zsh"]),
        Ok(Command::Completions(Shell::Zsh))
    );
    assert_eq!(
        parse(&["--completions=fish"]),
        Ok(Command::Completions(Shell::Fish))
    );
    assert_eq!(
        parse(&["--completions", "bash"]),
        Ok(Command::Completions(Shell::Bash))
    );
    assert!(matches!(
        parse(&["--completions", "tcsh"]),
        Err(UsageError::InvalidValue { .. })
    ));
}

#[test]
fn double_dash_ends_options() {
    let o = opts(&["--", "-weird-name", "--force"]);
    assert_eq!(
        o.inputs,
        [
            InputSpec::Path("-weird-name".into()),
            InputSpec::Path("--force".into())
        ]
    );
    assert!(!o.force);
}

#[test]
fn several_inputs_make_a_batch() {
    assert_eq!(parse(&["-f"]), Err(UsageError::MissingInput));
    let o = opts(&["a", "-f", "b"]);
    assert_eq!(o.inputs.len(), 2);
    assert!(o.is_batch() && o.force);
    let o = opts(&["-r", "dir"]);
    assert!(o.is_batch() && o.recursive);
}

#[test]
fn combined_short_flags_and_attached_values() {
    let o = opts(&["-fcvn", "in"]);
    assert!(o.force && o.verbose && o.dry_run);
    assert_eq!(o.output, OutputSpec::Stdout);
    let o = opts(&["-j4", "-fq", "-oout.br", "in"]);
    assert_eq!(o.jobs, Some(4));
    assert!(o.force && o.quiet);
    assert_eq!(o.output, OutputSpec::Path("out.br".into()));
    let o = opts(&["-fj", "2", "in"]);
    assert_eq!(o.jobs, Some(2));
    assert!(matches!(
        parse(&["-fz", "in"]),
        Err(UsageError::UnknownOption { .. })
    ));
    assert!(matches!(
        parse(&["in", "-fj"]),
        Err(UsageError::MissingValue {
            option: "--jobs",
            ..
        })
    ));
}

#[test]
fn new_options() {
    let o = opts(&[
        "--jobs=3",
        "--min-size",
        "1K",
        "--if-smaller",
        "--json",
        "--color",
        "always",
        "--dry-run",
        "--recursive",
        "in",
    ]);
    assert_eq!(o.jobs, Some(3));
    assert_eq!(o.min_size, Some(1024));
    assert!(o.if_smaller && o.json && o.dry_run && o.recursive);
    assert!(!o.skip_existing);
    assert!(opts(&["--skip-existing", "-r", "in"]).skip_existing);
    assert_eq!(o.color, ColorChoice::Always);
    assert_eq!(opts(&["--no-color", "in"]).color, ColorChoice::Never);
    assert_eq!(opts(&["--color=never", "in"]).color, ColorChoice::Never);
    assert!(matches!(
        parse(&["--color", "sometimes", "in"]),
        Err(UsageError::InvalidValue { .. })
    ));
    assert!(matches!(
        parse(&["--jobs", "0", "in"]),
        Err(UsageError::InvalidValue { .. })
    ));
}

#[test]
fn conflicts_explain_the_way_out() {
    let bad: &[&[&str]] = &[
        &["-o", "x.br", "a", "b"],
        &["-o", "x.br", "-r", "dir"],
        &["-c", "a", "b"],
        &["--stats-json", "s.json", "a", "b"],
        &["--json", "-c", "a"],
        &["--json", "-"],
        &["--json", "--stats-json", "-", "-o", "o.br", "a"],
        &["-q", "-v", "a"],
        &["--if-smaller", "-c", "a"],
        &["--skip-existing", "-f", "a"],
        &["--force", "--skip-existing", "a", "b"],
        &["--skip-existing", "-c", "a"],
        &["--skip-existing", "-"],
        &["-", "a"],
        &["-", "-"],
    ];
    for args in bad {
        match parse(args) {
            Err(UsageError::Conflict(why)) => assert!(why.len() > 20, "{why}"),
            other => panic!("{args:?}: {other:?}"),
        }
    }
    assert!(opts(&["--json", "-o", "o.br", "-"]).json);
    assert!(opts(&["--skip-existing", "-o", "o.br", "-"]).skip_existing);
}

#[test]
fn environment_supplies_defaults_and_flags_win() {
    let vars = |name: &str| -> Option<OsString> {
        match name {
            "KRAPFLI_EFFORT" => Some("100".into()),
            "KRAPFLI_THREADS" => Some("3".into()),
            "KRAPFLI_JOBS" => Some(" 2 ".into()),
            "KRAPFLI_MEMORY_LIMIT" => Some("1G".into()),
            _ => None,
        }
    };
    let run = |args: &[&str]| {
        let owned: Vec<OsString> = args.iter().map(OsString::from).collect();
        match parse_args_env(&owned, &vars) {
            Ok(Command::Run(o)) => *o,
            other => panic!("{other:?}"),
        }
    };
    let o = run(&["in"]);
    assert_eq!(
        (o.effort, o.threads, o.jobs, o.memory_limit),
        (100, Some(3), Some(2), Some(1 << 30))
    );
    let o = run(&[
        "--effort",
        "1",
        "--threads",
        "1",
        "-j",
        "5",
        "--memory-limit",
        "1M",
        "in",
    ]);
    assert_eq!(
        (o.effort, o.threads, o.jobs, o.memory_limit),
        (1, Some(1), Some(5), Some(1 << 20))
    );
}

#[test]
fn invalid_environment_values_name_the_variable() {
    for (var, value) in [
        ("KRAPFLI_EFFORT", "0"),
        ("KRAPFLI_EFFORT", "1001"),
        ("KRAPFLI_THREADS", "many"),
        ("KRAPFLI_JOBS", "-1"),
        ("KRAPFLI_MEMORY_LIMIT", "5T"),
    ] {
        let env = |name: &str| (name == var).then(|| OsString::from(value));
        let err = parse_args_env(&[OsString::from("in")], &env).unwrap_err();
        assert!(
            matches!(err, UsageError::InvalidEnv { var: v, .. } if v == var),
            "{var}: {err:?}"
        );
        assert!(err.to_string().contains(var));
        // A flag makes the variable irrelevant.
        let flag = match var {
            "KRAPFLI_EFFORT" => "--effort=1",
            "KRAPFLI_THREADS" => "--threads=1",
            "KRAPFLI_JOBS" => "--jobs=1",
            _ => "--memory-limit=1G",
        };
        let args = [OsString::from(flag), OsString::from("in")];
        assert!(parse_args_env(&args, &env).is_ok(), "{var}");
    }
    // Empty counts as unset.
    let empty = |_: &str| Some(OsString::new());
    assert!(parse_args_env(&[OsString::from("in")], &empty).is_ok());
}

#[test]
fn json_is_detected_before_parsing() {
    let args: Vec<OsString> = ["--bogus", "--json"].iter().map(OsString::from).collect();
    assert!(wants_json(&args));
    let args: Vec<OsString> = ["--", "--json"].iter().map(OsString::from).collect();
    assert!(!wants_json(&args));
}

#[test]
fn unknown_option_is_escaped() {
    match parse(&["--bogus\x1b[2J", "in"]) {
        Err(UsageError::UnknownOption { name, .. }) => {
            assert!(!name.contains('\x1b'));
            assert!(name.contains("bogus"));
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(matches!(
        parse(&["-z", "in"]),
        Err(UsageError::UnknownOption {
            suggestion: None,
            ..
        })
    ));
    assert_eq!(
        parse(&["--efort", "3", "in"]),
        Err(UsageError::UnknownOption {
            name: "--efort".into(),
            suggestion: Some("--effort")
        })
    );
    assert!(matches!(
        parse(&["-effort", "3", "in"]),
        Err(UsageError::UnknownOption {
            suggestion: Some("--effort"),
            ..
        })
    ));
}

#[test]
fn missing_values() {
    for flag in [
        "-o",
        "--effort",
        "--iterations",
        "--threads",
        "--time-limit",
        "--memory-limit",
        "--seed",
        "--stats-json",
        "--lgwin",
        "--jobs",
        "-j",
        "--min-size",
        "--color",
    ] {
        assert!(
            matches!(parse(&["in", flag]), Err(UsageError::MissingValue { .. })),
            "{flag}"
        );
    }
}

#[test]
fn invalid_values() {
    let bad: &[&[&str]] = &[
        &["--effort", "0", "in"],
        &["--effort", "-1", "in"],
        &["--effort", "abc", "in"],
        &["--effort", "99999999999", "in"],
        &["--effort", "1001", "in"],
        &["--effort", "4294967295", "in"],
        &["--iterations", "0", "in"],
        &["--threads", "0", "in"],
        &["--threads", "x", "in"],
        &["--seed", "-1", "in"],
        &["--seed", "", "in"],
        &["--time-limit", "-1", "in"],
        &["--time-limit", "nan", "in"],
        &["--time-limit", "inf", "in"],
        &["--time-limit", "abc", "in"],
        &["--memory-limit", "0", "in"],
        &["--memory-limit", "5T", "in"],
        &["--memory-limit", "", "in"],
        &["--lgwin", "9", "in"],
        &["--lgwin", "25", "in"],
        &["--lgwin", "x", "in"],
        &["--min-size", "0", "in"],
        &["--jobs", "x", "in"],
    ];
    for args in bad {
        assert!(
            matches!(parse(args), Err(UsageError::InvalidValue { .. })),
            "{args:?}: {:?}",
            parse(args)
        );
    }
}

#[test]
fn flag_with_value_is_rejected() {
    assert!(matches!(
        parse(&["--force=yes", "in"]),
        Err(UsageError::UnexpectedValue("--force"))
    ));
}

#[test]
fn stdout_conflicts_with_output() {
    assert!(matches!(
        parse(&["-c", "-o", "x.br", "in"]),
        Err(UsageError::Conflict(_))
    ));
}

#[test]
fn time_limit_zero_is_valid() {
    assert_eq!(
        opts(&["--time-limit", "0", "in"]).time_limit,
        Some(Duration::ZERO)
    );
}

#[cfg(unix)]
#[test]
fn non_utf8_path_is_a_positional() {
    use std::os::unix::ffi::OsStringExt;
    let weird = OsString::from_vec(vec![b'a', 0xff, b'b']);
    match parse_args(std::slice::from_ref(&weird)) {
        Ok(Command::Run(o)) => assert_eq!(o.inputs, [InputSpec::Path(weird)]),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn error_messages_never_echo_values() {
    let e = parse(&["--effort", "SECRET\x1b", "in"]).unwrap_err();
    assert!(!e.to_string().contains("SECRET"));
}

#[test]
fn color_accepts_each_of_its_words() {
    assert_eq!(opts(&["--color", "auto", "in"]).color, ColorChoice::Auto);
    assert_eq!(
        opts(&["--color", "always", "in"]).color,
        ColorChoice::Always
    );
    assert_eq!(opts(&["--color=never", "in"]).color, ColorChoice::Never);
    assert_eq!(opts(&["--no-color", "in"]).color, ColorChoice::Never);
    assert_eq!(opts(&["in"]).color, ColorChoice::Auto);
}

#[test]
fn help_synopsis_pairs_the_short_and_long_names_with_the_value_placeholder() {
    let synopsis = |long| spec::by_long(long).unwrap().synopsis();
    assert_eq!(synopsis("--output"), "-o, --output FILE");
    assert_eq!(synopsis("--stdout"), "-c, --stdout");
    assert_eq!(synopsis("--effort"), "    --effort N");
    assert_eq!(synopsis("--skip-existing"), "    --skip-existing");
}
