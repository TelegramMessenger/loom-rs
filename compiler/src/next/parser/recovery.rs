use super::super::lexer::{Token, TokenKind};
use super::super::mistake::Mistake;
use super::super::place::Place;
use super::{DEEPEST, Parser, Read, Stop};

pub const MOST_MISTAKES: usize = 100;

const ONLY_AT_THE_TOP: [&str; 7] = ["component", "type", "enum", "look", "layout", "environment", "test"];
const ALSO_AT_THE_TOP: [&str; 6] = ["import", "let", "func", "async", "public", "extern"];
const GOES_ON_A_LINE: [&str; 5] = ["else", "catch", "in", "key", "from"];

impl Parser {
    pub(super) fn item<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Option<T> {
        let outside = (self.depth, self.in_brackets, self.ends, self.is_in_actions);
        let place = self.place();
        let outer = std::mem::replace(&mut self.item, place.start);
        let start = self.at;
        let result = read(self);
        self.item = outer;
        if result.is_err() {
            let goes_on_here = self.at > start && self.is_block_cut_off();
            (self.depth, self.in_brackets, self.ends, self.is_in_actions) = outside;
            if !goes_on_here || self.stops >= MOST_MISTAKES {
                self.go_on_after(start);
            }
        }
        result.ok()
    }

    pub(super) fn tell(&mut self, mistake: Mistake) {
        let next = self.unread.partition_point(|start| *start < self.item);
        let is_after_an_unread_one = self.unread.get(next).is_some_and(|start| *start <= mistake.place.end);
        if !is_after_an_unread_one {
            self.add(mistake);
        }
        self.stops += 1;
    }

    fn add(&mut self, mistake: Mistake) {
        let is_too_many = self.stops >= MOST_MISTAKES || self.mistakes.len() == MOST_MISTAKES;
        if !is_too_many && self.mistakes.iter().all(|known| known.place.start != mistake.place.start) {
            self.mistakes.push(mistake);
        }
    }

    pub(super) fn unclosed<T>(&mut self, open: &str, close: &str, start: Place) -> Read<T> {
        let block = start.start..self.place().start;
        let is_lost = |at: &u32| block.contains(at);
        if open == "{" && self.lost_braces.iter().any(is_lost) {
            self.lost_braces.retain(|at| !is_lost(at));
        } else if self.is_cut_off {
            self.stops += usize::from(open != "{");
        } else {
            let mistake = Mistake::error(self.place(), format!("`{close}` is missing"));
            let mistake = mistake.note(start, format!("This `{open}` isn't closed"));
            if open == "{" { self.add(mistake) } else { self.tell(mistake) }
        }
        self.stops += usize::from(open == "{" && self.depth == 1);
        Err(Stop)
    }

    pub(super) fn is_block_cut_off(&self) -> bool {
        if self.token().kind == TokenKind::End || self.starts_a_declaration(self.at) {
            return true;
        }
        let is_in_a_member = self.depth > usize::from(self.is_in_component);
        if is_in_a_member {
            self.starts_a_part_of_an_open_page(self.at, self.is_in_actions)
        } else {
            self.depth > 0 && self.closing.is_none() && self.starts_with_one_of(self.at, self.next_at_the_top)
        }
    }

    fn starts_a_part_of_an_open_page(&self, n: usize, is_in_actions: bool) -> bool {
        let token = &self.tokens[n];
        if self.closing.is_some() || !token.starts_line {
            return false;
        }
        let is_value = n == self.after_return;
        self.is_member_at(n) || is_in_actions && self.is_in_component && !is_value && self.starts_views(n)
    }

    fn starts_views(&self, mut n: usize) -> bool {
        for _ in 0..DEEPEST {
            let TokenKind::Word(word) = &self.tokens[n].kind else { return false };
            let next = &self.tokens[n + 1];
            if word.starts_with(char::is_uppercase) && (next.is("{") || next.is("(")) {
                return true;
            }
            let after = match word.as_str() {
                "if" | "for" | "switch" => "{",
                "case" => ":",
                _ => return false,
            };
            let on_this_line = |at: &usize| !self.tokens[*at].starts_line;
            let Some(at) = (n + 1..self.tokens.len()).take_while(on_this_line).find(|at| self.tokens[*at].is(after))
            else {
                return false;
            };
            n = at + 1;
        }
        false
    }

    pub(super) fn closing_of(&self, open: usize) -> Option<usize> {
        let mut signs = Vec::new();
        (open..self.tokens.len()).find(|n| {
            follow(&mut signs, &self.tokens[*n]);
            signs.is_empty()
        })
    }

    pub(super) fn is_balanced(&self, from: usize) -> bool {
        let mut signs = Vec::new();
        self.tokens[from..self.at].iter().all(|token| follow(&mut signs, token)) && signs.is_empty()
    }

    pub(super) fn is_closed(&self, open: usize) -> bool {
        let mut signs = Vec::new();
        for n in open..self.tokens.len() {
            let is_next = self.starts_a_declaration(n) || self.starts_a_part_of_an_open_page(n, false);
            if n > open && is_next || !follow(&mut signs, &self.tokens[n]) {
                return false;
            }
            if signs.is_empty() {
                return true;
            }
        }
        false
    }

    pub(super) fn skip_to_a_declaration(&mut self) {
        while self.token().kind != TokenKind::End && !self.starts_at_the_top(self.at) {
            self.take();
        }
    }

    fn go_on_after(&mut self, start: usize) {
        let end = self.tokens.len() - 1;
        self.at = if self.stops >= MOST_MISTAKES { end } else { self.next_item(start, end) };
        self.last = self.tokens[self.at.saturating_sub(1)].place;
    }

    fn next_item(&self, start: usize, last: usize) -> usize {
        let from = self.at.max(start + 1).min(last);
        let mut signs = Vec::new();
        let mut blocks = 0;
        let mut end = last;
        for n in start..last {
            if n == from {
                blocks = signs.iter().filter(|sign| **sign == "{").count();
            }
            if n >= from {
                if signs.is_empty() && self.starts_an_item(n) {
                    return n;
                }
                if self.starts_a_declaration(n) || self.starts_a_part_of_an_open_page(n, false) {
                    end = n;
                    break;
                }
            }
            if !follow(&mut signs, &self.tokens[n]) && n > start {
                end = n;
                break;
            }
        }
        if signs.is_empty() {
            return end;
        }
        for n in from..end {
            if blocks == 0 && self.starts_an_item(n) {
                return n;
            }
            if self.tokens[n].is("{") {
                blocks += 1;
            } else if self.tokens[n].is("}") {
                blocks = blocks.saturating_sub(1);
            }
        }
        end
    }

    fn starts_an_item(&self, n: usize) -> bool {
        let token = &self.tokens[n];
        let TokenKind::Word(word) = &token.kind else { return token.is(";") };
        word == "case"
            || word == "else" && self.tokens[n + 1].is(":")
            || token.starts_line && !GOES_ON_A_LINE.contains(&word.as_str())
    }

    fn starts_with_one_of(&self, n: usize, words: &[&str]) -> bool {
        let token = &self.tokens[n];
        let TokenKind::Word(word) = &token.kind else { return false };
        if !token.starts_line || !words.contains(&word.as_str()) {
            return false;
        }
        let next = &self.tokens[n + 1];
        let is_named = match next.kind {
            TokenKind::Word(_) => true,
            TokenKind::Text(_) | TokenKind::Raw(_) => word == "test" || word == "import",
            _ => false,
        };
        is_named && !next.starts_line
    }

    pub(super) fn starts_a_declaration(&self, n: usize) -> bool {
        self.closing.is_none_or(|closing| n > closing) && self.is_only_at_the_top(n)
    }

    pub(super) fn is_only_at_the_top(&self, n: usize) -> bool {
        self.starts_with_one_of(n, &ONLY_AT_THE_TOP)
    }

    pub(super) fn starts_at_the_top(&self, n: usize) -> bool {
        self.starts_a_declaration(n) || self.starts_with_one_of(n, &ALSO_AT_THE_TOP)
    }
}

fn follow(signs: &mut Vec<&'static str>, token: &Token) -> bool {
    let TokenKind::Symbol(sign) = token.kind else { return true };
    match sign {
        "(" | "[" | "{" => signs.push(sign),
        ")" => _ = signs.pop_if(|open| *open == "("),
        "]" => _ = signs.pop_if(|open| *open == "["),
        "}" => match signs.iter().rposition(|open| *open == "{") {
            Some(open) => signs.truncate(open),
            None => return false,
        },
        _ => {}
    }
    true
}
