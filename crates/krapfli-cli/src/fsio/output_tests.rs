//! Output permissions.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::output::create_temp;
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
