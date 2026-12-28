use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use loom_page::{Action, ActionOp, BinaryOp, Builtin, Instr, TimerTarget, UnaryOp, Value};

use super::checked::{
    self, Awaited, Called, Change, Condition, Expr, ExprKind, For, Function, FunctionBody, FunctionId, If, Let,
    LocalId, LocalKind, Overlap, Statement, Step, Switch, Target, Type, View,
};
use super::faults::{is_mark, is_marked_write};
use super::follows::{Again, Follows, Origin};
use super::functions::Found;
use super::measure::{each_part, has_index_at, held, uses, uses_of_field};
use super::page::app_name;
use super::scope::{Bound, Gone, Kept, Scope};
use super::waits::Flow;
use super::{MOST_LOCALS, MOST_PARAMETERS, Result, Writer, later, too_long};
use crate::next::mistake::Mistake;
use crate::next::place::Place;

pub(super) type Ops = Vec<ActionOp>;

pub(super) const ANY: i32 = -1;
const MOST_OPS: usize = 1024;
const MOST_WRITTEN: usize = 4096;
const MOST_EVENT_VALUES: usize = 64;
const DEEPEST: usize = 16;

fn var(local: LocalId) -> i32 {
    ANY - 1 - local.0 as i32
}

pub(super) fn bind_kept(scope: &mut Scope) {
    let component = scope.component();
    for one in scope.kept().to_vec().iter().filter(|one| one.component == component) {
        scope.bind(one.local, Bound::Local(one.at));
        scope.touch(var(one.local));
    }
}

fn levels(ops: &[ActionOp]) -> usize {
    let inside = ops.iter().map(|op| match op {
        write if is_marked_write(write) => 0,
        ActionOp::Animate { ops, .. } | ActionOp::Timer { ops, .. } => levels(ops),
        ActionOp::IfElse { then, otherwise, .. } => levels(then).max(levels(otherwise)),
        _ => 0,
    });
    1 + inside.max().unwrap_or(0)
}

fn is_named_inside(kind: LocalKind) -> bool {
    matches!(kind, LocalKind::Let | LocalKind::Item | LocalKind::Index | LocalKind::Given)
}

fn place(statement: &Statement) -> Place {
    match statement {
        Statement::Let(one) => one.value.place,
        Statement::Call(e) => e.place,
        Statement::If(branch) => branch.place,
        Statement::For(each) => each.place,
        Statement::Switch(switch) => switch.value.place,
        Statement::Change { place, .. }
        | Statement::Emit { place, .. }
        | Statement::Animate { place, .. }
        | Statement::Timer { place, .. }
        | Statement::Await { place, .. }
        | Statement::Try { place, .. }
        | Statement::Return { place, .. } => *place,
    }
}

type ActionCall<'a> = (&'a Function, &'a [Statement], &'a [Option<Expr>]);

struct Spot<'a> {
    root: Root,
    steps: Vec<Into<'a>>,
    gone: Vec<Gone>,
}

impl Spot<'_> {
    fn are_told(&mut self) {
        for step in &mut self.steps {
            if let Into::Index(_, place) = step {
                *place = None;
            }
        }
    }
}

impl Into<'_> {
    fn place(&self) -> Option<Place> {
        if let Into::Index(_, place) = self { *place } else { None }
    }
}

#[derive(Clone)]
enum Into<'a> {
    Field(&'a str),
    Index(At<'a>, Option<Place>),
    Key(At<'a>),
}

#[derive(Clone)]
enum At<'a> {
    Given(&'a Expr, Scope<'a>),
    Local(i32),
}

#[derive(Default)]
pub(super) struct Before {
    pub names: Vec<i32>,
    pub ops: Ops,
}

#[derive(Clone, Copy)]
enum Root {
    State(i32),
    Local(i32),
}

pub(super) struct Heard<'a> {
    pub action: &'a checked::Action,
    pub scope: Scope<'a>,
    known: i32,
}

pub(super) struct Apart<'a> {
    action: &'a checked::Action,
    scope: Scope<'a>,
    kept: Vec<(usize, LocalId)>,
    handler: Rc<str>,
}

#[derive(Clone, Default)]
pub(super) struct Touched {
    all: bool,
    states: Vec<i32>,
}

#[derive(Default)]
struct States {
    is_deep: bool,
    found: Vec<i32>,
    seen: Vec<usize>,
}

#[derive(Default)]
pub(super) struct Asked {
    lets: BTreeMap<usize, Asks>,
    parts: Vec<LocalId>,
}

#[derive(Clone, Copy)]
pub(super) struct Reading {
    pub times: usize,
    pub is_direct: bool,
    pub is_in_loop: bool,
}

impl Default for Reading {
    fn default() -> Reading {
        Reading { times: 1, is_direct: false, is_in_loop: false }
    }
}

struct Asks {
    local: LocalId,
    is_before_loop: bool,
    times: usize,
    is_direct: bool,
}

#[derive(Default)]
pub(super) struct Late<'a> {
    pub values: Vec<LocalId>,
    pub can_go: Vec<LocalId>,
    pub component: Option<usize>,
    names: Vec<LocalId>,
    pub kept: Vec<Kept>,
    pub heard: Vec<(usize, LocalId, Bound<'a>)>,
    open: Vec<(usize, usize)>,
    looked_at: usize,
}

fn inside_a_dictionary(place: Place) -> Box<Mistake> {
    later(place, "A change inside a value of a dictionary")
}

impl<'a> Writer<'a> {
    pub(super) fn action(&mut self, action: &'a checked::Action, scope: Scope<'a>) -> Result<i32> {
        if let [Statement::Emit { event, given, .. }] = &action.body[..]
            && action.overlap == Overlap::Together
            && let Some(heard) = self.heard(*event, &scope)
            && heard.action.overlap == Overlap::Together
            && self.is_split(heard.action)
            && !given.iter().any(|value| self.read_states(value, &scope).contains(&ANY))
        {
            let mut inside = heard.scope;
            for (local, value) in heard.action.names.iter().zip(given) {
                inside.bind(*local, Bound::Given(value, scope.clone()));
            }
            return self.action(heard.action, inside);
        }
        self.action_after(Before::default(), action, scope)
    }

    pub(super) fn action_after(
        &mut self,
        before: Before,
        action: &'a checked::Action,
        scope: Scope<'a>,
    ) -> Result<i32> {
        self.body_after(before, &action.body, action.overlap, scope)
    }

    pub(super) fn body_after(
        &mut self,
        before: Before,
        body: &'a [Statement],
        overlap: Overlap,
        scope: Scope<'a>,
    ) -> Result<i32> {
        let written = std::mem::take(&mut self.written);
        self.at = body.first().map_or(self.at, place);
        let action = self.whole_body(before, body, overlap, scope);
        self.written = written;
        action
    }

    fn whole_body(&mut self, before: Before, body: &'a [Statement], overlap: Overlap, scope: Scope<'a>) -> Result<i32> {
        if overlap != Overlap::Together || self.splits(body) {
            return self.split_action(before, body, overlap, scope);
        }
        let mut ops: Ops = before.names.into_iter().map(|expr| ActionOp::Bind { expr }).collect();
        ops.extend(before.ops);
        let scope = self.begun(body, scope, Flow::WHOLE, &mut ops)?;
        ops.extend(self.statements(body, scope, Flow::WHOLE)?.0);
        self.fits(&ops)?;
        Ok(self.intern_action(super::waits::together(ops)))
    }

    pub(super) fn fits(&self, ops: &[ActionOp]) -> Result<()> {
        if ops.len() > MOST_OPS || levels(ops) > DEEPEST { Err(too_long(self.at)) } else { Ok(()) }
    }

    pub(super) fn is_split(&self, action: &checked::Action) -> bool {
        action.overlap != Overlap::Together || self.splits(&action.body)
    }

    pub(super) fn intern_action(&mut self, action: Action) -> i32 {
        if let Some(&known) = self.known_actions.get(&action) {
            return known;
        }
        let index = self.actions.len() as i32;
        self.known_actions.insert(action.clone(), index);
        if self.is_in_body {
            self.inside_bodies.insert(index);
        }
        self.actions.push(action);
        index
    }

    pub(super) fn splits(&self, body: &[Statement]) -> bool {
        self.kinds.splits(body)
    }

    pub(super) fn called(&self, e: &'a Expr) -> Option<ActionCall<'a>> {
        let ExprKind::Call { what: Called::Function(id), given } = &e.kind else { return None };
        let function = self.page.function(*id);
        match &function.body {
            FunctionBody::Actions(body) => Some((function, body, given)),
            FunctionBody::Value { .. } => None,
        }
    }

    pub(super) fn statements(
        &mut self,
        mut body: &'a [Statement],
        mut scope: Scope<'a>,
        flow: Flow,
    ) -> Result<(Ops, i32)> {
        let mut ops = Vec::new();
        while let Some((statement, rest)) = body.split_first() {
            body = rest;
            self.at = place(statement);
            self.written += 1;
            if self.written > MOST_WRITTEN {
                return Err(too_long(self.at));
            }
            self.refresh_for(statement, &mut scope, flow, &mut ops)?;
            self.see_own_changes(statement, &mut scope, flow, &mut ops)?;
            let renamed = match statement {
                Statement::Change { .. } | Statement::Emit { .. } => {
                    self.rows_that_change_their_key(statement, &mut scope, flow, &mut ops)?
                }
                _ => Vec::new(),
            };
            match statement {
                Statement::Let(one) => self.named(one, &mut scope, flow, &mut ops)?,
                Statement::Change { target, how, place: _ } => ops.push(self.change(target, how, &scope)?),
                Statement::Call(e) => {
                    if self.call_statement(statement, e, rest, &mut scope, flow, &mut ops)? {
                        return Ok((ops, 0));
                    }
                }
                Statement::Emit { event, given, .. } => {
                    scope.count = self.emit_event(*event, given, &scope, flow, &mut ops)?;
                }
                Statement::Animate { curve, body: inside, .. } => {
                    if self.splits(inside) {
                        let motion = self.motion(curve, &mut scope, flow, &mut ops)?;
                        let after = self.after(statement, rest, &scope, flow)?;
                        ops.push(self.animated(inside, motion, after, scope, flow)?);
                        return Ok((ops, 0));
                    }
                    let motion = self.motion(curve, &mut scope, flow, &mut ops)?;
                    let inside = self.statements(inside, scope.clone(), flow.inside())?.0;
                    ops.push(motion.of(inside));
                }
                Statement::Timer { .. } => self.timer_statement(statement, &mut scope, flow, &mut ops)?,
                Statement::If(branch) => {
                    let splits = self.splits(std::slice::from_ref(statement));
                    let flow =
                        if splits { flow.then(self.after(statement, rest, &scope, flow)?) } else { flow.inside() };
                    self.if_statement(branch, &mut scope, flow, &mut ops)?;
                    if splits {
                        return Ok((ops, 0));
                    }
                }
                Statement::Switch(switch) => {
                    let splits = self.splits(std::slice::from_ref(statement));
                    let subject = self.subject(&switch.value, &mut scope, flow, &mut ops)?;
                    let flow =
                        if splits { flow.then(self.after(statement, rest, &scope, flow)?) } else { flow.inside() };
                    self.switch_statement(switch, &subject, 0, &scope, flow, &mut ops)?;
                    if splits {
                        return Ok((ops, 0));
                    }
                }
                Statement::Await { .. } => {
                    ops.extend(self.awaited(statement, rest, scope, flow)?);
                    return Ok((ops, 0));
                }
                Statement::For(each) => {
                    ops.extend(self.for_statement(statement, each, rest, scope, flow)?);
                    return Ok((ops, 0));
                }
                Statement::Try { .. } => {
                    ops.extend(self.tried(statement, rest, scope, flow)?);
                    return Ok((ops, 0));
                }
                Statement::Return { value, .. } => {
                    ops.extend(self.returned(value.as_ref(), &scope, flow)?);
                    return Ok((ops, 0));
                }
            }
            self.keep_their_new_key(renamed, scope.count, &mut ops)?;
            self.touch_by(std::slice::from_ref(statement), &mut scope);
        }
        ops.extend(flow.end());
        Ok((ops, scope.count))
    }

    fn call_statement(
        &mut self,
        statement: &'a Statement,
        e: &'a Expr,
        rest: &'a [Statement],
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<bool> {
        let Some((function, inside, given)) = self.called(e) else {
            ops.push(self.app_action(e, scope)?);
            return Ok(false);
        };
        if let ExprKind::Call { what: Called::Function(id), .. } = &e.kind {
            self.ends(*id, e.place)?;
        }
        if self.splits(inside) {
            let after = self.after(statement, rest, scope, flow)?;
            ops.extend(self.function(function, inside, given, -1, after, scope.clone(), flow)?);
            return Ok(true);
        }
        let scope_of = self.parameters(function, inside, given, scope, flow, ops)?;
        self.deeper(e.place)?;
        let (more, count) = self.statements(inside, scope_of, flow.inside())?;
        self.depth -= 1;
        ops.extend(more);
        scope.count = count;
        Ok(false)
    }

    fn timer_statement(
        &mut self,
        statement: &'a Statement,
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<()> {
        let Statement::Timer { kind, seconds, body, into, place } = statement else { return Ok(()) };
        let is_named = matches!(kind, checked::TimerKind::Debounce | checked::TimerKind::Throttle);
        let key = if is_named { Some(self.timer_s_key(statement, *place, scope)?) } else { None };
        let delay = self.expression(seconds, scope)?;
        let target = self.timer_s_place(into.as_ref(), scope, flow, ops)?;
        let mut later = scope.clone();
        later.touch(ANY);
        let inside = self.statements(body, later, flow.alone())?.0;
        ops.push(ActionOp::Timer { kind: *kind, key, delay, target, ops: inside });
        Ok(())
    }

    pub(super) fn store(&mut self, expr: i32, scope: &mut Scope<'a>, flow: Flow, ops: &mut Ops) -> Result<i32> {
        let index = scope.count;
        if index >= MOST_LOCALS {
            return Err(too_long(self.at));
        }
        scope.count += 1;
        ops.push(if flow.is_split { ActionOp::SetLocal { index, expr } } else { ActionOp::Bind { expr } });
        Ok(index)
    }

    fn named(&mut self, one: &'a Let, scope: &mut Scope<'a>, flow: Flow, ops: &mut Ops) -> Result<()> {
        let local = self.page.local(one.local);
        let is_function = matches!(local.ty, Type::Function(..));
        let is_kept = local.kind != LocalKind::Var && self.never_changes(&one.value, scope);
        if is_function || is_kept {
            let given = Bound::Given(&one.value, scope.clone());
            scope.bind(one.local, given);
            if is_function {
                self.follows(one);
                scope.refreshed(one.local, 0);
            }
            return Ok(());
        }
        let expr = self.expression(&one.value, scope)?;
        let index = self.store(expr, scope, flow, ops)?;
        scope.bind(one.local, Bound::Local(index));
        Ok(())
    }

    fn never_changes(&self, e: &'a Expr, scope: &Scope<'a>) -> bool {
        self.is_plain(e, scope) && self.read_states(e, scope).is_empty() && !self.is_from_a_row(e, scope)
    }

    pub(super) fn parameters(
        &mut self,
        function: &'a Function,
        body: &'a [Statement],
        given: &'a [Option<Expr>],
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<Scope<'a>> {
        let mut inside = if function.of.is_some() { scope.component_s() } else { Scope::empty() };
        let from = scope.clone();
        for (parameter, given) in function.parameters.iter().zip(given) {
            let (value, from) = match (given, &parameter.default) {
                (Some(value), _) => (value, from.clone()),
                (None, Some(default)) => (default, inside.clone()),
                (None, None) => return Err(later(function.place, "This call")),
            };
            let once = reads(body, parameter.local) <= 1 && !self.changes_or_waits(body);
            if once || self.never_changes(value, &from) {
                inside.bind(parameter.local, Bound::Given(value, from));
                continue;
            }
            let expr = self.expression(value, &from.at(scope.count))?;
            let index = self.store(expr, scope, flow, ops)?;
            inside.bind(parameter.local, Bound::Local(index));
        }
        inside.count = scope.count;
        self.begun(body, inside, flow, ops)
    }

    fn changes_or_waits(&self, body: &'a [Statement]) -> bool {
        body.iter().any(|statement| !matches!(statement, Statement::Call(e) if self.called(e).is_none()))
            || self.splits(body)
    }

    fn app_action(&mut self, e: &'a Expr, scope: &Scope<'a>) -> Result<ActionOp> {
        let ExprKind::Call { what, given } = &e.kind else { return Err(later(e.place, "This statement")) };
        match what {
            Called::Extern(id) => {
                let external = self.page.external(*id);
                let function = self.app_function(&app_name(external));
                let args = self.app_s_values(*id, given, scope)?;
                Ok(ActionOp::Host { function, args })
            }
            Called::BuiltIn { name: "cancel", .. } => {
                let Some(Some(timer)) = given.first() else { return Err(later(e.place, "This call")) };
                Ok(ActionOp::CancelTimer { expr: self.expression(timer, scope)? })
            }
            Called::BuiltIn { name, form } => self.built_in_action(e, name, *form, given, scope),
            Called::Function(_) | Called::Local(_) => Err(later(e.place, "This call")),
        }
    }

    fn built_in_action(
        &mut self,
        e: &'a Expr,
        name: &str,
        form: usize,
        given: &'a [Option<Expr>],
        scope: &Scope<'a>,
    ) -> Result<ActionOp> {
        let function = match (name, form) {
            ("scroll.to", 0) => "scroll.to",
            ("scroll.to", 2) => "scroll.toOffset",
            ("scroll.to", _) => "scroll.toRow",
            ("ui.focus", _) => "ui.focus",
            ("ui.unfocus", _) => "ui.returnFocus",
            _ => return Err(later(e.place, name)),
        };
        let function = self.app_function(function);
        let written = given.iter().rposition(Option::is_some).map_or(0, |last| last + 1);
        let mut args = Vec::with_capacity(written);
        for value in &given[..written] {
            args.push(match value {
                Some(value) => self.expression(value, scope)?,
                None => self.intern(vec![Instr::Push(Value::string("nearest"))]),
            });
        }
        Ok(ActionOp::Host { function, args })
    }

    fn timer_s_key(&mut self, statement: &'a Statement, place: Place, scope: &Scope<'a>) -> Result<i32> {
        let this = (std::ptr::from_ref(statement).addr(), scope.component());
        let at = self.timers.iter().position(|timer| *timer == this).unwrap_or_else(|| {
            self.timers.push(this);
            self.timers.len() - 1
        });
        let mut code = vec![Instr::Push(Value::string(&format!("#{at}")))];
        let mut parts = 1;
        let mut row = scope.row.clone();
        while let Some(one) = row {
            let ty = one.key.map_or(&self.page.local(one.item).ty, |key| &key.ty);
            if !matches!(ty, Type::Int | Type::String) {
                return Err(later(place, "This timer in a row whose key isn't a number or a text"));
            }
            code.push(Instr::Push(Value::string("/")));
            match one.key {
                Some(key) => {
                    let key = self.code(key, &one.scope.at(scope.count))?;
                    append(&mut code, key);
                }
                None => self.is_name(one.item, &one.scope, place, &mut code)?,
            }
            parts += 2;
            row = one.scope.row.clone();
        }
        if parts > 1 {
            code.push(Instr::Concat(parts));
        }
        Ok(self.kept(code))
    }

    fn is_name(&mut self, local: LocalId, scope: &Scope<'a>, place: Place, code: &mut Vec<Instr>) -> Result<()> {
        match scope.bound(local) {
            Some(bound) => self.emit_bound(&bound, scope.count, place, code),
            None => Err(later(place, "This name")),
        }
    }

    pub(super) fn app_s_values(
        &mut self,
        id: checked::ExternId,
        given: &'a [Option<Expr>],
        scope: &Scope<'a>,
    ) -> Result<Vec<i32>> {
        let parameters = &self.page.external(id).parameters;
        if parameters.len() > MOST_PARAMETERS {
            return Err(later(self.page.external(id).place, "A function of the app with more than 16 parameters"));
        }
        let mut args = Vec::with_capacity(parameters.len());
        for (parameter, given) in parameters.iter().zip(given) {
            args.push(match (given, &parameter.default) {
                (Some(value), _) => self.expression(value, scope)?,
                (None, Some(default)) => self.expression(default, &Scope::empty())?,
                (None, None) => self.intern(vec![Instr::Push(Value::Null)]),
            });
        }
        Ok(args)
    }

    fn timer_s_place(
        &mut self,
        into: Option<&'a Target>,
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<TimerTarget> {
        let Some(into) = into else { return Ok(TimerTarget::Discard) };
        if scope.bound(into.local).is_some() {
            let spot = self.spot(into, scope)?;
            return match (spot.root, spot.steps.is_empty()) {
                (Root::State(slot), true) => Ok(TimerTarget::State(slot)),
                (Root::Local(local), true) => Ok(TimerTarget::Local(local)),
                _ => Err(later(self.page.local(into.local).place, "A timer in a part of a state")),
            };
        }
        if flow.is_split {
            let nothing = self.intern(vec![Instr::Push(Value::Null)]);
            let index = self.store(nothing, scope, flow, ops)?;
            scope.bind(into.local, Bound::Local(index));
            return Ok(TimerTarget::Local(index));
        }
        scope.push(into.local);
        Ok(TimerTarget::Bind)
    }

    fn if_statement(
        &mut self,
        branch: &'a If<Statement>,
        outer: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<()> {
        let mut scope = outer.clone();
        let cond = self.conditions(&branch.conditions, &mut scope, flow, ops)?;
        outer.count = scope.count;
        let mut then = Vec::new();
        let inside = self.begun(&branch.then, scope.clone(), flow, &mut then)?;
        then.extend(self.statements(&branch.then, inside, flow)?.0);
        let otherwise = self.statements(&branch.otherwise, scope, flow)?.0;
        ops.push(ActionOp::IfElse { cond, then, otherwise });
        Ok(())
    }

    fn conditions(
        &mut self,
        conditions: &'a [Condition],
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<i32> {
        let mut tests = Vec::new();
        for condition in conditions {
            let one = match condition {
                Condition::Is(e) => {
                    tests.push(self.code(e, scope)?);
                    continue;
                }
                Condition::Has(one) => one,
            };
            if self.is_plain(&one.value, scope) {
                let given = Bound::Given(&one.value, scope.clone());
                scope.bind(one.local, given);
            } else {
                let value = self.code(&one.value, scope)?;
                let value = self.guarded(&mut tests, value, Value::Null)?;
                let expr = self.kept(value);
                let index = self.store(expr, scope, flow, ops)?;
                scope.bind(one.local, Bound::Local(index));
            }
            let mut test = Vec::new();
            self.is_there(one.local, scope, &mut test)?;
            tests.push(test);
        }
        let test = self.all(tests)?;
        Ok(self.kept(test))
    }

    pub(super) fn guarded(
        &mut self,
        tests: &mut Vec<Vec<Instr>>,
        value: Vec<Instr>,
        otherwise: Value,
    ) -> Result<Vec<Instr>> {
        if tests.is_empty() {
            return Ok(value);
        }
        let mut code = self.all(std::mem::take(tests))?;
        let nothing = move |_: &mut Self, code: &mut Vec<Instr>| {
            code.push(Instr::Push(otherwise));
            Ok(())
        };
        let value = |_: &mut Self, code: &mut Vec<Instr>| {
            append(code, value);
            Ok(())
        };
        self.choose(0, &mut code, value, nothing)?;
        Ok(code)
    }

    pub(super) fn is_there(&mut self, local: LocalId, scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        if let Some(bound) = scope.bound(local) {
            self.emit_bound(&bound, scope.count, self.page.local(local).place, code)?;
        }
        code.extend([Instr::Push(Value::Null), Instr::Binary(BinaryOp::Ne)]);
        Ok(())
    }

    pub(super) fn all(&mut self, tests: Vec<Vec<Instr>>) -> Result<Vec<Instr>> {
        let is_long = |test: &Vec<Instr>| {
            test.iter().any(|instr| {
                matches!(instr, Instr::Host(..) | Instr::Apply(..) | Instr::Each(..) | Instr::Call(..))
                    || matches!(instr, Instr::Jump(_) | Instr::JumpIfFalse(_))
                    || is_mark(instr)
            })
        };
        let mut tests = tests.into_iter();
        let mut code = tests.next().unwrap_or_else(|| vec![Instr::Push(Value::Bool(true))]);
        for test in tests {
            if is_long(&test) {
                let push = |instrs: Vec<Instr>| {
                    move |_: &mut Self, code: &mut Vec<Instr>| {
                        append(code, instrs);
                        Ok(())
                    }
                };
                self.choose(0, &mut code, push(test), push(vec![Instr::Push(Value::Bool(false))]))?;
            } else {
                code.extend(test);
                code.push(Instr::Binary(BinaryOp::And));
            }
        }
        Ok(code)
    }

    fn subject(&mut self, value: &'a Expr, scope: &mut Scope<'a>, flow: Flow, ops: &mut Ops) -> Result<Rc<Bound<'a>>> {
        if self.is_plain(value, scope) {
            return Ok(Rc::new(Bound::Given(value, scope.clone())));
        }
        let expr = self.expression(value, scope)?;
        Ok(Rc::new(Bound::Local(self.store(expr, scope, flow, ops)?)))
    }

    fn switch_statement(
        &mut self,
        switch: &'a Switch<Vec<Statement>>,
        subject: &Rc<Bound<'a>>,
        at: usize,
        scope: &Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<()> {
        let Some(case) = switch.cases.get(at) else {
            let otherwise = switch.otherwise.as_deref().unwrap_or_default();
            ops.extend(self.statements(otherwise, scope.clone(), flow)?.0);
            return Ok(());
        };
        let mut inside = scope.clone();
        if let Some(holds) = held(case) {
            inside.bind(holds, Bound::Payload(subject.clone()));
        }
        let mut then = Vec::new();
        let inside = self.begun(&case.body, inside, flow, &mut then)?;
        then.extend(self.statements(&case.body, inside, flow)?.0);
        if at + 1 == switch.cases.len() && switch.otherwise.is_none() {
            ops.extend(then);
            return Ok(());
        }
        let mut test = Vec::new();
        self.is_case(case, &switch.value.ty, subject, scope.count, &mut test)?;
        let cond = self.kept(test);
        let mut otherwise = Vec::new();
        self.switch_statement(switch, subject, at + 1, scope, flow, &mut otherwise)?;
        ops.push(ActionOp::IfElse { cond, then, otherwise });
        Ok(())
    }

    fn spot(&self, target: &'a Target, scope: &Scope<'a>) -> Result<Spot<'a>> {
        self.keeps_frames_whole(target)?;
        let mut spot = match scope.bound(target.local) {
            Some(Bound::State(slot)) if self.in_milliseconds.contains(&slot) => {
                return Err(later(self.page.local(target.local).place, "A change of a state from time.frame"));
            }
            Some(Bound::State(slot)) => Spot { root: Root::State(slot), steps: Vec::new(), gone: Vec::new() },
            Some(Bound::Local(local)) => Spot { root: Root::Local(local), steps: Vec::new(), gone: Vec::new() },
            Some(Bound::Part(target, inside, _)) => {
                let gone = self.gone_of_target(target, &inside);
                Spot { gone, ..self.spot(target, &inside.at(scope.count))? }
            }
            _ => return Err(later(self.page.local(target.local).place, "A change of this")),
        };
        spot.steps.extend(target.steps.iter().map(|step| match step {
            Step::Field(name) => Into::Field(name),
            Step::Index(at) => Into::Index(At::Given(at, scope.clone()), self.place_of_index(at, scope)),
            Step::Key(at) => Into::Key(At::Given(at, scope.clone())),
        }));
        Ok(spot)
    }

    pub(super) fn indices(
        &mut self,
        target: &'a Target,
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<Vec<Option<i32>>> {
        let mut indices = Vec::new();
        for step in &target.steps {
            if let Step::Index(at) | Step::Key(at) = step {
                if self.never_changes(at, scope) {
                    indices.push(None);
                    continue;
                }
                let expr = self.expression(at, scope)?;
                indices.push(Some(self.store(expr, scope, flow, ops)?));
            }
        }
        Ok(indices)
    }

    pub(super) fn put(
        &mut self,
        target: &'a Target,
        indices: &[Option<i32>],
        value: Vec<Instr>,
        scope: &Scope<'a>,
    ) -> Result<ActionOp> {
        let mut spot = self.spot(target, scope)?;
        let written = spot.steps.len() - target.steps.len();
        let places = spot.steps[written..].iter_mut().filter_map(|step| match step {
            Into::Index(at, _) | Into::Key(at) => Some(at),
            Into::Field(_) => None,
        });
        for (at, index) in places.zip(indices) {
            if let Some(index) = index {
                *at = At::Local(*index);
            }
        }
        self.write(spot, value, scope.count)
    }

    fn emit_at(&mut self, at: &At<'a>, count: i32, code: &mut Vec<Instr>) -> Result<()> {
        match at {
            At::Given(at, scope) => self.emit(at, &scope.at(count), code)?,
            At::Local(at) => code.push(Instr::Local(*at)),
        }
        Ok(())
    }

    fn index_at(&mut self, at: &At<'a>, count: i32) -> Result<i32> {
        let mut code = Vec::new();
        self.emit_at(at, count, &mut code)?;
        Ok(self.kept(code))
    }

    pub(super) fn change(&mut self, target: &'a Target, how: &'a Change, scope: &Scope<'a>) -> Result<ActionOp> {
        let mut spot = self.spot(target, scope)?;
        if let (Root::State(slot), true) = (spot.root, spot.steps.is_empty()) {
            match how {
                Change::Set(value) if self.is_flip(value, target) => return Ok(ActionOp::Toggle { slot }),
                Change::Append(value) => return Ok(ActionOp::Append { slot, expr: self.expression(value, scope)? }),
                Change::Remove { at } => return Ok(ActionOp::Remove { slot, index: self.expression(at, scope)? }),
                Change::Set(_) | Change::Insert { .. } | Change::Move { .. } => {}
            }
        }
        if !matches!(how, Change::Set(_)) && matches!(spot.steps.last(), Some(Into::Key(_))) {
            return Err(inside_a_dictionary(self.at));
        }
        let count = scope.count;
        let mut value = Vec::new();
        match how {
            Change::Set(new) => self.emit(new, scope, &mut value)?,
            Change::Append(new) => {
                self.read(&spot, spot.steps.len(), count, &mut value)?;
                self.emit(new, scope, &mut value)?;
                value.extend([Instr::MakeList(1), Instr::Binary(BinaryOp::Add)]);
            }
            Change::Insert { value: new, at } => {
                self.read(&spot, spot.steps.len(), count, &mut value)?;
                value.push(Instr::Push(Value::Int(0)));
                self.emit(at, scope, &mut value)?;
                value.push(Instr::Call(Builtin::Slice, 3));
                self.emit(new, scope, &mut value)?;
                value.extend([Instr::MakeList(1), Instr::Binary(BinaryOp::Add)]);
                self.read(&spot, spot.steps.len(), count, &mut value)?;
                self.emit(at, scope, &mut value)?;
                value.extend([Instr::Call(Builtin::Slice, 2), Instr::Binary(BinaryOp::Add)]);
            }
            Change::Remove { at } => {
                self.read(&spot, spot.steps.len(), count, &mut value)?;
                self.emit(at, scope, &mut value)?;
                value.push(Instr::Call(Builtin::RemoveAt, 2));
            }
            Change::Move { from, before } => {
                self.read(&spot, spot.steps.len(), count, &mut value)?;
                self.emit(from, scope, &mut value)?;
                let to = self.place_after_the_move();
                self.emit(from, scope, &mut value)?;
                self.emit(before, scope, &mut value)?;
                value.extend([Instr::Apply(to, 2), Instr::Call(Builtin::MoveAt, 3)]);
            }
        }
        spot.steps.iter_mut().for_each(|step| {
            if let Into::Index(_, place) = step
                && place.is_some_and(|at| !matches!(how, Change::Set(new) if !has_index_at(new, at)))
            {
                *place = None;
            }
        });
        self.write(spot, value, count)
    }

    fn place_after_the_move(&mut self) -> i32 {
        self.intern(vec![
            Instr::Local(1),
            Instr::Local(0),
            Instr::Binary(BinaryOp::Gt),
            Instr::JumpIfFalse(8),
            Instr::Local(1),
            Instr::Push(Value::Int(1)),
            Instr::Binary(BinaryOp::Sub),
            Instr::Jump(9),
            Instr::Local(1),
        ])
    }

    fn list_with_one_changed_at(&mut self, place: Option<Place>) -> i32 {
        let changed = self.list_with_one_changed();
        let told = self.subscript(place);
        if !is_mark(&told) {
            return changed;
        }
        let (list, at, new) = (Instr::Local(0), Instr::Local(1), Instr::Local(2));
        self.intern(vec![
            list.clone(),
            at.clone(),
            told,
            Instr::JumpIfFalse(4),
            list,
            at,
            new,
            Instr::Apply(changed, 3),
        ])
    }

    fn list_with_one_changed(&mut self) -> i32 {
        let (list, at, new) = (Instr::Local(0), Instr::Local(1), Instr::Local(2));
        let push = |n: i64| Instr::Push(Value::Int(n));
        self.intern(vec![
            at.clone(),
            push(0),
            Instr::Binary(BinaryOp::Ge),
            at.clone(),
            list.clone(),
            Instr::Call(Builtin::Count, 1),
            Instr::Binary(BinaryOp::Lt),
            Instr::Binary(BinaryOp::And),
            Instr::JumpIfFalse(23),
            list.clone(),
            push(0),
            at.clone(),
            Instr::Call(Builtin::Slice, 3),
            new,
            Instr::MakeList(1),
            Instr::Binary(BinaryOp::Add),
            list.clone(),
            at,
            push(1),
            Instr::Binary(BinaryOp::Add),
            Instr::Call(Builtin::Slice, 2),
            Instr::Binary(BinaryOp::Add),
            Instr::Jump(24),
            list,
        ])
    }

    fn is_flip(&self, value: &Expr, target: &Target) -> bool {
        let ExprKind::Unary(UnaryOp::Not, of) = &value.kind else { return false };
        of.kind == ExprKind::Local(target.local)
    }

    fn read(&mut self, spot: &Spot<'a>, steps: usize, count: i32, code: &mut Vec<Instr>) -> Result<()> {
        code.push(match spot.root {
            Root::State(slot) => Instr::Slot(slot),
            Root::Local(local) => Instr::Local(local),
        });
        for step in &spot.steps[..steps] {
            match step {
                Into::Field(name) => code.push(Instr::Field((*name).into())),
                Into::Index(at, place) => {
                    self.emit_at(at, count, code)?;
                    code.push(self.subscript(*place));
                }
                Into::Key(at) => {
                    self.emit_at(at, count, code)?;
                    code.push(Instr::Index);
                }
            }
        }
        Ok(())
    }

    fn write(&mut self, mut spot: Spot<'a>, value: Vec<Instr>, count: i32) -> Result<ActionOp> {
        let gone = std::mem::take(&mut spot.gone);
        let write = self.write_there(spot, value, count)?;
        let mut ops = Ops::new();
        self.unless_gone(&gone, vec![write], &mut ops);
        Ok(ops.remove(0))
    }

    fn write_there(&mut self, mut spot: Spot<'a>, value: Vec<Instr>, count: i32) -> Result<ActionOp> {
        let above = &spot.steps[..spot.steps.len().saturating_sub(1)];
        if above.iter().any(|step| matches!(step, Into::Key(_))) {
            return Err(inside_a_dictionary(self.at));
        }
        if let Root::State(slot) = spot.root {
            match &spot.steps[..] {
                [] => return Ok(ActionOp::Set { slot, expr: self.kept(value) }),
                [Into::Field(name)] => {
                    let index = self.intern(vec![Instr::Push(Value::string(name))]);
                    return Ok(ActionOp::SetIndex { slot, index, expr: self.kept(value) });
                }
                [step @ (Into::Index(at, _) | Into::Key(at))] => {
                    let index = self.index_at(at, count)?;
                    let write = ActionOp::SetIndex { slot, index, expr: self.kept(value) };
                    return Ok(self.write_at(write, step.place()));
                }
                [Into::Index(at, place), Into::Field(name)] => {
                    let index = self.index_at(at, count)?;
                    let field = (*name).into();
                    let write = ActionOp::SetField { slot, index, field, expr: self.kept(value) };
                    return Ok(self.write_at(write, *place));
                }
                _ => {}
            }
        }
        let mut value = value;
        for steps in (0..spot.steps.len()).rev() {
            let step = spot.steps[steps].clone();
            if let (0, Root::State(slot)) = (steps, &spot.root) {
                let index = match &step {
                    Into::Field(name) => self.intern(vec![Instr::Push(Value::string(name))]),
                    Into::Index(at, _) | Into::Key(at) => self.index_at(at, count)?,
                };
                let write = ActionOp::SetIndex { slot: *slot, index, expr: self.kept(value) };
                return Ok(self.write_at(write, step.place()));
            }
            let mut whole = Vec::new();
            self.read(&spot, steps, count, &mut whole)?;
            match &step {
                Into::Field(name) => {
                    append(&mut whole, value);
                    whole.extend([super::expressions::record(&[name]), Instr::Call(Builtin::MergeRecord, 2)]);
                }
                Into::Key(_) => return Err(later(self.at, "A key of a dictionary this deep in a state")),
                Into::Index(at, place) => {
                    self.emit_at(at, count, &mut whole)?;
                    append(&mut whole, value);
                    whole.push(Instr::Apply(self.list_with_one_changed_at(*place), 3));
                }
            }
            spot.are_told();
            value = whole;
        }
        let expr = self.kept(value);
        Ok(match spot.root {
            Root::State(slot) => ActionOp::Set { slot, expr },
            Root::Local(index) => ActionOp::SetLocal { index, expr },
        })
    }

    pub(super) fn heard(&self, event: checked::EventId, scope: &Scope<'a>) -> Option<Heard<'a>> {
        let mut scope = scope.clone();
        while let Some(inside) = scope.inside.clone() {
            let user = inside.user.at(scope.count);
            if let Some(heard) = inside.used.heard.iter().find(|heard| heard.event == event) {
                return Some(Heard { action: &heard.action, known: inside.user.count, scope: user });
            }
            scope = user;
        }
        None
    }

    fn heard_apart(&mut self, heard: &Heard<'a>, event: checked::EventId, kept: &[Kept]) -> Result<Rc<str>> {
        let kept: Vec<_> = kept.iter().map(|one| (one.component, one.local)).collect();
        let is_known = |apart: &&Apart| {
            std::ptr::eq(apart.action, heard.action) && apart.scope.is_same(&heard.scope) && apart.kept == kept
        };
        if let Some(apart) = self.heard.iter().find(is_known) {
            return Ok(apart.handler.clone());
        }
        let handler: Rc<str> = format!("{}_{}", self.heard.len(), self.page.event(event).name).into();
        let (action, scope) = (heard.action, heard.scope.clone());
        let mut inside = heard.scope.at(heard.known);
        for &(component, local) in &kept {
            inside.keep(Kept { component, local, at: inside.count });
            inside.count += 1;
        }
        bind_kept(&mut inside);
        self.heard.push(Apart { action, scope, kept, handler: handler.clone() });
        heard.action.names.iter().for_each(|name| {
            inside.push(*name);
        });
        let parameters = inside.count as usize;
        if parameters > MOST_PARAMETERS {
            return Err(later(self.at, "This many names around a block that waits"));
        }
        inside.touch(ANY);
        let action = self.action_after(Before::default(), heard.action, inside)?;
        self.add_handler(&handler, parameters, action)?;
        Ok(handler)
    }

    fn emit_event(
        &mut self,
        event: checked::EventId,
        given: &'a [Expr],
        scope: &Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<i32> {
        let Some(heard) = self.heard(event, scope) else {
            let is_it = |function: &Function| function.is_public && function.of == Some(self.opened);
            let event = self.page.event(event);
            if self.page.functions.iter().any(|function| is_it(function) && function.name == event.name) {
                return Err(later(self.at, "An event and a public func with one name"));
            }
            if given.len() > MOST_EVENT_VALUES {
                return Err(too_long(self.at));
            }
            let args = given.iter().map(|value| self.expression(value, scope)).collect::<Result<_>>()?;
            ops.push(ActionOp::Emit { name: event.name.as_str().into(), args });
            return Ok(scope.count);
        };
        let names = &heard.action.names;
        if self.is_split(heard.action) {
            if heard.action.overlap != Overlap::Together && heard.scope.row.is_some() {
                return Err(later(self.at, "A block in a row that runs one at a time"));
            }
            let handler = self.heard_apart(&heard, event, scope.kept())?;
            let known = (0..heard.known).chain(scope.kept().iter().map(|one| one.at));
            let mut args: Vec<i32> = known.map(|local| self.intern(vec![Instr::Local(local)])).collect();
            for value in given.iter().take(names.len()) {
                args.push(self.expression(value, scope)?);
            }
            ops.push(ActionOp::Emit { name: handler, args });
            return Ok(scope.count);
        }
        let body = &heard.action.body;
        let mut inside = heard.scope;
        inside.touched_as(scope);
        bind_kept(&mut inside);
        let mut outer = scope.clone();
        for (local, value) in names.iter().zip(given) {
            let is_still = self.read_states(value, scope).is_empty();
            if is_still && (self.is_plain(value, scope) || reads(body, *local) <= 1) {
                inside.bind(*local, Bound::Given(value, scope.clone()));
                continue;
            }
            let expr = self.expression(value, &outer)?;
            let index = self.store(expr, &mut outer, flow, ops)?;
            inside.bind(*local, Bound::Local(index));
        }
        inside.count = outer.count;
        let inside = self.begun(body, inside, flow, ops)?;
        let (more, count) = self.statements(body, inside, flow.inside())?;
        ops.extend(more);
        Ok(count)
    }

    pub(super) fn begun(
        &mut self,
        body: &'a [Statement],
        mut scope: Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<Scope<'a>> {
        let mut late = Late { kept: scope.kept().to_vec(), ..Late::default() };
        late.component = Some(scope.component());
        self.late_names(body, &scope, &mut Touched::default(), &mut late);
        if late.looked_at > MOST_WRITTEN {
            return Err(too_long(body.first().map_or(self.at, place)));
        }
        for (component, local, bound) in late.heard {
            let mut code = Vec::new();
            self.emit_bound(&bound, scope.count, self.page.local(local).place, &mut code)?;
            let expr = self.kept(code);
            let at = self.store(expr, &mut scope, flow, ops)?;
            scope.keep(Kept { component, local, at });
        }
        scope.reads_later(late.can_go);
        for local in late.values {
            let Some(bound) = scope.bound(local) else { continue };
            let mut code = Vec::new();
            self.emit_bound(&bound, scope.count, self.page.local(local).place, &mut code)?;
            let expr = self.kept(code);
            let at = self.store(expr, &mut scope, flow, ops)?;
            let bound = match bound {
                Bound::Part(target, user, _) => Bound::Part(target, user, Some(at)),
                Bound::Given(value, user) => Bound::Held(at, value, user),
                _ => continue,
            };
            scope.bind_again(local, bound);
        }
        for local in late.names {
            let Some(bound) = scope.bound(local) else { continue };
            let mut code = Vec::new();
            self.emit_bound(&bound, scope.count, self.page.local(local).place, &mut code)?;
            let expr = self.kept(code);
            let index = self.store(expr, &mut scope, flow, ops)?;
            if scope.component_s().bound(local).is_some() {
                scope.bind_late(local, Bound::Local(index));
            } else {
                scope.bind(local, Bound::Local(index));
            }
            scope.touch(var(local));
        }
        Ok(scope)
    }

    fn late_names(&self, body: &'a [Statement], scope: &Scope<'a>, touched: &mut Touched, late: &mut Late<'a>) {
        for statement in body {
            late.looked_at += 1;
            if late.looked_at > MOST_WRITTEN {
                return;
            }
            each_value(statement, &mut |e| {
                if !touched.is_empty() {
                    self.late_through(e, scope, touched, late, &mut HashSet::new());
                    self.late_values(e, scope, touched, late);
                }
            });
            if late.open.is_empty() {
                each_value(statement, &mut |e| self.late_in(e, scope, touched, &mut late.names));
            }
            match statement {
                Statement::Let(_) | Statement::Return { .. } => {}
                Statement::Change { .. } | Statement::Emit { .. } | Statement::Call(_) => {
                    self.late_when_heard(statement, scope, touched, late);
                    self.add_touched(std::slice::from_ref(statement), scope, touched, &mut Vec::new());
                }
                Statement::Await { what, .. } => {
                    if let Awaited::Function { function, .. } = what {
                        self.late_in_function(*function, scope, touched, late);
                    }
                    touched.all = true;
                }
                Statement::Animate { body, .. } => self.late_names(body, scope, touched, late),
                Statement::Timer { body, into, .. } => {
                    into.iter().for_each(|into| self.touch(into, scope, touched));
                    self.late_names(body, scope, &mut Touched { all: true, states: Vec::new() }, late);
                }
                Statement::If(branch) => {
                    let mut other = touched.clone();
                    self.late_names(&branch.then, scope, touched, late);
                    self.late_names(&branch.otherwise, scope, &mut other, late);
                    touched.join(other);
                }
                Statement::Switch(switch) => {
                    let before = touched.clone();
                    for body in switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise) {
                        let mut other = before.clone();
                        self.late_names(body, scope, &mut other, late);
                        touched.join(other);
                    }
                }
                Statement::For(each) => {
                    let before = (touched.all, touched.states.len());
                    self.late_names(&each.body, scope, touched, late);
                    if before != (touched.all, touched.states.len()) {
                        self.late_names(&each.body, scope, touched, late);
                    }
                }
                Statement::Try { body, catch, .. } => {
                    self.late_names(body, scope, touched, late);
                    self.late_names(catch, scope, touched, late);
                }
            }
        }
    }

    fn late_when_heard(&self, statement: &'a Statement, scope: &Scope<'a>, touched: &mut Touched, late: &mut Late<'a>) {
        match statement {
            Statement::Call(Expr { kind: ExprKind::Call { what: Called::Function(id), .. }, .. }) => {
                self.late_in_function(*id, scope, touched, late);
            }
            Statement::Emit { event, .. } => {
                let Some(heard) = self.heard(*event, scope) else { return };
                if !touched.is_empty() {
                    self.late_in_handler(&heard, touched, late);
                }
                self.late_within(&heard.action.body, &heard.scope, touched, late);
            }
            _ => {}
        }
    }

    fn late_in_function(&self, id: FunctionId, scope: &Scope<'a>, touched: &mut Touched, late: &mut Late<'a>) {
        if let FunctionBody::Actions(body) = &self.page.function(id).body {
            self.late_within(body, &scope.component_s(), touched, late);
        }
    }

    fn late_within(&self, body: &'a [Statement], scope: &Scope<'a>, touched: &mut Touched, late: &mut Late<'a>) {
        let this = (body.as_ptr().addr(), scope.component());
        if !late.open.contains(&this) {
            late.open.push(this);
            self.late_names(body, scope, touched, late);
            late.open.pop();
        }
    }

    fn late_in_handler(&self, heard: &Heard<'a>, touched: &Touched, late: &mut Late<'a>) {
        let component = heard.scope.component();
        for local in self.in_the_end(&Found::in_body(&heard.action.body)) {
            let is_kept = late.kept.iter().any(|one| (one.component, one.local) == (component, local));
            let is_known = is_kept || late.heard.iter().any(|one| (one.0, one.1) == (component, local));
            if is_known || !is_named_inside(self.page.local(local).kind) || self.is_function(local) {
                continue;
            }
            if let Some(bound @ (Bound::Given(..) | Bound::Payload(_))) = heard.scope.bound(local)
                && touched.meets(&self.states_of(&bound))
            {
                late.heard.push((component, local, bound));
            }
        }
    }

    fn touch(&self, target: &'a Target, scope: &Scope<'a>, touched: &mut Touched) {
        match self.spot(target, scope) {
            Ok(Spot { root: Root::State(slot), .. }) => touched.add(slot),
            _ => touched.add(var(target.local)),
        }
    }

    fn late_in(&self, e: &'a Expr, scope: &Scope<'a>, touched: &Touched, late: &mut Vec<LocalId>) {
        if touched.is_empty() {
            return;
        }
        for local in self.read_in_the_end(e) {
            if self.follower(local, scope).is_some() {
                continue;
            }
            if let Some(bound @ (Bound::Given(..) | Bound::Payload(_))) = scope.bound(local)
                && !late.contains(&local)
                && !self.is_function(local)
                && touched.meets(&self.states_of(&bound))
            {
                late.push(local);
            }
        }
    }

    pub(super) fn read_in_the_end(&self, e: &Expr) -> Vec<LocalId> {
        self.in_the_end(&Found::in_value(e))
    }

    pub(super) fn in_the_end(&self, found: &Found) -> Vec<LocalId> {
        let mut all = Vec::new();
        for local in self.kinds.all_reads(found) {
            match self.lets.get(&local) {
                Some(follower) if matches!(follower.origin, Origin::Let(_)) => all.extend_from_slice(&follower.reads),
                _ => all.push(local),
            }
        }
        all.sort_unstable();
        all.dedup();
        all
    }

    pub(super) fn ask(&self, e: &'a Expr, scope: &Scope<'a>, reading: Reading, asked: &mut Asked) {
        let Reading { times, is_direct, .. } = reading;
        let mut add = |local: LocalId, times: usize| {
            let Some(follower) = self.follower(local, scope) else { return self.ask_part(local, scope, asked) };
            let asks = asked.lets.entry(follower.at).or_insert(Asks {
                local,
                is_before_loop: false,
                times: 0,
                is_direct: false,
            });
            asks.times += times;
            asks.is_direct |= is_direct;
        };
        let mut inside = reading;
        match &e.kind {
            ExprKind::Local(local) | ExprKind::Call { what: Called::Local(local), .. } => add(*local, times),
            ExprKind::Call { what: Called::Function(id), given } => {
                if self.is_written_here(*id, given, scope) {
                    self.kinds.reads(*id).iter().for_each(|local| add(*local, 2 * times));
                } else {
                    if reading.is_in_loop {
                        self.costly_reads(*id).iter().for_each(|local| add(*local, 2 * times));
                    }
                    self.ask_defaults(*id, given, scope, reading, asked);
                }
            }
            ExprKind::Lambda { .. } => {
                inside.times *= 2;
                inside.is_in_loop = true;
            }
            _ => {}
        }
        each_part(e, &mut |part| self.ask(part, scope, inside, asked));
    }

    pub(super) fn ask_name(&self, local: LocalId, scope: &Scope<'a>, asked: &mut Asked) {
        if let Some(follower) = self.follower(local, scope) {
            let asks = Asks { local, is_before_loop: false, times: 2, is_direct: true };
            asked.lets.insert(follower.at, asks);
        }
    }

    fn ask_part(&self, local: LocalId, scope: &Scope<'a>, asked: &mut Asked) {
        let is_binding = self.page.local(local).kind == LocalKind::Binding;
        if is_binding && !asked.parts.contains(&local) && matches!(scope.bound(local), Some(Bound::Part(..))) {
            asked.parts.push(local);
        }
    }

    fn ask_defaults(
        &self,
        id: FunctionId,
        given: &[Option<Expr>],
        scope: &Scope<'a>,
        reading: Reading,
        asked: &mut Asked,
    ) {
        let parameters = self.page.function(id).parameters.iter().zip(given);
        let defaults = parameters.filter(|(_, given)| given.is_none()).filter_map(|(one, _)| one.default.as_ref());
        defaults.for_each(|default| self.ask(default, scope, reading, asked));
    }

    fn ask_in(&self, statement: &'a Statement, scope: &Scope<'a>, times: usize, asked: &mut Asked) {
        let reading = Reading { times, is_direct: true, is_in_loop: scope.is_in_loop };
        each_value(statement, &mut |e| self.ask(e, scope, reading, asked));
        match statement {
            Statement::Await { what: Awaited::Function { function, given }, .. } => {
                self.ask_defaults(*function, given, scope, reading, asked);
            }
            Statement::Change { target, .. } | Statement::Timer { into: Some(target), .. } => {
                self.ask_part(target.local, scope, asked);
            }
            _ => {}
        }
    }

    fn ask_all(&self, body: &'a [Statement], scope: &Scope<'a>, asked: &mut Asked) {
        for statement in body {
            self.ask_in(statement, scope, 2, asked);
            each_body(statement, &mut |body| self.ask_all(body, scope, asked));
        }
    }

    fn refresh_for(
        &mut self,
        statement: &'a Statement,
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<()> {
        let mut asked = Asked::default();
        if let Statement::For(each) = statement {
            self.ask_before_loop(&each.body, scope, &mut asked);
        }
        if scope.is_touched() {
            self.ask_in(statement, scope, 1, &mut asked);
        }
        self.refresh(asked, scope, flow, ops)
    }

    fn see_own_changes(
        &mut self,
        statement: &'a Statement,
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<()> {
        let can_lose = matches!(
            statement,
            Statement::Await { .. } | Statement::Emit { .. } | Statement::Call(_) | Statement::Timer { .. }
        );
        if !can_lose {
            return Ok(());
        }
        let mut asked = Asked::default();
        for local in scope.read_later() {
            if scope.touched_since_fresh(*local).next().is_some_and(|last| last != ANY) {
                self.ask_name(*local, scope, &mut asked);
                self.ask_part(*local, scope, &mut asked);
            }
        }
        self.refresh(asked, scope, flow, ops)
    }

    fn ask_before_loop(&self, body: &'a [Statement], scope: &Scope<'a>, asked: &mut Asked) {
        let mut inside = scope.clone();
        inside.is_in_loop = true;
        self.ask_all(body, &inside, asked);
        asked.lets.values().for_each(|asks| inside.refreshed(asks.local, 0));
        self.touch_by(body, &mut inside);
        asked.lets.retain(|_, asks| {
            asks.is_before_loop = self.is_costly(asks.local, scope);
            let is_kept = !self.is_stale(asks.local, &inside);
            is_kept && (scope.is_touched() || asks.is_before_loop)
        });
    }

    pub(super) fn refresh_in(&mut self, target: &'a Target, scope: &mut Scope<'a>, flow: Flow) -> Result<Ops> {
        let mut asked = Asked::default();
        self.ask_part(target.local, scope, &mut asked);
        let mut ops = Vec::new();
        self.refresh(asked, scope, flow, &mut ops)?;
        Ok(ops)
    }

    fn ask_row(&self, each: &'a For<View>, scope: &Scope<'a>, asked: &mut Asked) {
        self.ask(&each.list, scope, Reading::default(), asked);
        let mut around = Asked::default();
        each.key.iter().for_each(|key| self.ask(key, scope, Reading::default(), &mut around));
        for local in [Some(each.item), each.index].into_iter().flatten() {
            self.lets.get(&local).and_then(|own| around.lets.remove(&own.at));
        }
        for (at, asks) in around.lets {
            asked.lets.entry(at).or_insert(asks);
        }
    }

    pub(super) fn refresh(&mut self, mut asked: Asked, scope: &mut Scope<'a>, flow: Flow, ops: &mut Ops) -> Result<()> {
        let (mut old, mut given) = (Vec::new(), Vec::new());
        while let Some((_, Asks { local, times, is_direct, is_before_loop })) = asked.lets.pop_last() {
            if scope.bound(local).is_none() {
                continue;
            }
            let origin = self.lets[&local].origin;
            let is_stale = self.is_stale(local, scope);
            let is_read_again = scope.written_out(local) > 0 && (is_direct || times > 1);
            if !is_stale && !is_read_again && !is_before_loop {
                scope.refreshed(local, scope.written_out(local));
                continue;
            }
            match origin {
                Origin::Let(value) | Origin::Has(value) => self.ask(value, scope, Reading::default(), &mut asked),
                Origin::Case(switch, _) => self.ask(&switch.value, scope, Reading::default(), &mut asked),
                Origin::Item(each) | Origin::Index(each) => self.ask_row(each, scope, &mut asked),
                Origin::Parameter | Origin::Slot => match scope.bound(local) {
                    Some(Bound::Given(value, user) | Bound::Held(_, value, user) | Bound::Follows(_, value, user))
                        if user.is_beside(scope) =>
                    {
                        self.ask(value, scope, Reading::default(), &mut asked);
                    }
                    Some(Bound::Given(value, user) | Bound::Held(_, value, user) | Bound::Follows(_, value, user)) => {
                        given.push(Again { local, value, user, times: if is_stale { times } else { 2 } });
                        continue;
                    }
                    _ => continue,
                },
            }
            old.push((local, origin, is_stale && times == 1));
        }
        self.refresh_given(given, scope, flow, ops)?;
        for part in asked.parts {
            self.refresh_part(part, scope, flow, ops)?;
        }
        let mut rows = Vec::new();
        for (local, origin, is_once) in old.into_iter().rev() {
            match origin {
                Origin::Let(value) => {
                    let (bound, written_out) = self.fresh_value(local, value, is_once, scope, flow, ops)?;
                    scope.bind_again(local, bound);
                    scope.refreshed(local, written_out);
                }
                Origin::Parameter | Origin::Slot => {
                    let Some(Bound::Given(value, _) | Bound::Held(_, value, _) | Bound::Follows(_, value, _)) =
                        scope.bound(local)
                    else {
                        continue;
                    };
                    let gone = self.gone_of(value, scope);
                    scope.is_gone_if(local, gone);
                    let (bound, written_out) = self.fresh_value(local, value, is_once, scope, flow, ops)?;
                    scope.bind_again(local, bound.with(value, scope));
                    scope.refreshed(local, written_out);
                }
                Origin::Item(each) | Origin::Index(each) => {
                    let this = std::ptr::from_ref(each).addr();
                    if !rows.contains(&this) {
                        rows.push(this);
                        self.refresh_name(local, origin, scope, flow, ops)?;
                    }
                }
                _ => self.refresh_name(local, origin, scope, flow, ops)?,
            }
        }
        Ok(())
    }

    fn refresh_part(&mut self, local: LocalId, scope: &mut Scope<'a>, flow: Flow, ops: &mut Ops) -> Result<()> {
        let Some(Bound::Part(target, user, seen)) = scope.bound(local) else { return Ok(()) };
        if scope.touched_since_fresh(local).next().is_none() {
            return Ok(());
        }
        let mut user = user.at(scope.count).following(Follows::Names);
        user.touched_as(scope);
        let mut asked = Asked::default();
        self.ask_part(target.local, &user, &mut asked);
        let reading = Reading { times: 2, is_direct: true, is_in_loop: false };
        each_target(target, &mut |at| self.ask(at, &user, reading, &mut asked));
        if asked.lets.is_empty() && asked.parts.is_empty() {
            return Ok(());
        }
        self.refresh(asked, &mut user, flow, ops)?;
        scope.count = user.count;
        let gone = self.gone_of_target(target, &user);
        if let Some(index) = seen {
            let mut code = Vec::new();
            self.emit_target(target, &user, &mut code)?;
            let expr = self.kept(code);
            self.unless_gone(&gone, vec![ActionOp::SetLocal { index, expr }], ops);
        }
        scope.bind_again(local, Bound::Part(target, user, seen));
        scope.is_gone_if(local, gone);
        scope.refreshed(local, 0);
        Ok(())
    }

    pub(super) fn reads_a_stale_let(&self, function: FunctionId, scope: &Scope<'a>) -> bool {
        self.kinds.reads(function).iter().any(|local| self.is_stale(*local, scope))
    }

    fn is_stale(&self, local: LocalId, scope: &Scope<'a>) -> bool {
        let Some(follower) = self.follower(local, scope) else { return false };
        let mut touched = scope.touched_since_fresh(local).peekable();
        if touched.peek().is_none() {
            return false;
        }
        let mut states = self.states_in_the_end(local, scope);
        states.retain(|state| *state != ANY);
        touched.any(|state| match state {
            ANY => !states.is_empty(),
            _ => states.contains(&state) || follower.reads.iter().any(|read| var(*read) == state),
        })
    }

    pub(super) fn touch_by(&self, body: &'a [Statement], scope: &mut Scope<'a>) {
        let mut touched = Touched::default();
        self.add_touched(body, scope, &mut touched, &mut Vec::new());
        if touched.all {
            scope.touch(ANY);
        } else {
            touched.states.into_iter().for_each(|state| scope.touch(state));
        }
    }

    fn add_touched(
        &self,
        body: &'a [Statement],
        scope: &Scope<'a>,
        touched: &mut Touched,
        seen: &mut Vec<(usize, usize)>,
    ) {
        let this = (body.as_ptr().addr(), scope.component());
        if touched.all || seen.contains(&this) {
            return;
        }
        seen.push(this);
        for statement in body {
            match statement {
                Statement::Change { target, .. } => self.touch(target, scope, touched),
                Statement::Await { .. } => touched.all = true,
                Statement::Emit { event, .. } => {
                    if let Some(heard) = self.heard(*event, scope) {
                        touched.all |= self.is_split(heard.action);
                        self.add_touched(&heard.action.body, &heard.scope, touched, seen);
                    }
                }
                Statement::Call(Expr { kind: ExprKind::Call { what: Called::Function(id), .. }, .. }) => {
                    if let FunctionBody::Actions(body) = &self.page.function(*id).body {
                        self.add_touched(body, &scope.component_s(), touched, seen);
                    }
                }
                Statement::Timer { into, .. } => {
                    into.iter().for_each(|into| self.touch(into, scope, touched));
                    continue;
                }
                _ => {}
            }
            each_body(statement, &mut |body| self.add_touched(body, scope, touched, seen));
        }
    }

    pub(super) fn read_states(&self, e: &'a Expr, scope: &Scope<'a>) -> Vec<i32> {
        let mut states = States::default();
        self.add_states(e, scope, &mut states);
        states.found
    }

    fn add_states(&self, e: &'a Expr, scope: &Scope<'a>, states: &mut States) {
        match &e.kind {
            ExprKind::Local(local) if self.page.local(*local).kind == LocalKind::Var => states.found.push(var(*local)),
            ExprKind::Local(local) | ExprKind::Call { what: Called::Local(local), .. } => {
                self.add_states_in(*local, scope, states);
            }
            ExprKind::Call { what: Called::Function(id), .. } if self.page.function(*id).of.is_some() => {
                states.found.push(ANY);
            }
            ExprKind::Call {
                what: Called::Extern(_) | Called::BuiltIn { name: "random" | "time.now", .. }, ..
            } => {
                states.found.push(ANY);
            }
            _ => {}
        }
        each_part(e, &mut |part| self.add_states(part, scope, states));
    }

    fn add_states_in(&self, local: LocalId, scope: &Scope<'a>, states: &mut States) {
        let Some((place, bound)) = scope.place_of(local).zip(scope.bound(local)) else { return };
        if states.seen.contains(&place) {
            return;
        }
        states.seen.push(place);
        let Some(follower) = self.follower(local, scope).filter(|_| states.is_deep) else {
            return self.add_states_of(&bound, states);
        };
        match (follower.origin, bound) {
            (Origin::Parameter | Origin::Slot, Bound::Given(value, user) | Bound::Held(_, value, user)) => {
                let user = user.following(Follows::Names);
                self.read_in_the_end(value).into_iter().for_each(|read| self.add_states_in(read, &user, states));
            }
            _ => follower.reads.iter().for_each(|read| self.add_states_in(*read, scope, states)),
        }
    }

    pub(super) fn states_in_the_end(&self, local: LocalId, scope: &Scope<'a>) -> Vec<i32> {
        let mut states = States { is_deep: true, ..States::default() };
        self.add_states_in(local, scope, &mut states);
        states.found
    }

    pub(super) fn states_of(&self, bound: &Bound<'a>) -> Vec<i32> {
        let mut states = States::default();
        self.add_states_of(bound, &mut states);
        states.found
    }

    fn add_states_of(&self, bound: &Bound<'a>, states: &mut States) {
        match bound {
            Bound::State(slot) => states.found.push(*slot),
            Bound::Local(_)
            | Bound::Held(..)
            | Bound::Follows(..)
            | Bound::Lost
            | Bound::Fixed(_)
            | Bound::Event(_) => {}
            Bound::Given(e, scope) => self.add_states(e, scope, states),
            Bound::Payload(of) => self.add_states_of(of, states),
            Bound::Part(target, scope, _) => {
                self.add_states_in(target.local, scope, states);
                each_target(target, &mut |at| {
                    self.read_in_the_end(at).into_iter().for_each(|read| self.add_states_in(read, scope, states));
                });
            }
        }
    }
}

impl Touched {
    fn is_empty(&self) -> bool {
        !self.all && self.states.is_empty()
    }

    fn join(&mut self, other: Touched) {
        self.all |= other.all;
        other.states.into_iter().for_each(|state| self.add(state));
    }

    fn add(&mut self, state: i32) {
        if !self.states.contains(&state) {
            self.states.push(state);
        }
    }

    pub(super) fn meets(&self, states: &[i32]) -> bool {
        if self.all {
            return !states.is_empty();
        }
        states.iter().any(|state| self.states.contains(state) || *state == ANY && !self.states.is_empty())
    }
}

pub(super) fn append(code: &mut Vec<Instr>, more: Vec<Instr>) {
    let start = code.len() as i32;
    code.extend(more.into_iter().map(|instr| match instr {
        Instr::Jump(to) => Instr::Jump(to + start),
        Instr::JumpIfFalse(to) => Instr::JumpIfFalse(to + start),
        other => other,
    }));
}

pub(super) fn each_target<'a>(target: &'a Target, visit: &mut impl FnMut(&'a Expr)) {
    for step in &target.steps {
        if let Step::Index(at) | Step::Key(at) = step {
            visit(at);
        }
    }
}

fn each_awaited<'a>(what: &'a checked::Awaited, visit: &mut impl FnMut(&'a Expr)) {
    use checked::Awaited::*;
    match what {
        Extern { given, .. } | Function { given, .. } => given.iter().flatten().for_each(visit),
        Sleep(seconds) => visit(seconds),
        All(several) | Race(several) => several.iter().for_each(|what| each_awaited(what, visit)),
    }
}

pub(super) fn each_body<'a>(statement: &'a Statement, visit: &mut impl FnMut(&'a [Statement])) {
    match statement {
        Statement::Animate { body, .. } | Statement::Timer { body, .. } => visit(body),
        Statement::If(branch) => {
            visit(&branch.then);
            visit(&branch.otherwise);
        }
        Statement::Switch(switch) => {
            switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise).for_each(|body| visit(body));
        }
        Statement::For(each) => visit(&each.body),
        Statement::Try { body, catch, .. } => {
            visit(body);
            visit(catch);
        }
        _ => {}
    }
}

pub(super) fn each_value<'a>(statement: &'a Statement, visit: &mut impl FnMut(&'a Expr)) {
    match statement {
        Statement::Let(one) => visit(&one.value),
        Statement::Change { target, how, .. } => {
            each_target(target, visit);
            match how {
                Change::Set(value) | Change::Append(value) | Change::Remove { at: value } => visit(value),
                Change::Insert { value, at } | Change::Move { from: value, before: at } => {
                    visit(value);
                    visit(at);
                }
            }
        }
        Statement::Call(e) => visit(e),
        Statement::Emit { given, .. } => given.iter().for_each(visit),
        Statement::Animate { curve, .. } => visit(curve),
        Statement::Timer { seconds, into, .. } => {
            visit(seconds);
            into.iter().for_each(|into| each_target(into, visit));
        }
        Statement::Await { what, timeout, into, .. } => {
            each_awaited(what, visit);
            timeout.iter().for_each(&mut *visit);
            into.iter().for_each(|into| each_target(into, visit));
        }
        Statement::If(branch) => branch.conditions.iter().for_each(|condition| match condition {
            Condition::Is(e) => visit(e),
            Condition::Has(one) => visit(&one.value),
        }),
        Statement::For(each) => visit(&each.list),
        Statement::Switch(switch) => visit(&switch.value),
        Statement::Try { .. } => {}
        Statement::Return { value, .. } => value.iter().for_each(visit),
    }
}

pub(super) fn reads(body: &[Statement], local: LocalId) -> usize {
    counted(body, &|e| uses(e, local))
}

pub(super) fn reads_only(body: &[Statement], local: LocalId, field: &str) -> bool {
    reads(body, local) == counted(body, &|e| uses_of_field(e, local, field))
}

fn counted(body: &[Statement], of: &impl Fn(&Expr) -> usize) -> usize {
    let mut count = 0;
    for statement in body {
        each_value(statement, &mut |e| count += of(e));
        count += match statement {
            Statement::Animate { body, .. } | Statement::Timer { body, .. } => counted(body, of),
            Statement::If(branch) => counted(&branch.then, of) + counted(&branch.otherwise, of),
            Statement::Switch(switch) => {
                let bodies = switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise);
                bodies.map(|body| counted(body, of)).sum()
            }
            Statement::For(each) => 2 * counted(&each.body, of),
            Statement::Try { body, catch, .. } => counted(body, of) + counted(catch, of),
            _ => 0,
        };
    }
    count
}
