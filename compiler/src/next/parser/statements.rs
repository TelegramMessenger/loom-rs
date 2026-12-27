use super::super::lexer::TokenKind;
use super::super::place::Place;
use super::super::syntax::*;
use super::expressions::is_loose;
use super::{DEEPEST, Ends, Parser, Read, Stop};

const TIMERS: [(&str, TimerKind); 4] = [
    ("after", TimerKind::After),
    ("every", TimerKind::Every),
    ("debounce", TimerKind::Debounce),
    ("throttle", TimerKind::Throttle),
];

pub fn timer_word(kind: TimerKind) -> &'static str {
    TIMERS.iter().find(|(_, found)| *found == kind).map_or("", |(word, _)| word)
}

struct Branch<T> {
    start: Place,
    of: If<T>,
}

fn joined<T>(
    mut chain: Vec<Branch<T>>,
    otherwise: Option<Else<Vec<T>>>,
    wrap: fn(If<T>) -> T,
    end: Place,
) -> Option<If<T>> {
    let Branch { mut start, of } = chain.pop()?;
    let mut whole = If { otherwise, place: of.place.to(end), ..of };
    while let Some(outer) = chain.pop() {
        let otherwise = Some(Else { body: vec![wrap(whole)], place: start.to(end) });
        whole = If { otherwise, place: outer.of.place.to(end), ..outer.of };
        start = outer.start;
    }
    Some(whole)
}

impl Parser {
    pub(super) fn actions(&mut self) -> Read<Vec<Statement>> {
        self.braces(Parser::statements)
    }

    pub(super) fn statements(&mut self) -> Read<Vec<Statement>> {
        self.is_in_actions = true;
        let mut all = Vec::new();
        loop {
            self.skip_ends();
            if self.is("}") || self.is_word("case") || self.is_word("else") || self.is_block_cut_off() {
                return Ok(all);
            }
            self.item(|parser| parser.add_statement(&mut all));
        }
    }

    fn add_statement(&mut self, all: &mut Vec<Statement>) -> Read<()> {
        let statement = self.statement()?;
        all.push(statement);
        if !self.is_end() {
            self.is_an_action()?;
        }
        self.end()
    }

    fn statement(&mut self) -> Read<Statement> {
        let TokenKind::Word(word) = &self.token().kind else { return self.change() };
        match word.as_str() {
            "let" => self.constant(true).map(Statement::Let),
            "var" => self.constant(true).map(Statement::Var),
            "if" => self.branch(Parser::statements, Statement::If).map(Statement::If),
            "for" => self.each(Parser::statements).map(Statement::For),
            "switch" => self.switch(Parser::statements).map(Statement::Switch),
            "emit" => self.emit(),
            "return" => self.give(),
            "try" => self.attempt(),
            "withAnimation" if self.has_block_after_brackets() => self.animate(),
            _ => {
                self.is_an_action()?;
                self.change()
            }
        }
    }

    fn emit(&mut self) -> Read<Statement> {
        let start = self.place();
        self.take();
        let name = self.name()?;
        let arguments = self.arguments()?;
        Ok(Statement::Emit { name, arguments, place: self.since(start) })
    }

    fn give(&mut self) -> Read<Statement> {
        let start = self.place();
        self.take();
        self.after_return = self.at;
        let value = if self.is_end() { None } else { Some(self.expression()?) };
        Ok(Statement::Return { value, place: self.since(start) })
    }

    fn attempt(&mut self) -> Read<Statement> {
        let start = self.place();
        self.take();
        let body = self.actions()?;
        let caught = self.place();
        self.need_word("catch")?;
        if self.is("(") {
            return self.refuse(self.place(), "The error stands without brackets", "Write `catch error { … }`");
        }
        let error = if self.is("{") { None } else { Some(self.name()?) };
        let catch = Catch { error, body: self.actions()?, place: self.since(caught) };
        Ok(Statement::Try { body, catch, place: self.since(start) })
    }

    fn animate(&mut self) -> Read<Statement> {
        let start = self.place();
        self.take();
        let curve = self.one_argument()?;
        let body = self.actions()?;
        Ok(Statement::Animate { curve, body, place: self.since(start) })
    }

    fn change(&mut self) -> Read<Statement> {
        let value = self.action_value()?;
        self.changed(value)
    }

    fn changed(&mut self, value: Expr) -> Read<Statement> {
        let start = value.place;
        let how = match self.token().kind {
            TokenKind::Symbol("=") => Change::Set,
            TokenKind::Symbol("+=") => Change::Add,
            TokenKind::Symbol("-=") => Change::Subtract,
            TokenKind::Symbol("*=") => Change::Multiply,
            _ => return Ok(Statement::Do(value)),
        };
        let target = self.target(value)?;
        self.take();
        let value = self.action_value()?;
        Ok(Statement::Change { target, how, value, place: self.since(start) })
    }

    fn action_value(&mut self) -> Read<Expr> {
        match self.timer_ahead() {
            Some(kind) => self.timer(kind),
            None => self.expression(),
        }
    }

    pub(super) fn timer_ahead(&self) -> Option<TimerKind> {
        let TokenKind::Word(word) = &self.token().kind else { return None };
        let (_, kind) = TIMERS.iter().find(|(timer, _)| timer == word)?;
        self.has_block_after_brackets().then_some(*kind)
    }

    fn timer(&mut self, kind: TimerKind) -> Read<Expr> {
        let start = self.place();
        self.take();
        let seconds = Box::new(self.one_argument()?);
        let body = self.actions()?;
        Ok(Expr { kind: ExprKind::Timer { kind, seconds, body }, place: self.since(start) })
    }

    fn has_block_after_brackets(&self) -> bool {
        if !self.ahead(1).is("(") {
            return false;
        }
        let block = self.ahead(self.after_brackets(1));
        block.is("{") && !block.starts_line
    }

    pub(super) fn one_argument(&mut self) -> Read<Expr> {
        let start = self.place();
        let mut all = self.list("(", ")", Parser::expression)?;
        match (all.pop(), all.is_empty()) {
            (Some(one), true) => Ok(one),
            _ => self.stop(self.since(start), "One value goes here"),
        }
    }

    pub(super) fn constant(&mut self, in_actions: bool) -> Read<Constant> {
        let start = self.place();
        self.take();
        let name = self.name()?;
        let ty = if self.eat(":") { Some(self.type_name()?) } else { None };
        self.has_a_value(&name)?;
        let value = if in_actions { self.action_value()? } else { self.expression()? };
        Ok(Constant { name, ty, value, place: self.since(start) })
    }

    pub(super) fn has_a_value(&mut self, name: &Name) -> Read<()> {
        if self.eat("=") {
            return Ok(());
        }
        if !self.is_end() {
            return self.expected("`=`");
        }
        self.refuse(name.place, format!("`{}` has no value", name.text), "Write its first value after `=`")
    }

    pub(super) fn branch<T>(&mut self, body: fn(&mut Self) -> Read<Vec<T>>, wrap: fn(If<T>) -> T) -> Read<If<T>> {
        let mut chain = Vec::new();
        self.one_branch(body, &mut chain, self.place())?;
        let mut otherwise = None;
        while otherwise.is_none() && self.is_word("else") && !self.ahead(1).is(":") {
            let start = self.place();
            self.take();
            if !self.is_word("if") {
                otherwise = Some(Else { body: self.braces(body)?, place: self.since(start) });
            } else if self.depth + chain.len() >= DEEPEST {
                return self.too_deep();
            } else {
                self.one_branch(body, &mut chain, start)?;
            }
        }
        joined(chain, otherwise, wrap, self.last).ok_or(Stop)
    }

    fn one_branch<T>(
        &mut self,
        body: fn(&mut Self) -> Read<Vec<T>>,
        chain: &mut Vec<Branch<T>>,
        start: Place,
    ) -> Read<()> {
        let place = self.place();
        let conditions = self.conditions()?;
        self.ends_its_conditions()?;
        let then = self.braces(body)?;
        chain.push(Branch { start, of: If { conditions, then, otherwise: None, place: self.since(place) } });
        Ok(())
    }

    fn conditions(&mut self) -> Read<Vec<Condition>> {
        self.need_word("if")?;
        let mut all = Vec::new();
        loop {
            all.push(self.condition()?);
            if !self.eat("&&") {
                break;
            }
        }
        let loose = all.iter().find_map(|condition| match condition {
            Condition::Is(e) => is_loose(e).then_some(e.place),
            Condition::Has { .. } => None,
        });
        match loose.filter(|_| all.len() > 1) {
            Some(place) => {
                self.refuse(place, "This condition needs brackets beside `&&`", "Write `if let a = b && (c || d)`")
            }
            None => Ok(all),
        }
    }

    fn condition(&mut self) -> Read<Condition> {
        if !self.eat_word("let") {
            return self.until(Ends::BeforeLet).map(Condition::Is);
        }
        let name = self.name()?;
        let value = if self.eat("=") { Some(self.until(Ends::AtAnd)?) } else { None };
        Ok(Condition::Has { name, value })
    }

    fn until(&mut self, ends: Ends) -> Read<Expr> {
        let outside = std::mem::replace(&mut self.ends, ends);
        let value = self.expression();
        self.ends = outside;
        value
    }

    pub(super) fn each<T>(&mut self, body: fn(&mut Self) -> Read<Vec<T>>) -> Read<For<T>> {
        let mut each = self.each_of()?;
        each.body = self.braces(body)?;
        each.place = self.since(each.place);
        Ok(each)
    }

    fn each_of<T>(&mut self) -> Read<For<T>> {
        let start = self.place();
        self.need_word("for")?;
        if self.is("(") {
            let help = "Write `for x in items` or `for x, i in items`";
            return self.refuse(self.place(), "The names after `for` stand without brackets", help);
        }
        let item = self.name()?;
        let index = if self.eat(",") { Some(self.name()?) } else { None };
        self.need_word("in")?;
        let list = self.expression()?;
        let key = if self.eat_word("key") { Some(self.expression()?) } else { None };
        Ok(For { item, index, list, key, body: Vec::new(), modifiers: Vec::new(), place: start })
    }
}
