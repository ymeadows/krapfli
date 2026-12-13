// SPDX-License-Identifier: MIT
//! Reference documentation generated from the option table: the man page
//! `docs/krapfli.1` and the options section of `docs/CLI.md`. Tests compare
//! both files with this output, so help, completions, and docs cannot drift
//! (run the tests with `KRAPFLI_BLESS=1` to regenerate them).

use crate::args::spec::{Group, OPTIONS, OptSpec};
use crate::help::{EXAMPLES, HOME_URL};
use crate::version::VERSION;
use std::fmt::Write as _;

/// Escapes text for roff.
fn roff(text: &str) -> String {
    let escaped = text.replace('\\', "\\e").replace('-', "\\-");
    if escaped.starts_with('.') || escaped.starts_with('\'') {
        format!("\\&{escaped}")
    } else {
        escaped
    }
}

fn names(o: &OptSpec) -> String {
    let value = o.value.map_or_else(String::new, |v| format!(" {v}"));
    match o.short {
        Some(c) => format!("-{c}, {}{value}", o.long),
        None => format!("{}{value}", o.long),
    }
}

/// Exit status table: (code, meaning).
pub const EXIT_CODES: &[(&str, &str)] = &[
    (
        "0",
        "Success: every file was written, skipped on purpose, or (with --dry-run) checked.",
    ),
    (
        "1",
        "A runtime error: at least one file failed. The other files were still processed.",
    ),
    (
        "2",
        "A usage error: unknown option, bad value, or conflicting options. Nothing was done.",
    ),
    (
        "129",
        "Hung up by SIGHUP (the terminal was closed). Temporary files were removed.",
    ),
    (
        "130",
        "Interrupted by SIGINT (Ctrl-C). Temporary files were removed.",
    ),
    (
        "143",
        "Terminated by SIGTERM. Temporary files were removed.",
    ),
];

/// Environment variables: (name, meaning).
pub const ENVIRONMENT: &[(&str, &str)] = &[
    ("KRAPFLI_EFFORT", "Default for --effort."),
    ("KRAPFLI_THREADS", "Default for --threads."),
    ("KRAPFLI_JOBS", "Default for --jobs."),
    ("KRAPFLI_MEMORY_LIMIT", "Default for --memory-limit."),
    (
        "NO_COLOR",
        "When set and not empty, --color auto does not use color.",
    ),
    (
        "TERM",
        "When dumb, --color auto does not use color and no progress line is drawn.",
    ),
];

fn option_text(o: &OptSpec) -> String {
    let mut text = capitalized(o.help);
    text.push('.');
    if !o.detail.is_empty() {
        write!(text, " {}", o.detail).ok();
    }
    if let Some(var) = o.env {
        write!(text, " Default from {var}.").ok();
    }
    text
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// The man page.
#[must_use]
pub fn man_page() -> String {
    let mut out = String::new();
    writeln!(
        out,
        ".\\\" Generated from the krapfli option table; do not edit."
    )
    .ok();
    writeln!(
        out,
        ".TH KRAPFLI 1 \"\" \"krapfli {VERSION}\" \"User Commands\""
    )
    .ok();
    out.push_str(".SH NAME\nkrapfli \\- ultra\\-high\\-effort Brotli encoder\n");
    out.push_str(".SH SYNOPSIS\n.B krapfli\n[\\fIOPTIONS\\fR] \\fIINPUT\\fR...\n.br\n");
    out.push_str(".B krapfli\n[\\fIOPTIONS\\fR] \\-r \\fIDIR\\fR...\n");
    out.push_str(".SH DESCRIPTION\n");
    out.push_str(&roff(
        "krapfli compresses each INPUT to INPUT.br with a standard RFC 7932 Brotli stream \
         that decodes to the input and is never larger than stock brotli -q 11. INPUT '-' \
         reads standard input and writes standard output. Human-readable messages go to \
         standard error; standard output carries only compressed data or requested \
         machine-readable output.",
    ));
    out.push('\n');
    for group in Group::ALL {
        writeln!(out, ".SS {}", roff(group.title())).ok();
        for o in OPTIONS.iter().filter(|o| o.group == group) {
            writeln!(
                out,
                ".TP\n.B {}\n{}",
                roff(&names(o)),
                roff(&option_text(o))
            )
            .ok();
        }
    }
    out.push_str(".SH ENVIRONMENT\n");
    for (name, text) in ENVIRONMENT {
        writeln!(out, ".TP\n.B {}\n{}", roff(name), roff(text)).ok();
    }
    out.push_str(".SH EXIT STATUS\n");
    for (code, text) in EXIT_CODES {
        writeln!(out, ".TP\n.B {code}\n{}", roff(text)).ok();
    }
    out.push_str(".SH EXAMPLES\n");
    for (cmd, what) in EXAMPLES {
        writeln!(out, ".TP\n.B {}\n{}", roff(cmd), roff(&capitalized(what))).ok();
    }
    writeln!(
        out,
        ".SH SEE ALSO\n{}",
        roff(&format!("{HOME_URL}/blob/main/docs/CLI.md"))
    )
    .ok();
    writeln!(out, ".SH BUGS\n{}", roff(&format!("{HOME_URL}/issues"))).ok();
    out
}

/// Escapes text for a Markdown table cell.
fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

/// The options reference of `docs/CLI.md` (between the generated markers).
#[must_use]
pub fn markdown_options() -> String {
    let mut out = String::new();
    for group in Group::ALL {
        writeln!(out, "\n### {}\n", group.title()).ok();
        out.push_str("| Option | Description |\n| --- | --- |\n");
        for o in OPTIONS.iter().filter(|o| o.group == group) {
            writeln!(out, "| `{}` | {} |", names(o), cell(&option_text(o))).ok();
        }
    }
    out.push_str("\n### Environment variables\n\n| Variable | Meaning |\n| --- | --- |\n");
    for (name, text) in ENVIRONMENT {
        writeln!(out, "| `{name}` | {} |", cell(text)).ok();
    }
    out.push_str("\n### Exit codes\n\n| Code | Meaning |\n| --- | --- |\n");
    for (code, text) in EXIT_CODES {
        writeln!(out, "| {code} | {} |", cell(text)).ok();
    }
    out
}

#[cfg(test)]
mod tests;
