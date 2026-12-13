//! File and stream I/O with the CLI safety rules: never overwrite or alias the
//! input, write atomically, and refuse surprising output paths.

use crate::args::InputSpec;
use crate::checked;
use crate::error::RunError;
use crate::escape::escape_os;
use std::ffi::OsString;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// Temporary files that exist right now, so an interrupt can remove them.
struct TempRegistry {
    paths: Vec<PathBuf>,
    /// Set once the process is shutting down: no new temporary files.
    closed: bool,
}

static TEMPS: Mutex<TempRegistry> = Mutex::new(TempRegistry {
    paths: Vec::new(),
    closed: false,
});

fn temps() -> MutexGuard<'static, TempRegistry> {
    // The registry holds plain paths, so a panic elsewhere cannot leave it inconsistent.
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
    for path in &reg.paths {
        if fs::remove_file(path).is_ok() {
            removed = removed.saturating_add(1);
        }
    }
    reg.paths.clear();
    finish(removed);
}

/// Identity of a file on disk: device and inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileId {
    /// Device and inode; unknown on platforms without them.
    key: Option<(u64, u64)>,
}

impl FileId {
    /// True only when both identities are known and equal.
    fn is_same_file(self, other: Self) -> bool {
        self.key.is_some() && self.key == other.key
    }
}

#[cfg(unix)]
fn file_id(meta: &Metadata) -> FileId {
    use std::os::unix::fs::MetadataExt;
    FileId {
        key: Some((meta.dev(), meta.ino())),
    }
}

#[cfg(not(unix))]
fn file_id(_meta: &Metadata) -> FileId {
    FileId { key: None }
}

/// Identity of the regular file that standard input is redirected from, if
/// any (`None` for a pipe or a terminal).
#[cfg(unix)]
#[must_use]
pub fn stdin_id() -> Option<FileId> {
    use std::os::fd::AsFd;
    let fd = io::stdin().as_fd().try_clone_to_owned().ok()?;
    let meta = File::from(fd).metadata().ok()?;
    meta.is_file().then(|| file_id(&meta))
}

/// Identity of the regular file that standard input is redirected from;
/// unknown on this platform.
#[cfg(not(unix))]
#[must_use]
pub fn stdin_id() -> Option<FileId> {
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
}

/// Facts about the input that the output must never collide with.
#[derive(Debug, Clone)]
pub struct OutputGuard {
    /// Identity of the input file.
    pub input_id: Option<FileId>,
    /// Path of the input file.
    pub input_path: Option<PathBuf>,
    /// Whether an existing regular file may be replaced.
    pub force: bool,
}

/// Size and identity of an input file, without reading it (for `--dry-run`
/// and `--min-size`).
///
/// # Errors
///
/// Returns an error if the file cannot be inspected or is not a regular file.
pub fn inspect_input(os: &OsString) -> Result<(u64, OutputGuard), RunError> {
    let shown = escape_os(os);
    let path = Path::new(os);
    let meta =
        fs::metadata(path).map_err(|e| RunError::io("open input", Some(shown.clone()), e))?;
    if meta.is_dir() {
        return Err(RunError::IsDirectory { path: shown });
    }
    if !meta.is_file() {
        return Err(RunError::NotRegular { path: shown });
    }
    let guard = OutputGuard {
        input_id: Some(file_id(&meta)),
        input_path: Some(path.to_path_buf()),
        force: false,
    };
    Ok((meta.len(), guard))
}

impl OutputGuard {
    /// Builds a guard from the input that was read.
    #[must_use]
    pub fn new(input: &InputData, force: bool) -> Self {
        Self {
            input_id: input.id,
            input_path: input.path.clone(),
            force,
        }
    }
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

/// Reads the whole input, up to `max` bytes.
///
/// # Errors
///
/// Returns an error if the file cannot be opened, is not a regular file, is
/// too large, or cannot be read.
pub fn read_input(
    spec: &InputSpec,
    max: usize,
    stdin: &mut dyn Read,
) -> Result<InputData, RunError> {
    let InputSpec::Path(os) = spec else {
        let bytes = read_limited(stdin, max, None)?;
        return Ok(InputData {
            bytes,
            id: None,
            path: None,
        });
    };
    let shown = escape_os(os);
    let path = Path::new(os);
    let pre =
        fs::metadata(path).map_err(|e| RunError::io("open input", Some(shown.clone()), e))?;
    if pre.is_dir() {
        return Err(RunError::IsDirectory { path: shown });
    }
    if !pre.is_file() {
        return Err(RunError::NotRegular { path: shown });
    }
    let mut file =
        File::open(path).map_err(|e| RunError::io("open input", Some(shown.clone()), e))?;
    let meta = file
        .metadata()
        .map_err(|e| RunError::io("open input", Some(shown.clone()), e))?;
    if !meta.is_file() || file_id(&meta) != file_id(&pre) {
        return Err(RunError::NotRegular { path: shown });
    }
    let bytes = read_limited(&mut file, max, Some(meta.len())).map_err(|e| with_path(e, &shown))?;
    Ok(InputData {
        bytes,
        id: Some(file_id(&meta)),
        path: Some(path.to_path_buf()),
    })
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
pub fn default_output(input: &OsString) -> PathBuf {
    let mut name = input.clone();
    name.push(".br");
    PathBuf::from(name)
}

fn dir_of(dest: &Path) -> PathBuf {
    match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// The canonical form of a destination that may not exist yet: the canonical
/// parent directory joined with the file name.
fn canonical_dest(dest: &Path) -> Option<PathBuf> {
    let name = dest.file_name()?;
    Some(fs::canonicalize(dir_of(dest)).ok()?.join(name))
}

/// Verifies that `dest` is safe to create or replace.
///
/// # Errors
///
/// Returns an error if the destination aliases the input, is a symbolic link
/// or a non-regular file, or exists without `--force`.
pub fn check_output(dest: &Path, guard: &OutputGuard) -> Result<(), RunError> {
    let shown = escape_os(dest.as_os_str());
    match fs::symlink_metadata(dest) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(RunError::io("inspect output", Some(shown), e)),
        Ok(meta) => check_existing(&meta, &shown, guard)?,
    }
    if let Some(input) = &guard.input_path
        && let (Ok(canon_in), Some(canon_out)) = (fs::canonicalize(input), canonical_dest(dest))
        && canon_in == canon_out
    {
        return Err(RunError::SameFile { output: shown });
    }
    Ok(())
}

fn check_existing(meta: &Metadata, shown: &str, guard: &OutputGuard) -> Result<(), RunError> {
    let unsafe_output = |reason| RunError::OutputUnsafe {
        path: shown.to_string(),
        reason,
    };
    if meta.file_type().is_symlink() {
        return Err(unsafe_output("is a symbolic link"));
    }
    if !meta.is_file() {
        return Err(unsafe_output("exists and is not a regular file"));
    }
    if guard
        .input_id
        .is_some_and(|id| id.is_same_file(file_id(meta)))
    {
        return Err(RunError::SameFile {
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
struct TempFile {
    path: PathBuf,
    armed: bool,
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let mut reg = temps();
        if self.armed {
            fs::remove_file(&self.path).ok();
        }
        reg.paths.retain(|p| *p != self.path);
    }
}

fn create_temp(dir: &Path, shown: &str) -> Result<(File, TempFile), RunError> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let pid = std::process::id();
    let mut last = None;
    for attempt in 0u32..32 {
        let path = dir.join(format!(".krapfli-{pid}-{nanos}-{attempt}.tmp"));
        let mut reg = temps();
        if reg.closed {
            return Err(RunError::Interrupted);
        }
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => {
                reg.paths.push(path.clone());
                return Ok((file, TempFile { path, armed: true }));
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
/// directory is written and synced, then moved into place. The temporary file
/// is removed on every failure path. Without `--force` an existing destination
/// is never replaced, even if it appears after the earlier check.
///
/// # Errors
///
/// Returns an error if any step fails or the destination became unsafe.
pub fn write_atomic(dest: &Path, data: &[u8], guard: &OutputGuard) -> Result<(), RunError> {
    let shown = escape_os(dest.as_os_str());
    let dir = dir_of(dest);
    let (mut file, mut temp) = create_temp(&dir, &shown)?;
    file.write_all(data)
        .and_then(|()| file.sync_all())
        .map_err(|e| RunError::io("write", Some(shown.clone()), e))?;
    drop(file);
    check_output(dest, guard)?;
    commit(dest, &mut temp, guard.force, &shown)?;
    if let Ok(d) = File::open(&dir) {
        d.sync_all().ok();
    }
    Ok(())
}

fn commit(dest: &Path, temp: &mut TempFile, force: bool, shown: &str) -> Result<(), RunError> {
    let rename = |temp: &mut TempFile| {
        fs::rename(&temp.path, dest)
            .map_err(|e| RunError::io("replace", Some(shown.to_string()), e))?;
        temp.armed = false;
        Ok(())
    };
    if force {
        return rename(temp);
    }
    match fs::hard_link(&temp.path, dest) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(RunError::OutputExists {
            path: shown.to_string(),
        }),
        Err(_) if fs::symlink_metadata(dest).is_err() => rename(temp),
        Err(e) => Err(RunError::io("create", Some(shown.to_string()), e)),
    }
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
mod tests;
