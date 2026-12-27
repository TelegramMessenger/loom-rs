use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{Comment, Stands};
use loom_compiler::{CompileError, Lexer, TokenKind};

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: Kind,
    pub place: Place,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Word(String),
    Number(f64, bool),
    Pixels(f64),
    Percent(String),
    Text(Vec<Piece>),
    Raw(String),
    Symbol(&'static str),
    End,
}

#[derive(Clone, Debug)]
pub enum Piece {
    Text(String),
    Code(Vec<Token>),
}

pub fn tokens(source: &str, file: u32) -> Result<(Vec<Token>, Vec<Comment>), CompileError> {
    let mut bytes = Vec::with_capacity(source.len() + 1);
    for (at, letter) in source.char_indices() {
        bytes.extend(std::iter::repeat_n(at as u32, letter.len_utf16()));
    }
    bytes.push(source.len() as u32);
    let mut reader = Reader { source, bytes, file, comments: Vec::new() };
    let found = Lexer::new(source, 0, 1).tokens()?;
    let tokens = reader.all(found, 0)?;
    reader.comments.sort_by_key(|comment| comment.place.start);
    Ok((tokens, reader.comments))
}

struct Reader<'a> {
    source: &'a str,
    bytes: Vec<u32>,
    file: u32,
    comments: Vec<Comment>,
}

impl Reader<'_> {
    fn all(&mut self, found: Vec<loom_compiler::Token>, from: u32) -> Result<Vec<Token>, CompileError> {
        let mut out: Vec<Token> = Vec::with_capacity(found.len());
        let mut end = from;
        let mut last = None;
        for token in found {
            let (start, stop) = (self.bytes[token.loc.offset as usize], self.bytes[token.end as usize]);
            let place = Place { file: self.file, start, end: stop };
            let is_word = !matches!(token.kind, TokenKind::Eof | TokenKind::Symbol("," | ")" | "]" | "}"));
            self.comments_between(end, place, last, is_word);
            end = stop;
            if token.kind != TokenKind::Symbol(",") {
                last = Some(place);
            }
            let kind = match token.kind {
                TokenKind::Ident(word) => Kind::Word(word),
                TokenKind::Number(value, is_int) => Kind::Number(value, is_int),
                TokenKind::Pixels(value) => Kind::Pixels(value),
                TokenKind::Symbol(symbol) => Kind::Symbol(symbol),
                TokenKind::Eof => Kind::End,
                TokenKind::String(text) => match &self.source[start as usize..stop as usize] {
                    written if written.starts_with("\"\"\"") => Kind::Raw(text),
                    written if written.starts_with('"') => Kind::Text(self.pieces(&text, &token.interpolations)?),
                    _ => Kind::Percent(text),
                },
            };
            out.push(Token { kind, place, line: token.loc.line });
        }
        Ok(out)
    }

    fn pieces(&mut self, text: &str, starts: &[loom_compiler::syntax::Location]) -> Result<Vec<Piece>, CompileError> {
        let mut pieces = Vec::new();
        let mut rest = text;
        for start in starts {
            let Some((before, after)) = rest.split_once('\u{1}') else { break };
            let Some((code, after)) = after.split_once('\u{2}') else { break };
            if !before.is_empty() {
                pieces.push(Piece::Text(before.to_owned()));
            }
            let found = Lexer::new(code, start.offset, start.line).tokens()?;
            pieces.push(Piece::Code(self.all(found, self.bytes[start.offset as usize])?));
            rest = after;
        }
        if !rest.is_empty() {
            pieces.push(Piece::Text(rest.to_owned()));
        }
        Ok(pieces)
    }

    fn comments_between(&mut self, from: u32, next: Place, last: Option<Place>, is_word: bool) {
        let gap = &self.source[from as usize..next.start as usize];
        let mut at = 0;
        let mut is_new_line = last.is_none();
        let known = self.comments.len();
        while let Some(found) = gap[at..].find("//").into_iter().chain(gap[at..].find("/*")).min() {
            let start = at + found;
            is_new_line |= gap[at..start].contains(['\n', '\r']);
            let is_line = gap[start..].starts_with("//");
            let len =
                if is_line { gap[start..].find(['\n', '\r']) } else { gap[start + 2..].find("*/").map(|end| end + 4) };
            let end = len.map_or(gap.len(), |len| start + len);
            let mut text = gap[start..end].trim_end().to_owned();
            if !(is_line || text.ends_with("*/") && text.len() > 3) {
                text += " */";
            }
            let place = Place { file: self.file, start: from + start as u32, end: from + end as u32 };
            let (stands, beside) = match last {
                Some(last) if !is_new_line => (Stands::After, last),
                _ => (Stands::Above, next),
            };
            self.comments.push(Comment { stands, beside, text, place });
            is_new_line |= is_line || gap[start..end].contains(['\n', '\r']);
            at = end;
        }
        let mut end = gap.len();
        for comment in self.comments[known..].iter_mut().rev() {
            let start = (comment.place.start - from) as usize;
            if !is_word || !comment.text.starts_with("/*") || gap[start..end].contains(['\n', '\r']) {
                break;
            }
            comment.stands = Stands::Before;
            comment.beside = next;
            end = start;
        }
    }
}
