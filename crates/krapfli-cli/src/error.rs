// SPDX-License-Identifier: MIT
//! Typed errors for the command-line tool.
//!
//! Every message says what failed, why, and what to do next. Messages never
//! contain raw untrusted bytes: paths are escaped before they are stored, and
//! option values are never echoed. Each error also has a stable
//! machine-readable code for `--json` (see `docs/CLI.md`).

use std::fmt;
use std::io;

/// Exit code for runtime failures (including a batch where any file failed).
pub const EXIT_RUNTIME: u8 = 1;
/// Exit code for usage errors.
pub const EXIT_USAGE: u8 = 2;
/// Exit code after SIGHUP (128 + 1), for example when the terminal closes.
pub const EXIT_SIGHUP: u8 = 129;
/// Exit code after SIGINT (128 + 2).
pub const EXIT_SIGINT: u8 = 130;
/// Exit code after SIGTERM (128 + 15).
pub const EXIT_SIGTERM: u8 = 143;

/// Where to report bugs.
pub const ISSUES_URL: &str = "https://github.com/ymeadows/krapfli/issues";

/// A command-line usage error (exit code 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageError {
    /// An option that does not exist; the text is already escaped.
    UnknownOption {
        /// The escaped option as typed.
        name: String,
        /// The nearest valid long option (without dashes), if any is close.
        suggestion: Option<&'static str>,
    },
    /// An option that needs a value had none.
    MissingValue {
        /// The option.
        option: &'static str,
        /// Its value placeholder, for example `N`.
        placeholder: &'static str,
    },
    /// An option value was rejected.
    InvalidValue {
        /// The option name.
        option: &'static str,
        /// A fixed description of the problem.
        reason: &'static str,
    },
    /// An environment variable that supplies a default has an invalid value.
    InvalidEnv {
        /// The variable.
        var: &'static str,
        /// A fixed description of the problem.
        reason: &'static str,
    },
    /// An option that takes no value was given one.
    UnexpectedValue(&'static str),
    /// No input file was given.
    MissingInput,
    /// Two options, or an option and the inputs, cannot be combined.
    Conflict(&'static str),
    /// Compressed data would be written to a terminal.
    TerminalOutput,
}

impl UsageError {
    /// The stable machine-readable code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnknownOption { .. } => "unknown_option",
            Self::MissingValue { .. } => "missing_value",
            Self::InvalidValue { .. } => "invalid_value",
            Self::InvalidEnv { .. } => "invalid_env",
            Self::UnexpectedValue(_) => "unexpected_value",
            Self::MissingInput => "missing_input",
            Self::Conflict(_) => "conflicting_options",
            Self::TerminalOutput => "terminal_output",
        }
    }
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOption {
                name,
                suggestion: Some(s),
            } => write!(f, "unknown option '{name}'; did you mean '{s}'?"),
            Self::UnknownOption {
                name,
                suggestion: None,
            } => write!(f, "unknown option '{name}'; 'krapfli --help' lists every option"),
            Self::MissingValue {
                option,
                placeholder,
            } => write!(f, "option {option} needs a value ({option} {placeholder})"),
            Self::InvalidValue { option, reason } => {
                write!(f, "invalid value for {option}: {reason}")
            }
            Self::InvalidEnv { var, reason } => write!(
                f,
                "invalid value in environment variable {var}: {reason}; fix or unset it"
            ),
            Self::UnexpectedValue(opt) => write!(f, "option {opt} does not take a value"),
            Self::MissingInput => f.write_str(
                "no input file given; name one or more files, a directory with -r, or '-' for standard input",
            ),
            Self::Conflict(what) => f.write_str(what),
            Self::TerminalOutput => f.write_str(
                "refusing to write compressed data to a terminal; redirect standard output or use -o FILE",
            ),
        }
    }
}

impl std::error::Error for UsageError {}

/// A runtime failure (exit code 1).
#[derive(Debug)]
pub enum RunError {
    /// An I/O operation failed.
    Io {
        /// What was being attempted.
        action: &'static str,
        /// The escaped path involved, if any.
        path: Option<String>,
        /// The underlying error.
        source: io::Error,
    },
    /// A path that must be a regular file is not.
    NotRegular {
        /// The escaped path.
        path: String,
    },
    /// A directory was given without `--recursive`.
    IsDirectory {
        /// The escaped path.
        path: String,
    },
    /// The output would overwrite or alias the input.
    SameFile {
        /// The escaped output path.
        output: String,
    },
    /// The output would replace another input of the same run.
    OtherInput {
        /// The escaped output path.
        output: String,
    },
    /// Standard output is a file that is an input of the run.
    StdoutIsInput {
        /// The escaped input path (or "(standard input)").
        input: String,
    },
    /// A file or directory found by `--recursive` was replaced or moved
    /// after the walk.
    Changed {
        /// The escaped input path.
        path: String,
    },
    /// The output cannot be created without risking replacing a file that
    /// appeared meanwhile: the file system has neither hard links nor an
    /// atomic no-replace rename.
    NoExclusiveCreate {
        /// The escaped output path.
        path: String,
    },
    /// The output exists and `--force` was not given.
    OutputExists {
        /// The escaped output path.
        path: String,
    },
    /// The output path is unsafe to replace.
    OutputUnsafe {
        /// The escaped output path.
        path: String,
        /// A fixed description, completing "it ...".
        reason: &'static str,
    },
    /// The input is larger than the supported maximum.
    InputTooLarge {
        /// The maximum number of bytes.
        limit: u64,
    },
    /// The estimated working set exceeds `--memory-limit`.
    MemoryLimit {
        /// Estimated bytes needed.
        needed: u64,
        /// Configured limit.
        limit: u64,
    },
    /// The input is not a valid (or acceptable) Brotli stream.
    InvalidStream(krapfli::Error),
    /// Allocation failed while reading the input.
    OutOfMemory,
    /// No candidate survived verification.
    NoCandidate,
    /// A worker thread could not be started or panicked.
    Worker(&'static str),
    /// The run was interrupted before this file was written.
    Interrupted,
}

impl RunError {
    /// Builds an [`RunError::Io`] with an optional escaped path.
    #[must_use]
    pub fn io(action: &'static str, path: Option<String>, source: io::Error) -> Self {
        Self::Io {
            action,
            path,
            source,
        }
    }

    /// The stable machine-readable code.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io { source, .. } => match source.kind() {
                io::ErrorKind::NotFound => "not_found",
                io::ErrorKind::PermissionDenied => "permission_denied",
                _ => "io_error",
            },
            Self::NotRegular { .. } => "not_regular_file",
            Self::IsDirectory { .. } => "is_directory",
            Self::SameFile { .. } | Self::OtherInput { .. } | Self::StdoutIsInput { .. } => {
                "same_file"
            }
            Self::Changed { .. } => "input_changed",
            Self::NoExclusiveCreate { .. } => "io_error",
            Self::OutputExists { .. } => "output_exists",
            Self::OutputUnsafe { .. } => "output_unsafe",
            Self::InputTooLarge { .. } => "input_too_large",
            Self::MemoryLimit { .. } => "memory_limit",
            Self::InvalidStream(_) => "invalid_stream",
            Self::OutOfMemory => "out_of_memory",
            Self::NoCandidate | Self::Worker(_) => "internal",
            Self::Interrupted => "interrupted",
        }
    }
}

impl From<krapfli_encoder::EncodeError> for RunError {
    fn from(error: krapfli_encoder::EncodeError) -> Self {
        match error {
            krapfli_encoder::EncodeError::NoCandidate => Self::NoCandidate,
            krapfli_encoder::EncodeError::Worker(what) => Self::Worker(what),
        }
    }
}

/// An I/O error in plain words, without the `(os error N)` suffix.
#[must_use]
pub fn io_text(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::NotFound => "no such file or directory".to_string(),
        io::ErrorKind::PermissionDenied => "permission denied".to_string(),
        io::ErrorKind::AlreadyExists => "it already exists".to_string(),
        io::ErrorKind::StorageFull => "no space left on the device".to_string(),
        io::ErrorKind::ReadOnlyFilesystem => "the file system is read-only".to_string(),
        _ => {
            let text = e.to_string();
            match text.split_once(" (os error") {
                Some((head, _)) => head.to_lowercase(),
                None => text,
            }
        }
    }
}

fn io_hint(e: &io::Error) -> &'static str {
    match e.kind() {
        io::ErrorKind::NotFound => "; check the path",
        io::ErrorKind::PermissionDenied => "; check the file and directory permissions",
        io::ErrorKind::StorageFull => "; free some space and retry",
        _ => "",
    }
}

impl RunError {
    /// The messages of the errors that guard against swapped files and
    /// outputs that would replace an input.
    fn fmt_race(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OtherInput { output } => write!(
                f,
                "output '{output}' is another input of this run; krapfli never replaces an input, \
                 so choose another output name or leave that file out"
            ),
            Self::StdoutIsInput { input } => write!(
                f,
                "standard output is the input file '{input}'; writing there would change the \
                 input, so redirect standard output to another file"
            ),
            Self::Changed { path } => write!(
                f,
                "'{path}' was replaced or moved after krapfli found it (a file or directory on \
                 its path changed); it was not compressed, so check the directory and retry"
            ),
            Self::NoExclusiveCreate { path } => write!(
                f,
                "cannot create output '{path}' safely: this file system supports neither hard \
                 links nor an exclusive rename, so a file created meanwhile could be replaced; \
                 pass --force to replace any existing file"
            ),
            _ => Ok(()),
        }
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io {
                action,
                path,
                source,
            } => {
                let at = path
                    .as_ref()
                    .map_or_else(String::new, |p| format!(" '{p}'"));
                write!(
                    f,
                    "cannot {action}{at}: {}{}",
                    io_text(source),
                    io_hint(source)
                )
            }
            Self::NotRegular { path } => write!(
                f,
                "'{path}' is not a regular file; krapfli compresses regular files only"
            ),
            Self::IsDirectory { path } => write!(
                f,
                "'{path}' is a directory; pass -r to compress the files in it"
            ),
            Self::SameFile { output } => write!(
                f,
                "output '{output}' is the same file as the input; choose another output name"
            ),
            Self::OtherInput { .. }
            | Self::StdoutIsInput { .. }
            | Self::Changed { .. }
            | Self::NoExclusiveCreate { .. } => self.fmt_race(f),
            Self::OutputExists { path } => {
                write!(
                    f,
                    "output '{path}' already exists; pass --force to replace it"
                )
            }
            Self::OutputUnsafe { path, reason } => write!(
                f,
                "refusing to write output '{path}' because it {reason}; remove it or choose another output name"
            ),
            Self::InputTooLarge { limit } => write!(
                f,
                "input is larger than the limit of {limit} bytes (set by --memory-limit or the built-in maximum)"
            ),
            Self::MemoryLimit { needed, limit } => write!(
                f,
                "estimated working set of {needed} bytes exceeds --memory-limit of {limit} bytes; \
                 raise the limit or lower --jobs"
            ),
            Self::InvalidStream(e) => write!(
                f,
                "invalid or oversized Brotli stream: {e}; --recompress needs a complete .br file \
                 that fits --memory-limit"
            ),
            Self::OutOfMemory => {
                f.write_str("out of memory while reading the input; lower --jobs or free memory")
            }
            Self::NoCandidate => write!(
                f,
                "no verified candidate could be produced; this is a bug, please report it at {ISSUES_URL}"
            ),
            Self::Worker(what) => write!(f, "{what}; please report this at {ISSUES_URL}"),
            Self::Interrupted => f.write_str("interrupted before the output was written"),
        }
    }
}

impl std::error::Error for RunError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::InvalidStream(e) => Some(e),
            _ => None,
        }
    }
}

/// Any failure of a command-line invocation.
#[derive(Debug)]
pub enum CliError {
    /// A usage error.
    Usage(UsageError),
    /// A runtime error.
    Run(RunError),
}

impl CliError {
    /// The process exit code for this error.
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) => EXIT_USAGE,
            Self::Run(_) => EXIT_RUNTIME,
        }
    }

    /// The stable machine-readable code.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Usage(e) => e.code(),
            Self::Run(e) => e.code(),
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(e) => e.fmt(f),
            Self::Run(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for CliError {}

impl From<UsageError> for CliError {
    fn from(e: UsageError) -> Self {
        Self::Usage(e)
    }
}

impl From<RunError> for CliError {
    fn from(e: RunError) -> Self {
        Self::Run(e)
    }
}

#[cfg(test)]
mod tests;
