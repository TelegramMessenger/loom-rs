use super::super::lexer::TokenKind;
use super::super::place::Place;
use super::super::syntax::*;
use super::{Parser, Read};

impl Parser {
    pub(super) fn file(&mut self, tree: &mut File) {
        let mut before = 0;
        loop {
            self.skip_ends();
            if self.token().kind == TokenKind::End {
                return;
            }
            let is_stray = self.is("}") && !self.mistakes.is_empty() && !self.is_balanced(before);
            if is_stray {
                self.skip_to_a_declaration();
                continue;
            }
            before = self.at;
            let is_read = if self.is_word("import") {
                self.item(Parser::import).map(|import| tree.imports.push(import)).is_some()
            } else {
                let read = self.item(Parser::declaration);
                self.ended = matches!(read, Some(Declaration::Component(_))).then_some(self.last);
                read.map(|declaration| tree.declarations.push(declaration)).is_some()
            };
            if !is_read {
                self.skip_to_a_declaration();
            }
        }
    }

    fn import(&mut self) -> Read<Import> {
        let start = self.place();
        self.take();
        let mut alias = None;
        if self.token().is_name() {
            alias = Some(self.name()?);
            self.need_word("from")?;
        }
        let path = self.plain_text()?;
        let import = Import { alias, path, place: self.since(start) };
        self.end()?;
        Ok(import)
    }

    fn declaration(&mut self) -> Read<Declaration> {
        let start = self.place();
        self.is_in_component = self.is_word("component") || self.is_word("look");
        self.next_at_the_top = &[];
        let TokenKind::Word(word) = &self.token().kind else { return self.expected("a declaration") };
        match word.as_str() {
            "type" => {
                self.take();
                let name = self.capital_name("a type")?;
                let fields = self.list("{", "}", Parser::field)?;
                Ok(Declaration::Record(Record { name, fields, place: self.since(start) }))
            }
            "enum" => {
                self.take();
                let name = self.capital_name("a type")?;
                let cases = self.list("{", "}", Parser::enum_case)?;
                Ok(Declaration::Enum(Enum { name, cases, place: self.since(start) }))
            }
            "let" => self.constant(false).map(Declaration::Constant),
            "public" if self.ahead(1).is_word("func") || self.ahead(1).is_word("async") => {
                self.refuse(start, "Only a function of a page can be `public`", "Move it into the component")
            }
            "func" | "async" => self.function().map(Declaration::Function),
            "component" => {
                self.take();
                let name = self.capital_name("a component")?;
                let parameters = self.parameters_if_any()?;
                let (members, views) = self.braces(Parser::members_and_views)?;
                Ok(Declaration::Component(Component { name, parameters, members, views, place: self.since(start) }))
            }
            "public" if self.is_wrongly_public() => self.no_public(),
            "layout" => self.layout(start).map(Declaration::Layout),
            "look" => {
                self.take();
                let of = self.capital_name("a control or a component")?;
                let name = if self.eat(".") { Some(self.name()?) } else { None };
                let parameters = self.parameters()?;
                let (members, views) = self.braces(Parser::members_and_views)?;
                Ok(Declaration::Look(Look { of, name, parameters, members, views, place: self.since(start) }))
            }
            "environment" => {
                self.take();
                let name = self.name()?;
                self.need(":")?;
                let ty = self.type_name()?;
                self.need("=")?;
                let value = self.expression()?;
                Ok(Declaration::Environment(Environment { name, ty, value, place: self.since(start) }))
            }
            "extern" => self.external().map(Declaration::Extern),
            "test" => {
                self.take();
                let name = self.plain_text()?;
                let body = self.actions()?;
                Ok(Declaration::Test(Test { name, body, place: self.since(start) }))
            }
            _ => self.no_declaration(),
        }
    }

    fn field(&mut self) -> Read<Field> {
        let start = self.place();
        let name = self.any_word()?;
        self.need(":")?;
        let ty = self.type_name()?;
        let default = if self.eat("=") { Some(self.expression()?) } else { None };
        Ok(Field { name, ty, default, place: self.since(start) })
    }

    fn enum_case(&mut self) -> Read<EnumCase> {
        let start = self.place();
        if self.is_word("case") && matches!(self.ahead(1).kind, TokenKind::Word(_)) {
            let help = "Write only the names, with commas between them";
            return self.refuse(start, "The cases of an `enum` are written without `case`", help);
        }
        let name = self.any_word()?;
        let holds = if self.eat("(") {
            let ty = self.type_name()?;
            self.need(")")?;
            Some(ty)
        } else {
            None
        };
        Ok(EnumCase { name, holds, place: self.since(start) })
    }

    fn function(&mut self) -> Read<Function> {
        let start = self.place();
        let public = self.eat_word("public");
        let waits = self.eat_word("async");
        self.need_word("func")?;
        let name = self.name()?;
        let generics = if self.is("<") { self.list("<", ">", Parser::name)? } else { Vec::new() };
        let parameters = self.parameters()?;
        let result = if self.eat("->") { Some(self.type_name()?) } else { None };
        let body = if self.eat("=") {
            FunctionBody::Value(self.expression()?)
        } else {
            FunctionBody::Actions(self.actions()?)
        };
        Ok(Function { public, waits, name, generics, parameters, result, body, place: self.since(start) })
    }

    fn parameters_if_any(&mut self) -> Read<Vec<Parameter>> {
        if self.is("(") { self.parameters() } else { Ok(Vec::new()) }
    }

    fn parameters(&mut self) -> Read<Vec<Parameter>> {
        self.list("(", ")", |parser| {
            let start = parser.place();
            let binding = parser.eat("$");
            let name = parser.name()?;
            let sign = if binding { "$" } else { "" };
            if !parser.eat(":") {
                let help = parser.type_after(&name.text, sign);
                return parser.refuse(name.place, format!("The parameter `{}` doesn't say its type", name.text), help);
            }
            let ty = parser.type_name()?;
            if binding && parser.is("=") {
                let message = format!("`${}` can't have a default", name.text);
                return parser.refuse(parser.place(), message, "Who uses it always gives one of its own states");
            }
            let default = if parser.eat("=") { Some(parser.expression()?) } else { None };
            Ok(Parameter { binding, name, ty, default, place: parser.since(start) })
        })
    }

    fn members_and_views(&mut self) -> Read<(Vec<Member>, Vec<View>)> {
        let mut members = Vec::new();
        let mut views = Vec::new();
        while !self.is_end_of_views() {
            if views.is_empty() {
                match self.item(Parser::member) {
                    Some(None) => {}
                    member => {
                        members.extend(member.flatten());
                        continue;
                    }
                }
            }
            views.extend(self.item(Parser::view));
            if !views.is_empty() {
                self.next_at_the_top = &["func", "async", "extern"];
            }
        }
        Ok((members, views))
    }

    fn member(&mut self) -> Read<Option<Member>> {
        let start = self.place();
        let TokenKind::Word(word) = &self.token().kind else { return Ok(None) };
        let next = self.ahead(1);
        Ok(Some(match word.as_str() {
            _ if self.is_only_at_the_top(self.at) => return self.is_not_at_the_top(),
            "public" if self.is_wrongly_public() => return self.no_public(),
            "state" if next.is_name() => Member::State(self.state()?),
            "kept" if next.is_word("state") => Member::State(self.state()?),
            "let" => Member::Let(self.constant(false)?),
            "driven" if next.is_name() => {
                self.take();
                let name = self.name()?;
                self.need("=")?;
                let value = self.expression()?;
                Member::Driven(Driven { name, value, place: self.since(start) })
            }
            "event" if next.is_name() => {
                self.take();
                let name = self.name()?;
                let parameters = self.parameters()?;
                Member::Event(Event { name, parameters, place: self.since(start) })
            }
            "on" if next.is_name() => Member::On(self.handler()?),
            "exclusive" | "latest" if next.is_word("on") => Member::On(self.handler()?),
            "func" => Member::Function(self.function()?),
            "public" if next.is_word("func") || next.is_word("async") => Member::Function(self.function()?),
            "async" if next.is_word("func") => Member::Function(self.function()?),
            "extern" if next.is_name() || next.is_word("func") => Member::Extern(self.external()?),
            _ => return Ok(None),
        }))
    }

    fn state(&mut self) -> Read<State> {
        let start = self.place();
        let kept = self.eat_word("kept");
        self.take();
        let name = self.name()?;
        let ty = if self.eat(":") { Some(self.type_name()?) } else { None };
        self.has_a_value(&name)?;
        let once = self.is_word("once") && self.ahead(1).is("(");
        let first = if once {
            self.take();
            self.one_argument()?
        } else {
            self.expression()?
        };
        let source = if self.eat_word("from") { Some(self.expression()?) } else { None };
        Ok(State { kept, name, ty, once, first, source, place: self.since(start) })
    }

    fn handler(&mut self) -> Read<Handler> {
        let start = self.place();
        let overlap = if self.eat_word("exclusive") {
            Overlap::Exclusive
        } else if self.eat_word("latest") {
            Overlap::Latest
        } else {
            Overlap::Together
        };
        self.need_word("on")?;
        let name = self.name()?;
        let (hears, body) = match name.text.as_str() {
            "change" => self.changes()?,
            "start" | "stop" => {
                self.need("(")?;
                self.need(")")?;
                (if name.text == "start" { Hears::Start } else { Hears::Stop }, self.actions()?)
            }
            _ => {
                let names = self.list("(", ")", Parser::name)?;
                (Hears::Event { name, names }, self.actions()?)
            }
        };
        Ok(Handler { overlap, hears, body, place: self.since(start) })
    }

    fn changes(&mut self) -> Read<(Hears, Vec<Statement>)> {
        let start = self.place();
        let mut of = self.list("(", ")", |parser| {
            parser.need_word("of")?;
            parser.need(":")?;
            parser.expression()
        })?;
        let (Some(of), true) = (of.pop(), of.is_empty()) else {
            return self.stop(self.since(start), "One value goes into `on change(of: …)`");
        };
        self.braces(|parser| {
            let start = parser.place();
            let names = parser.block_names()?;
            let names = match <[Name; 2]>::try_from(names) {
                Ok(both) => Some(both),
                Err(names) if names.is_empty() => None,
                Err(_) => {
                    let message = "This block gets the old value and the new one, and names both or none";
                    return parser.refuse(start, message, "Write `old, now => …`");
                }
            };
            Ok((Hears::Change { of, names }, parser.statements()?))
        })
    }

    fn layout(&mut self, start: Place) -> Read<Layout> {
        self.take();
        let name = self.capital_name("a layout")?;
        let parameters = self.parameters_if_any()?;
        let (slots, lets, size, placing) = self.braces(|parser| {
            let mut slots = Vec::new();
            let mut lets = Vec::new();
            loop {
                parser.skip_ends();
                if parser.is_word("let") {
                    lets.push(parser.constant(false)?);
                } else if parser.is_word("slot") {
                    let start = parser.place();
                    parser.take();
                    slots.push(LayoutSlot { name: parser.name()?, place: parser.since(start) });
                } else {
                    break;
                }
            }
            let size = parser.size_rule()?;
            parser.skip_ends();
            let start = parser.place();
            parser.need_word("place")?;
            let given = parser.rule_name()?;
            let placing = PlaceRule { given, body: parser.actions()?, place: parser.since(start) };
            parser.skip_ends();
            Ok((slots, lets, size, placing))
        })?;
        Ok(Layout { name, parameters, slots, lets, size, placing, place: self.since(start) })
    }

    fn rule_name(&mut self) -> Read<Name> {
        self.need("(")?;
        let name = self.name()?;
        self.need(")")?;
        Ok(name)
    }

    fn size_rule(&mut self) -> Read<SizeRule> {
        let start = self.place();
        self.need_word("size")?;
        let given = self.rule_name()?;
        let (lets, result) = self.braces(|parser| {
            let mut lets = Vec::new();
            loop {
                parser.skip_ends();
                if !parser.is_word("let") {
                    break;
                }
                lets.push(parser.constant(false)?);
            }
            parser.need_word("return")?;
            let result = parser.expression()?;
            parser.skip_ends();
            Ok((lets, result))
        })?;
        Ok(SizeRule { given, lets, result, place: self.since(start) })
    }

    fn external(&mut self) -> Read<Extern> {
        let start = self.place();
        self.take();
        if self.is_word("library") && self.ahead(1).is_name() && self.ahead(2).is("{") {
            self.take();
            let name = self.name()?;
            self.is_in_component = true;
            if self.depth == 0 {
                self.next_at_the_top = &["extern"];
            }
            let items = self.braces(|parser| {
                let mut items = Vec::new();
                loop {
                    parser.skip_ends();
                    if parser.is("}") {
                        return Ok(items);
                    }
                    if parser.token().kind == TokenKind::End || parser.is_block_cut_off() && !parser.is_given() {
                        return Ok(items);
                    }
                    items.extend(parser.item(|parser| parser.external_item(parser.place())));
                }
            })?;
            return Ok(Extern::Library { name, items, place: self.since(start) });
        }
        self.external_item(start).map(Extern::Item)
    }

    fn is_given(&self) -> bool {
        let after = if self.ahead(2).is("(") { self.after_brackets(2) } else { 2 };
        (self.is_word("component") || self.is_word("layout")) && !self.ahead(after).is("{")
    }

    fn external_item(&mut self, start: Place) -> Read<ExternItem> {
        let Name { text: word, place } = self.word()?;
        if let Some(kind) = AppName::named(&word) {
            let mut names = vec![self.any_word()?];
            while self.eat(",") {
                names.push(self.any_word()?);
            }
            return Ok(ExternItem::Names { kind, names, place: self.since(start) });
        }
        let kind = match word.as_str() {
            "func" => CodeKind::Function,
            "async" => {
                self.need_word("func")?;
                CodeKind::Async
            }
            "source" => CodeKind::Source,
            "action" => CodeKind::Action,
            "effect" => CodeKind::Effect,
            "modifier" => CodeKind::Modifier,
            "drawing" => CodeKind::Drawing,
            "layout" => CodeKind::Layout,
            "component" => CodeKind::Component,
            _ => return self.stop(place, format!("`{word}` isn't something that the app can give")),
        };
        let name = if kind.is_view() { self.capital_name("a view")? } else { self.name()? };
        let parameters = self.parameters()?;
        let mut result = None;
        if kind.has_result() {
            self.need("->")?;
            result = Some(self.type_name()?);
        }
        Ok(ExternItem::Code { kind, name, parameters, result, place: self.since(start) })
    }
}
