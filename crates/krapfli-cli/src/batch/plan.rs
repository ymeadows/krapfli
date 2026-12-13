//! Turning the inputs on the command line into a list of jobs, walking
//! directories for `--recursive`.

use crate::args::{InputSpec, Options, OutputSpec};
use crate::error::RunError;
use crate::escape::escape_os;
use crate::fsio;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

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

    /// The output name for JSON (`-` for standard output).
    #[must_use]
    pub fn json_output(&self) -> String {
        match &self.target {
            Target::Stdout => "-".to_string(),
            Target::File(p) => p.to_string_lossy().into_owned(),
        }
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

/// Whether a directory entry should be compressed: not already a `.br`
/// file, and not one of krapfli's own temporary files.
fn wanted(name: &OsStr) -> bool {
    let bytes = name.as_encoded_bytes();
    let temporary = bytes.starts_with(b".krapfli-") && bytes.ends_with(b".tmp");
    !bytes.ends_with(b".br") && !temporary
}

/// Collects the regular files under `root` in sorted path order, without
/// following symbolic links.
fn walk(opts: &Options, root: &Path, out: &mut Vec<Planned>) {
    // A stack of entries still to visit, the next one on top.
    let mut pending: Vec<(PathBuf, Kind)> = Vec::from([(root.to_path_buf(), Kind::Dir)]);
    while let Some((path, kind)) = pending.pop() {
        match kind {
            Kind::File => {
                let input = InputSpec::Path(path.into_os_string());
                let target = target_for(opts, &input);
                out.push(Planned::Job(Job { input, target }));
            }
            Kind::Dir => match read_sorted(&path) {
                Ok(entries) => pending.extend(entries.into_iter().rev()),
                Err(error) => {
                    let input = InputSpec::Path(path.into_os_string());
                    let target = target_for(opts, &input);
                    out.push(Planned::Failed(Job { input, target }, error));
                }
            },
            Kind::Other => {}
        }
    }
}

/// The kind of a directory entry, never following symbolic links.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Dir,
    File,
    Other,
}

fn read_sorted(dir: &Path) -> Result<Vec<(PathBuf, Kind)>, RunError> {
    let shown = || Some(escape_os(dir.as_os_str()));
    let reader = fs::read_dir(dir).map_err(|e| RunError::io("read directory", shown(), e))?;
    let mut entries: Vec<(OsString, Kind)> = Vec::new();
    for entry in reader {
        let entry = entry.map_err(|e| RunError::io("read directory", shown(), e))?;
        let kind = match entry.file_type() {
            Ok(t) if t.is_dir() => Kind::Dir,
            Ok(t) if t.is_file() && wanted(&entry.file_name()) => Kind::File,
            _ => Kind::Other,
        };
        entries.push((entry.file_name(), kind));
    }
    // Names in one directory are unique, so this orders by name.
    entries.sort_unstable();
    Ok(entries
        .into_iter()
        .map(|(name, kind)| (dir.join(name), kind))
        .collect())
}

#[cfg(test)]
mod tests;
