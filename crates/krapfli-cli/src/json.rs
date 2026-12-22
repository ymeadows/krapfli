// SPDX-License-Identifier: MIT
//! A tiny hand-written JSON emitter (output only).

use std::fmt::Write as _;

/// A JSON value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// An unsigned integer.
    Uint(u64),
    /// A signed integer.
    Int(i64),
    /// A decimal with two fraction digits, given in signed hundredths.
    SignedHundredths(i64),
    /// A non-negative decimal with two fraction digits, given in hundredths.
    Hundredths(u64),
    /// A string (escaped on output).
    Str(String),
    /// An array.
    Arr(Vec<Json>),
    /// An object; keys are static identifiers and are not escaped.
    Obj(Vec<(&'static str, Json)>),
}

impl Json {
    /// Renders the value as compact JSON text.
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::new();
        self.write_to(&mut out);
        out
    }

    fn write_to(&self, out: &mut String) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Self::Uint(n) => push_display(out, n),
            Self::Int(n) => push_display(out, n),
            Self::SignedHundredths(h) => {
                if *h < 0 {
                    out.push('-');
                }
                Self::Hundredths(h.unsigned_abs()).write_to(out);
            }
            Self::Hundredths(h) => {
                push_display(out, &h.checked_div(100).unwrap_or(0));
                out.push('.');
                let frac = h.checked_rem(100).unwrap_or(0);
                if frac < 10 {
                    out.push('0');
                }
                push_display(out, &frac);
            }
            Self::Str(s) => escape_into(s, out),
            Self::Arr(items) => write_list(out, '[', ']', items.iter(), |item, o| {
                item.write_to(o);
            }),
            Self::Obj(fields) => write_list(out, '{', '}', fields.iter(), |(key, value), o| {
                o.push('"');
                o.push_str(key);
                o.push_str("\":");
                value.write_to(o);
            }),
        }
    }
}

fn push_display(out: &mut String, value: &dyn std::fmt::Display) {
    write!(out, "{value}").ok();
}

fn write_list<T>(
    out: &mut String,
    open: char,
    close: char,
    items: impl Iterator<Item = T>,
    mut each: impl FnMut(T, &mut String),
) {
    out.push(open);
    for (i, item) in items.enumerate() {
        if i > 0 {
            out.push(',');
        }
        each(item, out);
    }
    out.push(close);
}

/// Appends `text` as a quoted, escaped JSON string.
fn escape_into(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if u32::from(c) < 0x20 || matches!(c, '\u{7f}' | '\u{2028}' | '\u{2029}') => {
                write!(out, "\\u{:04x}", u32::from(c)).ok();
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Standard base64 (RFC 4648, with `=` padding) of `bytes`.
#[must_use]
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digit = |n: u32| {
        let index = usize::try_from(n & 63).unwrap_or(0);
        ALPHABET.get(index).copied().map_or('=', char::from)
    };
    let push = |out: &mut String, [a, b, c]: [u8; 3], kept: usize| {
        let n = (u32::from(a) << 16) | (u32::from(b) << 8) | u32::from(c);
        out.push(digit(n >> 18));
        out.push(digit(n >> 12));
        out.push(if kept > 1 { digit(n >> 6) } else { '=' });
        out.push(if kept > 2 { digit(n) } else { '=' });
    };
    let mut out = String::new();
    let (groups, rest) = bytes.as_chunks::<3>();
    for group in groups {
        push(&mut out, *group, 3);
    }
    if !rest.is_empty() {
        let mut group = [0_u8; 3];
        for (slot, byte) in group.iter_mut().zip(rest) {
            *slot = *byte;
        }
        push(&mut out, group, rest.len());
    }
    out
}

/// Renders `text` as a quoted, escaped JSON string.
#[must_use]
pub fn quote(text: &str) -> String {
    let mut out = String::new();
    escape_into(text, &mut out);
    out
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
    fn escapes_specials() {
        assert_eq!(quote("a\"b\\c\nd\te\r"), r#""a\"b\\c\nd\te\r""#);
        assert_eq!(quote("\u{1}\u{1f}\u{8}\u{c}"), r#""\u0001\u001f\b\f""#);
        assert_eq!(quote("\u{7f}\u{2028}"), "\"\\u007f\\u2028\"");
    }

    #[test]
    fn base64_matches_rfc_4648() {
        let cases: [(&[u8], &str); 8] = [
            (b"", ""),
            (b"M", "TQ=="),
            (b"Ma", "TWE="),
            (b"Man", "TWFu"),
            (b"Many", "TWFueQ=="),
            (b"Many.", "TWFueS4="),
            (b"Many.!", "TWFueS4h"),
            (b"\xff\xfe\x00a.txt", "//4AYS50eHQ="),
        ];
        for (bytes, want) in cases {
            assert_eq!(base64(bytes), want, "{bytes:?}");
        }
    }

    #[test]
    fn keeps_unicode_and_plain_text() {
        assert_eq!(quote("caf\u{e9} \u{1f600}"), "\"caf\u{e9} \u{1f600}\"");
        assert_eq!(quote(""), "\"\"");
    }

    #[test]
    fn renders_nested_values() {
        let v = Json::Obj(vec![
            ("a", Json::Uint(7)),
            (
                "b",
                Json::Arr(vec![Json::Null, Json::Bool(true), Json::Bool(false)]),
            ),
            ("c", Json::Hundredths(1234)),
            ("d", Json::Hundredths(5)),
            ("e", Json::Str("x\"y".to_string())),
            ("f", Json::Arr(Vec::new())),
            ("g", Json::Int(-3)),
            ("h", Json::SignedHundredths(-1205)),
            ("i", Json::SignedHundredths(7)),
        ]);
        assert_eq!(
            v.render(),
            r#"{"a":7,"b":[null,true,false],"c":12.34,"d":0.05,"e":"x\"y","f":[],"g":-3,"h":-12.05,"i":0.07}"#
        );
    }

    #[test]
    fn hundredths_have_two_digits_and_zero_has_no_sign() {
        assert_eq!(Json::Hundredths(10).render(), "0.10");
        assert_eq!(Json::Hundredths(9).render(), "0.09");
        assert_eq!(Json::SignedHundredths(0).render(), "0.00");
    }
}
