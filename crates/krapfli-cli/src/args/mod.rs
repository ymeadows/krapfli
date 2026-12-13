//! Hand-written command-line argument parsing, driven by the option table in
//! [`spec`].
//!
//! Accepted forms: `--name value`, `--name=value`, `-o value`, `-ovalue`,
//! combined short flags (`-fc`), `--` to end options, and `-` for standard
//! input. `-h`/`--help` anywhere on the line prints help. Environment
//! variables supply defaults for a few options; flags always win.

mod env;
pub mod spec;
pub mod suggest;

use crate::error::UsageError;
use crate::escape::escape_str;
use crate::size::parse_size;
pub use env::{Env, no_env};
use spec::OptSpec;
use std::ffi::OsString;
use std::time::Duration;

/// Where an input comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputSpec {
    /// Standard input (`-`).
    Stdin,
    /// A file (or, with `--recursive`, a directory).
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

/// When to color standard error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorChoice {
    /// On a terminal, unless `NO_COLOR` is set or `TERM` is `dumb`.
    #[default]
    Auto,
    /// Always.
    Always,
    /// Never.
    Never,
}

/// A shell for `--completions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// GNU bash.
    Bash,
    /// Z shell.
    Zsh,
    /// fish.
    Fish,
}

/// Parsed options for a compression run.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is an independent command-line switch"
)]
pub struct Options {
    /// Inputs, in command-line order.
    pub inputs: Vec<InputSpec>,
    /// Output destination.
    pub output: OutputSpec,
    /// Replace an existing output file.
    pub force: bool,
    /// Effort level (positive).
    pub effort: u32,
    /// Optimizer passes per candidate; `None` derives it from the effort.
    pub iterations: Option<u32>,
    /// Worker threads per file; `None` picks a default.
    pub threads: Option<usize>,
    /// Files compressed at once; `None` picks a default.
    pub jobs: Option<usize>,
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
    /// Print errors only.
    pub quiet: bool,
    /// Newline-delimited JSON records on standard output.
    pub json: bool,
    /// Machine-readable statistics destination.
    pub stats_json: Option<StatsTarget>,
    /// Upper bound on the window size exponent.
    pub lgwin: Option<u8>,
    /// Walk directory inputs.
    pub recursive: bool,
    /// Report what would be done without doing it.
    pub dry_run: bool,
    /// Skip files whose output would not be smaller.
    pub if_smaller: bool,
    /// Skip inputs smaller than this many bytes.
    pub min_size: Option<u64>,
    /// Color choice for standard error.
    pub color: ColorChoice,
}

impl Options {
    /// Whether the compressed data goes to standard output.
    #[must_use]
    pub fn writes_to_stdout(&self) -> bool {
        match self.output {
            OutputSpec::Stdout => true,
            OutputSpec::Default => self.inputs.first() == Some(&InputSpec::Stdin),
            OutputSpec::Path(_) => false,
        }
    }

    /// Whether the run may touch more than one input file.
    #[must_use]
    pub fn is_batch(&self) -> bool {
        self.recursive || self.inputs.len() > 1
    }
}

/// The effort level used when neither `--effort` nor `KRAPFLI_EFFORT` is given.
pub const DEFAULT_EFFORT: u32 = 5;

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Compress or recompress.
    Run(Box<Options>),
    /// Print the full help and exit.
    Help,
    /// No arguments at all: print a short usage and exit with a usage error.
    Bare,
    /// Print the version and exit.
    Version {
        /// As a JSON object.
        json: bool,
    },
    /// Print a shell completion script and exit.
    Completions(Shell),
}

/// Accumulated state while scanning arguments.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is an independent command-line switch"
)]
struct Draft {
    inputs: Vec<InputSpec>,
    output: Option<OutputSpec>,
    force: bool,
    effort: Option<u32>,
    iterations: Option<u32>,
    threads: Option<usize>,
    jobs: Option<usize>,
    time_limit: Option<Duration>,
    memory_limit: Option<u64>,
    seed: u64,
    recompress: bool,
    verbose: bool,
    quiet: bool,
    json: bool,
    stats_json: Option<StatsTarget>,
    lgwin: Option<u8>,
    recursive: bool,
    dry_run: bool,
    if_smaller: bool,
    min_size: Option<u64>,
    color: ColorChoice,
    version: bool,
    completions: Option<Shell>,
}

/// One scanned argument.
enum Item {
    Opt(&'static OptSpec, Option<OsString>),
    Positional(OsString),
}

/// Parses the arguments after the program name, without environment defaults.
///
/// # Errors
///
/// Returns a [`UsageError`] for unknown options, missing or invalid values,
/// a missing input, and conflicting options.
pub fn parse_args(args: &[OsString]) -> Result<Command, UsageError> {
    parse_args_env(args, &no_env)
}

/// Parses the arguments after the program name; `env` looks up environment
/// variables that supply defaults.
///
/// # Errors
///
/// As [`parse_args`], plus invalid environment values.
pub fn parse_args_env(args: &[OsString], env: Env<'_>) -> Result<Command, UsageError> {
    if args.is_empty() {
        return Ok(Command::Bare);
    }
    if wants_help(args) {
        return Ok(Command::Help);
    }
    let mut draft = Draft::default();
    for item in scan(args)? {
        match item {
            Item::Positional(arg) => draft.inputs.push(input_spec(arg)),
            Item::Opt(spec, value) => draft.apply(spec, value)?,
        }
    }
    if let Some(shell) = draft.completions {
        return Ok(Command::Completions(shell));
    }
    if draft.version {
        return Ok(Command::Version { json: draft.json });
    }
    draft.finish(env).map(|o| Command::Run(Box::new(o)))
}

/// `-h` or `--help` anywhere before `--`.
fn wants_help(args: &[OsString]) -> bool {
    args.iter()
        .map_while(|a| {
            a.to_str().map_or(Some(false), |t| {
                (t != "--").then_some(t == "-h" || t == "--help")
            })
        })
        .any(|h| h)
}

/// Whether `args` asks for JSON output (`--json` before `--`), so that even a
/// usage error can be reported as JSON.
#[must_use]
pub fn wants_json(args: &[OsString]) -> bool {
    args.iter()
        .map_while(|a| {
            a.to_str()
                .map_or(Some(false), |t| (t != "--").then_some(t == "--json"))
        })
        .any(|j| j)
}

fn input_spec(arg: OsString) -> InputSpec {
    if arg.to_str() == Some("-") {
        InputSpec::Stdin
    } else {
        InputSpec::Path(arg)
    }
}

fn unknown(text: &str) -> UsageError {
    let suggestion = if text.chars().count() > 2 {
        suggest::nearest_option(text)
    } else {
        None
    };
    UsageError::UnknownOption {
        name: escape_str(text),
        suggestion,
    }
}

fn scan(args: &[OsString]) -> Result<Vec<Item>, UsageError> {
    let mut items = Vec::new();
    let mut iter = args.iter();
    let mut options_done = false;
    while let Some(arg) = iter.next() {
        let text = arg
            .to_str()
            .filter(|t| !options_done && t.starts_with('-') && *t != "-");
        match text {
            None => items.push(Item::Positional(arg.clone())),
            Some("--") => options_done = true,
            Some(t) if t.starts_with("--") => items.push(scan_long(t, &mut iter)?),
            Some(t) => scan_short(t, &mut iter, &mut items)?,
        }
    }
    Ok(items)
}

fn scan_long<'a>(
    text: &str,
    rest: &mut impl Iterator<Item = &'a OsString>,
) -> Result<Item, UsageError> {
    let (name, inline) = match text.split_once('=') {
        Some((n, v)) => (n, Some(OsString::from(v))),
        None => (text, None),
    };
    let spec = spec::by_long(name).ok_or_else(|| unknown(text))?;
    let value = match (spec.value, inline) {
        (None, Some(_)) => return Err(UsageError::UnexpectedValue(display_name(spec))),
        (None, None) => None,
        (Some(_), Some(v)) => Some(v),
        (Some(placeholder), None) => {
            Some(rest.next().cloned().ok_or(UsageError::MissingValue {
                option: display_name(spec),
                placeholder,
            })?)
        }
    };
    Ok(Item::Opt(spec, value))
}

/// A cluster of short options such as `-fc` or `-j4`.
fn scan_short<'a>(
    text: &str,
    rest: &mut impl Iterator<Item = &'a OsString>,
    items: &mut Vec<Item>,
) -> Result<(), UsageError> {
    let letters = text.get(1..).unwrap_or_default();
    for (at, letter) in letters.char_indices() {
        let spec = spec::by_short(letter).ok_or_else(|| unknown(text))?;
        let Some(placeholder) = spec.value else {
            items.push(Item::Opt(spec, None));
            continue;
        };
        let tail = letters
            .get(at.saturating_add(letter.len_utf8())..)
            .unwrap_or_default();
        let value = if tail.is_empty() {
            rest.next().cloned().ok_or(UsageError::MissingValue {
                option: display_name(spec),
                placeholder,
            })?
        } else {
            OsString::from(tail)
        };
        items.push(Item::Opt(spec, Some(value)));
        return Ok(());
    }
    Ok(())
}

/// The name used in messages: the long form, which is unambiguous.
const fn display_name(spec: &'static OptSpec) -> &'static str {
    spec.long
}

fn invalid(option: &'static str, reason: &'static str) -> UsageError {
    UsageError::InvalidValue { option, reason }
}

impl Draft {
    fn set_output(&mut self, spec: OutputSpec) -> Result<(), UsageError> {
        if self.output.is_some() {
            return Err(UsageError::Conflict(
                "give only one of -o and -c, and only once",
            ));
        }
        self.output = Some(spec);
        Ok(())
    }

    fn apply(&mut self, spec: &'static OptSpec, value: Option<OsString>) -> Result<(), UsageError> {
        let Some(value) = value else {
            return self.apply_flag(spec.long);
        };
        let option = display_name(spec);
        match spec.long {
            "--output" => self.set_output(OutputSpec::Path(value)),
            "--stats-json" => {
                self.stats_json = Some(if value == "-" {
                    StatsTarget::Stdout
                } else {
                    StatsTarget::Path(value)
                });
                Ok(())
            }
            _ => {
                let text = value
                    .to_str()
                    .ok_or_else(|| invalid(option, "value is not valid UTF-8"))?;
                self.apply_text(spec.long, option, text)
            }
        }
    }

    fn apply_flag(&mut self, long: &str) -> Result<(), UsageError> {
        match long {
            "--stdout" => self.set_output(OutputSpec::Stdout)?,
            "--force" => self.force = true,
            "--recursive" => self.recursive = true,
            "--dry-run" => self.dry_run = true,
            "--if-smaller" => self.if_smaller = true,
            "--recompress" => self.recompress = true,
            "--quiet" => self.quiet = true,
            "--verbose" => self.verbose = true,
            "--json" => self.json = true,
            "--no-color" => self.color = ColorChoice::Never,
            _ => self.version = true,
        }
        Ok(())
    }

    fn apply_text(
        &mut self,
        long: &str,
        option: &'static str,
        text: &str,
    ) -> Result<(), UsageError> {
        match long {
            "--effort" => self.effort = Some(positive(text).map_err(|r| invalid(option, r))?),
            "--iterations" => {
                self.iterations = Some(positive(text).map_err(|r| invalid(option, r))?);
            }
            "--threads" => self.threads = Some(count(text).map_err(|r| invalid(option, r))?),
            "--jobs" => self.jobs = Some(count(text).map_err(|r| invalid(option, r))?),
            "--seed" => {
                self.seed = text
                    .parse()
                    .map_err(|_| invalid(option, "expected an unsigned integer"))?;
            }
            "--memory-limit" => {
                self.memory_limit =
                    Some(parse_size(text).map_err(|e| invalid(option, e.reason()))?);
            }
            "--min-size" => {
                self.min_size = Some(parse_size(text).map_err(|e| invalid(option, e.reason()))?);
            }
            "--time-limit" => self.time_limit = Some(parse_seconds(option, text)?),
            "--lgwin" => self.lgwin = Some(parse_lgwin(option, text)?),
            "--color" => self.color = parse_color(option, text)?,
            _ => self.completions = Some(parse_shell(option, text)?),
        }
        Ok(())
    }

    fn finish(self, env: Env<'_>) -> Result<Options, UsageError> {
        if self.inputs.is_empty() {
            return Err(UsageError::MissingInput);
        }
        let output = self.output.unwrap_or(OutputSpec::Default);
        let opts = Options {
            inputs: self.inputs,
            output,
            force: self.force,
            effort: env::or_env(self.effort, env, "KRAPFLI_EFFORT", positive)?
                .unwrap_or(DEFAULT_EFFORT),
            iterations: self.iterations,
            threads: env::or_env(self.threads, env, "KRAPFLI_THREADS", count)?,
            jobs: env::or_env(self.jobs, env, "KRAPFLI_JOBS", count)?,
            time_limit: self.time_limit,
            memory_limit: env::or_env(self.memory_limit, env, "KRAPFLI_MEMORY_LIMIT", |t| {
                parse_size(t).map_err(crate::size::SizeError::reason)
            })?,
            seed: self.seed,
            recompress: self.recompress,
            verbose: self.verbose,
            quiet: self.quiet,
            json: self.json,
            stats_json: self.stats_json,
            lgwin: self.lgwin,
            recursive: self.recursive,
            dry_run: self.dry_run,
            if_smaller: self.if_smaller,
            min_size: self.min_size,
            color: self.color,
        };
        check_conflicts(&opts)?;
        Ok(opts)
    }
}

/// Combinations that cannot work, each with the way out in its message.
fn check_conflicts(o: &Options) -> Result<(), UsageError> {
    let stdin_count = o.inputs.iter().filter(|i| **i == InputSpec::Stdin).count();
    let rules: [(bool, &'static str); 10] = [
        (
            stdin_count > 0 && o.inputs.len() > 1,
            "'-' (standard input) must be the only input",
        ),
        (
            o.is_batch() && matches!(o.output, OutputSpec::Path(_)),
            "-o names one output file, so it needs exactly one input file; drop -o to write INPUT.br next to each input",
        ),
        (
            o.is_batch() && o.output == OutputSpec::Stdout,
            "-c writes one stream to standard output, so it needs exactly one input file",
        ),
        (
            o.is_batch() && o.stats_json.is_some(),
            "--stats-json describes one file, so it needs exactly one input; use --json for several files",
        ),
        (
            o.json && o.writes_to_stdout(),
            "--json writes records to standard output, which would also carry the compressed data; use -o FILE or drop --json",
        ),
        (
            o.json && o.stats_json == Some(StatsTarget::Stdout),
            "--json and --stats-json - both write to standard output; give --stats-json a file name",
        ),
        (
            o.stats_json == Some(StatsTarget::Stdout) && o.writes_to_stdout(),
            "--stats-json - cannot be used while compressed data goes to standard output",
        ),
        (
            o.quiet && o.verbose,
            "-q and -v cannot be combined; pick one",
        ),
        (
            o.if_smaller && o.writes_to_stdout(),
            "--if-smaller needs an output file; it cannot skip writing to standard output",
        ),
        (
            same_stats_and_output(o),
            "--stats-json and -o name the same file",
        ),
    ];
    match rules.iter().find(|(bad, _)| *bad) {
        Some((_, why)) => Err(UsageError::Conflict(why)),
        None => Ok(()),
    }
}

fn same_stats_and_output(o: &Options) -> bool {
    matches!((&o.stats_json, &o.output), (Some(StatsTarget::Path(s)), OutputSpec::Path(p)) if s == p)
}

fn positive(text: &str) -> Result<u32, &'static str> {
    let n: u32 = text.parse().map_err(|_| "expected a positive integer")?;
    if n == 0 {
        return Err("must be at least 1");
    }
    Ok(n)
}

fn count(text: &str) -> Result<usize, &'static str> {
    usize::try_from(positive(text)?).map_err(|_| "too large")
}

fn parse_seconds(option: &'static str, text: &str) -> Result<Duration, UsageError> {
    let secs: f64 = text
        .parse()
        .map_err(|_| invalid(option, "expected a number of seconds"))?;
    Duration::try_from_secs_f64(secs)
        .map_err(|_| invalid(option, "must be a finite number of seconds, zero or more"))
}

fn parse_lgwin(option: &'static str, text: &str) -> Result<u8, UsageError> {
    let n: u8 = text
        .parse()
        .map_err(|_| invalid(option, "expected an integer from 10 to 24"))?;
    if !(10..=24).contains(&n) {
        return Err(invalid(option, "must be from 10 to 24"));
    }
    Ok(n)
}

fn parse_color(option: &'static str, text: &str) -> Result<ColorChoice, UsageError> {
    match text {
        "auto" => Ok(ColorChoice::Auto),
        "always" => Ok(ColorChoice::Always),
        "never" => Ok(ColorChoice::Never),
        _ => Err(invalid(option, "expected auto, always, or never")),
    }
}

fn parse_shell(option: &'static str, text: &str) -> Result<Shell, UsageError> {
    match text {
        "bash" => Ok(Shell::Bash),
        "zsh" => Ok(Shell::Zsh),
        "fish" => Ok(Shell::Fish),
        _ => Err(invalid(option, "expected bash, zsh, or fish")),
    }
}

#[cfg(test)]
mod tests;
