use super::checked::{
    self, Action, Awaited, BinaryOp, Block, Called, Case, Change, Condition, Expr, ExprKind, FunctionBody, If, Let,
    Local, LocalId, LocalKind, Modifier, Page, Statement, Step, Switch, Target, Type, UnaryOp, Value, View,
};
use super::measure::each_part;
use crate::next::place::Place;

struct Ahead {
    acts: Vec<bool>,
    locals: Vec<Local>,
    written: usize,
}

type Body = Vec<Statement>;

pub(super) fn with_calls_ahead(page: &Page) -> Option<Page> {
    let gives_after_actions = |function: &checked::Function| {
        matches!(function.body, FunctionBody::Actions(_)) && function.result != Type::Nil && !function.waits
    };
    let acts: Vec<bool> = page.functions.iter().map(gives_after_actions).collect();
    if !acts.contains(&true) {
        return None;
    }
    let mut page = page.clone();
    let written = page.locals.len();
    let mut ahead = Ahead { acts, locals: std::mem::take(&mut page.locals), written };
    for function in &mut page.functions {
        if let FunctionBody::Actions(body) = &mut function.body {
            ahead.body(body);
        }
    }
    for component in &mut page.components {
        component.handlers.iter_mut().for_each(|handler| ahead.action(&mut handler.action));
        ahead.views(&mut component.views);
    }
    page.locals = ahead.locals;
    Some(page)
}

fn read(local: LocalId, ty: Type, place: Place) -> Expr {
    Expr { kind: ExprKind::Local(local), ty, place }
}

fn target(local: LocalId) -> Target {
    Target { local, steps: Vec::new() }
}

fn steps(target: &mut Target) -> impl Iterator<Item = &mut Expr> {
    target.steps.iter_mut().filter_map(|step| match step {
        Step::Index(at) | Step::Key(at) => Some(at),
        Step::Field(_) => None,
    })
}

fn as_written<'a>(given: impl IntoIterator<Item = &'a mut Expr>) -> Vec<&'a mut Expr> {
    let mut given: Vec<&mut Expr> = given.into_iter().collect();
    given.sort_by_key(|value| value.place.start);
    given
}

fn holds(around: Place, place: Place) -> bool {
    around.file == place.file && around.start <= place.start && place.end <= around.end
}

fn awaited(what: &mut Awaited) -> Vec<&mut Expr> {
    match what {
        Awaited::Extern { given, .. } | Awaited::Function { given, .. } => as_written(given.iter_mut().flatten()),
        Awaited::Sleep(seconds) => vec![seconds],
        Awaited::All(all) | Awaited::Race(all) => all.iter_mut().flat_map(awaited).collect(),
    }
}

fn tested(condition: &mut Condition) -> &mut Expr {
    match condition {
        Condition::Is(e) => e,
        Condition::Has(one) => &mut one.value,
    }
}

fn parts(e: &mut Expr) -> Vec<&mut Expr> {
    let around = e.place;
    match &mut e.kind {
        ExprKind::Join(all) | ExprKind::List(all) => all.iter_mut().collect(),
        ExprKind::Record(all) => {
            let mut all = as_written(all);
            all.sort_by_key(|value| !holds(around, value.place));
            all
        }
        ExprKind::Dictionary(pairs) => pairs.iter_mut().flat_map(|(key, value)| [key, value]).collect(),
        ExprKind::Copy { of, changes } => {
            [&mut **of].into_iter().chain(changes.iter_mut().map(|(_, value)| value)).collect()
        }
        ExprKind::Case { holds, .. } => holds.iter_mut().map(|holds| &mut **holds).collect(),
        ExprKind::Make { given, .. } => as_written(given.iter_mut().filter_map(|given| match &mut given.value {
            Value::Expr(e) => Some(e),
            Value::Binding(_) => None,
        })),
        ExprKind::Field { of, .. } | ExprKind::Widen(of) | ExprKind::Unary(_, of) => vec![of],
        ExprKind::Index { of, at } | ExprKind::Key { of, at } | ExprKind::Binary(_, of, at) => vec![of, at],
        ExprKind::Choose { condition, .. } => vec![condition],
        ExprKind::Switch(switch) => vec![&mut switch.value],
        ExprKind::Call { given, .. } => as_written(given.iter_mut().flatten()),
        _ => Vec::new(),
    }
}

fn read_kept(e: &mut Expr, written: &[Expr], kept: &[Expr]) {
    match written.iter().position(|at| at.place == e.place) {
        Some(at) => *e = kept[at].clone(),
        None => parts(e).into_iter().for_each(|part| read_kept(part, written, kept)),
    }
}

impl Ahead {
    fn acts_in(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Call { what: Called::Function(id), .. } if self.acts[id.0 as usize] => return true,
            ExprKind::Lambda { .. } => return false,
            _ => {}
        }
        let mut found = false;
        each_part(e, &mut |part| found = found || self.acts_in(part));
        found
    }

    fn local(&mut self, ty: &Type, kind: LocalKind, place: Place) -> LocalId {
        self.locals.push(Local { name: String::new(), ty: ty.clone(), kind, place });
        LocalId(self.locals.len() as u32 - 1)
    }

    fn kept(&mut self, value: Expr, kind: LocalKind, out: &mut Body) -> LocalId {
        let local = self.local(&value.ty, kind, value.place);
        out.push(Statement::Let(Let { local, value }));
        local
    }

    fn is_steady(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Nil
            | ExprKind::Bool(_)
            | ExprKind::Int(_)
            | ExprKind::Number(_)
            | ExprKind::Percent(_)
            | ExprKind::Pixels(_)
            | ExprKind::Color(_)
            | ExprKind::Text(_)
            | ExprKind::Cases
            | ExprKind::Lambda { .. } => true,
            ExprKind::Local(local) => local.0 as usize >= self.written || matches!(e.ty, Type::Function(..)),
            ExprKind::Widen(of) => self.is_steady(of),
            _ => false,
        }
    }

    fn values(&mut self, all: Vec<&mut Expr>, out: &mut Body) {
        let Some(last) = all.iter().rposition(|e| self.acts_in(e)) else { return };
        for (at, e) in all.into_iter().take(last + 1).enumerate() {
            self.value(e, out);
            if at < last {
                self.keep(e, out);
            }
        }
    }

    fn keep(&mut self, e: &mut Expr, out: &mut Body) {
        if !self.is_steady(e) {
            let after = read(LocalId(0), e.ty.clone(), e.place);
            let local = self.kept(std::mem::replace(e, after), LocalKind::Let, out);
            e.kind = ExprKind::Local(local);
        }
    }

    fn steps_once(&mut self, target: &mut Target, value: &mut Expr, out: &mut Body) {
        let written: Vec<Expr> = steps(target).map(|at| at.clone()).collect();
        if !written.iter().any(|at| self.acts_in(at)) {
            return;
        }
        for at in steps(target) {
            self.value(at, out);
            self.keep(at, out);
        }
        let kept: Vec<Expr> = steps(target).map(|at| at.clone()).collect();
        read_kept(value, &written, &kept);
    }

    fn value(&mut self, e: &mut Expr, out: &mut Body) {
        if !self.acts_in(e) {
            return;
        }
        match &mut e.kind {
            ExprKind::Call { what: Called::Function(id), given } if self.acts[id.0 as usize] => {
                self.values(as_written(given.iter_mut().flatten()), out);
                let what = Awaited::Function { function: *id, given: std::mem::take(given) };
                let local = self.local(&e.ty, LocalKind::Let, e.place);
                out.push(Statement::Await { what, timeout: None, into: Some(target(local)), place: e.place });
                e.kind = ExprKind::Local(local);
            }
            ExprKind::Binary(op @ (BinaryOp::And | BinaryOp::Or | BinaryOp::Coalesce), first, other)
                if self.acts_in(other) =>
            {
                self.value(first, out);
                let nothing = read(LocalId(0), first.ty.clone(), first.place);
                let first = std::mem::replace(&mut **first, nothing);
                let (ty, place) = (first.ty.clone(), first.place);
                let local = self.kept(first, LocalKind::Var, out);
                let first = read(local, ty, place);
                let other = self.set(local, other);
                let (condition, then, otherwise) = match op {
                    BinaryOp::And => (Condition::Is(first), other, Vec::new()),
                    BinaryOp::Or => (Condition::Is(first), Vec::new(), other),
                    _ => {
                        let there = self.local(&e.ty, LocalKind::Let, place);
                        (Condition::Has(Let { local: there, value: first }), Vec::new(), other)
                    }
                };
                out.push(Statement::If(If { conditions: vec![condition], then, otherwise, place: e.place }));
                e.kind = ExprKind::Local(local);
            }
            ExprKind::Choose { condition, then, otherwise } if self.acts_in(then) || self.acts_in(otherwise) => {
                self.value(condition, out);
                let local = self.unset(&e.ty, e.place, out);
                let conditions = vec![Condition::Is((**condition).clone())];
                let (then, otherwise) = (self.set(local, then), self.set(local, otherwise));
                out.push(Statement::If(If { conditions, then, otherwise, place: e.place }));
                e.kind = ExprKind::Local(local);
            }
            ExprKind::Switch(switch)
                if switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise).any(|e| self.acts_in(e)) =>
            {
                self.value(&mut switch.value, out);
                let local = self.unset(&e.ty, e.place, out);
                let mut cases = Vec::with_capacity(switch.cases.len());
                for case in &mut switch.cases {
                    cases.push(Case { patterns: case.patterns.clone(), body: self.set(local, &mut case.body) });
                }
                let otherwise = switch.otherwise.as_mut().map(|e| self.set(local, e));
                let value = switch.value.clone();
                out.push(Statement::Switch(Switch { value, cases, otherwise, place: switch.place }));
                e.kind = ExprKind::Local(local);
            }
            _ => self.values(parts(e), out),
        }
    }

    fn unset(&mut self, ty: &Type, place: Place, out: &mut Body) -> LocalId {
        let nothing = Expr { kind: ExprKind::Nil, ty: ty.clone(), place };
        self.kept(nothing, LocalKind::Var, out)
    }

    fn set(&mut self, local: LocalId, value: &mut Expr) -> Body {
        let mut body = Vec::new();
        self.value(value, &mut body);
        body.push(Statement::Change { target: target(local), how: Change::Set(value.clone()), place: value.place });
        body
    }

    fn action(&mut self, action: &mut Action) {
        self.body(&mut action.body);
    }

    fn body(&mut self, body: &mut Body) {
        for statement in std::mem::take(body) {
            self.statement(statement, body);
        }
    }

    fn statement(&mut self, mut statement: Statement, out: &mut Body) {
        match &mut statement {
            Statement::Let(one) => self.value(&mut one.value, out),
            Statement::Change { target, how, .. } => {
                if let Change::Set(value) = how {
                    self.steps_once(target, value, out);
                }
                let mut all: Vec<&mut Expr> = steps(target).collect();
                match how {
                    Change::Set(value) | Change::Append(value) | Change::Remove { at: value } => all.push(value),
                    Change::Insert { value, at } => all.extend(as_written([value, at])),
                    Change::Move { from, before } => all.extend(as_written([from, before])),
                }
                self.values(all, out);
            }
            Statement::Call(call) => self.values(parts(call), out),
            Statement::Emit { given, .. } => self.values(as_written(given), out),
            Statement::Animate { curve, body, .. } => {
                self.value(curve, out);
                self.body(body);
            }
            Statement::Timer { seconds, body, into, .. } => {
                self.values(into.iter_mut().flat_map(steps).chain([seconds]).collect(), out);
                self.body(body);
            }
            Statement::Await { what, timeout, into, .. } => {
                let around = into.iter_mut().flat_map(steps).chain(timeout);
                self.values(around.chain(awaited(what)).collect(), out);
            }
            Statement::If(branch) => {
                let place = branch.place;
                let nothing = If { conditions: Vec::new(), then: Vec::new(), otherwise: Vec::new(), place };
                return self.branch(std::mem::replace(branch, nothing), out);
            }
            Statement::For(each) => {
                self.value(&mut each.list, out);
                self.body(&mut each.body);
            }
            Statement::Switch(switch) => {
                self.value(&mut switch.value, out);
                let bodies = switch.cases.iter_mut().map(|case| &mut case.body).chain(&mut switch.otherwise);
                bodies.for_each(|body| self.body(body));
            }
            Statement::Try { body, catch, .. } => {
                self.body(body);
                self.body(catch);
            }
            Statement::Return { value, .. } => value.iter_mut().for_each(|value| self.value(value, out)),
        }
        out.push(statement);
    }

    fn branch(&mut self, mut branch: If<Statement>, out: &mut Body) {
        self.value(tested(&mut branch.conditions[0]), out);
        let acts = |condition: &mut Condition| self.acts_in(tested(condition));
        let Some(apart) = branch.conditions.iter_mut().skip(1).position(acts) else {
            self.body(&mut branch.then);
            self.body(&mut branch.otherwise);
            return out.push(Statement::If(branch));
        };
        let place = branch.place;
        let is = |kind| Expr { kind, ty: Type::Bool, place };
        let mut otherwise = std::mem::take(&mut branch.otherwise);
        let taken = (!otherwise.is_empty()).then(|| self.kept(is(ExprKind::Bool(false)), LocalKind::Var, out));
        if let Some(taken) = taken {
            let how = Change::Set(is(ExprKind::Bool(true)));
            branch.then.insert(0, Statement::Change { target: target(taken), how, place });
        }
        let conditions = branch.conditions.split_off(apart + 1);
        let then = std::mem::take(&mut branch.then);
        self.branch(If { conditions, then, otherwise: Vec::new(), place }, &mut branch.then);
        out.push(Statement::If(branch));
        if let Some(taken) = taken {
            let taken = is(ExprKind::Local(taken));
            let conditions = vec![Condition::Is(is(ExprKind::Unary(UnaryOp::Not, Box::new(taken))))];
            self.body(&mut otherwise);
            out.push(Statement::If(If { conditions, then: otherwise, otherwise: Vec::new(), place }));
        }
    }

    fn views(&mut self, views: &mut [View]) {
        for view in views {
            match view {
                View::BuiltIn(view) => {
                    self.block(&mut view.block);
                    self.modifiers(&mut view.modifiers);
                }
                View::Component(used) => {
                    self.views(&mut used.content);
                    used.slots.iter_mut().for_each(|slot| self.block(slot));
                    self.modifiers(&mut used.modifiers);
                    used.heard.iter_mut().for_each(|heard| self.action(&mut heard.action));
                }
                View::If(branch) => {
                    self.views(&mut branch.then);
                    self.views(&mut branch.otherwise);
                }
                View::For { each, on_move } => {
                    self.views(&mut each.body);
                    on_move.iter_mut().for_each(|action| self.action(action));
                }
                View::Switch(switch) => {
                    let bodies = switch.cases.iter_mut().map(|case| &mut case.body).chain(&mut switch.otherwise);
                    bodies.for_each(|views| self.views(views));
                }
                View::Slot { otherwise, .. } => self.views(otherwise),
                View::Let(_) | View::Content(_) => {}
            }
        }
    }

    fn block(&mut self, block: &mut Option<Block>) {
        block.iter_mut().for_each(|block| self.views(&mut block.views));
    }

    fn modifiers(&mut self, modifiers: &mut [Modifier]) {
        for modifier in modifiers {
            match modifier {
                Modifier::BuiltIn { block, .. } => self.block(block),
                Modifier::On { action, .. } => self.action(action),
                Modifier::Extern { .. } | Modifier::Environment { .. } => {}
            }
        }
    }
}
