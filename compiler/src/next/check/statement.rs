use super::super::checked::*;
use super::super::mistake::Mistake;
use super::super::parser::{is_bracketed, is_reserved};
use super::super::place::Place;
use super::super::syntax::{self as tree, Name};
use super::super::table::{self, Kind, Part};
use super::super::types::Ties;
use super::ask::{Role, Spot};
use super::call::{Arg, Candidate, Offered, Stands, Takes};
use super::capitals::small;
use super::convert::{fitted, is_blank, is_settled};
use super::expr::{Path, wrong};
use super::tell::listed;
use super::world::{Meaning, NAMESPACES, quoted};
use super::{Acts, Checker};

pub const CHANGES: [&str; 5] = ["toggle", "append", "insert", "remove", "move"];
const MOST_AWAITED: usize = 8;

pub fn always_returns(statements: &[Statement]) -> bool {
    statements.iter().any(|statement| match statement {
        Statement::Return { .. } => true,
        Statement::If(branch) => always_returns(&branch.then) && always_returns(&branch.otherwise),
        Statement::Switch(switch) => {
            switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise).all(|body| always_returns(body))
        }
        Statement::Try { body, catch, .. } => always_returns(body) && always_returns(catch),
        Statement::Animate { body, .. } => always_returns(body),
        _ => false,
    })
}

pub fn awaits(statements: &[tree::Statement]) -> bool {
    use tree::Statement::*;
    let is_await = |e: &tree::Expr| matches!(e.kind, tree::ExprKind::Await { .. });
    statements.iter().any(|statement| match statement {
        Let(one) | Var(one) => is_await(&one.value),
        Change { value, .. } => is_await(value),
        Do(e) => is_await(e),
        _ => inside(statement).into_iter().any(awaits),
    })
}

pub fn called(statements: &[tree::Statement], tell: &mut dyn FnMut(&tree::Expr)) {
    for statement in statements {
        match statement {
            tree::Statement::Do(tree::Expr { kind: tree::ExprKind::Call { of, .. }, .. }) => tell(of),
            _ => inside(statement).into_iter().for_each(|body| called(body, tell)),
        }
    }
}

pub fn binds_in(statements: &[tree::Statement], name: &str) -> bool {
    use tree::Statement::*;
    let is = |own: &Name| own.text == name;
    statements.iter().any(|statement| {
        let is_own = match statement {
            Let(one) | Var(one) => is(&one.name),
            If(branch) => {
                branch.conditions.iter().any(|one| matches!(one, tree::Condition::Has { name, .. } if is(name)))
            }
            For(each) => is(&each.item) || each.index.as_ref().is_some_and(is),
            Switch(switch) => {
                switch.cases.iter().flat_map(|case| &case.patterns).any(|one| one.holds.as_ref().is_some_and(is))
            }
            Try { catch, .. } => catch.error.as_ref().is_some_and(is),
            _ => false,
        };
        is_own || inside(statement).into_iter().any(|body| binds_in(body, name))
    })
}

pub const ONLY_LETS: &str = "A function that gives a value holds only `let`s and one `return` at its end";

pub fn gives_a_value(body: &tree::FunctionBody) -> bool {
    fn any(statements: &[tree::Statement]) -> bool {
        let gives = |one: &tree::Statement| matches!(one, tree::Statement::Return { value: Some(_), .. });
        statements.iter().any(|one| gives(one) || inside(one).into_iter().any(any))
    }
    matches!(body, tree::FunctionBody::Actions(statements) if any(statements))
}

pub fn made_an_action<'a>(function: &'a tree::Function, written: impl Fn(Place) -> &'a str) -> Option<(Place, String)> {
    use tree::Statement::*;
    fn acts(statements: &[tree::Statement]) -> Option<Place> {
        statements.iter().find_map(|one| match one {
            Var(tree::Constant { place, .. })
            | Change { place, .. }
            | Emit { place, .. }
            | Animate { place, .. }
            | Try { place, .. }
            | For(tree::For { place, .. })
            | Do(tree::Expr { place, .. }) => Some(*place),
            Let(_) | Return { .. } => None,
            If(_) | Switch(_) => inside(one).into_iter().find_map(acts),
        })
    }
    let tree::FunctionBody::Actions(statements) = &function.body else { return None };
    if let Some(place) = acts(statements) {
        return Some((place, ONLY_LETS.to_owned()));
    }
    if let Some(taken) = taken_out(statements) {
        return Some((taken.branch.place, taken.help(function.place, written)));
    }
    statements.iter().find_map(|one| match one {
        If(branch) => Some((branch.place, "Write `return … ? … : …` instead of the `if`".to_owned())),
        Switch(switch) => Some((switch.place, "Write `return switch … { … }`, with a value in each case".to_owned())),
        _ => None,
    })
}

struct Taken<'a> {
    branch: &'a tree::If<tree::Statement>,
    name: &'a Name,
    value: Option<&'a tree::Expr>,
}

impl<'a> Taken<'a> {
    fn help(&self, function: Place, written: impl Fn(Place) -> &'a str) -> String {
        let name = self.name.text.as_str();
        let source = self.value.map_or(name, |value| written(value.place).trim());
        let is_short = source.len() <= 60 && !source.contains('\n');
        let (write, value) = match self.value {
            _ if !is_short => {
                let name = self.free_name(function, written(function));
                (format!("Write `let {name} = …`, and then"), name)
            }
            Some(value) if !is_bracketed(value) => ("Write".to_owned(), format!("({source})")),
            _ => ("Write".to_owned(), source.to_owned()),
        };
        if self.is_given_as_it_is() {
            format!("{write} `return {value} ?? …` instead of the `if let`")
        } else {
            format!("{write} `return {value} == nil ? … : …`, with `({value} ?? …)` for its value")
        }
    }

    fn free_name(&self, whole: Place, source: &str) -> String {
        let words = |name: &str| {
            let is_part = |c: char| c.is_alphanumeric() || c == '_';
            let is_whole =
                |at: usize| !source[..at].ends_with(is_part) && !source[at + name.len()..].starts_with(is_part);
            let found = source.match_indices(name).map(|(at, _)| at).filter(|at| is_whole(*at));
            found.map(|at| whole.start + at as u32).collect::<Vec<_>>()
        };
        let name = self.name.text.as_str();
        let after_value = self.value.map_or(self.name.place.end, |value| value.place.end);
        let end = self.branch.then.last().map_or(after_value, |last| last.place().end);
        let is_own = |at: &u32| *at == self.name.place.start || (after_value..end).contains(at);
        if words(name).iter().all(is_own) {
            return name.to_owned();
        }
        let numbered = (2..).map(|n| format!("found{n}"));
        ["found".to_owned()].into_iter().chain(numbered).find(|name| words(name).is_empty()).unwrap_or_default()
    }

    fn is_given_as_it_is(&self) -> bool {
        let [tree::Statement::Return { value: Some(value), .. }] = self.branch.then.as_slice() else { return false };
        self.branch.conditions.len() == 1
            && matches!(&value.kind, tree::ExprKind::Name(name) if *name == self.name.text)
    }
}

fn taken_out(statements: &[tree::Statement]) -> Option<Taken<'_>> {
    statements.iter().find_map(|one| {
        let own = match one {
            tree::Statement::If(branch) => branch.conditions.iter().find_map(|condition| match condition {
                tree::Condition::Has { name, value } => Some(Taken { branch, name, value: value.as_ref() }),
                tree::Condition::Is(_) => None,
            }),
            _ => None,
        };
        own.or_else(|| inside(one).into_iter().find_map(taken_out))
    })
}

fn inside(statement: &tree::Statement) -> Vec<&[tree::Statement]> {
    use tree::Statement::*;
    match statement {
        If(branch) => {
            let otherwise = branch.otherwise.iter().map(|otherwise| otherwise.body.as_slice());
            [branch.then.as_slice()].into_iter().chain(otherwise).collect()
        }
        Switch(switch) => {
            let otherwise = switch.otherwise.iter().map(|otherwise| otherwise.body.as_slice());
            switch.cases.iter().map(|case| case.body.as_slice()).chain(otherwise).collect()
        }
        For(each) => vec![&each.body],
        Animate { body, .. } => vec![body],
        Try { body, catch, .. } => vec![body, &catch.body],
        Let(_) | Var(_) | Change { .. } | Do(_) | Emit { .. } | Return { .. } => Vec::new(),
    }
}

enum Into<'a> {
    New(&'a Name, LocalKind, Option<Type>),
    Target(Target, Type),
    Nowhere,
}

impl<'a> Checker<'a> {
    pub fn statements(&mut self, statements: &'a [tree::Statement]) -> Vec<Statement> {
        let outside = std::mem::replace(&mut self.runs_once, true);
        let acts = std::mem::replace(&mut self.acts, Acts::Yes);
        let mark = self.names.open();
        let mut all = Vec::with_capacity(statements.len());
        for statement in statements {
            self.statement(statement, &mut all);
        }
        self.names.close(mark);
        self.runs_once = outside;
        self.acts = acts;
        all
    }

    pub fn apart(&mut self, statements: &'a [tree::Statement]) -> Vec<Statement> {
        let result = self.result.replace(Type::Nil);
        let all = self.statements(statements);
        self.result = result;
        all
    }

    fn statement(&mut self, statement: &'a tree::Statement, all: &mut Vec<Statement>) {
        match statement {
            tree::Statement::Let(one) => self.kept(one, LocalKind::Let, all),
            tree::Statement::Var(one) => self.kept(one, LocalKind::Var, all),
            tree::Statement::Change { target, how, value, place } => self.change(target, *how, value, *place, all),
            tree::Statement::Do(e) => self.alone(e, all),
            tree::Statement::Emit { name, arguments, place } => all.extend(self.emit(name, arguments, *place)),
            tree::Statement::Return { value, place } => all.extend(self.gives_back(value.as_ref(), *place)),
            _ => all.extend(self.with_statements(statement).map(|statement| *statement)),
        }
    }

    fn with_statements(&mut self, statement: &'a tree::Statement) -> Option<Box<Statement>> {
        match statement {
            tree::Statement::Animate { curve, body, place } => Some(self.animated(curve, body, *place)),
            tree::Statement::If(branch) => Some(self.branched(branch)),
            tree::Statement::For(each) => Some(self.repeated(each)),
            tree::Statement::Switch(switch) => Some(self.switched(switch)),
            tree::Statement::Try { body, catch, place } => Some(self.attempted(body, catch, *place)),
            _ => None,
        }
    }

    fn animated(&mut self, curve: &'a tree::Expr, body: &'a [tree::Statement], place: Place) -> Box<Statement> {
        let curve = self.goes(curve, &Type::Curve, "`withAnimation` takes");
        Box::new(Statement::Animate { curve, body: self.statements(body), place })
    }

    fn branched(&mut self, branch: &'a tree::If<tree::Statement>) -> Box<Statement> {
        Box::new(Statement::If(self.branch(branch, |checker, body| checker.statements(body))))
    }

    fn repeated(&mut self, each: &'a tree::For<tree::Statement>) -> Box<Statement> {
        Box::new(Statement::For(self.each(each, |checker, body| checker.statements(body))))
    }

    fn switched(&mut self, switch: &'a tree::Switch<Vec<tree::Statement>>) -> Box<Statement> {
        Box::new(Statement::Switch(self.switch(switch, |checker, body: &Vec<_>| checker.statements(body))))
    }

    fn attempted(&mut self, body: &'a [tree::Statement], catch: &'a tree::Catch, place: Place) -> Box<Statement> {
        let body = self.statements(body);
        let mark = self.names.open();
        let error = catch.error.as_ref().map(|name| self.declared(name, Type::String, LocalKind::Given));
        let catch = self.statements(&catch.body);
        self.names.close(mark);
        Box::new(Statement::Try { body, error, catch, place })
    }

    fn gives_back(&mut self, value: Option<&'a tree::Expr>, place: Place) -> Option<Statement> {
        let result = self.result.clone().unwrap_or(Type::Nil);
        match (value, &result) {
            (None, Type::Nil) => {}
            (Some(value), Type::Nil) => {
                self.expr(value, None);
                let help = "Write `return` alone, or say after the function's parameters what it gives: `-> int`";
                self.error(place, "Nothing is given back here", help);
                return None;
            }
            (None, result) => {
                let message = format!("`return` needs a value here, {}", self.told_type(result));
                self.error(place, message, "Write it after `return`");
                return None;
            }
            (Some(value), result) => {
                let value = Some(self.goes(value, result, "`return` takes"));
                return Some(Statement::Return { value, place });
            }
        }
        Some(Statement::Return { value: None, place })
    }

    pub fn one_let(&mut self, one: &'a tree::Constant) -> Let {
        let ty = one.ty.as_ref().map(|ty| self.type_name(ty, true));
        let value = self.first_of(&one.name, "let", ty.as_ref(), &one.value);
        let local = self.declared(&one.name, ty.unwrap_or_else(|| value.ty.clone()), LocalKind::Let);
        Let { local, value }
    }

    fn kept(&mut self, one: &'a tree::Constant, kind: LocalKind, all: &mut Vec<Statement>) {
        match &one.value.kind {
            tree::ExprKind::Await { .. } | tree::ExprKind::Timer { .. } => {
                let ty = one.ty.as_ref().map(|ty| self.type_name(ty, true));
                self.later_value(&one.value, Into::New(&one.name, kind, ty), all);
            }
            _ => {
                let made = self.one_let(one);
                self.locals[made.local.0 as usize].kind = kind;
                all.push(Statement::Let(made));
            }
        }
        if let (LocalKind::Let, Some(local)) = (kind, self.names.get(&one.name.text)) {
            self.lets_in_actions.insert(local);
        }
    }

    fn later_value(&mut self, value: &'a tree::Expr, into: Into<'a>, all: &mut Vec<Statement>) {
        match &value.kind {
            tree::ExprKind::Timer { kind, seconds, body } => {
                self.timer(*kind, seconds, body, value.place, into, all);
            }
            tree::ExprKind::Await { timeout, call } => {
                self.waited(timeout.as_deref(), call, value.place, into, all);
            }
            _ => {}
        }
    }

    fn timer(
        &mut self,
        kind: TimerKind,
        seconds: &'a tree::Expr,
        body: &'a [tree::Statement],
        place: Place,
        into: Into<'a>,
        all: &mut Vec<Statement>,
    ) {
        let word = self.written(place).split('(').next().unwrap_or_default().trim();
        let seconds = self.goes(seconds, &Type::Number, &format!("{} takes", quoted(word)));
        let body = self.apart(body);
        let (into, after) = self.into(into, &Type::BuiltIn("Timer"), place);
        all.push(Statement::Timer { kind, seconds, body, into, place });
        all.extend(after);
    }

    fn waited(
        &mut self,
        timeout: Option<&'a tree::Expr>,
        call: &'a tree::Expr,
        place: Place,
        into: Into<'a>,
        all: &mut Vec<Statement>,
    ) {
        let timeout = timeout.map(|timeout| match timeout.kind {
            tree::ExprKind::Nil => self.expr(timeout, None),
            _ => self.goes(timeout, &Type::Number, "`timeout:` takes"),
        });
        let Some((what, given)) = self.awaited(call) else {
            if let Into::New(name, kind, ty) = into {
                self.declared(name, ty.unwrap_or(Type::Wrong), kind);
            }
            return;
        };
        if given == Type::Nil && !matches!(into, Into::Nowhere) {
            let source = self.written(call.place).split('(').next().unwrap_or_default().trim();
            let help = format!("Write `await {source}(…)` alone");
            self.error(place, format!("{} gives nothing to keep", quoted(source)), help);
        }
        let (into, after) = self.into(into, &given, place);
        all.push(Statement::Await { what, timeout, into, place });
        all.extend(after);
    }

    fn into(&mut self, into: Into<'a>, given: &Type, place: Place) -> (Option<Target>, Option<Statement>) {
        let plain = |local| Some(Target { local, steps: Vec::new() });
        let (wanted, shown) = match &into {
            Into::Nowhere => return (None, None),
            Into::New(name, kind, None) => {
                let given = if *given == Type::Nil { Type::Wrong } else { given.clone() };
                return (plain(self.declared(name, given, *kind)), None);
            }
            Into::New(name, _, Some(ty)) => (ty.clone(), name.text.clone()),
            Into::Target(target, ty) => (ty.clone(), self.of_local(target.local).name.clone()),
        };
        let is_direct = given.fits(&wanted) || given.widened(&wanted).is_none();
        if !given.fits(&wanted) && is_direct && *given != Type::Nil {
            let e = Expr { ty: given.clone(), ..wrong(place) };
            let call = self.written(place).trim();
            let takes = format!("{} takes", quoted(&shown));
            self.mismatch_as(&takes, &e, std::slice::from_ref(&wanted), "answer", |help| {
                format!("Write `let answer = {call}` first. For {}: {help}", quoted(&shown))
            });
        }
        if is_direct {
            return match into {
                Into::New(name, kind, _) => (plain(self.declared(name, wanted, kind)), None),
                Into::Target(target, _) => (Some(target), None),
                Into::Nowhere => (None, None),
            };
        }
        let name = Name { text: shown, place };
        let answer = self.local(&name, given.clone(), LocalKind::Let);
        let mut value = self.read(answer, place);
        fitted(&mut value, &wanted);
        let after = match into {
            Into::New(name, kind, _) => Statement::Let(Let { local: self.declared(name, wanted, kind), value }),
            Into::Target(target, _) => Statement::Change { target, how: Change::Set(value), place },
            Into::Nowhere => return (None, None),
        };
        (plain(answer), Some(after))
    }

    fn awaited(&mut self, call: &'a tree::Expr) -> Option<(Awaited, Type)> {
        if self.ask.is_some() && self.asked_call(call, Role::Await) {
            return None;
        }
        let tree::ExprKind::Call { of, arguments } = &call.kind else {
            let help = "Write `await` before a call of the app's, `sleep(…)`, `all(…)` or `race(…)`";
            self.error(call.place, "Only a call is waited for", help);
            return None;
        };
        let args = Arg::all(arguments);
        let (meaning, name) = match &of.kind {
            tree::ExprKind::Name(name) => {
                if let Some(id) = self.names.functions.get(name.as_str()) {
                    (Meaning::Function(*id), name.as_str())
                } else if let Some(meaning) = self.world.meaning(self.file, name) {
                    (meaning, name.as_str())
                } else if matches!(name.as_str(), "all" | "race") {
                    return self.together(name, &args, call.place);
                } else if name == "sleep" {
                    return self.sleep(&args, call.place);
                } else {
                    return self.never_waits(call);
                }
            }
            tree::ExprKind::Member { of, name, .. } => match self.path(of) {
                Some(Path::Meant(Meaning::File(file))) => match self.world.inside(file, &name.text) {
                    Some(meaning) => (meaning, name.text.as_str()),
                    None => return self.never_waits(call),
                },
                Some(Path::Meant(Meaning::Library(library))) => {
                    match self.world.libraries[library].get(name.text.as_str()) {
                        Some(meaning) => (*meaning, name.text.as_str()),
                        None => return self.never_waits(call),
                    }
                }
                _ => {
                    if let Some(help) = self.without_receiver(of, name, &args) {
                        self.error(call.place, "`await` stands before the function's own name", help);
                        return None;
                    }
                    return self.never_waits(call);
                }
            },
            _ => return self.never_waits(call),
        };
        match meaning {
            Meaning::Extern(id) if self.world.externs[id].kind == CodeKind::Async => self.answer(id, &args, call.place),
            Meaning::Function(id) if self.world.functions[id].waits => {
                let e = self.call_function(id, args, Stands::AfterAwait, call.place);
                let ExprKind::Call { what: Called::Function(function), given } = e.kind else { return None };
                Some((Awaited::Function { function, given }, e.ty))
            }
            Meaning::Function(id) => {
                let mistake = Mistake::error(call.place, format!("{} never waits", quoted(name)));
                self.never_waiting.push((id, call.place));
                self.fail(mistake.help("Leave out `await`"));
                None
            }
            _ => self.never_waits(call),
        }
    }

    fn without_receiver(&self, of: &tree::Expr, name: &Name, args: &[Arg<'a>]) -> Option<String> {
        let own = self.names.functions.get(name.text.as_str()).map(|id| Meaning::Function(*id));
        let is_waited_for = match own.or_else(|| self.world.meaning(self.file, &name.text))? {
            Meaning::Function(id) => self.world.functions[id].waits,
            Meaning::Extern(id) => self.world.externs[id].kind == CodeKind::Async,
            _ => false,
        };
        let source = self.written(of.place).trim();
        let more = if args.is_empty() { "" } else { ", …" };
        is_waited_for.then(|| format!("Write `await {}({source}{more})`", name.text))
    }

    fn never_waits(&mut self, call: &'a tree::Expr) -> Option<(Awaited, Type)> {
        let mark = self.mark();
        let e = self.expr(call, None);
        if self.mark() == mark && self.needs.is_empty() || e.ty != Type::Wrong {
            self.error(call.place, "This gives its value at once", "Leave out `await`");
        }
        None
    }

    fn answer(&mut self, id: usize, args: &[Arg<'a>], place: Place) -> Option<(Awaited, Type)> {
        let entry = &self.world.externs[id];
        let shown = quoted(&super::call::extern_path(entry.library, &entry.name.text));
        let candidate = Candidate { form: 0, takes: Takes::parameters(&entry.parameters) };
        let matched = self.matched(&shown, vec![candidate], args, Ties::default(), place)?;
        let given = self.by_place(matched.given, entry.parameters.len());
        let ty = entry.result.clone().unwrap_or(Type::Nil);
        Some((Awaited::Extern { function: ExternId(id as u32), given }, ty))
    }

    fn sleep(&mut self, args: &[Arg<'a>], place: Place) -> Option<(Awaited, Type)> {
        let entry = table::function("sleep").filter(|entry| entry.kind == Kind::Async)?;
        let given = self.make("`sleep`", &entry.forms[0], args.to_vec(), place)?;
        match given.into_iter().next()?.value {
            Value::Expr(seconds) => Some((Awaited::Sleep(seconds), Type::Nil)),
            Value::Binding(_) => None,
        }
    }

    fn together(&mut self, name: &str, args: &[Arg<'a>], place: Place) -> Option<(Awaited, Type)> {
        if self.ask.is_some() {
            self.asked_calls(args);
        }
        if !(2..=MOST_AWAITED).contains(&args.len()) {
            let message = format!("`{name}` waits for 2 to {MOST_AWAITED} calls, and here are {}", args.len());
            self.fail(Mistake::error(place, message));
            return None;
        }
        let mut all = Vec::with_capacity(args.len());
        let mut types = Vec::with_capacity(args.len());
        for arg in args {
            let Offered::Value(call) = arg.value else {
                self.error(arg.place(), format!("`{name}` takes calls"), "Leave out the `$`");
                return None;
            };
            let (one, ty) = self.awaited(call)?;
            if !matches!(one, Awaited::Extern { .. } | Awaited::Sleep(_)) {
                let source = self.written(call.place).split('(').next().unwrap_or_default().trim();
                let help = format!("Wait for {} on a line of its own", quoted(source));
                self.error(call.place, format!("`{name}` waits for the app's functions and `sleep` only"), help);
                return None;
            }
            all.push(one);
            types.push(ty);
            if Type::together(&types).is_none() {
                let message = format!("`{name}` waits for one type, and here are {}", self.told_types(&types));
                self.error(call.place, message, "Wait for them one after the other");
                return None;
            }
        }
        let ty = Type::together(&types)?;
        Some(match name {
            "all" if ty != Type::Nil => (Awaited::All(all), Type::list(ty)),
            "all" => (Awaited::All(all), ty),
            _ => (Awaited::Race(all), ty),
        })
    }

    pub fn target(&mut self, target: &'a tree::Target) -> Option<(Target, Type)> {
        let Found { target, ty, may_miss, .. } = self.found(target)?;
        if let Some(Missing { place, .. }) = may_miss {
            self.told_missing(place);
            return None;
        }
        Some((target, ty))
    }

    pub fn told_missing(&mut self, place: Place) {
        let source = quoted(self.written(place).trim());
        let help = format!("Keep it in a `state` of its own, and set {source} when that changes");
        self.error(place, format!("{source} may be `nil`"), help);
    }

    fn found(&mut self, target: &'a tree::Target) -> Option<Found> {
        let steps = target.steps.iter().map(|step| match step {
            tree::Step::Field(name) => Way::Field(name),
            tree::Step::At(at) => Way::At(at),
        });
        self.way(&target.name.text, target.name.place, steps.collect(), target.place)
    }

    fn way(&mut self, name: &'a str, place: Place, steps: Vec<Way<'a>>, whole: Place) -> Option<Found> {
        self.asked_target(place);
        let Some(local) = self.names.get(name) else {
            let known = self.names.known().chain(["true", "false", "nil"]);
            let near = super::close::closest(name, known).map(str::to_owned);
            match self.world.meaning(self.file, name) {
                Some(Meaning::Constant(_)) => {
                    let message = format!("{} is a `let` of the file, and never changes", quoted(name));
                    self.error(place, message, "Keep what changes in a `state` of the page");
                }
                _ => self.unknown(place, Part::Name, name, near),
            }
            return None;
        };
        let ty = self.read(local, place).ty;
        let kind = self.of_local(local).kind;
        if !matches!(kind, LocalKind::State | LocalKind::Binding | LocalKind::Var) && ty != Type::Wrong {
            let shown = quoted(name);
            let written = self.world.written(&ty);
            let (message, help) = match kind {
                LocalKind::Parameter => {
                    let is_of_component = self.component.is_some_and(|id| self.members[id].parameters.contains(&local));
                    let help = if is_of_component {
                        format!("Take `${name}: {written}`, or keep the value in a `state`")
                    } else {
                        format!("Keep it in a `var` with another name: `var changed = {name}`")
                    };
                    (format!("{shown} is a parameter, and only read"), help)
                }
                LocalKind::Let => {
                    let is_member = self.component.is_some_and(|id| self.members[id].of.contains(&Some(local)));
                    let help = if is_member {
                        format!("Write `state {name} = …`")
                    } else if self.lets_in_actions.contains(&local) {
                        format!("Write `var {name} = …`")
                    } else {
                        "Keep what changes in a `state` of the component".to_owned()
                    };
                    (format!("{shown} is a `let`, and never changes"), help)
                }
                _ => (format!("{shown} is only read here"), "Change the state that it comes from".to_owned()),
            };
            self.error(place, message, help);
            return None;
        }
        let mut made = Vec::with_capacity(steps.len());
        let mut ty = ty;
        let mut until = place;
        let mut key = None;
        let mut may_miss: Option<Missing> = None;
        for step in steps {
            may_miss = may_miss.or(key.take());
            let (next, end) = match step {
                Way::Field(name) => {
                    if self.is_asked(name.place) {
                        self.spot(Spot::Fields(ty.clone()));
                    }
                    if let Type::Optional(_) = ty {
                        self.told_miss(may_miss.map_or(until, |missing| missing.place));
                        return None;
                    }
                    made.push(Step::Field(name.text.clone()));
                    (self.field_of(&ty, name, until)?, until.to(name.place))
                }
                Way::At(at) => match ty {
                    Type::List(of) => {
                        made.push(Step::Index(self.goes(at, &Type::Int, "The number of an item is")));
                        (*of, self.closed(until, at.place, whole))
                    }
                    Type::Dictionary(of) => {
                        made.push(Step::Key(self.goes(at, &Type::String, "The key of a value is")));
                        let end = self.closed(until, at.place, whole);
                        key = Some(Missing { place: end, ty: (*of).clone() });
                        (*of, end)
                    }
                    ty => {
                        self.no_items(&wrong(until), &ty);
                        return None;
                    }
                },
            };
            ty = next;
            until = end;
        }
        Some(Found { target: Target { local, steps: made }, ty, may_miss, last: key })
    }

    fn closed(&self, from: Place, at: Place, whole: Place) -> Place {
        let after = self.written(Place { start: at.end, ..whole });
        let bracket = bracket_in(after).map_or(0, |bracket| bracket as u32 + 1);
        Place { end: at.end + bracket, ..from }
    }

    fn told_miss(&mut self, place: Place) {
        let source = self.written(place).trim();
        let help = format!("Take it with `if let`, change it, and set {} again", quoted(source));
        self.error(place, format!("{} may be `nil`", quoted(source)), help);
    }

    fn told_inside(&mut self, inside: &Inside, target: &Target, given: Option<Place>) {
        let Inside { missing, whole, before } = inside;
        let (key, all) = (self.written(missing.place).trim(), self.written(*whole).trim());
        let own = self.mistakes.split_off(before.0);
        let count = own.len();
        let told = format!("{} may be `nil`", quoted(key));
        let is_other = |mistake: &Mistake| mistake.message != told && self.written(mistake.place).trim() != key;
        let others: Vec<Mistake> = own.into_iter().filter(is_other).collect();
        let reads_it = others.len() < count;
        let is_right = others.is_empty() && self.strangers.len() == before.1;
        self.mistakes.extend(others);
        let set = usize::from(given.is_some());
        let keys = target.steps.iter().rev().skip(set).filter(|step| matches!(step, Step::Key(_))).count();
        let is_short = is_right && keys <= 1 && !all.contains('\n') && all.len() < 80;
        let help = all.strip_prefix(key).filter(|_| is_short).and_then(|rest| {
            let own = match missing.ty {
                Type::Declared(id) => Some(small(&self.world.types[id.0 as usize].name.text)),
                _ => None,
            };
            let name = self.free_name(own.as_deref(), &["value", "found", "old"])?;
            let with_name = |text: &str| if reads_it { renamed(text, key, &name) } else { Some(text.to_owned()) };
            let inner = match (&missing.ty, target.steps.as_slice(), given) {
                (Type::Declared(_), [.., Step::Key(_), Step::Field(field)], Some(given)) => {
                    format!("{key} = {{...{name}, {field}: {}}}", with_name(self.written(given).trim())?)
                }
                _ => {
                    let copy = self.free_name(None, &["changed", "copy", "next"]).filter(|copy| *copy != name)?;
                    format!("var {copy} = {name}; {copy}{}; {key} = {copy}", with_name(rest)?)
                }
            };
            Some(format!("Write `if let {name} = {key} {{ {inner} }}`"))
        });
        match help {
            Some(help) => self.error(missing.place, told, help),
            None => self.told_miss(missing.place),
        }
    }

    fn free_name(&self, own: Option<&str>, others: &[&str]) -> Option<String> {
        let is_free = |name: &&str| {
            !is_reserved(name)
                && !NAMESPACES.contains(name)
                && table::function(name).is_none()
                && self.names.get(name).is_none()
                && !self.names.functions.contains_key(name)
                && self.world.meaning(self.file, name).is_none()
        };
        own.into_iter().chain(others.iter().copied()).find(is_free).map(str::to_owned)
    }

    fn change(
        &mut self,
        target: &'a tree::Target,
        how: tree::Change,
        value: &'a tree::Expr,
        place: Place,
        all: &mut Vec<Statement>,
    ) {
        let source = self.written(target.place).trim();
        let name = quoted(source);
        let target_place = target.place;
        let before = self.mark();
        let found = self.found(target);
        let is_later = matches!(value.kind, tree::ExprKind::Await { .. } | tree::ExprKind::Timer { .. });
        let Some(Found { target, ty, may_miss, .. }) = found else {
            if !is_later {
                self.expr(value, Some(&Type::Wrong));
            }
            return;
        };
        let takes = format!("{name} takes");
        let op = match how {
            tree::Change::Set if let (true, Some(missing)) = (is_later, &may_miss) => {
                self.later_value(value, Into::Target(target, ty), &mut Vec::new());
                return self.told_miss(missing.place);
            }
            tree::Change::Set if is_later => return self.later_value(value, Into::Target(target, ty), all),
            tree::Change::Set => {
                let given = value.place;
                let value = self.goes(value, &ty, &takes);
                if let Some(missing) = may_miss {
                    return self.told_inside(&Inside { missing, whole: place, before }, &target, Some(given));
                }
                all.push(Statement::Change { target, how: Change::Set(value), place });
                return;
            }
            tree::Change::Add => BinaryOp::Add,
            tree::Change::Subtract => BinaryOp::Sub,
            tree::Change::Multiply => BinaryOp::Mul,
        };
        let value = self.expr(value, Some(&ty));
        if let Some(missing) = may_miss {
            return self.told_inside(&Inside { missing, whole: place, before }, &target, None);
        }
        let read = self.read_at(&target, target_place);
        let (sign, by) = (super::super::show::sign(op), self.written(value.place).trim());
        if let Type::Optional(of) = &read.ty
            && value.ty != Type::Wrong
        {
            let instead = super::tell::instead_of_nil(of);
            let help = format!("Write `{source} = ({source} ?? {instead}) {sign} {by}`");
            self.error(target_place, format!("{name} may be `nil`, and `{sign}=` takes a value"), help);
            return;
        }
        let mut value = self.operated(op, read, value, place);
        if !fitted(&mut value, &ty) {
            self.mismatch_as(&takes, &value, &[ty], &format!("{source} {sign} {by}"), |help| {
                help.replacen("Write `", &format!("Write `{source} = "), 1)
            });
            return;
        }
        all.push(Statement::Change { target, how: Change::Set(value), place });
    }

    fn read_at(&mut self, target: &Target, place: Place) -> Expr {
        let mut e = self.read(target.local, place);
        for step in target.steps.clone() {
            let of = Box::new(e);
            let (kind, ty) = match step {
                Step::Field(name) => {
                    let place = of.place;
                    let named = Name { text: name.clone(), place };
                    let ty = self.field_of(&of.ty, &named, place).unwrap_or(Type::Wrong);
                    (ExprKind::Field { of, name, optional: false }, ty)
                }
                Step::Index(mut at) => {
                    self.fresh(&mut at);
                    let ty = if let Type::List(of) = &of.ty { (**of).clone() } else { Type::Wrong };
                    (ExprKind::Index { of, at: Box::new(at) }, ty)
                }
                Step::Key(mut at) => {
                    self.fresh(&mut at);
                    let ty = if let Type::Dictionary(of) = &of.ty { (**of).clone() } else { Type::Wrong };
                    (ExprKind::Key { of, at: Box::new(at) }, Type::optional(ty))
                }
            };
            e = Expr { kind, ty, place };
        }
        e
    }

    fn alone(&mut self, e: &'a tree::Expr, all: &mut Vec<Statement>) {
        if self.ask.is_some() && self.asked_call(e, Role::Alone) {
            return;
        }
        match &e.kind {
            tree::ExprKind::Await { .. } | tree::ExprKind::Timer { .. } => self.later_value(e, Into::Nowhere, all),
            tree::ExprKind::Call { of, arguments } => {
                if let tree::ExprKind::Member { of, name, optional: false } = &of.kind
                    && CHANGES.contains(&name.text.as_str())
                    && let Some((first, steps)) = way_to(of)
                    && (self.names.get(first).is_some()
                        || matches!(self.world.meaning(self.file, first), Some(Meaning::Constant(_))))
                {
                    return all.extend(self.changed(of, first, steps, name, arguments, e.place));
                }
                let mark = self.mark();
                let call = self.call(of, arguments, None, Stands::Alone, e.place);
                match call.kind {
                    ExprKind::Call { .. } => all.push(Statement::Call(call)),
                    _ if self.mark() == mark && call.ty != Type::Wrong => {
                        self.error(e.place, "This value isn't used", "Leave it out");
                    }
                    _ => {}
                }
            }
            _ => {
                let value = self.expr(e, None);
                if value.ty == Type::Wrong {
                    return;
                }
                let help = match &e.kind {
                    tree::ExprKind::Unary(UnaryOp::Neg, of) => {
                        let source = self.written(of.place).trim();
                        format!("After a line break, `- {source}` with a space goes on with the line above")
                    }
                    _ => "Leave it out, or keep it with `let`".to_owned(),
                };
                self.error(e.place, "This value isn't used", help);
            }
        }
    }

    fn changed(
        &mut self,
        of: &'a tree::Expr,
        first: &'a str,
        steps: Vec<Way<'a>>,
        name: &'a Name,
        arguments: &'a [tree::Argument],
        place: Place,
    ) -> Option<Statement> {
        let source = self.written(of.place).trim();
        let shown = format!("`{source}.{}`", name.text);
        let start = Place { end: of.place.start + first.len() as u32, ..of.place };
        let before = self.mark();
        let Found { target, ty, may_miss, last } = self.way(first, start, steps, of.place)?;
        let args = Arg::all(arguments);
        if name.text == "toggle" {
            if ty != Type::Bool {
                let message =
                    format!("`toggle` turns a bool around, and {} is {}", quoted(source), self.told_type(&ty));
                self.fail(Mistake::error(place, message));
                return None;
            }
            if !args.is_empty() {
                self.error(place, "`toggle` takes nothing", format!("Write `{source}.toggle()`"));
            }
            if let Some(missing) = may_miss {
                self.told_inside(&Inside { missing, whole: place, before }, &target, None);
                return None;
            }
            let read = Box::new(self.read_at(&target, of.place));
            if let Type::Optional(_) = read.ty {
                let help = format!("Write `{source} = !({source} ?? false)`");
                self.error(of.place, format!("{} may be `nil`", quoted(source)), help);
                return None;
            }
            let value = Expr { kind: ExprKind::Unary(UnaryOp::Not, read), ty: Type::Bool, place };
            return Some(Statement::Change { target, how: Change::Set(value), place });
        }
        let Type::List(item) = ty else {
            let message = format!("`{}` changes a list, and {} is {}", name.text, quoted(source), self.told_type(&ty));
            let help = match (&ty, name.text.as_str()) {
                (Type::Optional(_), _) => "Take it with `if let`, and set it again".to_owned(),
                (Type::String, "append") => format!("Write `{source} += \"…\"`"),
                (Type::Dictionary(_), _) => format!("Write `{source}[key] = …`"),
                _ => "Only a list has items".to_owned(),
            };
            if ty != Type::Wrong {
                self.error(place, message, help);
            }
            return None;
        };
        let takes = change_takes(&name.text, &item);
        if name.text == "move"
            && let Some(to) = args.iter().find(|arg| arg.label.is_some_and(|label| label.text == "to"))
        {
            let Offered::Value(value) = to.value else { return None };
            let to = self.written(value.place).trim();
            let help = format!("Write `before: {to}`, or `before: {to} + 1` if the row moves down");
            self.error(place, "`list.move` takes `before:`, counted before the move", help);
            return None;
        }
        let matched = self.matched(&shown, vec![Candidate { form: 0, takes }], &args, Ties::default(), place)?;
        let mut given = matched.given.into_iter().filter_map(|(_, value)| match value {
            Value::Expr(e) => Some(e),
            Value::Binding(_) => None,
        });
        let first = given.next()?;
        if let Some(missing) = may_miss.or(last) {
            self.told_inside(&Inside { missing, whole: place, before }, &target, None);
            return None;
        }
        let how = match (name.text.as_str(), given.next()) {
            ("append", _) => Change::Append(first),
            ("remove", _) => Change::Remove { at: first },
            ("insert", Some(at)) => Change::Insert { value: first, at },
            (_, Some(before)) => Change::Move { from: first, before },
            _ => return None,
        };
        Some(Statement::Change { target, how, place })
    }

    fn emit(&mut self, name: &'a Name, arguments: &'a [tree::Argument], place: Place) -> Option<Statement> {
        let args = Arg::all(arguments);
        let Some(component) = self.component else {
            let help = "Send it in the component, or give the function what it needs";
            self.error(place, "Only a component sends events, and this function stands outside of one", help);
            return None;
        };
        if self.is_asked(name.place) {
            self.spot(Spot::Events(component));
        }
        let item = &self.world.components[component];
        let Some((_, event)) = item.events.iter().find(|(known, _)| known.text == name.text) else {
            let known: Vec<&str> = item.events.iter().map(|(name, _)| name.text.as_str()).collect();
            let near = super::close::closest(&name.text, known.iter().copied());
            let of = &item.tree.name.text;
            let help = match near {
                Some(near) => format!("Write `emit {near}(…)`"),
                None if known.is_empty() => format!("Write `event {}(…)` among the members of {of}", name.text),
                None => format!("It has {}, and another is written `event {}(…)`", listed(known), name.text),
            };
            let mistake = Mistake::error(name.place, format!("{of} has no event {}", quoted(&name.text))).help(help);
            self.stranger(&format!("event {}", name.text), mistake);
            return None;
        };
        self.sent.insert((component, event.0));
        let parameters = &self.world.events[event.0 as usize].parameters;
        let takes = parameters.iter().map(|(name, ty)| Takes::value(name, ty.clone(), true)).collect();
        let shown = quoted(&name.text);
        let matched = self.matched(&shown, vec![Candidate { form: 0, takes }], &args, Ties::default(), place)?;
        let given = self.by_place(matched.given, parameters.len()).into_iter().flatten().collect();
        Some(Statement::Emit { event: *event, given, place })
    }

    pub fn branch<T, U>(
        &mut self,
        branch: &'a tree::If<T>,
        mut check: impl FnMut(&mut Self, &'a [T]) -> Vec<U>,
    ) -> If<U> {
        let mark = self.names.open();
        let mut conditions = Vec::with_capacity(branch.conditions.len());
        for condition in &branch.conditions {
            conditions.push(match condition {
                tree::Condition::Is(e) => Condition::Is(self.condition(e)),
                tree::Condition::Has { name, value } => Condition::Has(self.has(name, value.as_ref())),
            });
        }
        let then = check(self, &branch.then);
        self.names.close(mark);
        let otherwise = branch.otherwise.as_ref().map(|otherwise| check(self, &otherwise.body)).unwrap_or_default();
        If { conditions, then, otherwise, place: branch.place }
    }

    fn condition(&mut self, e: &'a tree::Expr) -> Expr {
        let mut value = self.expr(e, Some(&Type::Bool));
        if let Type::Optional(_) = value.ty {
            let source = self.written(e.place).trim();
            let help = if value.ty.unwrapped() == &Type::Bool {
                format!("Write `{source} ?? false`")
            } else if source.chars().all(char::is_alphanumeric) {
                format!("Write `if let {source}`, or `{source} != nil`")
            } else {
                format!("Write `if let x = {source}`, or `{source} != nil`")
            };
            self.error(value.place, format!("{} may be `nil`, and `if` takes a bool", quoted(source)), help);
            value.ty = Type::Wrong;
            return value;
        }
        self.takes(value, &Type::Bool, "`if` takes")
    }

    fn has(&mut self, name: &'a Name, value: Option<&'a tree::Expr>) -> Let {
        if value.is_none() {
            self.asked_name(name.place, Role::Value);
        }
        let value = match value {
            Some(value) => self.expr(value, None),
            None => match self.names.get(&name.text) {
                Some(id) => self.read(id, name.place),
                None => match self.world.meaning(self.file, &name.text) {
                    Some(meaning) => self.meant(meaning, &name.text, name.place),
                    None => {
                        let near = self.near_value(&name.text);
                        self.unknown(name.place, Part::Name, &name.text, near);
                        wrong(name.place)
                    }
                },
            },
        };
        let ty = match &value.ty {
            Type::Optional(of) => (**of).clone(),
            Type::Wrong => Type::Wrong,
            Type::Nil => {
                self.error(value.place, "This is always `nil`", "Give a value that isn't always `nil`");
                Type::Wrong
            }
            _ => {
                let source = self.written(value.place).trim();
                let help = "Leave out the `let`, and use it as it is";
                self.error(value.place, format!("{} is never `nil`", quoted(source)), help);
                Type::Wrong
            }
        };
        Let { local: self.declared(name, ty, LocalKind::Let), value }
    }

    pub fn each<T, U>(&mut self, each: &'a tree::For<T>, check: impl FnOnce(&mut Self, &'a [T]) -> Vec<U>) -> For<U> {
        let list = self.expr(&each.list, None);
        let of = match &list.ty {
            Type::List(of) if is_blank(of) && **of != Type::Wrong => Type::Wrong,
            Type::List(of) => (**of).clone(),
            Type::Wrong => Type::Wrong,
            ty => {
                let ty = ty.clone();
                self.no_list(&list, &ty, &each.item.text);
                Type::Wrong
            }
        };
        if let (Type::List(inner), true) = (&list.ty, of == Type::Wrong)
            && let (true, Some(empty)) = (!is_settled(inner), super::blank(&list))
        {
            let help = "Give it a `let` with its type first, such as `let list: [string] = []`";
            self.error(list.place, format!("`{empty}` doesn't say which type it has"), help);
        }
        let mark = self.names.open();
        let item = self.declared(&each.item, of, LocalKind::Item);
        let index = each.index.as_ref().map(|index| self.declared(index, Type::Int, LocalKind::Index));
        let key = each.key.as_ref().map(|key| self.expr(key, None));
        let body = check(self, &each.body);
        self.names.close(mark);
        For { item, index, list, key, body, place: each.place }
    }

    fn no_list(&mut self, list: &Expr, ty: &Type, item: &str) {
        let source = self.written(list.place).trim();
        let (message, help) = match ty {
            Type::Optional(of) if matches!(**of, Type::List(_)) => {
                (format!("{} may be `nil`", quoted(source)), format!("Write `{source} ?? []`"))
            }
            Type::Dictionary(_) => (
                format!("`for` goes through a list, and {} is a dictionary", quoted(source)),
                format!("Write `for {item} in {source}.keys()`"),
            ),
            Type::Int => (
                "`for` goes through a list, and not up to a number".to_owned(),
                format!("Write `for {item} in range({source})`"),
            ),
            ty => (format!("`for` goes through a list, not {}", self.told_type(ty)), "Give it a list".to_owned()),
        };
        self.error(list.place, message, help);
    }
}

pub fn change_takes(name: &str, item: &Type) -> Vec<Takes<'static>> {
    let value = || Takes::value("item", item.clone(), true);
    let at = |name| Takes::value(name, Type::Int, true).labelled();
    match name {
        "append" => vec![value()],
        "insert" => vec![value(), at("at")],
        "remove" => vec![at("at")],
        _ => vec![at("from"), at("before")],
    }
}

pub enum Way<'a> {
    Field(&'a Name),
    At(&'a tree::Expr),
}

struct Found {
    target: Target,
    ty: Type,
    may_miss: Option<Missing>,
    last: Option<Missing>,
}

struct Inside {
    missing: Missing,
    whole: Place,
    before: (usize, usize),
}

struct Missing {
    place: Place,
    ty: Type,
}

pub fn way_to(e: &tree::Expr) -> Option<(&str, Vec<Way<'_>>)> {
    let mut steps = Vec::new();
    let mut e = e;
    loop {
        match &e.kind {
            tree::ExprKind::Name(name) => {
                steps.reverse();
                return Some((name, steps));
            }
            tree::ExprKind::Member { of, name, optional: false } => {
                steps.push(Way::Field(name));
                e = of;
            }
            tree::ExprKind::Index { of, at } => {
                steps.push(Way::At(at));
                e = of;
            }
            _ => return None,
        }
    }
}

fn bracket_in(text: &str) -> Option<usize> {
    let mut at = 0;
    while let Some(rest) = text.get(at..) {
        let end = if rest.starts_with("/*") {
            rest.find("*/")? + 2
        } else if rest.starts_with("//") {
            rest.find('\n')?
        } else if rest.starts_with(']') {
            return Some(at);
        } else {
            rest.chars().next()?.len_utf8()
        };
        at += end;
    }
    None
}

fn renamed(text: &str, key: &str, name: &str) -> Option<String> {
    let mut parts = text.split(key);
    let mut made = parts.next()?.to_owned();
    for part in parts {
        let is_inside = made.ends_with(|c: char| c.is_alphanumeric() || "_.\"".contains(c));
        if is_inside && !made.ends_with("...") || part.trim_start().starts_with('?') {
            return None;
        }
        made.push_str(name);
        made.push_str(part);
    }
    Some(made)
}
