use std::num::NonZeroU64;

use crate::Value;
use crate::handlers::{Group, NONE};
use crate::items::NO_ITEM;

pub(crate) const MAX_CALLS: usize = 256;
pub(crate) const DEFAULT_TIMEOUT: f64 = 60.0;
pub(crate) const MAX_TIMEOUT: f64 = 3600.0;
pub(crate) const MAX_SLEEP_MS: f64 = 3_600_000.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Key(NonZeroU64);

pub(crate) struct Place {
    pub action: u32,
    pub item: u32,
    pub id: u64,
    pub node: u32,
    pub rows: Vec<Value>,
}

impl Place {
    pub fn of_handler(action: u32) -> Place {
        Place { action, item: NO_ITEM, id: 0, node: NO_ITEM, rows: Vec::new() }
    }

    fn is(&self, other: &Place, is_built: impl Fn(u32, u64) -> bool) -> bool {
        let is_same = (self.item, self.id) == (other.item, other.id);
        let is_there = self.node != NO_ITEM && self.node == other.node && self.rows == other.rows;
        self.action == other.action && (is_same || is_there && !is_built(self.item, self.id))
    }
}

struct Running {
    key: Key,
    place: Box<Place>,
}

pub(crate) struct Waiting {
    pub id: u64,
    pub locals: Vec<Value>,
    pub result: u32,
    pub resume: u32,
    pub catch: u32,
    pub on_error: u32,
    pub key: Option<Key>,
    pub group: Group,
    pub results: Vec<Value>,
    pub remaining: usize,
    pub function: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct Call {
    pub id: u64,
    pub waiting: u64,
    pub branch: usize,
    pub function: u32,
    pub sleep: bool,
}

#[derive(Default)]
pub(crate) struct Awaits {
    pub waiting: Vec<Waiting>,
    pub calls: Vec<Call>,
    running: Vec<Running>,
    calls_made: u64,
    waits_made: u64,
}

impl Awaits {
    pub fn number_after(&mut self, other: &Awaits) {
        self.calls_made = other.calls_made;
    }

    pub fn is_running(&self, key: Key) -> bool {
        self.running.iter().any(|r| r.key == key)
    }

    pub fn running_at(&self, place: &Place, is_built: impl Fn(u32, u64) -> bool) -> Option<Key> {
        self.running.iter().find(|r| r.place.is(place, &is_built)).map(|r| r.key)
    }

    pub fn start(&mut self, place: Place) -> Key {
        self.waits_made += 1;
        let key = Key(NonZeroU64::MIN.saturating_add(self.waits_made));
        self.running.push(Running { key, place: Box::new(place) });
        key
    }

    pub fn release(&mut self, key: Option<Key>) {
        if let Some(key) = key
            && let Some(i) = self.running.iter().position(|r| r.key == key)
        {
            self.running.swap_remove(i);
        }
    }

    pub fn wait(&mut self, mut waiting: Waiting) -> u64 {
        self.waits_made += 1;
        waiting.id = self.waits_made;
        self.waiting.push(waiting);
        self.waits_made
    }

    pub fn call(&mut self, waiting: u64, branch: usize, function: u32, sleep: bool) -> u64 {
        self.calls_made += 1;
        self.calls.push(Call { id: self.calls_made, waiting, branch, function, sleep });
        self.calls_made
    }

    pub fn take_call(&mut self, id: u64) -> Option<Call> {
        let i = self.calls.iter().position(|c| c.id == id)?;
        Some(self.calls.remove(i))
    }

    pub fn take_waiting(&mut self, id: u64) -> Option<Waiting> {
        let i = self.waiting.iter().position(|w| w.id == id)?;
        Some(self.waiting.remove(i))
    }

    pub fn calls_of(&mut self, waiting: u64, out: &mut Vec<Call>) {
        out.clear();
        self.calls.retain(|c| {
            let mine = c.waiting == waiting;
            if mine {
                out.push(*c);
            }
            !mine
        });
    }
}

pub(crate) fn set_local(locals: &mut Vec<Value>, index: u32, value: Value) {
    let i = index as usize;
    if index == NONE || i >= crate::limits::ACTION_LOCALS {
        return;
    }
    if i >= locals.len() {
        locals.resize(i + 1, Value::Null);
    }
    locals[i] = value;
}
