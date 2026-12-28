use std::collections::BTreeSet;
use std::hash::{BuildHasher, Hash, Hasher};
use std::mem;

use crate::expr::Expr;
use crate::hash::{Map, Seeded};
use crate::items::{Items, NO_ITEM};
use crate::layout::Layout;
use crate::vm::{equal, with_one_kind_of_number};
use crate::{Document, Instr, Node, NodeKind, PropKey, PropValue, Record, Value};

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
    updates: u32,
    states: Box<[State]>,
    is_shown: Box<[bool]>,
    shown: u64,
}

#[derive(Clone)]
struct State {
    print: u64,
    touched: u32,
}

struct Asked {
    update: u32,
    shown: u64,
    read: Box<[(usize, u64)]>,
}

struct Gate {
    name: u64,
    view: ItemId,
    flight: Option<Value>,
    asked: Option<Box<Asked>>,
    saw_loading: bool,
}

impl Gates {
    pub fn note(&mut self, changed: &[u32], slots: &[Value]) {
        if self.states.is_empty() || changed.is_empty() {
            return;
        }
        self.updates += 1;
        for &slot in changed {
            let print = print(slot, &slots[slot as usize], self.updates, self.seed);
            let state = &mut self.states[slot as usize];
            state.touched = self.updates;
            let was = mem::replace(&mut state.print, print);
            if self.is_shown[slot as usize] {
                self.shown = self.shown.wrapping_sub(was).wrapping_add(print);
            }
        }
    }

    pub fn fire(
        &mut self,
        name: &str,
        view: ItemId,
        shown: Shown,
        more: &Record,
        remaining: f64,
        slots: &[Value],
    ) -> bool {
        let told_by_states = more.get("loading").is_some() && more.get("token").is_none();
        if told_by_states && self.states.is_empty() {
            let state = |(slot, value)| State { print: print(slot as u32, value, 0, self.seed), touched: 0 };
            self.states = slots.iter().enumerate().map(state).collect();
            self.is_shown = shown.states(slots.len());
        }
        let states = mem::take(&mut self.states);
        let (update, now) = (self.updates, self.shown);
        let gate = self.of(name, view, shown);
        if told_by_states && let Some(asked) = &mut gate.asked {
            match asked.answer(&states, now) {
                Answer::None => {}
                Answer::Nothing => asked.update = update,
                Answer::More => gate.flight = None,
            }
        }
        let was_loading = gate.saw_loading;
        let fires = gate.fire(more, remaining);
        if fires {
            gate.asked = told_by_states.then(|| {
                let read = shown.read_by(view.0).into_iter().map(|slot| (slot, states[slot].print));
                Box::new(Asked { update, shown: now, read: read.collect() })
            });
        }
        if fires || (gate.saw_loading && !was_loading) {
            let name = gate.name;
            self.stirred.push(name);
        }
        self.states = states;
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
        let gate = self.gates.entry(key).or_insert(Gate { name, view, flight: None, asked: None, saw_loading: false });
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
                with_one_kind_of_number(items.key(at)).hash(&mut path);
            }
            at = items.parent(at);
        }
        path.finish()
    }
}

enum Answer {
    None,
    Nothing,
    More,
}

impl Asked {
    fn answer(&self, states: &[State], shown: u64) -> Answer {
        let is_back = |&(slot, print): &(usize, u64)| states[slot].touched > self.update && states[slot].print == print;
        match self.read.iter().any(is_back) {
            false => Answer::None,
            true if shown == self.shown => Answer::Nothing,
            true => Answer::More,
        }
    }
}

fn print(slot: u32, value: &Value, update: u32, seed: Seeded) -> u64 {
    let mut print = seed.build_hasher();
    slot.hash(&mut print);
    match value {
        Value::Null | Value::Bool(false) => 0.hash(&mut print),
        Value::Bool(true) => 1.hash(&mut print),
        Value::Int(n) => (2, n).hash(&mut print),
        Value::Double(n) if *n as i64 as f64 == *n => (2, *n as i64).hash(&mut print),
        Value::Double(n) => (5, n.to_bits()).hash(&mut print),
        Value::String(text) => (3, text).hash(&mut print),
        _ => (4, update).hash(&mut print),
    }
    print.finish()
}

fn deps<'a>(document: &'a Document, value: &PropValue) -> &'a [usize] {
    match value {
        PropValue::Expr(x) => document.exprs[*x as usize].deps(),
        _ => &[],
    }
}

struct Read<'a> {
    document: &'a Document,
    exprs: Vec<&'a Expr>,
    slots: BTreeSet<usize>,
}

impl<'a> Read<'a> {
    fn add(&mut self, value: Option<&PropValue>) {
        match value {
            Some(PropValue::Expr(x)) => {
                let expr = &self.document.exprs[*x as usize];
                self.slots.extend(expr.deps());
                self.exprs.push(expr);
            }
            Some(PropValue::Binding(slot)) => {
                self.slots.insert(*slot as usize);
            }
            _ => {}
        }
    }

    fn add_local(&mut self, local: usize, value: Option<&'a PropValue>) {
        if self.exprs.iter().any(|expr| expr.reads(local)) {
            self.add(value);
        }
    }
}

impl Shown<'_> {
    fn node(&self, item: u32) -> &Node {
        &self.document.nodes[self.items.node(item) as usize]
    }

    fn states(&self, count: usize) -> Box<[bool]> {
        let mut is_shown = vec![false; count];
        let mut stack = vec![self.document.root];
        while let Some(node) = stack.pop() {
            let node = &self.document.nodes[node as usize];
            stack.extend(&node.children);
            for prop in node.props.iter().filter(|prop| prop.key != PropKey::LoadMore) {
                deps(self.document, &prop.value).iter().for_each(|&slot| is_shown[slot] = true);
            }
        }
        for instr in self.document.exprs.iter().filter(|expr| expr.reads_page()).flat_map(|expr| &expr.code) {
            if let Instr::PageSlot(slot) = instr {
                is_shown[*slot as usize] = true;
            }
        }
        is_shown.into()
    }

    fn read_by(&self, view: u32) -> BTreeSet<usize> {
        let mut read = Read { document: self.document, exprs: Vec::new(), slots: BTreeSet::new() };
        read.add(self.node(view).prop(PropKey::LoadMore));
        let mut at = if read.exprs.iter().any(|expr| expr.uses_locals()) { view } else { NO_ITEM };
        while at != NO_ITEM {
            let node = self.node(at);
            let first = usize::from(node.locals);
            if node.kind == NodeKind::Bind {
                let bound = node.props.iter().map(|prop| &prop.value);
                let bound: Vec<_> = bound.filter(|v| matches!(v, PropValue::Expr(_) | PropValue::Binding(_))).collect();
                for (local, value) in bound.into_iter().enumerate().rev() {
                    read.add_local(first + local, Some(value));
                }
            } else if node.kind == NodeKind::ForEach {
                read.add_local(first, node.prop(PropKey::Items));
            }
            at = self.items.parent(at);
        }
        read.slots
    }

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
            if equal(flight, &token) {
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
