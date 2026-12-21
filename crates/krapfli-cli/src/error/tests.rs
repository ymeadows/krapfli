#![allow(
// SPDX-License-Identifier: MIT
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::*;
use std::error::Error as _;

fn io_err(kind: io::ErrorKind) -> io::Error {
    io::Error::new(kind, "gone")
}

#[test]
fn usage_messages_say_what_to_do() {
    let cases: Vec<(UsageError, &str, &str)> = Vec::from([
        (
            UsageError::UnknownOption {
                name: "--efort".into(),
                suggestion: Some("--effort"),
            },
            "unknown option '--efort'; did you mean '--effort'?",
            "unknown_option",
        ),
        (
            UsageError::UnknownOption {
                name: "--x".into(),
                suggestion: None,
            },
            "unknown option '--x'; 'krapfli --help' lists every option",
            "unknown_option",
        ),
        (
            UsageError::MissingValue {
                option: "--effort",
                placeholder: "N",
            },
            "option --effort needs a value (--effort N)",
            "missing_value",
        ),
        (
            UsageError::InvalidValue {
                option: "--effort",
                reason: "too big",
            },
            "invalid value for --effort: too big",
            "invalid_value",
        ),
        (
            UsageError::InvalidEnv {
                var: "KRAPFLI_JOBS",
                reason: "must be at least 1",
            },
            "invalid value in environment variable KRAPFLI_JOBS: must be at least 1; fix or unset it",
            "invalid_env",
        ),
        (
            UsageError::UnexpectedValue("--force"),
            "option --force does not take a value",
            "unexpected_value",
        ),
        (
            UsageError::MissingInput,
            "no input file given; name one or more files, a directory with -r, or '-' for standard input",
            "missing_input",
        ),
        (
            UsageError::Conflict("a with b"),
            "a with b",
            "conflicting_options",
        ),
        (
            UsageError::TerminalOutput,
            "refusing to write compressed data to a terminal; redirect standard output or use -o FILE",
            "terminal_output",
        ),
    ]);
    for (error, text, code) in cases {
        assert_eq!(error.to_string(), text);
        assert_eq!(error.code(), code);
        let cli = CliError::from(error);
        assert_eq!(cli.exit_code(), EXIT_USAGE);
        assert_eq!(cli.code(), code);
        assert_eq!(cli.to_string(), text);
    }
}

#[test]
fn io_messages_are_plain_and_have_hints() {
    let missing = RunError::io(
        "open input",
        Some("a".into()),
        io_err(io::ErrorKind::NotFound),
    );
    assert_eq!(
        missing.to_string(),
        "cannot open input 'a': no such file or directory; check the path"
    );
    assert_eq!(missing.code(), "not_found");
    let denied = RunError::io("create", None, io_err(io::ErrorKind::PermissionDenied));
    assert_eq!(
        denied.to_string(),
        "cannot create: permission denied; check the file and directory permissions"
    );
    assert_eq!(denied.code(), "permission_denied");
    let os = io::Error::from_raw_os_error(5);
    assert!(!io_text(&os).contains("os error"), "{}", io_text(&os));
    let other = RunError::io("read", None, io_err(io::ErrorKind::Other));
    assert_eq!(other.to_string(), "cannot read: gone");
    assert_eq!(other.code(), "io_error");
    for kind in [
        io::ErrorKind::AlreadyExists,
        io::ErrorKind::StorageFull,
        io::ErrorKind::ReadOnlyFilesystem,
    ] {
        assert_ne!(io_text(&io_err(kind)).len(), 0);
    }
}

#[test]
fn run_messages() {
    let cases: Vec<(RunError, &str, &str)> = Vec::from([
        (
            RunError::NotRegular { path: "p".into() },
            "'p' is not a regular file; krapfli compresses regular files only",
            "not_regular_file",
        ),
        (
            RunError::IsDirectory { path: "d".into() },
            "'d' is a directory; pass -r to compress the files in it",
            "is_directory",
        ),
        (
            RunError::SameFile { output: "o".into() },
            "output 'o' is the same file as the input; choose another output name",
            "same_file",
        ),
        (
            RunError::OutputExists { path: "o".into() },
            "output 'o' already exists; pass --force to replace it",
            "output_exists",
        ),
        (
            RunError::OutputUnsafe {
                path: "o".into(),
                reason: "is a symbolic link",
            },
            "refusing to write output 'o' because it is a symbolic link; remove it or choose another output name",
            "output_unsafe",
        ),
        (
            RunError::InputTooLarge { limit: 7 },
            "input is larger than the limit of 7 bytes (set by --memory-limit or the built-in maximum)",
            "input_too_large",
        ),
        (
            RunError::MemoryLimit {
                needed: 9,
                limit: 3,
            },
            "estimated working set of 9 bytes exceeds --memory-limit of 3 bytes; raise the limit or lower --jobs",
            "memory_limit",
        ),
        (
            RunError::OutOfMemory,
            "out of memory while reading the input; lower --jobs or free memory",
            "out_of_memory",
        ),
        (
            RunError::Interrupted,
            "interrupted before the output was written",
            "interrupted",
        ),
    ]);
    for (error, text, code) in cases {
        assert_eq!(error.to_string(), text);
        assert_eq!(error.code(), code);
        let cli = CliError::from(error);
        assert_eq!(cli.exit_code(), EXIT_RUNTIME);
        assert!(cli.source().is_none());
    }
    let stream = RunError::InvalidStream(krapfli::Error::Truncated);
    assert!(
        stream
            .to_string()
            .starts_with("invalid or oversized Brotli stream: ")
    );
    assert_eq!(stream.code(), "invalid_stream");
    for bug in [RunError::NoCandidate, RunError::Worker("worker died")] {
        assert!(bug.to_string().contains(ISSUES_URL));
        assert_eq!(bug.code(), "internal");
    }
}

#[test]
fn sources_and_codes() {
    assert_eq!(
        RunError::io("open", None, io_err(io::ErrorKind::NotFound))
            .source()
            .unwrap()
            .to_string(),
        "gone"
    );
    let stream = RunError::InvalidStream(krapfli::Error::TrailingData);
    assert_eq!(
        stream.source().unwrap().to_string(),
        krapfli::Error::TrailingData.to_string()
    );
    assert!(RunError::OutOfMemory.source().is_none());
    assert_eq!(
        (EXIT_RUNTIME, EXIT_USAGE, EXIT_SIGINT, EXIT_SIGTERM),
        (1, 2, 130, 143)
    );
}

#[test]
fn race_and_alias_messages() {
    let cases: Vec<(RunError, &str, &str)> = Vec::from([
        (
            RunError::OtherInput { output: "o".into() },
            "output 'o' is another input of this run; krapfli never replaces an input, so choose \
             another output name or leave that file out",
            "same_file",
        ),
        (
            RunError::StdoutIsInput { input: "i".into() },
            "standard output is the input file 'i'; writing there would change the input, so \
             redirect standard output to another file",
            "same_file",
        ),
        (
            RunError::Changed { path: "p".into() },
            "'p' was replaced or moved after krapfli found it (a file or directory on its path \
             changed); it was not compressed, so check the directory and retry",
            "input_changed",
        ),
        (
            RunError::NoExclusiveCreate { path: "o".into() },
            "cannot create output 'o' safely: this file system supports neither hard links nor \
             an exclusive rename, so a file created meanwhile could be replaced; pass --force to \
             replace any existing file",
            "io_error",
        ),
    ]);
    for (error, text, code) in cases {
        assert_eq!(error.to_string(), text);
        assert_eq!(error.code(), code);
    }
}

#[test]
fn common_io_errors_have_plain_words_and_hints() {
    let text = |kind| io_text(&io_err(kind));
    assert_eq!(text(io::ErrorKind::AlreadyExists), "it already exists");
    assert_eq!(
        text(io::ErrorKind::StorageFull),
        "no space left on the device"
    );
    assert_eq!(
        text(io::ErrorKind::ReadOnlyFilesystem),
        "the file system is read-only"
    );
    let full = RunError::io("write", None, io_err(io::ErrorKind::StorageFull));
    assert_eq!(
        full.to_string(),
        "cannot write: no space left on the device; free some space and retry"
    );
    let exists = RunError::io("create", None, io_err(io::ErrorKind::AlreadyExists));
    assert_eq!(exists.to_string(), "cannot create: it already exists");
}
