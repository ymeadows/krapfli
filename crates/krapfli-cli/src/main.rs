//! The `krapfli` binary: a thin shell around [`krapfli_cli::run`].

use krapfli_cli::Io;
use std::ffi::OsString;
use std::io::IsTerminal;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let mut stdin = std::io::stdin().lock();
    let stdout_handle = std::io::stdout();
    let stdout_is_terminal = stdout_handle.is_terminal();
    let mut stdout = stdout_handle.lock();
    let mut stderr = std::io::stderr().lock();
    let mut io = Io {
        stdin: &mut stdin,
        stdout: &mut stdout,
        stderr: &mut stderr,
        stdout_is_terminal,
        stdin_id: krapfli_cli::fsio::stdin_id(),
    };
    ExitCode::from(krapfli_cli::run(&args, &mut io))
}
