use std::rc::Rc;

use crate::{Record, Value};

pub const BYTE_LIMIT: usize = 65_536;
pub const DEPTH_LIMIT: usize = 24;
pub const NODE_LIMIT: usize = 8_192;

pub fn parse(text: &str) -> Option<Value> {
    if text.len() > BYTE_LIMIT {
        return None;
    }
    read(text.as_bytes(), NODE_LIMIT, DEPTH_LIMIT, false)
}

pub fn read(bytes: &[u8], nodes: usize, depth: usize, unique_keys: bool) -> Option<Value> {
    let start = if bytes.starts_with(&[0xef, 0xbb, 0xbf]) { 3 } else { 0 };
    let mut reader = Reader { bytes, cursor: start, nodes, unique_keys };
    let value = reader.value(depth)?;
    reader.skip_whitespace();
    (reader.cursor == bytes.len()).then_some(value)
}

struct Reader<'a> {
    bytes: &'a [u8],
    cursor: usize,
    nodes: usize,
    unique_keys: bool,
}

impl Reader<'_> {
    fn byte(&self) -> Option<u8> {
        self.bytes.get(self.cursor).copied()
    }

    fn take(&mut self, expected: u8) -> bool {
        if self.byte() == Some(expected) {
            self.cursor += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: u8) -> Option<()> {
        self.take(expected).then_some(())
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.byte(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.cursor += 1;
        }
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if self.nodes == 0 {
            return None;
        }
        self.nodes -= 1;
        self.skip_whitespace();
        match self.byte()? {
            b'"' => Some(Value::String(self.string()?.into())),
            b'-' | b'0'..=b'9' => self.number(),
            b'[' => Some(Value::list(self.array(depth)?)),
            b'{' => Some(Value::Record(self.record(depth)?)),
            b'n' => self.literal(b"null").map(|_| Value::Null),
            b't' => self.literal(b"true").map(|_| Value::Bool(true)),
            b'f' => self.literal(b"false").map(|_| Value::Bool(false)),
            _ => None,
        }
    }

    fn literal(&mut self, text: &[u8]) -> Option<()> {
        for &byte in text {
            self.expect(byte)?;
        }
        Some(())
    }

    fn array(&mut self, depth: usize) -> Option<Vec<Value>> {
        if depth == 0 {
            return None;
        }
        self.cursor += 1;
        self.skip_whitespace();
        let mut values = Vec::new();
        while !self.take(b']') {
            values.push(self.value(depth - 1)?);
            self.skip_whitespace();
            if self.take(b']') {
                break;
            }
            self.expect(b',')?;
            self.skip_whitespace();
        }
        Some(values)
    }

    fn record(&mut self, depth: usize) -> Option<Record> {
        if depth == 0 {
            return None;
        }
        self.cursor += 1;
        self.skip_whitespace();
        let mut fields: Vec<(Rc<str>, Value)> = Vec::new();
        while !self.take(b'}') {
            let key = self.string()?;
            self.skip_whitespace();
            self.expect(b':')?;
            let value = self.value(depth - 1)?;
            if fields.iter().any(|(k, _)| **k == *key) {
                if self.unique_keys {
                    return None;
                }
            } else {
                fields.push((key.into(), value));
            }
            self.skip_whitespace();
            if self.take(b'}') {
                break;
            }
            self.expect(b',')?;
            self.skip_whitespace();
        }
        Some(Record::from_pairs(fields))
    }

    fn string(&mut self) -> Option<String> {
        self.expect(b'"')?;
        let mut start = self.cursor;
        let mut output: Option<Vec<u8>> = None;
        while let Some(byte) = self.byte() {
            match byte {
                b'"' => {
                    let mut bytes = output.unwrap_or_default();
                    bytes.extend_from_slice(&self.bytes[start..self.cursor]);
                    self.cursor += 1;
                    return Some(String::from_utf8_lossy(&bytes).into_owned());
                }
                b'\\' => {
                    let out = output.get_or_insert_with(Vec::new);
                    out.extend_from_slice(&self.bytes[start..self.cursor]);
                    self.cursor += 1;
                    let scalar = self.escape()?;
                    let mut buffer = [0; 4];
                    output.as_mut()?.extend_from_slice(scalar.encode_utf8(&mut buffer).as_bytes());
                    start = self.cursor;
                }
                0..32 => return None,
                _ => self.cursor += 1,
            }
        }
        None
    }

    fn escape(&mut self) -> Option<char> {
        let byte = self.byte()?;
        self.cursor += 1;
        match byte {
            b'"' | b'/' | b'\\' => Some(byte as char),
            b'b' => Some('\u{8}'),
            b'f' => Some('\u{c}'),
            b'n' => Some('\n'),
            b'r' => Some('\r'),
            b't' => Some('\t'),
            b'u' => {
                let first = self.hex_unit()?;
                if (0xd800..=0xdbff).contains(&first) {
                    self.expect(b'\\')?;
                    self.expect(b'u')?;
                    let second = self.hex_unit()?;
                    if !(0xdc00..=0xdfff).contains(&second) {
                        return None;
                    }
                    return char::from_u32(0x10000 + ((first - 0xd800) << 10) + second - 0xdc00);
                }
                char::from_u32(first)
            }
            _ => None,
        }
    }

    fn hex_unit(&mut self) -> Option<u32> {
        let mut result = 0;
        for _ in 0..4 {
            let digit = (self.byte()? as char).to_digit(16)?;
            result = (result << 4) | digit;
            self.cursor += 1;
        }
        Some(result)
    }

    fn digits(&mut self) -> usize {
        let start = self.cursor;
        while matches!(self.byte(), Some(b'0'..=b'9')) {
            self.cursor += 1;
        }
        self.cursor - start
    }

    fn number(&mut self) -> Option<Value> {
        let start = self.cursor;
        let negative = self.take(b'-');
        let significand_start = self.cursor;
        let mut whole = 0;
        let mut magnitude: u64 = 0;
        if self.take(b'0') {
            whole = 1;
        } else {
            while let Some(byte @ b'0'..=b'9') = self.byte() {
                if whole < 19 {
                    magnitude = magnitude * 10 + u64::from(byte - b'0');
                }
                whole += 1;
                self.cursor += 1;
            }
        }
        if whole == 0 {
            return None;
        }
        let mut fraction = 0;
        if self.take(b'.') {
            fraction = self.digits();
            if fraction == 0 {
                return None;
            }
        }
        let significand_end = self.cursor;
        let mut exponent: i64 = 0;
        let has_exponent = self.take(b'e') || self.take(b'E');
        if has_exponent {
            let negative_exponent = self.take(b'-');
            if !negative_exponent {
                self.take(b'+');
            }
            let exponent_start = self.cursor;
            if self.digits() == 0 {
                return None;
            }
            let text = std::str::from_utf8(&self.bytes[exponent_start..self.cursor]).ok()?;
            exponent = text.parse::<i64>().unwrap_or(100_000).min(100_000) * if negative_exponent { -1 } else { 1 };
        }
        if fraction == 0 && !has_exponent && whole <= 19 {
            if negative && magnitude == i64::MAX as u64 + 1 {
                return Some(Value::Int(i64::MIN));
            }
            if let Ok(integer) = i64::try_from(magnitude) {
                return Some(Value::Int(if negative { -integer } else { integer }));
            }
        }
        let token = std::str::from_utf8(&self.bytes[start..self.cursor]).ok()?;
        let scalar: f64 = token.parse().ok()?;
        if !scalar.is_finite() {
            return None;
        }
        if scalar == 0.0 {
            return Some(Value::Int(0));
        }
        if scalar.trunc() == scalar {
            let digits = whole + fraction;
            let shift = exponent - fraction as i64;
            if let Some(integer) =
                exact_integer(&self.bytes[significand_start..significand_end], negative, digits, shift)
            {
                return Some(Value::Int(integer));
            }
        }
        Some(Value::Double(scalar))
    }
}

fn exact_integer(significand: &[u8], negative: bool, digits: usize, shift: i64) -> Option<i64> {
    if shift < -(digits as i64) || shift > 19 {
        return None;
    }
    let kept = digits as i64 + shift.min(0);
    let mut magnitude: u64 = 0;
    for (count, &byte) in (0_i64..).zip(significand.iter().filter(|&&b| b != b'.')) {
        if count >= kept {
            if byte != b'0' {
                return None;
            }
        } else {
            magnitude = magnitude.checked_mul(10)?.checked_add(u64::from(byte - b'0'))?;
        }
    }
    for _ in 0..shift.max(0) {
        magnitude = magnitude.checked_mul(10)?;
    }
    if negative && magnitude == i64::MAX as u64 + 1 {
        return Some(i64::MIN);
    }
    let value = i64::try_from(magnitude).ok()?;
    Some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_keep_their_kind() {
        assert_eq!(parse("12"), Some(Value::Int(12)));
        assert_eq!(parse("-0"), Some(Value::Int(0)));
        assert_eq!(parse("1.5e1"), Some(Value::Int(15)));
        assert_eq!(parse("2.5"), Some(Value::Double(2.5)));
        assert_eq!(parse("-9223372036854775808"), Some(Value::Int(i64::MIN)));
        assert_eq!(parse("1e400"), None);
        assert_eq!(parse("01"), None);
    }

    #[test]
    fn records_keep_the_first_key() {
        let value = parse(r#"{"b": 1, "a": "é😀", "b": 2}"#).unwrap();
        let record = value.as_record().unwrap();
        assert_eq!(record.get("b"), Some(&Value::Int(1)));
        assert_eq!(record.get("a").and_then(Value::as_str), Some("é😀"));
        assert_eq!(read(br#"{"a":1,"a":2}"#, 10, 4, true), None);
    }

    #[test]
    fn depth_and_nodes_are_limited() {
        assert_eq!(read(b"[[1]]", 10, 1, false), None);
        assert!(read(b"[[1]]", 10, 2, false).is_some());
        assert_eq!(read(b"[1,2,3]", 3, 4, false), None);
    }
}
