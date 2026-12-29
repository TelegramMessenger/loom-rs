use std::collections::HashMap;
use std::mem;
use std::rc::Rc;

use crate::drawing::Drawing;
use crate::heights::Heights;
use crate::host::Host;
use crate::items::{Items, NO_ITEM};
use crate::{Document, LongList, NodeKind};
pub use report::Geometry;
use shape::Shape;

mod containers;
mod follow;
mod measure;
mod pages;
mod query;
mod report;
mod scrolling;
mod shape;
mod stack;
mod tree;

pub(crate) use shape::{number, whole};

const INF: f64 = f64::INFINITY;
const COORDINATE: f64 = 1e7;
const CACHED: usize = 3;
const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextSize {
    pub width: f64,
    pub height: f64,
    pub baseline: f64,
    pub last_baseline: f64,
    pub lines: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extent {
    pub min: f64,
    pub max: f64,
    pub ready_from: f64,
    pub ready_to: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sticky {
    pub scroll: u64,
    pub inset: f64,
    pub limit: f64,
}

#[derive(Default)]
struct Extra {
    lifts: Vec<(u32, Lift)>,
    relifted: Vec<u32>,
    on_screen: Option<OnScreen>,
    places_before: Vec<(u32, f64)>,
    at_once: bool,
    largest: Option<Size>,
    had_no_width: bool,
    turning: Vec<pages::Turning>,
    has_pages_without_a_width: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lift {
    pub scroll: u64,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    pub stack: u32,
    pub space: u32,
    pub scroll: u64,
    pub offset: f64,
    pub shift: f64,
    pub low: f64,
    pub high: f64,
    pub begin: f64,
    pub end: f64,
    pub base: f64,
}

impl Lane {
    pub fn is_at_start(&self) -> bool {
        self.low <= self.begin + 0.5
    }

    pub fn is_at_end(&self) -> bool {
        self.high >= self.end - 0.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Jump,
    Ease,
    Spring,
    Page,
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub item: u32,
    pub id: u64,
    pub to: f64,
    pub motion: Motion,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Aim {
    Edge(Rc<str>),
    Offset(f64),
    Page(f64),
    Line(f64),
    Row(u64, Rc<str>),
    Inside(usize, u64, f64),
    Near,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paged {
    Moving(f64),
    Settling(i64),
}

const ANCHORS: usize = 3;
const PAGES_PASSED: u64 = 16;
const ON_A_PAGE: f64 = 1e-6;
const NO_ROW: u64 = u64::MAX;
const PAGE_OVERLAP: f64 = 24.0;
const LINE: f64 = 0.15;
const NEAR: f64 = 8.0;

#[derive(Clone, Copy, Debug, Default)]
struct Anchors {
    list: [(u32, u64, f64, u64); ANCHORS],
    len: usize,
}

impl Anchors {
    fn push(&mut self, node: u32, id: u64, y: f64, row: u64) {
        if self.len < ANCHORS {
            self.list[self.len] = (node, id, y, row);
            self.len += 1;
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Stood {
    at: f64,
    rest: f64,
    end: f64,
}

#[derive(Clone, Debug)]
struct Scrolling {
    item: u32,
    id: u64,
    free: bool,
    laid: bool,
    opened: bool,
    content: Size,
    page: f64,
    extent: Extent,
    at: f64,
    rest: f64,
    stood: Stood,
    stood_in: u32,
    sent: bool,
    held: bool,
    glides: bool,
    scrolled: bool,
    selected: i64,
    paged: f64,
    revealed: Option<(Rc<str>, f64)>,
    shift: f64,
    anchors: Anchors,
    aimed: Option<(usize, u64, Rc<str>, f64, Motion)>,
    turned: bool,
    width: f64,
}

impl Scrolling {
    fn stand(&mut self, turn: u32, end: f64) {
        if self.stood_in != turn {
            self.stood_in = turn;
            self.stood = Stood { at: self.at, rest: self.rest, end };
        }
    }

    fn heads_to(&self) -> f64 {
        if self.glides { self.rest.min(self.at) } else { self.rest }
    }

    fn near(&self, viewport: f64) -> f64 {
        if self.sent {
            return self.rest;
        }
        let ahead = if viewport > 0.0 { viewport } else { 0.0 };
        self.rest.clamp(self.at - ahead, self.at + ahead)
    }
}

pub struct Env<'a> {
    pub document: &'a Document,
    pub items: &'a Items,
    pub drawing: &'a Drawing,
    pub host: &'a mut dyn Host,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Size {
    w: f64,
    h: f64,
}

#[derive(Clone, Copy, Debug)]
struct Answer {
    w: f64,
    h: f64,
    first: f64,
    last: f64,
}

impl Answer {
    fn of(w: f64, h: f64) -> Answer {
        Answer { w, h, first: f64::NAN, last: f64::NAN }
    }

    fn same(&self, other: &Answer) -> bool {
        let eq = |a: f64, b: f64| a == b || (a.is_nan() && b.is_nan());
        eq(self.w, other.w) && eq(self.h, other.h) && eq(self.first, other.first) && eq(self.last, other.last)
    }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    p: Size,
    a: Answer,
}

const NO_ENTRY: Entry = Entry { p: Size { w: 0.0, h: 0.0 }, a: Answer { w: 0.0, h: 0.0, first: 0.0, last: 0.0 } };

#[derive(Clone, Copy)]
struct Saved {
    entries: [Entry; CACHED],
    count: u8,
    overflow: bool,
    scrolls: u8,
}

#[derive(Clone)]
struct Node {
    id: u64,
    live: bool,
    bits: u8,
    kind: NodeKind,
    shape: u32,
    parent: u32,
    kids: (u32, u32),
    version: u32,
    cache: [Entry; CACHED],
    cached: u8,
    overflow: bool,
    next: u8,
    asked: u8,
    spared: u8,
    frame: Rect,
    laid: Size,
    shown: Rect,
    abs: (f64, f64),
    text_box: Rect,
    choice: u32,
    lost: bool,
    needs_place: bool,
    subtree: bool,
    placed: bool,
    tick: u32,
    marks: u16,
    saved: u32,
    scroll: u32,
    listed: bool,
    sticky: Option<Box<Sticky>>,
    lazy: u32,
    row: u64,
}

const SEEN: u16 = 1;
const FRESH: u16 = 2;
const MARKED: u16 = 4;
const CHECKED: u16 = 8;
const MOVED: u16 = 16;
const RETEXT: u16 = 32;
const HELD: u16 = 64;
const FRAMED: u16 = 128;
const REPLACED: u16 = 256;

const TRANSPARENT: u8 = 1;
const RIGHT_TO_LEFT: u8 = 2;
const SCROLLS_IF_LOWER: u8 = 4;
const FIRST_KEPT_SCROLLS: u8 = 8;
const KEPT_SCROLLS: u8 = FIRST_KEPT_SCROLLS * ((1 << CACHED) - 1);
const LARGEST: f64 = 2000.0;

impl Node {
    fn transparent(&self) -> bool {
        self.bits & TRANSPARENT != 0
    }

    fn right_to_left(&self) -> bool {
        self.bits & RIGHT_TO_LEFT != 0
    }

    fn turn(&mut self, right_to_left: bool) {
        self.bits = if right_to_left { self.bits | RIGHT_TO_LEFT } else { self.bits & !RIGHT_TO_LEFT };
    }

    fn scrolls_if_lower(&self) -> bool {
        self.bits & SCROLLS_IF_LOWER != 0
    }

    fn scroll_if_lower(&mut self, scrolls: bool) {
        self.bits = if scrolls { self.bits | SCROLLS_IF_LOWER } else { self.bits & !SCROLLS_IF_LOWER };
    }

    fn may_scroll_if_lower(&self) -> bool {
        self.bits & KEPT_SCROLLS != 0
    }

    fn keep_if_it_scrolls(&mut self, at: usize, scrolls: bool) {
        let kept = FIRST_KEPT_SCROLLS << at;
        self.bits = if scrolls { self.bits | kept } else { self.bits & !kept };
    }

    fn make_room(&mut self, tick: u32) -> usize {
        if !self.has(tick, REPLACED) {
            self.set(tick, REPLACED);
            self.spared = mem::take(&mut self.asked);
        }
        let next = self.next as usize;
        let spared = self.spared | self.asked;
        let at = (next..next + CACHED).map(|k| k % CACHED).find(|k| spared & 1 << k == 0).unwrap_or(next);
        self.next = ((at + 1) % CACHED) as u8;
        at
    }

    fn has(&self, tick: u32, mark: u16) -> bool {
        self.tick == tick && self.marks & mark != 0
    }

    fn set(&mut self, tick: u32, mark: u16) {
        if self.tick != tick {
            self.tick = tick;
            self.marks = 0;
        }
        self.marks |= mark;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub item: u32,
    pub from: u64,
    pub to: u64,
    pub keep: (u64, u64),
    pub pin: (u64, u64),
    pub top: u64,
    pub sticks: bool,
    pub scrolls: bool,
}

struct Region {
    key: u64,
    item: u32,
    id: u64,
    node: u32,
    list: LongList,
    heights: Heights,
    host: u32,
    parent: (u32, u64),
    start: f64,
    placed: u64,
    columns: u64,
    free: bool,
}

struct OpenRow {
    region: u32,
    row: u64,
    top: f64,
}

impl Default for Node {
    fn default() -> Node {
        Node {
            id: 0,
            live: false,
            bits: 0,
            kind: NodeKind::Group,
            shape: 0,
            parent: NONE,
            kids: (0, 0),
            version: 0,
            cache: [NO_ENTRY; CACHED],
            cached: 0,
            overflow: false,
            next: 0,
            asked: 0,
            spared: 0,
            frame: Rect::default(),
            laid: Size { w: f64::NAN, h: f64::NAN },
            shown: Rect::default(),
            abs: (0.0, 0.0),
            text_box: Rect { x: 0.0, y: 0.0, width: INF, height: 0.0 },
            choice: 0,
            lost: false,
            needs_place: true,
            subtree: false,
            placed: false,
            tick: 0,
            marks: 0,
            saved: NONE,
            scroll: NONE,
            listed: false,
            sticky: None,
            lazy: NONE,
            row: 0,
        }
    }
}

#[derive(Clone, Copy)]
enum Task {
    Size { e: u32, p: Size, slot: u32, start: u32 },
    Place { e: u32, start: u32 },
}

#[derive(Clone, Copy)]
struct Asked {
    child: u32,
    p: Size,
    a: Answer,
    pending: bool,
}

#[derive(Default)]
struct Shifts {
    widened: Vec<(u32, f64)>,
    flipped: Vec<(u32, f64)>,
    shifted: Vec<u32>,
}

#[derive(Default)]
struct OnScreen {
    frames: Vec<(u32, Rect)>,
    places: Vec<(u32, f64)>,
    sticky: Vec<(u32, Option<Sticky>)>,
}

pub struct Layout {
    nodes: Vec<Node>,
    kids: Vec<u32>,
    spare: Vec<u32>,
    tasks: Vec<Task>,
    log: Vec<Asked>,
    cursor: usize,
    wanted: Vec<u32>,
    placed: Vec<(u32, Rect)>,
    sizes: Vec<Answer>,
    flex: Vec<usize>,
    order: Vec<usize>,
    dirty: Vec<(u32, u32)>,
    levels: Vec<Vec<u32>>,
    saved: Vec<Saved>,
    moved: Vec<u32>,
    framed: Vec<u32>,
    shifts: Option<Box<Shifts>>,
    walk: Vec<u32>,
    scrolls: Vec<Scrolling>,
    listed: Vec<u32>,
    extended: Vec<u32>,
    stuck: Vec<u32>,
    extra: Option<Box<Extra>>,
    settling: Option<(u32, u64, Aim, bool)>,
    moves: Vec<Move>,
    bounced: Vec<(u32, i64)>,
    regions: Vec<Region>,
    unbuilt: HashMap<(u64, u64, u32), Region>,
    last_region: u64,
    open_rows: Vec<OpenRow>,
    row_path: Vec<(u32, u64)>,
    measured: Vec<(u32, u64, f64)>,
    region_rows: Vec<u64>,
    rescaled: bool,
    shapes: Vec<Shape>,
    raw: Vec<Shape>,
    shape_uses: Vec<u32>,
    free_shapes: Vec<u32>,
    recent_shapes: Vec<u32>,
    windows: Vec<Window>,
    inserted: Vec<(u32, u64, u64)>,
    slid: u32,
    scrolled: bool,
    turn: u32,
    remark: Vec<u32>,
    flat: Vec<(u32, u32, u64)>,
    before: Vec<(usize, Extent, bool)>,
    width: f64,
    height: f64,
    scale: f64,
    halves_up: bool,
    resized: bool,
    turns: bool,
    has_scrolls_without_height: bool,
    watches: bool,
    stamp: u64,
    tick: u32,
    choices: bool,
    top: u32,
    root: u32,
    shown_root: u32,
    measured_items: u64,
    measured_texts: u64,
}

impl Default for Layout {
    fn default() -> Layout {
        Layout {
            nodes: Vec::new(),
            kids: Vec::new(),
            spare: Vec::new(),
            tasks: Vec::new(),
            log: Vec::new(),
            cursor: 0,
            wanted: Vec::new(),
            placed: Vec::new(),
            sizes: Vec::new(),
            flex: Vec::new(),
            order: Vec::new(),
            dirty: Vec::new(),
            levels: Vec::new(),
            saved: Vec::new(),
            moved: Vec::new(),
            framed: Vec::new(),
            shifts: None,
            walk: Vec::new(),
            scrolls: Vec::new(),
            listed: Vec::new(),
            extended: Vec::new(),
            stuck: Vec::new(),
            extra: None,
            settling: None,
            moves: Vec::new(),
            bounced: Vec::new(),
            regions: Vec::new(),
            unbuilt: HashMap::new(),
            last_region: 0,
            open_rows: Vec::new(),
            row_path: Vec::new(),
            measured: Vec::new(),
            region_rows: Vec::new(),
            rescaled: false,
            shapes: vec![Shape::default()],
            raw: vec![Shape::default()],
            shape_uses: vec![0],
            free_shapes: Vec::new(),
            recent_shapes: Vec::new(),
            windows: Vec::new(),
            inserted: Vec::new(),
            slid: NO_ITEM,
            scrolled: false,
            turn: 1,
            remark: Vec::new(),
            flat: Vec::new(),
            before: Vec::new(),
            width: f64::NAN,
            height: 0.0,
            scale: 1.0,
            halves_up: false,
            resized: false,
            turns: false,
            has_scrolls_without_height: false,
            watches: false,
            stamp: 0,
            tick: 0,
            choices: false,
            top: NONE,
            root: NONE,
            shown_root: NONE,
            measured_items: 0,
            measured_texts: 0,
        }
    }
}

impl Layout {
    pub fn new() -> Layout {
        Layout::default()
    }

    pub fn resize(&mut self, width: f64, height: f64, scale: f64) -> bool {
        let [width, height] = [width, height].map(|v| {
            let pixels = (v * scale).round();
            if scale > 0.0 && (v * scale - pixels).abs() < 1e-3 { pixels / scale } else { v }
        });
        let changed = self.width != width || self.height != height || self.scale != scale;
        self.rescaled |= self.scale != scale;
        if self.width == INF {
            self.extra.get_or_insert_default().had_no_width = true;
        }
        self.width = width;
        self.height = height;
        if self.scale != scale {
            self.scale = scale;
            let scale = self.pixels();
            for (rounded, raw) in self.shapes.iter_mut().zip(&self.raw) {
                *rounded = raw.rounded(scale, self.halves_up);
            }
        }
        self.resized |= changed;
        changed
    }

    pub fn set_largest(&mut self, width: f64, height: f64) -> bool {
        let or_own = |v: f64| if v > 0.0 && v.is_finite() { v } else { LARGEST };
        let (was, largest) = (self.largest(), Size { w: or_own(width), h: or_own(height) });
        if was == largest {
            return false;
        }
        self.extra.get_or_insert_default().largest = Some(largest);
        let changed = self.width == INF && was.w != largest.w || self.height == INF && was.h != largest.h;
        self.resized |= changed;
        changed
    }

    pub fn follow_largest(&mut self, old: &Layout) {
        if let Some(Size { w, h }) = old.extra.as_deref().and_then(|extra| extra.largest) {
            self.set_largest(w, h);
        }
    }

    fn has_a_size(&self) -> bool {
        !self.width.is_nan()
    }

    fn largest(&self) -> Size {
        let given = self.extra.as_deref().and_then(|extra| extra.largest);
        given.unwrap_or(Size { w: LARGEST, h: LARGEST })
    }

    fn widest(&self) -> f64 {
        if self.width.is_finite() { INF } else { self.largest().w }
    }

    fn widest_page(&self) -> f64 {
        if self.width.is_finite() { self.width } else { self.largest().w }
    }

    fn highest(&self) -> f64 {
        if self.height.is_finite() { self.height } else { self.largest().h }
    }

    pub fn round_halves(&mut self, up: bool) -> bool {
        if self.halves_up == up {
            return false;
        }
        self.halves_up = up;
        self.rescaled = true;
        self.resized = true;
        let scale = self.pixels();
        for (rounded, raw) in self.shapes.iter_mut().zip(&self.raw) {
            *rounded = raw.rounded(scale, up);
        }
        true
    }

    pub fn copy(&mut self, from: u32, to: u32, parent: u32) {
        if self.nodes.len() <= to.max(from) as usize {
            self.nodes.resize_with(to.max(from) as usize + 1, Node::default);
        }
        let n = &self.nodes[from as usize];
        let (mut frame, mut shown, laid, text_box) = (n.frame, n.shown, n.laid, n.text_box);
        if !n.placed
            && let Some(p) = self.nodes.get(parent as usize).filter(|p| p.right_to_left())
        {
            (frame.x, shown.x) = (p.frame.width, p.shown.width);
        }
        let old = self.nodes[to as usize].shape;
        self.release(old);
        self.nodes[to as usize] = Node { frame, shown, laid, text_box, parent, ..Node::default() };
        self.shape_uses[0] += 1;
    }
}

#[cfg(test)]
mod sizes {
    #[test]
    fn a_node_stays_small() {
        assert!(size_of::<super::Node>() <= 352, "{}", size_of::<super::Node>());
    }
}
