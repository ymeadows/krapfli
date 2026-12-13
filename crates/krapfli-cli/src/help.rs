// SPDX-License-Identifier: MIT
//! `--help` and the short usage shown when krapfli runs with no arguments,
//! both rendered from the option table.

use crate::args::spec::{Group, OPTIONS};
use std::fmt::Write as _;

/// The project home page, which hosts the documentation.
pub const HOME_URL: &str = "https://github.com/ymeadows/krapfli";

/// Width of the option column in `--help`.
pub const OPTION_COLUMN: usize = 25;

const SUMMARY: &str = "krapfli: ultra-high-effort Brotli encoder (standard RFC 7932 output)";

/// Examples shared by the short usage, `--help`, and the man page:
/// (command, what it does).
pub const EXAMPLES: &[(&str, &str)] = &[
    ("krapfli app.js", "write app.js.br"),
    (
        "krapfli -r --if-smaller dist",
        "every file under dist, in parallel",
    ),
    (
        "krapfli --effort 100 -o out.br in",
        "work harder, write out.br",
    ),
    (
        "krapfli -c - < in.json > in.json.br",
        "standard input to standard output",
    ),
    (
        "krapfli --json --quiet -r dist",
        "JSON lines for scripts and agents",
    ),
];

const FOOTER: &str = "\
Cores: --jobs files run at once, each on --threads threads. By default
  jobs times threads fits the cores. Output never depends on either.
Environment: KRAPFLI_EFFORT, KRAPFLI_THREADS, KRAPFLI_JOBS, and
  KRAPFLI_MEMORY_LIMIT set defaults (flags win). NO_COLOR turns color off.
Guarantees: the output decodes to the input, is never larger than stock
  'brotli -q 11' (or the input stream, with --recompress), is never left
  partially written, and depends only on the input, the options, and
  --seed (not on --jobs or --threads), except under --time-limit.
Exit codes: 0 success, 1 a file failed, 2 usage error, 130 interrupted.
";

fn push_examples(out: &mut String, count: usize) {
    out.push_str("Examples:\n");
    let width = EXAMPLES
        .iter()
        .take(count)
        .map(|(cmd, _)| cmd.len())
        .max()
        .unwrap_or(0);
    for (cmd, what) in EXAMPLES.iter().take(count) {
        writeln!(out, "  {cmd:<width$}  {what}").ok();
    }
}

/// The full `--help` text.
#[must_use]
pub fn full() -> String {
    let mut out = String::new();
    writeln!(out, "{SUMMARY}\n").ok();
    out.push_str("Usage: krapfli [OPTIONS] INPUT...\n");
    out.push_str("       krapfli [OPTIONS] -r DIR...\n");
    out.push_str("INPUT '-' is standard input, written to standard output.\n\n");
    push_examples(&mut out, EXAMPLES.len());
    for group in Group::ALL {
        writeln!(out, "\n{}:", group.title()).ok();
        for opt in OPTIONS.iter().filter(|o| o.group == group) {
            writeln!(out, "  {:<OPTION_COLUMN$}{}", opt.synopsis(), opt.help).ok();
        }
    }
    out.push('\n');
    out.push_str(FOOTER);
    writeln!(out, "\nDocumentation: {HOME_URL}/blob/main/docs/CLI.md").ok();
    writeln!(out, "Issues: {HOME_URL}/issues").ok();
    out
}

/// The short usage printed (to standard error) when no arguments are given.
#[must_use]
pub fn short() -> String {
    let mut out = String::new();
    writeln!(out, "{SUMMARY}\n").ok();
    out.push_str("Usage: krapfli [OPTIONS] INPUT...\n\n");
    push_examples(&mut out, 4);
    out.push_str("\nRun 'krapfli --help' for all options.\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_fits_80_columns_and_60_lines() {
        let text = full();
        assert!(text.lines().count() <= 60, "{} lines", text.lines().count());
        for line in text.lines() {
            assert!(line.chars().count() <= 80, "too long: {line}");
        }
        assert!(text.starts_with(SUMMARY));
        assert!(text.trim_end().ends_with("/issues"));
    }

    #[test]
    fn help_lists_every_option_and_leads_with_examples() {
        let text = full();
        for opt in OPTIONS {
            assert!(text.contains(&opt.synopsis()), "{}", opt.long);
        }
        let examples = text.find("Examples:").unwrap();
        let options = text.find("Input and output:").unwrap();
        assert!(examples < options);
    }

    #[test]
    fn short_usage_points_to_help() {
        let text = short();
        assert!(text.contains("--help"));
        assert!(text.lines().count() <= 15);
        assert_eq!(text.matches("  krapfli ").count(), 4);
    }

    #[test]
    fn no_dashes_that_read_as_punctuation() {
        for text in [full(), short()] {
            assert!(!text.contains('\u{2014}') && !text.contains('\u{2013}'));
        }
    }
}
