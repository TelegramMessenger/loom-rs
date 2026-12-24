use std::mem;
use std::rc::Rc;

use super::View;
use crate::{Document, Extra, Value};

pub(super) struct Beginning {
    given: Box<[bool]>,
    sent: Vec<(Rc<str>, Vec<Value>)>,
    begun: bool,
    refused: bool,
    stirred: bool,
}

impl Beginning {
    pub fn of(document: &Document) -> Option<Box<Beginning>> {
        document.extra.as_ref().filter(|e| !e.needed.is_empty())?;
        let given = vec![false; document.state.len()].into();
        Some(Box::new(Beginning { given, sent: Vec::new(), begun: false, refused: false, stirred: false }))
    }

    pub fn give(&mut self, slot: usize) {
        self.given[slot] = true;
        self.refused = false;
        self.stirred = true;
    }

    pub fn has(&self, slot: usize) -> bool {
        self.given[slot]
    }
}

impl Extra {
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

    #[inline(never)]
    pub(super) fn begin(&mut self, now: f64) -> bool {
        let (Some(beginning), Some(extra)) = (&mut self.start, &self.document.extra) else { return true };
        if extra.missing(&beginning.given).next().is_some() {
            beginning.refused = true;
            beginning.stirred = false;
            return false;
        }
        beginning.begun = true;
        self.clock.start(if now.is_finite() { now } else { 0.0 });
        for (name, args) in mem::take(&mut beginning.sent) {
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
