use std::ops::Range;

use loom_compiler::next::lexer::{Lexer, TokenKind};
use loom_convert::old::read::read;
use loom_convert::old::tree::Item;

use crate::literals::Literal;

const HEAD: &str = "component Page";
const DECLARED: [&str; 9] =
    ["state ", "component ", "on ", "func ", "action ", "import ", "exclusive ", "latest ", "meta "];
const LOOKS: [&str; 6] = [".replace(", ".replacen(", ".contains(", ".find(", ".matches(", ".split("];

#[derive(Debug, PartialEq)]
pub enum Text {
    Page,
    Part,
    Unread(String),
    Other,
}

pub fn what_is(text: &str, around: Option<&str>) -> Text {
    if !text.contains(['(', '{', '=']) {
        return Text::Other;
    }
    if is_modifier(text) {
        return Text::Part;
    }
    let is_view = |word: &str| word.starts_with(|c: char| c.is_ascii_uppercase());
    let has_a_view = text.split(['(', '{']).any(|before| {
        let word = before.trim_end().rsplit(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
        is_view(word)
    });
    let is_declared = text.lines().any(|line| DECLARED.iter().any(|word| line.trim_start().starts_with(word)));
    let is_shown = |item: &Item| match item {
        Item::State(_) | Item::Component(_) | Item::Handler(_) => true,
        Item::View(_) => has_a_view,
        _ => false,
    };
    let is_code = has_a_view || is_declared;
    let mistake = match read(text, 0) {
        Ok(tree) if tree.items.iter().any(is_shown) => return Text::Page,
        Ok(_) if is_code => return Text::Part,
        Err(mistake) if is_code => mistake,
        _ => return Text::Other,
    };
    match around.map(|around| read(&around.replace("{}", text), 0)) {
        Some(Ok(_)) => Text::Page,
        Some(Err(mistake)) => Text::Unread(mistake.message),
        None => Text::Unread(mistake.message),
    }
}

fn is_modifier(text: &str) -> bool {
    let name = text.trim_start().strip_prefix('.').and_then(|rest| rest.split_once('(')).map(|(name, _)| name);
    name.is_some_and(|name| {
        name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(char::is_alphanumeric)
    })
}

pub fn is_a_piece(text: &str) -> bool {
    text.contains(['(', '{', '=', ':'])
}

pub fn parameters(text: &str) -> &str {
    let Some(at) = text.rfind(HEAD) else { return "" };
    let rest = &text[at + HEAD.len()..];
    rest[..rest.find("{\n").unwrap_or(rest.len())].trim()
}

fn members(text: &str) -> Option<(&str, &str)> {
    let at = text.rfind(HEAD)?;
    let start = at + text[at..].find("{\n")? + 2;
    Some((text[..at].trim_end(), text[start..].trim_end().strip_suffix('}')?))
}

pub fn inside(text: &str, empty: &str) -> Option<(String, String)> {
    let (before, body) = members(text)?;
    let (usual, after) = members(empty)?;
    let more = before.strip_prefix(usual)?.trim().to_owned();
    let body = body.trim_end().strip_suffix(after.trim())?.trim_end();
    Some((without_indent(body).trim_start_matches('\n').to_owned(), more))
}

fn without_indent(body: &str) -> String {
    let tokens = Lexer::new(body, 0).tokens();
    let texts = tokens.iter().filter(|token| matches!(token.kind, TokenKind::Raw(_) | TokenKind::Text(_)));
    let texts: Vec<_> = texts.map(|token| token.place.start as usize + 1..token.place.end as usize).collect();
    let mut at = 0;
    let line = |line: &str| {
        let is_in_a_text = texts.iter().any(|text| text.contains(&at));
        at += line.len() + 1;
        if is_in_a_text { line.to_owned() } else { line.strip_prefix("    ").unwrap_or(line).to_owned() }
    };
    body.split('\n').map(line).collect::<Vec<_>>().join("\n")
}

pub struct Replaced<'a> {
    pub line: usize,
    pub call: &'static str,
    pub given: Range<usize>,
    pub needle: Option<&'a str>,
}

pub fn replaced<'a>(code: &str, literals: &'a [Literal]) -> Vec<Replaced<'a>> {
    let mut found = Vec::new();
    for call in LOOKS {
        for (at, _) in code.match_indices(call) {
            if literals.iter().any(|one| one.at.contains(&at)) {
                continue;
            }
            let given = at + call.len();
            let start = given + (code[given..].len() - code[given..].trim_start().len());
            let needle = literals.iter().find(|one| one.at.start == start);
            let line = code[..at].matches('\n').count() + 1;
            found.push(Replaced {
                line,
                call: &call[..call.len() - 1],
                given: given..closed(code, given, literals),
                needle: needle.map(|one| one.text.as_str()),
            });
        }
    }
    found.sort_by_key(|one| one.line);
    found
}

fn closed(code: &str, from: usize, literals: &[Literal]) -> usize {
    let mut open = 1;
    for (at, byte) in code.bytes().enumerate().skip(from) {
        if matches!(byte, b'(' | b')') && !literals.iter().any(|one| one.at.contains(&at)) {
            open += if byte == b'(' { 1 } else { -1 };
        }
        if open == 0 {
            return at;
        }
    }
    code.len()
}

impl Replaced<'_> {
    pub fn is_lost(&self, old: &str, new: &str) -> bool {
        self.needle.is_some_and(|needle| old.contains(needle) && !new.contains(needle))
    }
}
