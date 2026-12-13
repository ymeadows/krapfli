// SPDX-License-Identifier: MIT
//! The `krapfli` command-line tool as a library, so it can be tested with
//! in-memory readers and writers.
//!
//! Compression reads the whole input, builds baseline candidates (the
//! reference encoder at quality 11 as the stock `brotli -q 11 FILE` command
//! line runs it, from krapfli-seed, whose output is byte-identical to the
//! Google C encoder v1.2.1, the lgwin 22 library default, and more at higher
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
//! Several inputs (or `--recursive` directories) run as a batch with
//! `--jobs` files at once; see [`batch`]. Interrupts are handled in
//! [`signals`]: temporary files are removed and no partial output is left.
#![forbid(unsafe_code)]

// `cref` implies `seed`, so every gate names `seed` alone. With `cref` the
// seeds come from the C encoder and krapfli-seed is linked but unused.
#[cfg(feature = "cref")]
use krapfli_seed as _;

pub mod args;
pub mod batch;
mod checked;
pub mod completions;
pub mod docgen;
pub mod error;
pub mod escape;
pub mod fsio;
pub mod help;
pub mod json;
pub mod pipeline;
pub mod report;
pub mod seeds;
pub mod signals;
pub mod size;
pub mod version;
pub mod window;

use args::{Command, Env, parse_args_env, wants_json};
use batch::console::{self, Style};
use error::CliError;
use std::ffi::OsString;
use std::io::{Read, Write};

/// The process streams and environment a run uses.
pub struct Io<'a> {
    /// Standard input.
    pub stdin: &'a mut dyn Read,
    /// Standard output.
    pub stdout: &'a mut dyn Write,
    /// Standard error.
    pub stderr: &'a mut dyn Write,
    /// Whether standard output is a terminal.
    pub stdout_is_terminal: bool,
    /// Whether standard error is a terminal (enables the progress line and
    /// automatic color).
    pub stderr_is_terminal: bool,
    /// Identity of the file standard input is redirected from, if any (see
    /// [`fsio::stdin_id`]); the output must not replace that file.
    pub stdin_id: Option<fsio::FileId>,
    /// Identity of the file standard output is redirected to, if any (see
    /// [`fsio::stdout_id`]); a run refuses to write to a file that is one of
    /// its inputs.
    pub stdout_id: Option<fsio::FileId>,
    /// Environment lookup (for defaults, `NO_COLOR`, and `TERM`).
    pub env: Env<'a>,
    /// Signal flag from [`signals::install`]; when set, a watcher thread
    /// handles interrupts for the run.
    pub signals: Option<signals::Flag>,
}

/// Writes `text` and flushes; a closed stream leaves nowhere to report the failure.
pub(crate) fn say(out: &mut dyn Write, text: &str) {
    out.write_all(text.as_bytes()).ok();
    out.flush().ok();
}

/// Runs the tool with `args` (without the program name) and returns the exit code.
pub fn run(args: &[OsString], io: &mut Io<'_>) -> u8 {
    let json = wants_json(args);
    let style = Style {
        color: console::use_color(args::ColorChoice::Auto, io.stderr_is_terminal, io.env),
    };
    match parse_args_env(args, io.env) {
        Ok(Command::Help) => {
            say(io.stdout, &help::full());
            0
        }
        Ok(Command::Bare) => {
            say(io.stderr, &help::short());
            error::EXIT_USAGE
        }
        Ok(Command::Version { json }) => {
            say(
                io.stdout,
                &if json {
                    version::json()
                } else {
                    version::text()
                },
            );
            0
        }
        Ok(Command::Completions(shell)) => {
            say(io.stdout, &completions::script(shell));
            0
        }
        Ok(Command::Run(opts)) => {
            let style = Style {
                color: console::use_color(opts.color, io.stderr_is_terminal, io.env),
            };
            if let Some(flag) = io.signals.take() {
                signals::watch(flag, opts.json);
            }
            batch::execute(&opts, io, style).unwrap_or_else(|e| fail(io, &e, json, style))
        }
        Err(e) => fail(io, &CliError::Usage(e), json, style),
    }
}

/// Reports an error that ends the whole run (usage errors, and errors found
/// before any file is processed).
fn fail(io: &mut Io<'_>, error: &CliError, json: bool, style: Style) -> u8 {
    let code = error.exit_code();
    say(io.stderr, &format!("{}{error}\n", style.error_prefix()));
    if matches!(error, CliError::Usage(_)) {
        say(io.stderr, "Try 'krapfli --help' for usage.\n");
    }
    // Standard output is an input file: a record there would change it.
    let stdout_is_input = matches!(error, CliError::Run(error::RunError::StdoutIsInput { .. }));
    if json && !stdout_is_input {
        let text = error.to_string();
        say(
            io.stdout,
            &batch::records::error_record(error.code(), &text, code),
        );
    }
    code
}

#[cfg(test)]
mod tests;
