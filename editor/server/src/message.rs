use std::fmt::Write;
use std::io::BufRead;
use std::rc::Rc;

use loom_page::{Record, Value, json};

const LARGEST: usize = 64 << 20;

pub fn read(input: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<usize>().ok().filter(|l| *l <= LARGEST);
        }
    }
    let mut body = vec![0; length?];
    input.read_exact(&mut body).ok()?;
    Some(body)
}

pub fn parse(bytes: &[u8]) -> Option<Value> {
    json::read(bytes, 1 << 20, 64, false)
}

pub fn text(text: &str) -> Value {
    Value::string(text)
}

pub fn number(number: usize) -> Value {
    Value::Int(number as i64)
}

pub fn list(items: Vec<Value>) -> Value {
    Value::list(items)
}

pub fn record(parts: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Record(Record::from_pairs(parts.into_iter().map(|(name, value)| (Rc::from(name), value))))
}

pub fn encode(value: &Value) -> String {
    let mut out = String::new();
    write(value, &mut out);
    out
}

fn write(value: &Value, out: &mut String) {
    match value {
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => _ = write!(out, "{i}"),
        Value::Double(d) if d.is_finite() => _ = write!(out, "{d}"),
        Value::String(s) => quote(s, out),
        Value::List(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(item, out);
            }
            out.push(']');
        }
        Value::Record(record) => {
            out.push('{');
            for (i, (name, item)) in record.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                quote(name, out);
                out.push(':');
                write(item, out);
            }
            out.push('}');
        }
        _ => out.push_str("null"),
    }
}

fn quote(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c < ' ' => _ = write!(out, "\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_read_and_written() {
        let body = r#"{"a":[1,true,null,"é\"\\\n\u0001"],"b":{}}"#;
        let sent = format!("Content-Type: x\r\ncontent-length: {}\r\n\r\n{body}rest", body.len());
        let bytes = read(&mut sent.as_bytes()).unwrap();
        assert_eq!(encode(&parse(&bytes).unwrap()), body);
        assert!(read(&mut "Content-Length: 5\r\n\r\nab".as_bytes()).is_none());
    }
}
