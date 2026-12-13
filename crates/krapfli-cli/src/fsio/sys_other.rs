// SPDX-License-Identifier: MIT
//! Directory handles on platforms without descriptor-relative file
//! operations: a conservative path-based fallback. Each step re-resolves the
//! path, so a directory swapped during a run is not detected here, but
//! symbolic links found by the walk are still never followed and an
//! existing output is still never replaced without `--force`.

use super::{FileId, Info, Kind};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// A directory, by path.
#[derive(Debug)]
pub struct Dir {
    path: PathBuf,
}

impl Dir {
    /// The directory at `path`.
    pub fn open(path: &Path) -> io::Result<Self> {
        if !fs::metadata(path)?.is_dir() {
            return Err(io::Error::from(io::ErrorKind::NotADirectory));
        }
        Ok(Self {
            path: path.to_path_buf(),
        })
    }

    /// The subdirectory `name`, refusing a symbolic link.
    pub fn open_child(&self, name: &OsStr) -> io::Result<Self> {
        let path = self.path.join(name);
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err(io::Error::from(io::ErrorKind::NotADirectory));
        }
        Ok(Self { path })
    }

    /// Identity (unknown here) and kind of the directory itself.
    pub fn info(&self) -> io::Result<Info> {
        Ok(info_of(&fs::metadata(&self.path)?))
    }

    /// The entries, each inspected without following symbolic links.
    pub fn entries(&self) -> io::Result<Vec<(OsString, Info)>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            match fs::symlink_metadata(entry.path()) {
                Ok(meta) => out.push((entry.file_name(), info_of(&meta))),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    /// Inspects `name` without following a symbolic link.
    pub fn stat_at(&self, name: &OsStr) -> io::Result<Info> {
        Ok(info_of(&fs::symlink_metadata(self.path.join(name))?))
    }

    /// Opens `name` for reading; a symbolic link is refused unless `follow`.
    pub fn open_input(&self, name: &OsStr, follow: bool) -> io::Result<File> {
        if !follow && self.stat_at(name)?.kind == Kind::Symlink {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        File::open(self.path.join(name))
    }

    /// Creates `name`, which must not exist.
    pub fn create_new(&self, name: &OsStr) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.path.join(name))
    }

    /// Hard-links `from` as `to`; fails if `to` exists.
    pub fn link(&self, from: &OsStr, to: &OsStr) -> io::Result<()> {
        fs::hard_link(self.path.join(from), self.path.join(to))
    }

    /// Renames `from` to `to`, replacing `to` if it exists.
    pub fn rename(&self, from: &OsStr, to: &OsStr) -> io::Result<()> {
        fs::rename(self.path.join(from), self.path.join(to))
    }

    /// No atomic no-replace rename here.
    #[expect(
        clippy::unused_self,
        reason = "same interface as the Unix version, which renames relative to its descriptor"
    )]
    pub fn rename_noreplace(&self, _from: &OsStr, _to: &OsStr) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    /// Removes `name`.
    pub fn unlink(&self, name: &OsStr) -> io::Result<()> {
        fs::remove_file(self.path.join(name))
    }

    /// Nothing to flush on this platform.
    #[expect(
        clippy::unused_self,
        reason = "same interface as the Unix version, which syncs its descriptor"
    )]
    pub fn sync(&self) {}

    /// The path of `name` in this directory.
    pub fn join(&self, name: &OsStr) -> PathBuf {
        self.path.join(name)
    }
}

/// Opens the file at `path` for reading.
pub(super) fn open_input_path(path: &Path) -> io::Result<File> {
    File::open(path)
}

/// Permission bits are not set on this platform.
#[expect(
    clippy::unnecessary_wraps,
    reason = "same interface as the Unix version, which can fail"
)]
pub(super) fn set_mode(_file: &File, _mode: u32, _group: Option<u32>) -> io::Result<()> {
    Ok(())
}

/// Whether opening a name failed because it was swapped for a link or a
/// non-directory.
pub(super) fn is_swapped(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotADirectory | io::ErrorKind::InvalidInput
    )
}

/// Kind and size from `std` metadata; identity and mode are unknown here.
pub(super) fn info_of(meta: &fs::Metadata) -> Info {
    let t = meta.file_type();
    let kind = if t.is_symlink() {
        Kind::Symlink
    } else if t.is_dir() {
        Kind::Dir
    } else if t.is_file() {
        Kind::File
    } else {
        Kind::Other
    };
    Info {
        kind,
        id: FileId { key: None },
        len: meta.len(),
        mode: None,
        gid: None,
    }
}
