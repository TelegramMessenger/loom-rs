use std::collections::BTreeSet;

use loom_compiler::CompileError;
use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::Name;
use loom_page::{BinaryOp, Builtin, EachOp, TimerKind, UnaryOp};

use super::tokens::{self, Kind, Token, tokens};
use super::tree::*;

type Result<T> = std::result::Result<T, CompileError>;

const OPERATORS: [(&str, BinaryOp, u8); 14] = [
    ("??", BinaryOp::Coalesce, 1),
    ("||", BinaryOp::Or, 2),
    ("&&", BinaryOp::And, 3),
    ("==", BinaryOp::Eq, 4),
    ("!=", BinaryOp::Ne, 4),
    ("<", BinaryOp::Lt, 5),
    ("<=", BinaryOp::Le, 5),
    (">", BinaryOp::Gt, 5),
    (">=", BinaryOp::Ge, 5),
    ("+", BinaryOp::Add, 6),
    ("-", BinaryOp::Sub, 6),
    ("*", BinaryOp::Mul, 7),
    ("/", BinaryOp::Div, 7),
    ("%", BinaryOp::Mod, 7),
];

#[derive(Clone, Default)]
struct Known {
    libraries: BTreeSet<String>,
    files: BTreeSet<String>,
    enums: BTreeSet<String>,
}

struct Reader {
    tokens: Vec<Token>,
    at: usize,
    known: Known,
}

pub fn is_built_in(name: &str) -> bool {
    Builtin::named(name).is_some() || EachOp::named(name).is_some()
}

pub fn read(source: &str, file: u32) -> Result<File> {
    loom_compiler::parse(source)?;
    let (tokens, comments) = tokens(source, file)?;
    let mut reader = Reader { tokens, at: 0, known: Known::default() };
    let mut items = Vec::new();
    while !reader.is_end() {
        items.push(reader.item()?);
    }
    Ok(File { items, comments })
}

impl Reader {
    fn token(&self) -> &Token {
        &self.tokens[self.at]
    }

    fn place(&self) -> Place {
        self.token().place
    }

    fn before(&self) -> Place {
        self.tokens[self.at.saturating_sub(1)].place
    }

    fn since(&self, start: Place) -> Place {
        start.to(self.before())
    }

    fn is_end(&self) -> bool {
        matches!(self.token().kind, Kind::End)
    }

    fn next(&mut self) {
        if self.at + 1 < self.tokens.len() {
            self.at += 1;
        }
    }

    fn word_at(&self, offset: usize) -> Option<&str> {
        match self.tokens.get(self.at + offset).map(|token| &token.kind) {
            Some(Kind::Word(word)) => Some(word),
            _ => None,
        }
    }

    fn is_word(&self, word: &str) -> bool {
        self.word_at(0) == Some(word)
    }

    fn is_at(&self, symbol: &str, offset: usize) -> bool {
        let token = self.tokens.get(self.at + offset);
        matches!(token, Some(Token { kind: Kind::Symbol(found), .. }) if *found == symbol)
    }

    fn is(&self, symbol: &str) -> bool {
        self.is_at(symbol, 0)
    }

    fn eat(&mut self, symbol: &str) -> bool {
        let found = self.is(symbol);
        if found {
            self.next();
        }
        found
    }

    fn wrong<T>(&self, message: &str) -> Result<T> {
        Err(CompileError::new(message, self.token().line, 1))
    }

    fn expect(&mut self, symbol: &str) -> Result<()> {
        if self.eat(symbol) { Ok(()) } else { self.wrong(&format!("expected '{symbol}'")) }
    }

    fn name(&mut self) -> Result<Name> {
        let Some(word) = self.word_at(0) else { return self.wrong("expected a name") };
        let name = Name { text: word.to_owned(), place: self.place() };
        self.next();
        Ok(name)
    }

    fn quoted(&mut self) -> Result<Name> {
        let text = match &self.token().kind {
            Kind::Text(pieces) => match pieces.as_slice() {
                [] => String::new(),
                [tokens::Piece::Text(text)] => text.clone(),
                _ => return self.wrong("expected a plain text"),
            },
            Kind::Raw(text) => text.clone(),
            _ => return self.wrong("expected a text"),
        };
        let name = Name { text, place: self.place() };
        self.next();
        Ok(name)
    }

    fn label(&mut self) -> Result<Option<Name>> {
        if self.word_at(0).is_none() || !self.is_at(":", 1) {
            return Ok(None);
        }
        let name = self.name()?;
        self.next();
        Ok(Some(name))
    }

    fn list<T>(&mut self, close: &str, mut item: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let mut all = Vec::new();
        while !self.eat(close) {
            if self.is_end() {
                return self.wrong(&format!("expected '{close}'"));
            }
            all.push(item(self)?);
            self.eat(",");
        }
        Ok(all)
    }

    fn item(&mut self) -> Result<Item> {
        let start = self.place();
        let exported = ["type", "enum", "func", "async", "component", "let"];
        if self.is_word("export") && self.word_at(1).is_some_and(|word| exported.contains(&word)) {
            self.next();
        }
        let has_name = self.word_at(1).is_some();
        let is_exclusive = self.is_word("exclusive") && self.word_at(1) == Some("on");
        let on = usize::from(is_exclusive);
        if self.word_at(on) == Some("on")
            && self.word_at(on + 1).is_some()
            && (self.is_at("(", on + 2) || self.is_at("{", on + 2))
        {
            self.at += on + 1;
            let name = self.name()?;
            let names = if self.eat("(") { self.list(")", Self::name)? } else { Vec::new() };
            let body = self.actions()?;
            return Ok(Item::Handler(Handler { name, names, body, is_exclusive, place: self.since(start) }));
        }
        if self.is_word("meta") && has_name && self.is_at("=", 2) {
            self.next();
            let name = self.name()?;
            self.next();
            let value = self.expr()?;
            return Ok(Item::Meta { name, value, place: self.since(start) });
        }
        if (self.is_word("type") || self.is_word("enum")) && has_name {
            return self.declared_type(start);
        }
        let waits = self.is_word("async") && self.word_at(1) == Some("func") && self.is_at("(", 3);
        if waits || self.is_word("func") && has_name && (self.is_at("(", 2) || self.is_at("<", 2)) {
            self.at += usize::from(waits) + 1;
            return self.function(start, waits);
        }
        if self.word_at(0).is_some_and(|word| ["voxels", "pixels", "tilemap", "spritesheet"].contains(&word))
            && has_name
            && self.is_at("(", 2)
        {
            let kind = self.name()?;
            let name = self.name()?;
            let arguments = self.arguments()?;
            return Ok(Item::Asset { kind, name, arguments, place: self.since(start) });
        }
        if self.is_word("import") {
            return self.import(start);
        }
        if self.is_word("title") && !self.is_at("(", 1) {
            self.next();
            let text = self.quoted()?;
            return Ok(Item::Title { text, place: self.since(start) });
        }
        if self.is_word("state") || self.is_word("let") || self.is_word("var") {
            return self.state(start);
        }
        if self.is_word("shader") && has_name {
            self.next();
            let name = self.name()?;
            let source = self.quoted()?;
            return Ok(Item::Shader { name, source, place: self.since(start) });
        }
        if self.is_word("component") {
            self.next();
            let name = self.name()?;
            let parameters = if self.eat("(") { self.list(")", Self::parameter)? } else { Vec::new() };
            let views = self.views()?;
            return Ok(Item::Component(Component { name, parameters, views, place: self.since(start) }));
        }
        Ok(Item::View(self.view()?))
    }

    fn import(&mut self, start: Place) -> Result<Item> {
        self.next();
        let mut alias = None;
        if self.word_at(0).is_some() {
            let name = self.name()?;
            if !self.is_word("from") {
                self.known.libraries.insert(name.text.clone());
                return Ok(Item::Library(Name { place: self.since(start), ..name }));
            }
            self.next();
            self.known.files.insert(name.text.clone());
            alias = Some(name);
        }
        let path = self.quoted()?;
        Ok(Item::Import { path, alias, place: self.since(start) })
    }

    fn state(&mut self, start: Place) -> Result<Item> {
        let word = self.binding_word();
        let name = self.name()?;
        let ty = if self.eat(":") { Some(self.type_name()?) } else { None };
        self.expect("=")?;
        let first = self.expr()?;
        let mut source = None;
        if self.is_word("from") {
            self.next();
            source = Some(self.qualified_call()?);
        }
        Ok(Item::State(State { word, name, ty, first, source, place: self.since(start) }))
    }

    fn binding_word(&mut self) -> Word {
        let word = match self.word_at(0) {
            Some("let") => Word::Let,
            Some("var") => Word::Var,
            _ => Word::State,
        };
        self.next();
        word
    }

    fn parameter(&mut self) -> Result<Parameter> {
        let start = self.place();
        let name = self.name()?;
        let ty = if self.eat(":") { Some(self.type_name()?) } else { None };
        let default = if self.eat("=") { Some(self.expr()?) } else { None };
        Ok(Parameter { name, ty, default, place: self.since(start) })
    }

    fn declared_type(&mut self, start: Place) -> Result<Item> {
        let is_enum = self.is_word("enum");
        self.next();
        let name = self.name()?;
        self.expect("{")?;
        let shape = if is_enum {
            self.known.enums.insert(name.text.clone());
            Shape::Enum(self.list("}", |reader| {
                let name = reader.name()?;
                let mut holds = None;
                if reader.eat("(") {
                    holds = Some(reader.type_name()?);
                    reader.expect(")")?;
                }
                Ok((name, holds))
            })?)
        } else {
            Shape::Record(self.list("}", |reader| {
                let name = reader.name()?;
                reader.expect(":")?;
                Ok((name, reader.type_name()?))
            })?)
        };
        Ok(Item::Type(Type { name, shape, place: self.since(start) }))
    }

    fn type_name(&mut self) -> Result<TypeName> {
        let start = self.place();
        let kind = if self.eat("[") {
            let first = Box::new(self.type_name()?);
            let kind = if self.eat(":") {
                TypeKind::Dictionary(first, Box::new(self.type_name()?))
            } else {
                TypeKind::List(first)
            };
            self.expect("]")?;
            kind
        } else {
            let name = self.name()?;
            if self.known.files.contains(&name.text) && self.is(".") {
                self.next();
                TypeKind::Named { file: Some(name), name: self.name()? }
            } else {
                TypeKind::Named { file: None, name }
            }
        };
        let ty = TypeName { kind, place: self.since(start) };
        if !self.eat("?") {
            return Ok(ty);
        }
        Ok(TypeName { kind: TypeKind::Optional(Box::new(ty)), place: self.since(start) })
    }

    fn function(&mut self, start: Place, waits: bool) -> Result<Item> {
        let name = self.name()?;
        let generics = if self.eat("<") { self.list(">", Self::name)? } else { Vec::new() };
        self.expect("(")?;
        let parameters = self.list(")", Self::parameter)?;
        let result = if self.eat("->") { Some(self.type_name()?) } else { None };
        let body = if waits {
            Body::Actions(self.actions()?)
        } else if self.is("{") {
            self.function_block()?
        } else {
            self.expect("=")?;
            Body::Value(self.expr()?)
        };
        Ok(Item::Function(Function { name, generics, parameters, result, waits, body, place: self.since(start) }))
    }

    fn function_block(&mut self) -> Result<Body> {
        let from = self.at;
        if let Ok(body) = self.pure_block() {
            return Ok(body);
        }
        self.at = from;
        if let Ok(body) = self.actions() {
            let is_value = matches!(body.as_slice(), [Statement::Call(Expr { kind: ExprKind::Call { path, .. }, .. })]
                if matches!(path.as_slice(), [name] if is_built_in(&name.text)));
            if !is_value {
                return Ok(Body::Actions(body));
            }
        }
        self.at = from;
        self.next();
        let value = self.expr()?;
        self.expect("}")?;
        Ok(Body::Value(value))
    }

    fn pure_block(&mut self) -> Result<Body> {
        self.expect("{")?;
        let mut lets = Vec::new();
        while self.is_word("let") && self.word_at(1).is_some() && (self.is_at("=", 2) || self.is_at(":", 2)) {
            lets.push(self.local()?);
        }
        let has_return = self.is_word("return");
        if has_return {
            self.next();
        } else if lets.is_empty() {
            return self.wrong("not a pure block");
        }
        let value = self.expr()?;
        self.expect("}")?;
        Ok(Body::Block { lets, value })
    }

    fn local(&mut self) -> Result<Local> {
        let start = self.place();
        let word = self.binding_word();
        let name = self.name()?;
        let ty = if self.eat(":") { Some(self.type_name()?) } else { None };
        self.expect("=")?;
        let value = self.expr()?;
        Ok(Local { word, name, ty, value, place: self.since(start) })
    }

    fn views(&mut self) -> Result<Vec<View>> {
        self.expect("{")?;
        self.many(Self::view)
    }

    fn many<T>(&mut self, mut one: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let mut all = Vec::new();
        while !self.eat("}") {
            if self.is_end() {
                return self.wrong("expected '}'");
            }
            all.push(one(self)?);
        }
        Ok(all)
    }

    fn view(&mut self) -> Result<View> {
        let start = self.place();
        if self.is_word("if") {
            return Ok(View::If(self.branches(Self::views, Self::view)?));
        }
        if self.is_word("for") || self.is_word("ForEach") {
            return self.for_view(start);
        }
        if self.is_word("slot") && self.word_at(1).is_some() {
            self.next();
            let name = self.name()?;
            let arguments = if self.eat("(") { self.list(")", Self::expr)? } else { Vec::new() };
            let views = if self.is("{") { Some(self.views()?) } else { None };
            return Ok(View::Slot(Slot { name, arguments, views, place: self.since(start) }));
        }
        if self.is_word("content") && !self.is_at("(", 1) {
            self.next();
            return Ok(View::Content(start));
        }
        if self.is_local() {
            return Ok(View::Let(self.local()?));
        }
        let mut name = self.name()?;
        let mut file = None;
        if self.known.files.contains(&name.text) && self.is(".") && self.word_at(1).is_some() {
            self.next();
            file = Some(std::mem::replace(&mut name, self.name()?));
        }
        let arguments = if self.is("(") { self.arguments()? } else { Vec::new() };
        let (mut views, mut action) = (None, None);
        if self.is("{") {
            if file.is_none() && name.text == "Button" && arguments.iter().any(|argument| argument.label.is_none()) {
                action = Some(self.actions()?);
            } else {
                views = Some(self.views()?);
            }
        }
        let modifiers = self.modifiers()?;
        Ok(View::Call(ViewCall { file, name, arguments, views, action, modifiers, place: self.since(start) }))
    }

    fn is_local(&self) -> bool {
        (self.is_word("let") || self.is_word("var"))
            && self.word_at(1).is_some()
            && (self.is_at("=", 2) || self.is_at(":", 2))
    }

    fn branches<T>(
        &mut self,
        block: fn(&mut Self) -> Result<Vec<T>>,
        one: fn(&mut Self) -> Result<T>,
    ) -> Result<If<T>> {
        let start = self.place();
        self.next();
        let condition = self.expr()?;
        let then = block(self)?;
        let mut otherwise = None;
        if self.is_word("else") {
            let start = self.place();
            self.next();
            let body = if self.is_word("if") { vec![one(self)?] } else { block(self)? };
            otherwise = Some(Else { body, place: self.since(start) });
        }
        Ok(If { condition, then, otherwise, place: self.since(start) })
    }

    fn for_view(&mut self, start: Place) -> Result<View> {
        self.next();
        let (item, index, list) = self.for_head()?;
        let mut key = None;
        if self.is_word("key") || self.is_word("id") {
            self.next();
            key = Some(self.expr()?);
        }
        let views = self.views()?;
        let modifiers = self.modifiers()?;
        Ok(View::For(For { item, index, list, key, views, modifiers, place: self.since(start) }))
    }

    fn for_head(&mut self) -> Result<(Name, Option<Name>, Expr)> {
        let item = self.name()?;
        let index = if self.eat(",") { Some(self.name()?) } else { None };
        if !self.is_word("in") {
            return self.wrong("expected 'in'");
        }
        self.next();
        Ok((item, index, self.expr()?))
    }

    fn modifiers(&mut self) -> Result<Vec<Modifier>> {
        let mut all = Vec::new();
        while self.is(".") && self.word_at(1).is_some() {
            let start = self.place();
            self.next();
            let name = self.name()?;
            let mut arguments = if self.is("(") { self.arguments()? } else { Vec::new() };
            let mut views = None;
            if self.is("{") {
                if name.text == "mask" && arguments.is_empty() {
                    views = Some(self.views()?);
                } else {
                    let start = self.place();
                    let actions = self.actions()?;
                    arguments.push(Argument { label: None, value: Value::Actions(actions, self.since(start)) });
                }
            }
            all.push(Modifier { name, arguments, views, place: self.since(start) });
        }
        Ok(all)
    }

    fn arguments(&mut self) -> Result<Vec<Argument>> {
        self.expect("(")?;
        self.list(")", |reader| {
            let label = reader.label()?;
            let start = reader.place();
            let value = if reader.is("{") && !reader.is_at("...", 1) {
                let actions = reader.actions()?;
                Value::Actions(actions, reader.since(start))
            } else {
                Value::Expr(reader.expr()?)
            };
            Ok(Argument { label, value })
        })
    }

    fn values(&mut self) -> Result<Vec<Argument>> {
        self.expect("(")?;
        self.list(")", |reader| {
            let label = reader.label()?;
            Ok(Argument { label, value: Value::Expr(reader.expr()?) })
        })
    }

    fn actions(&mut self) -> Result<Vec<Statement>> {
        self.expect("{")?;
        self.many(Self::statement)
    }

    fn timer_kind(&self) -> Option<TimerKind> {
        let kind = match self.word_at(0)? {
            "after" => TimerKind::After,
            "every" => TimerKind::Every,
            "debounce" => TimerKind::Debounce,
            "throttle" => TimerKind::Throttle,
            _ => return None,
        };
        let mut depth = 0;
        for i in self.at + 1..self.tokens.len() {
            match self.tokens[i].kind {
                Kind::Symbol("(") => depth += 1,
                Kind::Symbol(")") => depth -= 1,
                _ if depth == 0 => return None,
                _ => continue,
            }
            if depth == 0 {
                return matches!(self.tokens.get(i + 1)?.kind, Kind::Symbol("{")).then_some(kind);
            }
        }
        None
    }

    fn timer(&mut self, kind: TimerKind) -> Result<Timer> {
        let start = self.place();
        self.next();
        self.expect("(")?;
        let mut key = None;
        if matches!(kind, TimerKind::Debounce | TimerKind::Throttle) {
            key = Some(self.expr()?);
            self.expect(",")?;
        }
        let seconds = self.expr()?;
        self.expect(")")?;
        let body = self.actions()?;
        Ok(Timer { kind, key, seconds, body, place: self.since(start) })
    }

    fn statement(&mut self) -> Result<Statement> {
        let start = self.place();
        if let Some(kind) = self.timer_kind() {
            let timer = self.timer(kind)?;
            return Ok(Statement::Timer { into: Into::Nothing, timer, place: self.since(start) });
        }
        if self.is_local() {
            return self.local_statement(start);
        }
        match self.word_at(0) {
            Some("await") => return Ok(Statement::Call(self.expr()?)),
            Some("if") => return Ok(Statement::If(self.branches(Self::actions, Self::statement)?)),
            Some("try") => {
                self.next();
                let body = self.actions()?;
                let catch_start = self.place();
                if !self.is_word("catch") {
                    return self.wrong("expected 'catch' after try block");
                }
                self.next();
                let error = if self.word_at(0).is_some() { Some(self.name()?) } else { None };
                let catch = self.actions()?;
                let (catch_place, place) = (self.since(catch_start), self.since(start));
                return Ok(Statement::Try { body, error, catch, catch_place, place });
            }
            Some("for") => {
                self.next();
                let (item, index, list) = self.for_head()?;
                let body = self.actions()?;
                return Ok(Statement::For { item, index, list, body, place: self.since(start) });
            }
            Some("return") => {
                let line = self.token().line;
                self.next();
                let has_value = !self.is("}") && !self.is_end() && self.token().line == line;
                let value = if has_value { Some(self.expr()?) } else { None };
                return Ok(Statement::Return { value, place: self.since(start) });
            }
            Some("emit" | "send") => {
                self.next();
                self.expect("(")?;
                let name = self.quoted()?;
                self.eat(",");
                let arguments = self.list(")", Self::expr)?;
                return Ok(Statement::Emit { name, arguments, place: self.since(start) });
            }
            Some("withAnimation" | "animate") => {
                self.next();
                let mut seconds = None;
                if self.eat("(") {
                    if let Kind::Number(value, _) = self.token().kind {
                        seconds = Some(value);
                        self.next();
                    }
                    self.expect(")")?;
                }
                let body = self.actions()?;
                return Ok(Statement::Animate { seconds, body, place: self.since(start) });
            }
            _ => {}
        }
        if self.is_qualified_call(true) {
            return Ok(Statement::Call(self.qualified_call()?));
        }
        self.change(start)
    }

    fn local_statement(&mut self, start: Place) -> Result<Statement> {
        let from = self.at;
        let word = self.binding_word();
        let name = self.name()?;
        if self.eat(":") {
            self.type_name()?;
        }
        self.expect("=")?;
        if let Some(kind) = self.timer_kind() {
            let timer = self.timer(kind)?;
            return Ok(Statement::Timer { into: Into::Local(word, name), timer, place: self.since(start) });
        }
        self.at = from;
        Ok(Statement::Local(self.local()?))
    }

    fn change(&mut self, start: Place) -> Result<Statement> {
        let name = self.name()?;
        if self.is("(") {
            let arguments = self.values()?;
            let place = self.since(start);
            return Ok(Statement::Call(Expr { kind: ExprKind::Call { path: vec![name], arguments }, place }));
        }
        let mut index = None;
        if self.eat("[") {
            index = Some(self.expr()?);
            self.expect("]")?;
        }
        let mut field = None;
        if self.is(".") && self.word_at(1).is_some() && !self.is_at("(", 2) {
            self.next();
            field = Some(self.name()?);
        }
        let target = Target { name, index, field, place: self.since(start) };
        let change = if self.eat(".") {
            let method = self.name()?;
            self.expect("(")?;
            let change = match method.text.as_str() {
                "cancel" => {
                    self.expect(")")?;
                    return Ok(Statement::Cancel { name: target.name, place: self.since(start) });
                }
                "toggle" => Change::Toggle,
                "append" => Change::Append(self.expr()?),
                "remove" => {
                    if self.is_word("at") && self.is_at(":", 1) {
                        self.at += 2;
                    }
                    Change::Remove(self.expr()?)
                }
                "move" => {
                    self.label()?;
                    let from = self.expr()?;
                    self.eat(",");
                    self.label()?;
                    Change::Move(from, self.expr()?)
                }
                _ => return self.wrong("unknown mutation"),
            };
            self.expect(")")?;
            change
        } else if self.eat("=") {
            if let (Some(kind), None, None) = (self.timer_kind(), &target.index, &target.field) {
                let timer = self.timer(kind)?;
                return Ok(Statement::Timer { into: Into::State(target.name), timer, place: self.since(start) });
            }
            Change::Set(self.expr()?)
        } else {
            let op = match self.token().kind {
                Kind::Symbol("+=") => BinaryOp::Add,
                Kind::Symbol("-=") => BinaryOp::Sub,
                Kind::Symbol("*=") => BinaryOp::Mul,
                _ => return self.wrong("expected an assignment"),
            };
            self.next();
            Change::By(op, self.expr()?)
        };
        Ok(Statement::Change { target, change, place: self.since(start) })
    }

    fn is_qualified_call(&self, only_libraries: bool) -> bool {
        let Some(first) = self.word_at(0) else { return false };
        if only_libraries && !self.known.libraries.contains(first) {
            return false;
        }
        let mut at = 0;
        while self.is_at(".", at + 1) && self.word_at(at + 2).is_some() {
            at += 2;
            if self.is_at("(", at + 1) {
                return at == 2 || self.known.libraries.contains(first) || self.known.files.contains(first);
            }
        }
        false
    }

    fn is_method_call(&self) -> bool {
        let Some(first) = self.word_at(0) else { return false };
        let known = &self.known;
        !known.libraries.contains(first)
            && !known.files.contains(first)
            && !known.enums.contains(first)
            && self.word_at(2).is_some_and(is_built_in)
    }

    fn qualified_call(&mut self) -> Result<Expr> {
        let start = self.place();
        let mut path = vec![self.name()?];
        while self.eat(".") {
            path.push(self.name()?);
        }
        let arguments = self.values()?;
        Ok(Expr { kind: ExprKind::Call { path, arguments }, place: self.since(start) })
    }

    fn expr(&mut self) -> Result<Expr> {
        let condition = self.binary(0)?;
        if !self.eat("?") {
            return Ok(condition);
        }
        let then = self.expr()?;
        self.expect(":")?;
        let otherwise = self.expr()?;
        let place = condition.place.to(otherwise.place);
        let kind = ExprKind::Choose(Box::new(condition), Box::new(then), Box::new(otherwise));
        Ok(Expr { kind, place })
    }

    fn binary(&mut self, least: u8) -> Result<Expr> {
        let mut left = self.unary()?;
        loop {
            let Kind::Symbol(symbol) = self.token().kind else { return Ok(left) };
            let found = OPERATORS.iter().find(|(text, _, order)| *text == symbol && *order > least);
            let Some((_, op, order)) = found else { return Ok(left) };
            self.next();
            let right = self.binary(*order)?;
            let place = left.place.to(right.place);
            left = Expr { kind: ExprKind::Binary(*op, Box::new(left), Box::new(right)), place };
        }
    }

    fn unary(&mut self) -> Result<Expr> {
        let start = self.place();
        let op = if self.is("!") {
            UnaryOp::Not
        } else if self.is("-") {
            UnaryOp::Neg
        } else if self.is_word("await") {
            return self.waiting(start);
        } else {
            let base = self.primary()?;
            return self.postfix(base);
        };
        self.next();
        let of = self.unary()?;
        Ok(Expr { place: start.to(of.place), kind: ExprKind::Unary(op, Box::new(of)) })
    }

    fn waiting(&mut self, start: Place) -> Result<Expr> {
        self.next();
        let mut timeout = None;
        if self.eat("(") {
            self.label()?;
            timeout = Some(Box::new(self.expr()?));
            self.expect(")")?;
        }
        let call = Box::new(self.qualified_call()?);
        let waiting = Expr { kind: ExprKind::Await { timeout, call }, place: self.since(start) };
        self.postfix(waiting)
    }

    fn postfix(&mut self, base: Expr) -> Result<Expr> {
        let mut of = base;
        loop {
            let start = of.place;
            let kind = if self.is(".") && self.word_at(1).is_some() {
                self.next();
                let name = self.name()?;
                if self.is("(") && is_built_in(&name.text) {
                    ExprKind::Method { of: Box::new(of), name, arguments: self.values()? }
                } else {
                    ExprKind::Field { of: Box::new(of), name, optional: false }
                }
            } else if self.eat("?.") {
                ExprKind::Field { of: Box::new(of), name: self.name()?, optional: true }
            } else if self.eat("[") {
                let at = self.expr()?;
                self.expect("]")?;
                ExprKind::Index(Box::new(of), Box::new(at))
            } else {
                return Ok(of);
            };
            of = Expr { kind, place: self.since(start) };
        }
    }

    fn primary(&mut self) -> Result<Expr> {
        let start = self.place();
        let kind = match self.token().kind.clone() {
            Kind::Number(value, is_int) => ExprKind::Number(value, is_int && value < 9e15),
            Kind::Pixels(value) => ExprKind::Pixels(value),
            Kind::Percent(text) => ExprKind::Percent(text),
            Kind::Raw(text) => ExprKind::Raw(text),
            Kind::Text(pieces) => self.text(pieces)?,
            Kind::Word(_) => return self.word_expr(),
            Kind::Symbol("$") => {
                self.next();
                let name = self.name()?;
                return Ok(Expr { kind: ExprKind::Binding(name), place: self.since(start) });
            }
            Kind::Symbol(".") => {
                self.next();
                let name = self.name()?;
                let holds = if self.is("(") { Some(self.values()?) } else { None };
                return Ok(Expr { kind: ExprKind::Case(name, holds), place: self.since(start) });
            }
            Kind::Symbol("(") if self.is_lambda() => {
                self.next();
                let names = self.list(")", Self::name)?;
                self.expect("=>")?;
                let body = Box::new(self.expr()?);
                return Ok(Expr { kind: ExprKind::Lambda(names, body), place: self.since(start) });
            }
            Kind::Symbol("(") => {
                self.next();
                let inner = self.expr()?;
                self.expect(")")?;
                return Ok(Expr { place: self.since(start), ..inner });
            }
            Kind::Symbol("{") => {
                self.next();
                let entries = self.list("}", Self::entry)?;
                return self.record(entries, start);
            }
            Kind::Symbol("[") => return self.brackets(start),
            _ => return self.wrong("expected an expression"),
        };
        if !matches!(self.token().kind, Kind::End) {
            self.next();
        }
        Ok(Expr { kind, place: start })
    }

    fn text(&mut self, pieces: Vec<tokens::Piece>) -> Result<ExprKind> {
        let is_plain = pieces.iter().all(|piece| matches!(piece, tokens::Piece::Text(_)));
        let mut out = Vec::new();
        for piece in pieces {
            out.push(match piece {
                tokens::Piece::Text(text) if is_plain => return Ok(ExprKind::Text(text)),
                tokens::Piece::Text(text) => Piece::Text(text),
                tokens::Piece::Code(tokens) => {
                    let mut reader = Reader { tokens, at: 0, known: self.known.clone() };
                    Piece::Value(reader.expr()?)
                }
            });
        }
        Ok(if is_plain { ExprKind::Text(String::new()) } else { ExprKind::Joined(out) })
    }

    fn word_expr(&mut self) -> Result<Expr> {
        let start = self.place();
        if self.is_at("=>", 1) {
            let names = vec![self.name()?];
            self.next();
            let body = Box::new(self.expr()?);
            return Ok(Expr { kind: ExprKind::Lambda(names, body), place: self.since(start) });
        }
        if self.is_qualified_call(false) && !self.is_method_call() {
            return self.qualified_call();
        }
        let name = self.name()?;
        let kind = match name.text.as_str() {
            "true" => ExprKind::Bool(true),
            "false" => ExprKind::Bool(false),
            "nil" | "null" => ExprKind::Nil,
            "infinity" => ExprKind::Infinity,
            _ if self.is("(") => ExprKind::Call { path: vec![name], arguments: self.values()? },
            _ => ExprKind::Name(name.text),
        };
        Ok(Expr { kind, place: self.since(start) })
    }

    fn is_lambda(&self) -> bool {
        let mut at = 1;
        while self.word_at(at).is_some() {
            at += 1;
            if self.is_at(",", at) {
                at += 1;
            }
        }
        self.is_at(")", at) && self.is_at("=>", at + 1)
    }

    fn entry(&mut self) -> Result<Entry> {
        if self.eat("...") {
            return Ok(Entry::Spread(self.expr()?));
        }
        let key = self.expr()?;
        self.expect(":")?;
        let Some(name) = key_name(&key) else { return self.wrong("record keys must be names or strings") };
        Ok(Entry::Field { name, value: self.expr()? })
    }

    fn brackets(&mut self, start: Place) -> Result<Expr> {
        self.next();
        if self.eat(":") {
            self.expect("]")?;
            return self.record(Vec::new(), start);
        }
        let mut items = Vec::new();
        let mut entries = Vec::new();
        while !self.eat("]") {
            if self.eat("...") {
                entries.push(Entry::Spread(self.expr()?));
            } else {
                let first = self.expr()?;
                if self.eat(":") {
                    let Some(name) = key_name(&first) else {
                        return self.wrong("record keys must be names or strings");
                    };
                    entries.push(Entry::Field { name, value: self.expr()? });
                } else {
                    items.push(first);
                }
            }
            if self.is_end() {
                return self.wrong("expected ']'");
            }
            self.eat(",");
        }
        if !entries.is_empty() && items.is_empty() {
            return self.record(entries, start);
        }
        Ok(Expr { kind: ExprKind::List(items), place: self.since(start) })
    }

    fn record(&self, entries: Vec<Entry>, start: Place) -> Result<Expr> {
        Ok(Expr { kind: ExprKind::Record(entries), place: self.since(start) })
    }
}

fn key_name(key: &Expr) -> Option<Name> {
    let text = match &key.kind {
        ExprKind::Name(text) | ExprKind::Text(text) | ExprKind::Raw(text) | ExprKind::Percent(text) => text.clone(),
        ExprKind::Number(value, true) => (*value as i64).to_string(),
        ExprKind::Number(value, false) => loom_page::Value::Double(*value).text(),
        ExprKind::Bool(value) => value.to_string(),
        ExprKind::Nil => String::new(),
        ExprKind::Infinity => "infinity".into(),
        _ => return None,
    };
    Some(Name { text, place: key.place })
}
