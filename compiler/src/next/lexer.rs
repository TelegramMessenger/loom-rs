use std::ops::Range;

use super::mistake::Mistake;
use super::place::Place;
use super::syntax::{Comment, Stands};
use loom_page::text::is_mark;

const NESTED_TEXTS: usize = 16;
const TOO_DEEP: &str = "Texts are nested too deep here";

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub place: Place,
    pub starts_line: bool,
    pub is_spaced: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    Word(String),
    Int(i64),
    Number(f64),
    Percent(f64),
    Pixels(f64),
    Color(u32),
    Text(Vec<TextPiece>),
    Raw(String),
    Symbol(&'static str),
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TextPiece {
    Text(String),
    Code(Vec<Token>),
}

const SYMBOLS: [&str; 35] = [
    "...", "?.", "??", "->", "=>", "==", "!=", "<=", ">=", "+=", "-=", "*=", "&&", "||", "(", ")", "[", "]", "{", "}",
    ",", ":", ";", ".", "?", "=", "<", ">", "+", "-", "*", "/", "%", "!", "$",
];

pub struct Lexer<'a> {
    text: &'a str,
    at: usize,
    file: u32,
    line_comment: u32,
    pub is_cut_off: bool,
    pub lost_braces: Vec<u32>,
    pub comments: Vec<Comment>,
    pub mistakes: Vec<Mistake>,
}

impl<'a> Lexer<'a> {
    pub fn new(text: &'a str, file: u32) -> Lexer<'a> {
        let at = if text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
        Lexer {
            text,
            at,
            file,
            line_comment: 0,
            is_cut_off: false,
            lost_braces: Vec::new(),
            comments: Vec::new(),
            mistakes: Vec::new(),
        }
    }

    pub fn tokens(&mut self) -> Vec<Token> {
        self.until(false, 0)
    }

    fn until(&mut self, is_nested: bool, depth: usize) -> Vec<Token> {
        let mut tokens = Vec::new();
        let mut last = None;
        let mut open = 0usize;
        loop {
            let known = self.comments.len();
            let starts_line = self.space(tokens.is_empty(), last);
            let start = self.at;
            let read = self.comments.len();
            let kind = self.token(depth);
            let is_close = kind == TokenKind::Symbol(")");
            if kind == TokenKind::Symbol("(") {
                open += 1;
            }
            let is_end = kind == TokenKind::End || is_nested && is_close && open == 0;
            let is_spaced = self.peek().is_none_or(char::is_whitespace);
            let place = self.place(start);
            self.belong_to(known..read, &kind, place);
            if !matches!(kind, TokenKind::Symbol("," | ";")) {
                last = Some(place);
            }
            let kind = if is_end { TokenKind::End } else { kind };
            tokens.push(Token { kind, place, starts_line, is_spaced });
            if is_end {
                self.is_cut_off |= is_nested && !is_close;
                return tokens;
            }
            if is_close {
                open = open.saturating_sub(1);
            }
        }
    }

    fn belong_to(&mut self, comments: Range<usize>, next: &TokenKind, place: Place) {
        let is_more = !matches!(next, TokenKind::End | TokenKind::Symbol("," | ";" | ")" | "]" | "}"));
        let mut is_same_line = is_more;
        let mut end = place.start as usize;
        for comment in self.comments[comments].iter_mut().rev() {
            let from = comment.place.start as usize;
            is_same_line &= comment.text.starts_with("/*") && !self.text[from..end].contains(['\n', '\r']);
            end = from;
            if is_same_line {
                comment.stands = Stands::Before;
            }
            if comment.stands != Stands::After {
                comment.beside = place;
            }
        }
    }

    fn place(&self, start: usize) -> Place {
        Place { file: self.file, start: start as u32, end: self.at as u32 }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn eat(&mut self, text: &str) -> bool {
        let found = self.rest().starts_with(text);
        if found {
            self.at += text.len();
        }
        found
    }

    fn while_is(&mut self, is: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|c| !is(c)).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    fn space(&mut self, is_first: bool, last: Option<Place>) -> bool {
        let mut starts_line = is_first;
        loop {
            let start = self.at;
            starts_line |= self.while_is(char::is_whitespace).contains(['\n', '\r']);
            let begin = self.at;
            let is_line = self.eat("//");
            if is_line {
                self.while_is(|c| c != '\n' && c != '\r');
            } else if self.eat("/*") {
                match self.rest().find("*/") {
                    Some(end) => self.at += end + 2,
                    None => {
                        self.is_cut_off = true;
                        self.at = self.text.len();
                        self.mistakes
                            .push(Mistake::error(self.place(begin), "`*/` is missing at the end of a comment"));
                    }
                }
            }
            if self.at == begin {
                return starts_line;
            }
            let place = self.place(begin);
            let text = self.text[begin..self.at].trim_end().replace("\r\n", "\n").replace('\r', "\n");
            let (stands, beside) = match last {
                Some(last) if !starts_line && self.line_comment <= last.end => (Stands::After, last),
                _ => (Stands::Above, place),
            };
            self.comments.push(Comment { stands, beside, text, place });
            if is_line {
                self.line_comment = place.end;
            }
            starts_line |= !is_line && self.text[start..self.at].contains(['\n', '\r']);
        }
    }

    fn token(&mut self, depth: usize) -> TokenKind {
        loop {
            let start = self.at;
            let Some(first) = self.peek() else { return TokenKind::End };
            if let Some(kind) = self.known(first, depth) {
                return kind;
            }
            if first == '\'' && self.quoted() {
                return TokenKind::Raw(String::new());
            }
            self.at += first.len_utf8();
            let shown = match first {
                '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{ad}' | '\u{feff}' => {
                    None
                }
                _ => Some(first).filter(|c| !c.is_control() && !c.is_whitespace()),
            };
            let shown = shown.map_or_else(
                || format!("The invisible character U+{:04X}", first as u32),
                |shown| format!("`{shown}`"),
            );
            let mistake = Mistake::error(self.place(start), format!("{shown} can't be here"));
            let is_path = first == '\\' && self.rest().starts_with('.');
            self.mistakes.push(match first {
                _ if is_path => mistake.help("Write `x => x.id`, and `key x.id` after a `for`"),
                '&' => mistake.help("Write `&&`"),
                '|' => mistake.help("Write `||`"),
                _ => mistake,
            });
            self.space(false, None);
        }
    }

    fn quoted(&mut self) -> bool {
        let start = self.at;
        let mut end = None;
        let mut before = '\'';
        let mut rest = self.rest()[1..].char_indices().peekable();
        while let Some((at, c)) = rest.next().filter(|(_, c)| *c != '\n' && *c != '\r') {
            if c == '\'' {
                end = Some(at);
                if !(before.is_alphanumeric() && rest.peek().is_some_and(|(_, next)| next.is_alphanumeric())) {
                    break;
                }
            }
            before = c;
        }
        let Some(end) = end else { return false };
        self.at += end + 2;
        self.mistakes.push(Mistake::error(self.place(start), "A text stands in `\"`, and not in `'`"));
        true
    }

    fn known(&mut self, first: char, depth: usize) -> Option<TokenKind> {
        let start = self.at;
        if first.is_alphabetic() || first == '_' {
            let word = self.while_is(|c| c.is_alphanumeric() || c == '_' || is_mark(c));
            return Some(TokenKind::Word(word.to_owned()));
        }
        if first.is_ascii_digit() {
            return Some(self.number());
        }
        if self.eat("\"\"\"") {
            return Some(self.raw(start));
        }
        match first {
            '"' => return Some(self.text(start, depth)),
            '#' => return Some(self.color(start)),
            _ => {}
        }
        let rest = self.rest();
        let symbol =
            SYMBOLS.into_iter().find(|one| one.as_bytes()[0] == rest.as_bytes()[0] && rest.starts_with(one))?;
        self.at += symbol.len();
        Some(TokenKind::Symbol(symbol))
    }

    fn number(&mut self) -> TokenKind {
        let start = self.at;
        let digits = |c: char| c.is_ascii_digit() || c == '_';
        let mut written = self.while_is(digits).replace('_', "");
        let mut rest = self.rest().chars();
        let has_fraction = rest.next() == Some('.') && rest.next().is_some_and(|c| c.is_ascii_digit());
        if has_fraction {
            self.at += 1;
            written.push('.');
            written += &self.while_is(digits).replace('_', "");
        }
        let number = written.parse::<f64>().unwrap_or(0.0);
        if number.is_infinite() {
            self.mistakes.push(Mistake::error(self.place(start), "This number is too large"));
        }
        let after = |lexer: &Self, n: usize| lexer.rest().chars().nth(n);
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        if self.rest().starts_with("px") && !after(self, 2).is_some_and(is_word) {
            self.at += 2;
            return TokenKind::Pixels(number);
        }
        if self.rest().starts_with('%') && !after(self, 1).is_some_and(|c| is_word(c) || "(\"#[=".contains(c)) {
            self.at += 1;
            return TokenKind::Percent(number);
        }
        if after(self, 0).is_some_and(is_word) {
            self.while_is(is_word);
            let wrong = &self.text[start..self.at];
            let message = format!("`{wrong}` isn't a number. Numbers have no exponent, and aren't hexadecimal");
            let mistake = Mistake::error(self.place(start), message);
            let unit = wrong.trim_start_matches(|c: char| digits(c) || c == '.');
            let is_time = unit == "ms" || unit == "s";
            self.mistakes.push(if is_time { mistake.help("Times are in seconds: `0.2`") } else { mistake });
            return TokenKind::Number(number);
        }
        if has_fraction {
            return TokenKind::Number(number);
        }
        match written.parse() {
            Ok(n) => TokenKind::Int(n),
            Err(_) => {
                self.mistakes.push(Mistake::error(self.place(start), "This number is too large for an `int`"));
                TokenKind::Int(0)
            }
        }
    }

    fn color(&mut self, start: usize) -> TokenKind {
        self.at += 1;
        let digits = self.while_is(char::is_alphanumeric);
        let value = u32::from_str_radix(digits, 16).ok();
        let color = match (digits.len(), value) {
            (3, Some(n)) => {
                let double = |n: u32| (n & 15) * 17;
                Some(double(n >> 8) << 24 | double(n >> 4) << 16 | double(n) << 8 | 0xff)
            }
            (6, Some(n)) => Some(n << 8 | 0xff),
            (8, Some(n)) => Some(n),
            _ => None,
        };
        if color.is_none() {
            let message = "A color is written as `#rgb`, `#rrggbb` or `#rrggbbaa`";
            self.mistakes.push(Mistake::error(self.place(start), message));
        }
        TokenKind::Color(color.unwrap_or(0xff))
    }

    fn raw(&mut self, start: usize) -> TokenKind {
        let rest = self.rest();
        let end = rest.find("\"\"\"");
        self.at += end.map_or(rest.len(), |end| end + 3);
        if end.is_none() {
            self.is_cut_off = true;
            self.mistakes.push(Mistake::error(self.place(start), "`\"\"\"` is missing at the end of a text"));
        }
        let text = rest[..end.unwrap_or(rest.len())].replace("\r\n", "\n").replace('\r', "\n");
        TokenKind::Raw(text.strip_prefix('\n').map(str::to_owned).unwrap_or(text))
    }

    fn text(&mut self, start: usize, depth: usize) -> TokenKind {
        self.at += 1;
        let mut pieces = Vec::new();
        let mut text = String::new();
        loop {
            text += self.while_is(|c| !matches!(c, '"' | '\\' | '\n' | '\r'));
            let escape = self.at;
            match self.peek() {
                Some('"') => {
                    self.at += 1;
                    break;
                }
                Some('\\') => self.at += 1,
                _ => {
                    if self.text[start..self.at].contains('}') {
                        self.lost_braces.push(start as u32);
                    }
                    self.mistakes.push(Mistake::error(self.place(start), "`\"` is missing at the end of a text"));
                    break;
                }
            }
            if self.eat("(") {
                if depth == NESTED_TEXTS {
                    self.mistakes.push(Mistake::error(self.place(escape), TOO_DEEP));
                    self.at = self.text.len();
                    self.is_cut_off = true;
                    break;
                }
                if !text.is_empty() {
                    pieces.push(TextPiece::Text(std::mem::take(&mut text)));
                }
                let (opening, known) = (self.place(escape), self.mistakes.len());
                let was_cut_off = std::mem::take(&mut self.is_cut_off);
                pieces.push(TextPiece::Code(self.until(true, depth + 1)));
                if self.is_cut_off {
                    self.unclosed_code(opening, known);
                    break;
                }
                self.is_cut_off = was_cut_off;
            } else {
                text.extend(self.escaped(escape));
            }
        }
        if !text.is_empty() {
            pieces.push(TextPiece::Text(text));
        }
        TokenKind::Text(pieces)
    }

    fn unclosed_code(&mut self, opening: Place, known: usize) {
        if self.mistakes[known..].iter().any(|mistake| mistake.message == TOO_DEEP) {
            return;
        }
        self.mistakes.truncate(known);
        self.mistakes.push(Mistake::error(opening, "`)` is missing at the end of `\\(`"));
    }

    fn escaped(&mut self, start: usize) -> Option<char> {
        for (written, meant) in [("n", '\n'), ("t", '\t'), ("\"", '"'), ("\\", '\\')] {
            if self.eat(written) {
                return Some(meant);
            }
        }
        if self.eat("u{") {
            let digits = self.while_is(|c| c.is_ascii_hexdigit());
            let meant = u32::from_str_radix(digits, 16).ok().and_then(char::from_u32);
            if self.eat("}") && meant.is_some() {
                return meant;
            }
        }
        let message = "After `\\` in a text comes `n`, `t`, `\"`, `\\`, `u{…}` or `(…)`";
        self.mistakes.push(Mistake::error(self.place(start), message));
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{Lexer, SYMBOLS, TokenKind};

    #[test]
    fn symbols_that_touch_are_read_from_the_longest() {
        let pairs = SYMBOLS.iter().flat_map(|first| SYMBOLS.iter().map(move |second| format!("{first}{second}")));
        for text in pairs.filter(|text| !text.contains("//") && !text.contains("/*")) {
            let mut rest = text.as_str();
            let mut wanted = Vec::new();
            while let Some(longest) =
                SYMBOLS.into_iter().filter(|one| rest.starts_with(one)).max_by_key(|one| one.len())
            {
                wanted.push(TokenKind::Symbol(longest));
                rest = &rest[longest.len()..];
            }
            wanted.push(TokenKind::End);
            let mut lexer = Lexer::new(&text, 0);
            let found: Vec<_> = lexer.tokens().into_iter().map(|token| token.kind).collect();
            assert_eq!(found, wanted, "{text}");
            assert!(lexer.mistakes.is_empty(), "{text}");
        }
    }
}
