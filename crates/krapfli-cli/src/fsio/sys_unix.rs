// SPDX-License-Identifier: MIT
//! Directory handles on Unix: every operation below a directory is relative
//! to its open descriptor (`openat`, `statat`, `linkat`, `renameat`,
//! `unlinkat`), so a path component cannot be swapped between two steps.
//! Names inside a directory are never followed if they are symbolic links,
//! except where a caller asks for it (a file named on the command line).

use super::{FileId, Info, Kind};
use rustix::fs::{AtFlags, FileType, Mode, OFlags, RenameFlags, Stat};
use rustix::io::Errno;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// An open directory.
#[derive(Debug)]
pub struct Dir {
    fd: OwnedFd,
}

/// Flags for opening a directory to work in.
fn dir_flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC
}

/// Flags for opening an input: never blocks on a FIFO swapped in for a file.
fn input_flags() -> OFlags {
    OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOCTTY
}

/// `v` as an unsigned 64-bit value, the way `std::os::unix::fs::MetadataExt`
/// reports device and inode numbers (a negative `dev_t` is sign-extended).
fn wide<T>(v: T) -> u64
where
    i128: From<T>,
{
    let w = i128::from(v);
    u64::try_from(w)
        .unwrap_or_else(|_| i64::try_from(w).map_or(0, |n| u64::from_ne_bytes(n.to_ne_bytes())))
}

fn info_of_stat(st: &Stat) -> Info {
    let kind = match FileType::from_raw_mode(st.st_mode) {
        FileType::RegularFile => Kind::File,
        FileType::Directory => Kind::Dir,
        FileType::Symlink => Kind::Symlink,
        _ => Kind::Other,
    };
    Info {
        kind,
        id: FileId {
            key: Some((wide(st.st_dev), wide(st.st_ino))),
        },
        len: u64::try_from(st.st_size).unwrap_or(0),
        // `st_mode` is u16 on macOS and u32 on Linux; `wide` accepts both.
        mode: u32::try_from(wide(st.st_mode)).ok(),
        gid: Some(st.st_gid),
    }
}

impl Dir {
    /// Opens the directory at `path`, following symbolic links (a path given
    /// on the command line).
    pub fn open(path: &Path) -> io::Result<Self> {
        let fd = rustix::fs::open(path, dir_flags(), Mode::empty())?;
        Ok(Self { fd })
    }

    /// Opens the subdirectory `name`, refusing a symbolic link.
    pub fn open_child(&self, name: &OsStr) -> io::Result<Self> {
        let fd = rustix::fs::openat(
            &self.fd,
            name,
            dir_flags() | OFlags::NOFOLLOW,
            Mode::empty(),
        )?;
        Ok(Self { fd })
    }

    /// Identity and kind of the directory itself.
    pub fn info(&self) -> io::Result<Info> {
        Ok(info_of_stat(&rustix::fs::fstat(&self.fd)?))
    }

    /// The entries (without `.` and `..`), each inspected without following
    /// symbolic links. An entry that vanished meanwhile is left out.
    pub fn entries(&self) -> io::Result<Vec<(OsString, Info)>> {
        let mut reader = rustix::fs::Dir::read_from(&self.fd)?;
        let mut out = Vec::new();
        while let Some(entry) = reader.read() {
            let entry = entry?;
            let bytes = entry.file_name().to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            let name = <OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(bytes).to_os_string();
            match self.stat_at(&name) {
                Ok(info) => out.push((name, info)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    /// Inspects `name` without following a symbolic link.
    pub fn stat_at(&self, name: &OsStr) -> io::Result<Info> {
        let st = rustix::fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW)?;
        Ok(info_of_stat(&st))
    }

    /// Opens `name` for reading; a symbolic link is followed only if `follow`.
    pub fn open_input(&self, name: &OsStr, follow: bool) -> io::Result<File> {
        let flags = if follow {
            input_flags()
        } else {
            input_flags() | OFlags::NOFOLLOW
        };
        Ok(File::from(rustix::fs::openat(
            &self.fd,
            name,
            flags,
            Mode::empty(),
        )?))
    }

    /// Creates `name`, which must not exist, readable and writable by the
    /// owner only.
    pub fn create_new(&self, name: &OsStr) -> io::Result<File> {
        let flags = OFlags::RDWR
            | OFlags::CREATE
            | OFlags::EXCL
            | OFlags::NOFOLLOW
            | OFlags::CLOEXEC
            | OFlags::NOCTTY;
        let mode = Mode::RUSR | Mode::WUSR;
        Ok(File::from(rustix::fs::openat(&self.fd, name, flags, mode)?))
    }

    /// Hard-links `from` as `to`; fails if `to` exists.
    pub fn link(&self, from: &OsStr, to: &OsStr) -> io::Result<()> {
        Ok(rustix::fs::linkat(
            &self.fd,
            from,
            &self.fd,
            to,
            AtFlags::empty(),
        )?)
    }

    /// Renames `from` to `to`, replacing `to` if it exists.
    pub fn rename(&self, from: &OsStr, to: &OsStr) -> io::Result<()> {
        Ok(rustix::fs::renameat(&self.fd, from, &self.fd, to)?)
    }

    /// Renames `from` to `to` atomically only if `to` does not exist.
    /// [`io::ErrorKind::Unsupported`] where neither the platform nor the
    /// file system can do that.
    pub fn rename_noreplace(&self, from: &OsStr, to: &OsStr) -> io::Result<()> {
        rustix::fs::renameat_with(&self.fd, from, &self.fd, to, RenameFlags::NOREPLACE).map_err(
            |e| {
                // Compared one by one because NOTSUP and OPNOTSUPP are the same value on Linux
                // and different values on macOS, which a match pattern cannot express for both.
                let unsupported = [Errno::INVAL, Errno::NOSYS, Errno::NOTSUP, Errno::OPNOTSUPP];
                if unsupported.contains(&e) {
                    io::Error::from(io::ErrorKind::Unsupported)
                } else {
                    io::Error::from(e)
                }
            },
        )
    }

    /// Removes `name` (not a directory).
    pub fn unlink(&self, name: &OsStr) -> io::Result<()> {
        Ok(rustix::fs::unlinkat(&self.fd, name, AtFlags::empty())?)
    }

    /// Flushes the directory entries to stable storage, best effort.
    pub fn sync(&self) {
        rustix::fs::fsync(&self.fd).ok();
    }
}

/// Opens the file at `path` for reading, following symbolic links (a path
/// given on the command line). Never blocks on a FIFO.
pub(super) fn open_input_path(path: &Path) -> io::Result<File> {
    Ok(File::from(rustix::fs::open(
        path,
        input_flags(),
        Mode::empty(),
    )?))
}

/// Gives `file` the permission bits `mode` (`fchmod`) and, if `group` is
/// known, that owning group (`fchown`), as `brotli` and `gzip` do. If the
/// group cannot be set, the group permission bits are dropped, so the
/// output is never readable by a group that could not read the input.
pub(super) fn set_mode(file: &File, mode: u32, group: Option<u32>) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let mut mode = mode;
    if let Some(gid) = group
        && file.metadata()?.gid() != gid
        && std::os::unix::fs::fchown(file, None, Some(gid)).is_err()
    {
        mode &= !0o070;
    }
    file.set_permissions(std::fs::Permissions::from_mode(mode))
}

/// Whether opening a name failed because it was a symbolic link or not a
/// directory where one was expected: the entry was swapped.
pub(super) fn is_swapped(e: &io::Error) -> bool {
    matches!(
        Errno::from_io_error(e),
        Some(Errno::LOOP | Errno::NOTDIR | Errno::MLINK)
    )
}

/// Identity, kind, size, and permission bits from `std` metadata.
pub(super) fn info_of(meta: &std::fs::Metadata) -> Info {
    use std::os::unix::fs::MetadataExt;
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
        id: FileId {
            key: Some((meta.dev(), meta.ino())),
        },
        len: meta.len(),
        mode: Some(meta.mode()),
        gid: Some(meta.gid()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::disallowed_methods,
        reason = "test code may use panicking std APIs"
    )]
    use super::*;

    #[test]
    fn descriptor_and_std_identities_agree() {
        let dir = std::env::temp_dir();
        let name = format!("krapfli-sys-{}", std::process::id());
        let path = dir.join(&name);
        std::fs::write(&path, b"x").unwrap();
        let handle = Dir::open(&dir).unwrap();
        let at = handle.stat_at(OsStr::new(&name)).unwrap();
        let std_info = info_of(&std::fs::symlink_metadata(&path).unwrap());
        assert_eq!(at, std_info);
        assert_eq!(wide(-1i32), u64::MAX);
        assert_eq!(wide(7u32), 7);
        std::fs::remove_file(path).unwrap();
    }
}
