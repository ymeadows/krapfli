//! Typed errors for the command-line tool.
//!
//! Messages never contain raw untrusted bytes: paths are escaped before they
//! are stored, and option values are never echoed.

use std::fmt;
use std::io;

/// Exit code for runtime failures.
pub const EXIT_RUNTIME: u8 = 1;
/// Exit code for usage errors.
pub const EXIT_USAGE: u8 = 2;

/// A command-line usage error (exit code 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageError {
    /// An option that does not exist; the text is already escaped.
    UnknownOption(String),
    /// An option that needs a value had none.
    MissingValue(&'static str),
    /// An option value was rejected.
    InvalidValue {
        /// The option name.
        option: &'static str,
        /// A fixed description of the problem.
        reason: &'static str,
    },
    /// An option that takes no value was given one.
    UnexpectedValue(&'static str),
    /// No input file was given.
    MissingInput,
    /// More than one input file was given.
    MultipleInputs,
    /// Two options cannot be combined.
    Conflict(&'static str),
    /// Compressed data would be written to a terminal.
    TerminalOutput,
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOption(name) => write!(f, "unknown option '{name}'"),
            Self::MissingValue(opt) => write!(f, "option {opt} needs a value"),
            Self::InvalidValue { option, reason } => {
                write!(f, "invalid value for {option}: {reason}")
            }
            Self::UnexpectedValue(opt) => write!(f, "option {opt} does not take a value"),
            Self::MissingInput => f.write_str("no input file given (use '-' for standard input)"),
            Self::MultipleInputs => f.write_str("more than one input file given"),
            Self::Conflict(what) => f.write_str(what),
            Self::TerminalOutput => f.write_str(
                "refusing to write compressed data to a terminal (use -o FILE or redirect output)",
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
    /// The output would overwrite or alias the input.
    SameFile {
        /// The escaped output path.
        output: String,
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
        /// A fixed description.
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
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io {
                action,
                path: Some(path),
                source,
            } => write!(f, "cannot {action} '{path}': {source}"),
            Self::Io {
                action,
                path: None,
                source,
            } => write!(f, "cannot {action}: {source}"),
            Self::NotRegular { path } => write!(f, "'{path}' is not a regular file"),
            Self::SameFile { output } => {
                write!(f, "output '{output}' is the same file as the input")
            }
            Self::OutputExists { path } => {
                write!(
                    f,
                    "output '{path}' already exists (use --force to replace it)"
                )
            }
            Self::OutputUnsafe { path, reason } => write!(f, "output '{path}': {reason}"),
            Self::InputTooLarge { limit } => {
                write!(
                    f,
                    "input is larger than the supported maximum of {limit} bytes"
                )
            }
            Self::MemoryLimit { needed, limit } => write!(
                f,
                "estimated working set of {needed} bytes exceeds --memory-limit of {limit} bytes"
            ),
            Self::InvalidStream(e) => write!(f, "invalid or oversized brotli stream: {e}"),
            Self::OutOfMemory => f.write_str("out of memory while reading input"),
            Self::NoCandidate => f.write_str("no verified candidate could be produced"),
            Self::Worker(what) => f.write_str(what),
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
