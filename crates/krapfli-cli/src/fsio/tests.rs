#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::*;
use std::error::Error as _;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "krapfli-fsio-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn guard_for(path: &Path, force: bool) -> OutputGuard {
    let data = read_input(
        &InputSpec::Path(path.as_os_str().to_owned()),
        1 << 20,
        &mut io::empty(),
    )
    .unwrap();
    OutputGuard::new(&data, force)
}

#[test]
fn read_limited_enforces_the_cap() {
    let data = vec![7u8; 1000];
    assert_eq!(
        read_limited(&mut &data[..], 1000, None).unwrap().len(),
        1000
    );
    assert!(matches!(
        read_limited(&mut &data[..], 999, None),
        Err(RunError::InputTooLarge { limit: 999 })
    ));
    assert!(matches!(
        read_limited(&mut &data[..], 10, Some(5)),
        Err(RunError::InputTooLarge { .. })
    ));
}

#[test]
fn default_output_appends_br() {
    assert_eq!(
        default_output(&OsString::from("a/b.js")),
        PathBuf::from("a/b.js.br")
    );
}

#[test]
fn directories_are_not_valid_inputs() {
    let dir = scratch();
    let spec = InputSpec::Path(dir.as_os_str().to_owned());
    assert!(matches!(
        read_input(&spec, 1 << 20, &mut io::empty()),
        Err(RunError::IsDirectory { .. })
    ));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn output_equal_to_input_is_rejected_even_with_force() {
    let dir = scratch();
    let input = dir.join("in.txt");
    fs::write(&input, b"data").unwrap();
    let guard = guard_for(&input, true);
    assert!(matches!(
        check_output(&input, &guard),
        Err(RunError::SameFile { .. })
    ));
    // A different spelling of the same path.
    let alias = dir.join(".").join("in.txt");
    assert!(matches!(
        check_output(&alias, &guard),
        Err(RunError::SameFile { .. })
    ));
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn hard_link_and_symlink_aliases_are_rejected() {
    let dir = scratch();
    let input = dir.join("in.txt");
    fs::write(&input, b"data").unwrap();
    fs::hard_link(&input, dir.join("hard")).unwrap();
    std::os::unix::fs::symlink(&input, dir.join("soft")).unwrap();
    let guard = guard_for(&input, true);
    assert!(matches!(
        check_output(&dir.join("hard"), &guard),
        Err(RunError::SameFile { .. })
    ));
    assert!(matches!(
        check_output(&dir.join("soft"), &guard),
        Err(RunError::OutputUnsafe { .. })
    ));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn existing_output_needs_force() {
    let dir = scratch();
    let input = dir.join("in.txt");
    let output = dir.join("out.br");
    fs::write(&input, b"data").unwrap();
    fs::write(&output, b"old").unwrap();
    assert!(matches!(
        check_output(&output, &guard_for(&input, false)),
        Err(RunError::OutputExists { .. })
    ));
    assert!(check_output(&output, &guard_for(&input, true)).is_ok());
    assert!(check_output(&dir.join("fresh.br"), &guard_for(&input, false)).is_ok());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn directory_output_is_rejected() {
    let dir = scratch();
    let input = dir.join("in.txt");
    fs::write(&input, b"data").unwrap();
    assert!(matches!(
        check_output(&dir, &guard_for(&input, true)),
        Err(RunError::OutputUnsafe { .. })
    ));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn atomic_write_creates_replaces_and_cleans_up() {
    let dir = scratch();
    let input = dir.join("in.txt");
    let output = dir.join("out.br");
    fs::write(&input, b"data").unwrap();
    write_atomic(&output, b"first", &guard_for(&input, false)).unwrap();
    assert_eq!(fs::read(&output).unwrap(), b"first");
    assert!(matches!(
        write_atomic(&output, b"second", &guard_for(&input, false)),
        Err(RunError::OutputExists { .. })
    ));
    assert_eq!(fs::read(&output).unwrap(), b"first");
    write_atomic(&output, b"second", &guard_for(&input, true)).unwrap();
    assert_eq!(fs::read(&output).unwrap(), b"second");
    let leftovers: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|n| n.to_string_lossy().contains("krapfli"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn missing_destination_directory_fails_cleanly() {
    let dir = scratch();
    let input = dir.join("in.txt");
    fs::write(&input, b"data").unwrap();
    let dest = dir.join("nope").join("out.br");
    assert!(matches!(
        write_atomic(&dest, b"x", &guard_for(&input, false)),
        Err(RunError::Io { .. })
    ));
    fs::remove_dir_all(dir).unwrap();
}

/// The display text and I/O error kind of a failed result; fails the test when it succeeded or
/// is not an I/O failure.
fn io_failure<T>(result: Result<T, RunError>) -> (String, io::ErrorKind) {
    let error = result.err().unwrap();
    let kind = error
        .source()
        .and_then(|s| s.downcast_ref::<io::Error>())
        .map(io::Error::kind)
        .unwrap();
    (error.to_string(), kind)
}

/// A reader that fails with a chosen error kind after yielding `good` bytes.
struct Flaky {
    good: Vec<u8>,
    kind: io::ErrorKind,
    interruptions: u32,
}

impl Read for Flaky {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.interruptions > 0 {
            self.interruptions = self.interruptions.saturating_sub(1);
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        if self.good.is_empty() {
            return Err(io::Error::from(self.kind));
        }
        let n = self.good.len().min(buf.len());
        buf[..n].copy_from_slice(&self.good[..n]);
        self.good.drain(..n);
        Ok(n)
    }
}

#[test]
fn read_limited_retries_interrupted_reads_and_reports_other_errors() {
    let mut reader = Flaky {
        good: b"abc".to_vec(),
        kind: io::ErrorKind::BrokenPipe,
        interruptions: 3,
    };
    let (text, kind) = io_failure(read_limited(&mut reader, 100, None));
    assert!(text.starts_with("cannot read input: "), "{text}");
    assert_eq!(kind, io::ErrorKind::BrokenPipe);
    let mut ok = Flaky {
        good: Vec::new(),
        kind: io::ErrorKind::Other,
        interruptions: 2,
    };
    assert!(matches!(
        read_limited(&mut ok, 100, None),
        Err(RunError::Io { .. })
    ));
    let mut data: &[u8] = b"xyz";
    assert_eq!(read_limited(&mut data, 3, Some(3)).unwrap(), b"xyz");
}

#[test]
fn read_limited_reports_an_unsatisfiable_size_hint_as_out_of_memory() {
    let mut empty = io::empty();
    assert!(matches!(
        read_limited(&mut empty, usize::MAX, Some(u64::MAX)),
        Err(RunError::OutOfMemory)
    ));
}

#[test]
fn missing_input_file_names_the_escaped_path() {
    let dir = scratch();
    let missing = dir.join("no\u{1b}such");
    let spec = InputSpec::Path(missing.as_os_str().to_owned());
    let (text, kind) = io_failure(read_input(&spec, 1 << 20, &mut io::empty()));
    assert!(text.starts_with("cannot open input '"), "{text}");
    assert!(
        text.contains("no\\x1bsuch") || !text.contains('\u{1b}'),
        "{text}"
    );
    assert_eq!(kind, io::ErrorKind::NotFound);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn unreadable_input_file_reports_the_open_failure() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch();
    let input = dir.join("secret");
    fs::write(&input, b"data").unwrap();
    fs::set_permissions(&input, fs::Permissions::from_mode(0o000)).unwrap();
    if File::open(&input).is_ok() {
        // Running with privileges that ignore permissions; nothing to check.
        fs::remove_dir_all(dir).unwrap();
        return;
    }
    let spec = InputSpec::Path(input.as_os_str().to_owned());
    let (text, kind) = io_failure(read_input(&spec, 1 << 20, &mut io::empty()));
    assert!(text.starts_with("cannot open input '"), "{text}");
    assert!(text.contains("secret'"), "{text}");
    assert_eq!(kind, io::ErrorKind::PermissionDenied);
    fs::set_permissions(&input, fs::Permissions::from_mode(0o600)).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn with_path_fills_in_a_missing_path_only() {
    let bare = RunError::io("read input", None, io::Error::from(io::ErrorKind::Other));
    assert!(
        with_path(bare, "shown")
            .to_string()
            .starts_with("cannot read input 'shown': ")
    );
    let named = RunError::io(
        "read input",
        Some("kept".to_string()),
        io::Error::from(io::ErrorKind::Other),
    );
    assert!(
        with_path(named, "shown")
            .to_string()
            .starts_with("cannot read input 'kept': ")
    );
    assert!(matches!(
        with_path(RunError::InputTooLarge { limit: 4 }, "shown"),
        RunError::InputTooLarge { limit: 4 }
    ));
}

#[cfg(unix)]
#[test]
fn output_below_a_regular_file_cannot_be_inspected() {
    let dir = scratch();
    let input = dir.join("in.txt");
    fs::write(&input, b"data").unwrap();
    let dest = input.join("child.br");
    let (text, _) = io_failure(check_output(&dest, &guard_for(&input, true)));
    assert!(text.starts_with("cannot inspect output '"), "{text}");
    assert!(text.contains("child.br'"), "{text}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unsafe_destination_found_after_the_temp_file_is_written_leaves_nothing_behind() {
    let dir = scratch();
    let input = dir.join("in.txt");
    fs::write(&input, b"data").unwrap();
    let before = fs::read_dir(&dir).unwrap().count();
    // The destination is the input itself: rejected by the post-write check.
    assert!(matches!(
        write_atomic(&input, b"x", &guard_for(&input, true)),
        Err(RunError::SameFile { .. })
    ));
    // The destination is a directory.
    let sub = dir.join("sub");
    fs::create_dir(&sub).unwrap();
    assert!(matches!(
        write_atomic(&sub, b"x", &guard_for(&input, true)),
        Err(RunError::OutputUnsafe { .. })
    ));
    assert_eq!(fs::read(&input).unwrap(), b"data");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), before + 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_destination_that_appears_late_is_not_replaced_without_force() {
    let dir = scratch();
    let input = dir.join("in.txt");
    let output = dir.join("out.br");
    fs::write(&input, b"data").unwrap();
    let guard = guard_for(&input, false);
    let (mut file, mut temp) = create_temp(&dir, "out.br").unwrap();
    file.write_all(b"new").unwrap();
    drop(file);
    // The destination appears between the earlier check and the commit.
    fs::write(&output, b"raced").unwrap();
    assert!(matches!(
        commit(&output, &mut temp, guard.force, "out.br"),
        Err(RunError::OutputExists { .. })
    ));
    assert_eq!(fs::read(&output).unwrap(), b"raced");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn commit_with_force_renames_over_the_destination_and_disarms_cleanup() {
    let dir = scratch();
    let output = dir.join("out.br");
    fs::write(&output, b"old").unwrap();
    let (mut file, mut temp) = create_temp(&dir, "out.br").unwrap();
    file.write_all(b"new").unwrap();
    drop(file);
    let temp_path = temp.path.clone();
    commit(&output, &mut temp, true, "out.br").unwrap();
    assert!(!temp.armed);
    assert_eq!(fs::read(&output).unwrap(), b"new");
    assert!(!temp_path.exists());
    // A rename into a missing directory fails and reports the replace step.
    let (file, mut temp) = create_temp(&dir, "x").unwrap();
    drop(file);
    let (text, kind) = io_failure(commit(&dir.join("gone").join("x"), &mut temp, true, "x"));
    assert!(text.starts_with("cannot replace 'x': "), "{text}");
    assert_eq!(kind, io::ErrorKind::NotFound);
    assert!(temp.armed);
    drop(temp);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn temp_files_are_removed_on_drop_only_while_armed() {
    let dir = scratch();
    let (file, temp) = create_temp(&dir, "x").unwrap();
    drop(file);
    let path = temp.path.clone();
    assert!(path.exists());
    drop(temp);
    assert!(!path.exists());
    let (file, mut temp) = create_temp(&dir, "x").unwrap();
    drop(file);
    temp.armed = false;
    let path = temp.path.clone();
    drop(temp);
    assert!(path.exists());
    fs::remove_dir_all(dir).unwrap();
}

/// A sink whose `write` or `flush` fails, as chosen.
struct Broken {
    fail_write: bool,
}

impl Write for Broken {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.fail_write {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        } else {
            Ok(data.len())
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::TimedOut))
    }
}

#[test]
fn write_stream_writes_flushes_and_reports_failures() {
    let mut sink: Vec<u8> = Vec::new();
    write_stream(&mut sink, b"hello").unwrap();
    assert_eq!(sink, b"hello");
    let (text, kind) = io_failure(write_stream(&mut Broken { fail_write: true }, b"x"));
    assert!(text.starts_with("cannot write output: "), "{text}");
    assert_eq!(kind, io::ErrorKind::BrokenPipe);
    // A failing flush is reported too.
    let (text, kind) = io_failure(write_stream(&mut Broken { fail_write: false }, b"x"));
    assert!(text.starts_with("cannot write output: "), "{text}");
    assert_eq!(kind, io::ErrorKind::TimedOut);
}

#[test]
fn dir_of_and_canonical_dest_handle_bare_names() {
    assert_eq!(dir_of(Path::new("out.br")), PathBuf::from("."));
    assert_eq!(dir_of(Path::new("a/out.br")), PathBuf::from("a"));
    assert_eq!(canonical_dest(Path::new("/")), None);
    let dir = scratch();
    let canon = canonical_dest(&dir.join("x.br")).unwrap();
    assert_eq!(canon, fs::canonicalize(&dir).unwrap().join("x.br"));
    assert_eq!(canonical_dest(&dir.join("missing").join("x.br")), None);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn commit_without_force_reports_the_step_that_failed() {
    let dir = scratch();
    // The hard link cannot be made because the temporary file is gone. With no
    // destination the rename fallback runs, and its failure is what is reported.
    let (file, mut temp) = create_temp(&dir, "x").unwrap();
    drop(file);
    fs::remove_file(&temp.path).unwrap();
    let (text, kind) = io_failure(commit(&dir.join("fresh.br"), &mut temp, false, "fresh.br"));
    assert!(text.starts_with("cannot replace 'fresh.br': "), "{text}");
    assert_eq!(kind, io::ErrorKind::NotFound);
    assert!(temp.armed);
    // With a destination that exists the failure is not an existing-output
    // error, there is no fallback, and the destination is left alone.
    let existing = dir.join("there.br");
    fs::write(&existing, b"keep").unwrap();
    let (text, kind) = io_failure(commit(&existing, &mut temp, false, "there.br"));
    assert!(text.starts_with("cannot create 'there.br': "), "{text}");
    assert_eq!(kind, io::ErrorKind::NotFound);
    assert_eq!(fs::read(&existing).unwrap(), b"keep");
    drop(temp);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn commit_does_not_follow_a_symbolic_link_at_the_destination() {
    let dir = scratch();
    let target = dir.join("target.txt");
    fs::write(&target, b"precious").unwrap();
    let link = dir.join("out.br");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let (mut file, mut temp) = create_temp(&dir, "out.br").unwrap();
    file.write_all(b"new").unwrap();
    drop(file);
    assert!(matches!(
        commit(&link, &mut temp, false, "out.br"),
        Err(RunError::OutputExists { .. })
    ));
    assert_eq!(fs::read(&target).unwrap(), b"precious");
    drop(temp);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_successful_write_leaves_only_the_destination() {
    let dir = scratch();
    let input = dir.join("in.txt");
    fs::write(&input, b"data").unwrap();
    let output = dir.join("out.br");
    write_atomic(&output, b"packed", &guard_for(&input, false)).unwrap();
    assert_eq!(fs::read(&output).unwrap(), b"packed");
    let mut names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["in.txt", "out.br"]);
    assert_eq!(fs::read(&input).unwrap(), b"data");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn live_temp_files_are_registered_for_interrupt_cleanup_until_dropped() {
    let dir = scratch();
    let (file_a, a) = create_temp(&dir, "a").unwrap();
    let (file_b, b) = create_temp(&dir, "b").unwrap();
    drop((file_a, file_b));
    let registered = |path: &Path| temps().paths.iter().any(|p| p == path);
    assert!(registered(&a.path));
    assert!(registered(&b.path));
    let (path_a, path_b) = (a.path.clone(), b.path.clone());
    // Dropping one temporary file leaves the other one registered.
    drop(a);
    assert!(!registered(&path_a));
    assert!(registered(&path_b));
    drop(b);
    assert!(!registered(&path_b));
    fs::remove_dir_all(dir).unwrap();
}
