use std::collections::VecDeque;
use std::mem;
use std::rc::Rc;
use std::sync::Arc;

use crate::handlers::{Handlers, Ins, NONE, Target};
use crate::host::Host;
use crate::items::{Cx, Items, Plans, slot_bit};
use crate::limits::{ACTION_LOCALS, ACTION_STEPS, APP_EXPRESSION_STEPS, COLLECTION_ITEMS, HANDLER_DEPTH, VALUE_NODES};
use crate::machine::{Machine, Program};
use crate::time::{self, Clock, Due, Kind, MAX_KEY_BYTES, Scheduled, SourcePlans, Subscription, handle_text};
use crate::{Document, PropKey, PropValue, Record, TimerKind, Value, vm};

pub struct Logic {
    pub program: Program,
    pub handlers: Handlers,
    pub plans: Plans,
    sources: SourcePlans,
}

impl Logic {
    pub fn prepare(document: &Document) -> Logic {
        Logic {
            program: Program::prepare(&document.exprs),
            handlers: Handlers::prepare(document),
            plans: Plans::prepare(document),
            sources: SourcePlans::prepare(document),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Call { function: u32, args: Vec<Value> },
    Named { name: Rc<str>, args: Vec<Value> },
}

#[derive(Clone, Copy)]
struct Frame {
    pc: u32,
    base: u32,
    marks: u32,
    inline: bool,
}

pub struct View {
    logic: Arc<Logic>,
    document: Document,
    slots: Vec<Value>,
    dirty: Vec<bool>,
    changed: Vec<u32>,
    animation: f64,
    events: VecDeque<Event>,
    names: Box<[Rc<str>]>,
    machine: Machine,
    locals: Vec<Value>,
    frames: Vec<Frame>,
    marks: Vec<u32>,
    work: i64,
    items: Items,
    clock: Clock,
    subscriptions: Vec<Subscription>,
    fresh: Vec<u64>,
    before: Vec<u64>,
    reported: f64,
    subscribed: u64,
}

impl Drop for View {
    fn drop(&mut self) {
        for sub in &self.subscriptions {
            if sub.id != 0 {
                self.machine.host().unsubscribe(sub.id);
            }
        }
    }
}

fn same(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b) || a == b,
        _ => old == new,
    }
}

fn is_collection(v: &Value) -> bool {
    matches!(v, Value::List(_) | Value::Record(_))
}

fn admits(v: &Value) -> bool {
    vm::consumed(v) <= VALUE_NODES
}

struct State<'a> {
    slots: &'a mut [Value],
    dirty: &'a mut [bool],
    changed: &'a mut Vec<u32>,
    fresh: &'a mut [u64],
}

impl State<'_> {
    fn mark(&mut self, slot: usize) {
        time::mark(self.fresh, slot);
        if !self.dirty[slot] {
            self.dirty[slot] = true;
            self.changed.push(slot as u32);
        }
    }

    fn set(&mut self, slot: usize, value: Value) -> bool {
        if same(&self.slots[slot], &value) {
            return false;
        }
        self.slots[slot] = value;
        self.mark(slot);
        true
    }

    fn append(&mut self, slot: usize, item: Value) {
        let check = is_collection(&item);
        let Value::List(list) = &mut self.slots[slot] else {
            let list = Value::list(vec![item]);
            if !check || admits(&list) {
                self.set(slot, list);
            }
            return;
        };
        Rc::make_mut(list).push(item);
        if check && !admits(&self.slots[slot]) {
            if let Value::List(list) = &mut self.slots[slot] {
                Rc::make_mut(list).pop();
            }
            return;
        }
        self.mark(slot);
    }

    fn remove(&mut self, slot: usize, index: &Value) {
        let Value::List(list) = &mut self.slots[slot] else { return };
        let Some(i) = index.as_int().filter(|i| (0..list.len() as i64).contains(i)) else { return };
        Rc::make_mut(list).remove(i as usize);
        self.mark(slot);
    }

    fn edit(&mut self, slot: usize, index: &Value, written: &Value, edit: impl FnOnce(&Value) -> Option<Value>) {
        let Value::List(list) = &self.slots[slot] else { return };
        let Some(i) = index.as_int().filter(|i| (0..list.len() as i64).contains(i)) else { return };
        let i = i as usize;
        let Some(item) = edit(&list[i]) else { return };
        if item == list[i] {
            return;
        }
        let check = is_collection(written) && vm::consumed(&item) > vm::consumed(&list[i]);
        let Value::List(list) = &mut self.slots[slot] else { return };
        let old = mem::replace(&mut Rc::make_mut(list)[i], item);
        if check && !admits(&self.slots[slot]) {
            if let Value::List(list) = &mut self.slots[slot] {
                Rc::make_mut(list)[i] = old;
            }
            return;
        }
        self.mark(slot);
    }

    fn set_field(&mut self, slot: usize, index: &Value, field: &str, value: Value) {
        match &self.slots[slot] {
            Value::List(_) => self.edit(slot, index, &value, |item| {
                let Value::Record(record) = item else { return None };
                let mut record = record.clone();
                record.set(field, value.clone());
                Some(Value::Record(record))
            }),
            Value::Record(record) => {
                let mut record = record.clone();
                let check = is_collection(&value);
                record.set(field, value);
                let record = Value::Record(record);
                if !check || admits(&record) {
                    self.set(slot, record);
                }
            }
            _ => {}
        }
    }

    fn set_index(&mut self, slot: usize, index: &Value, value: Value) {
        match &self.slots[slot] {
            Value::List(_) => self.edit(slot, index, &value, |_| Some(value.clone())),
            Value::Record(record) => {
                let mut record: Record = record.clone();
                let check = is_collection(&value);
                record.set(&index.as_text(), value);
                let record = Value::Record(record);
                if record.as_record().is_some_and(|r| r.len() <= COLLECTION_ITEMS) && (!check || admits(&record)) {
                    self.set(slot, record);
                }
            }
            _ => {}
        }
    }
}

impl View {
    pub fn new(logic: Arc<Logic>, document: Document) -> View {
        let slots: Vec<Value> = document.state.iter().map(|s| s.initial.clone()).collect();
        let mut machine = Machine::new(&logic.program);
        machine.allow(APP_EXPRESSION_STEPS);
        let names = logic.handlers.names.iter().map(|n| Rc::from(&**n)).collect();
        let mut view = View {
            dirty: vec![false; slots.len()],
            slots,
            changed: Vec::new(),
            animation: 0.0,
            events: VecDeque::new(),
            names,
            machine,
            locals: Vec::new(),
            frames: Vec::new(),
            marks: Vec::new(),
            work: 0,
            items: Items::new(),
            clock: Clock::new(),
            subscriptions: Vec::new(),
            fresh: vec![0; time::words(document.state.len())],
            before: vec![0; time::words(document.state.len())],
            reported: f64::INFINITY,
            subscribed: 0,
            logic,
            document,
        };
        let View { logic, document, slots, machine, work, items, .. } = &mut view;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        items.build(&mut cx);
        view
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn slots(&self) -> &[Value] {
        &self.slots
    }

    pub fn slot(&self, name: &str) -> Option<usize> {
        self.document.state.iter().position(|s| &*s.name == name)
    }

    pub fn set(&mut self, slot: usize, value: Value) -> bool {
        let View { slots, dirty, changed, fresh, .. } = self;
        State { slots, dirty, changed, fresh }.set(slot, value)
    }

    pub fn send(&mut self, name: &str, args: &[Value]) -> bool {
        let Some(h) = self.logic.handlers.handler(name) else { return false };
        let entry = self.logic.handlers.entries[h as usize];
        let count = entry.parameters as usize;
        self.locals.clear();
        self.locals.extend(args.iter().take(count).cloned());
        self.locals.resize(count, Value::Null);
        self.run(entry.action);
        true
    }

    fn run(&mut self, action: u32) {
        if let Some(&start) = self.logic.handlers.actions.get(action as usize) {
            self.run_at(start);
        }
    }

    pub fn perform(&mut self, action: u32, scope: &[Value], args: &[Value]) {
        self.locals.clear();
        self.locals.extend_from_slice(scope);
        self.locals.extend_from_slice(args);
        self.run(action);
    }

    pub fn next_event(&mut self) -> Option<Event> {
        self.events.pop_front()
    }

    pub fn set_host(&mut self, host: Box<dyn Host>) {
        self.machine.set_host(host);
    }

    pub fn deliver(&mut self, subscription: u64, value: Value) -> bool {
        let Some(source) = self.subscriptions.iter().position(|s| s.id == subscription && subscription != 0) else {
            return false;
        };
        self.deliver_to(self.document.sources[source].slot as usize, value);
        true
    }

    pub fn needs_update(&self) -> bool {
        !self.changed.is_empty() || self.clock.next() < self.reported
    }

    pub fn next(&self) -> f64 {
        self.clock.next()
    }

    pub fn update(&mut self, now: f64) {
        let now = match (self.clock.started, now.is_finite()) {
            (true, true) => now.max(self.clock.now),
            (true, false) => self.clock.now,
            (false, finite) => {
                self.clock.start(if finite { now } else { 0.0 });
                self.start_sources();
                self.clock.now
            }
        };
        self.refresh();
        while let Some((due, periods)) = self.clock.due(now) {
            match due {
                Due::Timer(handle) => {
                    self.fire_timer(handle);
                    self.refresh();
                }
                Due::Source(source) => self.fire_source(source, periods),
            }
        }
        self.clock.now = now;
        self.refresh();
        self.reported = self.clock.next();
        let mut mask = 0;
        for &s in &self.changed {
            self.dirty[s as usize] = false;
            mask |= slot_bit(s as usize);
        }
        self.changed.clear();
        let View { logic, document, slots, machine, work, items, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        items.update(&mut cx, mask);
    }

    pub fn items(&self) -> &Items {
        &self.items
    }

    pub fn build_items(&mut self) -> Items {
        let mut fresh = Items::new();
        let View { logic, document, slots, machine, work, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        fresh.build(&mut cx);
        fresh
    }

    pub fn tap(&mut self, id: &str) -> bool {
        let mut stack = vec![self.items.root()];
        while let Some(item) = stack.pop() {
            let found = self.items.value_of(&self.document, item, PropKey::Id).is_some_and(|v| v.as_str() == Some(id));
            if found {
                let node = &self.document.nodes[self.items.node(item) as usize];
                let Some(PropValue::Action(action)) = node.prop(PropKey::OnTap) else { return false };
                let scope = self.items.scope(item).to_vec();
                self.perform(*action as u32, &scope, &[]);
                return true;
            }
            stack.extend(self.items.children(item).iter().rev());
        }
        false
    }

    pub fn take_animation(&mut self) -> f64 {
        mem::take(&mut self.animation)
    }

    fn deliver_to(&mut self, slot: usize, value: Value) {
        if self.set(slot, value) && self.logic.sources.change {
            let name = Value::String(self.document.state[slot].name.clone());
            self.send("change", &[name]);
        }
    }

    fn start_sources(&mut self) {
        self.subscriptions.clear();
        self.subscriptions.resize_with(self.document.sources.len(), Subscription::default);
        for source in 0..self.document.sources.len() {
            let args = self.arguments(source);
            self.subscribe(source, args, None);
        }
    }

    fn arguments(&mut self, source: usize) -> Vec<Value> {
        let View { logic, document, slots, machine, work, .. } = self;
        document.sources[source]
            .args
            .iter()
            .map(|&a| machine.eval(&logic.program, &document.exprs, a as usize, slots, &[], work))
            .collect()
    }

    fn subscribe(&mut self, source: usize, args: Vec<Value>, previous: Option<Vec<Value>>) {
        let slot = self.document.sources[source].slot as usize;
        let kind = self.logic.sources.sources[source].kind;
        let start = self.clock.subscribe(kind, &args, previous.as_deref(), &self.slots[slot]);
        let sub = &mut self.subscriptions[source];
        sub.args = args;
        sub.running = start.running;
        if let Some(value) = start.emitted {
            self.deliver_to(slot, value);
        }
        if kind == Kind::App {
            self.subscribed += 1;
            let id = self.subscribed;
            self.subscriptions[source].id = id;
            let function = self.document.sources[source].function as u32;
            let args = self.subscriptions[source].args.clone();
            if let Some(value) = self.machine.host().subscribe(id, function, &args) {
                self.deliver_to(slot, value);
            }
        }
        if let Some((after, interval)) = start.every {
            self.clock.add_source(source as u32, after, interval);
        }
    }

    fn refresh(&mut self) {
        if !self.clock.started {
            return;
        }
        let logic = self.logic.clone();
        let plans = &logic.sources;
        self.before.fill(0);
        let mut pass = 0;
        while pass < 8 && self.fresh != self.before && time::meets(&self.fresh, &plans.deps) {
            self.before.copy_from_slice(&self.fresh);
            for source in 0..plans.sources.len() {
                if !time::meets(&plans.sources[source].deps, &self.before) {
                    continue;
                }
                let args = self.arguments(source);
                if args == self.subscriptions[source].args {
                    continue;
                }
                self.unsubscribe(source);
                let previous = mem::take(&mut self.subscriptions[source].args);
                self.subscribe(source, args, Some(previous));
            }
            pass += 1;
        }
        self.fresh.fill(0);
    }

    fn unsubscribe(&mut self, source: usize) {
        self.clock.unsubscribe(source as u32);
        let id = mem::take(&mut self.subscriptions[source].id);
        if id != 0 {
            self.machine.host().unsubscribe(id);
        }
    }

    fn fire_source(&mut self, source: u32, periods: u32) {
        let mut running = mem::take(&mut self.subscriptions[source as usize].running);
        let value = self.clock.fire(source, &mut running, periods);
        self.subscriptions[source as usize].running = running;
        if let Some(value) = value {
            self.deliver_to(self.document.sources[source as usize].slot as usize, value);
        }
    }

    fn fire_timer(&mut self, handle: u64) {
        let Some(timer) = self.clock.timer(handle) else { return };
        let (kind, body, target) = (timer.kind, timer.body, timer.target);
        let locals = match kind {
            TimerKind::Throttle => {
                self.clock.cancel(handle);
                return;
            }
            TimerKind::Every => timer.locals.clone(),
            TimerKind::After | TimerKind::Debounce => self.clock.cancel(handle).map(|t| t.locals).unwrap_or_default(),
        };
        self.locals = locals;
        match target {
            Target::Bind => self.locals.push(handle_text(handle)),
            Target::Local(l) => {
                if let Some(local) = self.locals.get_mut(l as usize) {
                    *local = handle_text(handle);
                }
            }
            Target::Discard | Target::State(_) => {}
        }
        self.run_at(body);
    }

    fn run_at(&mut self, start: u32) {
        let View {
            logic,
            document,
            slots,
            dirty,
            changed,
            animation,
            events,
            names,
            machine,
            locals,
            frames,
            marks,
            work,
            clock,
            fresh,
            ..
        } = self;
        let handlers = &logic.handlers;
        let (program, exprs) = (&logic.program, &document.exprs[..]);
        let mut state = State { slots, dirty, changed, fresh };
        let (mut pc, mut base, mut mark, mut depth) = (start, 0usize, 0usize, 0usize);
        let mut steps = 0i64;
        frames.clear();
        marks.clear();
        macro_rules! eval {
            ($e:expr) => {
                machine.eval(program, exprs, $e as usize, state.slots, &locals[base..], work)
            };
        }
        macro_rules! step {
            () => {
                steps += 1;
                if steps > ACTION_STEPS {
                    break;
                }
            };
        }
        loop {
            let ins = handlers.code[pc as usize];
            pc += 1;
            match ins {
                Ins::Set { slot, expr } => {
                    step!();
                    let v = eval!(expr);
                    state.set(slot as usize, v);
                }
                Ins::Append { slot, expr } => {
                    step!();
                    if state.slots[slot as usize].as_list().is_some_and(|l| l.len() >= COLLECTION_ITEMS) {
                        continue;
                    }
                    let v = eval!(expr);
                    state.append(slot as usize, v);
                }
                Ins::Remove { slot, index } => {
                    step!();
                    let i = eval!(index);
                    state.remove(slot as usize, &i);
                }
                Ins::Toggle { slot } => {
                    step!();
                    let v = Value::Bool(!state.slots[slot as usize].is_truthy());
                    state.set(slot as usize, v);
                }
                Ins::SetField { slot, index, field, expr } => {
                    step!();
                    let v = eval!(expr);
                    let i = eval!(index);
                    state.set_field(slot as usize, &i, &handlers.names[field as usize], v);
                }
                Ins::SetIndex { slot, index, expr } => {
                    step!();
                    let v = eval!(expr);
                    let i = eval!(index);
                    state.set_index(slot as usize, &i, v);
                }
                Ins::SetLocal { local, expr } => {
                    step!();
                    let v = eval!(expr);
                    let at = local as usize;
                    if at < ACTION_LOCALS {
                        if base + at < locals.len() {
                            locals[base + at] = v;
                        } else {
                            locals.resize(base + at, Value::Null);
                            locals.push(v);
                        }
                    }
                }
                Ins::Bind { expr } => {
                    step!();
                    if locals.len() - base >= ACTION_LOCALS {
                        break;
                    }
                    let v = eval!(expr);
                    locals.push(v);
                }
                Ins::If { cond, otherwise } => {
                    step!();
                    if !eval!(cond).is_truthy() {
                        pc = otherwise;
                    }
                }
                Ins::Animate { duration } => {
                    step!();
                    *animation = animation.max(f64::from(duration) / 1000.0);
                }
                Ins::Open => marks.push(locals.len() as u32),
                Ins::Close => {
                    if let Some(m) = marks.pop() {
                        locals.truncate(m as usize);
                    }
                }
                Ins::Goto { to } => pc = to,
                Ins::Emit { name, handler, args, count } => {
                    step!();
                    let mut values = Vec::with_capacity(count as usize);
                    for &a in &handlers.args[args as usize..(args + count) as usize] {
                        values.push(eval!(a));
                    }
                    if handler == NONE {
                        events.push_back(Event::Named { name: names[name as usize].clone(), args: values });
                    } else if depth < HANDLER_DEPTH {
                        let entry = handlers.entries[handler as usize];
                        let Some(&to) = handlers.actions.get(entry.action as usize) else { continue };
                        frames.push(Frame { pc, base: base as u32, marks: mark as u32, inline: false });
                        depth += 1;
                        base = locals.len();
                        mark = marks.len();
                        let count = entry.parameters as usize;
                        values.truncate(count);
                        values.resize(count, Value::Null);
                        locals.extend(values);
                        pc = to;
                    }
                }
                Ins::Host { function, args, count } => {
                    step!();
                    let mut values = Vec::with_capacity(count as usize);
                    for &a in &handlers.args[args as usize..(args + count) as usize] {
                        values.push(eval!(a));
                    }
                    events.push_back(Event::Call { function, args: values });
                }
                Ins::Jump { action } => {
                    step!();
                    step!();
                    let Some(&to) = handlers.actions.get(action as usize) else { break };
                    marks.truncate(mark);
                    pc = to;
                }
                Ins::Timer { kind, key, delay, target, end } => {
                    step!();
                    let seconds = eval!(delay).as_double();
                    let name = if key == NONE { None } else { eval!(key).as_str().map(Rc::<str>::from) };
                    let named = key == NONE || name.as_ref().is_some_and(|n| n.len() <= MAX_KEY_BYTES);
                    let scheduled = match seconds {
                        Some(seconds) if named => clock.schedule(kind, name, seconds),
                        _ => Scheduled::Rejected,
                    };
                    let handle = match scheduled {
                        Scheduled::Handle(h) => {
                            if let Some(timer) = clock.timer(h) {
                                timer.body = pc;
                                timer.target = target;
                                timer.locals.extend_from_slice(&locals[base..]);
                            }
                            handle_text(h)
                        }
                        Scheduled::Rejected => Value::Null,
                        Scheduled::Suppressed => {
                            if target == Target::Bind {
                                locals.push(Value::Null);
                            }
                            pc = end;
                            continue;
                        }
                    };
                    match target {
                        Target::State(s) => {
                            state.set(s as usize, handle.clone());
                        }
                        Target::Bind => locals.push(handle.clone()),
                        Target::Local(l) => {
                            if let Some(local) = locals.get_mut(base + l as usize) {
                                *local = handle.clone();
                            }
                        }
                        Target::Discard => {}
                    }
                    if kind == TimerKind::Throttle && !handle.is_null() {
                        frames.push(Frame { pc: end, base: base as u32, marks: mark as u32, inline: true });
                        mark = marks.len();
                    } else {
                        pc = end;
                    }
                }
                Ins::CancelTimer { expr } => {
                    step!();
                    let handle = eval!(expr);
                    clock.cancel_value(&handle);
                }
                Ins::Await | Ins::End => {
                    let Some(frame) = frames.pop() else { break };
                    if frame.inline {
                        marks.truncate(mark);
                        pc = frame.pc;
                        mark = frame.marks as usize;
                        continue;
                    }
                    depth -= 1;
                    locals.truncate(base);
                    marks.truncate(mark);
                    pc = frame.pc;
                    base = frame.base as usize;
                    mark = frame.marks as usize;
                }
            }
        }
        locals.clear();
        frames.clear();
        marks.clear();
    }
}
