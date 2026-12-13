// SPDX-License-Identifier: MIT
//! Directories and files found by `--recursive`, and how to reach them again
//! safely when a job runs.
//!
//! The walk opens each directory relative to its parent's descriptor without
//! following symbolic links and records its identity (device and inode), and
//! records the identity of each regular file. A job later opens the chain
//! again from the root the same way, checking every identity, so a directory
//! or file swapped for a link (or for another directory or file) after the
//! walk makes that file fail instead of redirecting the read or the write.

use super::{FileId, Info, Kind, sys};
use crate::error::RunError;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::Arc;

/// One directory of the walk: the root as given on the command line, or a
/// subdirectory of its parent by name.
#[derive(Debug)]
pub struct DirChain {
    parent: Option<Arc<DirChain>>,
    /// The root's path, or the subdirectory's name.
    name: OsString,
    /// Identity seen during the walk.
    id: FileId,
}

impl DirChain {
    /// Opens the directory again, from the root, checking that every
    /// directory on the way is the one the walk saw. `shown` names the file
    /// being processed, for the error.
    fn reopen(&self, shown: &str) -> Result<sys::Dir, RunError> {
        let mut chain: Vec<&Self> = Vec::from([self]);
        let mut node = self;
        while let Some(parent) = node.parent.as_deref() {
            chain.push(parent);
            node = parent;
        }
        let mut dir: Option<sys::Dir> = None;
        for link in chain.into_iter().rev() {
            let opened = match &dir {
                None => sys::Dir::open(Path::new(&link.name)),
                Some(parent) => parent.open_child(&link.name),
            };
            let next = opened.map_err(|e| swapped_or(e, "open directory of", shown))?;
            let info = next
                .info()
                .map_err(|e| RunError::io("open directory of", Some(shown.to_string()), e))?;
            if info.kind != Kind::Dir || !link.id.admits(info.id) {
                return Err(changed(shown));
            }
            dir = Some(next);
        }
        dir.ok_or_else(|| changed(shown))
    }
}

fn changed(shown: &str) -> RunError {
    RunError::Changed {
        path: shown.to_string(),
    }
}

/// A failure to open a name: [`RunError::Changed`] if it was swapped for a
/// symbolic link or a non-directory, else an I/O error.
fn swapped_or(e: io::Error, action: &'static str, shown: &str) -> RunError {
    if sys::is_swapped(&e) {
        changed(shown)
    } else {
        RunError::io(action, Some(shown.to_string()), e)
    }
}

/// A regular file found by the walk.
#[derive(Debug)]
pub struct Walked {
    dir: Arc<DirChain>,
    name: OsString,
    id: FileId,
}

impl Walked {
    /// The file's name in its directory.
    #[must_use]
    pub fn name(&self) -> &OsStr {
        &self.name
    }

    /// Its identity as seen by the walk.
    #[must_use]
    pub fn id(&self) -> FileId {
        self.id
    }

    /// Opens its directory again and inspects the file there without
    /// following a link; it must still be the file the walk saw.
    pub(super) fn stat(&self, shown: &str) -> Result<(sys::Dir, Info), RunError> {
        let dir = self.dir.reopen(shown)?;
        let info = dir
            .stat_at(&self.name)
            .map_err(|e| RunError::io("open input", Some(shown.to_string()), e))?;
        if info.kind != Kind::File || !self.id.admits(info.id) {
            return Err(changed(shown));
        }
        Ok((dir, info))
    }

    /// Opens its directory again and opens the file there without following
    /// a link; it must still be the file the walk saw.
    pub(super) fn open(&self, shown: &str) -> Result<(sys::Dir, File, Info), RunError> {
        let dir = self.dir.reopen(shown)?;
        let file = dir
            .open_input(&self.name, false)
            .map_err(|e| swapped_or(e, "open input", shown))?;
        let meta = file
            .metadata()
            .map_err(|e| RunError::io("open input", Some(shown.to_string()), e))?;
        let info = sys::info_of(&meta);
        if info.kind != Kind::File || !self.id.admits(info.id) {
            return Err(changed(shown));
        }
        Ok((dir, file, info))
    }
}

/// A directory being walked, open.
#[derive(Debug)]
pub struct WalkDir {
    chain: Arc<DirChain>,
    dir: sys::Dir,
}

impl WalkDir {
    /// Opens a root given on the command line (following a symbolic link,
    /// since the user named it).
    ///
    /// # Errors
    ///
    /// Returns the I/O error.
    pub fn open_root(path: &Path) -> io::Result<Self> {
        let dir = sys::Dir::open(path)?;
        let info = dir.info()?;
        Ok(Self {
            chain: Arc::new(DirChain {
                parent: None,
                name: path.as_os_str().to_os_string(),
                id: info.id,
            }),
            dir,
        })
    }

    /// Opens the subdirectory `name` without following a symbolic link.
    ///
    /// # Errors
    ///
    /// Returns the I/O error (also when `name` is now a link or not a directory).
    pub fn child(&self, name: &OsStr) -> io::Result<Self> {
        let dir = self.dir.open_child(name)?;
        let info = dir.info()?;
        Ok(Self {
            chain: Arc::new(DirChain {
                parent: Some(Arc::clone(&self.chain)),
                name: name.to_os_string(),
                id: info.id,
            }),
            dir,
        })
    }

    /// The entries, inspected without following symbolic links.
    ///
    /// # Errors
    ///
    /// Returns the I/O error.
    pub fn entries(&self) -> io::Result<Vec<(OsString, Info)>> {
        self.dir.entries()
    }

    /// The regular file `name` with the identity `id` seen in this directory.
    #[must_use]
    pub fn file(&self, name: &OsStr, id: FileId) -> Walked {
        Walked {
            dir: Arc::clone(&self.chain),
            name: name.to_os_string(),
            id,
        }
    }
}
