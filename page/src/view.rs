use std::cell::OnceCell;
use std::collections::VecDeque;
use std::mem;
use std::rc::Rc;
use std::sync::Arc;

use crate::awaits::{Awaits, Call, Key};
use crate::curve::Curve;
use crate::document::Node;
use crate::drawing::Drawing;
use crate::handlers::{Handlers, NONE};
use crate::host::{Host, NoHost};
use crate::items::{Cx, Items, Plans, RowEdit};
use crate::layout::{Aim, Geometry, Layout, Motion, Move, Window};
use crate::library::Environment;
use crate::limits::APP_EXPRESSION_STEPS;
use crate::look::Theme;
use crate::machine::{Machine, Program};
use crate::motion::{Animations, Plays};
use crate::numbers::{Counter, Numbers};
use crate::pointer::{Pointing, Run};
use crate::time::{self, Clock, SourcePlans, Subscription};
use crate::{Document, PropKey, Value};
use drag::Drag;
pub use flights::{Comer, Crossing, Goer};
use focus::Focus;
use gates::Gates;
use lists::Lists;
use radios::has_radios;
use reorder::has_one_view;
use start::Beginning;
use state::State;
use watch::Watch;

mod act;
mod actions;
mod clock;
mod drag;
mod flights;
mod focus;
mod gates;
mod input;
mod instance;
mod lists;
mod radios;
mod reload;
mod reorder;
mod rows;
mod sections;
mod spoken;
mod start;
mod state;
mod surface;
mod update;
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
    value: Option<Geometry>,
    previous: Option<Geometry>,
    at: f64,
    is_measured: bool,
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
    dirty: Vec<u8>,
    long_lists: Vec<rows::LongIn>,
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
    awaits: Awaits,
    cancelled: Vec<Call>,
    relabel: bool,
    asks_again: bool,
    remeasure: bool,
    reword: bool,
    renew: bool,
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
    plays: Plays,
    recolors: bool,
    restated: bool,
    is_laid: bool,
    scale_slot: Option<usize>,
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
    has_matched: OnceCell<bool>,
    focus: Focus,
    lists: Lists,
    watch: Option<Box<Watch>>,
    moving: Option<Key>,
    drag: Option<Box<Drag>>,
    start: Option<Box<Beginning>>,
    inside: Option<Box<instance::Inside>>,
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

impl View {
    pub fn new(logic: Arc<Logic>, document: Document) -> View {
        View::with_host(logic, document, Box::new(NoHost))
    }

    pub fn with_host(logic: Arc<Logic>, document: Document, host: Box<dyn Host>) -> View {
        let slots = first_values(&document);
        View::open(logic, document, host, Items::new(), slots)
    }

    pub fn drawn(logic: Arc<Logic>, document: Document, host: Box<dyn Host>, theme: Theme) -> View {
        View::open_drawn(Items::new(), logic, document, host, theme)
    }

    pub fn counted(counter: Counter, logic: Arc<Logic>, document: Document, host: Box<dyn Host>, theme: Theme) -> View {
        let mut items = Items::numbered(Numbers::Shared(counter));
        items.stop_at_mistakes();
        View::open_drawn(items, logic, document, host, theme)
    }

    fn open_drawn(mut items: Items, logic: Arc<Logic>, document: Document, host: Box<dyn Host>, theme: Theme) -> View {
        items.defer();
        let slots = first_values(&document);
        let mut view = View::open(logic, document, host, items, slots);
        view.set_theme(theme);
        view
    }

    fn open(logic: Arc<Logic>, document: Document, host: Box<dyn Host>, items: Items, slots: Vec<Value>) -> View {
        let mut machine = Machine::new(&logic.program);
        machine.allow(APP_EXPRESSION_STEPS);
        machine.set_host(Box::new(Environment::new(&document, host, items.stops())));
        let names = logic.handlers.names.iter().map(|n| Rc::from(&**n)).collect();
        let mut view = View {
            dirty: vec![0; slots.len()],
            long_lists: Vec::new(),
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
            awaits: Awaits::default(),
            cancelled: Vec::new(),
            relabel: false,
            asks_again: false,
            remeasure: false,
            reword: false,
            renew: false,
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
            plays: Plays::Everything,
            recolors: false,
            restated: false,
            is_laid: false,
            scale_slot: document.state.iter().position(|s| &*s.name == SCALE_SLOT),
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
            has_matched: OnceCell::new(),
            takes_tab: document.meta.get("takesTab").is_some_and(Value::is_truthy),
            focus: Focus::default(),
            lists: Lists::default(),
            watch: None,
            moving: None,
            drag: None,
            start: Beginning::of(&document),
            inside: None,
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
        self.relayout |= self.items.is_failing();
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

    pub fn take_shown_animation(&mut self) -> f64 {
        mem::take(&mut self.animated)
    }

    pub fn take_animation(&mut self) -> f64 {
        mem::take(&mut self.animated).max(mem::take(&mut self.animation))
    }
}
