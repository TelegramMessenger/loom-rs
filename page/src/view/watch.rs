use std::collections::VecDeque;
use std::rc::Rc;

use super::{Event, View};
use crate::{Document, Value};

pub(super) struct Watch {
    names: Box<[Rc<str>]>,
    slots: Box<[bool]>,
    touched: Vec<u32>,
}

impl Watch {
    fn new(names: Box<[Rc<str>]>, document: &Document) -> Watch {
        let slots = document.state.iter().map(|s| names.contains(&s.name)).collect();
        Watch { names, slots, touched: Vec::new() }
    }

    pub fn touch(&mut self, slot: usize) {
        if self.slots[slot] && !self.touched.contains(&(slot as u32)) {
            self.touched.push(slot as u32);
        }
    }

    pub fn report(&mut self, document: &Document, slots: &[Value], events: &mut VecDeque<Event>) {
        events.extend(self.touched.drain(..).map(|slot| Event::State {
            name: document.state[slot as usize].name.clone(),
            value: slots[slot as usize].clone(),
        }));
    }
}

impl View {
    pub fn watch(&mut self, names: Box<[Rc<str>]>) {
        self.watch = (!names.is_empty()).then(|| Box::new(Watch::new(names, &self.document)));
    }

    pub(super) fn watch_as(&mut self, old: Option<Box<Watch>>) {
        self.watch(old.map(|w| w.names).unwrap_or_default());
    }

    pub fn give(&mut self, slot: usize, value: Value) -> bool {
        let changed = self.set(slot, value);
        self.note_given(slot);
        changed
    }

    pub(super) fn note_given(&mut self, slot: usize) {
        if let Some(watch) = &mut self.watch {
            watch.touched.retain(|&s| s != slot as u32);
        }
        if let Some(start) = &mut self.start {
            start.give(slot);
        }
    }

    pub(super) fn report_states(&mut self) {
        if let Some(watch) = &mut self.watch {
            watch.report(&self.document, &self.slots, &mut self.events);
        }
    }
}
