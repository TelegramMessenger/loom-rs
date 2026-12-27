use std::collections::BTreeSet;

use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{
    Argument, BinaryOp, Block, BlockBody, Catch, Change, Condition, Constant, Else, Expr, ExprKind, For, If, Name,
    Statement, Step, Target, UnaryOp,
};

use super::Writer;
use super::exprs::or;
use super::make::{self, expr, made};
use crate::know::ty::Ty;
use crate::know::{Owner, Use};
use crate::old::tree::{self, ExprKind as Old, Statement as Was, Word};

const LONGEST: f64 = 10.0;

impl<'a> Writer<'a> {
    pub fn block(&mut self, event: &str, body: &[Was], place: Place) -> Block {
        let was = (std::mem::replace(&mut self.event_uses, false), std::mem::replace(&mut self.event, event.into()));
        let was_moved = std::mem::replace(&mut self.move_uses, false);
        let name = match event {
            "onChange" => self.unused("now", "new", place),
            "onLink" => "url",
            "onReveal" | "reveal" => "action",
            "onAccessibilityAction" | "accessibilityAction" => "i",
            _ => self.unused("e", "event1", place),
        };
        let was_name = std::mem::replace(&mut self.event_name, name.into());
        let mut statements = self.statements(body);
        if std::mem::replace(&mut self.move_uses, was_moved) {
            let places = self.moved_places(place);
            statements.splice(0..0, places);
        }
        let is_used = std::mem::replace(&mut self.event_uses, was.0);
        self.event = was.1;
        self.event_name = was_name;
        let names = if is_used { vec![make::name(name)] } else { Vec::new() };
        Block { names, body: BlockBody::Actions(statements), place }
    }

    fn unused(&self, name: &'static str, other: &'static str, place: Place) -> &'static str {
        let text = &self.project.sources[self.file].text;
        let body = text.get(place.start as usize..place.end as usize).unwrap_or_default();
        let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
        let is_used = body.split(|c: char| !is_part(c)).any(|word| word.split('.').next() == Some(name));
        if is_used { other } else { name }
    }

    fn row_found(&self, list: Expr, field: &str) -> Expr {
        let wanted = make::member(make::named(&self.event_name), field);
        let item = self.move_key.clone().unwrap_or_else(|| make::named("item"));
        let body = Box::new(made(ExprKind::Binary(BinaryOp::Eq, Box::new(item), Box::new(wanted))));
        let each = made(ExprKind::Lambda { names: vec![make::name("item")], body });
        make::method(list, "findIndex", vec![each])
    }

    fn moved_places(&mut self, place: Place) -> Vec<Statement> {
        let Some(list) = self.moved.clone() else { return Vec::new() };
        let what = "a moved row is told by its key now; if the app holds this list, send the keys, as nothing can be searched in it";
        self.look(place, "a row's place in .onMove", what);
        let constant = |name: &str, value: Expr| {
            let place = Place::default();
            Statement::Let(Constant { name: make::name(name), ty: None, value, place })
        };
        let binary = |op, a: Expr, b: Expr| made(ExprKind::Binary(op, Box::new(a), Box::new(b)));
        let named = make::named;
        let is_last = binary(BinaryOp::Lt, named("next"), make::int(0));
        let last = binary(BinaryOp::Sub, make::method(list.clone(), "count", Vec::new()), make::int(1));
        let is_below = binary(BinaryOp::Gt, named("next"), named("from"));
        let above = binary(BinaryOp::Sub, named("next"), make::int(1));
        let nowhere = Place::default();
        let rest = super::exprs::choose(is_below, above, named("next"), nowhere);
        vec![
            constant("from", self.row_found(list.clone(), "key")),
            constant("next", self.row_found(list, "before")),
            constant("to", super::exprs::choose(is_last, last, rest, nowhere)),
        ]
    }

    pub fn statements(&mut self, body: &[Was]) -> Vec<Statement> {
        let depth = self.held.len();
        for statement in body.iter().rev().skip(1) {
            self.look_at_waits(statement);
        }
        let out = body.iter().flat_map(|statement| self.statement(statement)).collect();
        self.held.truncate(depth);
        out
    }

    fn look_at_waits(&mut self, statement: &Was) {
        let inside: Vec<&Vec<Was>> = match statement {
            Was::Emit { name, place, .. } => {
                let is_called = !matches!(self.owner, Owner::Component(..));
                if is_called && self.waits(&name.text, &mut BTreeSet::new()) {
                    let what = format!(
                        "{} waits, and what stands after it waits for it too now: before, it ran at once",
                        name.text
                    );
                    self.look(*place, "an event that waits", &what);
                }
                return;
            }
            _ => bodies(statement),
        };
        inside.into_iter().flatten().for_each(|statement| self.look_at_waits(statement));
    }

    fn waits(&self, handler: &str, seen: &mut BTreeSet<String>) -> bool {
        let Some(handler) = self.handler(handler) else { return false };
        seen.insert(handler.name.text.clone()) && handler.body.iter().any(|statement| self.has_a_wait(statement, seen))
    }

    fn has_a_wait(&self, statement: &Was, seen: &mut BTreeSet<String>) -> bool {
        let is_await = |e: &tree::Expr| matches!(e.kind, Old::Await { .. });
        match statement {
            Was::Local(local) => is_await(&local.value),
            Was::Change { change: tree::Change::Set(value), .. } => is_await(value),
            Was::Call(e) => is_await(e),
            Was::Emit { name, .. } => self.waits(&name.text, seen),
            _ => bodies(statement).into_iter().flatten().any(|statement| self.has_a_wait(statement, seen)),
        }
    }

    fn statement(&mut self, statement: &Was) -> Vec<Statement> {
        let one = match statement {
            Was::Change { target, change, place } => return self.changed(target, change, *place).into_iter().collect(),
            Was::Cancel { name, place } => {
                let new = Name { text: self.renamed(&name.text), place: name.place };
                let timer = expr(ExprKind::Name(new.text.clone()), name.place);
                let cancel = make::method(timer, "cancel", Vec::new());
                let cancel = Statement::Do(Expr { place: *place, ..cancel });
                let is_held = self.held.iter().any(|(known, _)| *known == name.text);
                if is_held || !self.know.target_type(name).is_optional() {
                    return vec![cancel];
                }
                let conditions = vec![Condition::Has { name: new, value: None }];
                Statement::If(If { conditions, then: vec![cancel], otherwise: None, place: *place })
            }
            Was::Emit { name, arguments, place } => self.sent(name, arguments, *place),
            Was::Animate { seconds, body, place } => {
                let seconds = seconds.unwrap_or(0.25);
                if seconds <= 0.0 {
                    return self.statements(body);
                }
                let curve = self.curve_text("default", Some(&make::number(seconds.min(LONGEST))));
                let curve = curve.unwrap_or_else(|| make::dot("ease"));
                Statement::Animate { curve, body: self.statements(body), place: *place }
            }
            Was::Timer { into, timer, place } => self.timer(into, timer, *place),
            Was::If(it) => {
                let changed = changes(&it.then);
                let depth = self.held.len();
                let conditions = self.conditions(&it.condition, &changed);
                let then = self.statements(&it.then);
                self.held.truncate(depth);
                let otherwise = it.otherwise.as_ref().map(|other| {
                    let body = self.statements(&other.body);
                    Else { body, place: other.place }
                });
                Statement::If(If { conditions, then, otherwise, place: it.place })
            }
            Was::Call(e) => match self.acted(e) {
                Some(statement) => statement,
                None => return Vec::new(),
            },
            Was::Local(local) => {
                let constant = self.constant(local);
                match local.word {
                    Word::Let => Statement::Let(constant),
                    _ => Statement::Var(constant),
                }
            }
            Was::For { item, index, list, body, place } => {
                let ty = self.ty(list);
                let list = match ty.plain() {
                    Ty::Int | Ty::Number => {
                        let count = self.value(list, &Ty::Int);
                        make::function("range", vec![count])
                    }
                    Ty::Unknown => self.natural(list),
                    ty => self.value(list, ty),
                };
                let body = self.statements(body);
                let (item, index) = (item.clone(), index.clone());
                Statement::For(For { item, index, list, key: None, body, modifiers: Vec::new(), place: *place })
            }
            Was::Try { body, error, catch, catch_place, place } => {
                let body = self.statements(body);
                let catch = Catch { error: error.clone(), body: self.statements(catch), place: *catch_place };
                Statement::Try { body, catch, place: *place }
            }
            Was::Return { value, place } => {
                let want = self.returns.clone();
                Statement::Return { value: value.as_ref().map(|e| self.value(e, &want)), place: *place }
            }
        };
        vec![one]
    }

    pub fn constant(&mut self, local: &tree::Local) -> Constant {
        let ty = self.slot_type(&local.name);
        let value = self.value(&local.value, &ty);
        let ty = self.needed_type(&ty, &local.value, local.ty.as_ref(), &local.name.text);
        Constant { name: local.name.clone(), ty, value, place: local.place }
    }

    pub fn ask_what_the_app_hears(&mut self, event: &str, place: Place, ty: &Ty) {
        if *ty.plain() == Ty::BuiltIn("Frame") {
            let what = format!("the app hears a Frame in \"{event}\": its `rootX` and `rootY` are `x` and `y` now");
            self.ask(place, "a Frame for the app", &what);
        }
        if let Some(now) = super::page::color_now(ty) {
            let what = format!("the app heard a text or numbers in \"{event}\", and hears {now} now");
            self.ask(place, super::page::COLORED, &what);
        }
    }

    fn was_color(&self, e: &tree::Expr) -> bool {
        match (&e.kind, self.know.used(e)) {
            (Old::Name(_), Some(crate::know::Use::Slot(at))) => self.know.was_color(*at),
            (Old::Field { of, name, .. }, _) => {
                matches!(self.ty(of).plain(), Ty::Declared(id) if !self.know.colored.contains(&(*id, name.text.clone())))
            }
            _ => false,
        }
    }

    pub fn sent(&mut self, name: &Name, arguments: &[tree::Expr], place: Place) -> Statement {
        let types: Vec<Ty> = self
            .know
            .events
            .get(&(self.file, name.text.clone()))
            .map(|given| given.iter().map(|(_, ty)| ty.clone()).collect())
            .unwrap_or_default();
        let is_heard_here = self.is_heard_in_a_page(&name.text);
        let values = arguments.iter().enumerate().map(|(i, e)| {
            let want = types.get(i).cloned().unwrap_or_default();
            if !is_heard_here && !self.was_color(e) {
                self.ask_what_the_app_hears(&name.text, e.place, &want);
            }
            make::plain(self.value(e, &want))
        });
        let mut values: Vec<Argument> = values.collect();
        if values.len() < types.len() {
            values.resize_with(types.len(), || make::plain(make::made(ExprKind::Nil)));
            let what =
                format!("{} is sent with {} of its values here: the others are nil now", name.text, arguments.len());
            self.look(place, "an event sent with fewer values", &what);
        }
        let is_heard = self.know.reaches.contains_key(&Owner::Handler(self.file, name.text.clone()));
        if is_heard && !matches!(self.owner, Owner::Component(..)) {
            let of = expr(ExprKind::Name(self.handler_name(&name.text)), name.place);
            return Statement::Do(Expr { place, ..make::call(of, values) });
        }
        let name = Name { text: self.event_name(&name.text, name.place), place: name.place };
        Statement::Emit { name, arguments: values, place }
    }

    fn acted(&mut self, e: &tree::Expr) -> Option<Statement> {
        let (call, timeout) = match &e.kind {
            Old::Await { call, timeout } => (&**call, Some(timeout)),
            _ => (e, None),
        };
        if let Old::Call { path, arguments } = &call.kind {
            let name = path.iter().map(|name| name.text.as_str()).collect::<Vec<_>>().join(".");
            if name == "time.cancelAwaits" {
                if !self.is_latest {
                    let what =
                        "it ended every wait of the page: put `latest` before the handler that has to start anew";
                    self.ask(e.place, "time.cancelAwaits()", what);
                }
                return None;
            }
            if name == "ui.pass" && self.is_keyed {
                return Some(Statement::Do(expr(make::function("ui.pass", Vec::new()).kind, e.place)));
            }
            if name == "ui.pass" {
                self.ask(e.place, "ui.pass()", "say when the key is taken: .onKey(key, when: condition) { … }");
                return None;
            }
            if let Some((file, function)) = self.know.called_from(self.file, path) {
                let owner = Owner::Function(file, function.name.text.clone());
                if matches!(self.owner, Owner::Component(..)) && self.know.is_action(&owner) {
                    let values = self.arguments_for(&function.parameters, arguments);
                    let name = &function.name.text;
                    let name = Name { text: self.know.sent_name(name), place: path[path.len() - 1].place };
                    return Some(Statement::Emit { name, arguments: values, place: e.place });
                }
            }
            if timeout.is_none() {
                use loom_compiler::next::syntax::CodeKind;
                let was = std::mem::replace(&mut self.called_as, CodeKind::Action);
                let value = self.natural(e);
                self.called_as = was;
                return Some(Statement::Do(value));
            }
        }
        let value = self.natural(e);
        let can_stand = matches!(value.kind, ExprKind::Call { .. } | ExprKind::Await { .. } | ExprKind::Timer { .. });
        can_stand.then_some(Statement::Do(value))
    }

    fn timer_key(&mut self, timer: &tree::Timer) {
        let Some(key) = &timer.key else { return };
        let is_shared = key.text().is_some_and(|text| {
            let quoted = format!("\"{text}\"");
            let source = &self.project.sources[self.file].text;
            let calls = ["debounce(", "throttle("];
            calls.iter().map(|call| source.matches(&format!("{call}{quoted}")).count()).sum::<usize>() > 1
        });
        let what = match key.text() {
            None => "its key was made from a value, so there was a timer for each, and there is one for all now",
            Some(_) if is_shared => {
                "another place has a timer with this key, and they were one: put the block into a func that both call"
            }
            Some(_) => return,
        };
        self.ask(timer.place, "a timer with a key", what);
    }

    fn timer(&mut self, into: &tree::Into, timer: &tree::Timer, place: Place) -> Statement {
        self.timer_key(timer);
        let seconds = Box::new(self.number(&timer.seconds));
        let body = self.statements(&timer.body);
        let value = expr(ExprKind::Timer { kind: timer.kind, seconds, body }, timer.place);
        match into {
            tree::Into::Nothing => Statement::Do(Expr { place, ..value }),
            tree::Into::Local(word, name) => {
                let constant = Constant { name: name.clone(), ty: None, value, place };
                if *word == Word::Let { Statement::Let(constant) } else { Statement::Var(constant) }
            }
            tree::Into::State(name) => {
                let name = Name { text: self.renamed(&name.text), place: name.place };
                let target = Target { place: name.place, name, steps: Vec::new() };
                Statement::Change { target, how: Change::Set, value, place }
            }
        }
    }

    fn changed(&mut self, target: &tree::Target, change: &tree::Change, place: Place) -> Option<Statement> {
        let whole = self.know.target_type(&target.name);
        let mut ty = whole.clone();
        let mut steps = Vec::new();
        if let Some(index) = &target.index {
            let is_map = matches!(ty.plain(), Ty::Map(_));
            let at = if is_map { self.words(index) } else { self.value(index, &Ty::Int) };
            steps.push(Step::At(at));
            ty = ty.element();
        }
        if let Some(field) = &target.field {
            let is_map = matches!(ty.plain(), Ty::Map(_));
            let new = if is_map { field.clone() } else { self.field_s_name(&ty, field) };
            steps.push(if is_map { Step::At(make::text(&field.text)) } else { Step::Field(new) });
            ty = if is_map { ty.element() } else { self.field_type(&ty, &field.text) };
        }
        let name = Name { text: self.renamed(&target.name.text), place: target.name.place };
        let new = Target { name, steps, place: target.place };
        let set = |how: Change, value: Expr| Some(Statement::Change { target: new.clone(), how, value, place });
        let current = || {
            let start = expr(ExprKind::Name(new.name.text.clone()), Place::default());
            new.steps.iter().fold(start, |of, step| match step {
                Step::Field(name) => make::member(of, &name.text),
                Step::At(at) => made(ExprKind::Index { of: Box::new(of), at: Box::new(at.clone()) }),
            })
        };
        let act = |name: &str, arguments: Vec<Argument>| {
            let of = expr(current().kind, new.place);
            Some(Statement::Do(expr(make::call(make::member(of, name), arguments).kind, place)))
        };
        match change {
            tree::Change::Set(e) => set(Change::Set, self.value(e, &ty)),
            tree::Change::Toggle => {
                let now = current();
                let of = Box::new(if ty.is_optional() { or(now, make::yes(false)) } else { now });
                set(Change::Set, made(ExprKind::Unary(UnaryOp::Not, of)))
            }
            tree::Change::By(op, e) => {
                let is_text = ty.plain() == &Ty::Text;
                let value = if is_text { self.words(e) } else { self.fitting_step(e, &ty) };
                let how = match op {
                    BinaryOp::Add => Change::Add,
                    BinaryOp::Sub => Change::Subtract,
                    BinaryOp::Mul => Change::Multiply,
                    op => {
                        let value = made(ExprKind::Binary(*op, Box::new(current()), Box::new(value)));
                        return set(Change::Set, value);
                    }
                };
                if ty.is_optional() {
                    let empty = self.empty(ty.plain()).unwrap_or_else(|| make::int(0));
                    if ty.plain().is_numeric() {
                        self.look(place, "a number that may be nil", "nil gave nothing here, and counts as 0 now");
                    }
                    let now = or(current(), empty);
                    return set(Change::Set, made(ExprKind::Binary(*op, Box::new(now), Box::new(value))));
                }
                set(how, value)
            }
            tree::Change::Append(e) => {
                let item = self.value(e, &ty.element());
                act("append", vec![make::plain(item)])
            }
            tree::Change::Remove(e) => {
                let at = self.value(e, &Ty::Int);
                act("remove", vec![make::labelled("at", at)])
            }
            tree::Change::Move(from, to) => {
                if self.event == "onMove" && [from, to].iter().all(|e| self.is_move_event(e)) {
                    self.event_uses = true;
                    let find = |field: &str| self.row_found(current(), field);
                    let is_last = made(ExprKind::Binary(
                        BinaryOp::Eq,
                        Box::new(make::member(make::named(&self.event_name), "before")),
                        Box::new(made(ExprKind::Nil)),
                    ));
                    let count = make::method(current(), "count", Vec::new());
                    let before = super::exprs::choose(is_last, count, find("before"), Place::default());
                    return act("move", vec![make::labelled("from", find("key")), make::labelled("before", before)]);
                }
                let what = "list.move(from:, before:) names the row that it stands before, and no longer its new place";
                self.ask(place, "a move in a list", what);
                let (from, to) = (self.value(from, &Ty::Int), self.value(to, &Ty::Int));
                act("move", vec![make::labelled("from", from), make::labelled("before", to)])
            }
        }
    }

    fn fitting_step(&mut self, e: &tree::Expr, ty: &Ty) -> Expr {
        match ty.plain() {
            Ty::Int | Ty::Number | Ty::Px | Ty::List(_) => self.value(e, ty.plain()),
            _ => self.natural(e),
        }
    }

    fn is_move_event(&self, e: &tree::Expr) -> bool {
        matches!(self.know.used(e), Some(Use::Event("onMove", _)))
    }
}

pub fn changes(body: &[Was]) -> Vec<String> {
    let mut all = Vec::new();
    for statement in body {
        changes_in(statement, &mut all);
    }
    all
}

fn changes_in(statement: &Was, all: &mut Vec<String>) {
    let mut each = |body: &[Was]| all.extend(changes(body));
    match statement {
        Was::Change { target, .. } => all.push(target.name.text.clone()),
        Was::Animate { body, .. } | Was::For { body, .. } => each(body),
        Was::Timer { into, timer, .. } => {
            each(&timer.body);
            if let tree::Into::State(name) = into {
                all.push(name.text.clone());
            }
        }
        Was::Try { body, catch, .. } => {
            each(body);
            each(catch);
        }
        Was::If(it) => {
            each(&it.then);
            if let Some(other) = &it.otherwise {
                each(&other.body);
            }
        }
        _ => {}
    }
}

pub fn changes_in_views(views: &[tree::View]) -> Vec<String> {
    let mut all = Vec::new();
    for view in views {
        match view {
            tree::View::Call(call) => {
                let arguments = call.arguments.iter().chain(call.modifiers.iter().flat_map(|m| &m.arguments));
                for argument in arguments {
                    match &argument.value {
                        tree::Value::Actions(body, _) => all.extend(changes(body)),
                        tree::Value::Expr(e) => {
                            if let Old::Binding(name) = &e.kind {
                                all.push(name.text.clone());
                            }
                        }
                    }
                }
                all.extend(changes(call.action.as_deref().unwrap_or_default()));
                all.extend(changes_in_views(call.views.as_deref().unwrap_or_default()));
            }
            tree::View::If(it) => {
                all.extend(changes_in_views(&it.then));
                if let Some(other) = &it.otherwise {
                    all.extend(changes_in_views(&other.body));
                }
            }
            tree::View::For(it) => {
                all.extend(changes_in_views(&it.views));
                for argument in it.modifiers.iter().flat_map(|m| &m.arguments) {
                    if let tree::Value::Actions(body, _) = &argument.value {
                        all.extend(changes(body));
                    }
                }
            }
            tree::View::Slot(slot) => all.extend(changes_in_views(slot.views.as_deref().unwrap_or_default())),
            tree::View::Let(_) | tree::View::Content(_) => {}
        }
    }
    all
}

fn bodies(statement: &Was) -> Vec<&Vec<Was>> {
    match statement {
        Was::Animate { body, .. } | Was::For { body, .. } => vec![body],
        Was::Try { body, catch, .. } => vec![body, catch],
        Was::If(it) => std::iter::once(&it.then).chain(it.otherwise.iter().map(|other| &other.body)).collect(),
        _ => Vec::new(),
    }
}
