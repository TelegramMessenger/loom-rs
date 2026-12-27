use super::super::lexer::TokenKind;
use super::super::place::Place;
use super::super::syntax::*;
use super::super::table::{self, Holds};
use super::{Parser, Read};

const ACTIONS: [&str; 6] = ["emit", "return", "try", "var", "await", "withAnimation"];
const MEMBERS: [&str; 11] =
    ["state", "kept", "driven", "event", "on", "exclusive", "latest", "public", "async", "func", "extern"];
const AFTER_A_VALUE: [&str; 8] = ["(", "[", ".", "?.", "=", "+=", "-=", "*="];

enum Starts {
    If,
    For,
    Switch,
    Let,
    Slot,
    Content,
    Call,
}

impl Parser {
    pub(super) fn views(&mut self) -> Read<Vec<View>> {
        let mut all = Vec::new();
        while !self.is_end_of_views() {
            all.extend(self.item(Parser::view));
        }
        Ok(all)
    }

    pub(super) fn is_end_of_views(&mut self) -> bool {
        self.skip_ends();
        self.is("}") || self.is_word("case") || self.is_word("else") || self.is_block_cut_off()
    }

    pub(super) fn view(&mut self) -> Read<View> {
        match self.starts()? {
            Starts::If => self.branch(Parser::views, View::If).map(View::If),
            Starts::Call => self.view_call(),
            Starts::For => self.each_view(),
            other => self.other_view(other),
        }
    }

    fn other_view(&mut self, starts: Starts) -> Read<View> {
        match starts {
            Starts::Switch => self.switch(Parser::views).map(View::Switch),
            Starts::Let => self.constant(false).map(View::Let),
            Starts::Slot => self.slot().map(View::Slot),
            _ => {
                let place = self.place();
                self.take();
                Ok(View::Content(place))
            }
        }
    }

    fn starts(&mut self) -> Read<Starts> {
        let place = self.place();
        let TokenKind::Word(word) = &self.token().kind else { return self.expected("a view") };
        match word.as_str() {
            _ if self.is_only_at_the_top(self.at) => self.is_not_at_the_top(),
            "if" => Ok(Starts::If),
            "for" => Ok(Starts::For),
            "switch" => Ok(Starts::Switch),
            "let" => Ok(Starts::Let),
            "slot" if self.ahead(1).is_name() => Ok(Starts::Slot),
            "content" if !self.ahead(1).is("(") => Ok(Starts::Content),
            "default" if self.is_fill() => self.no_default(),
            _ if self.is_fill() => {
                let message = format!("`{word}:` fills a slot, and stands right in the block of a component");
                self.refuse(place, message, "Put the condition or the `for` inside its braces")
            }
            _ if self.token().is_name() && self.ahead(1).is("{") && word.starts_with(char::is_lowercase) => {
                if word == "onStart" || word == "onStop" {
                    let when = if word == "onStart" { "shows" } else { "closes" };
                    let help = format!("Write a `public func`, which the app calls when it {when} the page");
                    return self.refuse(place, format!("There is no `{word}`"), help);
                }
                let message = "The name of a view starts with a capital";
                self.refuse(place, message, format!("A slot is filled with a colon: `{word}: {{ … }}`"))
            }
            "public" if self.is_wrongly_public() => self.no_public(),
            "async" if self.is_member() && !self.ahead(1).is_word("func") => self.no_async(),
            _ if self.is_member() => {
                let message = format!("`{word}` belongs to the component's members");
                self.refuse(place, message, "Members come before the views")
            }
            "var" if self.ahead(1).is_name() => {
                let help = "Write `state` at the top of the component";
                self.refuse(place, "`var` is for actions, and a component keeps a `state`", help)
            }
            _ if self.is_action() => self.not_a_view(None),
            _ => self.has_our_word().map(|()| Starts::Call),
        }
    }

    pub(super) fn is_member(&self) -> bool {
        self.is_member_at(self.at)
    }

    pub(super) fn is_member_at(&self, n: usize) -> bool {
        let TokenKind::Word(word) = &self.tokens[n].kind else { return false };
        let next = &self.tokens[n + 1];
        MEMBERS.contains(&word.as_str()) && matches!(next.kind, TokenKind::Word(_)) && !next.starts_line
    }

    fn is_action(&self) -> bool {
        let TokenKind::Word(word) = &self.token().kind else { return false };
        let follows = |symbol: &&str| self.ahead(1).is(symbol) && !self.ahead(1).starts_line;
        ACTIONS.contains(&word.as_str())
            || self.timer_ahead().is_some()
            || self.token().starts_with(char::is_lowercase)
                && self.token().is_name()
                && !self.is_qualified()
                && AFTER_A_VALUE.iter().any(follows)
    }

    fn not_a_view<T>(&mut self, of: Option<&ViewCall>) -> Read<T> {
        let help = match of {
            Some(call) if call.name.text == "Button" => {
                let given = if call.arguments.is_empty() { " { … }" } else { "(…)" };
                format!("Write `{}{given}.onTap {{ … }}`", call.name.text)
            }
            _ => "Write it in a block after `.on…`, such as `.onTap { … }`".to_owned(),
        };
        self.refuse(self.place(), "This is an action, and a block after a view holds views", help)
    }

    fn each_view(&mut self) -> Read<View> {
        let start = self.place();
        let mut each = self.each(Parser::views)?;
        while self.is(".") {
            self.modifier(&mut each.modifiers)?;
        }
        each.place = self.since(start);
        self.has_only_on_move(&each.modifiers)?;
        Ok(View::For(each))
    }

    fn has_only_on_move(&mut self, modifiers: &[Modifier]) -> Read<()> {
        let Some(wrong) = modifiers.iter().find(|modifier| modifier.name.text != "onMove") else { return Ok(()) };
        let help = format!("Put `.{}` after a view in it, or after what holds the `for`", wrong.name.text);
        self.refuse(wrong.place, "Only `.onMove` goes after a `for`", help)
    }

    fn slot(&mut self) -> Read<Slot> {
        let start = self.place();
        self.take();
        let name = self.name()?;
        let arguments = self.some_arguments()?;
        let block = self.some_block(Holds::Views)?;
        Ok(Slot { name, arguments, block, place: self.since(start) })
    }

    fn some_arguments(&mut self) -> Read<Vec<Argument>> {
        if self.follows("(") { self.arguments() } else { Ok(Vec::new()) }
    }

    fn some_block(&mut self, holds: Holds) -> Read<Option<Block>> {
        if self.follows("{") { self.block(holds).map(Some) } else { Ok(None) }
    }

    fn view_call(&mut self) -> Read<View> {
        let start = self.place();
        let mut call = self.view_name()?;
        call.arguments = self.some_arguments()?;
        if self.follows("{") {
            call.block = Some(self.block_of(&call)?);
        }
        while self.is(".") {
            self.modifier(&mut call.modifiers)?;
        }
        call.place = self.since(start);
        Ok(View::Call(call))
    }

    fn is_qualified(&self) -> bool {
        let is_view = self.ahead(2).is_name() && !self.ahead(2).starts_with(char::is_lowercase);
        !self.token().starts_with(char::is_uppercase) && self.ahead(1).is(".") && is_view
    }

    fn view_name(&mut self) -> Read<ViewCall> {
        let place = self.place();
        let mut library = None;
        if self.is_qualified() {
            library = Some(self.name()?);
            self.take();
        }
        let name = self.capital_name("a view")?;
        Ok(ViewCall { library, name, arguments: Vec::new(), block: None, modifiers: Vec::new(), place })
    }

    fn block_of(&mut self, call: &ViewCall) -> Read<Block> {
        let start = self.place();
        let stops = self.stops;
        let (names, views) = self.braces(|parser| Ok((parser.block_names()?, parser.views_and_fills(call)?)))?;
        let place = self.since(start);
        if views.is_empty() && self.stops == stops {
            return self.empty_block(call, place);
        }
        Ok(Block { names, body: BlockBody::Views(views), place })
    }

    fn views_and_fills(&mut self, call: &ViewCall) -> Read<Vec<View>> {
        let mut all = Vec::new();
        while !self.is_end_of_views() {
            if self.is_action() && !self.is_fill() {
                return self.not_a_view(Some(call));
            }
            all.extend(self.item(Parser::view_or_fill));
        }
        Ok(all)
    }

    fn view_or_fill(&mut self) -> Read<View> {
        if self.is_fill() { self.fill().map(View::Fill) } else { self.view() }
    }

    fn is_fill(&self) -> bool {
        self.token().is_name() && self.ahead(1).is(":")
    }

    fn empty_block(&mut self, call: &ViewCall, place: Place) -> Read<Block> {
        let help = match call.name.text.as_str() {
            "Button" => "What it does goes after it: `Button(…).onTap { … }`".to_owned(),
            _ => "Leave it out, or put a view into it".to_owned(),
        };
        self.refuse(place, "The block after a view holds what it shows, and this one is empty", help)
    }

    fn fill(&mut self) -> Read<Fill> {
        let start = self.place();
        let name = self.name()?;
        self.need(":")?;
        let block = self.block(Holds::Views)?;
        Ok(Fill { name, block, place: self.since(start) })
    }

    fn modifier(&mut self, all: &mut Vec<Modifier>) -> Read<()> {
        let start = self.place();
        self.need(".")?;
        let name = self.any_word()?;
        let arguments = self.some_arguments()?;
        let after_on = name.text.strip_prefix("on").and_then(|rest| rest.chars().next());
        let is_heard = after_on.is_some_and(|first| !first.is_lowercase());
        if !is_heard && self.follows("{") {
            self.may_hold_views(&name)?;
        }
        let block = self.some_block(if is_heard { Holds::Actions } else { Holds::Views })?;
        all.push(Modifier { name, arguments, block, place: self.since(start) });
        Ok(())
    }

    fn may_hold_views(&mut self, name: &Name) -> Read<()> {
        if table::modifier(&name.text).is_none() {
            let ours = table::modifier(&table::modifier_of(&name.text)).map(|entry| format!(".{}", entry.name));
            let guessed = || table::guessed(table::Part::Modifier, &name.text).map(str::to_owned);
            if let Some(better) = ours.or_else(guessed) {
                let message = format!("There is no `.{}` with a block", name.text);
                return self.refuse(name.place, message, format!("Write `{better}`"));
            }
        }
        Ok(())
    }

    pub(super) fn block_names(&mut self) -> Read<Vec<Name>> {
        if self.names_ahead() == 0 {
            self.has_no_in()?;
            return Ok(Vec::new());
        }
        let names = self.names()?;
        self.need("=>")?;
        Ok(names)
    }

    fn block(&mut self, holds: Holds) -> Read<Block> {
        let start = self.place();
        let (names, body) = self.braces(|parser| {
            let names = parser.block_names()?;
            let body = match holds {
                Holds::Views => BlockBody::Views(parser.views()?),
                Holds::Actions => BlockBody::Actions(parser.statements()?),
            };
            Ok((names, body))
        })?;
        Ok(Block { names, body, place: self.since(start) })
    }
}
