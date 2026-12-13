// SPDX-License-Identifier: MIT
//! Output files: checked, written to a temporary file, and committed, all
//! relative to one open directory.

use super::{Dir, Info, Kind, OutputGuard, temps};
use crate::error::RunError;
use crate::escape::escape_os;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Permission bits of an output whose input has none (standard input):
/// readable and writable by the owner only, as the `brotli` tool does.
const PRIVATE_MODE: u32 = 0o600;

/// Where an output goes: a name in an open directory.
#[derive(Debug, Clone)]
pub struct Dest {
    dir: Arc<Dir>,
    name: OsString,
    #[cfg_attr(
        unix,
        expect(
            dead_code,
            reason = "file identities replace the path comparison on Unix"
        )
    )]
    path: PathBuf,
    shown: String,
}

fn dir_of(dest: &Path) -> PathBuf {
    match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

impl Dest {
    /// An output named by a path (from the command line, or the default
    /// `INPUT.br` of a named input). Its directory is resolved once, now, and
    /// every later step uses that open directory.
    ///
    /// # Errors
    ///
    /// Returns an error if the path does not end in a file name or its
    /// directory cannot be opened.
    pub fn at_path(path: &Path) -> Result<Self, RunError> {
        let shown = escape_os(path.as_os_str());
        let trailing = path
            .as_os_str()
            .as_encoded_bytes()
            .last()
            .is_some_and(|&b| std::path::is_separator(char::from(b)));
        let Some(name) = path.file_name().filter(|_| !trailing) else {
            return Err(RunError::OutputUnsafe {
                path: shown,
                reason: "does not end in a file name",
            });
        };
        let dir = Dir::open(&dir_of(path))
            .map_err(|e| RunError::io("open the directory of output", Some(shown.clone()), e))?;
        Ok(Self {
            dir: Arc::new(dir),
            name: name.to_os_string(),
            path: path.to_path_buf(),
            shown,
        })
    }

    /// The output `name` in an already open directory; `path` is how it is shown.
    #[must_use]
    pub fn in_dir(dir: Arc<Dir>, name: OsString, path: &Path) -> Self {
        Self {
            dir,
            name,
            path: path.to_path_buf(),
            shown: escape_os(path.as_os_str()),
        }
    }

    fn inspect(&self) -> Result<Option<Info>, RunError> {
        match self.dir.stat_at(&self.name) {
            Ok(info) => Ok(Some(info)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(RunError::io("inspect output", Some(self.shown.clone()), e)),
        }
    }
}

/// What exists at the destination now, without following a symbolic link.
///
/// # Errors
///
/// Returns an error if the destination cannot be inspected.
pub fn existing_kind(dest: &Dest) -> Result<Option<Kind>, RunError> {
    Ok(dest.inspect()?.map(|info| info.kind))
}

/// Verifies that `dest` is safe to create or replace.
///
/// # Errors
///
/// Returns an error if the destination is this job's input or any other
/// input of the run, is a symbolic link or a non-regular file, or exists
/// without `--force`.
pub fn check_output(dest: &Dest, guard: &OutputGuard) -> Result<(), RunError> {
    if let Some(info) = dest.inspect()? {
        check_existing(info, &dest.shown, guard)?;
    }
    same_path(dest, guard)
}

/// Where file identities are unknown, compares canonical paths instead.
#[cfg(not(unix))]
fn same_path(dest: &Dest, guard: &OutputGuard) -> Result<(), RunError> {
    let canon_out = std::fs::canonicalize(dir_of(&dest.path))
        .ok()
        .map(|d| d.join(&dest.name));
    if let Some(input) = &guard.input_path
        && let (Ok(canon_in), Some(canon_out)) = (std::fs::canonicalize(input), canon_out)
        && canon_in == canon_out
    {
        return Err(RunError::SameFile {
            output: dest.shown.clone(),
        });
    }
    Ok(())
}

/// File identities decide on this platform (see [`check_existing`]).
#[cfg(unix)]
#[expect(
    clippy::unnecessary_wraps,
    reason = "same signature as the path-based check on other platforms"
)]
fn same_path(_dest: &Dest, _guard: &OutputGuard) -> Result<(), RunError> {
    Ok(())
}

fn check_existing(info: Info, shown: &str, guard: &OutputGuard) -> Result<(), RunError> {
    let unsafe_output = |reason| RunError::OutputUnsafe {
        path: shown.to_string(),
        reason,
    };
    match info.kind {
        Kind::Symlink => return Err(unsafe_output("is a symbolic link")),
        Kind::File => {}
        Kind::Dir | Kind::Other => return Err(unsafe_output("exists and is not a regular file")),
    }
    if guard.input_id.is_some_and(|id| id.is_same_file(info.id)) {
        return Err(RunError::SameFile {
            output: shown.to_string(),
        });
    }
    if guard.inputs.contains(info.id) {
        return Err(RunError::OtherInput {
            output: shown.to_string(),
        });
    }
    if !guard.force {
        return Err(RunError::OutputExists {
            path: shown.to_string(),
        });
    }
    Ok(())
}

/// A temporary file that is removed on drop unless disarmed.
#[derive(Debug)]
pub(super) struct TempFile {
    pub(super) dir: Arc<Dir>,
    pub(super) name: OsString,
    pub(super) armed: bool,
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let mut reg = temps();
        if self.armed {
            self.dir.unlink(&self.name).ok();
        }
        reg.entries
            .retain(|(d, n)| !(Arc::ptr_eq(d, &self.dir) && *n == self.name));
    }
}

/// Creates a new temporary file in `dir`, readable and writable by the owner
/// only, and registers it for removal on interrupt.
pub(super) fn create_temp(dir: &Arc<Dir>, shown: &str) -> Result<(File, TempFile), RunError> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let pid = std::process::id();
    let mut last = None;
    for attempt in 0u32..32 {
        let name = OsString::from(format!(".krapfli-{pid}-{nanos}-{attempt}.tmp"));
        let mut reg = temps();
        if reg.closed {
            return Err(RunError::Interrupted);
        }
        match dir.create_new(&name) {
            Ok(file) => {
                reg.entries.push((Arc::clone(dir), name.clone()));
                let temp = TempFile {
                    dir: Arc::clone(dir),
                    name,
                    armed: true,
                };
                return Ok((file, temp));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => {
                return Err(RunError::io(
                    "create temporary file for",
                    Some(shown.to_string()),
                    e,
                ));
            }
        }
    }
    let err = last.unwrap_or_else(|| io::Error::from(io::ErrorKind::AlreadyExists));
    Err(RunError::io(
        "create temporary file for",
        Some(shown.to_string()),
        err,
    ))
}

/// Writes `data` to `dest` atomically: a temporary file in the destination
/// directory (owner-only while it is written) gets the data and its final
/// permission bits, is synced, and is then linked or renamed into place. The
/// temporary file is removed on every failure path. Without `--force` an
/// existing destination is never replaced, even if it appears after the
/// earlier check.
///
/// The final permission bits are the input's (`mode & 0o777`) and the group
/// is the input's, as `gzip` and `brotli` do (if the group cannot be set, the
/// group bits are dropped); for standard input the mode is 0600.
///
/// # Errors
///
/// Returns an error if any step fails or the destination became unsafe.
pub fn write_atomic(dest: &Dest, data: &[u8], guard: &OutputGuard) -> Result<(), RunError> {
    let shown = dest.shown.as_str();
    let (mut file, mut temp) = create_temp(&dest.dir, shown)?;
    let mode = guard.mode.map_or(PRIVATE_MODE, |m| m & 0o777);
    file.write_all(data)
        .and_then(|()| super::sys::set_mode(&file, mode, guard.group))
        .and_then(|()| file.sync_all())
        .map_err(|e| RunError::io("write", Some(shown.to_string()), e))?;
    drop(file);
    check_output(dest, guard)?;
    commit(&dest.name, &mut temp, guard.force, shown)?;
    dest.dir.sync();
    Ok(())
}

#[cfg(test)]
thread_local! {
    /// Test hook: behave as on a file system without hard links.
    pub(super) static NO_HARD_LINKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Hard-links `from` as `to` in `dir`.
fn hard_link(dir: &Dir, from: &OsStr, to: &OsStr) -> io::Result<()> {
    #[cfg(test)]
    if NO_HARD_LINKS.with(std::cell::Cell::get) {
        return Err(io::Error::from(io::ErrorKind::Unsupported));
    }
    dir.link(from, to)
}

/// Moves the temporary file to `name` in its directory. With `force`, a plain
/// atomic rename (replacing a regular file). Without it, a hard link, which
/// fails if `name` exists; where hard links are not available, an atomic
/// rename that fails if `name` exists; and where that is not available
/// either, nothing (the error suggests `--force`).
pub(super) fn commit(
    name: &OsStr,
    temp: &mut TempFile,
    force: bool,
    shown: &str,
) -> Result<(), RunError> {
    let exists = || RunError::OutputExists {
        path: shown.to_string(),
    };
    if force {
        temp.dir
            .rename(&temp.name, name)
            .map_err(|e| RunError::io("replace", Some(shown.to_string()), e))?;
        temp.armed = false;
        return Ok(());
    }
    let link_error = match hard_link(&temp.dir, &temp.name, name) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(exists()),
        Err(e) => e,
    };
    match temp.dir.rename_noreplace(&temp.name, name) {
        Ok(()) => {
            temp.armed = false;
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(exists()),
        // A missing temporary file is reported as itself, not as a missing feature.
        Err(e)
            if e.kind() == io::ErrorKind::Unsupported
                && link_error.kind() != io::ErrorKind::NotFound =>
        {
            Err(RunError::NoExclusiveCreate {
                path: shown.to_string(),
            })
        }
        Err(_) => Err(RunError::io("create", Some(shown.to_string()), link_error)),
    }
}
