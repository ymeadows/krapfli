//! SIGINT and SIGTERM handling.
//!
//! The signal handlers (registered through `signal-hook`, since the
//! workspace forbids `unsafe`) only store the signal number. A watcher
//! thread notices it within [`POLL`], removes every temporary file in
//! progress (holding the registry so no worker can create or commit one),
//! prints one line, and exits with 128 plus the signal number. A second
//! signal exits at once from the handler itself, without any cleanup.
//! Outputs only ever appear by renaming or linking a complete, synced
//! temporary file, so an interrupted run never leaves a partial output.

use crate::batch::records;
use crate::error::{EXIT_SIGINT, EXIT_SIGTERM};
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

/// How often the watcher checks for a signal.
const POLL: Duration = Duration::from_millis(25);

/// The signal that arrived (0 for none), shared with the watcher.
pub type Flag = Arc<AtomicUsize>;

fn number(signal: i32) -> usize {
    usize::try_from(signal).unwrap_or(0)
}

/// Registers the handlers; `None` if registration failed (the run then
/// proceeds without graceful interrupt handling).
#[must_use]
pub fn install() -> Option<Flag> {
    use signal_hook::consts::{SIGINT, SIGTERM};
    use signal_hook::flag;
    let seen = Arc::new(AtomicUsize::new(0));
    let second = Arc::new(AtomicBool::new(false));
    for (signal, code) in [(SIGINT, EXIT_SIGINT), (SIGTERM, EXIT_SIGTERM)] {
        // Order matters: the conditional exit runs before the flag is armed,
        // so the first signal only arms it and the second one exits.
        flag::register_conditional_shutdown(signal, i32::from(code), Arc::clone(&second)).ok()?;
        flag::register(signal, Arc::clone(&second)).ok()?;
        flag::register_usize(signal, Arc::clone(&seen), number(signal)).ok()?;
    }
    Some(seen)
}

/// The exit code for a signal number.
#[must_use]
pub fn exit_code(signal: usize) -> u8 {
    if signal == number(signal_hook::consts::SIGTERM) {
        EXIT_SIGTERM
    } else {
        EXIT_SIGINT
    }
}

/// Starts the watcher thread. `json` adds an error record on standard output.
pub fn watch(flag: Flag, json: bool) {
    let spawned = std::thread::Builder::new()
        .name("krapfli-signals".to_string())
        .spawn(move || {
            while flag.load(Ordering::Relaxed) == 0 {
                std::thread::sleep(POLL);
            }
            shut_down(exit_code(flag.load(Ordering::Relaxed)), json);
        });
    // Without the watcher a signal still ends the process (the second one
    // exits from the handler), only without removing temporary files.
    drop(spawned);
}

fn shut_down(code: u8, json: bool) {
    crate::fsio::remove_temporaries_then(|removed| {
        let what = if code == EXIT_SIGTERM {
            "terminated"
        } else {
            "interrupted"
        };
        let message =
            format!("{what}; removed {removed} temporary file(s); no partial output was left");
        let mut err = std::io::stderr();
        err.write_all(format!("krapfli: {message}\n").as_bytes())
            .ok();
        if json {
            let mut out = std::io::stdout();
            out.write_all(records::error_record("interrupted", &message, code).as_bytes())
                .ok();
            out.flush().ok();
        }
        exit_now(code);
    });
}

#[expect(
    clippy::exit,
    reason = "the watcher must end the process while workers are still running"
)]
fn exit_now(code: u8) {
    std::process::exit(i32::from(code));
}
