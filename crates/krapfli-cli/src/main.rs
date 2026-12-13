// SPDX-License-Identifier: MIT
//! The `krapfli` binary: a thin shell around [`krapfli_cli::run`].

use krapfli_cli::Io;
use std::ffi::OsString;
use std::io::IsTerminal;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // Unlocked handles: the interrupt watcher may write while a run is in progress.
    let mut stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    let env = |name: &str| std::env::var_os(name);
    let mut io = Io {
        stdout_is_terminal: stdout.is_terminal(),
        stderr_is_terminal: stderr.is_terminal(),
        stdin: &mut stdin,
        stdout: &mut stdout,
        stderr: &mut stderr,
        stdin_id: krapfli_cli::fsio::stdin_id(),
        stdout_id: krapfli_cli::fsio::stdout_id(),
        env: &env,
        signals: krapfli_cli::signals::install(),
    };
    ExitCode::from(krapfli_cli::run(&args, &mut io))
}
