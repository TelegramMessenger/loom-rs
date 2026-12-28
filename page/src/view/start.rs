use std::mem;
use std::rc::Rc;

use super::View;
use crate::items::FIRST_VALUE;
use crate::{ComponentValue, Document, Extra, Value};

pub(super) struct Beginning {
    given: Box<[bool]>,
    first: Vec<Value>,
    sent: Vec<(Rc<str>, Vec<Value>)>,
    begun: bool,
    refused: bool,
    stirred: bool,
    stuck: bool,
}

impl Beginning {
    pub fn of(document: &Document) -> Option<Box<Beginning>> {
        document.extra.as_ref().filter(|extra| extra.waits_for_the_app())?;
        let given = vec![false; document.state.len()].into();
        Some(Box::new(Beginning {
            given,
            first: Vec::new(),
            sent: Vec::new(),
            begun: false,
            refused: false,
            stirred: false,
            stuck: false,
        }))
    }

    pub fn give(&mut self, slot: usize) {
        self.given[slot] = true;
        self.refused = false;
        self.stirred = true;
    }

    pub fn is_stuck(&self) -> bool {
        self.stuck
    }

    pub fn has(&self, slot: usize) -> bool {
        self.given[slot]
    }
}

impl Extra {
    fn waits_for_the_app(&self) -> bool {
        let mut inside = self.components.iter().flat_map(|component| &component.values);
        let has_first = !self.first.is_empty() || inside.any(ComponentValue::is_worked_out_once);
        !self.needed.is_empty() || has_first || self.time.is_some()
    }

    fn missing<'a>(&'a self, given: &'a [bool]) -> impl Iterator<Item = usize> + 'a {
        self.needed.iter().map(|&s| s as usize).filter(|&s| !given[s])
    }
}

impl View {
    pub(super) fn has_begun(&self) -> bool {
        self.start.as_ref().is_none_or(|s| s.begun)
    }

    pub(super) fn is_refused(&self) -> bool {
        self.start.as_ref().is_some_and(|s| s.refused)
    }

    pub(super) fn owes_beginning(&self) -> bool {
        self.start.as_ref().is_some_and(|s| !s.begun && s.stirred)
    }

    #[inline(never)]
    pub(super) fn keep_event(&mut self, name: &str, args: &[Value]) {
        if let Some(start) = &mut self.start {
            start.sent.push((name.into(), args.to_vec()));
            start.stirred = true;
        }
    }

    pub(super) fn begin_as(&mut self, old: Option<Box<Beginning>>, given: &[bool]) {
        if let Some(start) = &mut self.start {
            start.given.copy_from_slice(given);
        }
        for (name, args) in old.into_iter().flat_map(|old| old.sent) {
            self.send(&name, &args);
        }
    }

    pub fn missing(&self) -> Vec<&str> {
        let (Some(beginning), Some(extra)) = (&self.start, &self.document.extra) else { return Vec::new() };
        if beginning.begun {
            return Vec::new();
        }
        extra.missing(&beginning.given).map(|s| &*self.document.state[s].name).collect()
    }

    pub(super) fn first_value(&self, slot: usize) -> &Value {
        let worked = self.start.as_ref().zip(self.document.extra.as_ref()).and_then(|(beginning, extra)| {
            let at = extra.first.iter().position(|f| f.slot as usize == slot)?;
            beginning.first.get(at)
        });
        worked.unwrap_or(&self.document.state[slot].initial)
    }

    pub(super) fn write_time(&mut self, now: f64) {
        if let Some(slot) = self.document.extra.as_ref().and_then(|e| e.time) {
            self.slots[slot as usize] = Value::Double(now + self.clock.utc);
        }
    }

    fn work_out_first(&mut self) {
        let View { start, document, logic, slots, machine, work, watch, .. } = self;
        let (Some(beginning), Some(extra)) = (start, &document.extra) else { return };
        for first in &extra.first {
            let slot = first.slot as usize;
            if !beginning.given[slot] {
                let value = machine.eval(&logic.program, &document.exprs, first.expr as usize, slots, &[], work);
                if machine.has_stopped() {
                    beginning.stuck = true;
                    let mistake = machine.take_mistake();
                    self.note_page(FIRST_VALUE, mistake);
                    return;
                }
                if !value.is_null() {
                    slots[slot] = value;
                }
                if let Some(watch) = watch {
                    watch.touch(slot);
                }
            }
            beginning.first.push(slots[slot].clone());
        }
    }

    #[cold]
    pub(super) fn work_out_the_rest(&mut self, mut asks_again: bool) {
        loop {
            let View { start, document, logic, slots, machine, work, fresh, .. } = self;
            let (Some(beginning), Some(extra)) = (start, &document.extra) else { return };
            let Some(first) = extra.first.get(beginning.first.len()) else {
                beginning.stuck = false;
                self.forgive(FIRST_VALUE);
                return;
            };
            let slot = first.slot as usize;
            let expr = &document.exprs[first.expr as usize];
            let is_fresh = |slot: usize| fresh[slot / 64] & 1 << (slot % 64) != 0;
            let is_due = asks_again || is_fresh(slot) || expr.deps().iter().any(|&s| is_fresh(s));
            if beginning.stuck && !is_due {
                return;
            }
            asks_again = false;
            beginning.stuck = false;
            if !beginning.given[slot] {
                let value = machine.eval(&logic.program, &document.exprs, first.expr as usize, slots, &[], work);
                if machine.has_stopped() {
                    beginning.stuck = true;
                    let mistake = machine.take_mistake();
                    self.note_page(FIRST_VALUE, mistake);
                    return;
                }
                if !value.is_null() {
                    self.set(slot, value);
                }
            }
            let value = self.slots[slot].clone();
            if let Some(beginning) = &mut self.start {
                beginning.first.push(value);
            }
        }
    }

    #[inline(never)]
    pub(super) fn begin(&mut self, now: f64) -> bool {
        let (Some(beginning), Some(extra)) = (&mut self.start, &self.document.extra) else { return true };
        if extra.missing(&beginning.given).next().is_some() {
            beginning.refused = true;
            beginning.stirred = false;
            return false;
        }
        beginning.begun = true;
        let sent = mem::take(&mut beginning.sent);
        self.clock.start(if now.is_finite() { now } else { 0.0 });
        self.write_time(self.clock.now);
        self.work_out_first();
        for (name, args) in sent {
            self.send(&name, &args);
        }
        self.build_waiting_items();
        self.dirty.fill(false);
        self.changed.clear();
        self.edits.clear();
        self.start_sources();
        true
    }
}
