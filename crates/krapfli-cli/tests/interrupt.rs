// SPDX-License-Identifier: MIT
//! After the interrupt cleanup runs, no new temporary file can be created.
//!
//! This lives in its own test binary because the registry is process-wide: closing it
//! would make every later write in the same process fail.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "integration test helpers fail the test by panicking"
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use krapfli_cli::error::RunError;
use krapfli_cli::fsio::{Dest, OutputGuard, remove_temporaries_then, write_atomic};
use std::fs;
use std::sync::Arc;

#[test]
fn the_cleanup_runs_its_callback_and_refuses_new_temporary_files() {
    let dir = std::env::temp_dir().join(format!("krapfli-interrupt-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let guard = OutputGuard {
        inputs: Arc::default(),
        input_id: None,
        mode: None,
        group: None,
        input_path: None,
        force: false,
    };
    let before = dir.join("before.br");
    write_atomic(&Dest::at_path(&before).unwrap(), b"first", &guard).unwrap();
    assert_eq!(fs::read(&before).unwrap(), b"first");

    let mut removed = None;
    remove_temporaries_then(|n| removed = Some(n));
    assert_eq!(removed, Some(0), "no temporary file was in progress");

    let after = dir.join("after.br");
    assert!(matches!(
        write_atomic(&Dest::at_path(&after).unwrap(), b"second", &guard),
        Err(RunError::Interrupted)
    ));
    assert!(!after.exists());
    let leftovers: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(leftovers, [std::ffi::OsString::from("before.br")]);
    fs::remove_dir_all(&dir).unwrap();
}
