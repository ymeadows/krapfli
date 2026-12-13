// SPDX-License-Identifier: MIT
//! A minimal JSON parser, enough to validate the tool's statistics output.
#![allow(
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test-only parser that fails the test by panicking on malformed JSON"
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

#[derive(Debug, PartialEq)]
pub(crate) enum Value {
    Null,
    Bool(bool),
    Number(String),
    Str(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    pub(crate) fn get(&self, key: &str) -> &Value {
        match self {
            Value::Object(fields) => match fields.iter().find(|(k, _)| k == key) {
                Some((_, v)) => v,
                None => panic!("missing field {key}"),
            },
            other => panic!("not an object: {other:?}"),
        }
    }

    pub(crate) fn try_u64(&self) -> Option<u64> {
        match self {
            Value::Number(n) => n.parse().ok(),
            _ => None,
        }
    }

    pub(crate) fn as_u64(&self) -> u64 {
        self.try_u64()
            .unwrap_or_else(|| panic!("not an integer: {self:?}"))
    }

    pub(crate) fn as_str(&self) -> &str {
        match self {
            Value::Str(s) => s,
            other => panic!("not a string: {other:?}"),
        }
    }

    pub(crate) fn as_array(&self) -> &[Value] {
        match self {
            Value::Array(a) => a,
            other => panic!("not an array: {other:?}"),
        }
    }

    pub(crate) fn as_bool(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            other => panic!("not a bool: {other:?}"),
        }
    }

    pub(crate) fn is_number(&self) -> bool {
        matches!(self, Value::Number(_))
    }
}

pub(crate) fn parse(text: &str) -> Value {
    let mut parser = Parser {
        bytes: text.as_bytes(),
        pos: 0,
    };
    let value = parser.value();
    parser.ws();
    assert_eq!(parser.pos, parser.bytes.len(), "trailing data");
    value
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\t' | b'\r')) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, b: u8) {
        assert_eq!(
            self.peek(),
            Some(b),
            "expected {:?} at {}",
            char::from(b),
            self.pos
        );
        self.pos += 1;
    }

    fn literal(&mut self, word: &str, value: Value) -> Value {
        assert!(self.bytes[self.pos..].starts_with(word.as_bytes()));
        self.pos += word.len();
        value
    }

    fn value(&mut self) -> Value {
        self.ws();
        match self.peek().expect("unexpected end") {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => Value::Str(self.string()),
            b't' => self.literal("true", Value::Bool(true)),
            b'f' => self.literal("false", Value::Bool(false)),
            b'n' => self.literal("null", Value::Null),
            _ => self.number(),
        }
    }

    fn number(&mut self) -> Value {
        let start = self.pos;
        while matches!(
            self.peek(),
            Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
        ) {
            self.pos += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap();
        assert!(!text.is_empty(), "bad number at {start}");
        text.parse::<f64>().expect("number");
        Value::Number(text.to_string())
    }

    fn string(&mut self) -> String {
        self.expect(b'"');
        let mut out = String::new();
        loop {
            let b = self.peek().expect("unterminated string");
            self.pos += 1;
            match b {
                b'"' => return out,
                b'\\' => out.push(self.escape()),
                0..=0x1f => panic!("raw control character in string"),
                _ => {
                    let start = self.pos - 1;
                    let len = match std::str::from_utf8(&self.bytes[start..]) {
                        Ok(s) => s.chars().next().unwrap().len_utf8(),
                        Err(_) => 1,
                    };
                    out.push_str(std::str::from_utf8(&self.bytes[start..start + len]).unwrap());
                    self.pos = start + len;
                }
            }
        }
    }

    fn escape(&mut self) -> char {
        let b = self.peek().expect("escape");
        self.pos += 1;
        match b {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4]).unwrap();
                self.pos += 4;
                char::from_u32(u32::from_str_radix(hex, 16).unwrap()).unwrap_or('\u{fffd}')
            }
            other => panic!("bad escape {:?}", char::from(other)),
        }
    }

    fn array(&mut self) -> Value {
        self.expect(b'[');
        let mut items = Vec::new();
        self.ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Value::Array(items);
        }
        loop {
            items.push(self.value());
            self.ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Value::Array(items);
                }
                other => panic!("bad array separator {other:?}"),
            }
        }
    }

    fn object(&mut self) -> Value {
        self.expect(b'{');
        let mut fields = Vec::new();
        self.ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Value::Object(fields);
        }
        loop {
            self.ws();
            let key = self.string();
            self.ws();
            self.expect(b':');
            fields.push((key, self.value()));
            self.ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Value::Object(fields);
                }
                other => panic!("bad object separator {other:?}"),
            }
        }
    }
}
