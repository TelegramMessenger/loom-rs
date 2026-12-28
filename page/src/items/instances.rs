use std::cell::Cell;
use std::collections::BTreeMap;
use std::mem;
use std::ops::{Range, RangeInclusive};

use super::{
    Changed, Cx, ENVIRONMENT, Headings, Item, Items, LATE, NO_ITEM, NONE, Of, Plan, Plans, Prop, Role, same, slot_bit,
};
use crate::{Document, FirstOf, Instr, PropValue, Value};

const GIVEN: u32 = 1 << 27;
const OWN: u32 = 1 << 28;
const ALL: u32 = u32::MAX;

struct Own {
    expr: u32,
    mask: u64,
    follows: bool,
}

struct Body {
    root: u32,
    given: usize,
    own: Box<[Own]>,
}

#[derive(Default)]
pub(super) struct Bodies(Option<Box<Known>>);

struct Known {
    bodies: Box<[Body]>,
    actions: Box<[bool]>,
    page: u64,
    read: Box<[u32]>,
}

impl Body {
    fn count(&self) -> usize {
        self.given + self.own.len()
    }
}

impl Plans {
    fn kept_or_asked(&self, component: u32, instance: &Instance) -> impl Iterator<Item = usize> {
        let plan = &self.nodes[instance.node as usize];
        let body = self.bodies.of(component);
        let given = if plan.own & ENVIRONMENT != 0 { plan.count as usize } else { 0 };
        let props = &self.props[plan.first as usize..][..given];
        let asked = (0..).zip(props).filter(|(_, prop)| prop.mask & ENVIRONMENT != 0).map(|(slot, _)| slot);
        let own = (body.given..).zip(&body.own).filter(|(_, own)| !own.follows || own.mask & ENVIRONMENT != 0);
        asked.chain(own.map(|(slot, _)| slot))
    }
}

impl Bodies {
    pub fn prepare(document: &Document, mask: impl Fn(i32) -> u64) -> Bodies {
        if document.components().is_empty() {
            return Bodies::default();
        }
        let own = |value: &crate::ComponentValue| match value.first {
            FirstOf::Constant(_) => Own { expr: NONE, mask: 0, follows: false },
            FirstOf::Expr(x) => Own { expr: x as u32, mask: mask(x), follows: value.follows },
        };
        let bodies: Box<[Body]> = document
            .components()
            .iter()
            .map(|component| Body {
                root: component.root as u32,
                given: component.given.len(),
                own: component.values.iter().map(own).collect(),
            })
            .collect();
        let read = document.exprs.iter().filter(|e| e.reads_page()).flat_map(|e| &e.code);
        let read = read.filter_map(|instr| match instr {
            Instr::PageSlot(slot) => Some(*slot as u32),
            _ => None,
        });
        let mut read: Vec<u32> = read.collect();
        read.sort_unstable();
        read.dedup();
        let page = read.iter().fold(0, |all, &slot| all | slot_bit(slot as usize));
        let mut actions = vec![false; document.actions.len()];
        let mut stack: Vec<i32> = document.components().iter().map(|component| component.root).collect();
        while let Some(node) = stack.pop() {
            let node = &document.nodes[node as usize];
            stack.extend(&node.children);
            for prop in &node.props {
                if let PropValue::Action(action) = prop.value {
                    actions[action as usize] = true;
                }
            }
        }
        Bodies(Some(Box::new(Known { bodies, actions: actions.into(), page, read: read.into() })))
    }

    #[inline]
    pub fn have(&self, action: u32) -> bool {
        self.0.as_ref().is_some_and(|known| known.actions[action as usize])
    }

    fn of(&self, component: u32) -> &Body {
        &self.0.as_ref().expect("a page with components").bodies[component as usize]
    }

    pub fn roots(&self) -> impl Iterator<Item = usize> {
        self.0.iter().flat_map(|known| &known.bodies).map(|body| body.root as usize)
    }

    pub fn reads_outside(&self, component: u32, nodes: &[Plan]) -> u64 {
        let body = self.of(component);
        let own = body.own.iter().fold(nodes[body.root as usize].below(), |all, one| all | one.mask);
        own & ENVIRONMENT
    }

    #[inline]
    pub fn passes_on(&self, changed: &Changed) -> bool {
        self.0.as_ref().is_some_and(|known| changed.touches_known(known.page, &known.read))
    }
}

struct Instance {
    changed: u64,
    item: u32,
    node: u32,
    depth: u32,
    settled: u32,
    held: Cell<u16>,
    is_due: bool,
    has_no_long_list: bool,
}

#[derive(Default)]
struct Pool {
    values: Vec<Value>,
    count: usize,
    instances: Vec<Instance>,
    free: Vec<u32>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Name {
    component: u32,
    at: u32,
}

impl Name {
    fn key(self) -> Value {
        Value::Int(i64::from(self.component) << 32 | i64::from(self.at))
    }

    fn of(key: &Value) -> Option<Name> {
        let n = key.as_int()?;
        Some(Name { component: (n >> 32) as u32, at: n as u32 })
    }
}

pub(super) struct Opened {
    component: u32,
    values: Vec<Value>,
    run: Range<usize>,
    floor: usize,
}

#[derive(Default)]
pub(super) struct Instances(Option<Box<Tables>>);

#[derive(Default)]
struct Tables {
    pools: Vec<Pool>,
    due: Vec<Vec<Name>>,
    depth: usize,
    walked: Option<u32>,
    unsettled: Vec<Name>,
    edited: Vec<(Name, u32, usize)>,
    late: BTreeMap<Name, Vec<u32>>,
    is_owing: bool,
}

impl Tables {
    fn instance(&mut self, name: Name) -> &mut Instance {
        &mut self.pools[name.component as usize].instances[name.at as usize]
    }

    fn note(&mut self, name: Name, changed: &Changed) {
        if !changed.late().is_empty() {
            self.late.entry(name).or_default().extend(changed.late());
        }
        let instance = self.instance(name);
        instance.changed |= changed.bits();
        instance.has_no_long_list = false;
        if !mem::replace(&mut instance.is_due, true) {
            let depth = instance.depth as usize;
            self.owe(depth, name);
        }
    }

    fn changed(&mut self, name: Name, bits: u64) -> Changed {
        let mut late = if bits & LATE == 0 { Vec::new() } else { self.late.remove(&name).unwrap_or_default() };
        late.sort_unstable();
        late.dedup();
        Changed::of(bits, late)
    }

    fn owe(&mut self, depth: usize, name: Name) {
        if self.due.len() <= depth {
            self.due.resize_with(depth + 1, Vec::new);
        }
        self.due[depth].push(name);
        self.is_owing = true;
    }

    fn remove(&mut self, name: Name) {
        self.instance(name).item = NO_ITEM;
        self.free(name);
    }

    fn free(&mut self, name: Name) {
        let pool = &mut self.pools[name.component as usize];
        let instance = &pool.instances[name.at as usize];
        if instance.item != NO_ITEM || instance.is_due || instance.held.get() > 0 {
            return;
        }
        let start = name.at as usize * pool.count;
        pool.values[start..start + pool.count].fill(Value::Null);
        pool.free.push(name.at);
    }
}

impl Instances {
    fn tables(&mut self) -> &mut Tables {
        self.0.get_or_insert_default()
    }

    pub fn remove(&mut self, key: &Value) {
        if let Some(name) = Name::of(key) {
            self.tables().remove(name);
        }
    }

    #[inline]
    fn is_owing(&self) -> bool {
        self.0.as_ref().is_some_and(|tables| tables.is_owing)
    }
}

impl Cx<'_> {
    fn given(&mut self, p: Prop, locals: &[Value]) -> Value {
        let passed_on = match self.document.exprs.get(p.expr as usize).map(|expr| &expr.code[..]) {
            Some([Instr::Slot(slot)]) => self.slots.get(*slot as usize),
            Some([Instr::Local(local)]) => locals.get(*local as usize),
            Some([Instr::Push(value)]) => Some(value),
            _ => None,
        };
        passed_on.cloned().unwrap_or_else(|| self.prop(p, locals))
    }
}

impl Items {
    #[inline]
    pub(crate) fn owes_instances(&self) -> bool {
        self.instances.is_owing()
    }

    #[inline]
    pub(crate) fn instance_around(&self, mut item: u32) -> Option<Name> {
        self.instances.0.as_ref()?;
        while self.has(item) {
            let one = &self.items[item as usize];
            if one.role == Role::Instance {
                return Name::of(&one.key);
            }
            item = one.parent;
        }
        None
    }

    pub(crate) fn hold_instance(&self, item: u32) -> Option<Name> {
        let name = self.instance_around(item)?;
        let held = &self.instances.0.as_ref()?.pools[name.component as usize].instances[name.at as usize].held;
        held.set(held.get() + 1);
        Some(name)
    }

    pub(crate) fn release_instance(&mut self, name: Name) {
        let tables = self.instances.tables();
        *tables.instance(name).held.get_mut() -= 1;
        tables.free(name);
    }

    #[inline]
    pub(super) fn is_walked(&self, item: u32) -> bool {
        self.instances.0.as_ref().is_some_and(|tables| tables.walked == Some(item))
    }

    pub(super) fn node_of_use(&self, item: u32) -> Option<u32> {
        let name = self.instance_around(item)?;
        Some(self.instances.0.as_ref()?.pools[name.component as usize].instances[name.at as usize].node)
    }

    pub fn instance(&self, item: u32) -> Option<&[Value]> {
        let one = &self.items[item as usize];
        let name = Name::of(&one.key).filter(|_| one.role == Role::Instance)?;
        let pool = &self.instances.0.as_ref()?.pools[name.component as usize];
        let start = name.at as usize * pool.count;
        pool.values.get(start..start + pool.count)
    }

    pub(super) fn states_like(&mut self, cx: &mut Cx, at: u32, kept: &Items, of: u32) {
        let Some(theirs) = kept.instance(of) else { return };
        let Some(name) = Name::of(&self.items[at as usize].key).filter(|_| self.instance(at).is_some()) else { return };
        let body = cx.plans.bodies.of(name.component);
        let (mut values, run) = self.take_instance(name);
        let (mine, mut changed) = (&mut values[run], Changed::default());
        for (slot, one) in (body.given..).zip(&body.own) {
            if !one.follows && !same(&mine[slot], &theirs[slot]) {
                mine[slot] = theirs[slot].clone();
                changed.note(slot);
            }
        }
        self.put_instance(name, values, &changed);
        self.settle_instances(cx);
    }

    pub(crate) fn take_instance(&mut self, name: Name) -> (Vec<Value>, Range<usize>) {
        let pool = &mut self.instances.tables().pools[name.component as usize];
        let start = name.at as usize * pool.count;
        (mem::take(&mut pool.values), start..start + pool.count)
    }

    #[inline]
    pub(super) fn within<R>(&mut self, cx: &mut Cx, at: u32, work: impl FnOnce(&mut Items, &mut Cx) -> R) -> R {
        let Some(name) = self.instance_around(at) else { return work(self, cx) };
        cx.machine.see_page(cx.program, cx.slots);
        let (values, run) = self.take_instance(name);
        let tables = self.instances.tables();
        let inside = tables.instance(name).depth as usize + 1;
        let depth = mem::replace(&mut tables.depth, inside);
        let Cx { document, plans, program, .. } = *cx;
        let mut inner = Cx { document, plans, program, machine: cx.machine, slots: &values[run], work: cx.work };
        let done = work(self, &mut inner);
        let tables = self.instances.tables();
        tables.depth = depth;
        tables.pools[name.component as usize].values = values;
        done
    }

    pub(super) fn edits_later(&mut self, at: u32) -> bool {
        let Some(name) = self.instance_around(at) else { return false };
        let edit = self.edits.len();
        let tables = self.instances.tables();
        tables.edited.push((name, at, edit));
        tables.note(name, &Changed::default());
        true
    }

    fn edit_lists_of(&mut self, cx: &mut Cx, name: Name) {
        let tables = self.instances.tables();
        let mine: Vec<_> = tables.edited.extract_if(.., |one| one.0 == name).collect();
        let edits = mem::take(&mut self.edits);
        for (_, at, edit) in mine {
            self.edit_rows(cx, at, &edits[edit]);
        }
        self.edits = edits;
    }

    pub(crate) fn find_in_instances<T>(&self, plans: &Plans, found: impl Fn(&Value) -> Option<T>) -> Option<T> {
        let tables = self.instances.0.as_ref()?;
        (0..).zip(&tables.pools).filter(|(_, pool)| pool.count > 0).find_map(|(component, pool)| {
            let live = pool.instances.iter().zip(pool.values.chunks(pool.count));
            let live = live.filter(|(one, _)| one.item != NO_ITEM && !one.has_no_long_list);
            live.flat_map(|(one, values)| plans.kept_or_asked(component, one).map(|slot| &values[slot]))
                .find_map(&found)
        })
    }

    pub(crate) fn change_in_instances(
        &mut self,
        plans: &Plans,
        change: impl Fn(&mut Value) -> bool,
        has_long_list: impl Fn(&Value) -> bool,
    ) {
        let Some(tables) = &mut self.instances.0 else { return };
        for component in 0..tables.pools.len() as u32 {
            for at in 0..tables.pools[component as usize].instances.len() as u32 {
                let pool = &mut tables.pools[component as usize];
                let instance = &pool.instances[at as usize];
                if instance.item == NO_ITEM || instance.has_no_long_list {
                    continue;
                }
                let start = at as usize * pool.count;
                let (mut slots, mut has_none) = (Changed::default(), true);
                for slot in plans.kept_or_asked(component, instance) {
                    let value = &mut pool.values[start + slot];
                    if change(value) {
                        slots.note(slot);
                    }
                    has_none = has_none && !has_long_list(value);
                }
                pool.instances[at as usize].has_no_long_list = has_none;
                if !slots.is_nothing() {
                    tables.note(Name { component, at }, &slots);
                }
            }
        }
    }

    fn is_heading_touched(&self, plans: &Plans, h: &Headings, changed: &Changed) -> bool {
        plans.is_touched(self.items[h.at as usize].node as usize, Of::Heading, h.reads, changed)
    }

    pub(super) fn forget_headings_read(&mut self, plans: &Plans, changed: &Changed) {
        let mut headings = mem::take(&mut self.headings);
        headings.retain(|h| !self.is_heading_touched(plans, h, changed) || self.instance_around(h.at).is_some());
        self.headings = headings;
    }

    fn forget_headings_in(&mut self, plans: &Plans, name: Name, changed: &Changed) {
        let mut headings = mem::take(&mut self.headings);
        headings.retain(|h| !self.is_heading_touched(plans, h, changed) || self.instance_around(h.at) != Some(name));
        self.headings = headings;
    }

    pub(crate) fn put_instance(&mut self, name: Name, values: Vec<Value>, changed: &Changed) {
        let tables = self.instances.tables();
        tables.pools[name.component as usize].values = values;
        if !changed.is_nothing() && tables.instance(name).item != NO_ITEM {
            tables.note(name, changed);
        }
    }

    pub(super) fn finish(&mut self, cx: &mut Cx) {
        self.forget_lift(cx);
        let mut opened: Vec<Opened> = Vec::new();
        loop {
            let Cx { document, plans, program, slots, .. } = *cx;
            let (floor, slots) = opened.last().map_or((0, slots), |one| (one.floor, &one.values[one.run.clone()]));
            let mut inner = Cx { document, plans, program, machine: cx.machine, slots, work: cx.work };
            if let Some(one) = self.fill_above(&mut inner, floor) {
                opened.push(one);
            } else if let Some(one) = opened.pop() {
                let tables = self.instances.tables();
                tables.pools[one.component as usize].values = one.values;
                tables.depth -= 1;
            } else {
                return;
            }
        }
    }

    #[inline(never)]
    pub(super) fn open_instance(&mut self, cx: &mut Cx, at: u32) -> Opened {
        let Item { node, scope, .. } = self.items[at as usize];
        let plan = &cx.plans.nodes[node as usize];
        let component = plan.key;
        let body = cx.plans.bodies.of(component);
        let tables = self.instances.tables();
        let depth = tables.depth;
        tables.depth = depth + 1;
        if tables.pools.len() <= component as usize {
            tables.pools.resize_with(component as usize + 1, Pool::default);
        }
        let pool = &mut tables.pools[component as usize];
        pool.count = body.count();
        let made = Instance {
            changed: 0,
            item: at,
            node,
            depth: depth as u32,
            settled: ALL,
            held: Cell::new(0),
            is_due: false,
            has_no_long_list: false,
        };
        let index = match pool.free.pop() {
            Some(index) => {
                pool.instances[index as usize] = made;
                index
            }
            None => {
                pool.instances.push(made);
                pool.instances.len() as u32 - 1
            }
        };
        let name = Name { component, at: index };
        let (start, end) = (index as usize * body.count(), (index as usize + 1) * body.count());
        let mut values = mem::take(&mut pool.values);
        if values.len() < end {
            values.resize(end, Value::Null);
        }
        let run = &mut values[start..end];
        for (k, place) in (0..plan.count).zip(&mut *run) {
            let p = cx.plans.props[(plan.first + k) as usize];
            *place = cx.given(p, &self.scopes[scope as usize]);
            self.check_instance(cx, at, GIVEN | k);
        }
        for k in 0..body.own.len() {
            run[body.given + k] = self.own_value(cx, name, at, k, run);
        }
        if self.is_failing {
            self.leave_unsettled(name, at);
        }
        let it = &mut self.items[at as usize];
        it.node = body.root;
        it.role = Role::Instance;
        it.owns = true;
        it.scope = 0;
        it.key = name.key();
        let floor = self.fill.len();
        self.fill.push(at);
        Opened { component, values, run: start..end, floor }
    }

    fn own_value(&mut self, cx: &mut Cx, name: Name, at: u32, k: usize, run: &[Value]) -> Value {
        let own = &cx.plans.bodies.of(name.component).own[k];
        if own.expr == NONE {
            return match &cx.document.components()[name.component as usize].values[k].first {
                FirstOf::Constant(value) => value.clone(),
                FirstOf::Expr(_) => Value::Null,
            };
        }
        let value = cx.machine.eval(cx.program, &cx.document.exprs, own.expr as usize, run, &[], cx.work);
        self.check_instance(cx, at, OWN | k as u32);
        value
    }

    fn has_failed(&self, item: u32, what: RangeInclusive<u32>) -> Option<u32> {
        let failing = &self.stopped.as_ref()?.failing;
        failing.range((item, *what.start())..=(item, *what.end())).next().map(|(&(_, what), _)| what)
    }

    fn settled(&self, at: u32) -> u32 {
        let mut around = NO_ITEM;
        let mut item = self.items[at as usize].parent;
        while self.has_failed(around, 0..=u32::MAX).is_none() {
            if item == NO_ITEM {
                let is_given = self.has_failed(at, GIVEN..=OWN - 1).is_none();
                return if is_given {
                    self.has_failed(at, OWN..=2 * OWN - 1).map_or(ALL, |what| what - OWN)
                } else {
                    0
                };
            }
            around = item;
            item = self.items[item as usize].parent;
        }
        0
    }

    #[cold]
    #[inline(never)]
    fn leave_unsettled(&mut self, name: Name, at: u32) {
        let settled = self.settled(at);
        if settled != ALL {
            let tables = self.instances.tables();
            tables.instance(name).settled = settled;
            tables.unsettled.push(name);
        }
    }

    pub(super) fn settle_first_values(&mut self) {
        let Some(tables) = &mut self.instances.0 else { return };
        let mut unsettled = mem::take(&mut tables.unsettled);
        unsettled.retain(|&name| self.settles_later(name));
        self.instances.tables().unsettled = unsettled;
    }

    fn settles_later(&mut self, name: Name) -> bool {
        let &mut Instance { item, settled, .. } = self.instances.tables().instance(name);
        if item == NO_ITEM || settled == ALL {
            return false;
        }
        let settled = self.settled(item).max(settled);
        self.instances.tables().instance(name).settled = settled;
        settled != ALL
    }

    fn check_instance(&mut self, cx: &mut Cx, at: u32, what: u32) {
        if self.stopped.is_some() && (cx.machine.has_stopped() || self.is_failing) {
            let mistake = if cx.machine.has_stopped() { cx.machine.take_mistake() } else { None };
            self.note(at, what, mistake);
        }
    }

    #[inline(never)]
    pub(super) fn give(&mut self, cx: &mut Cx, at: u32, changed: &Changed, outer: bool) {
        let item = &self.items[at as usize];
        let Some(name) = Name::of(&item.key) else { return };
        let scope = self.items.get(item.parent as usize).map_or(0, |parent| parent.scope as usize);
        let node = self.instances.tables().instance(name).node;
        let plan = &cx.plans.nodes[node as usize];
        if !(outer && plan.locals || cx.plans.is_touched_below(cx.document, node as usize, changed)) {
            return;
        }
        let mut given = Changed::default();
        if plan.inner & changed.bits() & ENVIRONMENT != 0 {
            given.note_environment();
        }
        for k in 0..plan.count {
            let p = cx.plans.props[(plan.first + k) as usize];
            if !(outer && p.locals || changed.touches_prop(cx.document, p)) {
                continue;
            }
            let value = cx.given(p, &self.scopes[scope]);
            self.check_instance(cx, at, GIVEN | k);
            let pool = &mut self.instances.tables().pools[name.component as usize];
            let place = &mut pool.values[name.at as usize * pool.count + k as usize];
            if !same(place, &value) {
                *place = value;
                given.note(k as usize);
            }
        }
        if !given.is_nothing() {
            self.instances.tables().note(name, &given);
        }
    }

    #[inline]
    pub(super) fn settle_instances(&mut self, cx: &mut Cx) {
        if self.instances.is_owing() {
            self.settle_due(cx);
        }
    }

    #[inline(never)]
    fn settle_due(&mut self, cx: &mut Cx) {
        let mut depth = 0;
        while depth < self.instances.tables().due.len() {
            let mut due = mem::take(&mut self.instances.tables().due[depth]);
            self.instances.tables().depth = depth + 1;
            for name in due.drain(..) {
                self.settle_instance(cx, name);
            }
            self.instances.tables().due[depth] = due;
            depth += 1;
        }
        self.instances.tables().depth = 0;
        self.instances.tables().is_owing = false;
    }

    fn settle_instance(&mut self, cx: &mut Cx, name: Name) {
        let body = cx.plans.bodies.of(name.component);
        let pool = &mut self.instances.tables().pools[name.component as usize];
        let instance = &mut pool.instances[name.at as usize];
        instance.is_due = false;
        let at = instance.item;
        if at == NO_ITEM {
            let tables = self.instances.tables();
            tables.late.remove(&name);
            tables.edited.retain(|one| one.0 != name);
            tables.free(name);
            return;
        }
        let changed = mem::take(&mut instance.changed);
        let settled = instance.settled;
        let mut changed = self.instances.tables().changed(name, changed);
        let pool = &mut self.instances.tables().pools[name.component as usize];
        let (start, end) = (name.at as usize * body.count(), (name.at as usize + 1) * body.count());
        let mut values = mem::take(&mut pool.values);
        let run = &mut values[start..end];
        for (k, own) in body.own.iter().enumerate() {
            let is_read = changed.touches_expr(own.mask, &cx.document.exprs, own.expr);
            if !is_read || !own.follows && (k as u32) < settled {
                continue;
            }
            let value = self.own_value(cx, name, at, k, run);
            let slot = body.given + k;
            if !same(&run[slot], &value) {
                run[slot] = value;
                changed.note(slot);
                self.instances.tables().instance(name).has_no_long_list = false;
            }
        }
        let is_edited = self.instances.tables().edited.iter().any(|one| one.0 == name);
        if !changed.is_nothing() || is_edited {
            let Cx { document, plans, program, .. } = *cx;
            let mut inner = Cx { document, plans, program, machine: cx.machine, slots: run, work: cx.work };
            if !self.headings.is_empty() {
                self.forget_headings_in(plans, name, &changed);
            }
            if is_edited {
                self.edit_lists_of(&mut inner, name);
            }
            self.instances.tables().walked = Some(at);
            if !changed.is_nothing() {
                self.walk.push((at, false));
            }
            self.go_through(&mut inner, &changed);
            self.instances.tables().walked = None;
        }
        self.instances.tables().pools[name.component as usize].values = values;
    }
}
