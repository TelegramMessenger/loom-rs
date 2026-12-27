use std::ops::Range;

pub struct Literal {
    pub at: Range<usize>,
    pub text: String,
    pub test: String,
    pub line: usize,
    pub is_format: bool,
}

pub fn literals(code: &str) -> Vec<Literal> {
    let bytes = code.as_bytes();
    let (mut found, mut at, mut test, mut line, mut counted) = (Vec::new(), 0, String::new(), 1, 0);
    while at < bytes.len() {
        let rest = &code[at..];
        let is_word = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte >= 0x80;
        let is_in_a_word = at > 0 && is_word(&bytes[at - 1]);
        if rest.starts_with("//") {
            at += rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with("/*") {
            at += rest.find("*/").map_or(rest.len(), |end| end + 2);
        } else if !is_in_a_word && rest.starts_with("fn ") {
            test = rest[3..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            at += 3;
        } else if let Some((inside, end, is_raw)) = string(rest, is_in_a_word) {
            line += code[counted..at].matches('\n').count();
            counted = at;
            let text = if is_raw { inside.to_owned() } else { plain(inside) };
            let is_format = code[..at].trim_end().ends_with("format!(");
            found.push(Literal { at: at..at + end, text, test: test.clone(), line, is_format });
            at += end;
        } else if rest.starts_with('\'') {
            at += character(rest);
        } else {
            at += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    found
}

fn string(rest: &str, is_in_a_word: bool) -> Option<(&str, usize, bool)> {
    let after = if is_in_a_word { rest } else { rest.strip_prefix(['b', 'c']).unwrap_or(rest) };
    if let Some(raw) = after.strip_prefix('r').filter(|_| !is_in_a_word) {
        let hashes = raw.len() - raw.trim_start_matches('#').len();
        let inside = raw[hashes..].strip_prefix('"')?;
        let end = inside.find(&format!("\"{}", &raw[..hashes]))?;
        let start = rest.len() - inside.len();
        return Some((&inside[..end], start + end + 1 + hashes, true));
    }
    let inside = after.strip_prefix('"')?;
    let mut is_escaped = false;
    let end = inside.bytes().position(|byte| {
        let is_end = byte == b'"' && !is_escaped;
        is_escaped = byte == b'\\' && !is_escaped;
        is_end
    })?;
    Some((&inside[..end], rest.len() - inside.len() + end + 1, false))
}

fn character(rest: &str) -> usize {
    let mut inside = rest[1..].char_indices();
    let end = match inside.next() {
        Some((_, '\\')) => rest[3..].find('\'').map(|end| end + 4),
        Some((_, c)) if rest[1 + c.len_utf8()..].starts_with('\'') => Some(c.len_utf8() + 2),
        _ => None,
    };
    end.unwrap_or(1)
}

fn plain(inside: &str) -> String {
    let mut out = String::new();
    let mut rest = inside;
    while let Some(at) = rest.find('\\') {
        out += &rest[..at];
        let kind = rest[at + 1..].chars().next().unwrap_or('\\');
        rest = &rest[at + 1 + kind.len_utf8()..];
        match kind {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            '0' => out.push('\0'),
            '\n' | '\r' => rest = rest.trim_start(),
            'x' => {
                out.extend(u8::from_str_radix(&rest[..2], 16).map(char::from));
                rest = &rest[2..];
            }
            'u' => {
                let (code, after) = rest[1..].split_once('}').unwrap_or_default();
                out.extend(u32::from_str_radix(&code.replace('_', ""), 16).ok().and_then(char::from_u32));
                rest = after;
            }
            other => out.push(other),
        }
    }
    out + rest
}

pub fn written(text: &str) -> String {
    if !text.contains(['\n', '"', '\\']) {
        return format!("\"{text}\"");
    }
    let mut hashes = String::new();
    while text.contains(&format!("\"{hashes}")) {
        hashes.push('#');
    }
    format!("r{hashes}\"{text}\"{hashes}")
}
