#![allow(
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
    assert_eq!(o.input, InputSpec::Path("in.js".into()));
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
    assert!(!o.writes_to_stdout());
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
    assert_eq!(o.input, InputSpec::Stdin);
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
    assert_eq!(parse(&["-V"]), Ok(Command::Version));
    assert_eq!(parse(&["x", "--version"]), Ok(Command::Version));
    assert!(matches!(
        parse(&["--help=1"]),
        Err(UsageError::UnexpectedValue(_))
    ));
}

#[test]
fn double_dash_ends_options() {
    let o = opts(&["--", "-weird-name"]);
    assert_eq!(o.input, InputSpec::Path("-weird-name".into()));
    assert!(matches!(
        parse(&["--", "a", "b"]),
        Err(UsageError::MultipleInputs)
    ));
}

#[test]
fn missing_input_and_extra_input() {
    assert_eq!(parse(&[]), Err(UsageError::MissingInput));
    assert_eq!(parse(&["-f"]), Err(UsageError::MissingInput));
    assert_eq!(parse(&["a", "b"]), Err(UsageError::MultipleInputs));
}

#[test]
fn unknown_option_is_escaped() {
    match parse(&["--bogus\x1b[2J", "in"]) {
        Err(UsageError::UnknownOption(text)) => {
            assert!(!text.contains('\x1b'));
            assert!(text.contains("bogus"));
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(matches!(
        parse(&["-z", "in"]),
        Err(UsageError::UnknownOption(_))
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
    ] {
        assert!(
            matches!(parse(&["in", flag]), Err(UsageError::MissingValue(_))),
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
        Err(UsageError::UnexpectedValue(_))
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
        Ok(Command::Run(o)) => assert_eq!(o.input, InputSpec::Path(weird)),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn error_messages_never_echo_values() {
    let e = parse(&["--effort", "SECRET\x1b", "in"]).unwrap_err();
    assert!(!e.to_string().contains("SECRET"));
}
