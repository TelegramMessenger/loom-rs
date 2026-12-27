use std::cell::RefCell;
use std::collections::VecDeque;
use std::mem;
use std::rc::Rc;
use std::sync::Arc;

use crate::awaits::{
    Awaits, Call, DEFAULT_TIMEOUT, Key, MAX_CALLS, MAX_SLEEP_MS, MAX_TIMEOUT, Place as Here, Waiting, set_local,
};
use crate::curve::Curve;
use crate::document::Node;
use crate::drawing::{CHANGE_ANIMATIONS, Content, ControlKind, Drawing, IS_DISABLED, Parting};
use crate::faults::Failure;
use crate::handlers::{Group, Handlers, Ins, NONE, Target};
use crate::host::{Host, NoHost};
use crate::items::{Cx, ENVIRONMENT, Items, NO_ITEM, OWNED, Plans, RowEdit, slot_bit};
use crate::keys::{self, Key as Press, Taken};
use crate::layout::{Aim, Env, Layout, Motion, Move, Paged, Window};
use crate::library::{self, Environment};
use crate::limits::{
    ACTION_LOCALS, ACTION_STEPS, APP_EXPRESSION_STEPS, COLLECTION_ITEMS, HANDLER_DEPTH, LONG_LIST_ROWS,
    ROWS_READ_FOR_A_KEY, VALUE_NODES,
};
use crate::look::Theme;
use crate::machine::{Machine, Program};
use crate::motion::{Animations, Changes};
use crate::pointer::{DOWN, FOCUSES, HeldMenu, KEEPS, MOUSE, Pointer, PointerResult, Pointing, Run, Scene, USED};
use crate::time::{self, Clock, Due, Kind, MAX_KEY_BYTES, Running, Scheduled, SourcePlans, Subscription, handle_text};
use crate::{Document, LongList, NodeKind, Overlap, PropKey, PropValue, Record, TimerKind, Value, vm};
use drag::Drag;
use focus::{Focus, Wanted};
use gates::{Gates, Shown};
use lists::Lists;
use radios::has_radios;
use reorder::has_one_view;
use start::Beginning;
use watch::Watch;

mod act;
mod drag;
mod focus;
mod gates;
mod lists;
mod radios;
mod reload;
mod reorder;
mod sections;
mod spoken;
mod start;
mod watch;

pub use act::Act;
pub use focus::{Spot, To, WHOLE};
pub use spoken::{
    ADDED, CHILDREN, Change as SpokenChange, DISABLED, FOCUSABLE, HAS_VALUE, MENU, MIXED, NAME, ON, PRESS, Role,
    SELECTABLE, SELECTED, STATE, Speech, Spoken, TOGGLE, VALUE, is_role,
};

pub struct Logic {
    pub program: Program,
    pub handlers: Handlers,
    pub plans: Plans,
    sources: SourcePlans,
    scroll: [u32; 3],
    moves_rows: bool,
    has_split_rows: bool,
    has_handles: bool,
    has_radios: bool,
}

impl Logic {
    pub fn prepare(document: &Document) -> Logic {
        let moves_rows = |n: &Node| n.prop(PropKey::OnMove).is_some();
        let function = |name: &str| document.functions.iter().position(|f| &**f == name).map_or(NONE, |f| f as u32);
        Logic {
            program: Program::prepare(&document.exprs),
            handlers: Handlers::prepare(document),
            plans: Plans::prepare(document),
            sources: SourcePlans::prepare(document),
            scroll: ["scroll.to", "scroll.toOffset", "scroll.toRow"].map(function),
            moves_rows: document.nodes.iter().any(moves_rows),
            has_split_rows: document.nodes.iter().any(|n| moves_rows(n) && !has_one_view(document, n)),
            has_handles: document.nodes.iter().any(|n| n.prop(PropKey::MoveHandle).is_some()),
            has_radios: has_radios(document),
        }
    }
}

const OSCILLATION: f64 = 0.25;

pub const SCALE_SLOT: &str = "#scale";
pub const DIRECTION_SLOT: &str = "env.rtl";

pub const LENGTH_SLOT: &str = "#px:";
pub const ROW_PASSES: usize = 4;

struct Published {
    item: u32,
    id: u64,
    value: Value,
    previous: Value,
    at: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub described: u64,
    pub measured: u64,
    pub texts: u64,
    pub rows: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Call { function: u32, args: Vec<Value> },
    Named { name: Rc<str>, args: Vec<Value> },
    State { name: Rc<str>, value: Value },
    Await { call: u64, function: u32, args: Vec<Value> },
    Cancel { call: u64, function: u32 },
    Failed { function: u32, error: Value },
    Scroll { id: u64, to: f64, motion: Motion },
    Focus { id: u64, args: Vec<Value> },
    Choose { id: u64 },
    Glide { id: u64, speed: f64, until: f64 },
}

#[derive(Clone, Copy)]
struct Frame {
    pc: u32,
    base: u32,
    marks: u32,
    inline: bool,
    key: Option<Key>,
}

pub struct View {
    logic: Arc<Logic>,
    document: Document,
    slots: Vec<Value>,
    dirty: Vec<bool>,
    changed: Vec<u32>,
    animation: f64,
    curve: Option<Box<Curve>>,
    events: VecDeque<Event>,
    names: Box<[Rc<str>]>,
    machine: Machine,
    locals: Vec<Value>,
    frames: Vec<Frame>,
    marks: Vec<u32>,
    work: i64,
    items: Items,
    clock: Clock,
    subscriptions: Box<[Subscription]>,
    fresh: Vec<u64>,
    before: Box<[u64]>,
    reported: f64,
    midnight: f64,
    sized: Vec<u64>,
    subscribed: u64,
    awaits: Awaits,
    cancelled: Vec<Call>,
    relabel: bool,
    drawing: Option<Box<(Drawing, Theme, Layout)>>,
    retheme: bool,
    size: Option<(f64, f64, f64)>,
    relayout: bool,
    requests: Vec<(Place, Aim, bool)>,
    moves: Vec<Move>,
    bounced: Vec<(u32, i64)>,
    windows: Vec<Window>,
    row_edits: Vec<RowEdit>,
    edits: Vec<RowEdit>,
    gates: Option<Box<Gates>>,
    pages: Vec<(u32, u32, f64)>,
    published: Vec<Published>,
    pointing: Pointing,
    animations: Animations,
    still: bool,
    restated: bool,
    scale_slot: Option<usize>,
    direction_slot: Option<usize>,
    length_slots: Vec<(usize, f64)>,
    halves_up: bool,
    animated: f64,
    pressing: bool,
    structural: f64,
    runs: Vec<Run>,
    keys: Vec<u32>,
    speech: Option<Box<Speech>>,
    unspoken: bool,
    passed: bool,
    takes_tab: bool,
    focus: Focus,
    lists: Lists,
    watch: Option<Box<Watch>>,
    moving: Option<Key>,
    drag: Option<Box<Drag>>,
    start: Option<Box<Beginning>>,
}

enum Found {
    Listed(u32, u64),
    Shown(Vec<u32>),
}

struct Unbuilt {
    scroll: u32,
    list: u32,
    row: u64,
    id: Rc<str>,
    aim: Aim,
    animated: bool,
}

enum Place {
    Named(Rc<str>),
    Row(Rc<str>, Value),
    Ordered(usize),
    Scroll(u64),
    Item(u32, u64),
}

fn long_len(value: &Value, id: u64) -> Option<u64> {
    match value {
        Value::LongList(l) if l.id == id => Some(l.len),
        Value::List(items) => items.iter().find_map(|v| long_len(v, id)),
        Value::Record(r) => r.iter().find_map(|(_, v)| long_len(v, id)),
        _ => None,
    }
}

fn with_len(value: &Value, id: u64, len: u64) -> Option<Value> {
    match value {
        Value::LongList(l) if l.id == id => {
            Some(Value::LongList(Rc::new(LongList { id, len, version: l.version.wrapping_add(1) })))
        }
        Value::List(items) => {
            let changed: Vec<Option<Value>> = items.iter().map(|v| with_len(v, id, len)).collect();
            changed.iter().any(Option::is_some).then(|| {
                Value::list(
                    changed.into_iter().zip(items.iter()).map(|(c, v)| c.unwrap_or_else(|| v.clone())).collect(),
                )
            })
        }
        Value::Record(r) => {
            let changed: Vec<Option<Value>> = r.iter().map(|(_, v)| with_len(v, id, len)).collect();
            changed.iter().any(Option::is_some).then(|| {
                let pairs = r.iter().zip(changed).map(|((k, v), c)| (k.clone(), c.unwrap_or_else(|| v.clone())));
                Value::Record(Record::from_pairs(pairs))
            })
        }
        _ => None,
    }
}

impl Drop for View {
    fn drop(&mut self) {
        for sub in &self.subscriptions {
            if sub.id != 0 {
                self.machine.host().unsubscribe(sub.id);
            }
        }
        if let Some(drawing) = &mut self.drawing {
            drawing.0.forget_all();
            for layout in drawing.0.forgotten() {
                self.machine.host().forget_text(layout);
            }
        }
    }
}

fn first_values(document: &Document) -> Vec<Value> {
    document.state.iter().map(|s| s.initial.clone()).collect()
}

fn same(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b) || a == b,
        _ => old == new,
    }
}

fn is_collection(v: &Value) -> bool {
    matches!(v, Value::List(_) | Value::Record(_))
}

fn admits(v: &Value) -> bool {
    vm::consumed(v) <= VALUE_NODES
}

struct State<'a> {
    slots: &'a mut [Value],
    dirty: &'a mut [bool],
    changed: &'a mut Vec<u32>,
    fresh: &'a mut [u64],
    watch: &'a mut Option<Box<Watch>>,
}

impl State<'_> {
    fn mark(&mut self, slot: usize) {
        time::mark(self.fresh, slot);
        if let Some(watch) = self.watch {
            watch.touch(slot);
        }
        if !self.dirty[slot] {
            self.dirty[slot] = true;
            self.changed.push(slot as u32);
        }
    }

    fn report(&mut self, document: &Document, events: &mut VecDeque<Event>) {
        if let Some(watch) = self.watch {
            watch.report(document, self.slots, events);
        }
    }

    fn set(&mut self, slot: usize, value: Value) -> bool {
        if same(&self.slots[slot], &value) {
            return false;
        }
        self.slots[slot] = value;
        self.mark(slot);
        true
    }

    fn append(&mut self, slot: usize, item: Value) {
        let check = is_collection(&item);
        let Value::List(list) = &mut self.slots[slot] else {
            let list = Value::list(vec![item]);
            if !check || admits(&list) {
                self.set(slot, list);
            }
            return;
        };
        Rc::make_mut(list).push(item);
        if check && !admits(&self.slots[slot]) {
            if let Value::List(list) = &mut self.slots[slot] {
                Rc::make_mut(list).pop();
            }
            return;
        }
        self.mark(slot);
    }

    fn remove(&mut self, slot: usize, index: &Value) {
        let Value::List(list) = &mut self.slots[slot] else { return };
        let Some(i) = index.as_int().filter(|i| (0..list.len() as i64).contains(i)) else { return };
        Rc::make_mut(list).remove(i as usize);
        self.mark(slot);
    }

    fn edit(&mut self, slot: usize, index: &Value, written: &Value, edit: impl FnOnce(&Value) -> Option<Value>) {
        let Value::List(list) = &self.slots[slot] else { return };
        let Some(i) = index.as_int().filter(|i| (0..list.len() as i64).contains(i)) else { return };
        let i = i as usize;
        let Some(item) = edit(&list[i]) else { return };
        if item == list[i] {
            return;
        }
        let check = is_collection(written) && vm::consumed(&item) > vm::consumed(&list[i]);
        let Value::List(list) = &mut self.slots[slot] else { return };
        let old = mem::replace(&mut Rc::make_mut(list)[i], item);
        if check && !admits(&self.slots[slot]) {
            if let Value::List(list) = &mut self.slots[slot] {
                Rc::make_mut(list)[i] = old;
            }
            return;
        }
        self.mark(slot);
    }

    fn set_field(&mut self, slot: usize, index: &Value, field: &str, value: Value) {
        match &self.slots[slot] {
            Value::List(_) => self.edit(slot, index, &value, |item| {
                let Value::Record(record) = item else { return None };
                let mut record = record.clone();
                record.set(field, value.clone());
                Some(Value::Record(record))
            }),
            Value::Record(record) if index.is_null() => {
                let mut record = record.clone();
                let check = is_collection(&value);
                record.set(field, value);
                let record = Value::Record(record);
                if !check || admits(&record) {
                    self.set(slot, record);
                }
            }
            Value::Record(outer) => {
                let key = index.as_text();
                let Some(Value::Record(inner)) = outer.get(&key) else { return };
                let mut inner = inner.clone();
                let check = is_collection(&value);
                inner.set(field, value);
                let mut outer = outer.clone();
                outer.set(&key, Value::Record(inner));
                let outer = Value::Record(outer);
                if !check || admits(&outer) {
                    self.set(slot, outer);
                }
            }
            _ => {}
        }
    }

    fn set_index(&mut self, slot: usize, index: &Value, value: Value) {
        match &self.slots[slot] {
            Value::List(_) => self.edit(slot, index, &value, |_| Some(value.clone())),
            Value::Record(record) => {
                let mut record: Record = record.clone();
                let check = is_collection(&value);
                record.set(&index.as_text(), value);
                let record = Value::Record(record);
                if record.as_record().is_some_and(|r| r.len() <= COLLECTION_ITEMS) && (!check || admits(&record)) {
                    self.set(slot, record);
                }
            }
            _ => {}
        }
    }
}

fn row_request(args: &[Value]) -> Option<(Place, Aim, bool)> {
    let id = args.first().and_then(Value::as_str)?;
    let place = Place::Row(id.into(), args.get(1)?.clone());
    let (edge, animated) = match args.get(2) {
        animated @ Some(Value::Bool(_)) => ("", animated),
        edge => (edge.and_then(Value::as_str).unwrap_or(""), args.get(3)),
    };
    Some((place, Aim::Edge(edge.into()), animated.is_none_or(Value::is_truthy)))
}

fn scroll_request(to: bool, args: &[Value]) -> Option<(Place, Aim, bool)> {
    let id = args.first().and_then(Value::as_str)?;
    let mut animated = args.get(2);
    let aim = if to {
        let row = match args.get(1) {
            Some(Value::Int(row)) => Some((*row).max(0) as u64),
            Some(Value::Double(row)) if row.is_finite() => Some(row.max(0.0) as u64),
            _ => None,
        };
        match row {
            Some(row) => {
                let edge = args.get(2).and_then(Value::as_str);
                if edge.is_some() {
                    animated = args.get(3);
                }
                Aim::Row(row, edge.unwrap_or("").into())
            }
            None => Aim::Edge(args.get(1).and_then(Value::as_str).unwrap_or("").into()),
        }
    } else {
        Aim::Offset(args.get(1).and_then(Value::as_finite_double)?)
    };
    Some((Place::Named(id.into()), aim, animated.is_none_or(Value::is_truthy)))
}

impl View {
    pub fn new(logic: Arc<Logic>, document: Document) -> View {
        View::with_host(logic, document, Box::new(NoHost))
    }

    pub fn with_host(logic: Arc<Logic>, document: Document, host: Box<dyn Host>) -> View {
        let slots = first_values(&document);
        View::open(logic, document, host, Items::new(), slots)
    }

    pub fn drawn(logic: Arc<Logic>, document: Document, host: Box<dyn Host>, theme: Theme) -> View {
        let mut items = Items::new();
        items.defer();
        let slots = first_values(&document);
        let mut view = View::open(logic, document, host, items, slots);
        view.set_theme(theme);
        view
    }

    fn open(logic: Arc<Logic>, document: Document, host: Box<dyn Host>, items: Items, slots: Vec<Value>) -> View {
        let mut machine = Machine::new(&logic.program);
        machine.allow(APP_EXPRESSION_STEPS);
        machine.set_host(Box::new(Environment::new(&document, host)));
        let names = logic.handlers.names.iter().map(|n| Rc::from(&**n)).collect();
        let mut view = View {
            dirty: vec![false; slots.len()],
            slots,
            changed: Vec::new(),
            animation: 0.0,
            curve: None,
            events: VecDeque::new(),
            names,
            machine,
            locals: Vec::new(),
            frames: Vec::new(),
            marks: Vec::new(),
            work: 0,
            items,
            clock: Clock::new(),
            subscriptions: Box::default(),
            fresh: vec![0; time::words(document.state.len())],
            before: vec![0; time::words(document.state.len())].into(),
            reported: f64::INFINITY,
            midnight: f64::INFINITY,
            sized: Vec::new(),
            subscribed: 0,
            awaits: Awaits::default(),
            cancelled: Vec::new(),
            relabel: false,
            drawing: None,
            retheme: false,
            size: None,
            relayout: false,
            requests: Vec::new(),
            moves: Vec::new(),
            bounced: Vec::new(),
            windows: Vec::new(),
            row_edits: Vec::new(),
            edits: Vec::new(),
            gates: None,
            pages: Vec::new(),
            published: Vec::new(),
            pointing: Pointing::over(logic.moves_rows, logic.has_handles),
            animations: Animations::default(),
            still: false,
            restated: false,
            scale_slot: document.state.iter().position(|s| &*s.name == SCALE_SLOT),
            direction_slot: document.state.iter().position(|s| &*s.name == DIRECTION_SLOT),
            length_slots: document
                .state
                .iter()
                .enumerate()
                .filter_map(|(i, s)| Some((i, s.name.strip_prefix(LENGTH_SLOT)?.parse().ok()?)))
                .collect(),
            halves_up: false,
            animated: 0.0,
            pressing: false,
            structural: document.meta.get("structuralAnimation").and_then(Value::as_finite_double).unwrap_or(0.0),
            runs: Vec::new(),
            keys: Vec::new(),
            speech: None,
            unspoken: true,
            passed: false,
            takes_tab: document.meta.get("takesTab").is_some_and(Value::is_truthy),
            focus: Focus::default(),
            lists: Lists::default(),
            watch: None,
            moving: None,
            drag: None,
            start: Beginning::of(&document),
            logic,
            document,
        };
        if view.scale_slot.is_none() && view.has_begun() {
            view.build_items_now();
        }
        view
    }

    fn build_items_now(&mut self) {
        let View { logic, document, slots, machine, work, items, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        items.build(&mut cx);
    }

    fn build_waiting_items(&mut self) {
        if !self.items.built() {
            self.build_items_now();
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn slots(&self) -> &[Value] {
        &self.slots
    }

    pub fn slot(&self, name: &str) -> Option<usize> {
        self.document.state.iter().position(|s| &*s.name == name)
    }

    pub fn set(&mut self, slot: usize, value: Value) -> bool {
        let View { slots, dirty, changed, fresh, watch, .. } = self;
        State { slots, dirty, changed, fresh, watch }.set(slot, value)
    }

    pub fn send(&mut self, name: &str, args: &[Value]) -> bool {
        !name.starts_with('.') && self.run_handler(name, args)
    }

    fn tell(&mut self, dotted: &'static str, args: &[Value]) -> bool {
        self.run_handler(self.document.engine_name(dotted), args)
    }

    fn run_handler(&mut self, name: &str, args: &[Value]) -> bool {
        let Some(h) = self.logic.handlers.handler(name) else { return false };
        let entry = self.logic.handlers.entries[h as usize];
        let count = entry.parameters as usize;
        if !self.has_begun() {
            self.keep_event(name, &args[..args.len().min(count)]);
            return true;
        }
        self.locals.clear();
        self.locals.extend(args.iter().take(count).cloned());
        self.locals.resize(count, Value::Null);
        self.run(entry.action, NO_ITEM);
        true
    }

    fn run(&mut self, action: u32, item: u32) {
        let Some(&start) = self.logic.handlers.actions.get(action as usize) else { return };
        let key = match self.logic.handlers.overlap[action as usize] {
            Overlap::Together => None,
            Overlap::Exclusive => {
                let key = self.start_alone(action, item);
                if key.is_none() {
                    return;
                }
                key
            }
            Overlap::Latest => Some(self.start_latest(action, item)),
        };
        self.run_at(start, key);
    }

    #[inline(never)]
    fn start_alone(&mut self, action: u32, item: u32) -> Option<Key> {
        let here = self.here(action, item);
        let is_running = self.awaits.running_at(&here, |item, id| self.items.is_built(item, id)).is_some();
        (!is_running).then(|| self.awaits.start(here))
    }

    #[inline(never)]
    fn start_latest(&mut self, action: u32, item: u32) -> Key {
        let here = self.here(action, item);
        let View { awaits, clock, events, cancelled, items, .. } = self;
        start_latest(awaits, clock, events, cancelled, here, |item, id| items.is_built(item, id))
    }

    fn here(&self, action: u32, item: u32) -> Here {
        if !self.items.has(item) {
            return Here { item, ..Here::of_handler(action) };
        }
        let mut rows = Vec::new();
        let mut at = item;
        while self.items.has(at) {
            if self.items.is_row(at) {
                rows.push(self.items.key(at).clone());
            }
            at = self.items.parent(at);
        }
        Here { action, item, id: self.items.id(item), node: self.items.node(item), rows }
    }

    pub fn perform(&mut self, action: u32, item: u32, scope: &[Value], args: &[Value]) {
        self.locals.clear();
        self.locals.extend_from_slice(scope);
        self.locals.extend_from_slice(args);
        self.run(action, item);
    }

    pub fn answer(&mut self, call: u64, result: Result<Value, Value>) -> bool {
        if self.awaits.calls.iter().any(|c| c.id == call && c.sleep) {
            return false;
        }
        self.reply(call, result)
    }

    fn reply(&mut self, call: u64, result: Result<Value, Value>) -> bool {
        let Some(c) = self.awaits.take_call(call) else { return false };
        let Some(w) = self.awaits.waiting.iter_mut().find(|w| w.id == c.waiting) else { return false };
        let done = match (result, w.group) {
            (Err(e), _) => {
                w.function = c.function;
                Some(Err(e))
            }
            (Ok(v), Group::One | Group::Race) => Some(Ok(v)),
            (Ok(v), Group::All) => {
                w.results[c.branch] = v;
                w.remaining -= 1;
                (w.remaining == 0).then(|| Ok(Value::list(mem::take(&mut w.results))))
            }
        };
        if let Some(result) = done {
            self.settle(c.waiting, result);
        }
        true
    }

    fn settle(&mut self, waiting: u64, result: Result<Value, Value>) {
        cancel_calls(&mut self.awaits, &mut self.clock, &mut self.events, waiting, &mut self.cancelled);
        let Some(mut w) = self.awaits.take_waiting(waiting) else { return };
        let (action, local, value) = match result {
            Ok(v) => (w.resume, w.result, v),
            Err(e) if w.on_error != NONE => (w.on_error, w.catch, e),
            Err(error) => {
                self.events.push_back(Event::Failed { function: w.function, error });
                self.awaits.release(w.key);
                return;
            }
        };
        let Some(&start) = self.logic.handlers.actions.get(action as usize) else {
            self.awaits.release(w.key);
            return;
        };
        set_local(&mut w.locals, local, value);
        self.locals = w.locals;
        self.run_at(start, w.key);
    }

    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    pub fn next_event(&mut self) -> Option<Event> {
        if self.events.is_empty() {
            self.report_states();
        }
        self.events.pop_front()
    }

    pub fn deliver(&mut self, subscription: u64, value: Value) -> bool {
        let Some(source) = self.subscriptions.iter().position(|s| s.id == subscription && subscription != 0) else {
            return false;
        };
        self.deliver_to(source, value);
        true
    }

    pub fn needs_update(&self) -> bool {
        if self.is_refused() {
            return false;
        }
        self.owes_beginning() || self.owes_update() || self.next() < self.reported
    }

    fn restates(&self) -> bool {
        self.relabel || !self.changed.is_empty() || !self.edits.is_empty()
    }

    fn owes_update(&self) -> bool {
        self.restates()
            || !self.requests.is_empty()
            || self.drawing.is_some() && (self.focus.owes_update() || self.lists.is_waiting())
            || !self.sized.is_empty()
            || self.retheme
            || self.relayout
            || self.pointing.needs_restyle()
            || self.pointing.owes_kept()
            || self.unsettled()
            || self.moving.is_some_and(|k| !self.awaits.is_running(k))
            || self.items.order_unshown()
            || self.drag.as_deref().is_some_and(Drag::owes_update)
    }

    fn unsettled(&self) -> bool {
        self.drawing.as_ref().is_some_and(|d| d.2.unsettled())
    }

    pub fn move_row(&mut self, id: &str, to: u64) -> Result<(), &'static str> {
        let Some(found) = self.find(id) else { return Err("no item has that id") };
        let found = self.reorderable(found)?;
        self.send_row(found, to)
    }

    fn reorderable(&self, item: u32) -> Result<(u32, u32, u32), &'static str> {
        let mut row = item;
        loop {
            if row == NO_ITEM {
                return Err("neither it nor a row around it is in a loop with .onMove { … }");
            }
            let parent = self.items.parent(row);
            if self.items.is_row(row)
                && parent != NO_ITEM
                && let Some(PropValue::Action(action)) =
                    self.document.nodes[self.items.node(parent) as usize].prop(PropKey::OnMove)
            {
                return Ok((parent, *action as u32, row));
            }
            row = parent;
        }
    }

    fn list_place(&mut self, at: u32, row: u32, to: Option<u64>) -> Result<(u64, usize), &'static str> {
        let restates = self.restates();
        let View { logic, document, slots, machine, work, items, edits, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        let pending = items.lazy(at).and_then(|l| edits.iter().find(|e| e.list == l.id));
        let from = if restates { items.list_index(&mut cx, at, row, edits) } else { Some(items.row_index(row)) };
        let from = from.ok_or("no item has that id")?;
        items.may_move(&mut cx, at, from, to.unwrap_or(from), pending.is_some())?;
        Ok((from, pending.map_or(0, |e| e.changes.len())))
    }

    fn run_move(&mut self, (at, action, row): (u32, u32, u32), from: u64, to: u64) {
        let node = &self.document.nodes[self.items.node(at) as usize];
        let (base, takes_keys) = (usize::from(node.locals), node.prop(PropKey::MoveKeys).is_some());
        let Some(&start) = self.logic.handlers.actions.get(action as usize) else { return };
        self.locals.clear();
        self.locals.extend(self.items.outer(at).iter().take(base).cloned());
        self.locals.extend([Value::Int(from as i64), Value::Int(to as i64)]);
        if takes_keys {
            let next = if to > from { to + 1 } else { to };
            let View { logic, document, slots, machine, work, items, locals, .. } = self;
            let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
            locals.extend([items.key(row).clone(), items.key_listed(&mut cx, at, next)]);
        }
        let key = self.awaits.start(self.here(action, at));
        self.moving = Some(key);
        self.run_at(start, Some(key));
    }

    fn find(&self, id: &str) -> Option<u32> {
        let mut stack = vec![self.items.root()];
        while let Some(item) = stack.pop() {
            if self.items.value_of(&self.document, item, PropKey::Id).is_some_and(|v| v.as_str() == Some(id)) {
                return Some(item);
            }
            stack.extend(self.items.children(item).iter().rev());
        }
        None
    }

    pub fn rows_changed(&mut self, list: u64, changes: &[(u64, u64, u64)]) -> Result<(), &'static str> {
        if list & OWNED != 0 {
            return Err("no long list has that id");
        }
        let known = self.edits.iter().find(|e| e.list == list).map(|e| e.len);
        let mut len = known
            .or_else(|| self.slots.iter().find_map(|v| long_len(v, list)))
            .or_else(|| self.items.long_len(list))
            .ok_or("no long list has that id")?;
        for &(first, removed, added) in changes {
            if first > len || removed > len - first {
                return Err("a change is outside the list");
            }
            len = (len - removed).checked_add(added).ok_or("a change is outside the list")?;
        }
        if len > LONG_LIST_ROWS {
            return Err("the list would be longer than memory allows");
        }
        if changes.is_empty() {
            return Ok(());
        }
        match self.edits.iter_mut().find(|e| e.list == list) {
            Some(edit) => {
                edit.changes.extend_from_slice(changes);
                edit.len = len;
            }
            None => self.edits.push(RowEdit { list, changes: changes.to_vec(), len, moved: NO_ITEM }),
        }
        for s in 0..self.slots.len() {
            if let Some(v) = with_len(&self.slots[s], list, len) {
                self.give(s, v);
            }
        }
        Ok(())
    }

    pub fn rows_held(&self, list: u64, from: u64) -> Option<(u64, u64)> {
        self.items.held(&self.document, &self.logic.plans, list, from, &self.edits)
    }

    pub fn size_changed(&mut self, id: u64) {
        self.sized.push(id);
    }

    fn remeasure(&mut self) {
        if self.sized.is_empty() {
            return;
        }
        if let Some(d) = &mut self.drawing {
            let (drawing, _, layout) = &mut **d;
            self.sized.sort_unstable();
            self.sized.dedup();
            for e in drawing.entries() {
                if self.sized.binary_search(&e.id).is_ok() {
                    layout.size_changed(e.item);
                }
            }
        }
        self.sized.clear();
    }

    pub fn locale(&mut self) {
        self.machine.host().locale();
        if let Some(speech) = &mut self.speech {
            speech.forget_words();
        }
        self.relabel = true;
        self.still = true;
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

    pub fn pointer(&mut self, p: &Pointer) -> PointerResult {
        self.pointing.let_go(p);
        if let Some(result) = self.drag_pointer(p) {
            return result;
        }
        let is_held = self.pointing.is_held();
        let mut runs = mem::take(&mut self.runs);
        let View { drawing, document, items, pointing, machine, animations, clock, .. } = self;
        let now = clock.now;
        let mut result = match drawing {
            Some(d) => {
                let (drawing, _, layout) = &**d;
                pointing.event(
                    &Scene {
                        document,
                        items,
                        drawing,
                        layout,
                        host: RefCell::new(machine.host()),
                        motion: animations,
                        now,
                    },
                    p,
                    &mut runs,
                )
            }
            None => PointerResult::default(),
        };
        if self.finger_focuses(p, is_held) {
            result.flags |= FOCUSES;
        }
        self.perform_runs(&mut runs);
        self.runs = runs;
        if p.action == DOWN {
            if self.may_lift() {
                let at_once = p.kind != MOUSE && self.pointing.lift_due().is_none();
                result.flags |= if at_once { USED | KEEPS } else { USED };
            }
            self.click(p, &mut result.flags);
        }
        if let Some(lifting) = self.pointing.take_lifting() {
            self.lift(lifting);
        }
        if let Some(url) = self.pointing.take_link() {
            self.follow_link(url);
        }
        result
    }

    fn follow_link(&mut self, url: Rc<str>) {
        if !self.tell(".link", &[Value::String(url.clone())]) {
            self.report_states();
            self.events.push_back(Event::Named { name: "link".into(), args: vec![Value::String(url)] });
        }
    }

    fn binding(&self, item: u32) -> Option<usize> {
        let node = &self.document.nodes[self.items.node(item) as usize];
        node.props.iter().find_map(|p| match p.value {
            PropValue::Binding(s) if p.key == PropKey::Binding => Some(s as usize),
            _ => None,
        })
    }

    pub fn changed(&mut self, id: u64, value: Value, done: bool) -> Result<(), &'static str> {
        self.finger_changes(id);
        let d = self.drawing.as_ref().ok_or("no item has that id")?;
        let drawing = &d.0;
        let entry = drawing.entries().iter().find(|e| e.id == id).ok_or("no item has that id")?;
        let item = entry.item;
        let look = drawing.look(entry);
        if look.flags & IS_DISABLED != 0 {
            return Err("the item is disabled");
        }
        let node = &self.document.nodes[self.items.node(item) as usize];
        let action = |key: PropKey| match node.prop(key) {
            Some(PropValue::Action(a)) => Some(*a as u32),
            _ => None,
        };
        let scope = self.items.scope(item).to_vec();
        let is_control = matches!(look.content, Content::Control(_));
        if look.swipes().next().is_some() && (!is_control || value.as_str().is_some()) {
            let chosen = value.as_str().ok_or("a swipe action is its id, a string")?;
            if !look.swipes().any(|a| &*a.id == chosen) {
                return Err("the row has no swipe action with that id");
            }
            if let Some(a) = action(PropKey::OnReveal) {
                self.perform(a, item, &scope, &[value]);
            }
            return Ok(());
        }
        let binding = self.binding(item);
        let (value, switch, field) = match &look.content {
            Content::Control(c) => match c.kind {
                ControlKind::RadioButton if c.value != 0.0 || matches!(value, Value::Bool(false)) => return Ok(()),
                kind if kind.flips() => match value {
                    Value::Bool(b) => (Value::Bool(b), true, false),
                    _ => return Err("a switch, a check box or a radio button takes true or false"),
                },
                ControlKind::Slider => {
                    let n = value.as_finite_double().ok_or("a slider takes a number")?;
                    (Value::Double(n.clamp(c.min.min(c.max), c.max.max(c.min))), false, false)
                }
                ControlKind::Segments | ControlKind::ComboBox => {
                    let n = value.as_int().filter(|&n| n >= 0 && (n as usize) < c.titles.len().max(1));
                    (
                        Value::Int(n.ok_or("segments and combo boxes take the index of one of their titles")?),
                        false,
                        false,
                    )
                }
                _ => return Err("the user can't change that item"),
            },
            Content::Field(f) => {
                let text = value.as_str().ok_or("a field takes a string")?;
                let text: Rc<str> = match f.max_length {
                    0 => text.into(),
                    most => crate::text::cut(text, most as usize).into(),
                };
                (Value::String(text), false, true)
            }
            _ => return Err("the user can't change that item"),
        };
        let tap = action(PropKey::OnTap);
        let on_change = action(PropKey::OnChange);
        let frame = d.2.frame(item);
        let point = node.prop(PropKey::TapPoint).is_some().then(|| {
            vec![
                Value::Double(frame.width / 2.0),
                Value::Double(frame.height / 2.0),
                Value::Int(0),
                Value::Int(0),
                Value::list(Vec::new()),
            ]
        });
        let changed = binding.is_none_or(|slot| self.set(slot, value.clone()));
        if changed && let Some(a) = on_change {
            self.perform(a, item, &scope, &[value]);
        }
        let taps = if field { done } else { switch && changed && on_change.is_none() };
        if taps && let Some(a) = tap {
            self.perform(a, item, &scope, &point.unwrap_or_default());
        }
        Ok(())
    }

    fn tell_taking(&mut self, dotted: &'static str, args: &[Value]) -> bool {
        self.passed = false;
        self.tell(dotted, args) && !self.passed
    }

    pub fn key(&mut self, key: &Press) -> Result<Taken, &'static str> {
        let code = keys::code(key.name).ok_or("no key has that name")?;
        if !self.has_begun() {
            return Ok(Taken::Unused);
        }
        if key.down && key.name == "escape" && self.dragging() {
            self.cancel_drag();
            return Ok(Taken::Used);
        }
        let held = self.keys.iter().position(|&k| k == code);
        if !key.down {
            let told = held.map(|at| self.keys.swap_remove(at)).is_some();
            return Ok(Taken::by(told && self.tell_taking(".keyUp", &[Value::string(key.name)])));
        }
        if key.field != 0 {
            return Ok(match key.name {
                _ if key.is_for_field() && self.field_key(key) => Taken::Used,
                "tab" => self.tab(key),
                _ => Taken::Unused,
            });
        }
        if self.focus_takes(key) {
            return Ok(Taken::Used);
        }
        if key.is_for_page(self.takes_tab) {
            if held.is_none() {
                self.keys.push(code);
            }
            if self.tell_taking(".key", &[Value::string(key.name), key.held()]) {
                return Ok(Taken::Used);
            }
        }
        Ok(match key.name {
            "tab" => self.tab(key),
            "escape" => Taken::by(self.clear_focus()),
            _ => Taken::by(match (key.scrolls(), key.goes_down()) {
                (Some(aim), _) => self.scroll_by_key(aim, !key.repeats),
                (_, Some(down)) => self.scroll_by_line(down),
                _ => false,
            }),
        })
    }

    fn field_key(&mut self, key: &Press) -> bool {
        if self.logic.handlers.handler(self.document.engine_name(".fieldKey")).is_none() {
            return false;
        }
        let Some(d) = &self.drawing else { return false };
        let field = d.0.entries().iter().find(|e| e.id == key.field);
        let Some(field) = field.filter(|e| matches!(d.0.look(e).content, Content::Field(_))) else { return false };
        let mut item = field.item;
        let id = loop {
            if item == NO_ITEM {
                return false;
            }
            let id = self.items.value_of(&self.document, item, PropKey::Id).map_or_else(String::new, |v| v.text());
            if !id.is_empty() {
                break id;
            }
            item = self.items.parent(item);
        };
        let args = [Value::string(key.name), Value::string(&id), Value::Bool(key.sends), key.held()];
        self.tell_taking(".fieldKey", &args)
    }

    fn scroll_by_key(&mut self, aim: Aim, animated: bool) -> bool {
        let Some(scroll) = self.scroll_for_keys(None) else { return false };
        self.requests.push((Place::Scroll(scroll), aim, animated));
        true
    }

    fn scroll_by_line(&mut self, down: bool) -> bool {
        if self.focused().is_some_and(|at| self.adjusts(at, "left")) {
            return false;
        }
        let Some(scroll) = self.scroll_for_keys(Some(down)) else { return false };
        self.requests.push((Place::Scroll(scroll), Aim::Line(if down { 1.0 } else { -1.0 }), true));
        true
    }

    pub fn pointing(&self) -> &Pointing {
        &self.pointing
    }

    pub fn item_at(&mut self, x: f64, y: f64, now: f64) -> u64 {
        let View { drawing, document, items, pointing, machine, animations, .. } = self;
        let Some(d) = drawing else { return 0 };
        let (drawing, _, layout) = &**d;
        pointing
            .find(
                &Scene {
                    document,
                    items,
                    drawing,
                    layout,
                    host: RefCell::new(machine.host()),
                    motion: animations,
                    now,
                },
                x,
                y,
            )
            .unwrap_or(0)
    }

    pub fn corners(&mut self, id: u64, now: f64) -> Option<[(f64, f64); 4]> {
        let View { drawing, document, items, pointing, machine, animations, .. } = self;
        let d = drawing.as_ref()?;
        let (drawing, _, layout) = &**d;
        pointing.corners(
            &Scene { document, items, drawing, layout, host: RefCell::new(machine.host()), motion: animations, now },
            id,
        )
    }

    fn recheck(&mut self) {
        let mut runs = mem::take(&mut self.runs);
        let View { drawing, document, items, pointing, machine, animations, clock, .. } = self;
        let now = clock.now;
        if let Some(d) = drawing {
            let (drawing, _, layout) = &**d;
            pointing.recheck(
                &Scene {
                    document,
                    items,
                    drawing,
                    layout,
                    host: RefCell::new(machine.host()),
                    motion: animations,
                    now,
                },
                &mut runs,
            );
        }
        self.perform_runs(&mut runs);
        self.runs = runs;
    }

    fn pointer_due(&mut self, now: f64) {
        if self.pointing.next() > now {
            return;
        }
        if self.pointing.lift_due().is_some_and(|due| due <= now) {
            self.may_lift();
        }
        let mut runs = mem::take(&mut self.runs);
        let View { drawing, document, items, pointing, machine, animations, .. } = self;
        if let Some(d) = drawing {
            let (drawing, _, layout) = &**d;
            pointing.due(
                &Scene {
                    document,
                    items,
                    drawing,
                    layout,
                    host: RefCell::new(machine.host()),
                    motion: animations,
                    now,
                },
                now,
                &mut runs,
            );
        }
        self.perform_runs(&mut runs);
        self.runs = runs;
        let Some(lifting) = self.pointing.take_lifting() else { return };
        let kept = lifting.holds.then_some(lifting.pointer);
        if !self.lift(lifting)
            && let Some(menu) = self.pointing.take_held_menu()
            && self.open_held_menu(&menu)
            && let Some(pointer) = kept
        {
            self.pointing.keep(pointer);
        }
    }

    fn open_held_menu(&mut self, menu: &HeldMenu) -> bool {
        let mut runs = mem::take(&mut self.runs);
        let View { drawing, document, items, machine, animations, clock, .. } = self;
        if let Some(d) = drawing {
            let (drawing, _, layout) = &**d;
            let host = RefCell::new(machine.host());
            menu.open(&Scene { document, items, drawing, layout, host, motion: animations, now: clock.now }, &mut runs);
        }
        let opens = !runs.is_empty();
        self.perform_runs(&mut runs);
        self.runs = runs;
        opens
    }

    fn perform_runs(&mut self, runs: &mut Vec<Run>) {
        for run in runs.drain(..) {
            let scope = match run.scope {
                Some(scope) => scope,
                None if self.items.has(run.item) => self.items.scope(run.item).to_vec(),
                None => continue,
            };
            self.perform(run.action, run.item, &scope, &run.args);
        }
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

    fn run_to(&mut self, now: f64) {
        let now = match (self.clock.started, now.is_finite()) {
            (true, true) => now.max(self.clock.now),
            (true, false) => self.clock.now,
            (false, finite) => {
                self.clock.start(if finite { now } else { 0.0 });
                self.start_sources();
                self.clock.now
            }
        };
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
        self.relabel = true;
        self.still = true;
    }

    fn date(&mut self) {
        if self.midnight.is_finite() || !self.clock.started || !self.machine.host().dated() {
            return;
        }
        let offset = library::offset(self.machine.host(), Value::Null) as f64;
        let local = self.clock.time_of_day() + offset;
        let midnight = ((local / 86_400.0).floor() + 1.0) * 86_400.0 - offset - self.clock.utc;
        self.midnight = midnight.max(self.clock.now);
    }

    pub fn update(&mut self, now: f64) {
        self.run_update(now);
        self.pointing.tell_kept();
        self.reported = self.next();
    }

    fn run_update(&mut self, now: f64) {
        if !self.has_begun() && !self.begin(now) {
            return;
        }
        self.build_waiting_items();
        self.run_to(now);
        if self.moving.is_some_and(|k| !self.awaits.is_running(k)) {
            self.moving = None;
            self.items.end_order();
        }
        self.follow_drag(false);
        let restates = self.restates();
        if let Some(drawing) = &mut self.drawing {
            let (drawing, _, layout) = &mut **drawing;
            self.pressing = self.pointing.pressed().map(|t| (t.item, t.id)) != drawing.pressed();
            let hint = self.animation > 0.0
                || self.structural > 0.0 && restates
                || self.pressing
                || self.items.order().is_some();
            self.animations.catch_up(drawing, layout, hint);
            layout.watch_widths(self.animations.follows() || self.structural > 0.0);
        }
        self.remeasure();
        self.recompute(false);
        self.date();
        if self.drawing.is_none() {
            self.items.take_reordered();
            return;
        }
        let mut pass = 0;
        loop {
            self.aim();
            let paged = self.page_back();
            if pass == 2 || !(self.publish(None, true) || paged) {
                break;
            }
            pass += 1;
            self.refresh();
            self.recompute(true);
        }
        self.aim();
        self.load_more(None);
        self.place_drag();
        let still = mem::take(&mut self.still);
        self.animated = mem::take(&mut self.animation);
        let curve = self.curve.take();
        let pressing = mem::take(&mut self.pressing);
        let caught = self.drag.as_deref_mut().map_or(0.0, Drag::take_caught);
        let View {
            drawing,
            items,
            document,
            animations,
            clock,
            animated,
            restated,
            structural,
            events,
            drag,
            row_edits,
            ..
        } = self;
        if let Some(drawing) = drawing {
            let (drawing, theme, layout) = &mut **drawing;
            let scrolled = layout.has_scrolled();
            let scrolls = *restated && *structural > 0.0 && scrolled;
            let structural = if *restated && !(scrolled && drawing.only_scrolled()) { *structural } else { 0.0 };
            let animation = *animated;
            drawing.expire(clock.now);
            let slide = items.take_reordered();
            let parting = Parting { moves: !still && (animation > 0.0 || structural > 0.0), still };
            drawing.finish_parting(items, Some(layout), parting);
            items.recycle(|item| drawing.keeps(item));
            let mut released = Vec::new();
            drawing.take_released(&mut released);
            for item in released.drain(..) {
                items.release(item);
            }
            if drawing.restructured() && !events.is_empty() {
                let is_drawn = |id| drawing.entries().iter().any(|e| e.id == id);
                events.retain(|e| !matches!(e, Event::Scroll { id, .. } if !is_drawn(*id)));
            }
            if animations.fades() {
                animations.flag_faded(drawing, clock.now);
            }
            animations.update(&Changes {
                document,
                items,
                drawing,
                layout,
                theme,
                now: clock.now,
                animation,
                curve: curve.as_deref(),
                structural,
                still,
                pressing,
                appear: *restated && !still,
                scrolls,
                slide,
                lifted: drag.as_deref().map_or(&[], Drag::tops),
                caught,
                landing: drag.as_deref().map_or(&[], Drag::landing),
            });
            layout.end_scrolls();
            row_edits.clear();
            if let Some(d) = drag.as_deref_mut() {
                d.landed();
            }
            drawing.flag_all(animations.changed(), CHANGE_ANIMATIONS);
            for &(item, until) in animations.leaving() {
                drawing.leave_until(item, until);
            }
        }
        if let Some(drawing) = &mut self.drawing {
            for layout in drawing.0.forgotten() {
                self.machine.host().forget_text(layout);
            }
        }
        self.settle_row_stops();
        self.settle_focus();
        self.speak();
        self.recheck();
    }

    fn load_more(&mut self, scrolled: Option<u32>) {
        let Some(drawing) = &self.drawing else { return };
        let mut pages = mem::take(&mut self.pages);
        drawing.2.load_more(&mut pages);
        for (item, scroll, remaining) in pages.drain(..) {
            if scrolled.is_some_and(|s| s != scroll) {
                continue;
            }
            let Some(Value::Record(more)) = self.items.value_of(&self.document, item, PropKey::LoadMore) else {
                continue;
            };
            if !more.get("enabled").is_none_or(Value::is_truthy) {
                continue;
            }
            let name = more.get("id").and_then(Value::as_str).unwrap_or("list");
            let view = (item, self.items.id(item));
            let Some(drawing) = &self.drawing else { break };
            let shown = Shown { items: &self.items, layout: &drawing.2, document: &self.document };
            let gates = self.gates.get_or_insert_default();
            if gates.fire(name, view, shown, &more, remaining, &self.slots) {
                self.tell(".loadMore", &[Value::string(name)]);
            }
        }
        if let (Some(gates), Some(drawing)) = (&mut self.gates, &self.drawing) {
            gates.forget_others(Shown { items: &self.items, layout: &drawing.2, document: &self.document });
        }
        self.pages = pages;
    }

    fn changed_mask(&self) -> u64 {
        let relabeled = if self.relabel { ENVIRONMENT } else { 0 };
        self.changed.iter().fold(relabeled, |mask, &s| mask | slot_bit(s as usize))
    }

    fn recompute(&mut self, again: bool) {
        let relabel = !again && mem::take(&mut self.relabel);
        let mask = self.changed_mask() | if relabel { ENVIRONMENT } else { 0 };
        for &s in &self.changed {
            self.dirty[s as usize] = false;
        }
        if let Some(gates) = &mut self.gates {
            gates.note(&self.changed, &self.slots);
        }
        self.changed.clear();
        let edits = if again { Vec::new() } else { mem::take(&mut self.edits) };
        self.unspoken |= mask != 0;
        if !again {
            self.items.start_update(self.drawing.as_ref().is_some_and(|d| d.2.has_scrolled()));
            self.row_edits.clear();
            self.restated = mask != 0 || !edits.is_empty();
        } else if let Some(d) = self.drag.as_deref_mut() {
            d.state_changed(mask);
        }
        let View { logic, document, slots, machine, work, items, row_edits, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        items.update(&mut cx, mask, edits);
        let known = row_edits.len();
        items.take_edits(row_edits);
        self.relayout = false;
        let View { drawing, document, items, machine, retheme, pointing, still, drag, clock, .. } = self;
        if let Some(drawing) = drawing {
            let (drawing, theme, layout) = &mut **drawing;
            layout.edit_rows(&row_edits[known..]);
            if again {
                drawing.again(document, items, theme, false);
                drawing.part_texts(items, layout, *still);
                layout.again(&mut Env { document, items, drawing, host: machine.host() });
            } else {
                let retheme = mem::take(retheme);
                drawing.prepare(document, items, theme, retheme);
                for t in pointing.reveals() {
                    drawing.reveal(t.item, t.id);
                }
                let changed: Vec<(u32, u64)> = pointing.restyled().iter().map(|t| (t.item, t.id)).collect();
                let pair = |t: Option<crate::pointer::Target>| t.map(|t| (t.item, t.id));
                let lit = pointing.lit_all().iter().map(|t| (t.item, t.id));
                drawing.restyle(document, items, theme, lit, pair(pointing.pressed()), &changed);
                drawing.raise(document, items, theme, drag.as_deref().and_then(Drag::row), clock.now);
                drawing.part_texts(items, layout, *still);
                layout.update(&mut Env { document, items, drawing, host: machine.host() }, retheme || relabel);
            }
        }
        self.settle_rows();
    }

    fn settle_rows(&mut self) {
        for _ in 0..ROW_PASSES {
            let View { logic, document, slots, machine, work, items, drawing, windows, row_edits, still, .. } = self;
            let Some(drawing) = drawing else { return };
            let (drawing, theme, layout) = &mut **drawing;
            if !layout.unsettled() {
                return;
            }
            layout.take_windows(windows);
            let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
            for w in windows.drain(..) {
                items.window(&mut cx, &w, row_edits);
            }
            drawing.again(document, items, theme, false);
            drawing.part_texts(items, layout, *still);
            layout.again(&mut Env { document, items, drawing, host: machine.host() });
        }
    }

    fn aim(&mut self) {
        let View { drawing, document, items, machine, requests, logic, slots, work, .. } = self;
        let Some(drawing) = drawing else { return };
        let (drawing, _, layout) = &mut **drawing;
        if !requests.is_empty() {
            let mut short = false;
            let mut unbuilt: Vec<Unbuilt> = Vec::new();
            let mut looked: Vec<(Rc<str>, Value, Option<Found>)> = Vec::new();
            for (place, aim, animated) in requests.drain(..) {
                let id = match place {
                    Place::Named(id) => id,
                    Place::Row(id, key) => {
                        let Aim::Edge(edge) = aim else { continue };
                        let known = looked.iter().position(|(of, k, _)| *of == id && vm::equal(k, &key));
                        let nth = known.unwrap_or_else(|| {
                            let env = Env { document, items, drawing, host: machine.host() };
                            let inside = layout.find(&env, &id);
                            let mut cx =
                                Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
                            let mut unread = ROWS_READ_FOR_A_KEY;
                            let found = inside.and_then(|e| {
                                items.loops_in(e).into_iter().find_map(|at| {
                                    if items.lazy(at).is_some() {
                                        let row = items.row_with_key(&mut cx, at, &key, &mut unread)?;
                                        return layout.shows_row(at, row).then_some(Found::Listed(at, row));
                                    }
                                    items.rows_with_key(at, &key).find_map(|row| {
                                        let mut views = items.views_of(document, row);
                                        views.retain(|&e| layout.shows(e));
                                        (!views.is_empty()).then_some(Found::Shown(views))
                                    })
                                })
                            });
                            looked.push((id, key, found));
                            looked.len() - 1
                        });
                        let scroll = match &looked[nth].2 {
                            Some(Found::Listed(at, row)) => layout.scroll_at(*at, &Aim::Row(*row, edge), animated),
                            Some(Found::Shown(views)) => layout.scroll_to_views(views, &edge, animated),
                            None => None,
                        };
                        unbuilt.retain(|late| Some(late.scroll) != scroll);
                        short |= scroll.is_some_and(|s| layout.short_of_rows(s));
                        continue;
                    }
                    Place::Ordered(order) => {
                        let scroll = layout.landmark(order).and_then(|e| layout.scroll_at(e, &aim, animated));
                        unbuilt.retain(|late| Some(late.scroll) != scroll);
                        short |= scroll.is_some_and(|s| layout.short_of_rows(s));
                        continue;
                    }
                    Place::Scroll(id) => {
                        let scroll = layout.scroll_item(id).and_then(|e| layout.scroll_at(e, &aim, animated));
                        unbuilt.retain(|late| Some(late.scroll) != scroll);
                        short |= scroll.is_some_and(|s| layout.short_of_rows(s));
                        continue;
                    }
                    Place::Item(item, id) => {
                        if items.has(item) && items.id(item) == id {
                            let mut scroll = layout.scroll_at(item, &aim, animated);
                            while let Some(s) = scroll {
                                unbuilt.retain(|late| late.scroll != s);
                                short |= layout.short_of_rows(s);
                                scroll = layout.scroll_around(s);
                            }
                        }
                        continue;
                    }
                };
                let env = Env { document, items, drawing, host: machine.host() };
                let mut scroll = layout.scroll_to(&env, &id, &aim, animated);
                unbuilt.retain(|late| Some(late.scroll) != scroll);
                let in_row = |row: u64, kind: NodeKind| match &aim {
                    Aim::Edge(edge) => Some(Aim::Row(row, edge.clone())),
                    Aim::Offset(offset) if !kind.is_scroll() => Some(Aim::Inside(0, row, *offset)),
                    _ => None,
                };
                if scroll.is_none() && matches!(aim, Aim::Edge(_) | Aim::Offset(_)) {
                    let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
                    if let Some((list, row, kind)) = items.find_row(&mut cx, &id)
                        && let Some(to_row) = in_row(row, kind)
                    {
                        scroll = layout.scroll_at(list, &to_row, animated);
                        unbuilt.retain(|late| Some(late.scroll) != scroll);
                        if let Some(scroll) = scroll.filter(|_| !kind.is_scroll()) {
                            unbuilt.push(Unbuilt { scroll, list, row, id, aim, animated });
                        }
                    }
                }
                if let Some(scroll) = scroll {
                    short |= layout.short_of_rows(scroll);
                }
            }
            let mut env = Env { document, items, drawing, host: machine.host() };
            if short || !unbuilt.is_empty() {
                layout.again(&mut env);
                self.settle_rows();
                self.aim_again(unbuilt);
            }
            if let Some(drawing) = &mut self.drawing {
                drawing.2.stop_settling();
            }
        }
        let View { drawing, moves, events, drag, .. } = self;
        let Some(drawing) = drawing else { return };
        let layout = &mut drawing.2;
        layout.take_moves(moves);
        for m in moves.drain(..) {
            if let Some(d) = drag.as_deref_mut() {
                d.sent_to_scroll(m.id);
            }
            events.retain(|e| !matches!(e, Event::Scroll { id, .. } if *id == m.id));
            events.push_back(Event::Scroll { id: m.id, to: m.to, motion: m.motion });
        }
    }

    fn aim_again(&mut self, unbuilt: Vec<Unbuilt>) {
        for Unbuilt { scroll, list, row, id, aim, animated } in unbuilt {
            let by_id = |env: &Env, layout: &mut Layout| layout.scroll_to(env, &id, &aim, animated);
            let moved = self.scroll_and_settle(by_id);
            let Aim::Offset(offset) = aim else { continue };
            if offset == 0.0 || moved == Some(scroll) {
                continue;
            }
            self.scroll_and_settle(|_, layout| layout.scroll_at(list, &Aim::Inside(0, row, 0.0), animated));
            if moved.is_none() && self.scroll_and_settle(by_id).is_none() {
                self.scroll_and_settle(|_, layout| layout.scroll_at(list, &Aim::Inside(0, row, offset), animated));
            }
        }
    }

    fn scroll_and_settle(&mut self, scroll: impl FnOnce(&Env, &mut Layout) -> Option<u32>) -> Option<u32> {
        let View { drawing, document, items, machine, .. } = self;
        let (drawing, _, layout) = &mut **drawing.as_mut()?;
        let mut env = Env { document, items, drawing, host: machine.host() };
        let scroll = scroll(&env, layout)?;
        if layout.short_of_rows(scroll) {
            layout.again(&mut env);
            self.settle_rows();
        }
        Some(scroll)
    }

    fn page_back(&mut self) -> bool {
        let Some(drawing) = &mut self.drawing else { return false };
        drawing.2.take_bounced(&mut self.bounced);
        if self.bounced.is_empty() {
            return false;
        }
        let mut ran = false;
        for (item, page) in mem::take(&mut self.bounced) {
            let node = &self.document.nodes[self.items.node(item) as usize];
            if let Some(PropValue::Action(action)) = node.prop(PropKey::OnPage) {
                let action = *action as u32;
                let scope = self.items.scope(item).to_vec();
                self.perform(action, item, &scope, &[Value::Double(page as f64), Value::Bool(true)]);
                ran = true;
            }
        }
        ran
    }

    fn publish(&mut self, scrolled: Option<u32>, guarded: bool) -> bool {
        let now = self.clock.now;
        let View { drawing, document, items, slots, dirty, changed, fresh, published, watch, .. } = self;
        let Some(drawing) = drawing else { return false };
        let layout = &drawing.2;
        if layout.listed().is_empty() {
            return false;
        }
        let mut state = State { slots, dirty, changed, fresh, watch };
        let mut wrote_any = false;
        let mut runs = Vec::new();
        for &item in layout.listed() {
            if scrolled.is_some_and(|s| s != item) || !layout.is_shown(item) {
                continue;
            }
            let (scroll_slot, geometry_slot) = layout.slots(item);
            let mut wrote = false;
            if scroll_slot != NONE {
                wrote |= state.set(scroll_slot as usize, layout.offset_value(item));
            }
            if geometry_slot != NONE {
                let value = layout.geometry(item);
                let id = items.id(item);
                let at = match published.iter().position(|p| p.item == item && p.id == id) {
                    Some(at) => at,
                    None => {
                        published.push(Published { item, id, value: Value::Null, previous: Value::Null, at: 0.0 });
                        published.len() - 1
                    }
                };
                let p = &mut published[at];
                let bounced = guarded && value == p.previous && now - p.at < OSCILLATION;
                if value != p.value && !bounced {
                    p.previous = mem::replace(&mut p.value, value.clone());
                    p.at = now;
                    wrote |= state.set(geometry_slot as usize, value);
                }
            }
            if !wrote {
                continue;
            }
            wrote_any = true;
            let node = &document.nodes[items.node(item) as usize];
            if let Some(PropValue::Action(action)) = node.prop(PropKey::OnChange) {
                let value = if node.kind.is_scroll() { layout.offset_value(item) } else { layout.geometry(item) };
                runs.push((*action as u32, item, value));
            }
        }
        if published.len() > 2 * layout.listed().len() + 8 {
            published.retain(|p| layout.is_shown(p.item) && items.id(p.item) == p.id);
        }
        for (action, item, value) in runs {
            let scope = self.items.scope(item).to_vec();
            self.perform(action, item, &scope, &[value]);
        }
        wrote_any
    }

    pub fn scrolled(&mut self, id: u64, at: f64, rest: f64) -> bool {
        let glides = self.drag.as_deref().and_then(Drag::gliding) == Some(id);
        let Some(drawing) = &mut self.drawing else { return false };
        let layout = &mut drawing.2;
        let Some((item, paged)) = layout.scrolled(id, at, rest, glides) else { return false };
        let selected = layout.selected(item);
        let node = &self.document.nodes[self.items.node(item) as usize];
        let on_page = match node.prop(PropKey::OnPage) {
            Some(PropValue::Action(a)) => Some(*a as u32),
            _ => None,
        };
        let binding = self.binding(item);
        let on_change = match node.prop(PropKey::OnChange) {
            Some(PropValue::Action(a)) => Some(*a as u32),
            _ => None,
        };
        let scope = self.items.scope(item).to_vec();
        match paged {
            Some(Paged::Settling(page)) => {
                if page != selected {
                    if let Some(slot) = binding {
                        self.set(slot, Value::Int(page));
                    } else if let Some(action) = on_change {
                        self.perform(action, item, &scope, &[Value::Int(page)]);
                    }
                }
                if let Some(action) = on_page {
                    self.perform(action, item, &scope, &[Value::Double(page as f64), Value::Bool(true)]);
                }
            }
            Some(Paged::Moving(position)) => {
                if let Some(action) = on_page {
                    self.perform(action, item, &scope, &[Value::Double(position), Value::Bool(false)]);
                }
            }
            None => {}
        }
        self.publish(Some(item), false);
        self.load_more(Some(item));
        self.recheck();
        if self.drawing.as_ref().is_some_and(|d| d.2.short_of_rows(item)) {
            self.relayout = true;
        }
        if let Some(d) = self.drag.as_deref_mut() {
            d.scrolled(id, (at - rest).abs() < 0.5);
        }
        true
    }

    pub fn set_theme(&mut self, theme: Theme) {
        if let Some(slot) = self.direction_slot
            && (theme.right_to_left || matches!(self.slots[slot], Value::Bool(true)))
        {
            if self.items.built() {
                self.set(slot, Value::Bool(theme.right_to_left));
            } else {
                self.slots[slot] = Value::Bool(theme.right_to_left);
            }
        }
        self.pointing.set_gestures(
            theme.hold_time,
            theme.drag_distance,
            theme.hover_keeps_press,
            theme.hover_includes_parents,
        );
        let reduced = theme.less_motion;
        let halves_up = theme.halves_up;
        let was = self.drawing.as_ref().is_some_and(|d| d.1.less_motion);
        match &mut self.drawing {
            Some(drawing) => {
                drawing.1 = theme;
                self.retheme = true;
                self.still = true;
            }
            None => {
                let mut layout = Layout::new();
                let mut drawing = Drawing::over(self.logic.moves_rows, self.logic.has_split_rows);
                if let Some((width, height, scale)) = self.size {
                    layout.resize(width, height, scale);
                    drawing.rescale(scale);
                }
                self.drawing = Some(Box::new((drawing, theme, layout)));
                self.items.defer();
                if self.items.built_eagerly() {
                    let View { logic, document, slots, machine, work, items, .. } = self;
                    let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
                    items.build(&mut cx);
                }
            }
        }
        if self.halves_up != halves_up {
            self.halves_up = halves_up;
            if let Some((width, height, scale)) = self.size {
                self.resize(width, height, scale);
            }
        }
        if was != reduced && self.clock.started {
            for source in 0..self.document.sources.len() {
                if self.reduces(source) {
                    self.deliver_to(source, Value::Bool(reduced));
                }
            }
        }
    }

    pub fn resize(&mut self, width: f64, height: f64, scale: f64) {
        self.size = Some((width, height, scale));
        let halves_up = self.halves_up;
        if let Some(slot) = self.scale_slot {
            let scale = if scale > 0.0 && scale.is_finite() { scale } else { 1.0 };
            let built = self.items.built();
            let values = std::iter::once((slot, scale)).chain(
                self.length_slots.iter().map(|&(slot, points)| (slot, crate::layout::whole(points, scale, halves_up))),
            );
            for (slot, value) in values.collect::<Vec<_>>() {
                if built {
                    self.set(slot, Value::Double(value));
                } else {
                    self.slots[slot] = Value::Double(value);
                }
            }
            if !built && self.has_begun() {
                self.build_items_now();
            }
        }
        if let Some(drawing) = &mut self.drawing {
            drawing.0.round_halves(halves_up);
            self.retheme |= drawing.0.rescale(scale);
            if drawing.2.round_halves(halves_up) {
                self.relayout = true;
                self.still = true;
                self.retheme = true;
            }
        }
        if let Some(drawing) = &mut self.drawing
            && drawing.2.resize(width, height, scale)
        {
            self.relayout = true;
            self.still = true;
        }
    }

    pub fn animations(&self) -> &Animations {
        &self.animations
    }

    pub fn layout(&self) -> Option<&Layout> {
        self.drawing.as_deref().map(|d| &d.2)
    }

    pub fn drawing(&self) -> Option<&Drawing> {
        self.drawing.as_deref().map(|d| &d.0)
    }

    pub fn theme(&self) -> Option<&Theme> {
        self.drawing.as_deref().map(|d| &d.1)
    }

    pub fn items(&self) -> &Items {
        &self.items
    }

    pub fn work(&self) -> Work {
        let (described, (measured, texts)) =
            self.drawing.as_deref().map_or((0, (0, 0)), |d| (d.0.described(), d.2.measured()));
        Work { described, measured, texts, rows: self.items.prepared() }
    }

    pub fn build_items(&mut self) -> Items {
        let mut fresh = Items::new();
        if self.drawing.is_some() {
            fresh.defer();
        }
        let View { logic, document, slots, machine, work, items, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        fresh.build(&mut cx);
        fresh.rows_like(&mut cx, items);
        fresh
    }

    pub fn tap(&mut self, id: &str) -> bool {
        let mut stack = vec![self.items.root()];
        while let Some(item) = stack.pop() {
            let found = self.items.value_of(&self.document, item, PropKey::Id).is_some_and(|v| v.as_str() == Some(id));
            if found {
                let node = &self.document.nodes[self.items.node(item) as usize];
                let Some(PropValue::Action(action)) = node.prop(PropKey::OnTap) else { return false };
                let scope = self.items.scope(item).to_vec();
                self.perform(*action as u32, item, &scope, &[]);
                return true;
            }
            stack.extend(self.items.children(item).iter().rev());
        }
        false
    }

    pub fn take_shown_animation(&mut self) -> f64 {
        mem::take(&mut self.animated)
    }

    pub fn take_animation(&mut self) -> f64 {
        mem::take(&mut self.animated).max(mem::take(&mut self.animation))
    }

    fn deliver_to(&mut self, source: usize, value: Value) {
        let slot = self.document.sources[source].slot as usize;
        let changes = self.document.extra.as_ref().map_or(&[][..], |e| &e.changes);
        let count = changes.len();
        let is_taken = changes.iter().any(|c| c.source as usize == source && c.takes_values);
        let values = is_taken.then(|| [self.slots[slot].clone(), value.clone()]);
        if !self.set(slot, value) {
            return;
        }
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

    fn start_sources(&mut self) {
        self.subscriptions = self.document.sources.iter().map(|_| Subscription::default()).collect();
        for source in 0..self.document.sources.len() {
            let args = self.arguments(source);
            self.subscribe(source, args, None);
        }
    }

    fn arguments(&mut self, source: usize) -> Vec<Value> {
        let View { logic, document, slots, machine, work, .. } = self;
        document.sources[source]
            .args
            .iter()
            .map(|&a| machine.eval(&logic.program, &document.exprs, a as usize, slots, &[], work))
            .collect()
    }

    fn subscribe(&mut self, source: usize, args: Vec<Value>, previous: Option<Vec<Value>>) {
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
            self.subscribed += 1;
            let id = self.subscribed;
            self.subscriptions[source].id = id;
            let function = self.document.sources[source].function as u32;
            let args = self.subscriptions[source].args.clone();
            if let Some(value) = self.machine.host().subscribe(id, function, &args) {
                self.deliver_to(source, value);
            }
        }
        if let Some((after, interval)) = start.every {
            self.clock.add_source(source as u32, &self.subscriptions[source].running, after, interval);
        }
    }

    fn reduces(&self, source: usize) -> bool {
        let function = self.document.sources[source].function as usize;
        self.document.functions.get(function).is_some_and(|f| &**f == "motion.reduced")
    }

    fn refresh(&mut self) {
        if !self.clock.started {
            return;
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
                let args = self.arguments(source);
                if args == self.subscriptions[source].args {
                    continue;
                }
                self.unsubscribe(source);
                let previous = mem::take(&mut self.subscriptions[source].args);
                self.subscribe(source, args, Some(previous));
            }
            pass += 1;
        }
        self.fresh.fill(0);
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
        self.run_at(body, None);
    }

    fn run_at(&mut self, start: u32, mut key: Option<Key>) {
        let View {
            logic,
            document,
            slots,
            dirty,
            changed,
            animation,
            curve: given,
            events,
            names,
            machine,
            locals,
            frames,
            marks,
            work,
            clock,
            fresh,
            awaits,
            cancelled,
            drawing,
            requests,
            passed,
            focus,
            watch,
            ..
        } = self;
        let handlers = &logic.handlers;
        let (program, exprs) = (&logic.program, &document.exprs[..]);
        let mut state = State { slots, dirty, changed, fresh, watch };
        let (mut pc, mut base, mut mark, mut depth) = (start, 0usize, 0usize, 0usize);
        let mut steps = 0i64;
        let mut looped = NONE;
        frames.clear();
        marks.clear();
        macro_rules! eval {
            ($e:expr) => {
                machine.eval(program, exprs, $e as usize, state.slots, &locals[base..], work)
            };
        }
        macro_rules! step {
            () => {
                steps += 1;
                if steps > ACTION_STEPS {
                    break;
                }
            };
        }
        macro_rules! jump {
            ($action:expr) => {
                step!();
                step!();
                let Some(&to) = handlers.actions.get($action as usize) else { break };
                marks.truncate(mark);
                pc = to;
            };
        }
        macro_rules! check {
            ($place:expr, $slot:expr, $index:expr) => {
                if $place != NONE
                    && let Some(items) = vm::outside(&state.slots[$slot as usize], $index)
                {
                    machine.host().failed($place, Failure::Outside { index: $index, items });
                }
            };
        }
        macro_rules! leave {
            () => {
                awaits.release(key.take());
                let Some(frame) = frames.pop() else { break };
                key = frame.key;
                depth -= 1;
                locals.truncate(base);
                marks.truncate(mark);
                pc = frame.pc;
                base = frame.base as usize;
                mark = frame.marks as usize;
            };
        }
        loop {
            let ins = handlers.code[pc as usize];
            pc += 1;
            match ins {
                Ins::Set { slot, expr } => {
                    step!();
                    let v = eval!(expr);
                    state.set(slot as usize, v);
                }
                Ins::Append { slot, expr } => {
                    step!();
                    if state.slots[slot as usize].as_list().is_some_and(|l| l.len() >= COLLECTION_ITEMS) {
                        continue;
                    }
                    let v = eval!(expr);
                    state.append(slot as usize, v);
                }
                Ins::Remove { slot, index } => {
                    step!();
                    let i = eval!(index);
                    state.remove(slot as usize, &i);
                }
                Ins::Toggle { slot } => {
                    step!();
                    let v = Value::Bool(!state.slots[slot as usize].is_truthy());
                    state.set(slot as usize, v);
                }
                Ins::SetField { slot, index, field, expr, place } => {
                    step!();
                    let v = eval!(expr);
                    let i = eval!(index);
                    check!(place, slot, &i);
                    state.set_field(slot as usize, &i, &handlers.names[field as usize], v);
                }
                Ins::SetIndex { slot, index, expr, place } => {
                    step!();
                    let v = eval!(expr);
                    let i = eval!(index);
                    check!(place, slot, &i);
                    state.set_index(slot as usize, &i, v);
                }
                Ins::SetLocal { local, expr } => {
                    step!();
                    let v = eval!(expr);
                    let at = local as usize;
                    if at < ACTION_LOCALS {
                        if base + at < locals.len() {
                            locals[base + at] = v;
                        } else {
                            locals.resize(base + at, Value::Null);
                            locals.push(v);
                        }
                    }
                }
                Ins::Bind { expr } => {
                    step!();
                    if locals.len() - base >= ACTION_LOCALS {
                        break;
                    }
                    let v = eval!(expr);
                    locals.push(v);
                }
                Ins::If { cond, otherwise } => {
                    step!();
                    if !eval!(cond).is_truthy() {
                        pc = otherwise;
                    }
                }
                Ins::Animate { duration, curve } => {
                    step!();
                    let mut seconds = f64::from(duration) / 1000.0;
                    let mut moves = None;
                    if curve != NONE {
                        let value = eval!(curve);
                        let is_time = matches!(value, Value::Int(_) | Value::Double(_));
                        let curve = Curve::parse(&value);
                        seconds = curve.map_or(0.0, |c| c.delay + c.duration);
                        moves = curve.filter(|_| !is_time);
                    }
                    if seconds > 0.0 && seconds >= *animation {
                        *animation = seconds;
                        *given = moves.map(Box::new);
                    }
                }
                Ins::Open => marks.push(locals.len() as u32),
                Ins::Close => {
                    if let Some(m) = marks.pop() {
                        locals.truncate(m as usize);
                    }
                }
                Ins::Goto { to } => pc = to,
                Ins::Emit { name, handler, args, count } => {
                    step!();
                    let mut values = Vec::with_capacity(count as usize);
                    for &a in &handlers.args[args as usize..(args + count) as usize] {
                        values.push(eval!(a));
                    }
                    if handler == NONE {
                        state.report(document, events);
                        events.push_back(Event::Named { name: names[name as usize].clone(), args: values });
                    } else if depth < HANDLER_DEPTH {
                        let entry = handlers.entries[handler as usize];
                        let Some(&to) = handlers.actions.get(entry.action as usize) else { continue };
                        let own = match handlers.overlap[entry.action as usize] {
                            Overlap::Together => None,
                            Overlap::Exclusive => {
                                let here = Here::of_handler(entry.action);
                                if awaits.running_at(&here, |_, _| true).is_some() {
                                    continue;
                                }
                                Some(awaits.start(here))
                            }
                            Overlap::Latest => {
                                let here = Here::of_handler(entry.action);
                                Some(start_latest(awaits, clock, events, cancelled, here, |_, _| true))
                            }
                        };
                        frames.push(Frame {
                            pc,
                            base: base as u32,
                            marks: mark as u32,
                            inline: false,
                            key: key.take(),
                        });
                        key = own;
                        depth += 1;
                        base = locals.len();
                        mark = marks.len();
                        let count = entry.parameters as usize;
                        values.truncate(count);
                        values.resize(count, Value::Null);
                        locals.extend(values);
                        pc = to;
                    }
                }
                Ins::Host { function, args, count } => {
                    step!();
                    let mut values = Vec::with_capacity(count as usize);
                    for &a in &handlers.args[args as usize..(args + count) as usize] {
                        values.push(eval!(a));
                    }
                    if function == handlers.cancel_awaits {
                        while let Some(w) = awaits.waiting.first() {
                            let id = w.id;
                            cancel_calls(awaits, clock, events, id, cancelled);
                            let w = awaits.take_waiting(id);
                            awaits.release(w.and_then(|w| w.key));
                        }
                    } else if function == handlers.pass {
                        *passed = true;
                    } else if function == handlers.focus {
                        if let Some(name) = values.first().map(Value::text) {
                            focus.wanted = Some(Wanted::Item(name.into(), values[1..].to_vec()));
                        }
                    } else if function == handlers.return_focus {
                        focus.wanted = Some(Wanted::Back);
                    } else if drawing.is_some() && logic.scroll.contains(&function) {
                        requests.extend(if function == logic.scroll[2] {
                            row_request(&values)
                        } else {
                            scroll_request(function == logic.scroll[0], &values)
                        });
                    } else {
                        state.report(document, events);
                        events.push_back(Event::Call { function, args: values });
                    }
                }
                Ins::Jump { action } => {
                    jump!(action);
                }
                Ins::Loop { action, place } => {
                    jump!(action);
                    looped = place;
                }
                Ins::Timer { kind, key, delay, target, end } => {
                    step!();
                    let seconds = eval!(delay).as_double();
                    let name = if key == NONE { None } else { eval!(key).as_str().map(Rc::<str>::from) };
                    let named = key == NONE || name.as_ref().is_some_and(|n| n.len() <= MAX_KEY_BYTES);
                    let scheduled = match seconds {
                        Some(seconds) if named => clock.schedule(kind, name, seconds),
                        _ => Scheduled::Rejected,
                    };
                    let handle = match scheduled {
                        Scheduled::Handle(h) => {
                            if let Some(timer) = clock.timer(h) {
                                timer.body = pc;
                                timer.target = target;
                                timer.locals.extend_from_slice(&locals[base..]);
                            }
                            handle_text(h)
                        }
                        Scheduled::Rejected => Value::Null,
                        Scheduled::Suppressed => {
                            if target == Target::Bind {
                                locals.push(Value::Null);
                            }
                            pc = end;
                            continue;
                        }
                    };
                    match target {
                        Target::State(s) => {
                            state.set(s as usize, handle.clone());
                        }
                        Target::Bind => locals.push(handle.clone()),
                        Target::Local(l) => {
                            if let Some(local) = locals.get_mut(base + l as usize) {
                                *local = handle.clone();
                            }
                        }
                        Target::Discard => {}
                    }
                    if kind == TimerKind::Throttle && !handle.is_null() {
                        frames.push(Frame { pc: end, base: base as u32, marks: mark as u32, inline: true, key: None });
                        mark = marks.len();
                    } else {
                        pc = end;
                    }
                }
                Ins::CancelTimer { expr } => {
                    step!();
                    let handle = eval!(expr);
                    clock.cancel_value(&handle);
                }
                Ins::Await { at } => {
                    step!();
                    if key.is_some_and(|k| !awaits.is_running(k)) {
                        leave!();
                        continue;
                    }
                    let plan = handlers.awaits[at as usize];
                    let branches = &handlers.branches[plan.branches as usize..(plan.branches + plan.count) as usize];
                    let mut arguments = Vec::with_capacity(branches.len());
                    for b in branches {
                        let mut values = Vec::with_capacity(b.count as usize);
                        for &a in &handlers.args[b.args as usize..(b.args + b.count) as usize] {
                            values.push(eval!(a));
                        }
                        arguments.push(values);
                    }
                    let asks_app = branches.iter().any(|b| b.function != handlers.sleep);
                    let fallback = Some(if asks_app && !plan.waits { DEFAULT_TIMEOUT } else { f64::INFINITY });
                    let seconds = if plan.timeout == NONE {
                        fallback
                    } else {
                        let t = eval!(plan.timeout);
                        if t.is_null() {
                            fallback
                        } else {
                            t.as_double().filter(|d| d.is_finite() && *d > 0.0).map(|d| d.min(MAX_TIMEOUT))
                        }
                    };
                    let failure = match seconds {
                        None => Some("timeout"),
                        Some(_) if branches.is_empty() || awaits.calls.len() + branches.len() > MAX_CALLS => {
                            Some("limit")
                        }
                        Some(_) => None,
                    };
                    if let Some(message) = failure {
                        if plan.on_error == NONE {
                            let function = branches.first().map_or(NONE, |b| b.function);
                            events.push_back(Event::Failed { function, error: Value::string(message) });
                            leave!();
                            continue;
                        }
                        let mut own = locals.split_off(base);
                        set_local(&mut own, plan.catch, Value::string(message));
                        locals.append(&mut own);
                        step!();
                        let Some(&to) = handlers.actions.get(plan.on_error as usize) else { break };
                        marks.truncate(mark);
                        pc = to;
                        continue;
                    }
                    let count = branches.len();
                    let id = awaits.wait(Waiting {
                        id: 0,
                        locals: locals[base..].to_vec(),
                        result: plan.result,
                        resume: plan.resume,
                        catch: plan.catch,
                        on_error: plan.on_error,
                        key: key.take(),
                        group: plan.group,
                        results: if plan.group == Group::All { vec![Value::Null; count] } else { Vec::new() },
                        remaining: count,
                        function: branches.first().map_or(NONE, |b| b.function),
                    });
                    state.report(document, events);
                    for (branch, (b, args)) in branches.iter().zip(arguments).enumerate() {
                        let sleep = b.function == handlers.sleep;
                        let call = awaits.call(id, branch, b.function, sleep);
                        if sleep {
                            let ms = args.first().and_then(Value::as_double).filter(|d| d.is_finite()).unwrap_or(0.0);
                            clock.add_once(ms.clamp(0.0, MAX_SLEEP_MS) / 1000.0, Due::Sleep(call));
                        } else {
                            events.push_back(Event::Await { call, function: b.function, args });
                        }
                    }
                    if let Some(seconds) = seconds.filter(|s| s.is_finite()) {
                        clock.add_once(seconds, Due::Timeout(id));
                    }
                    leave!();
                }
                Ins::End => {
                    if let Some(frame) = frames.pop_if(|f| f.inline) {
                        marks.truncate(mark);
                        pc = frame.pc;
                        mark = frame.marks as usize;
                        continue;
                    }
                    leave!();
                }
            }
        }
        if steps > ACTION_STEPS && looped != NONE {
            machine.host().failed(looped, Failure::OutOfSteps { limit: ACTION_STEPS });
        }
        awaits.release(key);
        for frame in frames.iter() {
            awaits.release(frame.key);
        }
        locals.clear();
        frames.clear();
        marks.clear();
    }
}

#[inline(never)]
fn start_latest(
    awaits: &mut Awaits,
    clock: &mut Clock,
    events: &mut VecDeque<Event>,
    out: &mut Vec<Call>,
    here: Here,
    is_built: impl Fn(u32, u64) -> bool,
) -> Key {
    let earlier = awaits.running_at(&here, is_built);
    awaits.release(earlier);
    if let Some(id) = awaits.waiting.iter().find(|w| earlier.is_some() && w.key == earlier).map(|w| w.id) {
        cancel_calls(awaits, clock, events, id, out);
        awaits.take_waiting(id);
    }
    awaits.start(here)
}

fn cancel_calls(
    awaits: &mut Awaits,
    clock: &mut Clock,
    events: &mut VecDeque<Event>,
    waiting: u64,
    out: &mut Vec<Call>,
) {
    awaits.calls_of(waiting, out);
    for c in out.iter() {
        if c.sleep {
            clock.drop_entry(Due::Sleep(c.id));
        } else {
            events.push_back(Event::Cancel { call: c.id, function: c.function });
        }
    }
    clock.drop_entry(Due::Timeout(waiting));
}
