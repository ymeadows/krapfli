// SPDX-License-Identifier: MIT
//! Output permissions and the commit fallback without hard links.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::output::{NO_HARD_LINKS, commit, create_temp};
use super::tests::{dest, guard_for, open_dir, scratch};
use super::*;

#[cfg(unix)]
#[test]
fn temporary_files_are_private_and_outputs_get_the_input_mode() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch();
    let (file, temp) = create_temp(&open_dir(&dir), "x").unwrap();
    let mode = file.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    drop((file, temp));
    let input = dir.join("in.txt");
    fs::write(&input, b"data").unwrap();
    fs::set_permissions(&input, fs::Permissions::from_mode(0o640)).unwrap();
    let output = dir.join("out.br");
    write_atomic(&dest(&output), b"packed", &guard_for(&input, false)).unwrap();
    let mode = fs::metadata(&output).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o640);
    // Standard input has no mode: the output is private.
    let stdin = InputData::from_stdin(Vec::new(), None);
    let guard = OutputGuard::new(&stdin, Arc::default(), false);
    let private = dir.join("private.br");
    write_atomic(&dest(&private), b"packed", &guard).unwrap();
    let mode = fs::metadata(&private).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn without_hard_links_the_commit_never_replaces_a_file_that_appeared() {
    NO_HARD_LINKS.with(|f| f.set(true));
    let dir = scratch();
    let handle = open_dir(&dir);
    // A fresh name: committed with an exclusive rename where the platform
    // has one, else refused with a hint to use --force.
    let (file, mut temp) = create_temp(&handle, "fresh.br").unwrap();
    drop(file);
    let fresh = commit(OsStr::new("fresh.br"), &mut temp, false, "fresh.br");
    let exclusive = cfg!(any(target_os = "linux", target_vendor = "apple"));
    if exclusive {
        fresh.unwrap();
        assert!(!temp.armed);
        assert!(dir.join("fresh.br").exists());
    } else {
        assert!(matches!(fresh, Err(RunError::NoExclusiveCreate { .. })));
    }
    drop(temp);
    // A destination that appeared meanwhile is never replaced.
    fs::write(dir.join("raced.br"), b"raced").unwrap();
    let (file, mut temp) = create_temp(&handle, "raced.br").unwrap();
    drop(file);
    let raced = commit(OsStr::new("raced.br"), &mut temp, false, "raced.br");
    if exclusive {
        assert!(
            matches!(raced, Err(RunError::OutputExists { .. })),
            "{raced:?}"
        );
    } else {
        assert!(raced.is_err());
    }
    assert_eq!(fs::read(dir.join("raced.br")).unwrap(), b"raced");
    drop(temp);
    NO_HARD_LINKS.with(|f| f.set(false));
    fs::remove_dir_all(dir).unwrap();
}

/// A temporary file that `commit` can be asked to move, never removed by drop.
#[cfg(unix)]
fn unarmed(dir: &Path, name: &str) -> super::output::TempFile {
    super::output::TempFile {
        dir: open_dir(dir),
        name: name.into(),
        armed: false,
    }
}

#[cfg(unix)]
#[test]
fn a_missing_temporary_file_is_not_reported_as_a_missing_feature() {
    let dir = scratch();
    NO_HARD_LINKS.with(|f| f.set(true));
    let mut temp = unarmed(&dir, "gone.tmp");
    let result = commit(OsStr::new("out.br"), &mut temp, false, "out.br");
    NO_HARD_LINKS.with(|f| f.set(false));
    assert!(matches!(result, Err(RunError::Io { .. })), "{result:?}");
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(any(target_os = "linux", target_vendor = "apple"))]
#[test]
fn an_unsupported_exclusive_rename_suggests_force() {
    // Moving a directory into itself is refused as an invalid argument,
    // which is how a file system without the exclusive rename answers.
    let dir = scratch();
    fs::create_dir(dir.join("d")).unwrap();
    let mut temp = unarmed(&dir, "d");
    let result = commit(OsStr::new("d/inner"), &mut temp, false, "d/inner");
    assert!(
        matches!(result, Err(RunError::NoExclusiveCreate { .. })),
        "{result:?}"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dropping_a_temporary_file_keeps_its_neighbours_registered() {
    let dir = scratch();
    let handle = open_dir(&dir);
    let (file_a, a) = create_temp(&handle, "a").unwrap();
    let (file_b, b) = create_temp(&handle, "b").unwrap();
    drop((file_a, file_b));
    let registered = |name: &OsStr| temps().entries.iter().any(|(_, n)| n == name);
    let kept = b.name.clone();
    drop(a);
    assert!(registered(&kept));
    drop(b);
    assert!(!registered(&kept));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_destination_that_cannot_be_inspected_is_an_error_not_absent() {
    let dir = scratch();
    let long = dest(&dir.join("n".repeat(4096)));
    let result = existing_kind(&long);
    assert!(matches!(result, Err(RunError::Io { .. })), "{result:?}");
    fs::remove_dir_all(dir).unwrap();
}
