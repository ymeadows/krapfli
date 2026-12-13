// SPDX-License-Identifier: MIT
//! Turning the inputs on the command line into a list of jobs, walking
//! directories for `--recursive`.

use crate::args::{InputSpec, Options, OutputSpec};
use crate::error::RunError;
use crate::escape::escape_os;
use crate::fsio::walk::{WalkDir, Walked};
use crate::fsio::{self, Info, Kind};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where one job's result goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Standard output.
    Stdout,
    /// A file.
    File(PathBuf),
}

/// One file to compress.
#[derive(Debug, Clone)]
pub struct Job {
    /// The input.
    pub input: InputSpec,
    /// The output.
    pub target: Target,
    /// For a file found by `--recursive`: how to reach it again safely. Its
    /// output is then created in the directory its input was opened in.
    pub walked: Option<Arc<Walked>>,
}

impl Job {
    /// The input name as shown on a terminal (escaped).
    #[must_use]
    pub fn shown_input(&self) -> String {
        match &self.input {
            InputSpec::Stdin => "(standard input)".to_string(),
            InputSpec::Path(p) => escape_os(p),
        }
    }

    /// The output name as shown on a terminal (escaped).
    #[must_use]
    pub fn shown_output(&self) -> String {
        match &self.target {
            Target::Stdout => "(standard output)".to_string(),
            Target::File(p) => escape_os(p.as_os_str()),
        }
    }

    /// The input name for JSON (`-` for standard input).
    #[must_use]
    pub fn json_input(&self) -> String {
        match &self.input {
            InputSpec::Stdin => "-".to_string(),
            InputSpec::Path(p) => p.to_string_lossy().into_owned(),
        }
    }

    /// The input name's raw bytes in base64, only when the name is not valid
    /// UTF-8 (`json_input` then holds a lossy form of it).
    #[must_use]
    pub fn json_input_b64(&self) -> Option<String> {
        match &self.input {
            InputSpec::Stdin => None,
            InputSpec::Path(p) => raw_b64(p),
        }
    }

    /// The output name's raw bytes in base64, only when the name is not
    /// valid UTF-8.
    #[must_use]
    pub fn json_output_b64(&self) -> Option<String> {
        match &self.target {
            Target::Stdout => None,
            Target::File(p) => raw_b64(p.as_os_str()),
        }
    }

    /// The output name for JSON (`-` for standard output).
    #[must_use]
    pub fn json_output(&self) -> String {
        match &self.target {
            Target::Stdout => "-".to_string(),
            Target::File(p) => p.to_string_lossy().into_owned(),
        }
    }
}

/// The bytes of a name that is not valid UTF-8, in base64. Only Unix names
/// are plain bytes; elsewhere this is always `None`.
fn raw_b64(name: &OsStr) -> Option<String> {
    if name.to_str().is_some() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(crate::json::base64(name.as_bytes()))
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// A planned job, or an input that failed before it could become one.
#[derive(Debug)]
pub enum Planned {
    /// Compress this.
    Job(Job),
    /// This input (or directory entry) cannot be compressed.
    Failed(Job, RunError),
}

fn target_for(opts: &Options, input: &InputSpec) -> Target {
    match (&opts.output, input) {
        (OutputSpec::Stdout, _) | (OutputSpec::Default, InputSpec::Stdin) => Target::Stdout,
        (OutputSpec::Path(p), _) => Target::File(PathBuf::from(p)),
        (OutputSpec::Default, InputSpec::Path(p)) => Target::File(fsio::default_output(p)),
    }
}

/// Expands the inputs into jobs, in command-line order; directories (with
/// `--recursive`) contribute their files in sorted order.
#[must_use]
pub fn plan(opts: &Options) -> Vec<Planned> {
    let mut out = Vec::new();
    for input in &opts.inputs {
        let job = Job {
            input: input.clone(),
            target: target_for(opts, input),
            walked: None,
        };
        match input {
            InputSpec::Path(p) if opts.recursive && Path::new(p).is_dir() => {
                walk(opts, Path::new(p), &mut out);
            }
            _ => out.push(Planned::Job(job)),
        }
    }
    out
}

/// The identities of every input file of the plan (and of the file standard
/// input is redirected from, when it is an input), so that no output of the
/// run replaces any of them.
#[must_use]
pub fn input_set(planned: &[Planned], stdin_id: Option<fsio::FileId>) -> fsio::InputSet {
    let mut set = fsio::InputSet::default();
    for item in planned {
        if let Planned::Job(job) = item
            && let Some(id) = job_id(job, stdin_id)
        {
            set.insert(id);
        }
    }
    set
}

/// Identity of a job's input file, as known at planning.
#[must_use]
pub fn job_id(job: &Job, stdin_id: Option<fsio::FileId>) -> Option<fsio::FileId> {
    match (&job.walked, &job.input) {
        (Some(w), _) => Some(w.id()),
        (None, InputSpec::Path(p)) => fsio::path_id(Path::new(p)),
        (None, InputSpec::Stdin) => stdin_id,
    }
}

/// Whether a directory entry should be compressed: not already a `.br`
/// file, and not one of krapfli's own temporary files.
fn wanted(name: &OsStr) -> bool {
    let bytes = name.as_encoded_bytes();
    let temporary = bytes.starts_with(b".krapfli-") && bytes.ends_with(b".tmp");
    !bytes.ends_with(b".br") && !temporary
}

/// An entry still to visit: its open parent, name, path, and what it is.
struct Pending {
    parent: Arc<WalkDir>,
    name: OsString,
    path: PathBuf,
    info: Info,
}

/// Collects the regular files under `root` in sorted path order, without
/// following symbolic links. Each directory is opened relative to its
/// parent (see [`fsio::walk`]); a directory stays open only while entries
/// of it are still to visit.
fn walk(opts: &Options, root: &Path, out: &mut Vec<Planned>) {
    let failed = |path: &Path, error| {
        let input = InputSpec::Path(path.as_os_str().to_os_string());
        let target = target_for(opts, &input);
        let job = Job {
            input,
            target,
            walked: None,
        };
        Planned::Failed(job, error)
    };
    let mut pending: Vec<Pending> = Vec::new();
    match WalkDir::open_root(root).map_err(|e| read_error(root, e)) {
        Ok(dir) => push_entries(&Arc::new(dir), root, &mut pending, out, &failed),
        Err(error) => out.push(failed(root, error)),
    }
    while let Some(next) = pending.pop() {
        match next.info.kind {
            Kind::File => {
                let input = InputSpec::Path(next.path.into_os_string());
                let target = target_for(opts, &input);
                let walked = Some(Arc::new(next.parent.file(&next.name, next.info.id)));
                out.push(Planned::Job(Job {
                    input,
                    target,
                    walked,
                }));
            }
            Kind::Dir => match next.parent.child(&next.name) {
                Ok(dir) => push_entries(&Arc::new(dir), &next.path, &mut pending, out, &failed),
                Err(e) => out.push(failed(&next.path, read_error(&next.path, e))),
            },
            Kind::Symlink | Kind::Other => {}
        }
    }
}

fn read_error(dir: &Path, e: std::io::Error) -> RunError {
    RunError::io("read directory", Some(escape_os(dir.as_os_str())), e)
}

/// Lists `dir` and puts its wanted entries on the stack, the first name on top.
fn push_entries(
    dir: &Arc<WalkDir>,
    path: &Path,
    pending: &mut Vec<Pending>,
    out: &mut Vec<Planned>,
    failed: &dyn Fn(&Path, RunError) -> Planned,
) {
    let mut entries = match dir.entries() {
        Ok(entries) => entries,
        Err(e) => {
            out.push(failed(path, read_error(path, e)));
            return;
        }
    };
    entries
        .retain(|(name, info)| info.kind == Kind::Dir || (info.kind == Kind::File && wanted(name)));
    // Names in one directory are unique, so this orders by name.
    entries.sort_unstable();
    pending.extend(entries.into_iter().rev().map(|(name, info)| Pending {
        parent: Arc::clone(dir),
        path: path.join(&name),
        name,
        info,
    }));
}

#[cfg(test)]
mod tests;
