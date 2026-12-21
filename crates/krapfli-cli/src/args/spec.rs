// SPDX-License-Identifier: MIT
//! The option table: the single source for parsing, `--help`, shell
//! completions, and the reference documentation (`docs/krapfli.1` and
//! `docs/CLI.md`), so they cannot drift apart.

/// The section of `--help` an option is listed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Where results go, and which files are compressed.
    Files,
    /// How hard the encoder works.
    Compression,
    /// What is printed.
    Reporting,
    /// Help, version, completions.
    Info,
}

impl Group {
    /// Every group, in `--help` order.
    pub const ALL: [Self; 4] = [Self::Files, Self::Compression, Self::Reporting, Self::Info];

    /// The section heading.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Files => "Input and output",
            Self::Compression => "Compression",
            Self::Reporting => "Output and reporting",
            Self::Info => "Information",
        }
    }
}

/// What a shell should complete for an option value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Complete {
    /// Nothing in particular.
    Nothing,
    /// A file name.
    File,
    /// One of a fixed set of words.
    Words(&'static [&'static str]),
}

/// One command-line option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptSpec {
    /// The long name, with its leading `--`.
    pub long: &'static str,
    /// The short letter, if any.
    pub short: Option<char>,
    /// The value placeholder, for options that take one.
    pub value: Option<&'static str>,
    /// The `--help` section.
    pub group: Group,
    /// One line for `--help` (at most 52 characters, so lines fit 80 columns).
    pub help: &'static str,
    /// Extra detail for the reference documentation; empty when `help` says it all.
    pub detail: &'static str,
    /// The environment variable that supplies a default, if any.
    pub env: Option<&'static str>,
    /// Shell completion for the value.
    pub complete: Complete,
}

const fn flag(
    long: &'static str,
    short: Option<char>,
    group: Group,
    help: &'static str,
) -> OptSpec {
    OptSpec {
        long,
        short,
        value: None,
        group,
        help,
        detail: "",
        env: None,
        complete: Complete::Nothing,
    }
}

const fn valued(
    long: &'static str,
    short: Option<char>,
    value: &'static str,
    group: Group,
    help: &'static str,
) -> OptSpec {
    OptSpec {
        long,
        short,
        value: Some(value),
        group,
        help,
        detail: "",
        env: None,
        complete: Complete::Nothing,
    }
}

impl OptSpec {
    const fn detail(mut self, detail: &'static str) -> Self {
        self.detail = detail;
        self
    }

    const fn env(mut self, name: &'static str) -> Self {
        self.env = Some(name);
        self
    }

    const fn complete(mut self, complete: Complete) -> Self {
        self.complete = complete;
        self
    }

    /// The left column of `--help`, for example `-o, --output FILE`.
    #[must_use]
    pub fn synopsis(&self) -> String {
        let short = self
            .short
            .map_or_else(|| "    ".to_string(), |c| format!("-{c}, "));
        let value = self.value.map_or_else(String::new, |v| format!(" {v}"));
        format!("{short}{}{value}", self.long)
    }
}

/// Shell names accepted by `--completions`.
pub const SHELLS: &[&str] = &["bash", "zsh", "fish"];
/// Values of `--color`.
pub const COLOR_WORDS: &[&str] = &["auto", "always", "never"];

/// Every option, in `--help` order within each group.
pub const OPTIONS: &[OptSpec] = &[
    valued("--output", Some('o'), "FILE", Group::Files, "write to FILE instead of INPUT.br (one input)")
        .detail("Never replaces an existing file without --force, and never the input itself.")
        .complete(Complete::File),
    flag("--stdout", Some('c'), Group::Files, "write to standard output (one input)")
        .detail("Refused when standard output is a terminal."),
    flag("--force", Some('f'), Group::Files, "replace existing output files (never an input)"),
    flag("--recursive", Some('r'), Group::Files, "compress every file under each DIR argument")
        .detail(
            "Symbolic links are never followed, and files ending in .br and krapfli's own \
             temporary files are skipped. Files are visited in sorted order.",
        ),
    valued("--jobs", Some('j'), "N", Group::Files, "files compressed at once (default: see below)")
        .detail(
            "Defaults to the number of cores, at most the number of files. Jobs share the \
             cores: each job gets cores/N threads unless --threads is given.",
        )
        .env("KRAPFLI_JOBS"),
    flag("--dry-run", Some('n'), Group::Files, "show what would be done; write nothing")
        .detail("Checks inputs and outputs as a real run would, but compresses nothing."),
    flag("--if-smaller", None, Group::Files, "skip a file whose .br would not be smaller")
        .detail("The file is reported as skipped, and nothing is written or removed."),
    flag("--skip-existing", None, Group::Files, "skip inputs whose output file already exists")
        .detail(
            "Like rsync --ignore-existing: an existing output file is kept even when it is \
             older than its input, and the input is reported as skipped before any \
             compression. Not with --force or standard output.",
        ),
    valued("--min-size", None, "SIZE", Group::Files, "skip inputs smaller than SIZE, e.g. 1K"),
    valued("--effort", None, "N", Group::Compression, "effort: 1, 5 (default), 10, 100, or 1000")
        .detail(
            "Any level from 1 to 1000 is accepted. Levels 2 to 5, 6 to 10, and 11 to 99 each \
             do the same work; a higher preset is never larger than a lower one.",
        )
        .env("KRAPFLI_EFFORT"),
    valued("--iterations", None, "N", Group::Compression, "passes of the top effort tier"),
    valued("--threads", None, "N", Group::Compression, "threads per file (default: cores/jobs, max 8)")
        .detail("Output never depends on the thread count.")
        .env("KRAPFLI_THREADS"),
    valued("--time-limit", None, "SECS", Group::Compression, "start no new work after SECS; keep the best")
        .detail(
            "Checked between seeds, tiers, meta-blocks, rounds, and restarts. The output then \
             depends on timing.",
        ),
    valued("--memory-limit", None, "SIZE", Group::Compression, "memory budget per run, e.g. 512M or 2G")
        .detail(
            "Covers the data, the seed encoders, and every optimizer run; an input whose stock \
             seed does not fit is refused, and optimization degrades to fit. The output may \
             then differ from an unlimited run, but not with --threads. With --jobs the \
             budget is split between jobs.",
        )
        .env("KRAPFLI_MEMORY_LIMIT"),
    valued("--seed", None, "N", Group::Compression, "seed for randomized decisions (default 0)"),
    valued("--lgwin", None, "N", Group::Compression, "largest window size exponent, 10 to 24"),
    flag("--recompress", None, Group::Compression, "treat inputs as Brotli streams to shrink"),
    flag("--quiet", Some('q'), Group::Reporting, "print errors only"),
    flag("--verbose", Some('v'), Group::Reporting, "print per-candidate statistics"),
    flag("--json", None, Group::Reporting, "print one JSON object per file on stdout")
        .detail("Newline-delimited JSON; see the schema in docs/CLI.md. Not with --stdout."),
    valued("--stats-json", None, "PATH", Group::Reporting, "write detailed statistics (one input)")
        .detail("PATH '-' means standard output.")
        .complete(Complete::File),
    valued("--color", None, "WHEN", Group::Reporting, "color on stderr: auto, always, or never")
        .detail("auto (the default) uses color only on a terminal, when NO_COLOR is unset and TERM is not dumb.")
        .complete(Complete::Words(COLOR_WORDS)),
    flag("--no-color", None, Group::Reporting, "same as --color never"),
    flag("--help", Some('h'), Group::Info, "print this help"),
    flag("--version", Some('V'), Group::Info, "print the version (with --json: as JSON)"),
    valued("--completions", None, "SHELL", Group::Info, "print a bash, zsh, or fish completion script")
        .complete(Complete::Words(SHELLS)),
];

/// Looks up an option by long name (with `--`).
#[must_use]
pub fn by_long(name: &str) -> Option<&'static OptSpec> {
    OPTIONS.iter().find(|o| o.long == name)
}

/// Looks up an option by short letter.
#[must_use]
pub fn by_short(letter: char) -> Option<&'static OptSpec> {
    OPTIONS.iter().find(|o| o.short == Some(letter))
}

#[cfg(test)]
mod tests;
