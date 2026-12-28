use std::collections::VecDeque;
use std::mem;
use std::rc::Rc;

use super::focus::Wanted;
use super::rows::{row_request, scroll_request};
use super::state::State;
use super::{Event, Frame, View};
use crate::awaits::{
    Awaits, Call, DEFAULT_TIMEOUT, Key, MAX_CALLS, MAX_SLEEP_MS, MAX_TIMEOUT, Place as Here, Waiting, set_local,
};
use crate::curve::Curve;
use crate::faults::{Failure, Stops};
use crate::handlers::{Group, Ins, NONE, Target};
use crate::items::{NO_ITEM, Name};
use crate::limits::{ACTION_LOCALS, ACTION_STEPS, COLLECTION_ITEMS, HANDLER_DEPTH};
use crate::numbers::Numbers;
use crate::pointer::Heard;
use crate::time::{Clock, Due, MAX_KEY_BYTES, Scheduled, handle_text};
use crate::{Overlap, PropKey, PropValue, TimerKind, Value, vm};

impl View {
    pub fn send(&mut self, name: &str, args: &[Value]) -> bool {
        !name.starts_with('.') && self.run_handler(name, args)
    }

    pub(super) fn tell(&mut self, dotted: &'static str, args: &[Value]) -> bool {
        self.run_handler(self.document.engine_name(dotted), args)
    }

    fn run_handler(&mut self, name: &str, args: &[Value]) -> bool {
        let Some(h) = self.logic.handlers.handler(name) else { return false };
        let entry = self.logic.handlers.entries[h as usize];
        let count = entry.parameters as usize;
        if !self.has_begun() {
            self.keep_event(name, &args[..args.len().min(count)]);
            return true;
        }
        self.locals.clear();
        self.locals.extend(args.iter().take(count).cloned());
        self.locals.resize(count, Value::Null);
        self.run(entry.action, NO_ITEM, None);
        true
    }

    #[inline]
    fn run(&mut self, action: u32, item: u32, inside: Option<Name>) {
        let Some(&start) = self.logic.handlers.actions.get(action as usize) else { return };
        let key = match self.logic.handlers.overlap[action as usize] {
            Overlap::Together => None,
            Overlap::Exclusive => {
                let key = self.start_alone(action, item);
                if key.is_none() {
                    return;
                }
                key
            }
            Overlap::Latest => Some(self.start_latest(action, item)),
        };
        self.run_at(start, key, inside);
    }

    #[inline(never)]
    fn start_alone(&mut self, action: u32, item: u32) -> Option<Key> {
        let here = self.here(action, item);
        let is_running = self.awaits.running_at(&here, |item, id| self.items.is_built(item, id)).is_some();
        (!is_running).then(|| self.awaits.start(self.items.numbers(), here))
    }

    #[inline(never)]
    fn start_latest(&mut self, action: u32, item: u32) -> Key {
        let here = self.here(action, item);
        let View { awaits, clock, events, cancelled, items, .. } = self;
        start_latest(items.numbers(), awaits, clock, events, cancelled, here, |item, id| items.is_built(item, id))
    }

    pub(super) fn here(&self, action: u32, item: u32) -> Here {
        if !self.items.has(item) {
            return Here { item, ..Here::of_handler(action) };
        }
        let mut rows = Vec::new();
        let mut at = item;
        while self.items.has(at) {
            if self.items.is_row(at) {
                rows.push(self.items.key(at).clone());
            }
            at = self.items.parent(at);
        }
        Here { action, item, id: self.items.id(item), node: self.items.node(item), rows }
    }

    pub fn perform(&mut self, action: u32, item: u32, scope: &[Value], args: &[Value]) {
        let inside = self.items.instance_around(item);
        self.perform_in(action, item, scope, args, inside);
    }

    pub(super) fn perform_last(&mut self, run: Heard, args: &[Value]) {
        self.perform_in(run.action, run.item, &run.scope, args, run.inside);
        if let Some(name) = run.inside {
            self.items.release_instance(name);
        }
    }

    fn perform_in(&mut self, action: u32, item: u32, scope: &[Value], args: &[Value], inside: Option<Name>) {
        if inside.is_none() && self.logic.plans.is_in_a_component(action) {
            return;
        }
        self.locals.clear();
        self.locals.extend_from_slice(scope);
        self.locals.extend_from_slice(args);
        self.run(action, item, inside);
    }

    pub fn waits_for(&self, call: u64) -> bool {
        self.awaits.calls.iter().any(|c| c.id == call && !c.sleep)
    }

    pub fn answer(&mut self, call: u64, result: Result<Value, Value>) -> bool {
        if self.awaits.calls.iter().any(|c| c.id == call && c.sleep) {
            return false;
        }
        self.reply(call, result)
    }

    pub(super) fn reply(&mut self, call: u64, result: Result<Value, Value>) -> bool {
        let Some(c) = self.awaits.take_call(call) else { return false };
        let Some(w) = self.awaits.waiting.iter_mut().find(|w| w.id == c.waiting) else { return false };
        let done = match (result, w.group) {
            (Err(e), _) => {
                w.function = c.function;
                Some(Err(e))
            }
            (Ok(v), Group::One | Group::Race) => Some(Ok(v)),
            (Ok(v), Group::All) => {
                w.results[c.branch] = v;
                w.remaining -= 1;
                (w.remaining == 0).then(|| Ok(Value::list(mem::take(&mut w.results))))
            }
        };
        if let Some(result) = done {
            self.settle(c.waiting, result);
        }
        true
    }

    pub(super) fn settle(&mut self, waiting: u64, result: Result<Value, Value>) {
        cancel_calls(&mut self.awaits, &mut self.clock, &mut self.events, waiting, &mut self.cancelled);
        let Some(mut w) = self.awaits.take_waiting(waiting) else { return };
        let (action, local, value) = match result {
            Ok(v) => (w.resume, w.result, v),
            Err(e) if w.on_error != NONE => (w.on_error, w.catch, e),
            Err(error) => {
                self.events.push_back(Event::Failed { function: w.function, error });
                self.awaits.release(w.key);
                return;
            }
        };
        let Some(&start) = self.logic.handlers.actions.get(action as usize) else {
            self.awaits.release(w.key);
            return;
        };
        set_local(&mut w.locals, local, value);
        self.locals = w.locals;
        self.run_at(start, w.key, None);
    }

    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    pub fn next_event(&mut self) -> Option<Event> {
        if self.events.is_empty() {
            self.report_states();
        }
        self.events.pop_front()
    }

    pub fn tap(&mut self, id: &str) -> bool {
        let mut stack = vec![self.items.root()];
        while let Some(item) = stack.pop() {
            let found = self.items.value_of(&self.document, item, PropKey::Id).is_some_and(|v| v.as_str() == Some(id));
            if found {
                let node = &self.document.nodes[self.items.node(item) as usize];
                let Some(PropValue::Action(action)) = node.prop(PropKey::OnTap) else { return false };
                let scope = self.items.scope(item).to_vec();
                self.perform(*action as u32, item, &scope, &[]);
                return true;
            }
            stack.extend(self.items.children(item).iter().rev());
        }
        false
    }

    #[inline]
    pub(super) fn run_at(&mut self, start: u32, key: Option<Key>, inside: Option<Name>) {
        match inside {
            None => self.run_code::<false>(start, key, None),
            Some(_) => self.run_code::<true>(start, key, inside),
        }
    }

    fn run_code<const IS_INSIDE: bool>(&mut self, start: u32, mut key: Option<Key>, inside: Option<Name>) {
        let mut own = inside.filter(|_| IS_INSIDE).map(|name| self.enter(name));
        let View {
            logic,
            document,
            slots,
            dirty,
            changed,
            animation,
            curve: given,
            events,
            names,
            machine,
            locals,
            frames,
            marks,
            work,
            items,
            clock,
            fresh,
            awaits,
            cancelled,
            drawing,
            requests,
            passed,
            focus,
            watch,
            ..
        } = self;
        let handlers = &logic.handlers;
        let numbers = items.numbers();
        let (program, exprs) = (&logic.program, &document.exprs[..]);
        let (mut state, mut outside) = match &mut own {
            Some(own) if IS_INSIDE => (own.state(), Some((watch, slots))),
            _ => (State { slots, dirty, changed, fresh, watch }, None),
        };
        let (mut pc, mut base, mut mark, mut depth) = (start, 0usize, 0usize, 0usize);
        let mut steps = 0i64;
        let mut looped = NONE;
        frames.clear();
        marks.clear();
        macro_rules! step {
            () => {
                steps += 1;
                if steps > ACTION_STEPS {
                    break;
                }
            };
        }
        macro_rules! report {
            () => {
                match &mut outside {
                    Some((Some(watch), slots)) if IS_INSIDE => watch.report(document, slots, events),
                    Some((None, _)) if IS_INSIDE => {}
                    _ => state.report(document, events),
                }
            };
        }
        macro_rules! jump {
            ($action:expr) => {
                step!();
                step!();
                let Some(&to) = handlers.actions.get($action as usize) else { break };
                marks.truncate(mark);
                pc = to;
            };
        }
        macro_rules! check {
            ($place:expr, $slot:expr, $index:expr) => {
                if $place != NONE
                    && let Some(items) = vm::outside(&state.slots[$slot as usize], $index)
                    && machine.fail($place, Failure::Outside { index: $index, items })
                {
                    break;
                }
            };
        }
        macro_rules! leave {
            () => {
                awaits.release(key.take());
                let Some(frame) = frames.pop() else { break };
                key = frame.key;
                depth -= 1;
                locals.truncate(base);
                marks.truncate(mark);
                pc = frame.pc;
                base = frame.base as usize;
                mark = frame.marks as usize;
            };
        }
        'run: loop {
            macro_rules! eval {
                ($e:expr) => {{
                    let value = machine.eval(program, exprs, $e as usize, state.slots, &locals[base..], work);
                    if machine.has_stopped() {
                        break 'run;
                    }
                    value
                }};
            }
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
                Ins::SetField { slot, index, field, expr, place } => {
                    step!();
                    let v = eval!(expr);
                    let i = eval!(index);
                    check!(place, slot, &i);
                    state.set_field(slot as usize, &i, &handlers.names[field as usize], v);
                }
                Ins::SetIndex { slot, index, expr, place } => {
                    step!();
                    let v = eval!(expr);
                    let i = eval!(index);
                    check!(place, slot, &i);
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
                Ins::Animate { duration, curve } => {
                    step!();
                    let mut seconds = f64::from(duration) / 1000.0;
                    let mut moves = None;
                    if curve != NONE {
                        let value = eval!(curve);
                        let is_time = matches!(value, Value::Int(_) | Value::Double(_));
                        let curve = Curve::parse(&value);
                        seconds = curve.map_or(0.0, |c| c.delay + c.duration);
                        moves = curve.filter(|_| !is_time);
                    }
                    if seconds > 0.0 && seconds >= *animation {
                        *animation = seconds;
                        *given = moves.map(Box::new);
                    }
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
                    if handler == NONE || IS_INSIDE {
                        report!();
                        events.push_back(Event::Named { name: names[name as usize].clone(), args: values });
                    } else if depth < HANDLER_DEPTH {
                        let entry = handlers.entries[handler as usize];
                        let Some(&to) = handlers.actions.get(entry.action as usize) else { continue };
                        let own = match handlers.overlap[entry.action as usize] {
                            Overlap::Together => None,
                            Overlap::Exclusive => {
                                let here = Here::of_handler(entry.action);
                                if awaits.running_at(&here, |_, _| true).is_some() {
                                    continue;
                                }
                                Some(awaits.start(numbers, here))
                            }
                            Overlap::Latest => {
                                let here = Here::of_handler(entry.action);
                                Some(start_latest(numbers, awaits, clock, events, cancelled, here, |_, _| true))
                            }
                        };
                        frames.push(Frame {
                            pc,
                            base: base as u32,
                            marks: mark as u32,
                            inline: false,
                            key: key.take(),
                        });
                        key = own;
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
                    if function == handlers.cancel_awaits {
                        while let Some(w) = awaits.waiting.first() {
                            let id = w.id;
                            cancel_calls(awaits, clock, events, id, cancelled);
                            let w = awaits.take_waiting(id);
                            awaits.release(w.and_then(|w| w.key));
                        }
                    } else if function == handlers.pass {
                        *passed = true;
                    } else if function == handlers.focus {
                        if let Some(name) = values.first().map(Value::text) {
                            focus.wanted = Some(Wanted::Item(name.into(), values[1..].to_vec()));
                        }
                    } else if function == handlers.return_focus {
                        focus.wanted = Some(Wanted::Back);
                    } else if drawing.is_some() && logic.scroll.contains(&function) {
                        requests.extend(if function == logic.scroll[2] {
                            row_request(&values)
                        } else {
                            scroll_request(function == logic.scroll[0], &values)
                        });
                    } else {
                        report!();
                        events.push_back(Event::Call { function, args: values });
                    }
                }
                Ins::Jump { action } => {
                    jump!(action);
                }
                Ins::Loop { action, place } => {
                    jump!(action);
                    looped = place;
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
                        frames.push(Frame { pc: end, base: base as u32, marks: mark as u32, inline: true, key: None });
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
                Ins::Await { at } => {
                    step!();
                    if key.is_some_and(|k| !awaits.is_running(k)) {
                        leave!();
                        continue;
                    }
                    let plan = handlers.awaits[at as usize];
                    let branches = &handlers.branches[plan.branches as usize..(plan.branches + plan.count) as usize];
                    let mut arguments = Vec::with_capacity(branches.len());
                    for b in branches {
                        let mut values = Vec::with_capacity(b.count as usize);
                        for &a in &handlers.args[b.args as usize..(b.args + b.count) as usize] {
                            values.push(eval!(a));
                        }
                        arguments.push(values);
                    }
                    let asks_app = branches.iter().any(|b| b.function != handlers.sleep);
                    let fallback = Some(if asks_app && !plan.waits { DEFAULT_TIMEOUT } else { f64::INFINITY });
                    let seconds = if plan.timeout == NONE {
                        fallback
                    } else {
                        let t = eval!(plan.timeout);
                        if t.is_null() {
                            fallback
                        } else {
                            t.as_double().filter(|d| d.is_finite() && *d > 0.0).map(|d| d.min(MAX_TIMEOUT))
                        }
                    };
                    let failure = match seconds {
                        None => Some("timeout"),
                        Some(_) if branches.is_empty() || awaits.calls.len() + branches.len() > MAX_CALLS => {
                            Some("limit")
                        }
                        Some(_) => None,
                    };
                    if let Some(message) = failure {
                        if plan.on_error == NONE {
                            let function = branches.first().map_or(NONE, |b| b.function);
                            events.push_back(Event::Failed { function, error: Value::string(message) });
                            leave!();
                            continue;
                        }
                        let mut own = locals.split_off(base);
                        set_local(&mut own, plan.catch, Value::string(message));
                        locals.append(&mut own);
                        step!();
                        let Some(&to) = handlers.actions.get(plan.on_error as usize) else { break };
                        marks.truncate(mark);
                        pc = to;
                        continue;
                    }
                    let count = branches.len();
                    let id = awaits.wait(
                        numbers,
                        Waiting {
                            id: 0,
                            locals: locals[base..].to_vec(),
                            result: plan.result,
                            resume: plan.resume,
                            catch: plan.catch,
                            on_error: plan.on_error,
                            key: key.take(),
                            group: plan.group,
                            results: if plan.group == Group::All { vec![Value::Null; count] } else { Vec::new() },
                            remaining: count,
                            function: branches.first().map_or(NONE, |b| b.function),
                        },
                    );
                    report!();
                    for (branch, (b, args)) in branches.iter().zip(arguments).enumerate() {
                        let sleep = b.function == handlers.sleep;
                        let call = awaits.call(numbers, id, branch, b.function, sleep);
                        if sleep {
                            let ms = args.first().and_then(Value::as_double).filter(|d| d.is_finite()).unwrap_or(0.0);
                            clock.add_once(ms.clamp(0.0, MAX_SLEEP_MS) / 1000.0, Due::Sleep(call));
                        } else {
                            events.push_back(Event::Await { call, function: b.function, args });
                        }
                    }
                    if let Some(seconds) = seconds.filter(|s| s.is_finite()) {
                        clock.add_once(seconds, Due::Timeout(id));
                    }
                    leave!();
                }
                Ins::End => {
                    if let Some(frame) = frames.pop_if(|f| f.inline) {
                        marks.truncate(mark);
                        pc = frame.pc;
                        mark = frame.marks as usize;
                        continue;
                    }
                    leave!();
                }
            }
        }
        if steps > ACTION_STEPS && looped != NONE {
            machine.fail(looped, Failure::OutOfSteps { limit: ACTION_STEPS });
        }
        if machine.has_stopped()
            && let Some(mistake) = machine.take_mistake()
        {
            machine.host().tell(&mistake, Stops::Action);
        }
        awaits.release(key);
        for frame in frames.iter() {
            awaits.release(frame.key);
        }
        locals.clear();
        frames.clear();
        marks.clear();
        if let Some(own) = own {
            self.leave(own);
        }
    }
}

#[inline(never)]
fn start_latest(
    numbers: &Numbers,
    awaits: &mut Awaits,
    clock: &mut Clock,
    events: &mut VecDeque<Event>,
    out: &mut Vec<Call>,
    here: Here,
    is_built: impl Fn(u32, u64) -> bool,
) -> Key {
    let earlier = awaits.running_at(&here, is_built);
    awaits.release(earlier);
    if let Some(id) = awaits.waiting.iter().find(|w| earlier.is_some() && w.key == earlier).map(|w| w.id) {
        cancel_calls(awaits, clock, events, id, out);
        awaits.take_waiting(id);
    }
    awaits.start(numbers, here)
}

pub(super) fn cancel_calls(
    awaits: &mut Awaits,
    clock: &mut Clock,
    events: &mut VecDeque<Event>,
    waiting: u64,
    out: &mut Vec<Call>,
) {
    awaits.calls_of(waiting, out);
    for c in out.iter() {
        if c.sleep {
            clock.drop_entry(Due::Sleep(c.id));
        } else {
            events.push_back(Event::Cancel { call: c.id, function: c.function });
        }
    }
    clock.drop_entry(Due::Timeout(waiting));
}
