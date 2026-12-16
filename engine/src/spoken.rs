use core::mem;

use loom_page::view::Speech;

use crate::ffi::{LoomSpoken, LoomSpokenChange, LoomSpokenGone, LoomString, LoomUpdate};

#[derive(Default)]
pub struct Said {
    list: Vec<LoomSpoken>,
    actions: Vec<LoomString>,
    changes: Vec<LoomSpokenChange>,
    removed: Vec<LoomSpokenGone>,
    reloaded: bool,
}

fn string(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

impl Said {
    pub fn reload(&mut self) {
        self.reloaded = true;
    }

    pub fn update(&mut self, speech: &Speech) {
        self.changes.clear();
        self.removed.clear();
        if mem::take(&mut self.reloaded) {
            self.removed.extend(self.list.iter().map(|s| LoomSpokenGone { item: s.item, part: s.part }));
        }
        if !speech.edited() {
            return;
        }
        self.changes.extend(speech.changes().iter().map(|c| LoomSpokenChange {
            index: c.index,
            what: c.what,
            flags: c.flags,
        }));
        self.removed.extend(speech.gone().iter().map(|&(item, part)| LoomSpokenGone { item, part }));
        let all = speech.entries();
        self.actions.clear();
        self.actions.extend(all.iter().flat_map(|s| &s.actions).map(|a| string(a)));
        self.list.clear();
        let mut at = 0;
        self.list.extend(all.iter().map(|s| {
            let count = s.actions.len();
            let actions = if count > 0 { self.actions[at..].as_ptr() } else { core::ptr::null() };
            at += count;
            LoomSpoken {
                item: s.id,
                part: s.part,
                parent: s.parent,
                end: s.end,
                role: s.role as u32,
                flags: s.flags,
                label: string(&s.label),
                value_text: string(&s.value_text),
                help: string(&s.help),
                value: s.value,
                min: s.min,
                max: s.max,
                step: s.step,
                place: s.place,
                places: s.places,
                actions,
                action_count: count,
            }
        }));
    }

    pub fn fill(&self, update: &mut LoomUpdate) {
        update.spoken = self.list.as_ptr();
        update.spoken_count = self.list.len();
        update.spoken_changes = self.changes.as_ptr();
        update.spoken_change_count = self.changes.len();
        update.spoken_removed = self.removed.as_ptr();
        update.spoken_removed_count = self.removed.len();
    }
}
