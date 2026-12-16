use loom_compiler::{Lexer, Token, TokenKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    State,
    Constant,
    Function,
    Component,
    Handler,
    Record,
    Enum,
    Library,
    Module,
    Local,
}

#[derive(Clone, Debug)]
pub struct Parameter {
    pub name: String,
    pub ty: String,
    pub optional: bool,
}

#[derive(Clone, Debug)]
pub struct Name {
    pub name: String,
    pub what: What,
    pub ty: String,
    pub members: Vec<Parameter>,
    pub start: u64,
    pub end: u64,
    pub scope: (u64, u64),
    pub exported: bool,
}

impl Name {
    pub fn signature(&self) -> String {
        let one = |m: &Parameter| if m.ty.is_empty() { m.name.clone() } else { format!("{}: {}", m.name, m.ty) };
        let members = || self.members.iter().map(one).collect::<Vec<_>>().join(", ");
        let typed = if self.ty.is_empty() { String::new() } else { format!(": {}", self.ty) };
        match self.what {
            What::State => format!("state {}{typed}", self.name),
            What::Constant | What::Local => format!("let {}{typed}", self.name),
            What::Function if self.ty.is_empty() => format!("func {}({})", self.name, members()),
            What::Function => format!("func {}({}) -> {}", self.name, members(), self.ty),
            What::Component => format!("component {}({})", self.name, members()),
            What::Handler => format!("on {}({})", self.name, members()),
            What::Record => format!("type {} {{ {} }}", self.name, members()),
            What::Enum => format!("enum {} {{ {} }}", self.name, members()),
            What::Library => format!("import {}", self.name),
            What::Module => format!("import {} from \"{}\"", self.name, self.ty),
        }
    }
}

#[derive(Default)]
pub struct Names {
    pub tokens: Vec<Token>,
    pub names: Vec<Name>,
    pub unclosed: Vec<u64>,
}

pub fn ident(token: &Token) -> Option<&str> {
    match &token.kind {
        TokenKind::Ident(name) => Some(name),
        _ => None,
    }
}

pub fn symbol(token: &Token) -> Option<&'static str> {
    match token.kind {
        TokenKind::Symbol(symbol) => Some(symbol),
        _ => None,
    }
}

pub fn opens(token: &Token) -> bool {
    matches!(symbol(token), Some("(" | "[" | "{"))
}

pub fn closes(token: &Token) -> bool {
    matches!(symbol(token), Some(")" | "]" | "}"))
}

fn closing(tokens: &[Token], open: usize) -> usize {
    let mut depth = 0;
    for (i, token) in tokens.iter().enumerate().skip(open) {
        if opens(token) {
            depth += 1;
        } else if closes(token) {
            depth -= 1;
            if depth == 0 {
                return i;
            }
        }
    }
    tokens.len() - 1
}

fn type_text(tokens: &[Token], mut at: usize) -> (String, usize) {
    let mut text = String::new();
    let mut depth = 0;
    while let Some(token) = tokens.get(at) {
        match &token.kind {
            TokenKind::Ident(name) => {
                let before = text.chars().next_back();
                if depth == 0 && before.is_some_and(|c| c.is_alphanumeric() || matches!(c, ']' | '?')) {
                    break;
                }
                text += name;
            }
            TokenKind::Symbol(s @ "[") => {
                depth += 1;
                text += s;
            }
            TokenKind::Symbol(s @ "]") if depth > 0 => {
                depth -= 1;
                text += s;
            }
            TokenKind::Symbol(s @ ("?" | ".")) => text += s,
            TokenKind::Symbol(":") if depth > 0 => text += ": ",
            _ => break,
        }
        at += 1;
    }
    (text, at)
}

fn parameters(tokens: &[Token], open: usize) -> (Vec<Parameter>, usize) {
    let close = closing(tokens, open);
    let mut out = Vec::new();
    let mut at = open + 1;
    while at < close {
        let Some(name) = ident(&tokens[at]) else {
            at += 1;
            continue;
        };
        let mut parameter = Parameter { name: name.to_owned(), ty: String::new(), optional: false };
        at += 1;
        if symbol(&tokens[at]) == Some(":") {
            (parameter.ty, at) = type_text(tokens, at + 1);
        } else if symbol(&tokens[at]) == Some("(") {
            (parameter.ty, _) = type_text(tokens, at + 1);
            at = closing(tokens, at) + 1;
        }
        let mut depth = 0;
        while at < close && (depth > 0 || symbol(&tokens[at]) != Some(",")) {
            parameter.optional |= symbol(&tokens[at]) == Some("=");
            if opens(&tokens[at]) {
                depth += 1;
            } else if closes(&tokens[at]) {
                depth -= 1;
            } else if depth == 0 && tokens[at].loc.line > tokens[at - 1].loc.line && ident(&tokens[at]).is_some() {
                break;
            }
            at += 1;
        }
        if at < close && symbol(&tokens[at]) == Some(",") {
            at += 1;
        }
        out.push(parameter);
    }
    (out, close)
}

fn closed(units: &[u16], token: &Token) -> bool {
    let (start, end) = (token.loc.offset as usize, token.end as usize);
    end > start + 1 && units.get(end - 1) == Some(&(b'"' as u16))
}

fn push_code(units: &[u16], token: &Token, out: &mut Vec<Token>) {
    let (start, end) = (token.loc.offset as usize, (token.end as usize).min(units.len()));
    let is = |at: usize, c: char| units.get(at) == Some(&(c as u16));
    if is(start, '"') && is(start + 1, '"') && is(start + 2, '"') {
        return;
    }
    let mut at = start + 1;
    while at + 1 < end {
        if !is(at, '\\') {
            at += 1;
            continue;
        }
        if !is(at + 1, '(') {
            at += 2;
            continue;
        }
        let code = at + 2;
        let (mut depth, mut quoted) = (1, false);
        let mut close = code;
        while close < end && !(depth == 0 || close + 1 == end && is(close, '"') && !quoted && is(start, '"')) {
            if is(close, '"') {
                quoted = !quoted;
            } else if !quoted && is(close, '(') {
                depth += 1;
            } else if !quoted && is(close, ')') {
                depth -= 1;
            }
            close += 1;
        }
        let last = if depth == 0 { close - 1 } else { close };
        let source = String::from_utf16_lossy(&units[code..last.max(code)]);
        let (mut inside, _) = Lexer::new(&source, code as u64, token.loc.line).tokens_and_errors();
        inside.pop();
        let mut open = token.clone();
        open.kind = TokenKind::Symbol("(");
        open.loc.offset = at as u64;
        open.end = code as u64;
        let mut shut = open.clone();
        shut.kind = TokenKind::Symbol(")");
        shut.loc.offset = last as u64;
        shut.end = last as u64 + 1;
        out.push(open);
        for token in inside {
            let text = matches!(token.kind, TokenKind::String(_));
            out.push(token);
            if text {
                push_code(units, &out[out.len() - 1].clone(), out);
            }
        }
        if depth == 0 {
            out.push(shut);
        }
        at = close.max(code);
    }
}

impl Names {
    pub fn read(source: &str) -> Names {
        let units: Vec<u16> = source.encode_utf16().collect();
        let (plain, _) = Lexer::new(source, 0, 1).tokens_and_errors();
        let mut tokens = Vec::with_capacity(plain.len());
        for token in plain {
            let text = matches!(token.kind, TokenKind::String(_));
            tokens.push(token);
            if text {
                push_code(&units, &tokens[tokens.len() - 1].clone(), &mut tokens);
            }
        }
        let unclosed = tokens.iter().filter(|t| matches!(t.kind, TokenKind::String(_)) && !closed(&units, t));
        let unclosed = unclosed.map(|t| t.loc.offset).collect();
        let mut names = Names { tokens, names: Vec::new(), unclosed };
        names.scan();
        names
    }

    fn push(&mut self, at: usize, what: What, ty: String, members: Vec<Parameter>, scope: (u64, u64), exported: bool) {
        let token = &self.tokens[at];
        if let Some(name) = ident(token) {
            let name = name.to_owned();
            self.names.push(Name { name, what, ty, members, start: token.loc.offset, end: token.end, scope, exported });
        }
    }

    fn parameter_names(&mut self, members: &[Parameter], open: usize, close: usize, scope: (u64, u64)) {
        for member in members {
            let at = (open..close).find(|i| ident(&self.tokens[*i]) == Some(&member.name));
            if let Some(at) = at {
                self.push(at, What::Local, member.ty.clone(), Vec::new(), scope, false);
            }
        }
    }

    fn scan(&mut self) {
        const EVERYWHERE: (u64, u64) = (0, u64::MAX);
        let mut blocks: Vec<usize> = Vec::new();
        let mut exported = false;
        for at in 0..self.tokens.len() {
            let token = &self.tokens[at];
            if opens(token) {
                blocks.push(at);
                continue;
            }
            if closes(token) {
                blocks.pop();
                continue;
            }
            let Some(word) = ident(token).map(str::to_owned) else { continue };
            let next = self.tokens.get(at + 1);
            let followed = next.and_then(ident).is_some();
            if word == "export" && blocks.is_empty() {
                exported = true;
                continue;
            }
            let shown = std::mem::take(&mut exported);
            if next.and_then(symbol) == Some("=>") {
                let end = self.end_of_expression(at + 2);
                self.push(at, What::Local, String::new(), Vec::new(), (token_start(&self.tokens[at]), end), false);
                continue;
            }
            if !followed {
                if word == "import" && blocks.is_empty() && next.is_some_and(|t| matches!(t.kind, TokenKind::String(_)))
                {
                    self.module(at + 1, String::new());
                }
                continue;
            }
            let after = self.tokens.get(at + 2).and_then(symbol);
            match word.as_str() {
                "state" | "let" | "var" => {
                    let (ty, _) = if after == Some(":") { type_text(&self.tokens, at + 3) } else { (String::new(), 0) };
                    let ty = if ty.is_empty() { self.literal_type(at + 3) } else { ty };
                    let scope = match blocks.last() {
                        Some(open) => (self.tokens[at].end, self.tokens[closing(&self.tokens, *open)].end),
                        None => EVERYWHERE,
                    };
                    let what = match (word.as_str(), blocks.is_empty()) {
                        (_, false) => What::Local,
                        ("let", _) => What::Constant,
                        _ => What::State,
                    };
                    self.push(at + 1, what, ty, Vec::new(), scope, shown);
                }
                "component" | "func" | "on" if blocks.is_empty() => {
                    let mut open = at + 2;
                    while matches!(self.tokens.get(open).map(|t| &t.kind), Some(TokenKind::Symbol("<" | ">" | ",")))
                        || after == Some("<") && self.tokens.get(open).and_then(ident).is_some()
                    {
                        open += 1;
                    }
                    let given = self.tokens.get(open).and_then(symbol) == Some("(");
                    let (members, close) =
                        if given { parameters(&self.tokens, open) } else { (Vec::new(), open.saturating_sub(1)) };
                    let mut body = close + 1;
                    let mut ty = String::new();
                    if self.tokens.get(body).and_then(symbol) == Some("->") {
                        (ty, body) = type_text(&self.tokens, body + 1);
                    }
                    let end = if self.tokens.get(body).and_then(symbol) == Some("{") {
                        self.tokens[closing(&self.tokens, body)].end
                    } else {
                        self.end_of_expression(body + 1)
                    };
                    let what = match word.as_str() {
                        "component" => What::Component,
                        "func" => What::Function,
                        _ => What::Handler,
                    };
                    if given {
                        self.parameter_names(&members, open, close, (token_start(&self.tokens[open]), end));
                    }
                    self.push(at + 1, what, ty, members, EVERYWHERE, shown);
                }
                "type" | "enum" if blocks.is_empty() && after == Some("{") => {
                    let (members, _) = parameters(&self.tokens, at + 2);
                    let what = if word == "type" { What::Record } else { What::Enum };
                    self.push(at + 1, what, String::new(), members, EVERYWHERE, shown);
                }
                "import" if blocks.is_empty() => {
                    let from = self.tokens.get(at + 2).and_then(ident) == Some("from");
                    if from {
                        let path = self.tokens.get(at + 3).map(|t| t.kind.clone());
                        if let Some(TokenKind::String(path)) = path {
                            self.push(at + 1, What::Module, path, Vec::new(), EVERYWHERE, false);
                        }
                    } else {
                        self.push(at + 1, What::Library, String::new(), Vec::new(), EVERYWHERE, false);
                    }
                }
                "for" => self.loop_names(at),
                _ => {}
            }
        }
    }

    fn module(&mut self, at: usize, name: String) {
        let TokenKind::String(path) = &self.tokens[at].kind else { return };
        let (ty, start, end) = (path.clone(), self.tokens[at].loc.offset, self.tokens[at].end);
        let scope = (0, 0);
        self.names.push(Name { name, what: What::Module, ty, members: Vec::new(), start, end, scope, exported: false });
    }

    fn loop_names(&mut self, at: usize) {
        let Some(within) = (at..self.tokens.len().min(at + 8)).find(|i| ident(&self.tokens[*i]) == Some("in")) else {
            return;
        };
        let mut open = within + 1;
        while open < self.tokens.len() && symbol(&self.tokens[open]) != Some("{") {
            open = if opens(&self.tokens[open]) { closing(&self.tokens, open) + 1 } else { open + 1 };
        }
        if open >= self.tokens.len() {
            return;
        }
        let start = token_start(&self.tokens[within]);
        let end = self.tokens[closing(&self.tokens, open)].end;
        let list = self.type_at(within + 1);
        let element = list.trim_end_matches('?').strip_prefix('[').and_then(|t| t.strip_suffix(']'));
        let mut ty = element.filter(|t| !t.contains(':')).unwrap_or_default().to_owned();
        for i in at + 1..within {
            if ident(&self.tokens[i]).is_some() {
                self.push(i, What::Local, std::mem::take(&mut ty), Vec::new(), (start, end), false);
            }
        }
    }

    fn literal_type(&self, at: usize) -> String {
        let ty = match self.tokens.get(at).map(|t| &t.kind) {
            Some(TokenKind::Number(..)) => "number",
            Some(TokenKind::String(_)) => "string",
            Some(TokenKind::Ident(word)) if word == "true" || word == "false" => "bool",
            _ => "",
        };
        ty.to_owned()
    }

    fn end_of_expression(&self, at: usize) -> u64 {
        let mut i = at;
        while let Some(token) = self.tokens.get(i) {
            if opens(token) {
                i = closing(&self.tokens, i) + 1;
                continue;
            }
            let ended = closes(token) || symbol(token) == Some(",") || token.kind == TokenKind::Eof;
            if ended || i > at && token.loc.column == 1 {
                return token.loc.offset;
            }
            i += 1;
        }
        self.tokens.last().map_or(0, |t| t.end)
    }

    pub fn find(&self, name: &str, offset: u64) -> Option<&Name> {
        self.names
            .iter()
            .filter(|n| n.name == name && n.scope.0 <= offset && offset <= n.scope.1)
            .max_by_key(|n| (n.scope.0, n.start))
    }

    pub fn within(&self, offset: u64) -> impl Iterator<Item = &Name> {
        self.names.iter().filter(move |n| n.scope.0 <= offset && offset <= n.scope.1)
    }

    pub fn members(&self, ty: &str) -> Option<&Name> {
        let ty = ty.trim_end_matches('?');
        self.names.iter().find(|n| n.name == ty && matches!(n.what, What::Record | What::Enum))
    }

    fn type_at(&self, at: usize) -> String {
        let mut end = at;
        while symbol(&self.tokens[(end + 1).min(self.tokens.len() - 1)]).is_some_and(|s| s == "." || s == "?.") {
            end += 2;
        }
        self.type_of(end)
    }

    pub fn type_of(&self, at: usize) -> String {
        let Some(token) = self.tokens.get(at) else { return String::new() };
        if symbol(token) == Some("]") {
            let mut depth = 0;
            for i in (0..=at).rev() {
                depth +=
                    i32::from(symbol(&self.tokens[i]) == Some("]")) - i32::from(symbol(&self.tokens[i]) == Some("["));
                if depth == 0 {
                    let list = if i == 0 { String::new() } else { self.type_of(i - 1) };
                    let list = list.trim_end_matches('?');
                    return list.strip_prefix('[').and_then(|t| t.strip_suffix(']')).unwrap_or_default().to_owned();
                }
            }
        }
        let Some(name) = ident(token) else { return String::new() };
        if at >= 2 && matches!(symbol(&self.tokens[at - 1]), Some("." | "?.")) {
            let owner = self.type_of(at - 2);
            let field = self.members(&owner).and_then(|n| n.members.iter().find(|m| m.name == name));
            return field.map(|m| m.ty.clone()).unwrap_or_default();
        }
        self.find(name, token.loc.offset).map(|n| n.ty.clone()).unwrap_or_default()
    }
}

fn token_start(token: &Token) -> u64 {
    token.loc.offset
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "\
import format
import geo from \"./geo.loom\"
type Chat { id: string, title: string, last: Message? }
type Message { text: string }
enum Kind { none, some(int) }
state chats: [Chat] = []
state chosen = \"\"
func first<T>(list: [T], n) -> T? = n
export component Row(chat: Chat, isOn = false) {
    Text(\"a \\(chat.last.text) b\")
}
on open(id) { chosen = id }
for chat, i in chats key chat.id {
    Row(chat: chat).onTap { let x = 1
        emit(\"open\", x) }
}
let last = map(chats, c => c)
";

    #[test]
    fn declarations_are_read() {
        let names = Names::read(PAGE);
        let signatures: Vec<String> = names.names.iter().map(Name::signature).collect();
        for expected in [
            "import format",
            "import geo from \"./geo.loom\"",
            "type Chat { id: string, title: string, last: Message? }",
            "enum Kind { none, some: int }",
            "state chats: [Chat]",
            "state chosen: string",
            "func first(list: [T], n) -> T?",
            "component Row(chat: Chat, isOn)",
            "on open(id)",
            "let chat: Chat",
            "let i",
            "let x: number",
            "let c",
        ] {
            assert!(signatures.iter().any(|s| s == expected), "{expected} isn't in {signatures:#?}");
        }
        let at = |text: &str| PAGE.find(text).unwrap() as u64;
        assert_eq!(names.find("chat", at("last.text")).unwrap().start, at("chat: Chat, isOn"));
        assert_eq!(names.find("chat", at(".id {")).unwrap().start, at("chat, i in"));
        assert!(names.find("x", at("chosen = id")).is_none() && names.find("id", at("= id }")).is_some());
        assert!(names.names.iter().any(|n| n.exported && n.name == "Row"));
    }

    #[test]
    fn types_follow_fields() {
        let names = Names::read(PAGE);
        let text = names.tokens.iter().position(|t| ident(t) == Some("text") && t.loc.line == 10).unwrap();
        assert_eq!(names.type_of(text), "string");
        assert_eq!(names.type_of(text - 2), "Message?");
    }

    #[test]
    fn half_written_pages_are_read() {
        for end in (0..PAGE.len()).filter(|i| PAGE.is_char_boundary(*i)) {
            let names = Names::read(&PAGE[..end]);
            for at in 0..names.tokens.len() {
                names.type_of(at);
            }
        }
    }
}
