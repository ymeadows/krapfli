// SPDX-License-Identifier: MIT
//! SIGINT, SIGTERM, and SIGHUP handling.
//!
//! The signal handlers (registered through `signal-hook`, since the
//! workspace forbids `unsafe`) only store the signal number. A watcher
//! thread notices it within `POLL`, removes every temporary file in
//! progress (holding the registry so no worker can create or commit one),
//! prints one line, and exits with 128 plus the signal number. A second
//! signal exits at once from the handler itself, without any cleanup.
//! Outputs only ever appear by renaming or linking a complete, synced
//! temporary file, so an interrupted run never leaves a partial output.
//!
//! SIGHUP (the terminal was closed) is handled like SIGTERM. SIGQUIT keeps
//! its default action (exit with a core dump), since it asks for exactly
//! that; it can leave a temporary file behind, like SIGKILL.
//!
//! If the watcher thread cannot be started, the first signal exits at once
//! from the handler (as the second one does), so a signal is never ignored.

use crate::batch::records;
use crate::error::{EXIT_SIGHUP, EXIT_SIGINT, EXIT_SIGTERM};
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

/// How often the watcher checks for a signal.
const POLL: Duration = Duration::from_millis(25);

/// The registered handlers' shared state.
#[derive(Debug, Clone)]
pub struct Flag {
    /// The signal that arrived (0 for none), shared with the watcher.
    seen: Arc<AtomicUsize>,
    /// Once set, the next signal exits at once from the handler.
    exit_now: Arc<AtomicBool>,
}

fn number(signal: i32) -> usize {
    usize::try_from(signal).unwrap_or(0)
}

/// The handled signals and their exit codes.
fn handled() -> [(i32, u8); 3] {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    [
        (SIGINT, EXIT_SIGINT),
        (SIGTERM, EXIT_SIGTERM),
        (SIGHUP, EXIT_SIGHUP),
    ]
}

/// Registers the handlers; `None` if registration failed (the run then
/// proceeds without graceful interrupt handling).
#[must_use]
pub fn install() -> Option<Flag> {
    use signal_hook::flag;
    let seen = Arc::new(AtomicUsize::new(0));
    let exit_now = Arc::new(AtomicBool::new(false));
    for (signal, code) in handled() {
        // Order matters: the conditional exit runs before the flag is armed,
        // so the first signal only arms it and the second one exits.
        flag::register_conditional_shutdown(signal, i32::from(code), Arc::clone(&exit_now)).ok()?;
        flag::register(signal, Arc::clone(&exit_now)).ok()?;
        flag::register_usize(signal, Arc::clone(&seen), number(signal)).ok()?;
    }
    Some(Flag { seen, exit_now })
}

/// The exit code for a signal number.
#[must_use]
pub fn exit_code(signal: usize) -> u8 {
    handled()
        .into_iter()
        .find(|&(s, _)| number(s) == signal)
        .map_or(EXIT_SIGINT, |(_, code)| code)
}

/// The word for what happened, for the message.
fn what(code: u8) -> &'static str {
    match code {
        EXIT_SIGTERM => "terminated",
        EXIT_SIGHUP => "hung up",
        _ => "interrupted",
    }
}

/// Starts the watcher thread. `json` adds an error record on standard
/// output. If the thread cannot be started, the handlers are switched to
/// exit at once on the first signal.
pub fn watch(flag: Flag, json: bool) {
    let exit_now = Arc::clone(&flag.exit_now);
    let seen = flag.seen;
    let spawned = std::thread::Builder::new()
        .name("krapfli-signals".to_string())
        .spawn(move || {
            while seen.load(Ordering::Relaxed) == 0 {
                std::thread::sleep(POLL);
            }
            shut_down(exit_code(seen.load(Ordering::Relaxed)), json);
        });
    if spawned.is_err() {
        // Without the watcher nothing would act on the first signal.
        exit_now.store(true, Ordering::SeqCst);
    }
}

fn shut_down(code: u8, json: bool) {
    crate::fsio::remove_temporaries_then(|removed| {
        let message = format!(
            "{}; removed {removed} temporary file(s); no partial output was left",
            what(code)
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_signal_has_its_exit_code_and_word() {
        use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
        assert_eq!(exit_code(number(SIGINT)), 130);
        assert_eq!(exit_code(number(SIGTERM)), 143);
        assert_eq!(exit_code(number(SIGHUP)), 129);
        assert_eq!(what(129), "hung up");
        assert_eq!(what(143), "terminated");
        assert_eq!(what(130), "interrupted");
    }
}
