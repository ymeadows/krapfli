// SPDX-License-Identifier: MIT
//! Escaping of untrusted text before it reaches a terminal.

use std::ffi::OsStr;

/// Longest escaped text shown, in input characters.
const MAX_SHOWN_CHARS: usize = 200;

/// Escapes an untrusted string so it is safe to print: only printable ASCII
/// passes through; backslashes, control characters, and non-ASCII characters
/// become escape sequences. Long text is truncated with `...`.
#[must_use]
pub fn escape_str(text: &str) -> String {
    let mut out = String::new();
    for (shown, ch) in text.chars().enumerate() {
        if shown >= MAX_SHOWN_CHARS {
            out.push_str("...");
            break;
        }
        if (ch.is_ascii_graphic() && ch != '\\') || ch == ' ' {
            out.push(ch);
        } else {
            out.extend(ch.escape_default());
        }
    }
    out
}

/// Escapes an operating-system string (for example a file name), replacing
/// invalid UTF-8 with the Unicode replacement character before escaping.
#[must_use]
pub fn escape_os(text: &OsStr) -> String {
    escape_str(&text.to_string_lossy())
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
mod tests {
    use super::*;

    #[test]
    fn printable_ascii_is_kept() {
        assert_eq!(escape_str("dir/file-1.js"), "dir/file-1.js");
    }

    #[test]
    fn control_and_escape_bytes_are_escaped() {
        assert_eq!(escape_str("a\x1b[31mb\nc"), "a\\u{1b}[31mb\\nc");
        assert_eq!(escape_str("back\\slash"), "back\\\\slash");
    }

    #[test]
    fn quotes_and_spaces_are_kept_as_typed() {
        assert_eq!(escape_str("it's a \"name\""), "it's a \"name\"");
    }

    #[test]
    fn non_ascii_is_escaped() {
        assert_eq!(escape_str("caf\u{e9}"), "caf\\u{e9}");
    }

    #[test]
    fn long_text_is_truncated() {
        let long = "a".repeat(500);
        let shown = escape_str(&long);
        assert_eq!(shown.len(), MAX_SHOWN_CHARS + 3);
        assert!(shown.ends_with("..."));
    }

    #[cfg(unix)]
    #[test]
    fn invalid_utf8_file_names_are_escaped() {
        use std::os::unix::ffi::OsStrExt;
        let name = OsStr::from_bytes(b"bad\xff\x07name");
        let shown = escape_os(name);
        assert!(shown.is_ascii());
        assert!(!shown.contains('\x07'));
    }
}
