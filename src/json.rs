//! Minimal JSON reader and writer for the harness inputs and outputs.
//!
//! The experiment used `serde_json`. This packaging keeps the same files
//! readable with a std-only parser so the crate depends only on the
//! published motion organs.

use std::collections::BTreeMap;

/// A parsed JSON value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// `null`.
    Null,
    /// Boolean.
    Bool(bool),
    /// Number, stored as f64. Integers used by the harness fit exactly.
    Number(f64),
    /// String.
    String(String),
    /// Array.
    Array(Vec<Value>),
    /// Object. Lookup is by key; emission sorts keys for stability.
    Object(BTreeMap<String, Value>),
}

impl Value {
    /// Object field, if this is an object and the key exists.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(map) => map.get(key),
            _ => None,
        }
    }

    /// String contents.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    /// Numeric contents.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// Integer contents, when the stored number is integral.
    pub fn as_i64(&self) -> Option<i64> {
        let n = self.as_f64()?;
        if n.is_finite() && n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64 {
            Some(n as i64)
        } else {
            None
        }
    }

    /// Boolean contents.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Array contents.
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    /// Object contents.
    pub fn as_object(&self) -> Option<&BTreeMap<String, Value>> {
        match self {
            Value::Object(m) => Some(m),
            _ => None,
        }
    }
}

/// Parse one JSON document.
pub fn parse(text: &str) -> Result<Value, String> {
    let mut p = Parser {
        bytes: text.as_bytes(),
        i: 0,
    };
    let v = p.parse_value()?;
    p.skip_ws();
    if p.i != p.bytes.len() {
        return Err(format!("trailing data at byte {}", p.i));
    }
    Ok(v)
}

/// Pretty-print a value with two-space indent.
pub fn to_pretty(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, 0, &mut out);
    out.push('\n');
    out
}

struct Parser<'a> {
    bytes: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.i < self.bytes.len()
            && matches!(self.bytes[self.i], b' ' | b'\n' | b'\r' | b'\t')
        {
            self.i += 1;
        }
    }

    fn peek(&mut self) -> Result<u8, String> {
        self.skip_ws();
        self.bytes
            .get(self.i)
            .copied()
            .ok_or_else(|| "unexpected end of JSON".to_string())
    }

    fn bump(&mut self) -> Result<u8, String> {
        let b = self.peek()?;
        self.i += 1;
        Ok(b)
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        match self.peek()? {
            b'n' => self.parse_lit(b"null", Value::Null),
            b't' => self.parse_lit(b"true", Value::Bool(true)),
            b'f' => self.parse_lit(b"false", Value::Bool(false)),
            b'"' => Ok(Value::String(self.parse_string()?)),
            b'[' => self.parse_array(),
            b'{' => self.parse_object(),
            b'-' | b'0'..=b'9' => self.parse_number(),
            other => Err(format!("unexpected byte {other} at {}", self.i)),
        }
    }

    fn parse_lit(&mut self, lit: &[u8], value: Value) -> Result<Value, String> {
        self.skip_ws();
        if self.bytes.get(self.i..self.i + lit.len()) == Some(lit) {
            self.i += lit.len();
            Ok(value)
        } else {
            Err(format!(
                "expected {} at {}",
                String::from_utf8_lossy(lit),
                self.i
            ))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        let q = self.bump()?;
        if q != b'"' {
            return Err("expected string".to_string());
        }
        let mut out = String::new();
        while self.i < self.bytes.len() {
            let b = self.bytes[self.i];
            self.i += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = *self
                        .bytes
                        .get(self.i)
                        .ok_or_else(|| "unterminated escape".to_string())?;
                    self.i += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = self
                                .bytes
                                .get(self.i..self.i + 4)
                                .ok_or_else(|| "short unicode escape".to_string())?;
                            self.i += 4;
                            let mut code = 0u32;
                            for h in hex {
                                code = (code << 4)
                                    | match h {
                                        b'0'..=b'9' => u32::from(h - b'0'),
                                        b'a'..=b'f' => u32::from(h - b'a' + 10),
                                        b'A'..=b'F' => u32::from(h - b'A' + 10),
                                        _ => return Err("bad unicode escape".to_string()),
                                    };
                            }
                            out.push(
                                char::from_u32(code)
                                    .ok_or_else(|| "invalid unicode scalar".to_string())?,
                            );
                        }
                        _ => return Err("bad escape".to_string()),
                    }
                }
                _ => {
                    // JSON strings in the harness inputs are UTF-8.
                    if b < 0x80 {
                        out.push(b as char);
                    } else {
                        let start = self.i - 1;
                        let s = std::str::from_utf8(&self.bytes[start..])
                            .map_err(|_| "invalid utf-8 in string".to_string())?;
                        let ch = s.chars().next().unwrap();
                        out.push(ch);
                        self.i = start + ch.len_utf8();
                    }
                }
            }
        }
        Err("unterminated string".to_string())
    }

    fn parse_number(&mut self) -> Result<Value, String> {
        self.skip_ws();
        let start = self.i;
        if self.bytes.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        while self.i < self.bytes.len() && self.bytes[self.i].is_ascii_digit() {
            self.i += 1;
        }
        if self.bytes.get(self.i) == Some(&b'.') {
            self.i += 1;
            while self.i < self.bytes.len() && self.bytes[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        if matches!(self.bytes.get(self.i), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.bytes.get(self.i), Some(b'+' | b'-')) {
                self.i += 1;
            }
            while self.i < self.bytes.len() && self.bytes[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.i])
            .map_err(|_| "number is not utf-8".to_string())?;
        let n: f64 = raw.parse().map_err(|_| format!("bad number {raw}"))?;
        Ok(Value::Number(n))
    }

    fn parse_array(&mut self) -> Result<Value, String> {
        let open = self.bump()?;
        if open != b'[' {
            return Err("expected array".to_string());
        }
        let mut items = Vec::new();
        self.skip_ws();
        if self.bytes.get(self.i) == Some(&b']') {
            self.i += 1;
            return Ok(Value::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            match self.peek()? {
                b',' => {
                    self.i += 1;
                }
                b']' => {
                    self.i += 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err(format!("expected comma or ] at {}", self.i)),
            }
        }
    }

    fn parse_object(&mut self) -> Result<Value, String> {
        let open = self.bump()?;
        if open != b'{' {
            return Err("expected object".to_string());
        }
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.bytes.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Ok(Value::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            if self.bump()? != b':' {
                return Err(format!("expected ':' at {}", self.i));
            }
            let value = self.parse_value()?;
            map.insert(key, value);
            match self.peek()? {
                b',' => {
                    self.i += 1;
                }
                b'}' => {
                    self.i += 1;
                    return Ok(Value::Object(map));
                }
                _ => return Err(format!("expected comma or }} at {}", self.i)),
            }
        }
    }
}

fn write_value(value: &Value, indent: usize, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => out.push_str(&format_number(*n)),
        Value::String(s) => write_string(s, out),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                pad(indent + 1, out);
                write_value(item, indent + 1, out);
                if i + 1 != items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            pad(indent, out);
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (i, (k, v)) in map.iter().enumerate() {
                pad(indent + 1, out);
                write_string(k, out);
                out.push_str(": ");
                write_value(v, indent + 1, out);
                if i + 1 != map.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            pad(indent, out);
            out.push('}');
        }
    }
}

fn pad(indent: usize, out: &mut String) {
    for _ in 0..indent {
        out.push_str("  ");
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn format_number(n: f64) -> String {
    if n.is_finite() && n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_992.0 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}
