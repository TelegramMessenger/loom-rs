use super::super::lexer::{TextPiece, Token, TokenKind};
use super::super::place::Place;
use super::super::syntax::*;
use super::{Ends, Parser, Read, Stop, is_reserved};

const LONGEST_CHOICE: usize = 1000;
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

pub fn operator(op: BinaryOp) -> (&'static str, u8) {
    let found = OPERATORS.iter().find(|(_, found, _)| *found == op);
    found.map_or(("", 0), |(sign, _, strength)| (sign, *strength))
}

pub fn is_bracketed(e: &Expr) -> bool {
    let first = match &e.kind {
        ExprKind::Binary(_, first, _) | ExprKind::Choose { condition: first, .. } => first,
        _ => return true,
    };
    e.place.start != first.place.start
}

pub(super) fn is_loose(e: &Expr) -> bool {
    let is_loose = match &e.kind {
        ExprKind::Binary(op, ..) => matches!(op, BinaryOp::Or | BinaryOp::Coalesce),
        ExprKind::Choose { .. } => true,
        _ => false,
    };
    is_loose && !is_bracketed(e)
}

impl Parser {
    pub(super) fn expression(&mut self) -> Read<Expr> {
        self.enter()?;
        let result = if self.is_lambda() {
            self.lambda()
        } else {
            match self.binary() {
                Ok(condition) if self.is("?") => self.choice(condition),
                result => result,
            }
        };
        self.depth -= 1;
        result
    }

    fn choice(&mut self, condition: Expr) -> Read<Expr> {
        let place = condition.place;
        let condition = Box::new(condition);
        let mut height = self.height;
        self.take();
        let then = self.expression().map(Box::new)?;
        height = height.max(self.height);
        if self.ends != Ends::Never && self.is("&&") {
            let help = "Write `if let a = (b ? c && d : e)`";
            return self.refuse(self.place(), "`&&` inside `? :` needs brackets around all of it here", help);
        }
        self.need(":")?;
        let otherwise = self.expression().map(Box::new)?;
        self.higher(height.max(self.height))?;
        Ok(Expr { kind: ExprKind::Choose { condition, then, otherwise }, place: self.since(place) })
    }

    pub(super) fn names_ahead(&self) -> usize {
        let in_brackets = self.is("(");
        let mut n = in_brackets as usize;
        while self.ahead(n).is_name() {
            n += 1;
            if !self.ahead(n).is(",") {
                break;
            }
            n += 1;
        }
        if n == in_brackets as usize {
            return 0;
        }
        if in_brackets {
            if !self.ahead(n).is(")") {
                return 0;
            }
            n += 1;
        }
        if self.ahead(n).is("=>") { n } else { 0 }
    }

    pub(super) fn has_no_in(&mut self) -> Read<()> {
        let is_in = |at: usize| self.ahead(at).is_word("in") && !self.ahead(at).starts_line;
        let mut n = 0;
        while self.ahead(n).is_name() && self.ahead(n + 1).is(",") {
            n += 2;
        }
        if !self.ahead(n).is_name() || !is_in(n + 1) {
            return Ok(());
        }
        let place = self.ahead(n + 1).place;
        self.refuse(place, "What a block gets is named before `=>`, not `in`", "Write `{ x => … }`")
    }

    pub(super) fn names(&mut self) -> Read<Vec<Name>> {
        let in_brackets = self.eat("(");
        let mut names = vec![self.name()?];
        while self.eat(",") {
            names.push(self.name()?);
        }
        if in_brackets {
            self.need(")")?;
        }
        Ok(names)
    }

    fn is_lambda(&self) -> bool {
        if self.is("(") { self.names_ahead() > 0 } else { self.ahead(1).is("=>") }
    }

    fn lambda(&mut self) -> Read<Expr> {
        let start = self.place();
        let names = self.names()?;
        self.need("=>")?;
        let body = self.expression().map(Box::new)?;
        self.higher(self.height)?;
        Ok(Expr { kind: ExprKind::Lambda { names, body }, place: self.since(start) })
    }

    fn operator(&self) -> Option<(BinaryOp, u8)> {
        let token = self.token();
        if token.starts_line && !self.in_brackets && !token.is_spaced {
            return None;
        }
        let TokenKind::Symbol(sign) = token.kind else { return None };
        let ends = match self.ends {
            Ends::Never => false,
            Ends::BeforeLet => sign == "&&" && self.ahead(1).is_word("let"),
            Ends::AtAnd => sign == "&&",
        };
        if ends {
            return None;
        }
        OPERATORS.iter().find(|(found, ..)| *found == sign).map(|(_, op, strength)| (*op, *strength))
    }

    fn binary(&mut self) -> Read<Expr> {
        let mut waiting: Vec<(Expr, usize, BinaryOp, u8)> = Vec::new();
        let mut last = self.unary()?;
        loop {
            let next = self.operator();
            while let Some((left, height, op, _)) =
                waiting.pop_if(|(.., strength)| next.is_none_or(|(_, next)| next <= *strength))
            {
                self.higher(height.max(self.height))?;
                let place = self.since(left.place);
                if op == BinaryOp::Coalesce {
                    self.has_brackets(&left, &last)?;
                }
                last = Expr { kind: ExprKind::Binary(op, Box::new(left), Box::new(last)), place };
            }
            let Some((op, strength)) = next else { return Ok(last) };
            self.take();
            waiting.push((last, self.height, op, strength));
            last = self.unary()?;
        }
    }

    fn has_brackets(&mut self, a: &Expr, b: &Expr) -> Read<()> {
        let beside = [a, b].into_iter().filter(|e| !is_bracketed(e)).find_map(|e| match e.kind {
            ExprKind::Binary(op, ..) if op != BinaryOp::Coalesce => {
                let (sign, strength) = operator(op);
                (strength < operator(BinaryOp::Add).1).then_some((sign, e.place))
            }
            _ => None,
        });
        let Some((sign, place)) = beside else { return Ok(()) };
        let help = format!("Write `(a ?? b) {sign} c` or `a ?? (b {sign} c)`");
        self.refuse(place, format!("`??` beside `{sign}` needs brackets"), help)
    }

    fn unary(&mut self) -> Read<Expr> {
        let is_plain = !self.is("!") && !self.is("-") && !self.is_word("await");
        if is_plain { self.postfix() } else { self.prefixed() }
    }

    fn prefixed(&mut self) -> Read<Expr> {
        let start = self.place();
        self.enter()?;
        let kind = match self.take() {
            TokenKind::Symbol("!") => ExprKind::Unary(UnaryOp::Not, self.unary().map(Box::new)?),
            TokenKind::Symbol("-") => {
                self.is_no_decrement()?;
                ExprKind::Unary(UnaryOp::Neg, self.unary().map(Box::new)?)
            }
            _ => self.awaited()?,
        };
        self.depth -= 1;
        self.higher(self.height)?;
        Ok(Expr { kind, place: self.since(start) })
    }

    fn awaited(&mut self) -> Read<ExprKind> {
        let has_timeout = self.is("(") && self.ahead(1).is_word("timeout") && self.ahead(2).is(":");
        let mut height = 0;
        let mut timeout = None;
        if has_timeout {
            let start = self.place();
            let mut seconds = self.list("(", ")", |parser| {
                parser.need_word("timeout")?;
                parser.need(":")?;
                let seconds = parser.expression()?;
                height = height.max(parser.height);
                Ok(seconds)
            })?;
            timeout = seconds.pop().map(Box::new);
            if !seconds.is_empty() {
                return self.stop(self.since(start), "`await` takes one `timeout`");
            }
        }
        let call = self.unary().map(Box::new)?;
        self.height = self.height.max(height);
        Ok(ExprKind::Await { timeout, call })
    }

    fn postfix(&mut self) -> Read<Expr> {
        let mut of = self.primary();
        while of.is_ok() && (self.is(".") || self.is("?.") || self.follows("[") || self.follows("(")) {
            of = of.map(Box::new).and_then(|of| self.link(of));
        }
        of
    }

    fn link(&mut self, of: Box<Expr>) -> Read<Expr> {
        let start = of.place;
        let height = self.height;
        let kind = if self.is("(") {
            self.arguments().map(|arguments| ExprKind::Call { of, arguments })
        } else if self.is("[") {
            self.one_index().map(|at| ExprKind::Index { of, at })
        } else {
            let optional = self.is("?.");
            if optional && self.place().start > self.last.end && self.chooses_a_member() {
                return self.refuse(self.place(), "`?` needs a space after it here", "Write `a ? .b : .c`");
            }
            self.take();
            if self.is(".") && matches!(of.kind, ExprKind::Int(_) | ExprKind::Name(_)) {
                return self.refuse(self.place(), "There is no `..`", "Write `range(from, to)`");
            }
            self.any_word().map(|name| ExprKind::Member { of, name, optional })
        };
        let kind = kind?;
        self.higher(height.max(self.height))?;
        Ok(Expr { kind, place: self.since(start) })
    }

    fn chooses_a_member(&self) -> bool {
        let after = if self.ahead(2).is("(") { self.after_brackets_within(LONGEST_CHOICE, 2) } else { 2 };
        self.ahead(after).is(":")
    }

    fn one_index(&mut self) -> Read<Box<Expr>> {
        let start = self.place();
        let mut at = self.list("[", "]", Parser::expression)?;
        match (at.pop(), at.is_empty()) {
            (Some(at), true) => Ok(Box::new(at)),
            _ => self.stop(self.since(start), "One value goes into `[…]` after a list or a dictionary"),
        }
    }

    pub(super) fn arguments(&mut self) -> Read<Vec<Argument>> {
        let mut height = 0;
        let arguments = self.list("(", ")", |parser| {
            let argument = parser.argument()?;
            height = height.max(parser.height);
            Ok(argument)
        })?;
        self.height = height;
        Ok(arguments)
    }

    fn argument(&mut self) -> Read<Argument> {
        let mut label = None;
        if matches!(self.token().kind, TokenKind::Word(_)) && self.ahead(1).is(":") {
            label = Some(self.any_word()?);
            self.take();
        }
        let value = if self.is("$") {
            self.binding().map(ArgumentValue::Binding)
        } else {
            self.expression().map(ArgumentValue::Value)
        };
        value.map(|value| Argument { label, value })
    }

    fn binding(&mut self) -> Read<Target> {
        let start = self.place();
        self.need("$")?;
        self.enter()?;
        let of = self.postfix()?;
        self.depth -= 1;
        let place = self.since(start);
        self.target(of).map(|target| Target { place, ..target })
    }

    pub(super) fn target(&mut self, mut of: Expr) -> Read<Target> {
        let place = of.place;
        let mut steps = Vec::new();
        loop {
            match of.kind {
                ExprKind::Name(text) => {
                    steps.reverse();
                    return Ok(Target { name: Name { text, place: of.place }, steps, place });
                }
                ExprKind::Member { of: inner, name, optional: false } => {
                    steps.push(Step::Field(name));
                    of = *inner;
                }
                ExprKind::Index { of: inner, at } => {
                    steps.push(Step::At(*at));
                    of = *inner;
                }
                _ => return self.stop(place, "Only a name, a field or an item of a list can be changed"),
            }
        }
    }

    fn primary(&mut self) -> Read<Expr> {
        if self.is("(") {
            return self.brackets();
        }
        let place = self.place();
        self.height = 1;
        let kind = if self.is("[") {
            self.collection()
        } else if self.is("{") && self.ahead(1).is("...") {
            self.copy()
        } else if self.is_word("switch") {
            self.switch_value()
        } else {
            self.plain_value()
        };
        kind.map(|kind| Expr { kind, place: self.since(place) })
    }

    fn brackets(&mut self) -> Read<Expr> {
        let place = self.place();
        let mut inner = self.list("(", ")", Parser::expression)?;
        match (inner.pop(), inner.is_empty()) {
            (Some(inner), true) => Ok(Expr { place: self.since(place), ..inner }),
            _ => self.stop(self.since(place), "One value goes into brackets"),
        }
    }

    fn switch_value(&mut self) -> Read<ExprKind> {
        let mut height = 0;
        let switch = self.switch(|parser| {
            let value = parser.expression()?;
            height = height.max(parser.height);
            parser.skip_ends();
            Ok(value)
        })?;
        self.higher(height.max(self.height))?;
        Ok(ExprKind::Switch(Box::new(switch)))
    }

    fn plain_value(&mut self) -> Read<ExprKind> {
        match &self.token().kind {
            TokenKind::Symbol(".") => {
                self.take();
                return Ok(ExprKind::Dot(self.any_word()?.text));
            }
            TokenKind::Word(word) if !matches!(word.as_str(), "true" | "false" | "nil") => {
                if is_reserved(word) || self.starts_a_line_of_its_own() {
                    return self.no_value();
                }
                return Ok(ExprKind::Name(self.name()?.text));
            }
            TokenKind::Symbol(_) | TokenKind::End => return self.no_value(),
            _ => {}
        }
        Ok(match self.take() {
            TokenKind::Word(word) if word == "nil" => ExprKind::Nil,
            TokenKind::Word(word) => ExprKind::Bool(word == "true"),
            TokenKind::Int(n) => ExprKind::Int(n),
            TokenKind::Number(n) => ExprKind::Number(n),
            TokenKind::Percent(n) => ExprKind::Percent(n),
            TokenKind::Pixels(n) => ExprKind::Pixels(n),
            TokenKind::Color(color) => ExprKind::Color(color),
            TokenKind::Raw(text) => ExprKind::Raw(text),
            TokenKind::Text(pieces) => return self.text(pieces),
            TokenKind::Symbol(_) | TokenKind::End => return self.expected("a value"),
        })
    }

    fn starts_a_line_of_its_own(&self) -> bool {
        self.token().starts_line && self.is_member() || self.starts_a_declaration(self.at)
    }

    fn text(&mut self, pieces: Vec<TextPiece>) -> Read<ExprKind> {
        let mut height = 0;
        let mut all = Vec::with_capacity(pieces.len());
        for piece in pieces {
            all.push(match piece {
                TextPiece::Text(text) => Piece::Text(text),
                TextPiece::Code(tokens) => Piece::Value(self.nested(tokens)?),
            });
            height = height.max(self.height);
        }
        self.higher(height)?;
        Ok(ExprKind::Text(all))
    }

    fn nested(&mut self, tokens: Vec<Token>) -> Read<Expr> {
        let last = self.last;
        let outside = (std::mem::replace(&mut self.tokens, tokens), self.at, self.in_brackets, self.ends);
        (self.at, self.in_brackets, self.ends) = (0, true, Ends::Never);
        let value = self.expression();
        let value = match value {
            Ok(_) if self.token().kind != TokenKind::End => self.expected("`)`"),
            value => value,
        };
        (self.tokens, self.at, self.in_brackets, self.ends) = outside;
        self.last = last;
        value
    }

    fn collection(&mut self) -> Read<ExprKind> {
        if self.ahead(1).is(":") && self.ahead(2).is("]") {
            (0..3).for_each(|_| drop(self.take()));
            return Ok(ExprKind::Dictionary(Vec::new()));
        }
        let mut height = 0;
        let mut items = Vec::new();
        let mut keys = Vec::new();
        self.list("[", "]", |parser| {
            items.push(parser.expression()?);
            height = height.max(parser.height);
            if keys.len() + 1 == items.len() && parser.eat(":") {
                keys.extend(items.pop());
                items.push(parser.expression()?);
                height = height.max(parser.height);
            } else if !keys.is_empty() {
                return parser.expected("`:`");
            }
            Ok(())
        })?;
        self.higher(height)?;
        let is_dictionary = !keys.is_empty();
        let pairs = || keys.into_iter().zip(items.drain(..)).collect();
        Ok(if is_dictionary { ExprKind::Dictionary(pairs()) } else { ExprKind::List(items) })
    }

    fn copy(&mut self) -> Read<ExprKind> {
        let mut height = 0;
        let mut of = None;
        let mut changes = Vec::new();
        self.list("{", "}", |parser| {
            if of.is_none() {
                parser.need("...")?;
                of = Some(parser.expression().map(Box::new)?);
            } else {
                let name = parser.any_word()?;
                parser.need(":")?;
                changes.push((name, parser.expression()?));
            }
            height = height.max(parser.height);
            Ok(())
        })?;
        self.higher(height)?;
        of.map(|of| ExprKind::Copy { of, changes }).ok_or(Stop)
    }

    pub(super) fn switch<B>(&mut self, mut body: impl FnMut(&mut Self) -> Read<B>) -> Read<Switch<B>> {
        let start = self.place();
        self.need_word("switch")?;
        let value = self.expression()?;
        let height = self.height;
        let (cases, otherwise) = self.braces(|parser| {
            let mut cases = Vec::new();
            loop {
                parser.skip_ends();
                let start = parser.place();
                if !parser.eat_word("case") {
                    break;
                }
                let mut patterns = vec![parser.pattern()?];
                while parser.eat(",") {
                    patterns.push(parser.pattern()?);
                }
                parser.need(":")?;
                cases.push(Case { patterns, body: body(parser)?, place: parser.since(start) });
            }
            if parser.is_word("default") && parser.ahead(1).is(":") {
                return parser.no_default();
            }
            let start = parser.place();
            let otherwise = if parser.eat_word("else") {
                parser.need(":")?;
                Some(Else { body: body(parser)?, place: parser.since(start) })
            } else {
                None
            };
            parser.skip_ends();
            Ok((cases, otherwise))
        })?;
        self.height = height;
        Ok(Switch { value, cases, otherwise, place: self.since(start) })
    }

    fn pattern(&mut self) -> Read<Pattern> {
        if let TokenKind::Word(word) = &self.token().kind {
            if word == "default" || word == "_" {
                return self.refuse(self.place(), format!("There is no `case {word}:`"), "Write `else:`");
            }
            if word == "let" && self.ahead(1).is(".") {
                return self.refuse(self.place(), "There is no `case let`", "Leave `let` out: `case .name(value):`");
            }
            if is_reserved(word) {
                let help = "Write an `if` for anything else";
                return self.refuse(self.place(), "A `switch` goes over the cases of an `enum`", help);
            }
            let after = if self.ahead(1).is(".") { &self.ahead(2).kind } else { &TokenKind::End };
            let name = if let TokenKind::Word(name) = after { name } else { word };
            let help = format!("Write `case .{name}:`");
            return self.refuse(self.place(), "A case starts with a dot", help);
        }
        self.need(".")?;
        let case = self.any_word()?;
        let holds = if self.eat("(") {
            let name = self.name()?;
            self.need(")")?;
            Some(name)
        } else {
            None
        };
        Ok(Pattern { case, holds })
    }

    pub(super) fn type_name(&mut self) -> Read<TypeName> {
        self.enter()?;
        let start = self.place();
        let ty = if self.is("(") { self.several_to_one() } else { self.one_type() };
        self.depth -= 1;
        ty.map(|ty| TypeName { place: self.since(start), ..ty })
    }

    fn several_to_one(&mut self) -> Read<TypeName> {
        let start = self.place();
        let given = self.list("(", ")", Parser::type_name)?;
        if given.is_empty() {
            return self.stop(self.since(start), "A function given as a value takes at least one value");
        }
        let is_optional = matches!(given.as_slice(), [TypeName { kind: TypeKind::Function(..), .. }]);
        if !is_optional || !self.follows("?") {
            self.need("=>")?;
            return self.function_type(given, start);
        }
        self.take();
        let kinds = given.into_iter().map(|ty| TypeKind::Optional(Box::new(ty)));
        let place = self.since(start);
        let given: Vec<TypeName> = kinds.map(|kind| TypeName { kind, place }).collect();
        if self.eat("=>") { self.function_type(given, start) } else { given.into_iter().next().ok_or(Stop) }
    }

    fn one_type(&mut self) -> Read<TypeName> {
        let start = self.place();
        let mut ty = self.simple_type()?;
        if self.follows("?") {
            self.take();
            ty = TypeName { kind: TypeKind::Optional(Box::new(ty)), place: self.since(start) };
        }
        if self.eat("=>") { self.function_type(vec![ty], start) } else { Ok(ty) }
    }

    fn function_type(&mut self, given: Vec<TypeName>, start: Place) -> Read<TypeName> {
        let result = Box::new(self.type_name()?);
        Ok(TypeName { kind: TypeKind::Function(given, result), place: self.since(start) })
    }

    fn simple_type(&mut self) -> Read<TypeName> {
        let start = self.place();
        let kind = if self.eat("[") {
            let is_dictionary = self.is_word("string") && self.ahead(1).is(":");
            if is_dictionary {
                self.take();
                self.take();
            }
            let of = Box::new(self.type_name()?);
            self.need("]")?;
            if is_dictionary { TypeKind::Dictionary(of) } else { TypeKind::List(of) }
        } else {
            let name = self.name()?;
            if self.follows(".") {
                self.take();
                TypeKind::Named { library: Some(name), name: self.name()? }
            } else {
                self.is_our_type(&name)?;
                TypeKind::Named { library: None, name }
            }
        };
        Ok(TypeName { kind, place: self.since(start) })
    }
}
