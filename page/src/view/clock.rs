use std::mem;

use super::View;
use crate::faults::Mistake;
use crate::handlers::Target;
use crate::items::{NO_ITEM, REFUSED_SOURCES, SOURCES};
use crate::library;
use crate::time::{self, Due, Kind, Running, Subscription, handle_text};
use crate::{TimerKind, Value, vm};

impl View {
    pub fn hears(&self, subscription: u64) -> bool {
        subscription != 0 && self.subscriptions.iter().any(|s| s.id == subscription)
    }

    pub fn deliver(&mut self, subscription: u64, value: Value) -> bool {
        let Some(source) = self.subscriptions.iter().position(|s| s.id == subscription && subscription != 0) else {
            return false;
        };
        self.forgive(REFUSED_SOURCES | source as u32);
        self.deliver_to(source, value);
        true
    }

    pub fn next(&self) -> f64 {
        if self.owes_update() {
            return self.clock.now;
        }
        let drawn = self.drawing.as_ref().map_or(f64::INFINITY, |d| d.0.next_due());
        let next = self.clock.next().min(self.pointing.next()).min(drawn).min(self.midnight);
        let next = next.min(self.animations.next_release());
        if self.animations.fades() { next.min(self.animations.next_faded()) } else { next }
    }

    pub fn advance(&mut self, now: f64) {
        if self.clock.started && now.is_finite() {
            self.run_to(now);
        }
    }

    pub fn time_of_day(&mut self, now: f64, utc: f64) {
        if !now.is_finite() || !utc.is_finite() {
            return;
        }
        let offset = utc - now;
        let moved = (offset - self.clock.utc).abs() > 1.0;
        self.clock.utc = offset;
        if moved && self.midnight.is_finite() {
            self.new_day();
        }
        if moved {
            for (source, sub) in self.subscriptions.iter().enumerate() {
                if matches!(sub.running, Running::Now) {
                    self.clock.realign(source as u32);
                }
            }
        }
    }

    pub(super) fn start_clock(&mut self, now: f64) {
        if !self.clock.started {
            self.clock.start(if now.is_finite() { now } else { 0.0 });
            self.start_sources();
            self.write_time(self.clock.now);
        }
    }

    pub fn has_started(&self) -> bool {
        self.clock.started
    }

    pub(super) fn run_to(&mut self, now: f64) {
        self.start_clock(now);
        let now = if now.is_finite() { now.max(self.clock.now) } else { self.clock.now };
        self.write_time(now);
        self.refresh();
        while let Some((due, periods)) = self.clock.due(now) {
            match due {
                Due::Timer(handle) => {
                    self.fire_timer(handle);
                    self.refresh();
                }
                Due::Source(source) | Due::Now(source) => self.fire_source(source, periods),
                Due::Sleep(call) => {
                    let is_silent = self.document.extra.as_ref().is_some_and(|e| e.sleeps_give_nothing);
                    self.reply(call, Ok(if is_silent { Value::Null } else { Value::Bool(true) }));
                    self.refresh();
                }
                Due::Timeout(waiting) => {
                    self.settle(waiting, Err(Value::string("timeout")));
                    self.refresh();
                }
            }
        }
        self.clock.now = now;
        if now >= self.midnight {
            self.new_day();
        }
        self.pointer_due(now);
        self.refresh();
    }

    fn new_day(&mut self) {
        self.midnight = f64::INFINITY;
        self.machine.host().new_day();
        self.replace_words();
    }

    pub(super) fn date(&mut self) {
        if self.midnight.is_finite() || !self.clock.started || !self.machine.host().dated() {
            return;
        }
        let offset = library::offset(self.machine.host(), Value::Null) as f64;
        let local = self.clock.time_of_day() + offset;
        let midnight = ((local / 86_400.0).floor() + 1.0) * 86_400.0 - offset - self.clock.utc;
        self.midnight = midnight.max(self.clock.now);
    }

    pub(super) fn deliver_to(&mut self, source: usize, value: Value) {
        let slot = self.document.sources[source].slot as usize;
        let changes = self.document.extra.as_ref().map_or(&[][..], |e| &e.changes);
        let count = changes.len();
        let is_taken = changes.iter().any(|c| c.source as usize == source && c.takes_values);
        let hears = self.logic.sources.change || changes.iter().any(|c| c.source as usize == source);
        let old = hears.then(|| self.slots[slot].clone());
        if !self.set(slot, value) {
            return;
        }
        let Some(old) = old.filter(|old| !vm::equal_in_other_kinds(old, &self.slots[slot])) else { return };
        let values = is_taken.then(|| [old, self.slots[slot].clone()]);
        for i in 0..count {
            let Some(change) = self.document.extra.as_ref().map(|e| e.changes[i]) else { break };
            if change.source as usize == source {
                let values = values.as_ref().filter(|_| change.takes_values).map_or(&[][..], |v| v);
                self.perform(change.action as u32, NO_ITEM, &[], values);
            }
        }
        if self.logic.sources.change {
            let name = Value::String(self.document.state[slot].name.clone());
            self.tell(".change", &[name]);
        }
    }

    pub(super) fn start_sources(&mut self) {
        self.subscriptions = self.document.sources.iter().map(|_| Subscription::default()).collect();
        for source in 0..self.document.sources.len() {
            if let Some(args) = self.arguments(source) {
                self.subscribe(source, args, None);
            }
        }
    }

    fn arguments(&mut self, source: usize) -> Option<Vec<Value>> {
        let View { logic, document, slots, machine, work, .. } = self;
        let mut args = Vec::with_capacity(document.sources[source].args.len());
        for &arg in &document.sources[source].args {
            args.push(machine.eval(&logic.program, &document.exprs, arg as usize, slots, &[], work));
            if machine.has_stopped() {
                let mistake = machine.take_mistake();
                self.note_page(SOURCES | source as u32, mistake);
                self.forgive(REFUSED_SOURCES | source as u32);
                return None;
            }
        }
        self.forgive(SOURCES | source as u32);
        Some(args)
    }

    pub(super) fn forgive(&mut self, what: u32) {
        if self.items.is_failing() {
            self.note_page(what, None);
        }
    }

    #[cold]
    pub(super) fn note_page(&mut self, what: u32, mistake: Option<Box<Mistake>>) {
        self.items.note(NO_ITEM, what, mistake);
        self.relayout = true;
    }

    fn subscribe(&mut self, source: usize, args: Vec<Value>, previous: Option<Vec<Value>>) {
        self.forgive(REFUSED_SOURCES | source as u32);
        let slot = self.document.sources[source].slot as usize;
        let kind = self.logic.sources.sources[source].kind;
        let start = self.clock.subscribe(kind, &args, previous.as_deref(), &self.slots[slot]);
        let sub = &mut self.subscriptions[source];
        sub.args = args;
        sub.running = start.running;
        if let Some(value) = start.emitted {
            self.deliver_to(source, value);
        }
        if kind == Kind::App && self.reduces(source) {
            let reduced = self.drawing.as_ref().is_some_and(|d| d.1.less_motion);
            self.deliver_to(source, Value::Bool(reduced));
        } else if kind == Kind::App {
            let id = self.items.numbers().next_subscription();
            self.subscriptions[source].id = id;
            let function = self.document.sources[source].function as u32;
            let args = self.subscriptions[source].args.clone();
            let value = self.machine.host().subscribe(id, function, &args);
            if self.items.stops() && self.machine.host().refused().is_some() {
                let mistake = self.machine.take_mistake();
                self.note_page(REFUSED_SOURCES | source as u32, mistake);
            } else if let Some(value) = value {
                self.deliver_to(source, value);
            }
        }
        if let Some((after, interval)) = start.every {
            self.clock.add_source(source as u32, &self.subscriptions[source].running, after, interval);
        }
    }

    pub(super) fn reduces(&self, source: usize) -> bool {
        let function = self.document.sources[source].function as usize;
        self.document.functions.get(function).is_some_and(|f| &**f == "motion.reduced")
    }

    pub(super) fn refresh(&mut self) {
        if !self.clock.started {
            return;
        }
        let asks_again = mem::take(&mut self.asks_again);
        if self.start.as_ref().is_some_and(|s| s.is_stuck()) {
            self.work_out_the_rest(asks_again);
        }
        if asks_again {
            self.start_failed_sources();
        }
        let logic = self.logic.clone();
        let plans = &logic.sources;
        self.before.fill(0);
        let mut pass = 0;
        while pass < 8 && self.fresh[..] != self.before[..] && time::meets(&self.fresh, &plans.deps) {
            self.before.copy_from_slice(&self.fresh);
            for source in 0..plans.sources.len() {
                if !time::meets(&plans.sources[source].deps, &self.before) {
                    continue;
                }
                let Some(args) = self.arguments(source) else {
                    self.unsubscribe(source);
                    self.subscriptions[source].args.clear();
                    continue;
                };
                if vm::all_equal(&args, &self.subscriptions[source].args) {
                    continue;
                }
                self.unsubscribe(source);
                let previous = mem::take(&mut self.subscriptions[source].args);
                self.subscribe(source, args, Some(previous).filter(|p| !p.is_empty()));
            }
            pass += 1;
        }
        self.fresh.fill(0);
    }

    #[cold]
    fn start_failed_sources(&mut self) {
        for source in 0..self.document.sources.len() {
            let number = source as u32;
            if !self.items.has_noted(SOURCES | number) && !self.items.has_noted(REFUSED_SOURCES | number) {
                continue;
            }
            self.unsubscribe(source);
            self.subscriptions[source].args.clear();
            if let Some(args) = self.arguments(source) {
                self.subscribe(source, args, None);
            }
        }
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
            self.deliver_to(source as usize, value);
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
        self.run_at(body, None, None);
    }
}
