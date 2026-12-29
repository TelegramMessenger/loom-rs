use loom_compiler::libraries::FunctionKind;
use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{
    Argument, ArgumentValue, BinaryOp, Case, CodeKind, Else, Expr, ExprKind, Name, Pattern, Switch,
};

use super::Writer;
use super::make::{self, expr, made};
use crate::know::ty::Ty;
use crate::know::{DeclaredShape, Owner, is_together, matched_by, matched_names, plain_name};
use crate::old::tree::{self, ExprKind as Old};
use crate::report::Level;

const APPS: &[&str] = &[
    "jsonParse",
    "jsonEncode",
    "jsonDecode",
    "regexMatches",
    "regexExtract",
    "regexFindAll",
    "sha256",
    "uuid",
    "base64",
    "base64Decode",
    "hex",
    "format",
    "dateParse",
    "dateFormat",
    "dateDayRange",
    "plural",
    "text.withoutEmoji",
    "time.tzOffset",
];

const GONE: &[(&str, &str)] = &[
    ("p2d", "physics left the language"),
    ("g3d", "3D left the language"),
    ("audio", "sound is the app's: make it an extern action"),
    ("haptic", "haptics are the app's: make it an extern action"),
    ("events", "write an event of the page's, or an extern action"),
    ("journal", "use the tools to follow a page"),
];

impl<'a> Writer<'a> {
    pub fn plain_arguments(&mut self, arguments: &[tree::Argument]) -> Vec<Argument> {
        let given = arguments.iter().filter_map(|argument| {
            let value = ArgumentValue::Value(self.natural(argument.expr()?));
            Some(Argument { label: argument.label.clone(), value })
        });
        given.collect()
    }

    pub fn call(&mut self, e: &tree::Expr, path: &[Name], arguments: &[tree::Argument], want: &Ty) -> Expr {
        let place = e.place;
        if let Some((id, case)) = self.know.constructed(self.file, path) {
            let DeclaredShape::Enum(cases) = &self.know.declared[id].shape else { return self.natural(e) };
            let holds = cases.iter().find(|(name, _)| name == case).and_then(|(_, ty)| ty.clone()).unwrap_or_default();
            let given = arguments.iter().filter_map(tree::Argument::expr);
            let given: Vec<Expr> = given.map(|e| self.value(e, &holds)).collect();
            let is_told = want.plain() == &Ty::Declared(id);
            let base = if is_told { make::dot(case) } else { make::member(self.type_base(id), case) };
            let value =
                if given.is_empty() { base } else { make::call(base, given.into_iter().map(make::plain).collect()) };
            return expr(value.kind, place);
        }
        if let Some((file, function)) = self.know.called_from(self.file, path) {
            let mut given = self.arguments_for(&function.parameters, arguments);
            given.extend(self.states_for(&Owner::Function(file, function.name.text.clone())));
            let of = match path {
                [alias, name] => {
                    let name = Name { text: self.function_name(&name.text), place: name.place };
                    let place = name.place;
                    let of = Box::new(self.first_name(alias));
                    expr(ExprKind::Member { of, name, optional: false }, place)
                }
                _ => self.called_name(&path[0]),
            };
            return expr(ExprKind::Call { of: Box::new(of), arguments: given }, place);
        }
        if let Some((file, function)) = self.project.converted_from(self.file, path) {
            let names = function.parameters.iter().map(|parameter| &*parameter.name.text);
            let matched = matched_by(names, arguments);
            let mut given = Vec::new();
            for argument in arguments {
                let Some(e) = argument.expr() else { continue };
                let at = matched.iter().position(|given| given.is_some_and(|given| std::ptr::eq(given, argument)));
                let want = at.map(|at| self.know.written(file, &function.parameters[at].ty, &function.generics));
                let value = ArgumentValue::Value(self.value(e, &want.unwrap_or_default()));
                given.push(Argument { label: argument.label.clone(), value });
            }
            given.extend(self.needed_states(&function.parameters, &matched));
            let name = Name { place: path.last().map_or(place, |name| name.place), ..function.name.clone() };
            let of = match path {
                [alias, _] => {
                    let of = Box::new(self.first_name(alias));
                    expr(ExprKind::Member { of, name, optional: false }, place)
                }
                _ => expr(ExprKind::Name(name.text), name.place),
            };
            return expr(ExprKind::Call { of: Box::new(of), arguments: given }, place);
        }
        let given: Vec<&tree::Expr> = arguments.iter().filter_map(tree::Argument::expr).collect();
        let name = path.iter().map(|name| name.text.as_str()).collect::<Vec<_>>().join(".");
        let value = self.built_in(e, &name, &given, arguments, want);
        Expr { place, ..value }
    }

    fn first_name(&self, name: &Name) -> Expr {
        expr(ExprKind::Name(self.renamed(&name.text)), name.place)
    }

    fn called_name(&self, name: &Name) -> Expr {
        expr(ExprKind::Name(self.function_name(&name.text)), name.place)
    }

    pub fn method(
        &mut self,
        e: &tree::Expr,
        of: &tree::Expr,
        name: &Name,
        arguments: &[tree::Argument],
        want: &Ty,
    ) -> Expr {
        let given: Vec<&tree::Expr> =
            std::iter::once(of).chain(arguments.iter().filter_map(tree::Argument::expr)).collect();
        if let Some((file, function)) = self.know.called_from(self.file, std::slice::from_ref(name)) {
            let mut values: Vec<Argument> = Vec::new();
            for (parameter, e) in function.parameters.iter().zip(&given) {
                let want = self.slot_type(&parameter.name);
                values.push(make::plain(self.value(e, &want)));
            }
            values.extend(self.states_for(&Owner::Function(file, function.name.text.clone())));
            return expr(make::call(self.called_name(name), values).kind, e.place);
        }
        let value = self.built_in(e, &name.text, &given, arguments, want);
        Expr { place: e.place, ..value }
    }

    pub fn arguments_for(&mut self, parameters: &[tree::Parameter], arguments: &[tree::Argument]) -> Vec<Argument> {
        let mut out = Vec::new();
        let matched = matched_names(parameters, arguments);
        for argument in arguments {
            let at = matched.iter().position(|given| given.is_some_and(|given| std::ptr::eq(given, argument)));
            let want = at.map(|at| self.slot_type(&parameters[at].name)).unwrap_or_default();
            let Some(e) = argument.expr() else { continue };
            out.push(Argument { label: argument.label.clone(), value: ArgumentValue::Value(self.value(e, &want)) });
        }
        out
    }

    fn list(&mut self, e: &tree::Expr) -> Expr {
        match self.ty(e).plain().clone() {
            Ty::Unknown => self.natural(e),
            Ty::Int | Ty::Number => {
                let count = self.value(e, &Ty::Int);
                make::function("range", vec![count])
            }
            ty => self.value(e, &ty),
        }
    }

    fn each(&mut self, e: &tree::Expr, item: &Ty, want: &Ty, is_plain: bool) -> Expr {
        match &e.kind {
            Old::Lambda(names, body) => {
                let depth = self.held.len();
                let ty = self.ty(body);
                let is_summed = is_plain && ty.is_optional() && ty.plain().is_numeric();
                let body = self.value(body, if is_summed { ty.plain() } else { want });
                self.held.truncate(depth);
                let names = if names.is_empty() { vec![make::name("item")] } else { names.clone() };
                expr(ExprKind::Lambda { names, body: Box::new(body) }, e.place)
            }
            Old::Text(field) => {
                let ty = self.field_type(item, field);
                let body = Expr { place: Place::default(), ..make::member(make::named("item"), field) };
                let body = match (want, &ty) {
                    (Ty::Bool, Ty::Bool) | (Ty::Unknown, _) => body,
                    (Ty::Bool, _) if ty.is_optional() => {
                        made(ExprKind::Binary(BinaryOp::Ne, Box::new(body), Box::new(made(ExprKind::Nil))))
                    }
                    _ => body,
                };
                expr(ExprKind::Lambda { names: vec![make::name("item")], body: Box::new(body) }, e.place)
            }
            _ => self.natural(e),
        }
    }

    fn built_in(
        &mut self,
        e: &tree::Expr,
        name: &str,
        given: &[&tree::Expr],
        arguments: &[tree::Argument],
        want: &Ty,
    ) -> Expr {
        let place = e.place;
        let name = plain_name(name);
        let is_each = given.get(1).is_some_and(|e| matches!(e.kind, Old::Lambda(..) | Old::Text(_)));
        let Some(first) = given.first().copied() else { return self.without_arguments(e, name, want) };
        let of = self.ty(first);
        let item = if of.is_numeric() { Ty::Int } else { of.element() };
        match name {
            "map" | "filter" | "sortBy" | "any" | "all" | "find" | "findIndex" | "minBy" | "maxBy" | "groupBy"
            | "sum" | "count" | "first"
                if given.len() > 1
                    && !is_together(name, given)
                    && (is_each || !matches!(name, "sum" | "count" | "first")) =>
            {
                let wanted = match name {
                    "filter" | "any" | "all" | "find" | "findIndex" | "count" | "first" => Ty::Bool,
                    "groupBy" => Ty::Text,
                    "map" if want.element() != Ty::Unknown => want.element(),
                    _ => Ty::Unknown,
                };
                let list = self.list(first);
                let is_plain = matches!(name, "sortBy" | "minBy" | "maxBy" | "sum");
                let each = self.each(given[1], &item, &wanted, is_plain);
                make::method(list, if name == "first" { "find" } else { name }, vec![each])
            }
            "reduce" if given.len() == 3 => {
                let list = self.list(first);
                let made = self.ty(e);
                let start = self.value(given[1], &made);
                let each = self.each(given[2], &item, &made, false);
                make::method(list, "reduce", vec![start, each])
            }
            "count" => match of.plain() {
                Ty::Int | Ty::Number | Ty::Bool => make::int(0),
                _ => {
                    let list = self.list(first);
                    make::method(list, "count", Vec::new())
                }
            },
            "isEmpty" => match of.plain() {
                Ty::Text | Ty::Written | Ty::List(_) | Ty::Map(_) | Ty::Unknown => {
                    let list = self.list(first);
                    make::method(list, "isEmpty", Vec::new())
                }
                _ => {
                    let truth = self.truth(first);
                    make::not(truth)
                }
            },
            "sort" if given.len() > 1 => {
                let list = self.list(first);
                let Some(by) = given[1].text() else {
                    self.ask(place, "a field named by a value", "write .sortBy(item => item.field)");
                    return make::method(list, "sort", Vec::new());
                };
                let one = make::named("item");
                let is_case = matches!(by, "upper" | "lower") && matches!(item.plain(), Ty::Text | Ty::Written);
                let body = if is_case { make::method(one, by, Vec::new()) } else { make::member(one, by) };
                let each = made(ExprKind::Lambda { names: vec![make::name("item")], body: Box::new(body) });
                make::method(list, "sortBy", vec![each])
            }
            "first" | "last" | "reverse" | "unique" | "sort" | "keys" => {
                let list = self.list(first);
                make::method(list, name, Vec::new())
            }
            "sum" => {
                let list = self.list(first);
                make::method(list, "sum", Vec::new())
            }
            "slice" | "chunk" => {
                let list = self.list(first);
                let rest = given[1..].iter().map(|e| self.value(e, &Ty::Int)).collect();
                make::method(list, name, rest)
            }
            "zip" => {
                let (a, b) = (self.list(first), given.get(1).map(|e| self.list(e)));
                let ty = self.ty(e).element();
                if ty == Ty::Mixed || ty.element() == Ty::Mixed {
                    let what =
                        "zip takes two lists of one type: use `for item, i in …` and read the second list with i";
                    self.ask(place, "zip of two types", what);
                }
                make::method(a, "zip", b.into_iter().collect())
            }
            "range" => {
                let given = given.iter().map(|e| self.value(e, &Ty::Int)).collect();
                make::function("range", given)
            }
            "filterEq" if given.len() == 3 => {
                let list = self.list(first);
                let Some(field) = given[1].text() else {
                    self.ask(place, "a field named by a value", "write .filter(item => item.field == value)");
                    return make::method(list, "filter", Vec::new());
                };
                let ty = self.field_type(&item, field);
                let value = self.value(given[2], &ty);
                let left = make::member(make::named("item"), field);
                let body = made(ExprKind::Binary(BinaryOp::Eq, Box::new(left), Box::new(value)));
                let each = made(ExprKind::Lambda { names: vec![make::name("item")], body: Box::new(body) });
                make::method(list, "filter", vec![each])
            }
            "removeAt" if given.len() == 2 => {
                let list = self.list(first);
                let at = self.value(given[1], &Ty::Int);
                let body = made(ExprKind::Binary(BinaryOp::Ne, Box::new(make::named("i")), Box::new(at)));
                let names = vec![make::name("item"), make::name("i")];
                make::method(list, "filter", vec![made(ExprKind::Lambda { names, body: Box::new(body) })])
            }
            "contains" if given.len() == 2 => {
                if let Some(held) = self.key_held(first, given[1]).or_else(|| self.held_key(first, given[1])) {
                    return held;
                }
                let list = self.list(first);
                let item = match of.plain() {
                    Ty::Text | Ty::Written | Ty::Map(_) => self.words(given[1]),
                    _ => self.value(given[1], &item),
                };
                make::method(list, "contains", vec![item])
            }
            "indexOf" if given.len() >= 2 => {
                let list = self.list(first);
                let item = if of.plain() == &Ty::Text { Ty::Text } else { item };
                let mut rest = vec![self.value(given[1], &item)];
                rest.extend(given[2..].iter().map(|e| self.value(e, &Ty::Int)));
                make::method(list, "indexOf", rest)
            }
            "str" => {
                let ty = self.ty(first);
                if matches!(ty.plain(), Ty::Text | Ty::Written) {
                    return self.words(first);
                }
                let shown = self.shown(first);
                made(ExprKind::Text(vec![loom_compiler::next::syntax::Piece::Value(shown)]))
            }
            "upper" | "lower" | "trim" | "utf16" | "startsWith" | "endsWith" | "split" | "replace" => {
                let text = self.words(first);
                let rest = given[1..].iter().map(|e| self.words(e)).collect();
                make::method(text, name, rest)
            }
            "substring" => {
                let text = self.words(first);
                let rest = given[1..].iter().map(|e| self.value(e, &Ty::Int)).collect();
                make::method(text, name, rest)
            }
            "padStart" | "padEnd" => {
                let text = self.words(first);
                let mut rest: Vec<Expr> = given.get(1).map(|e| self.value(e, &Ty::Int)).into_iter().collect();
                rest.extend(given.get(2).map(|e| self.words(e)));
                make::method(text, name, rest)
            }
            "join" => {
                let list = match of.element() {
                    Ty::Text | Ty::Written | Ty::Unknown => self.list(first),
                    _ => {
                        let list = self.list(first);
                        let shown =
                            made(ExprKind::Text(vec![loom_compiler::next::syntax::Piece::Value(make::named("item"))]));
                        let each = made(ExprKind::Lambda { names: vec![make::name("item")], body: Box::new(shown) });
                        make::method(list, "map", vec![each])
                    }
                };
                let rest = given[1..].iter().map(|e| self.words(e)).collect();
                make::method(list, "join", rest)
            }
            "abs" | "round" | "floor" | "ceil" | "sin" | "cos" | "tan" | "atan2" | "sqrt" | "pow" | "clamp" => {
                let given = given.iter().map(|e| self.numeric(e)).collect();
                make::function(name, given)
            }
            "min" | "max" => match (given, of.plain()) {
                ([list], Ty::List(_)) => {
                    let list = self.list(list);
                    make::method(list, name, Vec::new())
                }
                _ => {
                    let given = given.iter().map(|e| self.numeric(e)).collect();
                    make::function(name, given)
                }
            },
            "fixed" => {
                let n = self.numeric(first);
                let digits = given.get(1).map_or_else(|| make::int(0), |e| self.value(e, &Ty::Int));
                make::function("fixed", vec![n, digits])
            }
            "random" => {
                let given = given.iter().map(|e| self.value(e, &Ty::Int)).collect();
                make::function("random", given)
            }
            "color" => self.color_call(given, place),
            "hsl" => {
                let mut values: Vec<Expr> = given.iter().map(|e| self.number(e)).collect();
                let opacity = (values.len() > 3).then(|| values.remove(3));
                for part in values.iter_mut().skip(1) {
                    *part = match part.kind {
                        ExprKind::Int(n) => make::number(n as f64 / 100.0),
                        ExprKind::Number(n) => make::number(n / 100.0),
                        _ => made(ExprKind::Binary(BinaryOp::Div, Box::new(part.clone()), Box::new(make::int(100)))),
                    };
                }
                let arguments = ["h", "s", "l"].iter().zip(values).map(|(label, value)| make::labelled(label, value));
                let color = make::call(make::named("color"), arguments.collect());
                match opacity {
                    Some(opacity) => make::method(color, "opacity", vec![opacity]),
                    None => color,
                }
            }
            "l10n" | "l10nPlural" => self.l10n(name, given),
            "parseInt" => {
                let text = self.words(first);
                make::function("int", vec![text])
            }
            "parseDouble" => {
                let text = self.words(first);
                make::function("number", vec![text])
            }
            "compact" => {
                let n = self.numeric(first);
                make::function("format.compact", vec![n])
            }
            "mergeRecord" if given.len() == 2 => match &given[1].kind {
                Old::Record(entries) => {
                    let of = Box::new(self.natural(first));
                    let ty = self.ty(first);
                    let mut changes = Vec::new();
                    for entry in entries {
                        let tree::Entry::Field { name, value } = entry else { continue };
                        let want = self.field_type(&ty, &name.text);
                        changes.push((name.clone(), self.value(value, &want)));
                    }
                    made(ExprKind::Copy { of, changes })
                }
                _ => {
                    self.ask(place, "two records merged", "write { ...a, field: b.field } with the fields that change");
                    self.natural(first)
                }
            },
            "match" => self.matched(given, want, place),
            "format.date"
            | "format.relativeDate"
            | "format.number"
            | "format.percent"
            | "format.currency"
            | "format.duration"
            | "format.fileSize"
            | "text.digits"
            | "text.number" => self.formatted(name, given, place),
            "time.dateParts" => {
                let mut arguments = vec![make::plain(self.natural(first))];
                if let Some(utc) = given.get(1) {
                    arguments.push(make::labelled("utc", self.truth(utc)));
                }
                make::call(make::dotted("time.parts"), arguments)
            }
            "time.sleep" => {
                let seconds = self.seconds(first);
                make::function("sleep", vec![seconds])
            }
            "time.tick" | "time.now" | "time.frame" => self.source(name, given, arguments),
            "scroll.to" | "scroll.toOffset" | "scroll.toRow" => self.scroll(name, given, arguments, place),
            "ui.focus" => {
                if given.len() > 1 {
                    self.look(
                        place,
                        "an option of ui.focus",
                        "ui.focus takes no options yet: what it selected is left out",
                    );
                }
                let id = self.words(first);
                make::function("ui.focus", vec![id])
            }
            "all" | "race" if matches!(e.kind, Old::Call { .. }) => {
                let is_sleep = |e: &&tree::Expr| {
                    matches!(&e.kind, Old::Call { path, .. }
                            if path.len() == 2 && path[0].text == "time" && path[1].text == "sleep")
                };
                if given.iter().any(is_sleep) {
                    let what = format!(
                        "a sleep that ended first in {name} gave true, and gives nil now: check what is done with the answer"
                    );
                    self.ask(place, "a sleep in a race", &what);
                }
                let given = given.iter().map(|e| self.natural(e)).collect();
                make::function(name, given)
            }
            _ => self.library(e, name, given, arguments, want),
        }
    }

    fn held_key(&mut self, of: &tree::Expr, key: &tree::Expr) -> Option<Expr> {
        let key = key.text()?;
        let ty = self.ty(of);
        if !self.know.is_record(&ty) {
            return None;
        }
        let field = Box::new(make::member(self.raw(of, &Ty::Unknown), key));
        Some(made(ExprKind::Binary(BinaryOp::Ne, field, Box::new(made(ExprKind::Nil)))))
    }

    fn without_arguments(&mut self, e: &tree::Expr, name: &str, want: &Ty) -> Expr {
        match name {
            "motion.reduced" => {
                return make::member(make::named("env"), "reducedMotion");
            }
            "time.now" | "time.frame" => return make::call(make::dotted(name), Vec::new()),
            "ui.returnFocus" => return make::call(make::dotted("ui.unfocus"), Vec::new()),
            _ => {}
        }
        self.library(e, name, &[], &[], want)
    }

    fn color_call(&mut self, given: &[&tree::Expr], place: Place) -> Expr {
        let is_color = |writer: &Self, e: &tree::Expr| {
            matches!(writer.ty(e).plain(), Ty::Text | Ty::Written | Ty::Color) || e.text().is_some()
        };
        let mut color = self.value(given[0], &Ty::Color);
        let mut rest = &given[1..];
        if let Some(dark) = rest.first()
            && (is_color(self, dark) || rest.len() == 2)
        {
            let dark = self.value(dark, &Ty::Color);
            let arguments = vec![make::labelled("light", color), make::labelled("dark", dark)];
            color = make::call(make::named("color"), arguments);
            rest = &rest[1..];
        }
        if let Some(opacity) = rest.first() {
            let opacity = self.number(opacity);
            color = make::method(color, "opacity", vec![opacity]);
        }
        Expr { place, ..color }
    }

    fn l10n(&mut self, name: &str, given: &[&tree::Expr]) -> Expr {
        let mut arguments = Vec::new();
        for (i, e) in given.iter().enumerate() {
            let value = match self.ty(e).plain() {
                Ty::Int | Ty::Number if i > 0 => self.numeric(e),
                _ => self.words(e),
            };
            match (name, i) {
                ("l10nPlural", 1) => arguments.push(make::labelled("count", value)),
                _ => arguments.push(make::plain(value)),
            }
        }
        if let Some(key) = given.first().and_then(|e| e.text()) {
            self.strings.insert(key.into());
        }
        make::call(make::named("l10n"), arguments)
    }

    fn formatted(&mut self, name: &str, given: &[&tree::Expr], place: Place) -> Expr {
        let mut values = Vec::new();
        for (i, e) in given.iter().enumerate() {
            values.push(match (name, i) {
                ("format.date" | "format.relativeDate", 0) | ("format.relativeDate", 1) => self.natural(e),
                ("format.date" | "format.duration", 1) => {
                    let kind = if name == "format.date" { "DateStyle" } else { "DurationStyle" };
                    match &e.kind {
                        Old::Text(text) => self.chosen(kind, text, place),
                        Old::Case(case, None) => self.chosen(kind, &case.text, place),
                        _ => self.natural(e),
                    }
                }
                ("text.digits" | "text.number", _) | ("format.currency", 1) => self.words(e),
                (_, 1) => self.value(e, &Ty::Int),
                ("format.currency" | "format.fileSize", _) => self.value(e, &Ty::Int),
                _ => self.number(e),
            });
        }
        if name == "format.date" && matches!(self.ty(given[0]).plain(), Ty::Int | Ty::Number) {
            self.ask(place, "a date that is a number", "a date is of type `date` now: give the state that type");
        }
        make::function(name, values)
    }

    fn seconds(&mut self, e: &tree::Expr) -> Expr {
        match &e.kind {
            Old::Number(n, _) => make::number(n / 1000.0),
            _ => {
                let n = self.number(e);
                made(ExprKind::Binary(BinaryOp::Div, Box::new(n), Box::new(make::int(1000))))
            }
        }
    }

    fn source(&mut self, name: &str, given: &[&tree::Expr], arguments: &[tree::Argument]) -> Expr {
        const TICK: &[&str] = &["intervalMs", "limit", "restart", "running"];
        const NOW: &[&str] = &["intervalMs", "running"];
        const FRAME: &[&str] = &["maxFps", "restart", "running"];
        let names = match name {
            "time.tick" => TICK,
            "time.now" => NOW,
            _ => FRAME,
        };
        let mut out = Vec::new();
        for (i, e) in given.iter().enumerate() {
            let label = arguments.get(i).and_then(|argument| argument.label.as_ref()).map(|name| name.text.as_str());
            let argument = match label.unwrap_or(names.get(i).copied().unwrap_or_default()) {
                "intervalMs" => make::labelled("every", self.seconds(e)),
                "maxFps" => make::labelled("rate", self.number(e)),
                "limit" => make::labelled("limit", self.value(e, &Ty::Int)),
                "running" => make::labelled("running", self.truth(e)),
                other => {
                    if matches!(e.kind, Old::Nil) {
                        continue;
                    }
                    make::labelled(other, self.natural(e))
                }
            };
            out.push(argument);
        }
        make::call(make::dotted(name), out)
    }

    fn scroll(&mut self, name: &str, given: &[&tree::Expr], told: &[tree::Argument], place: Place) -> Expr {
        let mut arguments = vec![make::plain(self.words(given[0]))];
        let is_place = |e: &&tree::Expr| matches!(e.kind, Old::Text(_) | Old::Case(_, None));
        let label_of = |i: usize| {
            let label = told.get(i).filter(|_| told.len() == given.len())?.label.as_ref();
            label.map(|name| name.text.as_str())
        };
        let second = given.get(1).filter(|_| name == "scroll.to");
        let ty = second.map_or(Ty::Nil, |e| if is_place(e) { Ty::Text } else { self.ty(e).plain().clone() });
        let is_unknown = matches!(ty, Ty::Unknown | Ty::Mixed);
        let has_edge = given.len() > 3 || given.get(2).is_some_and(is_place);
        let is_keyed = name == "scroll.toRow";
        let is_row =
            is_keyed || second.is_some() && label_of(1) == Some("row") || ty.is_numeric() || is_unknown && has_edge;
        if is_unknown && !is_row && label_of(1).is_none() {
            return self.unclear_scroll(given, arguments, place);
        }
        let labels: &[&str] = match name {
            _ if is_row => &["row", "edge", "animated"],
            "scroll.to" => &["anchor", "animated"],
            _ => &["offset", "animated"],
        };
        let (is_scroller, is_other) = given[0].text().map_or((false, false), |id| self.know.scrolls(self.file, id));
        let is_placed = |label: &str| matches!(label, "anchor" | "edge" | "row");
        let mut has_place = is_row;
        for (i, e) in given.iter().enumerate().skip(1) {
            let usual = labels.get(i - 1).copied();
            let label = if is_keyed { usual } else { label_of(i).or(usual) }.unwrap_or("animated");
            let is_flag = is_placed(label) && matches!(self.ty(e).plain(), Ty::Bool);
            let label = if is_flag { "animated" } else { label };
            has_place |= is_placed(label) && !matches!(e.kind, Old::Nil);
            match label {
                "row" if is_keyed => {
                    self.look_at_a_key(e, place);
                    arguments.push(make::labelled("row", self.natural(e)));
                }
                "row" => {
                    let what = "a row is told by its key now, and this is its number: write row: with its key";
                    self.ask(place, "scroll.to with a row's number", what);
                    arguments.push(make::labelled("row", self.natural(e)));
                }
                "offset" => arguments.push(make::labelled("offset", self.number(e))),
                "animated" if e.text().is_some_and(|text| !text.is_empty()) => {}
                "animated" => arguments.push(make::labelled("animated", self.truth(e))),
                _ => {
                    let text = match &e.kind {
                        Old::Text(text) => text.clone(),
                        Old::Case(case, None) => case.text.clone(),
                        Old::Nil => continue,
                        _ => {
                            self.ask_where_it_stops(e, place);
                            continue;
                        }
                    };
                    let case = match text.as_str() {
                        "top" | "leading" | "start" => "start",
                        "bottom" | "trailing" | "end" => "end",
                        "center" => "center",
                        _ if is_scroller && !is_row => {
                            if is_other {
                                self.ask_which_scrolls(place);
                            }
                            "start"
                        }
                        "" | "nearest" | "visible" => "nearest",
                        _ => {
                            self.ask_where_it_stops(e, place);
                            continue;
                        }
                    };
                    if !arguments.iter().any(|a| a.label.is_none() && a.value == ArgumentValue::Value(make::dot(case)))
                    {
                        arguments.push(make::plain(make::dot(case)));
                    }
                }
            }
        }
        if name == "scroll.to" && !has_place && is_scroller {
            if is_other {
                self.ask_which_scrolls(place);
            }
            arguments.insert(1, make::plain(make::dot("start")));
        }
        make::call(make::dotted("scroll.to"), arguments)
    }

    fn look_at_a_key(&mut self, key: &tree::Expr, place: Place) {
        let (case, is_case) = match &key.kind {
            Old::Case(case, _) => (&case.text, true),
            Old::Text(text) => (text, false),
            _ => return,
        };
        let is_known = self.know.declared.iter().any(|declared| match &declared.shape {
            DeclaredShape::Enum(cases) => cases.iter().any(|(name, _)| name == case),
            DeclaredShape::Record(_) => false,
        });
        if is_case || is_known {
            let what = format!(
                "`{case}` may be a case of an enum: a row's key needs its type then, as in `let there: Way = .{case}` \
                 before it"
            );
            self.ask(place, "a row whose key is a case", &what);
        }
    }

    fn unclear_scroll(&mut self, given: &[&tree::Expr], mut arguments: Vec<Argument>, place: Place) -> Expr {
        let mut left = Vec::new();
        for e in &given[1..] {
            if matches!(self.ty(e).plain(), Ty::Bool) {
                arguments.push(make::labelled("animated", self.truth(e)));
            } else {
                left.push(format!("`{}`", self.was(e)));
            }
        }
        let what = format!(
            "nothing says whether {} is a row or a place (left out: {}): write row: with the row's key, or \
             .start, .center, .end or .nearest",
            left[0],
            left.join(", ")
        );
        self.ask(place, "scroll.to with a row or a place", &what);
        make::call(make::dotted("scroll.to"), arguments)
    }

    fn was(&self, e: &tree::Expr) -> &'a str {
        let text = &self.project.sources[self.file].text;
        text.get(e.place.start as usize..e.place.end as usize).unwrap_or_default()
    }

    fn ask_where_it_stops(&mut self, e: &tree::Expr, place: Place) {
        let what = format!("`{}` is left out: say .start, .center, .end or .nearest", self.was(e));
        self.ask(place, "where scroll.to stops", &what);
    }

    fn ask_which_scrolls(&mut self, place: Place) {
        let what = "a ScrollView has this id and another view too: the first went to its start, write .nearest for \
                    the other";
        self.ask(place, "where scroll.to stops", what);
    }

    fn library(
        &mut self,
        e: &tree::Expr,
        name: &str,
        given: &[&tree::Expr],
        arguments: &[tree::Argument],
        want: &Ty,
    ) -> Expr {
        let place = e.place;
        let values: Vec<Argument> = given
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let label = arguments.get(i).filter(|_| given.len() == arguments.len()).and_then(|a| a.label.clone());
                Argument { label, value: ArgumentValue::Value(self.natural(e)) }
            })
            .collect();
        let call = make::call(make::dotted(name), values);
        if let Some((library, _)) = name.split_once('.')
            && let Some((_, why)) = GONE.iter().find(|(gone, _)| *gone == library)
        {
            self.ask(place, why, &format!("{name}: {why}"));
            return call;
        }
        let mut types: Vec<(String, Ty)> = Vec::new();
        for (i, e) in given.iter().enumerate() {
            let label = arguments.get(i).and_then(|a| a.label.as_ref()).map(|name| name.text.clone());
            types.push((label.unwrap_or_else(|| crate::know::argument_name(e, i)), self.ty(e)));
        }
        let is_of_module = |alias: &str| {
            self.project.sources[self.file].tree.items.iter().any(|item| match item {
                tree::Item::Import { path, alias: Some(known), .. } => {
                    known.text == alias && self.project.alias(self.file, alias).is_none() && !path.text.is_empty()
                }
                _ => false,
            })
        };
        if name.split_once('.').is_some_and(|(library, _)| is_of_module(library)) {
            return call;
        }
        if let Some((alias, _)) = name.split_once('.')
            && let Some(at) = self.project.alias(self.file, alias)
            && self.project.sources[at].converted.is_some()
        {
            self.ask(place, "a function that isn't known", &format!("nothing is called {name}"));
            return call;
        }
        if APPS.contains(&name) {
            let result = match (self.ty(e), want) {
                (Ty::Unknown, want) => want.clone(),
                (ty, _) => ty,
            };
            let own = self.function_name(&name.replace('.', "_"));
            self.app_function(None, &own, CodeKind::Function, types, result, place);
            let what = format!("{name} is the app's work now: it became an extern func that the app answers");
            self.tell(place, Level::Check, "work that is the app's now", &what);
            let ExprKind::Call { arguments, .. } = call.kind else { return call };
            return make::call(make::named(&own), arguments);
        }
        let known = self.project.libraries.function(name).cloned();
        let Some((library, own)) = name.split_once('.') else {
            self.ask(place, "a function that isn't known", &format!("nothing is called {name}"));
            return call;
        };
        if matches!(library, "scroll" | "ui" | "time" | "format" | "text" | "env") {
            let what = format!("nothing is called {name}: make it the app's work under another library's name");
            self.ask(place, "a function that isn't known", &what);
            return call;
        }
        let flat = super::names::joined_name(own);
        let own = if own.contains('.') { flat.as_str() } else { own };
        let call = match call.kind {
            ExprKind::Call { arguments, .. } => make::call(make::dotted(&format!("{library}.{own}")), arguments),
            _ => call,
        };
        if name.matches('.').count() > 1 {
            let what = format!("the app's {name} is called {library}.{own} now");
            self.look(place, "a function with a new name", &what);
        }
        let kind = match known.as_ref().map(|function| function.kind) {
            Some(FunctionKind::Action) => CodeKind::Action,
            Some(FunctionKind::Source) => CodeKind::Source,
            Some(FunctionKind::Async) => CodeKind::Async,
            Some(FunctionKind::Pure) if self.called_as != CodeKind::Async => CodeKind::Function,
            Some(FunctionKind::Pure) => CodeKind::Async,
            None => self.called_as,
        };
        if let Some(known) = &known {
            for (at, (label, _)) in types.iter_mut().enumerate() {
                if let Some(name) = known.parameters.get(at) {
                    *label = name.clone();
                }
            }
        }
        self.app_function(Some(library), own, kind, types, want.clone(), place);
        call
    }

    fn matched(&mut self, given: &[&tree::Expr], want: &Ty, place: Place) -> Expr {
        let result =
            if *want == Ty::Unknown { given.last().map(|e| self.ty(e)).unwrap_or_default() } else { want.clone() };
        let value = self.natural(given[0]);
        let mut cases = Vec::new();
        let mut otherwise = None;
        let mut rest = given[1..].iter();
        while let Some(case) = rest.next() {
            let Some(made) = rest.next() else {
                let body = self.value(case, &result);
                otherwise = Some(Else { body, place: case.place });
                break;
            };
            let name = match &case.kind {
                Old::Field { name, .. } | Old::Case(name, _) => name.clone(),
                _ => {
                    self.ask(case.place, "a match that isn't of an enum", "write it with ? : or a switch");
                    continue;
                }
            };
            let (holds, body) = match &made.kind {
                Old::Lambda(names, body) => (names.first().cloned(), self.value(body, &result)),
                _ => (None, self.value(made, &result)),
            };
            let place = case.place.to(made.place);
            cases.push(Case { patterns: vec![Pattern { case: name, holds }], body, place });
        }
        expr(ExprKind::Switch(Box::new(Switch { value, cases, otherwise, place })), place)
    }

    pub fn event_value(&mut self, event: &'static str, name: &str, place: Place) -> Expr {
        let given = make::named(&self.event_name);
        let field = |of: &str| expr(make::member(given.clone(), of).kind, place);
        self.event_uses = true;
        match (event, name) {
            ("onMove", "from" | "to") => {
                self.move_uses = true;
                expr(ExprKind::Name(name.into()), place)
            }
            ("onChange", _) => expr(given.kind, place),
            ("onLink", _) => expr(ExprKind::Name("url".into()), place),
            ("onReveal" | "reveal", _) => expr(ExprKind::Name("action".into()), place),
            ("onAccessibilityAction" | "accessibilityAction", _) => expr(ExprKind::Name("action".into()), place),
            ("onHover", _) => field("inside"),
            ("onPress", "pressed") => field("down"),
            ("onMagnify", "magnification") => {
                let grown = ExprKind::Binary(BinaryOp::Sub, Box::new(field("scale")), Box::new(make::int(1)));
                expr(grown, place)
            }
            ("onTap" | "onMenu" | "onLongPress", "rootX") => expr(make::member(field("inPage"), "x").kind, place),
            ("onTap" | "onMenu" | "onLongPress", "rootY") => expr(make::member(field("inPage"), "y").kind, place),
            (_, "modifiers") => field("keys"),
            ("onDrag", _) => field(name),
            ("onMagnify" | "onRotate", "cancelled")
            | ("onFocus", "responder" | "animated")
            | ("onScroll", "phase" | "momentum" | "x" | "y" | "t")
            | ("onPage" | "onZoom" | "onScrub" | "onSwipe" | "onLook" | "onRemove", _) => {
                let what = format!("a block of .{event} doesn't get `{name}` any more");
                self.ask(place, "a value that an event no longer gives", &what);
                expr(ExprKind::Name(name.into()), place)
            }
            _ => field(name),
        }
    }

    pub fn is_modifiers(&self, e: &tree::Expr) -> bool {
        matches!(self.know.used(e), Some(crate::know::Use::Event(_, name)) if name == "modifiers")
    }

    pub fn key_held(&mut self, of: &tree::Expr, key: &tree::Expr) -> Option<Expr> {
        let field = match key.text()? {
            "shift" => "shift",
            "cmd" | "ctrl" | "command" | "control" => "mod",
            "option" | "alt" => "alt",
            _ => return None,
        };
        self.is_modifiers(of).then(|| make::member(self.event_value("onTap", "modifiers", of.place), field))
    }
}
