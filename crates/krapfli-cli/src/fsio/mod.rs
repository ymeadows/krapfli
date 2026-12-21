// SPDX-License-Identifier: MIT
//! File and stream I/O with the CLI safety rules: never overwrite or alias an
//! input, write atomically, and refuse surprising output paths.
//!
//! On Unix every file below a directory found by `--recursive` is reached
//! through open directory descriptors (see [`walk`]): each directory is
//! opened relative to its parent without following symbolic links and
//! checked against the identity seen during the walk, the input is opened
//! relative to that descriptor without following a link and checked the same
//! way, and the output is created and committed relative to the very same
//! descriptor. A path component swapped during the run therefore makes the
//! file fail; it never redirects a read or a write.

mod output;
#[cfg(not(unix))]
#[path = "sys_other.rs"]
mod sys;
#[cfg(unix)]
#[path = "sys_unix.rs"]
mod sys;
pub mod walk;

pub use output::{Dest, check_output, existing_kind, write_atomic};
pub(crate) use sys::Dir;

use crate::args::InputSpec;
use crate::checked;
use crate::error::RunError;
use crate::escape::escape_os;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use walk::Walked;

/// Temporary files that exist right now, so an interrupt can remove them.
struct TempRegistry {
    /// Each temporary file's directory and name.
    entries: Vec<(Arc<Dir>, OsString)>,
    /// Set once the process is shutting down: no new temporary files.
    closed: bool,
}

static TEMPS: Mutex<TempRegistry> = Mutex::new(TempRegistry {
    entries: Vec::new(),
    closed: false,
});

fn temps() -> MutexGuard<'static, TempRegistry> {
    // The registry holds plain entries, so a panic elsewhere cannot leave it inconsistent.
    TEMPS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Removes every temporary file that is still in progress, refuses new ones,
/// and calls `finish` with the number removed while still holding the
/// registry, so no worker can create or commit a temporary file meanwhile.
/// Used once, when the process is interrupted; `finish` exits the process.
pub fn remove_temporaries_then(finish: impl FnOnce(usize)) {
    let mut reg = temps();
    reg.closed = true;
    let mut removed = 0usize;
    for (dir, name) in &reg.entries {
        if dir.unlink(name).is_ok() {
            removed = removed.saturating_add(1);
        }
    }
    reg.entries.clear();
    finish(removed);
}

/// Identity of a file on disk: device and inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId {
    /// Device and inode; unknown on platforms without them.
    key: Option<(u64, u64)>,
}

impl FileId {
    /// True only when both identities are known and equal.
    fn is_same_file(self, other: Self) -> bool {
        self.key.is_some() && self.key == other.key
    }

    /// Whether a file found now may be the one seen earlier as `self`: equal
    /// identities, or no identity known on this platform.
    fn admits(self, now: Self) -> bool {
        self.key.is_none() || self.key == now.key
    }
}

/// What a directory entry is, never following symbolic links.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A directory.
    Dir,
    /// A regular file.
    File,
    /// A symbolic link.
    Symlink,
    /// Anything else (device, FIFO, socket).
    Other,
}

/// What `stat` says about a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Info {
    /// The kind.
    pub kind: Kind,
    /// Device and inode.
    pub id: FileId,
    /// Size in bytes.
    pub len: u64,
    /// Mode bits, where the platform has them.
    pub mode: Option<u32>,
    /// Owning group, where the platform has one.
    pub gid: Option<u32>,
}

impl Info {
    /// Whether this (taken from an opened handle) is still what was checked
    /// earlier by name: of kind `kind`, and the file seen then as `seen`. A
    /// name swapped between the check and the open fails here, whether it now
    /// names another kind of file (a FIFO, a directory) or another file of
    /// the same kind.
    fn is_still(self, kind: Kind, seen: FileId) -> bool {
        self.kind == kind && seen.admits(self.id)
    }
}

/// The identities of every input file of a run, collected at planning, so
/// no output of the run can replace any of them.
#[derive(Debug, Default)]
pub struct InputSet {
    ids: HashSet<(u64, u64)>,
}

impl InputSet {
    /// Adds an input (unknown identities are ignored).
    pub fn insert(&mut self, id: FileId) {
        if let Some(key) = id.key {
            self.ids.insert(key);
        }
    }

    /// Whether `id` is one of the inputs.
    #[must_use]
    pub fn contains(&self, id: FileId) -> bool {
        id.key.is_some_and(|key| self.ids.contains(&key))
    }
}

/// Identity of the regular file at `path` (following symbolic links), if it is one.
#[must_use]
pub fn path_id(path: &Path) -> Option<FileId> {
    let info = sys::info_of(&fs::metadata(path).ok()?);
    (info.kind == Kind::File).then_some(info.id)
}

/// Identity of the regular file that an open standard stream refers to.
#[cfg(unix)]
fn stream_id(fd: std::os::fd::BorrowedFd<'_>) -> Option<FileId> {
    let owned = fd.try_clone_to_owned().ok()?;
    let info = sys::info_of(&File::from(owned).metadata().ok()?);
    (info.kind == Kind::File).then_some(info.id)
}

/// Identity of the regular file that standard input is redirected from, if
/// any (`None` for a pipe or a terminal).
#[cfg(unix)]
#[must_use]
pub fn stdin_id() -> Option<FileId> {
    use std::os::fd::AsFd;
    stream_id(io::stdin().as_fd())
}

/// Identity of the regular file that standard output is redirected to, if
/// any (`None` for a pipe or a terminal).
#[cfg(unix)]
#[must_use]
pub fn stdout_id() -> Option<FileId> {
    use std::os::fd::AsFd;
    stream_id(io::stdout().as_fd())
}

/// Identity of the regular file that standard input is redirected from;
/// unknown on this platform.
#[cfg(not(unix))]
#[must_use]
pub fn stdin_id() -> Option<FileId> {
    None
}

/// Identity of the regular file that standard output is redirected to;
/// unknown on this platform.
#[cfg(not(unix))]
#[must_use]
pub fn stdout_id() -> Option<FileId> {
    None
}

/// The fully read input.
#[derive(Debug)]
pub struct InputData {
    /// The bytes.
    pub bytes: Vec<u8>,
    /// Identity of the input file, when it came from a file (for standard
    /// input, the file it is redirected from).
    pub id: Option<FileId>,
    /// Path of the input file, when it came from a file.
    pub path: Option<PathBuf>,
    /// Permission bits of the input file, where known.
    pub mode: Option<u32>,
    /// Owning group of the input file, where known.
    pub group: Option<u32>,
    /// The directory the input was opened in, for a file found by the walk:
    /// its output is created there.
    pub dir: Option<Arc<Dir>>,
}

impl InputData {
    /// Input read from standard input.
    #[must_use]
    pub fn from_stdin(bytes: Vec<u8>, id: Option<FileId>) -> Self {
        Self {
            bytes,
            id,
            path: None,
            mode: None,
            group: None,
            dir: None,
        }
    }
}

/// Facts about the inputs that an output must never collide with.
#[derive(Debug, Clone)]
pub struct OutputGuard {
    /// Identities of every input of the run.
    pub inputs: Arc<InputSet>,
    /// Identity of this job's input file.
    pub input_id: Option<FileId>,
    /// Path of this job's input file.
    pub input_path: Option<PathBuf>,
    /// Permission bits for the output: the input's, or none for standard input.
    pub mode: Option<u32>,
    /// Owning group for the output: the input's, where known.
    pub group: Option<u32>,
    /// Whether an existing regular file may be replaced.
    pub force: bool,
}

impl OutputGuard {
    /// Builds a guard from the input that was read.
    #[must_use]
    pub fn new(input: &InputData, inputs: Arc<InputSet>, force: bool) -> Self {
        Self {
            inputs,
            input_id: input.id,
            input_path: input.path.clone(),
            mode: input.mode,
            group: input.group,
            force,
        }
    }
}

/// An input file inspected without reading it.
#[derive(Debug)]
pub struct Inspected {
    /// Size in bytes.
    pub len: u64,
    /// What the input looks like, as [`InputData`] without the bytes.
    pub data: InputData,
}

fn checked_file(info: Info, shown: &str) -> Result<Info, RunError> {
    match info.kind {
        Kind::File => Ok(info),
        Kind::Dir => Err(RunError::IsDirectory {
            path: shown.to_string(),
        }),
        _ => Err(RunError::NotRegular {
            path: shown.to_string(),
        }),
    }
}

/// Size and identity of an input file, without reading it (for `--dry-run`,
/// `--min-size`, and `--skip-existing`).
///
/// # Errors
///
/// Returns an error if the file cannot be inspected, is not a regular file,
/// or (for a file found by the walk) was replaced since the walk.
pub fn inspect_input(os: &OsStr, walked: Option<&Walked>) -> Result<Inspected, RunError> {
    let shown = escape_os(os);
    let path = Path::new(os);
    let (info, dir) = if let Some(w) = walked {
        let (dir, info) = w.stat(&shown)?;
        (info, Some(Arc::new(dir)))
    } else {
        let meta =
            fs::metadata(path).map_err(|e| RunError::io("open input", Some(shown.clone()), e))?;
        (checked_file(sys::info_of(&meta), &shown)?, None)
    };
    Ok(Inspected {
        len: info.len,
        data: InputData {
            bytes: Vec::new(),
            id: Some(info.id),
            path: Some(path.to_path_buf()),
            mode: info.mode,
            group: info.gid,
            dir,
        },
    })
}

/// Reads all of `reader`, failing if it holds more than `max` bytes.
///
/// # Errors
///
/// Returns [`RunError::InputTooLarge`], [`RunError::OutOfMemory`], or an I/O error.
pub fn read_limited(
    reader: &mut dyn Read,
    max: usize,
    hint: Option<u64>,
) -> Result<Vec<u8>, RunError> {
    let mut out: Vec<u8> = Vec::new();
    if let Some(hint) = hint {
        let want = usize::try_from(hint).unwrap_or(usize::MAX).min(max);
        out.try_reserve_exact(want)
            .map_err(|_| RunError::OutOfMemory)?;
    }
    let mut chunk = checked::filled(1 << 16, 0u8).ok_or(RunError::OutOfMemory)?;
    loop {
        let n = match reader.read(&mut chunk) {
            Ok(0) => return Ok(out),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(RunError::io("read input", None, e)),
        };
        if out.len().checked_add(n).is_none_or(|total| total > max) {
            return Err(RunError::InputTooLarge {
                limit: u64::try_from(max).unwrap_or(u64::MAX),
            });
        }
        out.try_reserve(n).map_err(|_| RunError::OutOfMemory)?;
        out.extend_from_slice(chunk.get(..n).unwrap_or_default());
    }
}

/// Reads the whole input, up to `max` bytes. A file found by the walk is
/// opened relative to its directory and must still be the file the walk saw;
/// a file named on the command line is opened by its path (following a
/// symbolic link).
///
/// # Errors
///
/// Returns an error if the file cannot be opened, is not a regular file, was
/// replaced since the walk, is too large, or cannot be read.
pub fn read_input(
    spec: &InputSpec,
    walked: Option<&Walked>,
    max: usize,
    stdin: &mut dyn Read,
) -> Result<InputData, RunError> {
    let InputSpec::Path(os) = spec else {
        let bytes = read_limited(stdin, max, None)?;
        return Ok(InputData::from_stdin(bytes, None));
    };
    let shown = escape_os(os);
    let path = Path::new(os);
    let (mut file, info, dir) = if let Some(w) = walked {
        let (dir, file, info) = w.open(&shown)?;
        (file, info, Some(Arc::new(dir)))
    } else {
        let (file, info) = open_named(path, &shown)?;
        (file, info, None)
    };
    let bytes = read_limited(&mut file, max, Some(info.len)).map_err(|e| with_path(e, &shown))?;
    Ok(InputData {
        bytes,
        id: Some(info.id),
        path: Some(path.to_path_buf()),
        mode: info.mode,
        group: info.gid,
        dir,
    })
}

/// Opens a file named on the command line: it must be a regular file both
/// before and after opening (the same one).
fn open_named(path: &Path, shown: &str) -> Result<(File, Info), RunError> {
    let open_error = |e| RunError::io("open input", Some(shown.to_string()), e);
    let pre = checked_file(
        sys::info_of(&fs::metadata(path).map_err(open_error)?),
        shown,
    )?;
    let file = sys::open_input_path(path).map_err(open_error)?;
    let info = sys::info_of(&file.metadata().map_err(open_error)?);
    if !info.is_still(Kind::File, pre.id) {
        return Err(RunError::NotRegular {
            path: shown.to_string(),
        });
    }
    Ok((file, info))
}

fn with_path(err: RunError, shown: &str) -> RunError {
    match err {
        RunError::Io {
            action,
            path: None,
            source,
        } => RunError::io(action, Some(shown.to_string()), source),
        other => other,
    }
}

/// The default output name: the input name plus `.br`.
#[must_use]
pub fn default_output(input: &OsStr) -> PathBuf {
    let mut name = input.to_os_string();
    name.push(".br");
    PathBuf::from(name)
}

/// Writes `data` to a stream and flushes it.
///
/// # Errors
///
/// Returns an I/O error.
pub fn write_stream(out: &mut dyn Write, data: &[u8]) -> Result<(), RunError> {
    out.write_all(data)
        .and_then(|()| out.flush())
        .map_err(|e| RunError::io("write output", None, e))
}

#[cfg(test)]
mod output_tests;
#[cfg(test)]
mod tests;
