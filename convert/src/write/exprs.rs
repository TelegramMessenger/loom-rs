use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{
    Argument, ArgumentValue, BinaryOp, CodeKind, Condition, Expr, ExprKind, Name, Piece, Step, Target, UnaryOp,
};

use super::Writer;
use super::make::{self, expr, made};
use super::usual::{Usual, takes_from_a_branch};
use crate::know::ty::Ty;
use crate::know::{Use, path};
use crate::old::tree::{self, Entry, ExprKind as Old};
use crate::report::Level;
use crate::verify::UNSAID;

impl Writer<'_> {
    pub fn ty(&self, e: &tree::Expr) -> Ty {
        let ty = self.know.ty(e);
        if self.held_name(e).is_some() {
            return ty.plain().clone();
        }
        if let Old::Binary(op @ (BinaryOp::Coalesce | BinaryOp::Or), a, b) = &e.kind {
            let first = self.ty(a);
            let is_set = !first.is_optional() && !matches!(first, Ty::Unknown | Ty::Mixed);
            let is_set = is_set && *op == BinaryOp::Coalesce && !matches!(a.kind, Old::Index(..));
            if is_set || !self.ty(b).is_optional() {
                return ty.plain().clone();
            }
        }
        let through = match &e.kind {
            Old::Field { of, name, .. } => {
                let base = self.ty(of);
                let is_own = !matches!(base.plain(), Ty::List(_) | Ty::Text) || !is_call(&name.text);
                is_own && (base.is_optional() || self.field_type(&base, &name.text).is_optional())
            }
            _ => false,
        };
        if (self.know.is_held(e) || through) && ty != Ty::Unknown { Ty::optional(ty) } else { ty }
    }

    pub fn natural(&mut self, e: &tree::Expr) -> Expr {
        self.value(e, &Ty::Unknown)
    }

    pub fn value(&mut self, e: &tree::Expr, want: &Ty) -> Expr {
        if *want == Ty::Bool {
            return self.truth(e);
        }
        let usual = self.usual.take();
        if self.is_unset(e, want)
            && let Some(usual) = &usual
        {
            return Expr { place: e.place, ..self.written_usual(usual, want, e.place) };
        }
        let is_filled = takes_from_a_branch(e);
        if is_filled || (matches!(e.kind, Old::List(_)) && want.element() == Ty::Color) {
            self.usual = usual.clone();
        }
        let mut have = self.ty(e);
        let value = self.raw(e, want);
        self.usual = None;
        if is_filled
            && !want.is_optional()
            && (usual.is_some() || self.empty(want).is_some())
            && self.held_name(e).is_none()
        {
            have = have.plain().clone();
        }
        self.usual = usual;
        let value = self.fitted(value, &have, want, e);
        self.usual = None;
        value
    }

    pub fn number(&mut self, e: &tree::Expr) -> Expr {
        self.value(e, &Ty::Number)
    }

    pub fn words(&mut self, e: &tree::Expr) -> Expr {
        self.value(e, &Ty::Text)
    }

    pub fn empty(&self, ty: &Ty) -> Option<Expr> {
        Some(match ty {
            Ty::Text | Ty::Written => make::text(""),
            Ty::Int | Ty::Number | Ty::Numeric | Ty::Px => make::int(0),
            Ty::Bool => make::yes(false),
            Ty::List(_) => made(ExprKind::List(Vec::new())),
            Ty::Map(_) => made(ExprKind::Dictionary(Vec::new())),
            Ty::Color => make::dot("clear"),
            _ => return None,
        })
    }

    fn fitted(&mut self, value: Expr, have: &Ty, want: &Ty, from: &tree::Expr) -> Expr {
        let place = value.place;
        let usual = self.usual.take();
        if matches!(value.kind, ExprKind::Dot(_) | ExprKind::Color(_)) {
            return value;
        }
        match (have, want) {
            (_, Ty::Unknown | Ty::Mixed) | (Ty::Unknown | Ty::Mixed, _) | (_, Ty::Generic(_)) => value,
            (Ty::Nil, Ty::Optional(_)) => value,
            (Ty::Optional(have), Ty::Optional(want)) if self.is_same(have, want) => value,
            (have, Ty::Optional(want)) if !have.is_optional() => self.fitted(value, have, want, from),
            (Ty::Nil, want) => match usual {
                Some(usual) => self.written_usual(&usual, want, from.place),
                None => {
                    if want.is_numeric() {
                        self.look(from.place, "a number that may be nil", "nil gave nothing here, and counts as 0 now");
                    }
                    self.empty(want).unwrap_or(value)
                }
            },
            (Ty::Optional(of), want)
                if usual.is_some() && (of.plain() == want || **of == Ty::Unknown || of.is_numeric()) =>
            {
                let usual = usual.map(|usual| self.written_usual(&usual, want, from.place));
                let value = usual.map_or(value.clone(), |usual| or(value, usual));
                self.fitted(value, of, want, from)
            }
            (Ty::Optional(of), want)
                if matches!(**of, Ty::Image | Ty::Font | Ty::Declared(_) | Ty::Shape(_)) && of.plain() == want =>
            {
                let what = "this may be nil, and a value has to stand here: put it into `if let`";
                self.ask(from.place, "a value that may be nil", what);
                value
            }
            (Ty::Optional(of), want) => {
                let inner = if matches!((&**of, want), (Ty::Unknown, _)) { want } else { &**of };
                let Some(empty) = self.empty(inner) else { return value };
                if inner.is_numeric() && !ends_plainly(&value) {
                    self.look(from.place, "a number that may be nil", "nil gave nothing here, and counts as 0 now");
                }
                let value = or(value, empty);
                self.fitted(value, inner, want, from)
            }
            (Ty::Int, Ty::List(_)) if matches!(value.kind, ExprKind::Int(0)) => {
                let what = "a list that starts as 0 is an empty list now: the app gives it its rows";
                self.look(from.place, "a list that starts as a number", what);
                Expr { place, ..made(ExprKind::List(Vec::new())) }
            }
            (Ty::Int | Ty::Number | Ty::Px | Ty::Bool, Ty::Text) => {
                Expr { kind: ExprKind::Text(vec![Piece::Value(value)]), place }
            }
            (Ty::Number, Ty::Int) => match value.kind {
                ExprKind::Number(n) => Expr { place, ..make::int(n as i64) },
                _ => Expr { place, ..make::method(value, "floor", Vec::new()) },
            },
            (Ty::Text, Ty::Color) if from.text().is_some() => value,
            (Ty::Text, Ty::Color) => {
                let text = if self.know.is_also_text(from) {
                    "a text gave this color, and is shown as a text as well: have the app give the color apart"
                } else {
                    "a text gave this color: give it the type `color`, and have the app give a color"
                };
                self.ask(from.place, "a color made from a text", text);
                value
            }
            _ => value,
        }
    }

    fn ask_blank(&mut self, place: Place) {
        let what = "`\"\"` and nil were not the same, and are one value now: \
                    say what the page does where there was none at all";
        self.ask(place, "a blank that may be nil", what);
    }

    fn or_empty(&mut self, e: &tree::Expr, ty: &Ty) -> Expr {
        let value = self.raw(e, &Ty::Unknown);
        match self.empty(ty.plain()).filter(|_| ty.is_optional()) {
            Some(empty) => or(value, empty),
            None => value,
        }
    }

    fn or_nil(&mut self, e: &tree::Expr) -> Expr {
        match &e.kind {
            Old::Index(of, at) => self.index(e, of, at, true),
            _ => self.natural(e),
        }
    }

    fn unset<'e>(&self, op: BinaryOp, a: &'e tree::Expr, b: &'e tree::Expr) -> Vec<&'e tree::Expr> {
        let (for_a, for_b) = (self.ty(a).is_optional(), self.ty(b).is_optional());
        match (for_a, for_b) {
            (true, false) if !holds_for_empty(op, b, true) => Vec::new(),
            (false, true) if !holds_for_empty(op, a, false) => Vec::new(),
            _ => [(for_a, a), (for_b, b)].into_iter().filter(|(is_it, _)| *is_it).map(|(_, e)| e).collect(),
        }
    }

    fn is_same(&self, have: &Ty, want: &Ty) -> bool {
        !matches!((have, want), (Ty::Int | Ty::Number | Ty::Bool, Ty::Text) | (Ty::Number, Ty::Int))
    }

    pub fn truth(&mut self, e: &tree::Expr) -> Expr {
        let usual = self.usual.take();
        let or_what = |usual: Option<Usual>| match usual {
            Some(Usual::Is(value)) => value,
            _ => make::yes(false),
        };
        match &e.kind {
            Old::Nil => Expr { place: e.place, ..or_what(usual) },
            Old::Unary(UnaryOp::Not, of) => {
                let place = e.place;
                if let Some(value) = self.lies(of) {
                    return Expr { place, ..value };
                }
                let of = self.truth(of);
                Expr { place, ..make::not(of) }
            }
            Old::Binary(op @ (BinaryOp::And | BinaryOp::Or), a, b) => {
                let depth = self.held.len();
                let a = self.truth(a);
                let b = self.truth(b);
                self.held.truncate(depth);
                expr(ExprKind::Binary(*op, Box::new(a), Box::new(b)), e.place)
            }
            Old::Choose(condition, a, b) => {
                let condition = self.truth(condition);
                self.usual = usual.clone();
                let a = self.truth(a);
                self.usual = usual;
                let b = self.truth(b);
                choose(condition, a, b, e.place)
            }
            _ => {
                let ty = self.ty(e);
                let place = e.place;
                match ty.plain() {
                    Ty::Bool | Ty::Unknown if !ty.is_optional() => self.raw(e, &Ty::Bool),
                    Ty::Mixed => self.raw(e, &Ty::Bool),
                    _ => match self.lies(e) {
                        Some(value) => Expr { place, ..make::not(value) },
                        None => {
                            let value = self.raw(e, &Ty::Unknown);
                            let kind = match ty.is_optional() {
                                true if ty.plain() == &Ty::Bool => return or(value, or_what(usual)),
                                true => ExprKind::Binary(BinaryOp::Ne, Box::new(value), Box::new(made(ExprKind::Nil))),
                                false => {
                                    self.look(place, "a record as a condition", "a record is always true here");
                                    ExprKind::Bool(true)
                                }
                            };
                            expr(kind, place)
                        }
                    },
                }
            }
        }
    }

    fn lies(&mut self, e: &tree::Expr) -> Option<Expr> {
        let ty = self.ty(e);
        match ty.plain() {
            Ty::Text | Ty::Written | Ty::List(_) | Ty::Map(_) => {
                let plain = ty.plain().clone();
                let value = self.value(e, &plain);
                Some(make::method(value, "isEmpty", Vec::new()))
            }
            Ty::Int | Ty::Number | Ty::Px => {
                let value = if ty.is_optional() { self.or_empty(e, &ty) } else { self.value(e, &Ty::Number) };
                Some(made(ExprKind::Binary(BinaryOp::Eq, Box::new(value), Box::new(make::int(0)))))
            }
            Ty::Bool | Ty::Mixed => None,
            _ if ty.is_optional() => {
                let value = self.raw(e, &Ty::Unknown);
                Some(made(ExprKind::Binary(BinaryOp::Eq, Box::new(value), Box::new(made(ExprKind::Nil)))))
            }
            _ => None,
        }
        .map(|value| match value.kind {
            ExprKind::Binary(BinaryOp::Eq, a, b) => made(ExprKind::Binary(BinaryOp::Eq, a, b)),
            kind => made(kind),
        })
    }

    pub fn conditions(&mut self, e: &tree::Expr, changed: &[String]) -> Vec<Condition> {
        let mut parts = Vec::new();
        flat(e, &mut parts);
        let mut out: Vec<Condition> = Vec::new();
        for part in parts {
            let mut compared = None;
            if let Old::Binary(op @ (BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge), a, b) = &part.kind {
                compared = self.unset(*op, a, b).into_iter().find(|e| path(e).is_some());
            }
            let held = compared.or_else(|| self.know.holds(part));
            let held = held.and_then(|held| Some((held, path(held)?)));
            if let Some((held, path)) = held
                && !changed.contains(&path)
                && !self.held.iter().any(|(known, _)| *known == path)
            {
                let value = self.raw(held, &Ty::Unknown);
                let (name, value) = match &value.kind {
                    ExprKind::Name(name) if self.is_free(name) => (name.clone(), None),
                    _ => (self.fresh(path.rsplit('.').next().unwrap_or("value")), Some(value)),
                };
                self.held.push((path, name.clone()));
                let set = make::named(&name);
                out.push(Condition::Has { name: Name { text: name, place: held.place }, value });
                if compared.is_some() {
                    out.push(Condition::Is(self.truth(part)));
                    continue;
                }
                if !matches!(part.kind, Old::Binary(..)) {
                    match self.know.ty(held).plain() {
                        Ty::Text | Ty::List(_) | Ty::Map(_) => {
                            out.push(Condition::Is(make::not(make::method(set, "isEmpty", Vec::new()))));
                        }
                        Ty::Int | Ty::Number => {
                            let zero = Box::new(make::int(0));
                            out.push(Condition::Is(made(ExprKind::Binary(BinaryOp::Ne, Box::new(set), zero))));
                        }
                        _ => {}
                    }
                }
                continue;
            }
            let next = self.truth(part);
            match out.last_mut() {
                Some(Condition::Is(last)) => {
                    let place = Place { end: next.place.end, ..last.place };
                    let first = std::mem::replace(last, made(ExprKind::Nil));
                    *last = expr(ExprKind::Binary(BinaryOp::And, Box::new(first), Box::new(next)), place);
                }
                _ => out.push(Condition::Is(next)),
            }
        }
        out
    }

    fn is_free(&self, name: &str) -> bool {
        !self.held.iter().any(|(_, known)| known == name)
    }

    fn fresh(&self, name: &str) -> String {
        if self.is_free(name) { name.into() } else { format!("{name}Now") }
    }

    fn held_name(&self, e: &tree::Expr) -> Option<Expr> {
        let wanted = path(e)?;
        let (_, name) = self.held.iter().rev().find(|(path, _)| *path == wanted)?;
        Some(expr(ExprKind::Name(name.clone()), e.place))
    }

    pub fn raw(&mut self, e: &tree::Expr, want: &Ty) -> Expr {
        let usual = self.usual.take();
        if let Some(name) = self.held_name(e) {
            return name;
        }
        let place = e.place;
        let kind = match &e.kind {
            Old::Nil => match want {
                Ty::Color => ExprKind::Dot("clear".into()),
                _ => ExprKind::Nil,
            },
            Old::Bool(value) => ExprKind::Bool(*value),
            Old::Infinity => {
                self.ask(place, "infinity", "there is no infinity: use .fillWidth(), .fillHeight() or a real limit");
                ExprKind::Name("infinity".into())
            }
            Old::Number(n, _) if *want == Ty::Text => {
                return Expr { place, ..make::text(&loom_page::double_text(*n)) };
            }
            Old::Number(n, is_whole) => match is_whole {
                true => ExprKind::Int(*n as i64),
                false => ExprKind::Number(*n),
            },
            Old::Percent(text) => ExprKind::Percent(text.trim_end_matches('%').parse().unwrap_or(0.0)),
            Old::Pixels(n) => ExprKind::Pixels(*n),
            Old::Text(text) => return Expr { place, ..self.written(text, want, place, true) },
            Old::Case(name, None) => return Expr { place, ..self.written(&name.text, want, place, false) },
            Old::Raw(text) => ExprKind::Raw(text.clone()),
            Old::Joined(pieces) => {
                let pieces = pieces.iter().map(|piece| match piece {
                    tree::Piece::Text(text) => Piece::Text(text.clone()),
                    tree::Piece::Value(e) => Piece::Value(self.shown(e)),
                });
                ExprKind::Text(pieces.collect())
            }
            Old::Name(name) => return self.name(e, name),
            Old::Binding(name) => ExprKind::Name(name.text.clone()),
            Old::Case(name, Some(arguments)) => {
                let arguments = self.plain_arguments(arguments);
                return Expr { place, ..make::choice(&name.text, arguments) };
            }
            Old::List(items) => {
                let item = want.element();
                let values = items.iter().map(|e| {
                    self.usual = usual.clone();
                    self.value(e, &item)
                });
                ExprKind::List(values.collect())
            }
            Old::Record(entries) => return self.record(e, entries, want),
            Old::Unary(UnaryOp::Not, _) => return self.truth(e),
            Old::Unary(op, of) => ExprKind::Unary(*op, Box::new(self.number(of))),
            Old::Binary(op, a, b) => return self.binary(e, *op, (a, b), want, usual),
            Old::Choose(condition, a, b) => return self.choose(e, condition, (a, b), want, usual),
            Old::Field { of, name, optional } => return self.member(e, of, name, *optional, want),
            Old::Index(of, at) => return self.index(e, of, at, false),
            Old::Call { path, arguments } => return self.call(e, path, arguments, want),
            Old::Method { of, name, arguments } => return self.method(e, of, name, arguments, want),
            Old::Lambda(names, body) => {
                let depth = self.held.len();
                let body = self.natural(body);
                self.held.truncate(depth);
                ExprKind::Lambda { names: names.clone(), body: Box::new(body) }
            }
            Old::Await { timeout, call } => {
                let timeout = timeout.as_ref().map(|e| Box::new(self.number(e)));
                let was = std::mem::replace(&mut self.called_as, CodeKind::Async);
                let call = Box::new(self.raw(call, want));
                self.called_as = was;
                ExprKind::Await { timeout, call }
            }
        };
        expr(kind, place)
    }

    pub fn shown(&mut self, e: &tree::Expr) -> Expr {
        let ty = self.ty(e);
        if !ty.is_optional() {
            return self.natural(e);
        }
        let value = self.natural(e);
        match ty.plain() {
            Ty::Text | Ty::Written | Ty::Unknown => or(value, make::text("")),
            Ty::Int | Ty::Number => {
                let place = value.place;
                self.look(place, "a number that may be nil in a text", "nil showed as nothing, and 0 shows now");
                or(value, make::int(0))
            }
            Ty::Bool => {
                let place = value.place;
                self.look(place, "a bool that may be nil in a text", "nil showed as nothing, and false shows now");
                or(value, make::yes(false))
            }
            _ => value,
        }
    }

    pub fn written(&mut self, text: &str, want: &Ty, place: Place, is_text: bool) -> Expr {
        match want.plain() {
            Ty::Color if text.is_empty() && want.is_optional() => made(ExprKind::Nil),
            Ty::Color => self.color_text(text, place),
            Ty::Image if text.is_empty() && want.is_optional() => made(ExprKind::Nil),
            Ty::Image => self.image(text),
            Ty::Font => self.font(text),
            Ty::BuiltIn("curve") => self.curve_text(text, None).unwrap_or_else(|| {
                self.ask(place, "a curve that isn't known", &format!("no curve is called \"{text}\""));
                make::text(text)
            }),
            Ty::BuiltIn(kind) => self.chosen(kind, text, place),
            Ty::Declared(_) if self.know.is_enum(want) => make::dot(text),
            Ty::Unknown | Ty::Mixed if !is_text => make::text(text),
            _ => make::text(text),
        }
    }

    fn name(&mut self, e: &tree::Expr, name: &str) -> Expr {
        let place = e.place;
        match self.know.used(e) {
            Some(Use::Event("slot", _)) => {}
            Some(Use::Event(event, name)) => {
                let (event, name) = (*event, name.clone());
                return self.event_value(event, &name, place);
            }
            Some(Use::Slot(_)) => {}
            None if self.ty(e) == Ty::Function => {
                return expr(ExprKind::Name(self.function_name(name)), place);
            }
            None if name == "infinity" => {}
            None if let Some((_, function)) = self.project.converted_function(self.file, name) => {
                return expr(ExprKind::Name(function.name.text.clone()), place);
            }
            None => {
                self.ask(place, "a name that nothing declares", &format!("nothing on this page is called {name}"));
            }
            Some(_) => {}
        }
        expr(ExprKind::Name(self.renamed(name)), place)
    }

    fn record(&mut self, e: &tree::Expr, entries: &[Entry], want: &Ty) -> Expr {
        let place = e.place;
        let have = self.ty(e);
        let is_map = |ty: &Ty| matches!(ty.plain(), Ty::Map(_));
        if is_map(want) || is_map(&have) || entries.is_empty() && !self.know.is_record(want) {
            let of = if is_map(want) { want.element() } else { have.element() };
            let mut pairs = Vec::new();
            for entry in entries {
                match entry {
                    Entry::Field { name, value } => {
                        let key = Expr { place: name.place, ..make::text(&name.text) };
                        pairs.push((key, self.value(value, &of)));
                    }
                    Entry::Spread(e) => {
                        self.ask(
                            e.place,
                            "a spread in a dictionary",
                            "write out the entries, or let the app merge them",
                        );
                    }
                }
            }
            return expr(ExprKind::Dictionary(pairs), place);
        }
        let ty = if self.know.is_record(want) || matches!(want.plain(), Ty::BuiltIn(_)) { want.plain() } else { &have };
        let ty = ty.clone();
        if let Some(Entry::Spread(of)) = entries.first()
            && !entries[1..].iter().any(|entry| matches!(entry, Entry::Spread(_)))
        {
            let of = Box::new(self.natural(of));
            let changes = entries[1..].iter().filter_map(|entry| match entry {
                Entry::Field { name, value } => {
                    let value = self.field_value(&ty, name, value);
                    Some((self.field_s_name(&ty, name), value))
                }
                Entry::Spread(_) => None,
            });
            return expr(ExprKind::Copy { of, changes: changes.collect() }, place);
        }
        let is_span = self.is_span(&ty);
        let mut arguments = Vec::new();
        for entry in entries {
            match entry {
                Entry::Field { name, .. } if is_twice(&ty, name, entries) => {
                    self.field_s_name(&ty, name);
                }
                Entry::Field { name, value } if is_span && matches!(name.text.as_str(), "mono" | "rounded") => {
                    let design = if name.text == "mono" { "monospaced" } else { "rounded" };
                    let usual = made(ExprKind::Nil);
                    let value = match value.kind {
                        Old::Bool(true) => make::dot(design),
                        Old::Bool(false) => continue,
                        _ => choose(self.truth(value), make::dot(design), usual, value.place),
                    };
                    arguments.push(make::labelled("design", value));
                }
                Entry::Field { name, value } if is_span => {
                    let value = self.field_value(&Ty::BuiltIn("Span"), name, value);
                    let name = Name { text: super::types::span_field(&name.text).into(), place: name.place };
                    arguments.push(Argument { label: Some(name), value: ArgumentValue::Value(value) });
                }
                Entry::Field { name, value } => {
                    let value = self.field_value(&ty, name, value);
                    let name = self.field_s_name(&ty, name);
                    arguments.push(Argument { label: Some(name), value: ArgumentValue::Value(value) });
                }
                Entry::Spread(e) => {
                    self.ask(
                        e.place,
                        "a record spread in the middle",
                        "write `{ ...a, field: value }`, with one spread",
                    );
                }
            }
        }
        let name = match self.type_name(&ty).kind {
            loom_compiler::next::syntax::TypeKind::Named { library: Some(alias), name } => {
                make::member(make::named(&alias.text), &name.text)
            }
            loom_compiler::next::syntax::TypeKind::Named { name, .. } => make::named(&name.text),
            _ => make::named(super::types::UNKNOWN),
        };
        if name == make::named(super::types::UNKNOWN) {
            self.ask(place, UNSAID, "nothing says which type this record is of: write its name");
        }
        let call = make::call(name, arguments);
        expr(call.kind, place)
    }

    fn field_value(&mut self, of: &Ty, name: &Name, value: &tree::Expr) -> Expr {
        let ty = self.field_type(of, &name.text);
        self.value(value, &ty)
    }

    pub fn field_type(&self, of: &Ty, name: &str) -> Ty {
        if let Ty::Shape(fields) = of.plain()
            && let Some(record) = self.whole.records.named(self.know, self.file, fields)
            && let Some(field) = record.fields.iter().find(|field| field.name == name)
        {
            return record.kind(field);
        }
        self.know.field(of.plain(), name)
    }

    fn as_usual(&mut self, e: &tree::Expr, want: &Ty, usual: &Option<Usual>) -> Expr {
        self.usual = usual.clone();
        self.value(e, want)
    }

    fn binary(
        &mut self,
        e: &tree::Expr,
        op: BinaryOp,
        (a, b): (&tree::Expr, &tree::Expr),
        want: &Ty,
        usual: Option<Usual>,
    ) -> Expr {
        use BinaryOp::{Add, And, Coalesce, Eq, Ge, Gt, Le, Lt, Ne, Or};
        let place = e.place;
        let pair = |a: Expr, b: Expr| expr(ExprKind::Binary(op, Box::new(a), Box::new(b)), place);
        match op {
            And | Or => {
                if self.ty(e) == Ty::Bool {
                    return self.truth(e);
                }
                let ty = self.ty(a);
                let result = self.ty(e);
                let want = if *want == Ty::Unknown { &result } else { want };
                if op == Or {
                    if ty.is_optional() && self.empty(ty.plain()).is_none() {
                        let first = self.raw(a, want);
                        let second = self.as_usual(b, want, &usual);
                        return Expr { place, ..or(first, second) };
                    }
                    let condition = self.truth(a);
                    let (first, second) = (self.as_usual(a, want, &usual), self.as_usual(b, want, &usual));
                    return choose(condition, first, second, place);
                }
                let (condition, second) = (self.truth(a), self.as_usual(b, want, &usual));
                let empty = match &usual {
                    Some(usual) => self.written_usual(usual, want, place),
                    None => self.empty(want.plain()).unwrap_or_else(|| made(ExprKind::Nil)),
                };
                choose(condition, second, empty, place)
            }
            Coalesce => {
                let ty = self.ty(a);
                if let Old::Binary(BinaryOp::Div | BinaryOp::Mod, _, by) = &a.kind
                    && !matches!(by.kind, Old::Number(n, _) if n != 0.0)
                {
                    let is_zero = Box::new(self.numeric(by));
                    let is_zero = made(ExprKind::Binary(BinaryOp::Eq, is_zero, Box::new(make::int(0))));
                    let (first, second) = (self.as_usual(a, want, &usual), self.as_usual(b, want, &usual));
                    return choose(is_zero, second, first, place);
                }
                let first = match &a.kind {
                    Old::Index(of, at) => self.index(a, of, at, true),
                    Old::Binary(Coalesce | Or | And, ..) | Old::Choose(..) if ty.is_optional() => self.raw(a, &ty),
                    _ => self.raw(a, want),
                };
                let is_plain = !ty.is_optional() && ty != Ty::Unknown && !matches!(a.kind, Old::Index(..));
                if is_plain {
                    return self.fitted(first, &ty, want, a);
                }
                let result = if *want == Ty::Unknown { self.ty(e) } else { want.clone() };
                let second = self.as_usual(b, &result, &usual);
                Expr { place, ..or(first, second) }
            }
            Eq | Ne => {
                let nil = |e: &tree::Expr| matches!(e.kind, Old::Nil);
                if nil(a) || nil(b) {
                    let other = if nil(a) { b } else { a };
                    let value = self.or_nil(other);
                    return pair(value, made(ExprKind::Nil));
                }
                for (one, other) in [(a, b), (b, a)] {
                    if self.know.is_blank(one, other) {
                        if self.know.could_be_nil(one) {
                            self.ask_blank(place);
                        }
                        let value = self.natural(one);
                        return pair(value, made(ExprKind::Nil));
                    }
                }
                if [(a, b), (b, a)].iter().any(|(one, other)| other.text() == Some("") && self.know.was_nil(one)) {
                    self.ask_blank(place);
                }
                let (left, right) = (self.ty(a), self.ty(b));
                let (for_a, for_b) = (compared(&left, &right), compared(&right, &left));
                if for_a == Ty::Mixed {
                    let what = "these two never have one type: compare values of the same kind";
                    self.ask(place, "two types compared", what);
                }
                let (a, b) = (self.value(a, &for_a), self.value(b, &for_b));
                pair(a, b)
            }
            Lt | Le | Gt | Ge => {
                let (left, right) = (self.ty(a), self.ty(b));
                let unset = self.unset(op, a, b);
                let checks: Vec<Expr> = unset.into_iter().map(|e| self.or_nil(e)).collect();
                let compared = pair(self.or_empty(a, &left), self.or_empty(b, &right));
                checks.into_iter().rev().fold(compared, |all, e| {
                    let is_set = made(ExprKind::Binary(Ne, Box::new(e), Box::new(made(ExprKind::Nil))));
                    expr(ExprKind::Binary(And, Box::new(is_set), Box::new(all)), place)
                })
            }
            Add => {
                let ty = self.ty(e);
                if matches!(ty.plain(), Ty::Text | Ty::Written) {
                    return self.joined(e);
                }
                if matches!(ty.plain(), Ty::List(_)) {
                    let first = self.ty(a);
                    let is_whole = matches!(first.plain(), Ty::List(of) if of.is_known() && !of.is_optional());
                    let ty = if is_whole { first } else { ty };
                    let (a, b) = (self.value(a, ty.plain()), self.value(b, ty.plain()));
                    return pair(a, b);
                }
                let (a, b) = (self.numeric(a), self.numeric(b));
                pair(a, b)
            }
            _ => {
                let (a, b) = (self.numeric(a), self.numeric(b));
                pair(a, b)
            }
        }
    }

    pub fn numeric(&mut self, e: &tree::Expr) -> Expr {
        let ty = self.ty(e);
        let want = match ty.plain() {
            Ty::Unknown | Ty::Int | Ty::Number | Ty::Px => ty.plain().clone(),
            _ => Ty::Number,
        };
        if ty.is_optional() { self.value(e, &want) } else { self.natural(e) }
    }

    fn joined(&mut self, e: &tree::Expr) -> Expr {
        let mut parts = Vec::new();
        self.added(e, &mut parts);
        let has_words =
            parts.iter().any(|part| part.text().is_some() || !matches!(self.ty(part).plain(), Ty::Text | Ty::Written));
        if !has_words {
            let mut values: Vec<Expr> = parts.iter().map(|part| self.words(part)).collect();
            let first = values.remove(0);
            return values.into_iter().fold(first, |all, next| {
                expr(ExprKind::Binary(BinaryOp::Add, Box::new(all), Box::new(next)), e.place)
            });
        }
        let mut pieces: Vec<Piece> = Vec::new();
        for part in parts {
            let value = match &part.kind {
                Old::Text(text) => vec![Piece::Text(text.clone())],
                Old::Joined(_) => match self.natural(part).kind {
                    ExprKind::Text(pieces) => pieces,
                    kind => vec![Piece::Value(made(kind))],
                },
                _ => vec![Piece::Value(self.shown(part))],
            };
            for piece in value {
                match (pieces.last_mut(), piece) {
                    (Some(Piece::Text(last)), Piece::Text(next)) => last.push_str(&next),
                    (_, piece) => pieces.push(piece),
                }
            }
        }
        expr(ExprKind::Text(pieces), e.place)
    }

    fn added<'e>(&self, e: &'e tree::Expr, parts: &mut Vec<&'e tree::Expr>) {
        match &e.kind {
            Old::Binary(BinaryOp::Add, a, b) if matches!(self.ty(e).plain(), Ty::Text | Ty::Written) => {
                self.added(a, parts);
                self.added(b, parts);
            }
            _ => parts.push(e),
        }
    }

    fn choose(
        &mut self,
        e: &tree::Expr,
        condition: &tree::Expr,
        (a, b): (&tree::Expr, &tree::Expr),
        want: &Ty,
        usual: Option<Usual>,
    ) -> Expr {
        let place = e.place;
        let result = self.ty(e);
        let want = match (want, result.plain()) {
            (Ty::Unknown, Ty::Unknown | Ty::Mixed) => want.clone(),
            (Ty::Unknown, _) => result.clone(),
            _ => want.clone(),
        };
        let (tested, set, unset) = match &condition.kind {
            Old::Binary(BinaryOp::Eq, value, nil) if matches!(nil.kind, Old::Nil) => (Some(&**value), b, a),
            _ => (self.know.holds(condition), a, b),
        };
        if let Some(tested) = tested
            && let Some(tested) = path(tested)
            && let Some(chain) = path(set)
            && (chain == tested || chain.starts_with(&format!("{tested}.")))
            && !matches!(self.ty(set).plain(), Ty::Bool)
            && self.held_name(set).is_none()
        {
            let first = self.optional_chain(set, &tested);
            if matches!(unset.kind, Old::Nil) && usual.is_none() {
                return Expr { place, ..first };
            }
            let second = self.as_usual(unset, &want, &usual);
            return Expr { place, ..or(first, second) };
        }
        let condition = self.truth(condition);
        let (a, b) = (self.as_usual(a, &want, &usual), self.as_usual(b, &want, &usual));
        choose(condition, a, b, place)
    }

    fn optional_chain(&mut self, e: &tree::Expr, tested: &str) -> Expr {
        match &e.kind {
            Old::Field { of, name, .. } if path(e).as_deref() != Some(tested) => {
                let of = self.optional_chain(of, tested);
                expr(ExprKind::Member { of: Box::new(of), name: name.clone(), optional: true }, e.place)
            }
            _ => self.raw(e, &Ty::Unknown),
        }
    }

    fn member(&mut self, e: &tree::Expr, of: &tree::Expr, name: &Name, optional: bool, want: &Ty) -> Expr {
        let place = e.place;
        if of.name() == Some("env") && name.text == "rtl" {
            return Expr { place, ..make::member(make::named("env"), "rightToLeft") };
        }
        match self.know.used(of) {
            Some(Use::Type(id)) => {
                let ty = Ty::Declared(*id);
                if want.plain() == &ty {
                    return expr(ExprKind::Dot(name.text.clone()), place);
                }
                return expr(make::member(self.type_base(*id), &name.text).kind, place);
            }
            Some(Use::File(_)) => {
                let base = make::named(of.name().unwrap_or_default());
                return expr(make::member(base, &name.text).kind, place);
            }
            _ => {}
        }
        let ty = self.ty(of);
        if let (Ty::List(_) | Ty::Text | Ty::Written, "count" | "isEmpty" | "first" | "last" | "upper" | "lower") =
            (ty.plain(), name.text.as_str())
        {
            let plain = ty.plain().clone();
            let base = self.value(of, &plain);
            return expr(make::method(base, &name.text, Vec::new()).kind, place);
        }
        let spanned = self.is_span(&ty).then(|| Name { text: super::types::span_field(&name.text).into(), ..*name });
        let renamed = self.field_s_name(&ty, name);
        let name = spanned.as_ref().unwrap_or(&renamed);
        let base = match &of.kind {
            Old::Index(list, at) if optional => self.index(of, list, at, true),
            _ => self.raw(of, &Ty::Unknown),
        };
        if let Ty::Map(_) = ty.plain() {
            let key = make::text(&name.text);
            return expr(ExprKind::Index { of: Box::new(base), at: Box::new(key) }, place);
        }
        if matches!(ty.plain(), Ty::Shape(_) | Ty::Declared(_)) && self.field_type(&ty, &name.text) == Ty::Unknown {
            let is_new = matches!(ty.plain(), Ty::Shape(fields) if self.whole.records.named(self.know, self.file, fields).is_some_and(|record| record.file == self.file));
            if is_new {
                self.unsaid.entry(name.text.to_string()).or_insert(name.place);
            } else {
                let what = format!("nothing says what type {} has", name.text);
                self.ask(name.place, "a type that nothing says", &what);
            }
        }
        let optional = ty.is_optional() || (optional && !self.know.is_held(of) && ty == Ty::Unknown);
        expr(ExprKind::Member { of: Box::new(base), name: name.clone(), optional }, place)
    }

    pub fn index(&mut self, e: &tree::Expr, of: &tree::Expr, at: &tree::Expr, may_miss: bool) -> Expr {
        let place = e.place;
        let list = self.ty(of);
        let base = match list.plain() {
            ty @ (Ty::List(_) | Ty::Map(_)) => {
                let ty = ty.clone();
                self.value(of, &ty)
            }
            _ => self.raw(of, &Ty::Unknown),
        };
        match list.plain() {
            Ty::Map(_) => {
                let key = self.words(at);
                expr(ExprKind::Index { of: Box::new(base), at: Box::new(key) }, place)
            }
            Ty::Text | Ty::Written => {
                let from = self.value(at, &Ty::Int);
                let to = match &from.kind {
                    ExprKind::Int(n) => make::int(n + 1),
                    _ => made(ExprKind::Binary(BinaryOp::Add, Box::new(from.clone()), Box::new(make::int(1)))),
                };
                expr(make::method(base, "substring", vec![from, to]).kind, place)
            }
            _ => {
                let key = if self.ty(at).plain() == &Ty::Text { self.words(at) } else { self.value(at, &Ty::Int) };
                if may_miss {
                    return expr(make::method(base, "at", vec![key]).kind, place);
                }
                if !self.is_position(at) {
                    let what =
                        "an index outside the list stops the page now, where it gave nil: check it, or use .at(i)";
                    self.tell(place, Level::Check, "an index that may be outside its list", what);
                }
                expr(ExprKind::Index { of: Box::new(base), at: Box::new(key) }, place)
            }
        }
    }

    fn is_position(&self, at: &tree::Expr) -> bool {
        use crate::know::SlotKind;
        match self.know.used(at) {
            Some(Use::Slot(slot)) => matches!(self.know.slots[*slot].kind, SlotKind::Index | SlotKind::Item),
            _ => false,
        }
    }

    pub fn target(&mut self, e: &tree::Expr) -> Option<Target> {
        let place = e.place;
        match &e.kind {
            Old::Binding(name) => {
                let name = Name { text: self.renamed(&name.text), place: name.place };
                Some(Target { name, steps: Vec::new(), place })
            }
            Old::Name(name) => {
                Some(Target { name: Name { text: self.renamed(name), place }, steps: Vec::new(), place })
            }
            Old::Field { of, name, .. } => {
                let mut target = self.target(of)?;
                let is_map = matches!(self.ty(of).plain(), Ty::Map(_));
                let field = |it: &mut Self| Step::Field(it.field_s_name(&it.ty(of), name));
                target.steps.push(if is_map { Step::At(make::text(&name.text)) } else { field(self) });
                Some(Target { place, ..target })
            }
            Old::Index(of, at) => {
                let mut target = self.target(of)?;
                let at = self.natural(at);
                target.steps.push(Step::At(at));
                Some(Target { place, ..target })
            }
            _ => None,
        }
    }
}

fn is_call(name: &str) -> bool {
    matches!(name, "count" | "isEmpty" | "first" | "last" | "upper" | "lower")
}

fn compared(own: &Ty, other: &Ty) -> Ty {
    use Ty::{Bool, Color, Date, Int, Number, Px, Text, Unknown, Written};
    match (own.plain(), other.plain()) {
        (Unknown | Ty::Mixed | Ty::Nil, _) | (_, Unknown | Ty::Mixed | Ty::Nil) => Unknown,
        (Written | Text, Ty::Declared(id)) => Ty::Declared(*id),
        (Ty::Declared(a), Ty::Declared(b)) if a == b && !own.is_optional() => Ty::Declared(*a),
        (Written | Text, Color) => Color,
        (Written | Text, Ty::Image) => Ty::Image,
        (Int | Number | Px, Text | Written) => Ty::Mixed,
        (Text | Written, Int | Number | Px) => Ty::Mixed,
        (Bool, Text | Written | Int | Number) | (Text | Written | Int | Number, Bool | Date) => Ty::Mixed,
        _ => Unknown,
    }
}

fn ends_plainly(e: &Expr) -> bool {
    let ExprKind::Binary(BinaryOp::Coalesce, _, last) = &e.kind else { return false };
    match &last.kind {
        ExprKind::Text(pieces) => pieces.iter().all(|piece| matches!(piece, Piece::Text(_))),
        ExprKind::Binary(..) => ends_plainly(last),
        kind => matches!(
            kind,
            ExprKind::Int(_)
                | ExprKind::Number(_)
                | ExprKind::Bool(_)
                | ExprKind::List(_)
                | ExprKind::Dictionary(_)
                | ExprKind::Dot(_)
                | ExprKind::Color(_)
        ),
    }
}

fn holds_for_empty(op: BinaryOp, other: &tree::Expr, is_first: bool) -> bool {
    let order = match &other.kind {
        Old::Number(n, _) => 0.0_f64.partial_cmp(n),
        Old::Text(text) => Some("".cmp(text.as_str())),
        _ => None,
    };
    let Some(order) = order.map(|order| if is_first { order } else { order.reverse() }) else { return true };
    match op {
        BinaryOp::Lt => order.is_lt(),
        BinaryOp::Le => order.is_le(),
        BinaryOp::Gt => order.is_gt(),
        _ => order.is_ge(),
    }
}

pub fn or(first: Expr, second: Expr) -> Expr {
    if ends_plainly(&first) {
        return first;
    }
    let place = first.place;
    expr(ExprKind::Binary(BinaryOp::Coalesce, Box::new(first), Box::new(second)), place)
}

pub fn choose(condition: Expr, then: Expr, otherwise: Expr, place: Place) -> Expr {
    let kind =
        ExprKind::Choose { condition: Box::new(condition), then: Box::new(then), otherwise: Box::new(otherwise) };
    expr(kind, place)
}

fn flat<'e>(e: &'e tree::Expr, parts: &mut Vec<&'e tree::Expr>) {
    match &e.kind {
        Old::Binary(BinaryOp::And, a, b) => {
            flat(a, parts);
            flat(b, parts);
        }
        _ => parts.push(e),
    }
}

fn is_twice(ty: &Ty, name: &Name, entries: &[Entry]) -> bool {
    let new = super::types::field_s_name(ty, &name.text);
    let mut names = entries.iter().filter_map(|entry| match entry {
        Entry::Field { name, .. } => Some(name),
        Entry::Spread(_) => None,
    });
    new == name.text && names.any(|other| other.text != new && super::types::field_s_name(ty, &other.text) == new)
}
