// SPDX-License-Identifier: MIT
//! A local attacker who can write to the tree swaps planned files and
//! directories for symbolic links (or other files) between the walk and the
//! job. Each test plans with the real walk, constructs the post-swap state,
//! then runs the job: the file must fail with `input_changed`, and nothing
//! outside the tree may be read into it or written.
#![cfg(unix)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::*;
use crate::args::{Command, parse_args};
use crate::batch::plan::{self, Planned};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A fresh directory holding `tree/` (the batch root) and `elsewhere/` (the
/// victim directory outside it).
fn scene() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "krapfli-swap-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(dir.join("tree/sub")).unwrap();
    fs::create_dir_all(dir.join("elsewhere")).unwrap();
    dir
}

fn options(args: &[&OsStr]) -> Options {
    let owned: Vec<OsString> = args.iter().map(|a| a.to_os_string()).collect();
    match parse_args(&owned) {
        Ok(Command::Run(o)) => *o,
        other => panic!("{other:?}"),
    }
}

/// Plans `-r tree` (plus `extra` options) and returns the shared state and jobs.
fn planned(root: &Path, extra: &[&str]) -> (Shared, Vec<Job>) {
    let mut args: Vec<&OsStr> = extra.iter().map(OsStr::new).collect();
    args.extend([OsStr::new("--effort"), OsStr::new("1"), OsStr::new("-r")]);
    args.push(root.as_os_str());
    let opts = options(&args);
    let plan = plan::plan(&opts);
    let inputs = plan::input_set(&plan, None);
    let jobs = plan
        .into_iter()
        .map(|p| match p {
            Planned::Job(job) => job,
            Planned::Failed(job, e) => panic!("{}: {e}", job.shown_input()),
        })
        .collect();
    let shared = Shared {
        opts,
        threads: 1,
        budget: Budget::new(None),
        stdin_id: None,
        inputs: Arc::new(inputs),
        stdin_data: Mutex::new(None),
    };
    (shared, jobs)
}

fn job_for<'a>(jobs: &'a [Job], suffix: &str) -> &'a Job {
    jobs.iter()
        .find(|j| j.json_input().ends_with(suffix))
        .unwrap()
}

fn assert_changed(report: &Report) {
    match &report.outcome {
        Outcome::Failed(e) => assert_eq!(e.code(), "input_changed", "{e}"),
        other => panic!("expected input_changed, got {other:?}"),
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_file_swapped_for_a_link_is_not_read() {
    let dir = scene();
    let tree = dir.join("tree");
    fs::write(tree.join("zzz.txt"), b"harmless text").unwrap();
    fs::write(dir.join("elsewhere/secret.txt"), b"victim secret").unwrap();
    let (shared, jobs) = planned(&tree, &[]);
    // The swap: the planned file becomes a link to the victim's secret.
    fs::remove_file(tree.join("zzz.txt")).unwrap();
    symlink(dir.join("elsewhere/secret.txt"), tree.join("zzz.txt")).unwrap();
    let report = run(&shared, job_for(&jobs, "zzz.txt"), &AtomicU8::new(0));
    assert_changed(&report);
    assert!(!tree.join("zzz.txt.br").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_file_replaced_by_another_file_is_not_read() {
    let dir = scene();
    let tree = dir.join("tree");
    fs::write(tree.join("a.txt"), b"planned").unwrap();
    fs::write(dir.join("elsewhere/secret.txt"), b"victim secret").unwrap();
    let (shared, jobs) = planned(&tree, &[]);
    // A hard link to (or a rename of) a different file takes the name.
    fs::remove_file(tree.join("a.txt")).unwrap();
    fs::hard_link(dir.join("elsewhere/secret.txt"), tree.join("a.txt")).unwrap();
    let report = run(&shared, job_for(&jobs, "a.txt"), &AtomicU8::new(0));
    assert_changed(&report);
    assert!(!tree.join("a.txt.br").exists());
    fs::remove_dir_all(dir).unwrap();
}

/// Swaps `tree/sub` for a link to `elsewhere`, which holds a file of the
/// same name as the planned one.
fn swap_directory(dir: &Path) {
    let tree = dir.join("tree");
    fs::rename(tree.join("sub"), tree.join("sub.orig")).unwrap();
    symlink(dir.join("elsewhere"), tree.join("sub")).unwrap();
}

#[test]
fn a_directory_swapped_for_a_link_gets_no_output() {
    let dir = scene();
    let tree = dir.join("tree");
    fs::write(tree.join("sub/zzz.txt"), b"attacker text").unwrap();
    fs::write(dir.join("elsewhere/zzz.txt"), b"victim config").unwrap();
    let (shared, jobs) = planned(&tree, &[]);
    swap_directory(&dir);
    let report = run(&shared, job_for(&jobs, "zzz.txt"), &AtomicU8::new(0));
    assert_changed(&report);
    assert_eq!(names(&dir.join("elsewhere")), ["zzz.txt"]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_directory_swapped_for_a_link_gets_no_output_even_with_force() {
    let dir = scene();
    let tree = dir.join("tree");
    fs::write(tree.join("sub/app.js"), b"attacker data").unwrap();
    fs::write(dir.join("elsewhere/app.js"), b"victim data").unwrap();
    fs::write(dir.join("elsewhere/app.js.br"), b"victim output").unwrap();
    let (shared, jobs) = planned(&tree, &["-f"]);
    swap_directory(&dir);
    let report = run(&shared, job_for(&jobs, "app.js"), &AtomicU8::new(0));
    assert_changed(&report);
    assert_eq!(
        fs::read(dir.join("elsewhere/app.js.br")).unwrap(),
        b"victim output"
    );
    assert_eq!(names(&dir.join("elsewhere")), ["app.js", "app.js.br"]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_directory_replaced_by_another_directory_gets_no_output() {
    let dir = scene();
    let tree = dir.join("tree");
    fs::write(tree.join("sub/zzz.txt"), b"attacker text").unwrap();
    fs::write(dir.join("elsewhere/zzz.txt"), b"victim config").unwrap();
    let (shared, jobs) = planned(&tree, &["-f"]);
    fs::rename(tree.join("sub"), tree.join("sub.orig")).unwrap();
    fs::rename(dir.join("elsewhere"), tree.join("sub")).unwrap();
    let report = run(&shared, job_for(&jobs, "zzz.txt"), &AtomicU8::new(0));
    assert_changed(&report);
    assert_eq!(names(&tree.join("sub")), ["zzz.txt"]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_unchanged_tree_is_compressed_in_place_with_the_input_mode() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scene();
    let tree = dir.join("tree");
    fs::write(tree.join("sub/zzz.txt"), b"some text some text some text").unwrap();
    fs::set_permissions(tree.join("sub/zzz.txt"), fs::Permissions::from_mode(0o640)).unwrap();
    let (shared, jobs) = planned(&tree, &[]);
    let report = run(&shared, job_for(&jobs, "zzz.txt"), &AtomicU8::new(0));
    assert!(
        matches!(report.outcome, Outcome::Written),
        "{:?}",
        report.outcome
    );
    let meta = fs::metadata(tree.join("sub/zzz.txt.br")).unwrap();
    assert_eq!(meta.permissions().mode() & 0o777, 0o640);
    assert_eq!(names(&tree.join("sub")), ["zzz.txt", "zzz.txt.br"]);
    fs::remove_dir_all(dir).unwrap();
}
