use std::hash::{BuildHasher, Hash, Hasher};
use std::mem;

use crate::hash::{Map, Seeded};
use crate::items::{Items, NO_ITEM};
use crate::layout::Layout;
use crate::{Document, PropKey, Record, Value};

const FEW: usize = 32;

type ItemId = (u32, u64);

struct Place {
    id: u64,
    path: u64,
}

#[derive(Clone, Copy)]
pub struct Shown<'a> {
    pub items: &'a Items,
    pub layout: &'a Layout,
    pub document: &'a Document,
}

#[derive(Default)]
pub struct Gates {
    places: Map<u32, Place>,
    gates: Map<u64, Gate>,
    stirred: Vec<u64>,
    room: usize,
    seed: Seeded,
}

struct Gate {
    name: u64,
    view: ItemId,
    flight: Option<Value>,
    saw_loading: bool,
}

impl Gates {
    pub fn fire(&mut self, name: &str, view: ItemId, shown: Shown, more: &Record, remaining: f64) -> bool {
        let gate = self.of(name, view, shown);
        let was_loading = gate.saw_loading;
        let fires = gate.fire(more, remaining);
        if fires || (gate.saw_loading && !was_loading) {
            let name = gate.name;
            self.stirred.push(name);
        }
        fires
    }

    pub fn forget_others(&mut self, shown: Shown) {
        if self.stirred.is_empty() {
            return;
        }
        let stirred = &self.stirred;
        self.gates
            .retain(|_, gate| !stirred.contains(&gate.name) || (shown.has(gate.view) && shown.can_load(gate.view.0)));
        self.stirred.clear();
    }

    fn of(&mut self, name: &str, view: ItemId, shown: Shown) -> &mut Gate {
        let path = match self.places.get(&view.0) {
            Some(place) if place.id == view.1 => place.path,
            _ => self.moved_in(view, shown),
        };
        let name = self.seed.hash_one(name);
        let mut key = self.seed.hash_one((path, name));
        while self.gates.get(&key).is_some_and(|gate| gate.view != view && shown.has(gate.view)) {
            key = self.seed.hash_one(key);
        }
        let gate = self.gates.entry(key).or_insert(Gate { name, view, flight: None, saw_loading: false });
        gate.view = view;
        gate
    }

    fn moved_in(&mut self, view: ItemId, shown: Shown) -> u64 {
        if self.gates.len() >= self.room {
            self.gates.retain(|_, gate| gate.remembers() || shown.has(gate.view));
            self.room = FEW.max(self.gates.len() * 2);
        }
        let path = self.path(view.0, shown.items);
        self.places.insert(view.0, Place { id: view.1, path });
        path
    }

    fn path(&self, view: u32, items: &Items) -> u64 {
        let mut path = self.seed.build_hasher();
        let mut at = view;
        while at != NO_ITEM {
            items.node(at).hash(&mut path);
            if items.is_row(at) {
                items.key(at).hash(&mut path);
            }
            at = items.parent(at);
        }
        path.finish()
    }
}

impl Shown<'_> {
    fn has(&self, (item, id): ItemId) -> bool {
        self.layout.holds(item, id)
    }

    fn can_load(&self, item: u32) -> bool {
        let Some(Value::Record(more)) = self.items.value_of(self.document, item, PropKey::LoadMore) else {
            return false;
        };
        let is_on = |name: &str| more.get(name).is_none_or(Value::is_truthy);
        is_on("enabled") && (is_on("hasMore") || more.get("loading").is_some_and(Value::is_truthy))
    }
}

impl Gate {
    fn remembers(&self) -> bool {
        self.flight.is_some() || self.saw_loading
    }

    fn fire(&mut self, more: &Record, remaining: f64) -> bool {
        if more.get("loading").is_some_and(Value::is_truthy) {
            self.saw_loading = true;
            return false;
        }
        if mem::take(&mut self.saw_loading) {
            self.flight = None;
        }
        let token = more.get("token").cloned().unwrap_or(Value::Null);
        if let Some(flight) = &self.flight {
            if *flight == token {
                return false;
            }
            self.flight = None;
        }
        let threshold = more.get("threshold").and_then(Value::as_finite_double).unwrap_or(1500.0);
        if !more.get("hasMore").is_none_or(Value::is_truthy) || remaining > threshold {
            return false;
        }
        self.flight = Some(token);
        true
    }
}
