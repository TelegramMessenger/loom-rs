use super::super::lexer::{Token, TokenKind};
use super::super::mistake::Mistake;
use super::super::place::Place;
use super::super::syntax::Name;
use super::{Parser, Read, Stop, is_reserved};

const WORDS: [(&str, &str); 13] = [
    ("private", "Leave it out: what isn't `public` needs no word"),
    ("computed", "Write `let`"),
    ("const", "Write `let`"),
    ("fn", "Write `func`"),
    ("function", "Write `func`"),
    ("def", "Write `func`"),
    ("struct", "Write `type`, at the top of the file"),
    ("class", "Write `type`, at the top of the file"),
    ("interface", "Write `type`, at the top of the file"),
    ("elseif", "Write `else if`"),
    ("elif", "Write `else if`"),
    ("while", "Go over a list, with `for x in items { … }`"),
    ("foreach", "Write `for x in items { … }`"),
];
const CHANGES: [&str; 5] = ["=", "+=", "-=", "*=", "/="];
const SIGNS: [(&str, &str); 2] = [("and", "Write `&&`"), ("or", "Write `||`")];
const FUNCTIONS: [&str; 4] = ["func", "fn", "function", "def"];
const TYPES: [(&str, &str); 14] = [
    ("int", "int"),
    ("number", "number"),
    ("string", "string"),
    ("bool", "bool"),
    ("color", "color"),
    ("date", "date"),
    ("Int", "int"),
    ("integer", "int"),
    ("double", "number"),
    ("float", "number"),
    ("Double", "number"),
    ("Float", "number"),
    ("String", "string"),
    ("boolean", "bool"),
];

fn found(table: &[(&str, &'static str)], word: &str) -> Option<&'static str> {
    table.iter().find(|(theirs, _)| *theirs == word).map(|(_, ours)| *ours)
}

fn is_ending(token: &Token) -> bool {
    token.starts_line || token.kind == TokenKind::End || token.is(";") || token.is("}")
}

impl Parser {
    fn word_before_another(&self) -> Option<&str> {
        let TokenKind::Word(word) = &self.token().kind else { return None };
        let next = self.ahead(1);
        (matches!(next.kind, TokenKind::Word(_)) && !next.starts_line).then_some(word)
    }

    pub(super) fn has_our_word(&mut self) -> Read<()> {
        let Some(word) = self.word_before_another() else { return Ok(()) };
        let Some(help) = found(&WORDS, word).or_else(|| found(&SIGNS, word)) else { return Ok(()) };
        let message = format!("There is no `{word}`");
        self.refuse(self.place(), message, help)
    }

    pub(super) fn is_an_action(&mut self) -> Read<()> {
        if self.is_word("default") && self.ahead(1).is(":") {
            return self.no_default();
        }
        if self.is_only_at_the_top(self.at) {
            return self.is_not_at_the_top();
        }
        let Some(word) = self.word_before_another() else { return Ok(()) };
        let is_async_function = word == "async" && self.ahead(1).is_word("func");
        if FUNCTIONS.contains(&word) || is_async_function {
            let help = "Write it at the top of the file or of the component";
            return self.refuse(self.place(), "A function can't stand among actions", help);
        }
        if word == "async" {
            return self.no_async();
        }
        if self.is_member() {
            let help = match word {
                "state" | "kept" => "Write `let` or `var` in an action",
                _ => "Write it at the top of the component",
            };
            let message = format!("`{word}` belongs to the component's members");
            return self.refuse(self.place(), message, help);
        }
        self.has_our_word()
    }

    pub(super) fn no_default<T>(&mut self) -> Read<T> {
        self.refuse(self.place(), "There is no `default:`", "Write `else:`")
    }

    pub(super) fn no_async<T>(&mut self) -> Read<T> {
        self.refuse(self.place(), "`async` goes before `func` only", "Leave it out")
    }

    pub(super) fn is_not_at_the_top<T>(&mut self) -> Read<T> {
        let message = format!("{} stands at the top of a file", self.token().kind.written());
        self.refuse(self.place(), message, "Move it out of here")
    }

    pub(super) fn is_wrongly_public(&self) -> bool {
        let is_function = self.ahead(1).is_word("func") || self.ahead(1).is_word("async");
        self.is_word("public") && self.word_before_another().is_some() && !is_function
    }

    pub(super) fn no_public<T>(&mut self) -> Read<T> {
        self.refuse(self.place(), "Only a function of a page can be `public`", "Leave `public` out")
    }

    pub(super) fn is_our_type(&mut self, name: &Name) -> Read<()> {
        let list = "The type of a list is written in brackets";
        if self.is("[") && self.ahead(1).is("]") {
            return self.refuse(name.place, list, format!("Write `[{}]`", name.text));
        }
        if !self.is("<") {
            return Ok(());
        }
        let first = self.one_word_before(1, ">").unwrap_or("…");
        let (message, help) = match name.text.as_str() {
            "Array" | "List" | "Vector" | "Vec" | "IList" | "IReadOnlyList" => (list, format!("Write `[{first}]`")),
            "Dictionary" | "Map" | "Record" | "HashMap" => {
                let value = self.one_word_before(3, ">").filter(|_| self.ahead(2).is(",")).unwrap_or("…");
                let has_texts = self.one_word_before(1, ",").is_none_or(|key| key == "string");
                let message = if has_texts {
                    "The type of a dictionary is written in brackets"
                } else {
                    "The keys of a dictionary are always texts"
                };
                (message, format!("Write `[string: {value}]`"))
            }
            "Optional" | "Nullable" => {
                let first = self.one_word_before(1, "?").unwrap_or(first);
                ("What may be missing has a `?`", format!("Write `{first}?`"))
            }
            _ => return self.stop(name.place, format!("There is no `{}<…>`", name.text)),
        };
        self.refuse(name.place, message, help)
    }

    fn one_word_before(&self, n: usize, sign: &str) -> Option<&str> {
        let TokenKind::Word(word) = &self.ahead(n).kind else { return None };
        self.ahead(n + 1).is(sign).then(|| found(&TYPES, word).unwrap_or(word))
    }

    pub(super) fn no_declaration<T>(&mut self) -> Read<T> {
        self.has_our_word()?;
        let place = self.place();
        if self.is_word("export") {
            let help = "Leave it out: another file can use whatever a file declares";
            return self.refuse(place, "There is no `export`", help);
        }
        let is_view = self.token().starts_with(char::is_uppercase) && self.token().is_name();
        let what = match self.word_before_another() {
            Some(word) if self.is_member() => format!("`{word}` belongs to the component's members"),
            _ if is_view => "A view stands in a component".to_owned(),
            _ => {
                return self.is_no_declaration(
                    place,
                    format!("Expected a declaration, and found {}", self.token().kind.written()),
                    None,
                );
            }
        };
        self.is_no_declaration(place, what, Some("Write it in `component Name { … }`"))
    }

    fn is_no_declaration<T>(&mut self, place: Place, message: String, help: Option<&str>) -> Read<T> {
        let mut mistake = Mistake::error(place, message);
        if let Some(help) = help {
            mistake = mistake.help(help);
        }
        if let Some(ended) = self.ended {
            mistake = mistake.note(ended, "The component before it ends here");
        }
        self.tell(mistake);
        Err(Stop)
    }

    pub(super) fn ends_its_conditions(&mut self) -> Read<()> {
        let ours = match &self.token().kind {
            TokenKind::Symbol(",") => Some("Write `&&`"),
            TokenKind::Symbol("=") => Some("Write `==`"),
            TokenKind::Word(word) => found(&SIGNS, word),
            _ => None,
        };
        let Some(help) = ours else { return Ok(()) };
        let message = format!("Expected `{{`, and found {}", self.token().kind.written());
        self.refuse(self.place(), message, help)
    }

    pub(super) fn is_no_decrement(&mut self) -> Read<()> {
        let is_doubled = self.at > 1 && self.tokens[self.at - 2].is("-") && self.tokens[self.at - 1].is("-");
        if !is_doubled || !is_ending(self.token()) || !self.is_an_action_alone() {
            return Ok(());
        }
        let place = self.tokens[self.at - 2].place.to(self.last);
        self.refuse(place, "There is no `--`", "Write `-= 1`")
    }

    pub(super) fn no_value<T>(&mut self) -> Read<T> {
        let before = |sign: &str| self.at > 0 && self.tokens[self.at - 1].is(sign);
        let ends = is_ending(self.ahead(1));
        let help = if self.token().starts_line {
            return self.expected("a value");
        } else if self.is_word("if") {
            "Write `a ? b : c`"
        } else if self.is("+") && before("+") && ends && self.is_an_action_alone() {
            "Write `+= 1`"
        } else if self.is("=") && before("==") {
            "Write `==`"
        } else if self.is("=") && before("!=") {
            "Write `!=`"
        } else {
            return self.expected("a value");
        };
        let message = format!("Expected a value, and found {}", self.token().kind.written());
        self.refuse(self.place(), message, help)
    }

    fn is_an_action_alone(&self) -> bool {
        let is_before = |token: &Token| token.is("{") || token.is(";");
        for (n, token) in self.tokens[..self.at].iter().enumerate().rev() {
            if n + 1 == self.after_return || CHANGES.iter().any(|sign| token.is(sign)) {
                return false;
            }
            if token.starts_line || is_before(token) {
                break;
            }
        }
        !self.in_brackets
    }

    pub(super) fn type_after(&self, name: &str, sign: &str) -> String {
        let other = match &self.token().kind {
            TokenKind::Word(other) if !is_reserved(other) => other,
            _ => return format!("Write it after a colon, such as `{sign}{name}: int`"),
        };
        if name == "_" {
            return "Leave the `_` out".to_owned();
        }
        if self.ahead(1).is(":") {
            return format!("Leave `{name}` out: a parameter has one name");
        }
        let is_type = |word: &str| word.starts_with(char::is_uppercase);
        match found(&TYPES, name).or_else(|| (is_type(name) && !is_type(other)).then_some(name)) {
            Some(ty) => format!("The type comes after the name: `{sign}{other}: {ty}`"),
            None => format!("Write it after a colon: `{sign}{name}: {other}`"),
        }
    }
}
