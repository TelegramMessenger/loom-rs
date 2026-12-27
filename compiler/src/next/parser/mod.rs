mod declarations;
mod expressions;
mod meant;
mod recovery;
mod statements;
mod views;

pub use expressions::{is_bracketed, operator};
pub use recovery::MOST_MISTAKES;
pub use statements::timer_word;

use super::lexer::{Lexer, TextPiece, Token, TokenKind};
use super::mistake::Mistake;
use super::place::Place;
use super::syntax::{File, Name};

pub const DEEPEST: usize = 128;

const RESERVED: [&str; 16] = [
    "true", "false", "nil", "if", "else", "for", "in", "switch", "case", "let", "var", "return", "await", "try",
    "catch", "emit",
];

pub fn is_reserved(word: &str) -> bool {
    word == "func" || RESERVED.contains(&word)
}

pub fn parse(text: &str, file: u32) -> (File, Vec<Mistake>) {
    let mut lexer = Lexer::new(text, file);
    let tokens = lexer.tokens();
    let mut unread: Vec<u32> = lexer.mistakes.iter().map(|mistake| mistake.place.start).collect();
    unread.sort_unstable();
    let mut parser = Parser {
        tokens,
        at: 0,
        last: Place::default(),
        depth: 0,
        height: 0,
        in_brackets: false,
        ends: Ends::Never,
        item: 0,
        stops: 0,
        is_cut_off: lexer.is_cut_off,
        is_in_actions: false,
        is_in_component: false,
        closing: None,
        next_at_the_top: &[],
        after_return: 0,
        ended: None,
        lost_braces: lexer.lost_braces,
        unread,
        mistakes: Vec::new(),
    };
    let mut tree = File { comments: lexer.comments, ..File::default() };
    parser.file(&mut tree);
    let mut mistakes = lexer.mistakes;
    mistakes.append(&mut parser.mistakes);
    mistakes.sort_by_key(|mistake| mistake.place.start);
    mistakes.truncate(MOST_MISTAKES);
    (tree, mistakes)
}

struct Stop;

type Read<T> = Result<T, Stop>;

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    last: Place,
    depth: usize,
    height: usize,
    in_brackets: bool,
    ends: Ends,
    item: u32,
    stops: usize,
    is_cut_off: bool,
    is_in_actions: bool,
    is_in_component: bool,
    closing: Option<usize>,
    next_at_the_top: &'static [&'static str],
    after_return: usize,
    ended: Option<Place>,
    lost_braces: Vec<u32>,
    unread: Vec<u32>,
    mistakes: Vec<Mistake>,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Ends {
    #[default]
    Never,
    BeforeLet,
    AtAnd,
}

impl Parser {
    fn token(&self) -> &Token {
        self.ahead(0)
    }

    fn ahead(&self, n: usize) -> &Token {
        &self.tokens[(self.at + n).min(self.tokens.len() - 1)]
    }

    fn place(&self) -> Place {
        self.token().place
    }

    fn since(&self, start: Place) -> Place {
        start.to(self.last)
    }

    fn take(&mut self) -> TokenKind {
        let last = self.tokens.len() - 1;
        self.last = self.place();
        if self.at == last {
            return TokenKind::End;
        }
        self.at += 1;
        match &mut self.tokens[self.at - 1].kind {
            TokenKind::Symbol(symbol) => TokenKind::Symbol(symbol),
            kind => std::mem::replace(kind, TokenKind::End),
        }
    }

    fn stop<T>(&mut self, place: Place, message: impl Into<String>) -> Read<T> {
        self.tell(Mistake::error(place, message));
        Err(Stop)
    }

    fn refuse<T>(&mut self, place: Place, message: impl Into<String>, help: impl Into<String>) -> Read<T> {
        self.tell(Mistake::error(place, message).help(help));
        Err(Stop)
    }

    fn expected<T>(&mut self, what: &str) -> Read<T> {
        let found = self.token().kind.written();
        self.stop(self.place(), format!("Expected {what}, and found {found}"))
    }

    fn is(&self, symbol: &str) -> bool {
        self.ahead(0).is(symbol)
    }

    fn is_word(&self, word: &str) -> bool {
        self.ahead(0).is_word(word)
    }

    fn eat(&mut self, symbol: &str) -> bool {
        let found = self.is(symbol);
        if found {
            self.take();
        }
        found
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let found = self.is_word(word);
        if found {
            self.take();
        }
        found
    }

    fn need(&mut self, symbol: &str) -> Read<()> {
        if self.eat(symbol) { Ok(()) } else { self.expected(&format!("`{symbol}`")) }
    }

    fn need_word(&mut self, word: &str) -> Read<()> {
        if self.eat_word(word) { Ok(()) } else { self.expected(&format!("`{word}`")) }
    }

    fn name(&mut self) -> Read<Name> {
        match &self.token().kind {
            TokenKind::Word(word) if is_reserved(word) => {
                let message = format!("`{word}` is a word of the language, and can't be a name");
                self.stop(self.place(), message)
            }
            TokenKind::Word(_) => self.any_word(),
            _ => self.expected("a name"),
        }
    }

    fn capital_name(&mut self, what: &str) -> Read<Name> {
        let name = self.name()?;
        let mut letters = name.text.chars();
        let Some(first) = letters.next().filter(|first| first.is_lowercase()) else { return Ok(name) };
        let better: String = first.to_uppercase().chain(letters).collect();
        self.refuse(name.place, format!("The name of {what} starts with a capital"), format!("Write `{better}`"))
    }

    fn any_word(&mut self) -> Read<Name> {
        if self.starts_a_declaration(self.at) { self.expected("a name") } else { self.word() }
    }

    fn word(&mut self) -> Read<Name> {
        let place = self.place();
        if !matches!(self.token().kind, TokenKind::Word(_)) {
            return self.expected("a name");
        }
        match self.take() {
            TokenKind::Word(text) => Ok(Name { text, place }),
            _ => Err(Stop),
        }
    }

    fn plain_text(&mut self) -> Read<String> {
        match &self.token().kind {
            TokenKind::Raw(_) | TokenKind::Text(_) => {}
            _ => return self.expected("a text"),
        }
        let place = self.place();
        match self.take() {
            TokenKind::Raw(text) => Ok(text),
            TokenKind::Text(mut pieces) => match (pieces.pop(), pieces.is_empty()) {
                (None, _) => Ok(String::new()),
                (Some(TextPiece::Text(text)), true) => Ok(text),
                _ => self.stop(place, "This text can't have `\\(…)` in it"),
            },
            _ => Err(Stop),
        }
    }

    fn is_end(&self) -> bool {
        let token = self.token();
        token.starts_line
            || matches!(token.kind, TokenKind::End)
            || token.is(";")
            || token.is("}")
            || token.is_word("case")
            || token.is_word("else")
    }

    fn end(&mut self) -> Read<()> {
        if !self.is_end() {
            return self.expected("a new line or `;`");
        }
        self.skip_ends();
        Ok(())
    }

    fn skip_ends(&mut self) {
        while self.eat(";") {}
    }

    fn follows(&self, symbol: &str) -> bool {
        self.is(symbol) && (self.in_brackets || !self.token().starts_line)
    }

    fn enter(&mut self) -> Read<()> {
        if self.depth == DEEPEST {
            return self.too_deep();
        }
        self.depth += 1;
        Ok(())
    }

    fn too_deep<T>(&mut self) -> Read<T> {
        self.stop(self.place(), format!("This is nested deeper than {DEEPEST} levels"))
    }

    fn higher(&mut self, height: usize) -> Read<()> {
        self.height = height + 1;
        if self.height > DEEPEST { self.too_deep() } else { Ok(()) }
    }

    fn braces<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        let start = self.place();
        if self.depth == 0 && self.is("{") {
            self.closing = self.closing_of(self.at);
        }
        self.need("{")?;
        self.enter()?;
        let outside = (std::mem::replace(&mut self.in_brackets, false), std::mem::take(&mut self.ends));
        let was_in_actions = std::mem::take(&mut self.is_in_actions);
        let result = read(self);
        if result.is_ok() && self.is_block_cut_off() {
            return self.unclosed("{", "}", start);
        }
        if result.is_ok() {
            self.need("}")?;
        }
        (self.in_brackets, self.ends) = outside;
        self.is_in_actions = was_in_actions;
        self.depth -= 1;
        result
    }

    fn list<T>(&mut self, open: &str, close: &str, mut read: impl FnMut(&mut Self) -> Read<T>) -> Read<Vec<T>> {
        let (start, opened) = (self.place(), self.at);
        self.need(open)?;
        let outside = (std::mem::replace(&mut self.in_brackets, true), std::mem::take(&mut self.ends));
        let mut all = Vec::new();
        while !self.is(close) {
            if open == "{" && self.starts_at_the_top(self.at) && !self.is_closed(opened) {
                return self.unclosed(open, close, start);
            }
            all.push(read(self)?);
            if !self.eat(",") {
                break;
            }
        }
        let is_cut_off = !self.is(close) && (self.starts_a_value() || self.is_block_cut_off());
        if is_cut_off && open != "<" && !self.is_closed(opened) {
            return self.unclosed(open, close, start);
        }
        if !self.is(close) && self.starts_a_value() {
            return self.stop(self.place(), "A comma is missing before this");
        }
        if self.is(";") {
            return self.expected("a comma");
        }
        self.need(close)?;
        (self.in_brackets, self.ends) = outside;
        Ok(all)
    }

    fn starts_a_value(&self) -> bool {
        !matches!(self.token().kind, TokenKind::Symbol(_) | TokenKind::End) && !self.is_word("in")
    }

    fn after_brackets(&self, from: usize) -> usize {
        self.after_brackets_within(usize::MAX, from)
    }

    fn after_brackets_within(&self, most: usize, from: usize) -> usize {
        let mut open = 0usize;
        for n in (from..).take(most) {
            let token = self.ahead(n);
            if token.kind == TokenKind::End {
                return n;
            }
            if token.is("(") || token.is("[") || token.is("{") {
                open += 1;
            } else if token.is(")") || token.is("]") || token.is("}") {
                open = open.saturating_sub(1);
                if open == 0 {
                    return n + 1;
                }
            }
        }
        from
    }
}

impl Token {
    pub fn is(&self, symbol: &str) -> bool {
        matches!(self.kind, TokenKind::Symbol(found) if found == symbol)
    }

    pub fn is_word(&self, word: &str) -> bool {
        matches!(&self.kind, TokenKind::Word(found) if found == word)
    }

    fn is_name(&self) -> bool {
        matches!(&self.kind, TokenKind::Word(word) if !is_reserved(word))
    }

    fn starts_with(&self, is_wanted: fn(char) -> bool) -> bool {
        matches!(&self.kind, TokenKind::Word(word) if word.starts_with(is_wanted))
    }
}

impl TokenKind {
    fn written(&self) -> String {
        match self {
            TokenKind::Word(word) => format!("`{word}`"),
            TokenKind::Symbol(symbol) => format!("`{symbol}`"),
            TokenKind::Int(_) | TokenKind::Number(_) | TokenKind::Percent(_) | TokenKind::Pixels(_) => {
                "a number".into()
            }
            TokenKind::Color(_) => "a color".into(),
            TokenKind::Text(_) | TokenKind::Raw(_) => "a text".into(),
            TokenKind::End => "the end".into(),
        }
    }
}
