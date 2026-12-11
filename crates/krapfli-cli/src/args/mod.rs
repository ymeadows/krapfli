//! Hand-written command-line argument parsing.

use crate::error::UsageError;
use crate::escape::escape_str;
use crate::size::parse_size;
use std::ffi::OsString;
use std::time::Duration;

/// Where the input comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputSpec {
    /// Standard input (`-`).
    Stdin,
    /// A file.
    Path(OsString),
}

/// Where the compressed output goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputSpec {
    /// The default: input name plus `.br`, or standard output for standard input.
    Default,
    /// Standard output (`-c`).
    Stdout,
    /// An explicit file (`-o`).
    Path(OsString),
}

/// Where machine-readable statistics go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatsTarget {
    /// Standard output (`-`).
    Stdout,
    /// A file.
    Path(OsString),
}

/// Parsed options for a compression run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Input source.
    pub input: InputSpec,
    /// Output destination.
    pub output: OutputSpec,
    /// Replace an existing output file.
    pub force: bool,
    /// Effort level (positive).
    pub effort: u32,
    /// Optimizer passes per candidate; `None` derives it from the effort.
    pub iterations: Option<u32>,
    /// Worker threads; `None` picks a default.
    pub threads: Option<usize>,
    /// Stop starting new work after this long.
    pub time_limit: Option<Duration>,
    /// Memory budget in bytes.
    pub memory_limit: Option<u64>,
    /// Seed for randomized decisions.
    pub seed: u64,
    /// Treat the input as a Brotli stream to recompress.
    pub recompress: bool,
    /// Print per-candidate statistics to standard error.
    pub verbose: bool,
    /// Machine-readable statistics destination.
    pub stats_json: Option<StatsTarget>,
    /// Upper bound on the window size exponent.
    pub lgwin: Option<u8>,
}

impl Options {
    fn new(input: InputSpec) -> Self {
        Self {
            input,
            output: OutputSpec::Default,
            force: false,
            effort: DEFAULT_EFFORT,
            iterations: None,
            threads: None,
            time_limit: None,
            memory_limit: None,
            seed: 0,
            recompress: false,
            verbose: false,
            stats_json: None,
            lgwin: None,
        }
    }

    /// Whether the compressed data goes to standard output.
    #[must_use]
    pub fn writes_to_stdout(&self) -> bool {
        match self.output {
            OutputSpec::Stdout => true,
            OutputSpec::Default => self.input == InputSpec::Stdin,
            OutputSpec::Path(_) => false,
        }
    }
}

/// The effort level used when `--effort` is not given.
pub const DEFAULT_EFFORT: u32 = 10;

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Compress or recompress.
    Run(Box<Options>),
    /// Print usage and exit.
    Help,
    /// Print the version and exit.
    Version,
}

/// Accumulated state while scanning arguments.
#[derive(Default)]
struct Draft {
    input: Option<InputSpec>,
    output: Option<OutputSpec>,
    force: bool,
    effort: Option<u32>,
    iterations: Option<u32>,
    threads: Option<usize>,
    time_limit: Option<Duration>,
    memory_limit: Option<u64>,
    seed: u64,
    recompress: bool,
    verbose: bool,
    stats_json: Option<StatsTarget>,
    lgwin: Option<u8>,
}

/// Parses the arguments after the program name.
///
/// # Errors
///
/// Returns a [`UsageError`] for unknown options, missing or invalid values,
/// a missing or repeated input, and conflicting options.
pub fn parse_args(args: &[OsString]) -> Result<Command, UsageError> {
    let mut draft = Draft::default();
    let mut iter = args.iter();
    let mut options_done = false;
    while let Some(arg) = iter.next() {
        let text = arg.to_str().filter(|t| !options_done && is_option(t));
        let Some(text) = text else {
            draft.set_input(arg)?;
            continue;
        };
        if text == "--" {
            options_done = true;
            continue;
        }
        let (name, inline) = match text.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v)),
            _ => (text, None),
        };
        match apply(&mut draft, name, inline, &mut iter)? {
            Flow::Continue => {}
            Flow::Help => return Ok(Command::Help),
            Flow::Version => return Ok(Command::Version),
        }
    }
    draft.finish().map(|o| Command::Run(Box::new(o)))
}

fn is_option(text: &str) -> bool {
    text.starts_with('-') && text != "-"
}

enum Flow {
    Continue,
    Help,
    Version,
}

impl Draft {
    fn set_input(&mut self, arg: &OsString) -> Result<(), UsageError> {
        if self.input.is_some() {
            return Err(UsageError::MultipleInputs);
        }
        self.input = Some(if arg.to_str() == Some("-") {
            InputSpec::Stdin
        } else {
            InputSpec::Path(arg.clone())
        });
        Ok(())
    }

    fn set_output(&mut self, spec: OutputSpec) -> Result<(), UsageError> {
        if self.output.is_some() {
            return Err(UsageError::Conflict(
                "give only one of -o and --stdout, and only once",
            ));
        }
        self.output = Some(spec);
        Ok(())
    }

    fn finish(self) -> Result<Options, UsageError> {
        let input = self.input.ok_or(UsageError::MissingInput)?;
        let mut opts = Options::new(input);
        opts.output = self.output.unwrap_or(OutputSpec::Default);
        opts.force = self.force;
        opts.effort = self.effort.unwrap_or(DEFAULT_EFFORT);
        opts.iterations = self.iterations;
        opts.threads = self.threads;
        opts.time_limit = self.time_limit;
        opts.memory_limit = self.memory_limit;
        opts.seed = self.seed;
        opts.recompress = self.recompress;
        opts.verbose = self.verbose;
        opts.stats_json = self.stats_json;
        opts.lgwin = self.lgwin;
        if opts.stats_json == Some(StatsTarget::Stdout) && opts.writes_to_stdout() {
            return Err(UsageError::Conflict(
                "--stats-json - cannot be used while compressed data goes to standard output",
            ));
        }
        if let (Some(StatsTarget::Path(s)), OutputSpec::Path(o)) = (&opts.stats_json, &opts.output)
            && s == o
        {
            return Err(UsageError::Conflict(
                "--stats-json and -o name the same file",
            ));
        }
        Ok(opts)
    }
}

/// Handles one option; `iter` supplies a following value when needed.
fn apply<'a>(
    draft: &mut Draft,
    name: &str,
    inline: Option<&str>,
    iter: &mut impl Iterator<Item = &'a OsString>,
) -> Result<Flow, UsageError> {
    if let Some(flow) = apply_flag(draft, name, inline)? {
        return Ok(flow);
    }
    let option =
        value_option_name(name).ok_or_else(|| UsageError::UnknownOption(escape_str(name)))?;
    let value: OsString = match inline {
        Some(v) => OsString::from(v),
        None => iter
            .next()
            .cloned()
            .ok_or(UsageError::MissingValue(option))?,
    };
    apply_value(draft, option, value)?;
    Ok(Flow::Continue)
}

/// Options that take no value. Returns `None` if `name` is not one of them.
fn apply_flag(
    draft: &mut Draft,
    name: &str,
    inline: Option<&str>,
) -> Result<Option<Flow>, UsageError> {
    let (canonical, flow) = match name {
        "-h" | "--help" => ("--help", Flow::Help),
        "-V" | "--version" => ("--version", Flow::Version),
        "-c" | "--stdout" => {
            draft.set_output(OutputSpec::Stdout)?;
            ("--stdout", Flow::Continue)
        }
        "-f" | "--force" => {
            draft.force = true;
            ("--force", Flow::Continue)
        }
        "--recompress" => {
            draft.recompress = true;
            ("--recompress", Flow::Continue)
        }
        "-v" | "--verbose" => {
            draft.verbose = true;
            ("--verbose", Flow::Continue)
        }
        _ => return Ok(None),
    };
    if inline.is_some() {
        return Err(UsageError::UnexpectedValue(canonical));
    }
    Ok(Some(flow))
}

fn value_option_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "-o" | "--output" => "--output",
        "--effort" => "--effort",
        "--iterations" => "--iterations",
        "--threads" => "--threads",
        "--time-limit" => "--time-limit",
        "--memory-limit" => "--memory-limit",
        "--seed" => "--seed",
        "--stats-json" => "--stats-json",
        "--lgwin" => "--lgwin",
        _ => return None,
    })
}

fn apply_value(draft: &mut Draft, option: &'static str, value: OsString) -> Result<(), UsageError> {
    match option {
        "--output" => draft.set_output(OutputSpec::Path(value))?,
        "--stats-json" => {
            draft.stats_json = Some(if value == "-" {
                StatsTarget::Stdout
            } else {
                StatsTarget::Path(value)
            });
        }
        _ => {
            let text = value.to_str().ok_or(UsageError::InvalidValue {
                option,
                reason: "value is not valid UTF-8",
            })?;
            apply_text_value(draft, option, text)?;
        }
    }
    Ok(())
}

fn apply_text_value(draft: &mut Draft, option: &'static str, text: &str) -> Result<(), UsageError> {
    match option {
        "--effort" => draft.effort = Some(positive(option, text)?),
        "--iterations" => draft.iterations = Some(positive(option, text)?),
        "--threads" => {
            let n: u32 = positive(option, text)?;
            draft.threads = Some(usize::try_from(n).map_err(|_| invalid(option, "too large"))?);
        }
        "--seed" => {
            draft.seed = text
                .parse()
                .map_err(|_| invalid(option, "expected an unsigned integer"))?;
        }
        "--memory-limit" => {
            draft.memory_limit = Some(parse_size(text).map_err(|e| invalid(option, e.reason()))?);
        }
        "--time-limit" => draft.time_limit = Some(parse_seconds(option, text)?),
        _ => {
            let n: u8 = text
                .parse()
                .map_err(|_| invalid(option, "expected an integer from 10 to 24"))?;
            if !(10..=24).contains(&n) {
                return Err(invalid(option, "must be from 10 to 24"));
            }
            draft.lgwin = Some(n);
        }
    }
    Ok(())
}

fn invalid(option: &'static str, reason: &'static str) -> UsageError {
    UsageError::InvalidValue { option, reason }
}

fn positive(option: &'static str, text: &str) -> Result<u32, UsageError> {
    let n: u32 = text
        .parse()
        .map_err(|_| invalid(option, "expected a positive integer"))?;
    if n == 0 {
        return Err(invalid(option, "must be at least 1"));
    }
    Ok(n)
}

fn parse_seconds(option: &'static str, text: &str) -> Result<Duration, UsageError> {
    let secs: f64 = text
        .parse()
        .map_err(|_| invalid(option, "expected a number of seconds"))?;
    Duration::try_from_secs_f64(secs)
        .map_err(|_| invalid(option, "must be a finite number of seconds, zero or more"))
}

#[cfg(test)]
mod tests;
