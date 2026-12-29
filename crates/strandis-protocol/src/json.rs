//! Strict, allocation-bounded JSON parser and writer helpers for the v1 wire
//! contract: single object documents, no floats, no duplicate keys, exact
//! integers and bounded nesting.

const MAX_DEPTH: usize = 32;
const MAX_CONTAINER_ITEMS: usize = 1024;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum JsonValue {
    Null,
    Bool(bool),
    Int(i128),
    Str(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub(crate) fn as_object(&self) -> Option<&[(String, JsonValue)]> {
        match self {
            JsonValue::Object(entries) => Some(entries),
            _ => None,
        }
    }
}

pub(crate) fn field<'a>(obj: &'a [(String, JsonValue)], key: &str) -> Option<&'a JsonValue> {
    obj.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

/// Returns the value of an optional field, mapping JSON `null` to `None`.
pub(crate) fn opt_field<'a>(obj: &'a [(String, JsonValue)], key: &str) -> Option<&'a JsonValue> {
    match field(obj, key) {
        None | Some(JsonValue::Null) => None,
        Some(value) => Some(value),
    }
}

pub(crate) fn req_int(obj: &[(String, JsonValue)], key: &str) -> Result<i128, String> {
    match field(obj, key) {
        Some(JsonValue::Int(value)) => Ok(*value),
        Some(_) => Err(format!("field `{key}` must be an integer")),
        None => Err(format!("missing required field `{key}`")),
    }
}

pub(crate) fn req_u32(obj: &[(String, JsonValue)], key: &str) -> Result<u32, String> {
    let value = req_int(obj, key)?;
    u32::try_from(value).map_err(|_| format!("field `{key}` is out of uint32 range"))
}

pub(crate) fn req_u64(obj: &[(String, JsonValue)], key: &str) -> Result<u64, String> {
    let value = req_int(obj, key)?;
    u64::try_from(value).map_err(|_| format!("field `{key}` is out of uint64 range"))
}

pub(crate) fn req_u16(obj: &[(String, JsonValue)], key: &str) -> Result<u16, String> {
    let value = req_int(obj, key)?;
    u16::try_from(value).map_err(|_| format!("field `{key}` is out of uint16 range"))
}

pub(crate) fn req_i16_range(
    obj: &[(String, JsonValue)],
    key: &str,
    min: i16,
    max: i16,
) -> Result<i16, String> {
    let value = req_int(obj, key)?;
    let parsed =
        i16::try_from(value).map_err(|_| format!("field `{key}` is out of int16 range"))?;
    if parsed < min || parsed > max {
        return Err(format!("field `{key}` is out of range {min}..={max}"));
    }
    Ok(parsed)
}

pub(crate) fn req_str<'a>(obj: &'a [(String, JsonValue)], key: &str) -> Result<&'a str, String> {
    match field(obj, key) {
        Some(JsonValue::Str(text)) => Ok(text),
        Some(JsonValue::Null) => Err(format!("field `{key}` must not be null")),
        Some(_) => Err(format!("field `{key}` must be a string")),
        None => Err(format!("missing required field `{key}`")),
    }
}

pub(crate) fn opt_str<'a>(
    obj: &'a [(String, JsonValue)],
    key: &str,
) -> Result<Option<&'a str>, String> {
    match opt_field(obj, key) {
        None => Ok(None),
        Some(JsonValue::Str(text)) => Ok(Some(text)),
        Some(_) => Err(format!("field `{key}` must be a string or null")),
    }
}

pub(crate) fn req_bool(obj: &[(String, JsonValue)], key: &str) -> Result<bool, String> {
    match field(obj, key) {
        Some(JsonValue::Bool(value)) => Ok(*value),
        Some(_) => Err(format!("field `{key}` must be a boolean")),
        None => Err(format!("missing required field `{key}`")),
    }
}

pub(crate) fn req_array<'a>(
    obj: &'a [(String, JsonValue)],
    key: &str,
) -> Result<&'a [JsonValue], String> {
    match field(obj, key) {
        Some(JsonValue::Array(items)) => Ok(items.as_slice()),
        Some(_) => Err(format!("field `{key}` must be an array")),
        None => Err(format!("missing required field `{key}`")),
    }
}

pub(crate) fn req_object<'a>(
    obj: &'a [(String, JsonValue)],
    key: &str,
) -> Result<&'a [(String, JsonValue)], String> {
    match field(obj, key) {
        Some(JsonValue::Object(entries)) => Ok(entries.as_slice()),
        Some(_) => Err(format!("field `{key}` must be an object")),
        None => Err(format!("missing required field `{key}`")),
    }
}

/// Parses one strict JSON value from the entire byte slice. Insignificant
/// RFC 8259 whitespace is permitted around the value; trailing data is not.
pub(crate) fn parse_document(input: &[u8]) -> Result<JsonValue, String> {
    std::str::from_utf8(input).map_err(|_| "payload is not valid UTF-8".to_string())?;
    let mut parser = Parser {
        bytes: input,
        pos: 0,
    };
    parser.skip_ws();
    let value = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err("trailing data after JSON value".to_string());
    }
    Ok(value)
}

/// Parses a document whose top-level value must be a JSON object.
pub(crate) fn parse_object(input: &[u8]) -> Result<Vec<(String, JsonValue)>, String> {
    match parse_document(input)? {
        JsonValue::Object(entries) => Ok(entries),
        _ => Err("top-level JSON value must be an object".to_string()),
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        Some(byte)
    }

    fn skip_ws(&mut self) {
        while let Some(byte) = self.peek() {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, String> {
        if depth > MAX_DEPTH {
            return Err("JSON nesting is too deep".to_string());
        }
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => self.parse_string().map(JsonValue::Str),
            Some(b't') => {
                self.expect_literal(b"true")?;
                Ok(JsonValue::Bool(true))
            }
            Some(b'f') => {
                self.expect_literal(b"false")?;
                Ok(JsonValue::Bool(false))
            }
            Some(b'n') => {
                self.expect_literal(b"null")?;
                Ok(JsonValue::Null)
            }
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            Some(_) => Err("unexpected character in JSON value".to_string()),
            None => Err("unexpected end of JSON input".to_string()),
        }
    }

    fn expect_literal(&mut self, literal: &[u8]) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(literal) {
            self.pos += literal.len();
            Ok(())
        } else {
            Err("invalid JSON literal".to_string())
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        self.skip_ws();
        let mut entries: Vec<(String, JsonValue)> = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            if entries.len() >= MAX_CONTAINER_ITEMS {
                return Err("JSON object has too many members".to_string());
            }
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err("JSON object key must be a string".to_string());
            }
            let key = self.parse_string()?;
            if entries.iter().any(|(existing, _)| existing == &key) {
                return Err("duplicate JSON object member".to_string());
            }
            self.skip_ws();
            if self.bump() != Some(b':') {
                return Err("expected `:` after JSON object key".to_string());
            }
            self.skip_ws();
            let value = self.parse_value(depth)?;
            entries.push((key, value));
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b'}') => return Ok(JsonValue::Object(entries)),
                _ => return Err("expected `,` or `}` in JSON object".to_string()),
            }
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            if items.len() >= MAX_CONTAINER_ITEMS {
                return Err("JSON array has too many elements".to_string());
            }
            self.skip_ws();
            let value = self.parse_value(depth)?;
            items.push(value);
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b']') => return Ok(JsonValue::Array(items)),
                _ => return Err("expected `,` or `]` in JSON array".to_string()),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // opening quote
        let mut out: Vec<u8> = Vec::new();
        loop {
            let byte = self
                .bump()
                .ok_or_else(|| "unterminated JSON string".to_string())?;
            match byte {
                b'"' => {
                    return String::from_utf8(out)
                        .map_err(|_| "invalid UTF-8 in JSON string".to_string());
                }
                b'\\' => self.parse_escape(&mut out)?,
                0x00..=0x1F => {
                    return Err("unescaped control character in JSON string".to_string());
                }
                other => out.push(other),
            }
        }
    }

    fn parse_escape(&mut self, out: &mut Vec<u8>) -> Result<(), String> {
        let escaped = self
            .bump()
            .ok_or_else(|| "unterminated JSON escape".to_string())?;
        match escaped {
            b'"' => out.push(b'"'),
            b'\\' => out.push(b'\\'),
            b'/' => out.push(b'/'),
            b'b' => out.push(0x08),
            b'f' => out.push(0x0C),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'u' => {
                let first = self.parse_hex4()?;
                let code = if (0xD800..=0xDBFF).contains(&first) {
                    if self.bump() != Some(b'\\') || self.bump() != Some(b'u') {
                        return Err("unpaired high surrogate in JSON string".to_string());
                    }
                    let second = self.parse_hex4()?;
                    if !(0xDC00..=0xDFFF).contains(&second) {
                        return Err("invalid low surrogate in JSON string".to_string());
                    }
                    0x10000 + (((u32::from(first) - 0xD800) << 10) | (u32::from(second) - 0xDC00))
                } else if (0xDC00..=0xDFFF).contains(&first) {
                    return Err("unpaired low surrogate in JSON string".to_string());
                } else {
                    u32::from(first)
                };
                let ch =
                    char::from_u32(code).ok_or_else(|| "invalid Unicode escape".to_string())?;
                let mut buf = [0u8; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
            _ => return Err("invalid JSON escape sequence".to_string()),
        }
        Ok(())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let byte = self
                .bump()
                .ok_or_else(|| "truncated Unicode escape".to_string())?;
            let digit = (byte as char)
                .to_digit(16)
                .ok_or_else(|| "invalid hex digit in Unicode escape".to_string())?;
            value = (value << 4) | digit as u16;
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        let negative = if self.peek() == Some(b'-') {
            self.pos += 1;
            true
        } else {
            false
        };
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err("leading zeros are not allowed in JSON numbers".to_string());
                }
                if negative {
                    return Err("negative zero is not a valid protocol integer".to_string());
                }
            }
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err("invalid JSON number".to_string()),
        }
        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err("non-integer JSON numbers are not allowed".to_string());
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "invalid number bytes".to_string())?;
        let value = text
            .parse::<i128>()
            .map_err(|_| "JSON integer is out of supported range".to_string())?;
        Ok(JsonValue::Int(value))
    }
}

// JSON string escaping helpers live in `validate` to keep modules bounded.
