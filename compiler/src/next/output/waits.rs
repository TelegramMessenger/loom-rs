use loom_page::{self as engine, Action, ActionOp, AwaitBranch, AwaitSite, BinaryOp, Builtin, Instr, Value};

use super::actions::{Before, Ops};
use super::checked::{self, Awaited, Expr, ExprKind, For, Function, FunctionId, Overlap, Statement};
use super::page::app_name;
use super::scope::{Bound, Scope};
use super::{MOST_LOCALS, Result, Writer, later, too_long};
use crate::next::place::Place;

const MOST_ACTIONS: usize = 4096;
const DEEPEST: u8 = 32;
const NONE: i32 = -1;

#[derive(Clone, Copy)]
pub(super) struct Motion {
    duration: i32,
    curve: Option<i32>,
}

impl Motion {
    const NONE: Motion = Motion { duration: 0, curve: None };

    pub fn of(self, ops: Ops) -> ActionOp {
        ActionOp::Animate { duration: self.duration, curve: self.curve, ops }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Flow {
    pub is_split: bool,
    next: i32,
    on_error: i32,
    error: i32,
    motion: Motion,
    back: i32,
    result: i32,
    depth: u8,
}

pub(super) struct Waiting<'a> {
    action: i32,
    body: &'a [Statement],
    scope: Scope<'a>,
    flow: Flow,
}

impl Flow {
    pub const WHOLE: Flow = Flow {
        is_split: false,
        next: NONE,
        on_error: NONE,
        error: NONE,
        motion: Motion::NONE,
        back: NONE,
        result: NONE,
        depth: 0,
    };

    pub fn alone(self) -> Flow {
        Flow { is_split: self.is_split, ..Flow::WHOLE }
    }

    pub fn inside(self) -> Flow {
        Flow { next: NONE, ..self }
    }

    pub fn then(self, next: i32) -> Flow {
        Flow { next, ..self }
    }

    pub fn end(self) -> Option<ActionOp> {
        jump(self.next)
    }
}

fn jump(action: i32) -> Option<ActionOp> {
    (action != NONE).then_some(ActionOp::Jump { action })
}

fn timed(ops: Ops, motion: Motion) -> Ops {
    if motion.duration == 0 && motion.curve.is_none() || ops.is_empty() || matches!(ops[..], [ActionOp::Jump { .. }]) {
        return ops;
    }
    vec![motion.of(ops)]
}

pub(super) fn together(ops: Ops) -> Action {
    Action { ops, overlap: engine::Overlap::Together }
}

impl<'a> Writer<'a> {
    pub(super) fn motion(
        &mut self,
        curve: &'a Expr,
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<Motion> {
        let code = self.code(curve, scope)?;
        let known = self.folded(&code);
        if let Some(seconds) = known.as_ref().and_then(Value::as_double) {
            let duration = (seconds * 1000.0).clamp(0.0, 60_000.0).round() as i32;
            return Ok(Motion { duration, curve: None });
        }
        let is_known = known.is_some();
        let mut curve = self.kept(code);
        if flow.is_split && !is_known {
            let index = self.store(curve, scope, flow, ops)?;
            curve = self.intern(vec![Instr::Local(index)]);
        }
        Ok(Motion { duration: 0, curve: Some(curve) })
    }

    pub(super) fn split_action(
        &mut self,
        before: Before,
        body: &'a [Statement],
        overlap: Overlap,
        scope: Scope<'a>,
    ) -> Result<i32> {
        let entry = self.reserve()?;
        let flow = Flow { is_split: true, ..Flow::WHOLE };
        let earlier = std::mem::take(&mut self.waiting);
        let base = scope.count - before.names.len() as i32;
        let names = (base..).zip(before.names);
        let mut ops: Ops = names.map(|(index, expr)| ActionOp::SetLocal { index, expr }).collect();
        ops.extend(before.ops);
        let scope = self.begun(body, scope, flow, &mut ops)?;
        ops.extend(self.statements(body, scope, flow)?.0);
        let overlap = match overlap {
            Overlap::Together => engine::Overlap::Together,
            Overlap::Exclusive => engine::Overlap::Exclusive,
            Overlap::Latest => engine::Overlap::Latest,
        };
        self.fits(&ops)?;
        self.actions[entry as usize] = Action { ops, overlap };
        while let Some(waiting) = self.waiting.pop() {
            let ops = self.statements(waiting.body, waiting.scope, waiting.flow)?.0;
            self.fits(&ops)?;
            self.actions[waiting.action as usize] = together(timed(ops, waiting.flow.motion));
        }
        self.waiting = earlier;
        Ok(entry)
    }

    fn reserve(&mut self) -> Result<i32> {
        if self.actions.len() >= MOST_ACTIONS {
            return Err(too_long(self.at));
        }
        self.actions.push(together(Vec::new()));
        Ok(self.actions.len() as i32 - 1)
    }

    fn follow(&mut self, body: &'a [Statement], scope: &Scope<'a>, flow: Flow) -> Result<i32> {
        let action = self.reserve()?;
        self.waiting.push(Waiting { action, body, scope: scope.clone(), flow });
        Ok(action)
    }

    pub(super) fn after(
        &mut self,
        statement: &'a Statement,
        rest: &'a [Statement],
        scope: &Scope<'a>,
        flow: Flow,
    ) -> Result<i32> {
        if rest.is_empty() {
            return Ok(flow.next);
        }
        let mut scope = scope.clone();
        self.touch_by(std::slice::from_ref(statement), &mut scope);
        self.follow(rest, &scope, flow)
    }

    pub(super) fn animated(
        &mut self,
        body: &'a [Statement],
        motion: Motion,
        after: i32,
        scope: Scope<'a>,
        flow: Flow,
    ) -> Result<ActionOp> {
        let action = self.follow(body, &scope, Flow { motion, ..flow.then(after) })?;
        Ok(ActionOp::Jump { action })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn function(
        &mut self,
        function: &'a Function,
        body: &'a [Statement],
        given: &'a [Option<Expr>],
        result: i32,
        after: i32,
        mut scope: Scope<'a>,
        flow: Flow,
    ) -> Result<Ops> {
        if flow.depth == DEEPEST {
            return Err(too_long(function.place));
        }
        let mut ops = Vec::new();
        let inside = self.parameters(function, body, given, &mut scope, flow, &mut ops)?;
        if result != NONE {
            ops.push(ActionOp::SetLocal { index: result, expr: self.nothing() });
        }
        let flow = Flow { next: after, back: after, result, depth: flow.depth + 1, ..flow };
        ops.extend(self.statements(body, inside, flow)?.0);
        Ok(ops)
    }

    pub(super) fn ends(&self, function: FunctionId, place: Place) -> Result<()> {
        if !self.kinds.repeats(function) {
            return Ok(());
        }
        let what = format!("A call of `{}`, an action that calls itself,", self.page.function(function).name);
        Err(Box::new(later(place, &what).help("Write a `for` in it instead")))
    }

    pub(super) fn nothing(&mut self) -> i32 {
        self.intern(vec![Instr::Push(Value::Null)])
    }

    pub(super) fn awaited(
        &mut self,
        statement: &'a Statement,
        rest: &'a [Statement],
        scope: Scope<'a>,
        flow: Flow,
    ) -> Result<Ops> {
        let Statement::Await { what, timeout, into, place } = statement else { return Ok(Vec::new()) };
        let place = *place;
        let mut known = scope.clone();
        let mut before = Vec::new();
        let (result, after) = match into {
            None => (NONE, self.after(statement, rest, &scope, flow)?),
            Some(into) => {
                let indices = self.indices(into, &mut known, flow, &mut before)?;
                let result = self.room(&mut known)?;
                if scope.bound(into.local).is_none() {
                    known.bind(into.local, Bound::Local(result));
                    (result, self.after(statement, rest, &known, flow)?)
                } else {
                    let mut then = known.clone();
                    self.touch_by(std::slice::from_ref(statement), &mut then);
                    let mut ops = self.refresh_in(into, &mut then, flow)?;
                    let renamed = self.rows_that_change_their_key(statement, &mut then, flow, &mut ops)?;
                    ops.push(self.put(into, &indices, vec![Instr::Local(result)], &then)?);
                    self.keep_their_new_key(renamed, then.count, &mut ops)?;
                    let after = self.after(statement, rest, &scope, flow)?;
                    let action = self.reserve()?;
                    let ops = timed(ops, flow.motion).into_iter().chain(jump(after)).collect();
                    self.actions[action as usize] = together(ops);
                    (result, action)
                }
            }
        };
        if let Awaited::Function { function, given } = what {
            if let Some(timeout) = timeout {
                return Err(later(timeout.place, "A timeout on a function of the page"));
            }
            self.ends(*function, place)?;
            let function = self.page.function(*function);
            let checked::FunctionBody::Actions(body) = &function.body else {
                return Err(later(place, "This await"));
            };
            before.extend(self.function(function, body, given, result, after, known, flow)?);
            return Ok(before);
        }
        let (timeout, waits) = match timeout {
            None => (NONE, false),
            Some(Expr { kind: ExprKind::Nil, .. }) => (NONE, true),
            Some(seconds) => (self.expression(seconds, &scope)?, false),
        };
        let site = AwaitSite {
            timeout,
            waits,
            result_local: result,
            resume: after,
            catch_local: flow.error,
            on_error: flow.on_error,
        };
        let op = match what {
            Awaited::All(several) | Awaited::Race(several) => {
                let branches = several.iter().map(|what| self.branch(what, place, &scope)).collect::<Result<_>>()?;
                ActionOp::AwaitGroup { race: matches!(what, Awaited::Race(_)), branches, site }
            }
            one => {
                let AwaitBranch { function, args } = self.branch(one, place, &scope)?;
                ActionOp::AwaitHost { function, args, site }
            }
        };
        before.push(op);
        Ok(before)
    }

    fn branch(&mut self, what: &'a Awaited, place: Place, scope: &Scope<'a>) -> Result<AwaitBranch> {
        match what {
            Awaited::Extern { function, given } => {
                let args = self.app_s_values(*function, given, scope)?;
                Ok(AwaitBranch { function: self.app_function(&app_name(self.page.external(*function))), args })
            }
            Awaited::Sleep(seconds) => {
                let mut code = self.code(seconds, scope)?;
                code.extend([Instr::Push(Value::Int(1000)), Instr::Binary(BinaryOp::Mul)]);
                Ok(AwaitBranch { function: self.app_function("time.sleep"), args: vec![self.kept(code)] })
            }
            Awaited::Function { .. } | Awaited::All(_) | Awaited::Race(_) => Err(later(place, "This await")),
        }
    }

    fn room(&mut self, scope: &mut Scope<'a>) -> Result<i32> {
        if scope.count >= MOST_LOCALS {
            return Err(too_long(self.at));
        }
        scope.count += 1;
        Ok(scope.count - 1)
    }

    pub(super) fn for_statement(
        &mut self,
        statement: &'a Statement,
        each: &'a For<Statement>,
        rest: &'a [Statement],
        scope: Scope<'a>,
        flow: Flow,
    ) -> Result<Ops> {
        let after = self.after(statement, rest, &scope, flow)?;
        let list = self.expression(&each.list, &scope)?;
        let mut inside = scope;
        inside.is_in_loop = true;
        self.touch_by(&each.body, &mut inside);
        let (of, at, item) = (self.room(&mut inside)?, self.room(&mut inside)?, self.room(&mut inside)?);
        inside.bind(each.item, Bound::Local(item));
        if let Some(index) = each.index {
            inside.bind(index, Bound::Local(at));
        }
        let header = self.reserve()?;
        self.loop_at(header, each.place);
        let next = self.reserve()?;
        let more = self.intern(vec![Instr::Local(at), Instr::Push(Value::Int(1)), Instr::Binary(BinaryOp::Add)]);
        self.actions[next as usize].ops =
            vec![ActionOp::SetLocal { index: at, expr: more }, ActionOp::Jump { action: header }];
        let is_left =
            vec![Instr::Local(at), Instr::Local(of), Instr::Call(Builtin::Count, 1), Instr::Binary(BinaryOp::Lt)];
        let cond = self.intern(is_left);
        let element = self.intern(vec![Instr::Local(of), Instr::Local(at), Instr::Index]);
        let mut then = vec![ActionOp::SetLocal { index: item, expr: element }];
        then.extend(self.statements(&each.body, inside, flow.then(next))?.0);
        let otherwise = jump(after).into_iter().collect();
        let ops = timed(vec![ActionOp::IfElse { cond, then, otherwise }], flow.motion);
        self.actions[header as usize].ops = ops;
        let first = self.intern(vec![Instr::Push(Value::Int(0))]);
        Ok(vec![
            ActionOp::SetLocal { index: of, expr: list },
            ActionOp::SetLocal { index: at, expr: first },
            ActionOp::Jump { action: header },
        ])
    }

    pub(super) fn tried(
        &mut self,
        statement: &'a Statement,
        rest: &'a [Statement],
        scope: Scope<'a>,
        flow: Flow,
    ) -> Result<Ops> {
        let Statement::Try { body, error, catch, .. } = statement else { return Ok(Vec::new()) };
        let after = flow.then(self.after(statement, rest, &scope, flow)?);
        let mut caught = scope.clone();
        self.touch_by(body, &mut caught);
        let index = match *error {
            Some(name) => {
                let index = self.room(&mut caught)?;
                caught.bind(name, Bound::Local(index));
                index
            }
            None => NONE,
        };
        let on_error = self.follow(catch, &caught, after)?;
        Ok(self.statements(body, scope, Flow { on_error, error: index, ..after })?.0)
    }

    pub(super) fn returned(&mut self, value: Option<&'a Expr>, scope: &Scope<'a>, flow: Flow) -> Result<Ops> {
        let mut ops = Vec::new();
        if let Some(value) = value
            && flow.result != NONE
        {
            ops.push(ActionOp::SetLocal { index: flow.result, expr: self.expression(value, scope)? });
        }
        ops.extend(jump(flow.back));
        Ok(ops)
    }
}
