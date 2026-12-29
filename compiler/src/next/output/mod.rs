mod actions;
mod ahead;
mod calls;
mod controls;
mod declared;
mod events;
mod expressions;
mod faults;
mod follows;
mod functions;
mod instances;
mod library;
mod looks;
mod made;
mod measure;
mod modifiers;
mod own_rows;
mod page;
mod rows;
mod scope;
mod spans;
mod surroundings;
mod views;
mod waits;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use loom_page::{Action, Document, Expr, Extra, Handler, Instr, Node, NodeKind, Source, StateSlot, Value, limits};

use super::checked::{self, ComponentId, FunctionId, LocalId, Page, View};
use super::files::Files;
use super::mistake::Mistake;
use super::place::Place;
use events::Rows;
use scope::Scope;

const MOST_VIEWS: usize = 200_000;
const DEEPEST_VIEW: usize = 128;
const MOST_GIVEN: usize = 200;
const MOST_HANDLERS: usize = 256;
const MOST_SOURCES: usize = 64;
const MOST_CHANGES: usize = 256;
const MOST_STATES: usize = 4096;
const MOST_APP_FUNCTIONS: usize = 1024;
const MOST_PROPERTIES: usize = 64;
const MOST_PARAMETERS: usize = 16;
const MOST_LOCALS: i32 = limits::ACTION_LOCALS as i32;

type Result<T> = std::result::Result<T, Box<Mistake>>;

pub fn document(checked: &Page, files: &Files, mistakes: &mut Vec<Mistake>) -> Option<Document> {
    let handed = surroundings::with_values_handed_down(checked);
    let page = handed.as_ref().unwrap_or(checked);
    let ahead = ahead::with_calls_ahead(page);
    match Writer::new(ahead.as_ref().unwrap_or(page), files).document() {
        Ok(document) => rows::are_built_as_they_show(checked, mistakes).then_some(document),
        Err(mistake) => {
            mistakes.push(*mistake);
            None
        }
    }
}

struct Writer<'a> {
    page: &'a Page,
    opened: ComponentId,
    bodies: HashMap<(ComponentId, bool), (i32, bool)>,
    bodies_alone: HashMap<usize, i32>,
    needed: Vec<i32>,
    first: Vec<loom_page::FirstValue>,
    components: Vec<loom_page::Component>,
    body_places: Vec<Place>,
    is_in_body: bool,
    inside_bodies: HashSet<i32>,
    functions_inside: Vec<i32>,
    counts: measure::Counts,
    kinds: functions::Kinds,
    exprs: Vec<Expr>,
    known_exprs: HashMap<Vec<Instr>, i32>,
    faults: faults::Faults,
    is_deep: bool,
    constants: Vec<Option<Value>>,
    lets: HashMap<LocalId, follows::Follower<'a>>,
    known_functions: HashMap<(FunctionId, Vec<LocalId>, bool), i32>,
    open_functions: Vec<i32>,
    page_s_names: Scope<'a>,
    depth: usize,
    visited: usize,
    levels: usize,
    deepest: (usize, Place),
    using: Option<&'a checked::Use>,
    nested: usize,
    emitted: usize,
    reads_environment: bool,
    listed: Vec<(LocalId, usize)>,
    lists: Vec<(*const checked::For<View>, usize, i32)>,
    known_rows: HashMap<usize, Rows>,
    written: usize,
    at: Place,
    known_closed: HashMap<(i32, i32), bool>,
    lengths: Vec<usize>,
    shown_states: i32,
    hidden: Vec<StateSlot>,
    declared: declared::Types,
    sources: Vec<Source>,
    structural: Option<f64>,
    takes_tab: bool,
    fields_keep_return: bool,
    within: usize,
    branches: Vec<events::Branch<'a>>,
    is_upright: bool,
    asks_direction: bool,
    scrolls: Option<NodeKind>,
    scroll_around: Option<ScrollAround<'a>>,
    in_milliseconds: Vec<i32>,
    the_engine_writes: Vec<i32>,
    rows: Option<Vec<Instr>>,
    keys: Vec<events::KeyTaken<'a>>,
    loads: Vec<events::Loads<'a>>,
    uses: usize,
    timers: Vec<(usize, usize)>,
    actions: Vec<Action>,
    known_actions: HashMap<Action, i32>,
    waiting: Vec<waits::Waiting<'a>>,
    heard: Vec<actions::Apart<'a>>,
    handlers: Vec<Handler>,
    nodes: Vec<Node>,
    functions: Vec<Rc<str>>,
    extra: Extra,
}

fn later(place: Place, what: &str) -> Box<Mistake> {
    Box::new(Mistake::error(place, format!("{what} can't be compiled")))
}

#[derive(Clone)]
struct ScrollAround<'a> {
    name: &'static str,
    place: Place,
    scope: Scope<'a>,
}

impl ScrollAround<'_> {
    fn takes(&self, what: &str, place: Place, page: &Page, scope: &Scope) -> Box<Mistake> {
        let name = self.name;
        let inside = scope.inside.as_ref().filter(|_| !self.scope.is_in_component_of(scope));
        Box::new(if let Some(inside) = inside {
            let component = &page.component(inside.used.component).name;
            let message = format!("`{what}` goes on this {name}, and stands on a List in `{component}`");
            Mistake::error(self.place, message).note(place, "It stands here")
        } else {
            let message = format!("`{what}` goes on the {name} around this List");
            Mistake::error(place, message).note(self.place, format!("This is the {name}"))
        })
    }
}

fn too_long(place: Place) -> Box<Mistake> {
    Box::new(Mistake::error(place, "This is too much for one place. Split it."))
}
