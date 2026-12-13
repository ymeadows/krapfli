#![allow(
// SPDX-License-Identifier: MIT
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::*;
use crate::args::{Command, parse_args};
use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "krapfli-plan-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn options(args: &[&OsStr]) -> Options {
    let owned: Vec<OsString> = args.iter().map(|a| (*a).to_owned()).collect();
    match parse_args(&owned) {
        Ok(Command::Run(o)) => *o,
        other => panic!("{other:?}"),
    }
}

fn names(planned: &[Planned], root: &Path) -> Vec<String> {
    planned
        .iter()
        .map(|p| match p {
            Planned::Job(job) => job.json_input(),
            Planned::Failed(job, _) => format!("FAILED {}", job.json_input()),
        })
        .map(|n| n.replace(&format!("{}/", root.display()), ""))
        .collect()
}

#[test]
fn recursive_walk_is_sorted_and_skips_links_br_and_temporaries() {
    let root = scratch();
    fs::create_dir_all(root.join("b/deeper")).unwrap();
    fs::create_dir_all(root.join("a")).unwrap();
    for name in [
        "z.js",
        "a/1.css",
        "b/deeper/x.svg",
        "b/2.html",
        "done.js.br",
        ".krapfli-1-2-3.tmp",
        ".hidden",
    ] {
        fs::write(root.join(name), b"data").unwrap();
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("z.js"), root.join("link.js")).unwrap();
        std::os::unix::fs::symlink(root.join("b"), root.join("linkdir")).unwrap();
    }
    let planned = plan(&options(&[OsStr::new("-r"), root.as_os_str()]));
    assert_eq!(
        names(&planned, &root),
        [".hidden", "a/1.css", "b/2.html", "b/deeper/x.svg", "z.js"]
    );
    for p in &planned {
        let Planned::Job(job) = p else { panic!() };
        assert_eq!(job.json_output(), format!("{}.br", job.json_input()));
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn files_keep_command_line_order_and_directories_need_r() {
    let root = scratch();
    fs::write(root.join("f"), b"x").unwrap();
    let f = root.join("f");
    let planned = plan(&options(&[
        f.as_os_str(),
        root.as_os_str(),
        OsStr::new("missing"),
    ]));
    assert_eq!(planned.len(), 3);
    // Without -r a directory stays a job; reading it fails with a hint.
    assert!(matches!(planned[1], Planned::Job(_)));
    let planned = plan(&options(&[
        OsStr::new("-r"),
        f.as_os_str(),
        root.as_os_str(),
    ]));
    assert_eq!(names(&planned, &root), ["f", "f"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn targets_follow_output_options() {
    let o = options(&[OsStr::new("-o"), OsStr::new("x.br"), OsStr::new("in")]);
    let Planned::Job(job) = &plan(&o)[0] else {
        panic!()
    };
    assert_eq!(job.target, Target::File(PathBuf::from("x.br")));
    let o = options(&[OsStr::new("-")]);
    let Planned::Job(job) = &plan(&o)[0] else {
        panic!()
    };
    assert_eq!(job.target, Target::Stdout);
    assert_eq!(
        (job.json_input(), job.json_output()),
        ("-".into(), "-".into())
    );
    assert_eq!(job.shown_input(), "(standard input)");
}

#[test]
fn wanted_names() {
    assert!(wanted(OsStr::new("a.js")));
    assert!(wanted(OsStr::new(".krapfli-notes")));
    assert!(!wanted(OsStr::new("a.js.br")));
    assert!(!wanted(OsStr::new(".krapfli-9-9-0.tmp")));
}
