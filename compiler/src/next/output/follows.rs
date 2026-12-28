use std::collections::HashSet;
use std::rc::Rc;

use loom_page::{ActionOp, BinaryOp, Builtin, EachOp, Instr, UnaryOp, Value};

use super::actions::{ANY, Asked, Late, Ops, Reading, Touched, append, bind_kept, each_target};
use super::checked::{
    Block, Case, Component, Condition, Expr, ExprKind, For, Let, LocalId, Modifier, Switch, Target, View,
};
use super::functions::Found;
use super::measure::held;
use super::page::LONGEST_CHAIN;
use super::scope::{Bound, Gone, Kept, Scope};
use super::waits::Flow;
use super::{MOST_LOCALS, Result, Writer, later, too_long};

pub(super) struct Follower<'a> {
    pub origin: Origin<'a>,
    pub at: usize,
    pub reads: Rc<[LocalId]>,
}

pub(super) struct Again<'a> {
    pub local: LocalId,
    pub value: &'a Expr,
    pub user: Scope<'a>,
    pub times: usize,
}

#[derive(Clone, Copy)]
pub(super) enum Origin<'a> {
    Let(&'a Expr),
    Parameter,
    Slot,
    Has(&'a Expr),
    Case(&'a Switch<Vec<View>>, &'a Case<Vec<View>>),
    Item(&'a For<View>),
    Index(&'a For<View>),
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Follows {
    #[default]
    Lets,
    Names,
}

pub(super) fn has_own_key(each: &For<View>) -> bool {
    each.key.as_ref().is_some_and(|key| key.kind != ExprKind::Local(each.item))
}

fn without_doubles(all: Vec<Gone>) -> Vec<Gone> {
    let mut each = Vec::new();
    for one in all {
        if !each.contains(&one) {
            each.push(one);
        }
    }
    each
}

#[derive(Default)]
struct From {
    can_go: HashSet<usize>,
    reads_a_state: bool,
    seen: HashSet<(usize, LocalId)>,
}

impl<'a> Writer<'a> {
    pub(super) fn follow_all(&mut self) {
        for component in &self.page.components {
            self.follow_component(component);
        }
    }

    fn follow_component(&mut self, component: &'a Component) {
        for parameter in &component.parameters {
            self.follow_name(parameter.local, Origin::Parameter, &[]);
        }
        component.lets.iter().for_each(|one| self.follows(one));
        self.follow_views(&component.views);
    }

    pub(super) fn follows(&mut self, one: &'a Let) {
        self.follow_name(one.local, Origin::Let(&one.value), &[&one.value]);
    }

    fn follow_name(&mut self, local: LocalId, origin: Origin<'a>, values: &[&'a Expr]) {
        if !self.lets.contains_key(&local) {
            let mut found = Found::default();
            values.iter().for_each(|value| found.add(value));
            let reads = self.in_the_end(&found).into();
            self.lets.insert(local, Follower { origin, at: self.lets.len(), reads });
        }
    }

    fn follow_block(&mut self, block: &'a Block) {
        block.names.iter().for_each(|name| self.follow_name(*name, Origin::Slot, &[]));
        self.follow_views(&block.views);
    }

    fn follow_modifiers(&mut self, modifiers: &'a [Modifier]) {
        for modifier in modifiers {
            if let Modifier::BuiltIn { block: Some(block), .. } = modifier {
                self.follow_block(block);
            }
        }
    }

    fn follow_views(&mut self, views: &'a [View]) {
        for view in views {
            match view {
                View::Let(one) => self.follows(one),
                View::BuiltIn(view) => {
                    view.block.iter().for_each(|block| self.follow_block(block));
                    self.follow_modifiers(&view.modifiers);
                }
                View::Component(used) => {
                    self.follow_views(&used.content);
                    used.slots.iter().flatten().for_each(|block| self.follow_block(block));
                    self.follow_modifiers(&used.modifiers);
                }
                View::If(branch) => {
                    for condition in &branch.conditions {
                        if let Condition::Has(one) = condition {
                            self.follow_name(one.local, Origin::Has(&one.value), &[&one.value]);
                        }
                    }
                    self.follow_views(&branch.then);
                    self.follow_views(&branch.otherwise);
                }
                View::For { each, .. } => {
                    let values: Vec<_> = [&each.list].into_iter().chain(&each.key).collect();
                    self.follow_name(each.item, Origin::Item(each), &values);
                    each.index.iter().for_each(|index| self.follow_name(*index, Origin::Index(each), &values));
                    self.follow_views(&each.body);
                }
                View::Switch(switch) => {
                    for case in &switch.cases {
                        if let Some(holds) = held(case) {
                            self.follow_name(holds, Origin::Case(switch, case), &[&switch.value]);
                        }
                        self.follow_views(&case.body);
                    }
                    switch.otherwise.iter().for_each(|views| self.follow_views(views));
                }
                View::Slot { otherwise, .. } => self.follow_views(otherwise),
                View::Content(_) => {}
            }
        }
    }

    pub(super) fn follower(&self, local: LocalId, scope: &Scope<'a>) -> Option<&Follower<'a>> {
        let follower = self.lets.get(&local)?;
        let is_inside = scope.follows == Follows::Names;
        let is_given = || matches!(scope.bound(local), Some(Bound::Given(..) | Bound::Held(..)));
        let is_one = match follower.origin {
            Origin::Let(_) => true,
            Origin::Parameter => is_given(),
            Origin::Slot => is_inside && is_given(),
            Origin::Item(each) | Origin::Index(each) => is_inside && has_own_key(each),
            Origin::Has(_) | Origin::Case(..) => is_inside,
        };
        is_one.then_some(follower)
    }

    pub(super) fn refresh_given(
        &mut self,
        mut given: Vec<Again<'a>>,
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<()> {
        while let Some(last) = given.last() {
            let from = last.user.clone();
            let (beside, others): (Vec<_>, Vec<_>) = given.into_iter().partition(|one| one.user.is_beside(&from));
            given = others;
            let mut user = from.at(scope.count).following(Follows::Names);
            user.touched_as(scope);
            bind_kept(&mut user);
            let mut asked = Asked::default();
            for one in &beside {
                let times = if self.is_plain(one.value, &user) { one.times } else { 1 };
                let reading = Reading { times, ..Reading::default() };
                self.ask(one.value, &user, reading, &mut asked);
            }
            self.refresh(asked, &mut user, flow, ops)?;
            for one in beside.iter().rev() {
                let gone = self.gone_of(one.value, &user);
                if let Some(Bound::Held(index, ..)) = scope.bound(one.local)
                    && !gone.is_empty()
                {
                    let expr = self.expression(one.value, &user)?;
                    self.unless_gone(&gone, vec![ActionOp::SetLocal { index, expr }], ops);
                    scope.bind_again(one.local, Bound::Held(index, one.value, user.clone()));
                    scope.refreshed(one.local, 0);
                } else {
                    let made = self.fresh_value(one.local, one.value, one.times == 1, &mut user, flow, ops)?;
                    scope.bind_again(one.local, made.0.with(one.value, &user));
                    scope.refreshed(one.local, made.1);
                }
                scope.is_gone_if(one.local, gone);
            }
            scope.count = user.count;
        }
        Ok(())
    }

    pub(super) fn fresh_value(
        &mut self,
        local: LocalId,
        value: &'a Expr,
        is_once: bool,
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<(Bound<'a>, usize)> {
        let found = Found::in_value(value);
        let length = found.reads.iter().map(|read| scope.written_out(*read)).max().unwrap_or(0) + 1;
        if self.is_function(local) || self.is_plain(value, scope) {
            return Ok((Bound::Given(value, scope.clone()), 0));
        }
        if is_once && length < LONGEST_CHAIN {
            return Ok((Bound::Given(value, scope.clone()), length));
        }
        let expr = self.expression(value, scope)?;
        Ok((Bound::Local(self.store(expr, scope, flow, ops)?), 0))
    }

    fn comes_from(&self, local: LocalId, scope: &Scope<'a>, from: &mut From) {
        if !from.seen.insert((scope.component(), local)) {
            return;
        }
        let Some(bound) = scope.bound(local) else { return };
        let origin = self.lets.get(&local).map(|one| one.origin);
        let is_followed = self.follower(local, scope).is_some();
        match (origin, bound) {
            (Some(Origin::Parameter | Origin::Slot), Bound::Given(value, user) | Bound::Held(_, value, user)) => {
                self.value_comes_from(value, &user.following(Follows::Names), from);
            }
            (_, Bound::Part(target, user, _)) => {
                let user = user.following(Follows::Names);
                self.comes_from(target.local, &user, from);
                each_target(target, &mut |at| self.value_comes_from(at, &user, from));
            }
            (Some(Origin::Item(each) | Origin::Index(each)), _) if is_followed => {
                from.can_go.insert(std::ptr::from_ref(each).addr());
            }
            (Some(Origin::Has(value)), _) if is_followed => {
                from.can_go.insert(std::ptr::from_ref(value).addr());
            }
            (Some(Origin::Case(switch, _)), _) if is_followed => {
                from.can_go.insert(std::ptr::from_ref(switch).addr());
            }
            (_, bound) => from.reads_a_state |= !self.states_of(&bound).is_empty(),
        }
    }

    fn value_comes_from(&self, value: &'a Expr, scope: &Scope<'a>, from: &mut From) {
        from.reads_a_state |= self.read_states(value, scope).contains(&ANY);
        self.read_in_the_end(value).into_iter().for_each(|read| self.comes_from(read, scope, from));
    }

    pub(super) fn is_from_a_row(&self, value: &'a Expr, scope: &Scope<'a>) -> bool {
        let mut from = From::default();
        self.value_comes_from(value, scope, &mut from);
        !from.can_go.is_empty()
    }

    pub(super) fn late_values(&self, e: &'a Expr, scope: &Scope<'a>, touched: &Touched, late: &mut Late<'a>) {
        if Some(scope.component()) != late.component {
            return;
        }
        for local in self.read_in_the_end(e) {
            let bound = scope.bound(local);
            if !matches!(bound, Some(Bound::Given(..) | Bound::Part(_, _, None))) {
                continue;
            }
            let mut from = From::default();
            self.comes_from(local, scope, &mut from);
            if !from.can_go.is_empty() && !late.can_go.contains(&local) {
                late.can_go.push(local);
            }
            let sources = from.can_go.len() + usize::from(from.reads_a_state);
            if !from.can_go.is_empty()
                && sources > 1
                && !late.values.contains(&local)
                && touched.meets(&self.states_in_the_end(local, scope))
            {
                late.values.push(local);
            }
        }
    }

    pub(super) fn gone_of(&self, value: &'a Expr, scope: &Scope<'a>) -> Vec<Gone> {
        let mut all: Vec<Gone> = Vec::new();
        for local in self.read_in_the_end(value) {
            all.extend(scope.gone(local));
        }
        without_doubles(all)
    }

    pub(super) fn gone_of_target(&self, target: &'a Target, scope: &Scope<'a>) -> Vec<Gone> {
        let mut all = scope.gone(target.local).to_vec();
        each_target(target, &mut |at| all.extend(self.gone_of(at, scope)));
        without_doubles(all)
    }

    pub(super) fn unless_gone(&mut self, gone: &[Gone], then: Ops, ops: &mut Ops) {
        if gone.is_empty() {
            ops.extend(then);
        } else {
            let cond = self.kept(Gone::none_of(gone));
            ops.push(ActionOp::IfElse { cond, then, otherwise: Ops::new() });
        }
    }

    pub(super) fn refresh_name(
        &mut self,
        local: LocalId,
        origin: Origin<'a>,
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<()> {
        let Some(bound) = scope.bound(local) else { return Ok(()) };
        let slot = match bound {
            Bound::Local(at) => Some(at),
            _ => None,
        };
        let (mut gone, now) = match origin {
            Origin::Let(_) | Origin::Parameter | Origin::Slot => return Ok(()),
            Origin::Item(each) | Origin::Index(each) => return self.refresh_row(each, scope, flow, ops),
            Origin::Case(switch, case) => {
                let subject = if self.is_plain(&switch.value, scope) {
                    Bound::Given(&switch.value, scope.clone())
                } else {
                    let expr = self.expression(&switch.value, scope)?;
                    Bound::Local(self.store(expr, scope, flow, ops)?)
                };
                let mut is_it = Vec::new();
                self.is_case(case, &switch.value.ty, &subject, scope.count, &mut is_it)?;
                let is_it = self.kept(is_it);
                let is_it = self.store(is_it, scope, flow, ops)?;
                let mut gone = self.gone_of(&switch.value, scope);
                gone.push(Gone::Not(is_it));
                (gone, Bound::Payload(Rc::new(subject)))
            }
            Origin::Has(value) => {
                let expr = self.expression(value, scope)?;
                let now = self.store(expr, scope, flow, ops)?;
                let mut gone = self.gone_of(value, scope);
                gone.push(Gone::Nil(now));
                (gone, Bound::Local(now))
            }
        };
        gone = without_doubles(gone);
        match slot {
            Some(index) => {
                let mut code = Vec::new();
                self.emit_bound(&now, scope.count, self.page.local(local).place, &mut code)?;
                let expr = self.kept(code);
                self.unless_gone(&gone, vec![ActionOp::SetLocal { index, expr }], ops);
            }
            None => scope.bind_again(local, now),
        }
        scope.is_gone_if(local, gone);
        scope.refreshed(local, 0);
        Ok(())
    }

    fn refresh_row(&mut self, each: &'a For<View>, scope: &mut Scope<'a>, flow: Flow, ops: &mut Ops) -> Result<()> {
        let Some(Bound::Local(item)) = scope.bound(each.item) else {
            return Err(later(each.place, "A row's value in this block"));
        };
        let index = item + 1;
        let around = self.gone_of(&each.list, scope);
        let mut code = Vec::new();
        self.found_row(each, scope, &mut code)?;
        if !around.is_empty() {
            let mut whole = Gone::none_of(&around);
            self.choose(
                0,
                &mut whole,
                |_, whole| {
                    append(whole, code);
                    Ok(())
                },
                |_, whole| {
                    whole.push(Instr::Push(Value::Int(-1)));
                    Ok(())
                },
            )?;
            code = whole;
        }
        let expr = self.kept(code);
        let at = self.store(expr, scope, flow, ops)?;
        let gone = vec![Gone::BelowZero(at)];
        let mut code = Vec::new();
        self.emit(&each.list, scope, &mut code)?;
        code.extend([Instr::Local(at), Instr::Index]);
        let then = vec![
            ActionOp::SetLocal { index: item, expr: self.kept(code) },
            ActionOp::SetLocal { index, expr: self.intern(vec![Instr::Local(at)]) },
        ];
        let cond = self.kept(Gone::none_of(&gone));
        let mut is_long = Vec::new();
        self.is_long(each, scope, &mut is_long)?;
        let is_long = self.kept(is_long);
        let stays = vec![ActionOp::SetLocal { index: at, expr: self.intern(vec![Instr::Local(index)]) }];
        let otherwise = vec![ActionOp::IfElse { cond: is_long, then: stays, otherwise: Ops::new() }];
        ops.push(ActionOp::IfElse { cond, then, otherwise });
        for local in [Some(each.item), each.index].into_iter().flatten() {
            scope.is_gone_if(local, gone.clone());
            scope.refreshed(local, 0);
        }
        Ok(())
    }

    fn is_long(&mut self, each: &'a For<View>, scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        let is_any = self.kept(vec![Instr::Push(Value::Bool(true))]);
        self.emit(&each.list, scope, code)?;
        code.extend([Instr::Call(Builtin::Count, 1), Instr::Push(Value::Int(0)), Instr::Binary(BinaryOp::Gt)]);
        self.emit(&each.list, scope, code)?;
        code.push(Instr::Each(EachOp::Any, is_any, scope.count as u8));
        code.extend([Instr::Unary(UnaryOp::Not), Instr::Binary(BinaryOp::And)]);
        Ok(())
    }

    fn found_row(&mut self, each: &'a For<View>, scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        let op = EachOp::FindIndex;
        self.emit(&each.list, scope, code)?;
        let base = scope.count;
        let now = scope.at(base + op.frame() as i32);
        if now.count > MOST_LOCALS {
            return Err(too_long(each.place));
        }
        let mut inside = now.clone();
        inside.bind(each.item, Bound::Local(base));
        each.index.iter().for_each(|index| inside.bind(*index, Bound::Local(base + 1)));
        let mut is_it = Vec::new();
        let were_off = std::mem::replace(&mut self.faults.are_off, true);
        let keys = [&inside, &now].into_iter();
        let mut written = keys.flat_map(|scope| each.key.iter().map(move |key| (key, scope)));
        let written = written.try_for_each(|(key, scope)| self.emit(key, scope, &mut is_it));
        self.faults.are_off = were_off;
        written?;
        is_it.push(Instr::Binary(BinaryOp::Eq));
        let is_it = self.kept(is_it);
        code.push(self.long(Instr::Each(op, is_it, base as u8), each.place));
        Ok(())
    }

    pub(super) fn late_through(
        &self,
        e: &'a Expr,
        scope: &Scope<'a>,
        touched: &Touched,
        late: &mut Late<'a>,
        seen: &mut HashSet<(usize, LocalId)>,
    ) {
        for local in self.read_in_the_end(e) {
            if !seen.insert((scope.component(), local)) {
                continue;
            }
            let Some(bound) = scope.bound(local) else { continue };
            match (self.follower(local, scope).map(|one| one.origin), bound) {
                (Some(Origin::Parameter | Origin::Slot), Bound::Given(value, user) | Bound::Held(_, value, user)) => {
                    self.late_through(value, &user.following(Follows::Names), touched, late, seen);
                }
                (Some(Origin::Has(_) | Origin::Case(..)), bound @ (Bound::Given(..) | Bound::Payload(_))) => {
                    self.late_name(local, bound, scope, touched, late);
                }
                _ => {}
            }
        }
    }

    fn late_name(&self, local: LocalId, bound: Bound<'a>, scope: &Scope<'a>, touched: &Touched, late: &mut Late<'a>) {
        let component = scope.component();
        let is_kept = |one: &Kept| (one.component, one.local) == (component, local);
        let is_known =
            late.kept.iter().any(is_kept) || late.heard.iter().any(|one| (one.0, one.1) == (component, local));
        if !is_known && touched.meets(&self.states_of(&bound)) {
            late.heard.push((component, local, bound));
        }
    }
}
