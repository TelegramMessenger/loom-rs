use std::ops::Range;

use super::View;
use super::state::State;
use super::watch::Watch;
use crate::Value;
use crate::items::{Changed, Name};
use crate::time;

#[derive(Default)]
pub(super) struct Inside {
    name: Name,
    values: Vec<Value>,
    run: Range<usize>,
    dirty: Vec<u8>,
    changed: Vec<u32>,
    fresh: Vec<u64>,
    watch: Option<Box<Watch>>,
}

impl Inside {
    pub fn state(&mut self) -> State<'_> {
        let Inside { values, run, dirty, changed, fresh, watch, .. } = self;
        State { slots: &mut values[run.clone()], dirty, changed, fresh, watch }
    }
}

impl View {
    #[inline(never)]
    pub(super) fn enter(&mut self, name: Name) -> Box<Inside> {
        self.machine.see_page(&self.logic.program, &self.slots);
        let mut inside = self.inside.take().unwrap_or_default();
        inside.name = name;
        (inside.values, inside.run) = self.items.take_instance(name);
        if inside.dirty.len() < inside.run.len() {
            inside.dirty.resize(inside.run.len(), 0);
            inside.fresh.resize(time::words(inside.run.len()), 0);
        }
        inside
    }

    #[inline(never)]
    pub(super) fn leave(&mut self, mut inside: Box<Inside>) {
        let mut changed = Changed::default();
        for slot in inside.changed.drain(..) {
            inside.dirty[slot as usize] = 0;
            changed.note(slot as usize);
        }
        inside.fresh.fill(0);
        self.items.put_instance(inside.name, std::mem::take(&mut inside.values), &changed);
        self.inside = Some(inside);
    }
}
