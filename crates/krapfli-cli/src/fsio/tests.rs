#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::*;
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
        Err(RunError::NotRegular { .. })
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
