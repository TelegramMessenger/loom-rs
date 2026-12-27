use core::mem;
use std::collections::HashMap;

use loom_page::view::{Speech, Spoken};

use crate::ffi::views::{LoomSpoken, LoomSpokenChange, LoomSpokenGone, LoomString, LoomUpdate};

struct Owned {
    id: u64,
    part: u32,
    label: Box<str>,
    value_text: Box<str>,
    help: Box<str>,
    actions: Box<[Box<str>]>,
}

impl Owned {
    fn new(spoken: &Spoken) -> Owned {
        Owned {
            id: spoken.id,
            part: spoken.part,
            label: (*spoken.label).into(),
            value_text: (*spoken.value_text).into(),
            help: (*spoken.help).into(),
            actions: spoken.actions.iter().map(|a| (**a).into()).collect(),
        }
    }

    fn renew(self, spoken: &Spoken) -> Owned {
        let keep = |old: Box<str>, new: &str| if *old == *new { old } else { new.into() };
        let same = self.actions.iter().map(|a| &**a).eq(spoken.actions.iter().map(|a| &**a));
        Owned {
            id: self.id,
            part: self.part,
            label: keep(self.label, &spoken.label),
            value_text: keep(self.value_text, &spoken.value_text),
            help: keep(self.help, &spoken.help),
            actions: if same { self.actions } else { spoken.actions.iter().map(|a| (**a).into()).collect() },
        }
    }
}

#[derive(Default)]
pub struct Said {
    list: Vec<LoomSpoken>,
    owned: Vec<Owned>,
    kept: HashMap<(u64, u32), Owned>,
    actions: Vec<LoomString>,
    changes: Vec<LoomSpokenChange>,
    removed: Vec<LoomSpokenGone>,
    reloaded: bool,
    changed: bool,
}

fn string(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

impl Said {
    pub fn reload(&mut self) {
        self.reloaded = true;
    }

    pub fn changed(&self) -> bool {
        self.changed
    }

    pub fn update(&mut self, speech: &Speech) {
        self.changes.clear();
        self.removed.clear();
        if mem::take(&mut self.reloaded) {
            self.removed.extend(self.list.iter().map(|s| LoomSpokenGone { item: s.item, part: s.part }));
        }
        self.changed = speech.edited() || !self.removed.is_empty();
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
        self.kept.extend(self.owned.drain(..).map(|o| ((o.id, o.part), o)));
        let kept = &mut self.kept;
        self.owned.extend(all.iter().map(|s| match kept.remove(&(s.id, s.part)) {
            Some(old) => old.renew(s),
            None => Owned::new(s),
        }));
        self.kept.clear();
        self.actions.clear();
        self.actions.extend(self.owned.iter().flat_map(|o| &o.actions).map(|a| string(a)));
        self.list.clear();
        let mut at = 0;
        self.list.extend(all.iter().zip(&self.owned).map(|(s, o)| {
            let count = o.actions.len();
            let actions = if count > 0 { self.actions[at..].as_ptr() } else { core::ptr::null() };
            at += count;
            LoomSpoken {
                item: s.id,
                part: s.part,
                parent: s.parent,
                end: s.end,
                role: s.role as u32,
                flags: s.flags,
                label: string(&o.label),
                value_text: string(&o.value_text),
                help: string(&o.help),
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
