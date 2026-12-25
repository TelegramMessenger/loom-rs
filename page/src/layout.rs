use std::collections::HashMap;
use std::mem;
use std::rc::Rc;

use crate::drawing::{Content, Drawing};
use crate::heights::{Heights, Hint};
use crate::host::Host;
use crate::items::{Items, NO_ITEM, RowEdit, added_rows};
use crate::{Document, LongList, NodeKind, PropKey, PropValue, Record, Value};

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
struct Lifts {
    placed: Vec<(u32, Lift)>,
    changed: Vec<u32>,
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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Insets {
    top: f64,
    leading: f64,
    bottom: f64,
    trailing: f64,
}

impl Insets {
    fn all(p: f64) -> Insets {
        Insets { top: p, leading: p, bottom: p, trailing: p }
    }

    fn h(&self) -> f64 {
        self.leading + self.trailing
    }

    fn v(&self) -> f64 {
        self.top + self.bottom
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Side {
    Start,
    #[default]
    Center,
    End,
    Stretch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Justify {
    #[default]
    Center,
    Start,
    End,
    Between,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Baseline {
    #[default]
    None,
    First,
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shape {
    width: Option<f64>,
    height: Option<f64>,
    width_part: Option<f64>,
    height_part: Option<f64>,
    min_width: Option<f64>,
    max_width: Option<f64>,
    min_height: Option<f64>,
    max_height: Option<f64>,
    padding: Insets,
    margin: Option<Insets>,
    grow: f64,
    priority: f64,
    aspect: Option<f64>,
    spacing: Option<f64>,
    align: Option<(Side, Side, Baseline)>,
    align_self: Option<(Side, Side)>,
    justify: Justify,
    columns: u32,
    grid: bool,
    row_spacing: Option<f64>,
    min_cell_width: f64,
    cell_height: f64,
    compact: bool,
    pager: bool,
    scene: bool,
    hidden: bool,
    inset_top: f64,
    inset_bottom: f64,
    bottom: bool,
    centred: bool,
    sticky: u8,
    section: bool,
    load_more: bool,
    selection: i64,
    scroll_slot: u32,
    geometry_slot: u32,
}

impl Default for Shape {
    fn default() -> Shape {
        Shape {
            width: None,
            height: None,
            width_part: None,
            height_part: None,
            min_width: None,
            max_width: None,
            min_height: None,
            max_height: None,
            padding: Insets::default(),
            margin: None,
            grow: 0.0,
            priority: 0.0,
            aspect: None,
            spacing: None,
            align: None,
            align_self: None,
            justify: Justify::Center,
            columns: 2,
            grid: false,
            row_spacing: None,
            min_cell_width: 0.0,
            cell_height: 0.0,
            compact: false,
            pager: false,
            scene: false,
            hidden: false,
            inset_top: 0.0,
            inset_bottom: 0.0,
            bottom: false,
            centred: false,
            sticky: 0,
            section: false,
            load_more: false,
            selection: 0,
            scroll_slot: NONE,
            geometry_slot: NONE,
        }
    }
}

fn slot(v: &Value) -> u32 {
    v.as_int().and_then(|s| u32::try_from(s).ok()).unwrap_or(NONE)
}

pub(crate) fn number(v: f64) -> Value {
    if !v.is_finite() {
        Value::Int(0)
    } else if v == v.round() && v.abs() < 1e15 {
        Value::Int(v as i64)
    } else {
        Value::Double(v)
    }
}

pub(crate) fn whole(v: f64, scale: f64, halves_up: bool) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let scale = if scale > 0.0 && scale.is_finite() { scale } else { 1.0 };
    let nudge = if halves_up { 1e-6 } else { -0.01 };
    (v.abs() * scale + nudge).round().max(1.0).copysign(v) / scale
}

fn down(v: f64, scale: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    (v * scale + 1e-6).floor() / scale
}

fn half_down(v: f64, scale: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    (v * scale - 0.5 - 1e-6).ceil() / scale
}

fn finite(v: &Value) -> Option<f64> {
    v.as_finite_double().map(|d| d.clamp(-COORDINATE, COORDINATE))
}

fn length(v: &Value) -> Option<f64> {
    if matches!(v.as_str(), Some("infinity" | "fill" | "inf")) {
        return Some(INF);
    }
    let d = v.as_double()?;
    if d.is_nan() {
        return None;
    }
    Some(if d == INF { INF } else { d.clamp(-COORDINATE, COORDINATE) })
}

fn part(v: &Value) -> Option<f64> {
    let n: f64 = v.as_str()?.strip_suffix('%')?.parse().ok()?;
    (n.is_finite() && n >= 0.0).then(|| n.min(1000.0) / 100.0)
}

fn side(text: &str, axis: usize) -> Side {
    let across = axis == 0;
    match text {
        "" => Side::Start,
        "center" | "middle" => Side::Center,
        "stretch" | "fill" => Side::Stretch,
        "leading" => {
            if across {
                Side::Start
            } else {
                Side::Center
            }
        }
        "trailing" => {
            if across {
                Side::End
            } else {
                Side::Center
            }
        }
        "top" => {
            if across {
                Side::Center
            } else {
                Side::Start
            }
        }
        "bottom" => {
            if across {
                Side::Center
            } else {
                Side::End
            }
        }
        "topLeading" => Side::Start,
        "topTrailing" => {
            if across {
                Side::End
            } else {
                Side::Start
            }
        }
        "bottomLeading" => {
            if across {
                Side::Start
            } else {
                Side::End
            }
        }
        "bottomTrailing" => Side::End,
        _ => {
            let t = text.to_lowercase();
            let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
            if t == "center" || t == "middle" {
                Side::Center
            } else if t == "stretch" || t == "fill" {
                Side::Stretch
            } else if across {
                if has(&["leading", "start", "left"]) {
                    Side::Start
                } else if has(&["trailing", "end", "right"]) {
                    Side::End
                } else {
                    Side::Center
                }
            } else if t.contains("top") {
                Side::Start
            } else if t.contains("bottom") {
                Side::End
            } else {
                Side::Center
            }
        }
    }
}

impl Shape {
    fn take(&mut self, key: PropKey, v: &Value) {
        let inset = |v: &Value| finite(v).unwrap_or(0.0);
        match key {
            PropKey::Spacing => self.spacing = finite(v),
            PropKey::Align => {
                self.align = if v.is_null() {
                    None
                } else {
                    let t = v.as_text();
                    let baseline = match v.as_str() {
                        Some("firstBaseline" | "baseline") => Baseline::First,
                        Some("lastBaseline") => Baseline::Last,
                        _ => Baseline::None,
                    };
                    Some((side(&t, 0), side(&t, 1), baseline))
                }
            }
            PropKey::Padding => self.padding = Insets::all(inset(v)),
            PropKey::PaddingH => {
                let p = inset(v);
                self.padding.leading = p;
                self.padding.trailing = p;
            }
            PropKey::PaddingV => {
                let p = inset(v);
                self.padding.top = p;
                self.padding.bottom = p;
            }
            PropKey::PaddingTop => self.padding.top = inset(v),
            PropKey::PaddingBottom => self.padding.bottom = inset(v),
            PropKey::PaddingLeading => self.padding.leading = inset(v),
            PropKey::PaddingTrailing => self.padding.trailing = inset(v),
            PropKey::Width => match part(v) {
                Some(p) => {
                    self.width = None;
                    self.width_part = Some(p);
                }
                None => {
                    self.width = length(v);
                    self.width_part = None;
                }
            },
            PropKey::Height => match part(v) {
                Some(p) => {
                    self.height = None;
                    self.height_part = Some(p);
                }
                None => {
                    self.height = length(v);
                    self.height_part = None;
                }
            },
            PropKey::MinWidth => self.min_width = length(v),
            PropKey::MaxWidth => self.max_width = length(v),
            PropKey::MinHeight => self.min_height = length(v),
            PropKey::MaxHeight => self.max_height = length(v),
            PropKey::Grow => self.grow = finite(v).unwrap_or(if v.is_truthy() { 1.0 } else { 0.0 }),
            PropKey::Columns => {
                self.columns = v.as_int().unwrap_or(2).clamp(1, 64) as u32;
                self.grid = true;
            }
            PropKey::RowSpacing => self.row_spacing = finite(v),
            PropKey::MinCellWidth => {
                self.min_cell_width = finite(v).unwrap_or(0.0).max(0.0);
                self.grid = true;
            }
            PropKey::CellHeight => self.cell_height = finite(v).unwrap_or(0.0).max(0.0),
            PropKey::Hidden => self.hidden = v.is_truthy(),
            PropKey::Aspect => self.aspect = finite(v),
            PropKey::Priority => self.priority = finite(v).unwrap_or(0.0),
            PropKey::Compact => self.compact = v.is_truthy(),
            PropKey::Pager => self.pager = v.is_truthy(),
            PropKey::Justify => {
                self.centred = v.as_str() == Some("center");
                self.justify = match v.as_text().as_ref() {
                    "start" | "top" | "leading" => Justify::Start,
                    "end" | "bottom" | "trailing" => Justify::End,
                    "spaceBetween" => Justify::Between,
                    _ => Justify::Center,
                }
            }
            PropKey::Margin => {
                let p = inset(v);
                self.margin = if p == 0.0 { None } else { Some(Insets::all(p)) };
            }
            PropKey::MarginH => self.edit_margin(|m| {
                let p = inset(v);
                m.leading = p;
                m.trailing = p;
            }),
            PropKey::MarginV => self.edit_margin(|m| {
                let p = inset(v);
                m.top = p;
                m.bottom = p;
            }),
            PropKey::MarginTop => self.edit_margin(|m| m.top = inset(v)),
            PropKey::MarginBottom => self.edit_margin(|m| m.bottom = inset(v)),
            PropKey::MarginLeading => self.edit_margin(|m| m.leading = inset(v)),
            PropKey::MarginTrailing => self.edit_margin(|m| m.trailing = inset(v)),
            PropKey::AlignSelf => self.align_self = v.as_str().map(|t| (side(t, 0), side(t, 1))),
            PropKey::ContentInsets => {
                let side = |name: &str| v.as_record().and_then(|r| r.get(name)).and_then(finite).unwrap_or(0.0);
                self.inset_top = side("top");
                self.inset_bottom = side("bottom");
            }
            PropKey::Anchor => self.bottom = v.as_str() == Some("bottom"),
            PropKey::Sticky => {
                self.sticky = match v.as_str() {
                    Some("fixed") => 2,
                    _ if v.is_truthy() => 1,
                    _ => 0,
                }
            }
            PropKey::Section => self.section = v.is_truthy(),
            PropKey::Scene3d => self.scene = !v.is_null(),
            PropKey::LoadMore => self.load_more = !matches!(v, Value::Null),
            PropKey::Value | PropKey::Binding => self.selection = finite(v).map_or(0, |s| s as i64),
            PropKey::ScrollBinding => self.scroll_slot = slot(v),
            PropKey::GeometryBinding => self.geometry_slot = slot(v),
            _ => {}
        }
    }

    fn edit_margin(&mut self, edit: impl FnOnce(&mut Insets)) {
        let mut m = self.margin.unwrap_or_default();
        edit(&mut m);
        self.margin = if m == Insets::default() { None } else { Some(m) };
    }

    fn rounded(&self, scale: f64, halves_up: bool) -> Shape {
        let l = |v: f64| whole(v, scale, halves_up);
        let o = |v: Option<f64>| v.map(l);
        let insets =
            |i: Insets| Insets { top: l(i.top), leading: l(i.leading), bottom: l(i.bottom), trailing: l(i.trailing) };
        Shape {
            width: o(self.width),
            height: o(self.height),
            min_width: o(self.min_width),
            max_width: o(self.max_width),
            min_height: o(self.min_height),
            max_height: o(self.max_height),
            padding: insets(self.padding),
            margin: self.margin.map(insets),
            spacing: o(self.spacing),
            row_spacing: o(self.row_spacing),
            min_cell_width: l(self.min_cell_width),
            cell_height: l(self.cell_height),
            inset_top: l(self.inset_top),
            inset_bottom: l(self.inset_bottom),
            ..*self
        }
    }

    fn boxed(&self) -> bool {
        self.margin.is_some() || self.width_part.is_some() || self.height_part.is_some()
    }

    fn alignment(&self, axis: usize) -> Side {
        match self.align {
            None => Side::Center,
            Some((x, y, _)) => {
                if axis == 0 {
                    x
                } else {
                    y
                }
            }
        }
    }

    fn listed(&self) -> bool {
        self.sticky != 0 || self.load_more || self.scroll_slot != NONE || self.geometry_slot != NONE
    }

    fn baseline(&self) -> Baseline {
        self.align.map_or(Baseline::None, |a| a.2)
    }
}

fn measured(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Text
            | NodeKind::Image
            | NodeKind::Media
            | NodeKind::Toggle
            | NodeKind::CheckBox
            | NodeKind::RadioButton
            | NodeKind::Spinner
            | NodeKind::Slider
            | NodeKind::Progress
            | NodeKind::Segments
            | NodeKind::ComboBox
            | NodeKind::TextField
            | NodeKind::SearchField
    )
}

fn draws_inside(kind: NodeKind) -> bool {
    !matches!(
        kind,
        NodeKind::Vstack
            | NodeKind::Hstack
            | NodeKind::Zstack
            | NodeKind::Grid
            | NodeKind::Wrap
            | NodeKind::Button
            | NodeKind::Fits
            | NodeKind::Group
            | NodeKind::Conditional
            | NodeKind::ForEach
            | NodeKind::Bind
            | NodeKind::List
            | NodeKind::Hlist
            | NodeKind::Scroll
            | NodeKind::Hscroll
            | NodeKind::Spacer
            | NodeKind::Divider
            | NodeKind::Rect
            | NodeKind::Circle
            | NodeKind::Svg
    )
}

fn rows_around(items: &Items, item: u32) -> impl Iterator<Item = (u32, u64)> {
    std::iter::successors(Some(item), |&at| Some(items.parent(at)).filter(|&around| around != NO_ITEM))
        .filter(|&at| items.is_row(at))
        .map(|row| (items.parent(row), items.row_index(row)))
}

fn template_of(items: &Items, item: u32) -> u32 {
    if items.is_row(item) { NONE } else { items.node(item) }
}

fn shape_of(document: &Document, items: &Items, item: u32) -> Shape {
    let mut shape = Shape::default();
    if items.is_row(item) {
        return shape;
    }
    let own = items.values(item);
    let mut k = 0;
    for p in &document.nodes[items.node(item) as usize].props {
        let value = match &p.value {
            PropValue::Constant(c) => c,
            PropValue::Expr(_) | PropValue::Binding(_) => {
                k += 1;
                match own.get(k - 1) {
                    Some(v) => v,
                    None => continue,
                }
            }
            _ => continue,
        };
        shape.take(p.key, value);
    }
    if !shape.pager {
        shape.selection = 0;
    }
    shape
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
    marks: u8,
    saved: u32,
    scroll: u32,
    listed: bool,
    sticky: Option<Box<Sticky>>,
    lazy: u32,
    row: u64,
}

const SEEN: u8 = 1;
const FRESH: u8 = 2;
const MARKED: u8 = 4;
const CHECKED: u8 = 8;
const MOVED: u8 = 16;
const RETEXT: u8 = 32;
const HELD: u8 = 64;
const FRAMED: u8 = 128;

const TRANSPARENT: u8 = 1;
const RIGHT_TO_LEFT: u8 = 2;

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

    fn has(&self, tick: u32, mark: u8) -> bool {
        self.tick == tick && self.marks & mark != 0
    }

    fn set(&mut self, tick: u32, mark: u8) {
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
    lifts: Option<Box<Lifts>>,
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
    active: bool,
    resized: bool,
    turns: bool,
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
            lifts: None,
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
            width: 0.0,
            height: 0.0,
            scale: 1.0,
            halves_up: false,
            active: false,
            resized: false,
            turns: false,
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

fn offset(scale: f64, side: Side, free: f64) -> f64 {
    if !free.is_finite() || free <= 0.0 {
        return 0.0;
    }
    match side {
        Side::Start | Side::Stretch => 0.0,
        Side::Center => down(free / 2.0, scale),
        Side::End => free,
    }
}

fn columns(room: f64, n: usize, scale: f64) -> (f64, usize) {
    let base = down(room / n as f64, scale);
    let extra = (((room - base * n as f64) * scale).round().max(0.0) as usize).min(n);
    (base, extra)
}

fn column(base: f64, extra: usize, n: usize, spacing: f64, j: usize, scale: f64) -> (f64, f64) {
    let wide = (j + extra).saturating_sub(n - 1).min(1) as f64;
    let before = (j + extra).saturating_sub(n) as f64;
    (j as f64 * (base + spacing) + before / scale, base + wide / scale)
}

fn pick(a: f64, b: f64) -> f64 {
    if a.is_nan() { b } else { a }
}

fn in_order(measured: &[(u32, u64, f64)], from: usize, region: u32, row: u64) -> Option<usize> {
    let at = from + measured.get(from..)?.iter().position(|m| m.0 == region)?;
    (measured[at].1 == row).then_some(at)
}

impl Layout {
    pub fn new() -> Layout {
        Layout::default()
    }

    pub fn resize(&mut self, width: f64, height: f64, scale: f64) -> bool {
        let changed = !self.active || self.width != width || self.height != height || self.scale != scale;
        self.rescaled |= self.scale != scale;
        self.width = width;
        self.height = height;
        if self.scale != scale {
            self.scale = scale;
            let scale = self.pixels();
            for (rounded, raw) in self.shapes.iter_mut().zip(&self.raw) {
                *rounded = raw.rounded(scale, self.halves_up);
            }
        }
        self.active = true;
        self.resized |= changed;
        changed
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

    pub fn measured(&self) -> (u64, u64) {
        (self.measured_items, self.measured_texts)
    }

    pub fn frame(&self, item: u32) -> Rect {
        self.nodes.get(item as usize).map_or(Rect::default(), |n| n.shown)
    }

    pub fn from_start(&self, item: u32, parent: u32) -> Rect {
        let frame = self.frame(item);
        match self.nodes.get(parent as usize).filter(|p| p.right_to_left()) {
            Some(p) => {
                let scale = self.pixels();
                Rect { x: ((frame.x - p.shown.width) * scale).round() / scale, ..frame }
            }
            None => frame,
        }
    }

    pub fn exact_frame(&self, item: u32) -> Rect {
        self.nodes.get(item as usize).map_or(Rect::default(), |n| n.frame)
    }

    pub fn right_to_left(&self, item: u32) -> bool {
        self.nodes.get(item as usize).is_some_and(Node::right_to_left)
    }

    fn around(&self, item: u32) -> Option<&Node> {
        let parent = if item == self.root { self.top } else { self.nodes.get(item as usize)?.parent };
        self.nodes.get(parent as usize).filter(|_| parent != item)
    }

    pub fn turned(&self, item: u32) -> bool {
        self.around(item).is_some_and(Node::right_to_left)
    }

    pub fn reach(&self, item: u32) -> f64 {
        let Some(n) = self.nodes.get(item as usize) else { return 0.0 };
        match self.around(item).filter(|p| p.right_to_left()) {
            Some(p) => p.shown.width - n.shown.x,
            None => n.shown.x + n.shown.width,
        }
    }

    pub fn text_width(&self, item: u32) -> f64 {
        self.nodes.get(item as usize).map_or(INF, |n| n.text_box.width)
    }

    pub fn text_box(&self, item: u32) -> Rect {
        self.nodes.get(item as usize).map_or(Rect { x: 0.0, y: 0.0, width: INF, height: 0.0 }, |n| n.text_box)
    }

    pub fn content_box(&self, item: u32) -> Rect {
        let Some(n) = self.nodes.get(item as usize) else { return Rect::default() };
        let pad = self.shapes[n.shape as usize].padding;
        Rect {
            x: if n.right_to_left() { pad.trailing } else { pad.leading },
            y: pad.top,
            width: (n.shown.width - pad.h()).max(0.0),
            height: (n.shown.height - pad.v()).max(0.0),
        }
    }

    pub fn framed(&self) -> &[u32] {
        &self.framed
    }

    pub fn turns(&self) -> bool {
        self.turns
    }

    pub fn flipped(&self) -> &[(u32, f64)] {
        self.shifts.as_deref().map_or(&[], |s| &s.flipped)
    }

    pub fn shifted(&self) -> &[u32] {
        self.shifts.as_deref().map_or(&[], |s| &s.shifted)
    }

    pub fn is_framed(&self, item: u32) -> bool {
        self.nodes.get(item as usize).is_some_and(|n| n.has(self.tick, FRAMED))
    }

    pub fn watch_widths(&mut self, watches: bool) {
        self.watches = watches;
    }

    pub fn shown(&self, item: u32) -> bool {
        self.nodes.get(item as usize).is_none_or(|n| !n.lost)
    }

    pub fn choices_changed(&self) -> bool {
        self.choices
    }

    pub fn extent(&self, item: u32) -> Option<Extent> {
        let n = self.nodes.get(item as usize)?;
        let s = self.scrolls.get(n.scroll as usize)?;
        let e = s.extent;
        let d = s.shift;
        if !(s.id == n.id && !s.free && s.laid) {
            return None;
        }
        if self.turned_scroll(item) {
            let w = n.frame.width;
            return Some(Extent {
                min: 0.0 - e.max,
                max: 0.0 - e.min,
                ready_from: w - e.ready_to,
                ready_to: w - e.ready_from,
            });
        }
        Some(Extent { min: e.min - d, max: e.max - d, ready_from: e.ready_from - d, ready_to: e.ready_to - d })
    }

    fn turned_scroll(&self, item: u32) -> bool {
        let n = &self.nodes[item as usize];
        n.kind == NodeKind::Hscroll && n.right_to_left()
    }

    pub fn lifted(&self, item: u32) -> f64 {
        let parent = self.nodes.get(item as usize).map_or(NONE, |n| n.parent);
        if parent == NONE || !self.nodes[parent as usize].kind.is_scroll() { 0.0 } else { self.shift(parent) }
    }

    pub fn shift(&self, item: u32) -> f64 {
        let n = &self.nodes[item as usize];
        self.scrolls
            .get(n.scroll as usize)
            .filter(|s| s.item == item && s.id == n.id && !s.free)
            .map_or(0.0, |s| s.shift)
    }

    pub fn sticky(&self, item: u32) -> Option<Sticky> {
        self.nodes.get(item as usize).and_then(|n| n.sticky.as_deref().copied())
    }

    pub fn lifts(&self) -> &[(u32, Lift)] {
        self.lifts.as_deref().map_or(&[], |l| &l.placed)
    }

    pub fn lift(&self, item: u32) -> Option<Lift> {
        self.lifts.as_deref()?.placed.iter().find(|l| l.0 == item).map(|l| l.1)
    }

    pub fn set_lifts(&mut self, lifts: &[(u32, Lift)]) {
        if self.lifts.is_none() && lifts.is_empty() {
            return;
        }
        let l = self.lifts.get_or_insert_with(Box::default);
        if l.placed == lifts {
            return;
        }
        for &(item, lift) in &l.placed {
            if !lifts.iter().any(|n| n.0 == item && n.1 == lift) {
                l.changed.push(item);
            }
        }
        for &(item, _) in lifts {
            if !l.placed.iter().any(|n| n.0 == item) {
                l.changed.push(item);
            }
        }
        l.placed.clear();
        l.placed.extend_from_slice(lifts);
        l.changed.sort_unstable();
        l.changed.dedup();
    }

    pub fn reordered(&mut self, item: u32, from: u64, to: u64) {
        self.inserted.push((item, from.min(to), from.max(to) + 1));
        self.slid = item;
    }

    pub fn relifted(&self) -> &[u32] {
        self.lifts.as_deref().map_or(&[], |l| &l.changed)
    }

    pub fn row_tops(&self, items: &Items, row: u32, out: &mut Vec<u32>) {
        out.clear();
        out.extend_from_slice(items.children(row));
        let mut at = 0;
        while at < out.len() {
            let c = out[at];
            match self.nodes.get(c as usize).filter(|n| n.live && n.id == items.id(c)) {
                Some(n) if self.shapes[n.shape as usize].hidden => {
                    out.swap_remove(at);
                }
                Some(n) if !n.transparent() => at += 1,
                _ => {
                    out.swap_remove(at);
                    out.extend_from_slice(items.children(c));
                }
            }
        }
        out.sort_unstable_by(|a, b| self.nodes[*a as usize].frame.y.total_cmp(&self.nodes[*b as usize].frame.y));
    }

    fn container_around(&self, item: u32) -> Option<u32> {
        let mut container = item;
        while self.nodes.get(container as usize)?.transparent() {
            container = self.nodes[container as usize].parent;
        }
        Some(container)
    }

    fn stack_around(&self, item: u32) -> Option<u32> {
        let container = self.container_around(item)?;
        let n = &self.nodes[container as usize];
        let down = match n.kind {
            NodeKind::Vstack | NodeKind::Scroll => true,
            NodeKind::List => !self.shapes[n.shape as usize].grid,
            _ => false,
        };
        down.then_some(container)
    }

    pub fn stacks_down(&self, rows: u32) -> bool {
        self.stack_around(rows).is_some()
    }

    pub fn stack_across(&self, rows: u32) -> Option<u32> {
        let container = self.container_around(rows)?;
        let kind = self.nodes[container as usize].kind;
        matches!(kind, NodeKind::Hstack | NodeKind::Hscroll | NodeKind::Hlist).then_some(container)
    }

    pub fn lane(&self, tops: &[u32]) -> Option<Lane> {
        let &first = tops.first()?;
        let container = self.stack_around(self.nodes[first as usize].parent)?;
        if !self.in_tree(first) {
            return None;
        }
        let scroll = self.owner(first);
        let vertical = scroll != NONE && self.nodes[scroll as usize].kind == NodeKind::Scroll;
        let k = if vertical { self.nodes[scroll as usize].scroll as usize } else { usize::MAX };
        let live = k != usize::MAX && self.scrolls.get(k).is_some() && self.live_scroll(k);
        let space = if live { scroll } else { container };
        let (begin, end) = if live && container == scroll {
            let shape = &self.shapes[self.nodes[scroll as usize].shape as usize];
            (shape.inset_top, self.scrolls[k].content.h - shape.inset_bottom)
        } else {
            let top = if space == container { 0.0 } else { self.within(container, space).1 };
            (top, top + self.nodes[container as usize].frame.height)
        };
        let (mut low, mut high) = (begin, end);
        let (mut offset, mut shift) = (0.0, 0.0);
        if live {
            shift = self.scrolls[k].shift;
            let n = &self.nodes[scroll as usize];
            let shape = &self.shapes[n.shape as usize];
            offset = self.scrolls[k].at;
            low = low.max(offset + shape.inset_top);
            high = high.min(offset + n.frame.height - shape.inset_bottom);
        }
        let scroll = if live { self.nodes[scroll as usize].id } else { 0 };
        Some(Lane {
            stack: container,
            space,
            scroll,
            offset,
            shift,
            low,
            high,
            begin,
            end,
            base: self.top_in_window(space),
        })
    }

    fn top_in_window(&self, e: u32) -> f64 {
        let mut y = self.nodes[e as usize].frame.y;
        let mut at = self.nodes[e as usize].parent;
        while at != NONE {
            let n = &self.nodes[at as usize];
            let scrolled = if n.kind == NodeKind::Scroll { self.scrolls.get(n.scroll as usize) } else { None };
            y += n.frame.y - scrolled.map_or(0.0, |s| s.at);
            at = n.parent;
        }
        y
    }

    pub fn row_under_place(&self, rows: u32, space: u32, y: f64) -> Option<(u64, f64)> {
        let r = self.regions.iter().position(|g| !g.free && g.item == rows && g.columns <= 1)?;
        let (first, ..) = self.row_place(space, r, 0)?;
        let row = self.regions[r].heights.row_at(y - first, self.row_gap(self.regions[r].host));
        let (top, height, _) = self.row_place(space, r, row)?;
        Some((row, top + height / 2.0))
    }

    pub fn span(&self, tops: &[u32], space: u32) -> Option<(f64, f64)> {
        let mut span: Option<(f64, f64)> = None;
        for &t in tops {
            let y = self.within(t, space).1;
            let end = y + self.nodes[t as usize].frame.height;
            span = Some(span.map_or((y, end), |(a, b)| (a.min(y), b.max(end))));
        }
        span
    }

    pub fn place_in(&self, item: u32, space: u32) -> (f64, f64) {
        self.within(item, space)
    }

    pub fn extended(&self) -> &[u32] {
        &self.extended
    }

    pub fn stuck(&self) -> &[u32] {
        &self.stuck
    }

    pub fn take_moves(&mut self, into: &mut Vec<Move>) {
        for mut m in self.moves.drain(..) {
            let n = &self.nodes[m.item as usize];
            if let Some(s) = self.scrolls.get(n.scroll as usize).filter(|s| s.id == m.id) {
                m.to = s.rest.min(s.extent.max).max(0.0) - s.shift;
                if n.kind == NodeKind::Hscroll && n.right_to_left() {
                    m.to = 0.0 - m.to;
                }
            }
            into.push(m);
        }
    }

    pub fn take_bounced(&mut self, into: &mut Vec<(u32, i64)>) {
        into.append(&mut self.bounced);
    }

    pub fn size_changed(&mut self, item: u32) {
        if !self.remark.contains(&item) {
            self.remark.push(item);
        }
    }

    pub fn update(&mut self, env: &mut Env, everything: bool) {
        self.framed.clear();
        if let Some(s) = self.shifts.as_deref_mut() {
            s.flipped.clear();
            s.shifted.clear();
        }
        self.extended.clear();
        self.stuck.clear();
        if let Some(l) = self.lifts.as_deref_mut() {
            l.changed.clear();
        }
        self.choices = false;
        self.run(env, everything);
    }

    pub fn again(&mut self, env: &mut Env) {
        self.run(env, false);
    }

    fn run(&mut self, env: &mut Env, everything: bool) {
        if !self.active {
            return;
        }
        let everything = everything || mem::take(&mut self.rescaled);
        self.stamp += 1;
        if self.tick == u32::MAX {
            self.tick = 0;
            for n in &mut self.nodes {
                n.tick = 0;
                n.marks = 0;
            }
        }
        self.tick += 1;
        self.dirty.clear();
        self.saved.clear();
        self.moved.clear();
        if let Some(s) = self.shifts.as_deref_mut() {
            s.widened.clear();
        }
        self.measured.clear();
        let mut remark = mem::take(&mut self.remark);
        for &e in &remark {
            if self.nodes.get(e as usize).is_some_and(|n| n.live) {
                self.mark(e);
            }
        }
        remark.clear();
        self.remark = remark;
        let top = env.items.root();
        if top == NO_ITEM {
            (self.top, self.root, self.shown_root) = (NONE, NONE, NONE);
            return;
        }
        let fresh_root =
            self.top != top || self.nodes.get(top as usize).is_none_or(|n| !n.live || n.id != env.items.id(top));
        for &i in env.drawing.refreshed() {
            let Some(n) = self.nodes.get(i as usize) else { continue };
            if !n.live || n.id != env.items.id(i) {
                continue;
            }
            let shape = shape_of(env.document, env.items, i);
            let template = template_of(env.items, i);
            if n.transparent() {
                self.enlist(i, &shape);
                self.set_shape(i, template, &shape);
                continue;
            }
            if shape != self.raw[self.nodes[i as usize].shape as usize] {
                self.enlist(i, &shape);
                self.set_shape(i, template, &shape);
                self.mark(i);
                let parent = self.nodes[i as usize].parent;
                if parent != NONE {
                    self.mark(parent);
                }
            }
            let version = env.drawing.version(i) as u32;
            if version != self.nodes[i as usize].version {
                self.nodes[i as usize].version = version;
                self.mark(i);
            }
            let right_to_left = env.drawing.right_to_left(i);
            if right_to_left != self.nodes[i as usize].right_to_left() {
                let shifts = self.shifts.get_or_insert_default();
                shifts.flipped.push((i, self.nodes[i as usize].shown.width));
                shifts.shifted.push(i);
                self.nodes[i as usize].turn(right_to_left);
                self.turns |= right_to_left;
                self.mark(i);
            }
        }
        if fresh_root || env.drawing.structure() {
            self.find_root(env, top);
            self.restructure(env, self.root);
        }
        let root = self.root;
        if everything {
            for i in 0..self.nodes.len() {
                let n = &mut self.nodes[i];
                if n.live && !n.transparent() {
                    n.cached = 0;
                    n.overflow = false;
                    n.needs_place = true;
                    n.subtree = true;
                }
            }
            self.dirty.clear();
        }
        self.settle(env);
        let view = Size { w: self.width, h: self.height };
        let a = self.size_now(env, root, view);
        let frame = Rect {
            x: 0.0,
            y: 0.0,
            width: if view.w.is_finite() { view.w } else { a.w },
            height: if view.h.is_finite() { view.h } else { a.h },
        };
        let n = &mut self.nodes[root as usize];
        let resized = !n.placed || n.laid.w != frame.width || n.laid.h != frame.height;
        if n.frame != frame || !n.placed {
            for e in [top, root] {
                let n = &mut self.nodes[e as usize];
                n.frame = frame;
                n.placed = true;
                self.moved_node(e);
            }
        }
        let n = &self.nodes[root as usize];
        if resized || n.needs_place || n.subtree {
            self.tasks.push(Task::Place { e: root, start: NONE });
            self.drive(env);
        }
        let rounded = mem::take(&mut self.resized);
        self.report(rounded);
        if let Some(mut shifts) = self.shifts.take() {
            shifts.shifted.extend(shifts.widened.iter().map(|w| w.0));
            if !shifts.widened.is_empty() && (env.drawing.structure() || env.drawing.has_leaving()) {
                self.keep_from_start(&mut shifts.widened);
            }
            self.shifts = Some(shifts);
        }
        self.follow(env);
    }

    fn enlist(&mut self, i: u32, shape: &Shape) {
        let n = &mut self.nodes[i as usize];
        if shape.listed() && !n.listed {
            n.listed = true;
            self.listed.push(i);
        }
    }

    fn find_root(&mut self, env: &mut Env, top: u32) {
        let (document, items) = (env.document, env.items);
        let mut view = top;
        let mut hidden = false;
        let alone = loop {
            let &[inside] = items.children(view) else { break false };
            view = inside;
            match document.nodes[items.node(view) as usize].kind {
                NodeKind::ForEach => break false,
                kind if kind.is_transparent() => {
                    self.ensure(env, view, top);
                    hidden |= self.shapes[self.nodes[view as usize].shape as usize].hidden;
                }
                _ => break items.value_of(document, view, PropKey::Alone).is_some(),
            }
        };
        let root = if alone { view } else { top };
        if self.top == top && self.root != top && self.root != root {
            self.nodes[self.root as usize].parent = top;
        }
        (self.top, self.root, self.shown_root) = (top, root, if alone && hidden { NONE } else { root });
        if alone {
            self.ensure(env, top, NONE);
            self.nodes[top as usize].kids = (0, 0);
        }
    }

    fn restructure(&mut self, env: &mut Env, root: u32) {
        let tick = self.tick;
        let items = env.items;
        self.spare.clear();
        let mut walk = mem::take(&mut self.walk);
        walk.clear();
        walk.push(root);
        let mut flat = mem::take(&mut self.flat);
        while let Some(i) = walk.pop() {
            self.ensure(env, i, NONE);
            let start = self.spare.len();
            let mut retagged = false;
            flat.clear();
            flat.extend(items.children(i).iter().rev().map(|&c| (c, NONE, 0)));
            while let Some((c, region, row)) = flat.pop() {
                self.ensure(env, c, i);
                let n = &mut self.nodes[c as usize];
                if self.shapes[n.shape as usize].hidden {
                    n.kids = (0, 0);
                    continue;
                }
                if n.transparent() {
                    if let Some(list) = items.lazy(c) {
                        let r = self.region(c, items, list, i, (region, row));
                        flat.extend(items.children(c).iter().rev().map(|&x| (x, r, items.row_index(x))));
                    } else {
                        flat.extend(items.children(c).iter().rev().map(|&x| (x, region, row)));
                    }
                } else {
                    let n = &mut self.nodes[c as usize];
                    retagged |= n.lazy != region || n.row != row;
                    n.lazy = region;
                    n.row = row;
                    self.spare.push(c);
                }
            }
            let new = &self.spare[start..];
            let (s, l) = self.nodes[i as usize].kids;
            let old = self.kids.get(s as usize..(s + l) as usize).unwrap_or(&[]);
            let changed = old != new || retagged;
            for &c in new {
                self.nodes[c as usize].parent = i;
            }
            walk.extend(new.iter().rev());
            self.nodes[i as usize].kids = (start as u32, (self.spare.len() - start) as u32);
            if changed {
                self.mark(i);
            }
        }
        self.walk = walk;
        self.flat = flat;
        mem::swap(&mut self.kids, &mut self.spare);
        let root_node = &mut self.nodes[root as usize];
        root_node.parent = NONE;
        for n in &mut self.nodes {
            if n.live && !n.has(tick, SEEN) {
                n.live = false;
            }
        }
    }

    fn region(&mut self, item: u32, items: &Items, list: LongList, host: u32, parent: (u32, u64)) -> u32 {
        let (id, node) = (items.id(item), items.node(item));
        let found = self.regions.iter().position(|r| !r.free && r.item == item && r.id == id);
        let r = match found {
            Some(r) => r,
            None => {
                let r = match self.regions.iter().position(|r| r.free) {
                    Some(r) => r,
                    None => {
                        self.regions.push(Region {
                            key: 0,
                            item,
                            id,
                            node,
                            list,
                            heights: Heights::default(),
                            host,
                            parent,
                            start: 0.0,
                            placed: 0,
                            columns: 1,
                            free: true,
                        });
                        self.regions.len() - 1
                    }
                };
                let known = match self.regions.get(parent.0 as usize) {
                    Some(p) => self.unbuilt.remove(&(p.key, parent.1, node)),
                    None => None,
                };
                let (key, columns, mut heights) = match known {
                    Some(known) => (known.key, known.columns, known.heights),
                    None => {
                        self.last_region += 1;
                        (self.last_region, 1, Heights::default())
                    }
                };
                let lines = list.len.div_ceil(columns);
                heights.remove(lines, heights.len().saturating_sub(lines));
                heights.insert(heights.len(), lines - heights.len());
                self.regions[r] = Region {
                    key,
                    item,
                    id,
                    node,
                    list,
                    heights,
                    host,
                    parent,
                    start: 0.0,
                    placed: 0,
                    columns,
                    free: false,
                };
                self.mark(host);
                return r as u32;
            }
        };
        let region = &mut self.regions[r];
        region.host = host;
        if region.parent != parent {
            region.parent = parent;
            self.mark(host);
        }
        let region = &mut self.regions[r];
        if region.list != list {
            let replaced = region.list.id != list.id || region.heights.len() != list.len.div_ceil(region.columns);
            if replaced {
                region.heights = Heights::new(list.len.div_ceil(region.columns));
            }
            region.list = list;
            let key = region.key;
            self.mark(host);
            if replaced {
                self.forget(vec![key]);
            }
        }
        r as u32
    }

    fn forget(&mut self, mut keys: Vec<u64>) {
        while !keys.is_empty() && !self.unbuilt.is_empty() {
            keys.sort_unstable();
            let mut inside = Vec::new();
            self.unbuilt.retain(|at, region| {
                let gone = keys.binary_search(&at.0).is_ok();
                if gone {
                    inside.push(region.key);
                }
                !gone
            });
            keys = inside;
        }
    }

    fn put_away(&mut self, env: &Env) {
        let mut dead = Vec::new();
        for (r, region) in self.regions.iter().enumerate() {
            let there = self.nodes.get(region.item as usize).is_some_and(|n| n.live && n.id == region.id);
            if !region.free && (!there || env.items.lazy(region.item).is_none()) {
                dead.push((r as u32, false));
            }
        }
        for k in 0..dead.len() {
            let mut at = self.regions[dead[k].0 as usize].parent;
            while at.0 != NONE && at.1 != NO_ROW && dead.binary_search_by_key(&at.0, |d| d.0).is_ok() {
                at = self.regions[at.0 as usize].parent;
            }
            dead[k].1 = at.0 != NONE && at.1 != NO_ROW;
        }
        let mut gone = Vec::new();
        for &(r, kept) in &dead {
            let region = &mut self.regions[r as usize];
            region.free = true;
            let (key, parent, node) = (region.key, region.parent, region.node);
            let heights = mem::take(&mut region.heights);
            if kept {
                let region = Region { heights, ..*region };
                self.unbuilt.insert((self.regions[parent.0 as usize].key, parent.1, node), region);
            } else {
                gone.push(key);
            }
        }
        self.forget(gone);
    }

    #[cold]
    fn make_again(&mut self, i: u32) {
        let n = &self.nodes[i as usize];
        if n.right_to_left() {
            self.shifts.get_or_insert_default().widened.push((i, -n.shown.width));
        }
    }

    fn ensure(&mut self, env: &mut Env, i: u32, parent: u32) {
        let items = env.items;
        if self.nodes.len() <= i as usize {
            self.nodes.resize_with(i as usize + 1, Node::default);
        }
        let id = items.id(i);
        let tick = self.tick;
        let n = &self.nodes[i as usize];
        let again = n.id == id;
        if !n.live || !again {
            let kind = match env.document.nodes[items.node(i) as usize].kind {
                _ if items.is_row(i) => NodeKind::Group,
                kind if parent == NONE && kind.is_transparent() => NodeKind::Zstack,
                kind => kind,
            };
            let transparent = kind.is_transparent();
            let shape = shape_of(env.document, items, i);
            if again {
                self.make_again(i);
            }
            let n = &mut self.nodes[i as usize];
            let listed = n.listed;
            let old = n.shape;
            *n = Node {
                id,
                live: true,
                bits: if transparent { TRANSPARENT } else { 0 }
                    | if env.drawing.right_to_left(i) { RIGHT_TO_LEFT } else { 0 },
                kind,
                shape: 0,
                version: env.drawing.version(i) as u32,
                tick,
                marks: FRESH,
                listed,
                ..Node::default()
            };
            self.turns |= n.right_to_left();
            let at = self.intern(template_of(items, i), &shape);
            self.nodes[i as usize].shape = at;
            self.release(old);
            self.enlist(i, &shape);
            if !transparent {
                self.mark(i);
            }
        }
        let n = &mut self.nodes[i as usize];
        n.set(tick, SEEN);
        if parent != NONE && n.transparent() {
            n.parent = parent;
        }
    }

    fn mark(&mut self, e: u32) {
        let n = &mut self.nodes[e as usize];
        if !n.has(self.tick, MARKED) {
            n.set(self.tick, MARKED);
            self.dirty.push((0, e));
        }
    }

    fn flag_up(&mut self, e: u32) {
        self.nodes[e as usize].needs_place = true;
        let mut at = self.nodes[e as usize].parent;
        while at != NONE {
            let n = &mut self.nodes[at as usize];
            if n.subtree {
                break;
            }
            n.subtree = true;
            at = n.parent;
        }
    }

    fn clear(&mut self, e: u32) {
        let n = &mut self.nodes[e as usize];
        let saved = Saved { entries: n.cache, count: n.cached, overflow: n.overflow };
        n.saved = if n.has(self.tick, FRESH) || n.cached == 0 {
            NONE
        } else {
            self.saved.push(saved);
            (self.saved.len() - 1) as u32
        };
        n.cached = 0;
        n.overflow = false;
        n.next = 0;
        self.flag_up(e);
    }

    fn settle(&mut self, env: &mut Env) {
        let mut dirty = mem::take(&mut self.dirty);
        dirty.retain(|d| self.nodes[d.1 as usize].live);
        for d in &mut dirty {
            let mut depth = 0;
            let mut at = self.nodes[d.1 as usize].parent;
            while at != NONE {
                depth += 1;
                at = self.nodes[at as usize].parent;
            }
            d.0 = depth;
        }
        for &(_, e) in &dirty {
            self.clear(e);
        }
        let mut levels = mem::take(&mut self.levels);
        for (depth, e) in dirty.drain(..) {
            if levels.len() <= depth as usize {
                levels.resize_with(depth as usize + 1, Vec::new);
            }
            levels[depth as usize].push(e);
        }
        for depth in (0..levels.len()).rev() {
            let mut level = mem::take(&mut levels[depth]);
            level.sort_unstable_by(|a, b| b.cmp(a));
            for x in level.drain(..) {
                if self.nodes[x as usize].has(self.tick, CHECKED) {
                    continue;
                }
                self.nodes[x as usize].set(self.tick, CHECKED);
                let parent = self.nodes[x as usize].parent;
                if parent == NONE || depth == 0 || self.unchanged(env, x) {
                    continue;
                }
                if !self.nodes[parent as usize].has(self.tick, MARKED) {
                    self.nodes[parent as usize].set(self.tick, MARKED);
                    self.clear(parent);
                }
                levels[depth - 1].push(parent);
            }
            levels[depth] = level;
        }
        self.levels = levels;
        self.dirty = dirty;
    }

    fn unchanged(&mut self, env: &mut Env, x: u32) -> bool {
        let saved = self.nodes[x as usize].saved;
        if saved == NONE || self.kind(x) == NodeKind::Fits {
            return false;
        }
        let old = self.saved[saved as usize];
        if old.overflow || old.count == 0 {
            return false;
        }
        for k in 0..old.count as usize {
            let Entry { p, a } = old.entries[k];
            let b = self.size_now(env, x, p);
            if !a.same(&b) {
                return false;
            }
        }
        true
    }

    fn size_now(&mut self, env: &mut Env, e: u32, p: Size) -> Answer {
        if let Some(a) = self.lookup(e, p) {
            return a;
        }
        self.tasks.push(Task::Size { e, p, slot: NONE, start: NONE });
        self.drive(env);
        self.lookup(e, p).unwrap_or_else(|| Answer::of(0.0, 0.0))
    }

    fn lookup(&self, e: u32, p: Size) -> Option<Answer> {
        let n = &self.nodes[e as usize];
        let s = &self.shapes[n.shape as usize];
        let fixed_w = s.width.is_some_and(f64::is_finite);
        let fixed_h = s.height.is_some_and(f64::is_finite);
        let boxed = s.boxed();
        let natural = n.kind == NodeKind::Text && s.width.is_none() && s.max_width.is_none() && !boxed;
        let free_h =
            n.kind == NodeKind::Text && s.height.is_none() && s.max_height.is_none() && s.aspect.is_none() && !boxed;
        for entry in &n.cache[..n.cached as usize] {
            let m = entry.p;
            if m == p {
                return Some(entry.a);
            }
            if !boxed && (m.w == p.w || fixed_w) && (m.h == p.h || fixed_h) {
                return Some(entry.a);
            }
            if natural && m.w == INF && p.w >= entry.a.w && (m.h == p.h || free_h) {
                return Some(entry.a);
            }
            if free_h && m.w == p.w {
                return Some(entry.a);
            }
        }
        None
    }

    fn remember(&mut self, e: u32, p: Size, a: Answer) {
        let n = &mut self.nodes[e as usize];
        if let Some(entry) = n.cache[..n.cached as usize].iter_mut().find(|x| x.p == p) {
            entry.a = a;
            return;
        }
        if (n.cached as usize) < CACHED {
            n.cache[n.cached as usize] = Entry { p, a };
            n.cached += 1;
        } else {
            n.overflow = true;
            n.cache[n.next as usize] = Entry { p, a };
            n.next = (n.next + 1) % CACHED as u8;
        }
    }

    fn drive(&mut self, env: &mut Env) {
        while let Some(&task) = self.tasks.last() {
            let top = self.tasks.len() - 1;
            let start = match task {
                Task::Size { start, .. } | Task::Place { start, .. } => start,
            };
            let start = if start == NONE {
                let s = self.log.len() as u32;
                match &mut self.tasks[top] {
                    Task::Size { start, .. } | Task::Place { start, .. } => *start = s,
                }
                s
            } else {
                start
            };
            self.cursor = start as usize;
            self.wanted.clear();
            self.placed.clear();
            match task {
                Task::Size { e, p, slot, .. } => {
                    let found = match self.lookup(e, p) {
                        Some(a) => Some(a),
                        None => self.size_run(env, e, p),
                    };
                    match found {
                        Some(a) => {
                            self.log.truncate(start as usize);
                            self.tasks.pop();
                            self.remember(e, p, a);
                            if slot != NONE {
                                let asked = &mut self.log[slot as usize];
                                asked.a = a;
                                asked.pending = false;
                            }
                        }
                        None => self.wait(),
                    }
                }
                Task::Place { e, .. } => match self.place_run(env, e) {
                    Some(()) => {
                        self.log.truncate(start as usize);
                        self.tasks.pop();
                        self.after_place(e);
                    }
                    None => self.wait(),
                },
            }
        }
    }

    fn wait(&mut self) {
        for k in (0..self.wanted.len()).rev() {
            let at = self.wanted[k];
            let asked = self.log[at as usize];
            self.tasks.push(Task::Size { e: asked.child, p: asked.p, slot: at, start: NONE });
        }
    }

    fn ask(&mut self, env: &mut Env, c: u32, p: Size) -> Option<Answer> {
        if self.cursor < self.log.len() {
            let asked = self.log[self.cursor];
            if asked.child == c && asked.p == p {
                self.cursor += 1;
                return if asked.pending { None } else { Some(asked.a) };
            }
            self.log.truncate(self.cursor);
        }
        let found = match self.lookup(c, p) {
            Some(a) => Some(a),
            None if self.nodes[c as usize].kids.1 == 0 => {
                let a = self.size_run(env, c, p).unwrap_or_else(|| Answer::of(0.0, 0.0));
                self.remember(c, p, a);
                Some(a)
            }
            None => None,
        };
        self.cursor += 1;
        match found {
            Some(a) => {
                self.log.push(Asked { child: c, p, a, pending: false });
                Some(a)
            }
            None => {
                self.wanted.push(self.log.len() as u32);
                self.log.push(Asked { child: c, p, a: Answer::of(0.0, 0.0), pending: true });
                None
            }
        }
    }

    fn put(&mut self, c: u32, x: f64, y: f64, width: f64, height: f64) {
        self.placed.push((c, Rect { x, y, width, height }));
    }

    fn after_place(&mut self, e: u32) {
        let n = &mut self.nodes[e as usize];
        n.laid = Size { w: n.frame.width, h: n.frame.height };
        n.needs_place = false;
        n.subtree = false;
        let (turned, across) = (n.right_to_left(), n.frame.width);
        let placed = mem::take(&mut self.placed);
        for &(c, r) in placed.iter().rev() {
            let margin = self.shapes[self.nodes[c as usize].shape as usize].margin;
            let f = match margin {
                Some(m) => Rect {
                    x: r.x + m.leading,
                    y: r.y + m.top,
                    width: (r.width - m.h()).max(0.0),
                    height: (r.height - m.v()).max(0.0),
                },
                None => r,
            };
            let mut f = self.on_pixels(f);
            if turned {
                f.x = across - f.x - f.width;
            }
            let n = &mut self.nodes[c as usize];
            let resized = !n.placed || n.laid.w != f.width || n.laid.h != f.height;
            let changed = n.frame != f || !n.placed;
            n.frame = f;
            n.placed = true;
            let again = resized || n.needs_place || n.subtree;
            if changed {
                self.moved_node(c);
            }
            if again {
                self.tasks.push(Task::Place { e: c, start: NONE });
            }
        }
        self.placed = placed;
    }

    fn moved_node(&mut self, e: u32) {
        let n = &mut self.nodes[e as usize];
        if !n.has(self.tick, MOVED) {
            n.set(self.tick, MOVED);
            self.moved.push(e);
        }
    }

    fn kid(&self, e: u32, i: usize) -> u32 {
        self.kids[self.nodes[e as usize].kids.0 as usize + i]
    }

    fn count(&self, e: u32) -> usize {
        self.nodes[e as usize].kids.1 as usize
    }

    fn kind(&self, e: u32) -> NodeKind {
        self.nodes[e as usize].kind
    }

    fn shape(&self, e: u32) -> &Shape {
        &self.shapes[self.nodes[e as usize].shape as usize]
    }

    fn intern(&mut self, template: u32, shape: &Shape) -> u32 {
        let recent = self.recent_shapes.get(template as usize).copied().unwrap_or(NONE);
        let at = if recent != NONE && self.shape_uses[recent as usize] > 0 && self.raw[recent as usize] == *shape {
            recent
        } else if *shape == self.raw[0] {
            0
        } else {
            let rounded = shape.rounded(self.pixels(), self.halves_up);
            let at = match self.free_shapes.pop() {
                Some(at) => {
                    self.raw[at as usize] = *shape;
                    self.shapes[at as usize] = rounded;
                    at
                }
                None => {
                    self.raw.push(*shape);
                    self.shapes.push(rounded);
                    self.shape_uses.push(0);
                    (self.shapes.len() - 1) as u32
                }
            };
            if template != NONE {
                if self.recent_shapes.len() <= template as usize {
                    self.recent_shapes.resize(template as usize + 1, NONE);
                }
                self.recent_shapes[template as usize] = at;
            }
            at
        };
        self.shape_uses[at as usize] += 1;
        at
    }

    fn release(&mut self, at: u32) {
        let uses = &mut self.shape_uses[at as usize];
        *uses = uses.saturating_sub(1);
        if *uses == 0 && at != 0 {
            self.free_shapes.push(at);
        }
    }

    fn set_shape(&mut self, e: u32, template: u32, shape: &Shape) {
        let at = self.intern(template, shape);
        let old = mem::replace(&mut self.nodes[e as usize].shape, at);
        self.release(old);
    }

    fn size_run(&mut self, env: &mut Env, e: u32, p: Size) -> Option<Answer> {
        self.measured_items += 1;
        let s = self.shapes[self.nodes[e as usize].shape as usize];
        let mut q = p;
        let (mut width, mut height) = (s.width, s.height);
        if let Some(m) = s.margin {
            q.w = (p.w - m.h()).max(0.0);
            q.h = (p.h - m.v()).max(0.0);
        }
        if let Some(f) = s.width_part
            && q.w.is_finite()
        {
            width = Some(half_down(q.w * f, self.pixels()));
        }
        if let Some(f) = s.height_part
            && q.h.is_finite()
        {
            height = Some(half_down(q.h * f, self.pixels()));
        }
        let mut a = self.size_in(env, e, &s, q, width, height)?;
        if let Some(m) = s.margin {
            a.w = (a.w + m.h()).max(0.0);
            a.h = (a.h + m.v()).max(0.0);
            a.first += m.top;
            a.last += m.top;
        }
        let measured = self.count(e) == 0 && measured(self.kind(e));
        a.w = self.pixel(a.w, measured);
        a.h = self.pixel(a.h, measured);
        Some(a)
    }

    fn pixels(&self) -> f64 {
        if self.scale > 0.0 && self.scale.is_finite() { self.scale } else { 1.0 }
    }

    fn whole(&self, v: f64) -> f64 {
        whole(v, self.pixels(), self.halves_up)
    }

    fn gap(&self, spacing: Option<f64>, otherwise: f64) -> f64 {
        spacing.unwrap_or_else(|| self.whole(otherwise))
    }

    fn pixel(&self, v: f64, up: bool) -> f64 {
        if !v.is_finite() || v == INF {
            return v;
        }
        let scale = self.pixels();
        if up { (v * scale - 1e-6).ceil() / scale } else { (v * scale).round() / scale }
    }

    fn on_pixels(&self, r: Rect) -> Rect {
        let scale = self.pixels();
        let at = |v: f64| if v.is_finite() { (v * scale).round() / scale } else { v };
        Rect { x: at(r.x), y: at(r.y), width: at(r.width).max(0.0), height: at(r.height).max(0.0) }
    }

    fn size_in(
        &mut self,
        env: &mut Env,
        e: u32,
        s: &Shape,
        p: Size,
        width: Option<f64>,
        height: Option<f64>,
    ) -> Option<Answer> {
        let pad = s.padding;
        let mut inner = p;
        if let Some(w) = width
            && w.is_finite()
        {
            inner.w = w;
        }
        if let Some(w) = s.max_width
            && w.is_finite()
        {
            inner.w = inner.w.min(w);
        }
        if let Some(h) = height
            && h.is_finite()
        {
            inner.h = h;
        }
        if let Some(h) = s.max_height
            && h.is_finite()
        {
            inner.h = inner.h.min(h);
        }
        inner.w = (inner.w - pad.h()).max(0.0);
        inner.h = (inner.h - pad.v()).max(0.0);
        let content = self.arrange(env, e, inner, false)?;
        let mut w = content.w + pad.h();
        let mut h = content.h + pad.v();
        match width {
            Some(fw) => {
                w = if fw.is_finite() {
                    fw
                } else if p.w.is_finite() {
                    p.w
                } else {
                    w
                }
            }
            None if s.max_width == Some(INF) && p.w.is_finite() => w = w.max(p.w),
            None => {}
        }
        match height {
            Some(fh) => {
                h = if fh.is_finite() {
                    fh
                } else if p.h.is_finite() {
                    p.h
                } else {
                    h
                }
            }
            None if s.max_height == Some(INF) && p.h.is_finite() => h = h.max(p.h),
            None => {}
        }
        let held = |v: f64, least: Option<f64>, most: Option<f64>, offered: f64| {
            let mut v = v;
            if let Some(m) = most
                && m.is_finite()
            {
                v = v.min(m);
            }
            match least {
                Some(m) if m.is_finite() => v.max(m),
                Some(_) if offered.is_finite() => v.max(offered),
                _ => v,
            }
        };
        let held_w = |v: f64| held(v, s.min_width, s.max_width, p.w);
        let held_h = |v: f64| held(v, s.min_height, s.max_height, p.h);
        let scale = self.pixels();
        let fills_w = width.is_none() && s.max_width == Some(INF) && p.w.is_finite();
        let fills_h = height.is_none() && s.max_height == Some(INF) && p.h.is_finite();
        match s.aspect.filter(|&a| a > 0.0) {
            Some(a)
                if height.is_none()
                    && (width.is_some()
                        || fills_w
                        || (!fills_h && (content.h == 0.0 || self.square_by_default(e, p)))) =>
            {
                w = held_w(w);
                h = half_down(w / a, scale);
                let c = held_h(h);
                if c != h {
                    h = c;
                    w = half_down(h * a, scale);
                }
            }
            Some(a) if width.is_none() && (height.is_some() || fills_h) => {
                h = held_h(h);
                w = half_down(h * a, scale);
                let c = held_w(w);
                if c != w {
                    w = c;
                    h = half_down(w / a, scale);
                }
            }
            _ => {
                w = held_w(w);
                h = held_h(h);
            }
        }
        Some(Answer { w: w.max(0.0), h: h.max(0.0), first: content.first + pad.top, last: content.last + pad.top })
    }

    fn square_by_default(&self, e: u32, offered: Size) -> bool {
        !offered.h.is_finite() && matches!(self.kind(e), NodeKind::Rect | NodeKind::Circle | NodeKind::Particles)
    }

    fn place_run(&mut self, env: &mut Env, e: u32) -> Option<()> {
        let n = &self.nodes[e as usize];
        let f = n.frame;
        let pad = self.shapes[n.shape as usize].padding;
        let inner = Size { w: (f.width - pad.h()).max(0.0), h: (f.height - pad.v()).max(0.0) };
        let full = n.needs_place || n.laid.w != f.width || n.laid.h != f.height;
        if !full {
            let turned = n.right_to_left();
            for i in 0..self.count(e) {
                let c = self.kid(e, i);
                let k = &self.nodes[c as usize];
                if k.needs_place || k.subtree {
                    let mut r = k.frame;
                    if turned {
                        r.x = f.width - r.x - r.width;
                    }
                    self.placed.push((c, r));
                }
            }
            for k in 0..self.placed.len() {
                let (c, r) = self.placed[k];
                if let Some(m) = self.shapes[self.nodes[c as usize].shape as usize].margin {
                    self.placed[k].1 =
                        Rect { x: r.x - m.leading, y: r.y - m.top, width: r.width + m.h(), height: r.height + m.v() };
                }
            }
            return Some(());
        }
        if draws_inside(n.kind) && (n.kind == NodeKind::Text || self.count(e) == 0) {
            let tick = self.tick;
            let n = &mut self.nodes[e as usize];
            let x = if n.right_to_left() { pad.trailing } else { pad.leading };
            let place = Rect { x, y: pad.top, width: inner.w, height: inner.h };
            if n.text_box != place {
                n.text_box = place;
                n.set(tick, RETEXT);
                self.moved_node(e);
            }
            return Some(());
        }
        if self.count(e) == 0 && !n.kind.is_scroll() {
            return Some(());
        }
        self.arrange(env, e, inner, true).map(|_| ())
    }

    fn arrange(&mut self, env: &mut Env, e: u32, inner: Size, place: bool) -> Option<Answer> {
        let s = self.shapes[self.nodes[e as usize].shape as usize];
        let origin = (s.padding.leading, s.padding.top);
        let kind = self.kind(e);
        let empty = self.count(e) == 0;
        match kind {
            NodeKind::Vstack
            | NodeKind::Hstack
            | NodeKind::Button
            | NodeKind::Fits
            | NodeKind::Zstack
            | NodeKind::Group
                if empty =>
            {
                Some(Answer::of(0.0, 0.0))
            }
            NodeKind::Scene3D if empty && !s.scene => Some(Answer::of(0.0, 0.0)),
            NodeKind::Vstack => self.stack(env, e, inner, true, self.gap(s.spacing, 8.0), place, origin),
            NodeKind::Hstack => self.stack(env, e, inner, false, self.gap(s.spacing, 8.0), place, origin),
            NodeKind::Button => self.stack(env, e, inner, false, self.gap(s.spacing, 6.0), place, origin),
            NodeKind::List if s.grid => self.grid_list(env, e, inner, place, origin),
            NodeKind::List => self.list(env, e, inner, place, origin, false),
            NodeKind::Hlist => self.list(env, e, inner, place, origin, true),
            NodeKind::Fits => self.fits(env, e, inner, place, origin),
            NodeKind::Scroll => self.scroll(env, e, inner, place, origin),
            NodeKind::Hscroll if s.pager => self.pages(env, e, inner, place, origin),
            NodeKind::Hscroll => self.hscroll(env, e, inner, place, origin),
            NodeKind::Grid => self.grid(env, e, inner, place, origin),
            NodeKind::Wrap => self.wrap(env, e, inner, place, origin),
            NodeKind::Scene3D if s.scene => Some(Answer::of(
                if inner.w.is_finite() { inner.w } else { 320.0 },
                if inner.h.is_finite() { inner.h } else { 320.0 },
            )),
            NodeKind::Zstack | NodeKind::Group | NodeKind::Scene3D => self.overlay(env, e, inner, place, origin),
            _ => Some(self.leaf(env, e, inner)),
        }
    }

    fn leaf(&mut self, env: &mut Env, e: u32, inner: Size) -> Answer {
        let kind = self.kind(e);
        let look = env.drawing.look_of(e);
        let fill_w = |fallback: f64| if inner.w.is_finite() { inner.w } else { fallback };
        let mut asked = |fallback: Answer| -> Answer {
            match look.and_then(|l| env.host.measure(l, inner.w, inner.h)) {
                Some((w, h)) if w.is_finite() && h.is_finite() => Answer::of(w.max(0.0), h.max(0.0)),
                _ => fallback,
            }
        };
        match kind {
            NodeKind::Text => match look.map(|l| &l.content) {
                Some(Content::Text(t)) => {
                    self.measured_texts += 1;
                    let m = env.host.measure_text(t, inner.w);
                    let ok = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
                    let line = |v: f64| if v.is_finite() { v } else { f64::NAN };
                    Answer { w: ok(m.width), h: ok(m.height), first: line(m.baseline), last: line(m.last_baseline) }
                }
                _ => Answer::of(0.0, 0.0),
            },
            NodeKind::Image => asked(Answer::of(0.0, 0.0)),
            NodeKind::Media if self.shape(e).height.is_none() => asked(Answer::of(0.0, 0.0)),
            NodeKind::Toggle => asked(Answer::of(44.0, 24.0)),
            NodeKind::CheckBox | NodeKind::RadioButton | NodeKind::Spinner => asked(Answer::of(20.0, 20.0)),
            NodeKind::Slider => asked(Answer::of(fill_w(160.0), 22.0)),
            NodeKind::Progress => asked(Answer::of(fill_w(160.0), 6.0)),
            NodeKind::Segments => {
                let count = match look.map(|l| &l.content) {
                    Some(Content::Control(c)) => c.titles.len().max(1),
                    _ => 1,
                };
                let compact = self.shape(e).compact;
                asked(Answer::of(count as f64 * 68.0 + 6.0, if compact { 30.0 } else { 40.0 }))
            }
            NodeKind::ComboBox => asked(Answer::of(64.0, 32.0)),
            NodeKind::TextField => asked(Answer::of(fill_w(200.0), 28.0)),
            NodeKind::SearchField => asked(Answer::of(fill_w(200.0), 30.0)),
            NodeKind::Divider => {
                let parent = self.nodes[e as usize].parent;
                let across = parent != NONE
                    && matches!(
                        self.kind(parent),
                        NodeKind::Hstack | NodeKind::Hlist | NodeKind::Hscroll | NodeKind::Wrap | NodeKind::Button
                    );
                if across {
                    Answer::of(1.0, if inner.h.is_finite() { inner.h } else { 16.0 })
                } else {
                    Answer::of(fill_w(0.0), 1.0)
                }
            }
            NodeKind::Rect | NodeKind::Circle | NodeKind::Particles => {
                let w = if inner.w.is_finite() {
                    inner.w
                } else if inner.h.is_finite() {
                    inner.h
                } else {
                    0.0
                };
                let h = if inner.h.is_finite() { inner.h } else { w };
                let s = self.shape(e);
                if kind == NodeKind::Circle && (s.width.is_none() || s.height.is_none()) {
                    let d = w.min(h);
                    Answer::of(d, d)
                } else {
                    Answer::of(w, h)
                }
            }
            _ => Answer::of(0.0, 0.0),
        }
    }

    fn fixed_spacer(&self, c: u32, vertical: bool) -> bool {
        let s = self.shape(c);
        self.kind(c) == NodeKind::Spacer && (if vertical { s.height } else { s.width }).is_some_and(f64::is_finite)
    }

    fn flexible(&self, c: u32, vertical: bool) -> bool {
        let mut at = c;
        let mut stack_end = 0usize;
        let mut pending: [u32; 16] = [NONE; 16];
        loop {
            let s = self.shape(at);
            if !self.fixed_spacer(at, vertical)
                && (self.kind(at) == NodeKind::Spacer
                    || s.grow > 0.0
                    || (if vertical { s.max_height } else { s.max_width }) == Some(INF))
            {
                return true;
            }
            if vertical && self.kind(at) == NodeKind::Fits && !self.fixed_spacer(at, vertical) {
                for i in 0..self.count(at) {
                    if stack_end < pending.len() {
                        pending[stack_end] = self.kid(at, i);
                        stack_end += 1;
                    }
                }
            }
            if stack_end == 0 {
                return false;
            }
            stack_end -= 1;
            at = pending[stack_end];
        }
    }

    fn rigid(&self, c: u32) -> bool {
        let s = self.shape(c);
        matches!(
            self.kind(c),
            NodeKind::Image
                | NodeKind::Toggle
                | NodeKind::CheckBox
                | NodeKind::RadioButton
                | NodeKind::Spinner
                | NodeKind::Circle
                | NodeKind::Media
                | NodeKind::Segments
                | NodeKind::ComboBox
        ) || s.width.is_some_and(f64::is_finite)
            || s.width_part.is_some()
    }

    fn percent_main(&self, c: u32, vertical: bool, main: f64) -> f64 {
        let s = self.shape(c);
        if (if vertical { s.height_part } else { s.width_part }).is_some() { main } else { INF }
    }

    #[allow(clippy::too_many_arguments)]
    fn stack(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        vertical: bool,
        spacing: f64,
        place: bool,
        origin: (f64, f64),
    ) -> Option<Answer> {
        let mut sizes = mem::take(&mut self.sizes);
        let mut flex = mem::take(&mut self.flex);
        let mut order = mem::take(&mut self.order);
        let found = self.stack_in(env, e, inner, vertical, spacing, place, origin, &mut sizes, &mut flex, &mut order);
        self.sizes = sizes;
        self.flex = flex;
        self.order = order;
        found
    }

    #[allow(clippy::too_many_arguments)]
    fn stack_in(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        vertical: bool,
        spacing: f64,
        place: bool,
        origin: (f64, f64),
        sizes: &mut Vec<Answer>,
        flex: &mut Vec<usize>,
        shrink: &mut Vec<usize>,
    ) -> Option<Answer> {
        let n = self.count(e);
        let scale = self.pixels();
        let main_avail = if vertical { inner.h } else { inner.w };
        let cross_avail = if vertical { inner.w } else { inner.h };
        let proposal =
            |main: f64| if vertical { Size { w: cross_avail, h: main } } else { Size { w: main, h: cross_avail } };
        let main_of = |a: &Answer| if vertical { a.h } else { a.w };
        let total_spacing = spacing * (n as f64 - 1.0);
        sizes.clear();
        sizes.resize(n, Answer::of(0.0, 0.0));
        flex.clear();
        shrink.clear();
        let mut used = total_spacing;
        let mut percent_fill = false;
        let mut waiting = false;
        if vertical || !main_avail.is_finite() {
            for (i, size) in sizes.iter_mut().enumerate() {
                let c = self.kid(e, i);
                if self.flexible(c, vertical) && main_avail.is_finite() {
                    flex.push(i);
                    continue;
                }
                let pm = self.percent_main(c, vertical, main_avail);
                if pm.is_finite() {
                    percent_fill = true;
                }
                match self.ask(env, c, proposal(pm)) {
                    Some(a) => *size = a,
                    None => {
                        waiting = true;
                        continue;
                    }
                }
                if self.kind(c) == NodeKind::Spacer && !self.fixed_spacer(c, vertical) {
                    flex.push(i);
                }
                used += main_of(&*size);
            }
            if waiting {
                return None;
            }
        } else {
            for (i, size) in sizes.iter_mut().enumerate() {
                let c = self.kid(e, i);
                if self.flexible(c, false) {
                    flex.push(i);
                } else if self.rigid(c) {
                    let pm = self.percent_main(c, false, main_avail);
                    if pm.is_finite() {
                        percent_fill = true;
                    }
                    match self.ask(env, c, proposal(pm)) {
                        Some(a) => {
                            *size = a;
                            used += a.w;
                        }
                        None => waiting = true,
                    }
                } else {
                    shrink.push(i);
                }
            }
            for &i in shrink.iter() {
                let c = self.kid(e, i);
                match self.ask(env, c, proposal(INF)) {
                    Some(a) => sizes[i] = a,
                    None => waiting = true,
                }
            }
            if waiting {
                return None;
            }
            let ideal: f64 = shrink.iter().map(|&i| sizes[i].w).sum();
            let left = (main_avail - used).max(0.0);
            if ideal <= left {
                for &i in shrink.iter() {
                    let c = self.kid(e, i);
                    match self.ask(env, c, proposal(sizes[i].w)) {
                        Some(a) => sizes[i] = a,
                        None => waiting = true,
                    }
                }
                if waiting {
                    return None;
                }
                used += shrink.iter().map(|&i| sizes[i].w).sum::<f64>();
            } else if shrink.len() == 1 {
                let i = shrink[0];
                let c = self.kid(e, i);
                let a = self.ask(env, c, proposal(sizes[i].w.min(left)))?;
                sizes[i] = a;
                used += a.w;
            } else {
                let priority = |layout: &Layout, i: usize| layout.shape(layout.kid(e, i)).priority;
                shrink.sort_by(|&a, &b| {
                    priority(self, b)
                        .total_cmp(&priority(self, a))
                        .then(sizes[a].w.total_cmp(&sizes[b].w))
                        .then(a.cmp(&b))
                });
                let mut remaining = left;
                let total = shrink.len();
                let mut count = total;
                let mut group_end = 0;
                for position in 0..total {
                    let i = shrink[position];
                    let p = priority(self, i);
                    if position == group_end {
                        group_end += 1;
                        while group_end < total && priority(self, shrink[group_end]) == p {
                            group_end += 1;
                        }
                    }
                    let lower = total - group_end;
                    let share =
                        if lower > 0 && lower == count - 1 { remaining } else { down(remaining / count as f64, scale) };
                    let c = self.kid(e, i);
                    let a = self.ask(env, c, proposal(sizes[i].w.min(share.max(0.0))))?;
                    sizes[i] = a;
                    remaining -= a.w;
                    used += a.w;
                    count -= 1;
                }
            }
        }
        if main_avail.is_finite() {
            let weight = |layout: &Layout, c: u32| {
                let g = layout.shape(c).grow;
                g.max(if layout.kind(c) == NodeKind::Spacer || g == 0.0 { 1.0 } else { 0.0 })
            };
            let mut spacers = 0.0;
            let mut total = 0.0;
            for &i in flex.iter() {
                let c = self.kid(e, i);
                if self.kind(c) == NodeKind::Spacer && vertical {
                    spacers += main_of(&sizes[i]);
                }
                total += weight(self, c);
            }
            let mut free = (main_avail - used + spacers).max(0.0);
            for &i in flex.iter() {
                if total <= 0.0 {
                    break;
                }
                let c = self.kid(e, i);
                let w = weight(self, c);
                let share = down(free * w / total, scale);
                let s = self.ask(env, c, proposal(share))?;
                let m = if self.kind(c) == NodeKind::Spacer { share } else { main_of(&s).max(share) };
                sizes[i] = if vertical { Answer { h: m, ..s } } else { Answer { w: m, ..s } };
                free = (free - m).max(0.0);
                total -= w;
            }
            used = total_spacing + sizes.iter().map(main_of).sum::<f64>();
        }
        let mut cross = sizes.iter().map(|a| if vertical { a.w } else { a.h }).fold(0.0, f64::max);
        let content_main = if percent_fill && used < main_avail { main_avail } else { used };
        let baseline = if vertical { Baseline::None } else { self.shape(e).baseline() };
        let line = |a: &Answer| match baseline {
            Baseline::Last => pick(a.last, a.h),
            _ => pick(a.first, a.h),
        };
        let mut ascent = 0.0f64;
        if baseline != Baseline::None {
            let mut descent = 0.0f64;
            for a in sizes.iter() {
                let b = line(a);
                ascent = ascent.max(b);
                descent = descent.max(a.h - b);
            }
            cross = cross.max(ascent + descent);
        }
        let align = self.shape(e).alignment(if vertical { 0 } else { 1 });
        let cross_box = if cross_avail.is_finite() { cross_avail } else { cross };
        let axis = if vertical { 0 } else { 1 };
        let own_of =
            |layout: &Layout, c: u32| layout.shape(c).align_self.map_or(align, |a| if axis == 0 { a.0 } else { a.1 });
        let fills = |layout: &Layout, c: u32, own: Side| {
            let s = layout.shape(c);
            own == Side::Stretch
                || (if vertical { s.max_width } else { s.max_height }) == Some(INF)
                || layout.kind(c) == NodeKind::Divider
        };
        if place {
            let free = if main_avail.is_finite() { main_avail - used } else { 0.0 };
            let mut pos = 0.0;
            let (mut extra, mut gaps) = (0.0, 0usize);
            if free > 0.0 && flex.is_empty() {
                match self.shape(e).justify {
                    Justify::Start => {}
                    Justify::End => pos = free,
                    Justify::Between => (extra, gaps) = (free, n - 1),
                    Justify::Center => pos = down(free / 2.0, scale),
                }
            }
            for (i, s) in sizes.iter().enumerate() {
                let c = self.kid(e, i);
                let mut gap = spacing;
                if gaps > 0 {
                    let share = down(extra / gaps as f64, scale);
                    gap += share;
                    extra -= share;
                    gaps -= 1;
                }
                let own = own_of(self, c);
                let fill = fills(self, c, own);
                if vertical {
                    let w = if fill { cross_box } else { s.w };
                    let x = offset(scale, own, cross_box - w);
                    self.put(c, origin.0 + x, origin.1 + pos, w, s.h);
                    pos += s.h + gap;
                } else if baseline != Baseline::None && self.shape(c).align_self.is_none() {
                    self.put(c, origin.0 + pos, origin.1 + ascent - line(s), s.w, s.h);
                    pos += s.w + gap;
                } else {
                    let h = if fill { cross_box } else { s.h };
                    let y = offset(scale, own, cross_box - h);
                    self.put(c, origin.0 + pos, origin.1 + y, s.w, h);
                    pos += s.w + gap;
                }
            }
        }
        let (first, last) = if vertical {
            let lead = sizes[..n - 1].iter().map(|a| a.h + spacing).sum::<f64>();
            (sizes[0].first, lead + sizes[n - 1].last)
        } else if baseline != Baseline::None {
            let mut first = f64::NAN;
            let mut last = f64::NAN;
            for a in sizes.iter() {
                let top = ascent - line(a);
                if !a.first.is_nan() {
                    first = if first.is_nan() { top + a.first } else { first.min(top + a.first) };
                }
                if !a.last.is_nan() {
                    last = if last.is_nan() { top + a.last } else { last.max(top + a.last) };
                }
            }
            (first, last)
        } else {
            let c = self.kid(e, 0);
            let a = sizes[0];
            let own = own_of(self, c);
            let top = if fills(self, c, own) { 0.0 } else { offset(scale, own, cross_box - a.h) };
            (top + a.first, top + a.last)
        };
        Some(if vertical {
            Answer { w: cross, h: content_main, first, last }
        } else {
            Answer { w: content_main, h: cross, first, last }
        })
    }

    fn overlay(&mut self, env: &mut Env, e: u32, inner: Size, place: bool, origin: (f64, f64)) -> Option<Answer> {
        let n = self.count(e);
        let mut sizes = mem::take(&mut self.sizes);
        sizes.clear();
        let mut waiting = false;
        for i in 0..n {
            let c = self.kid(e, i);
            match self.ask(env, c, inner) {
                Some(a) => sizes.push(a),
                None => {
                    waiting = true;
                    sizes.push(Answer::of(0.0, 0.0));
                }
            }
        }
        if waiting {
            self.sizes = sizes;
            return None;
        }
        let w = sizes.iter().map(|a| a.w).fold(0.0, f64::max);
        let h = sizes.iter().map(|a| a.h).fold(0.0, f64::max);
        let scale = self.pixels();
        let s = self.shapes[self.nodes[e as usize].shape as usize];
        let (ax, ay) = (s.alignment(0), s.alignment(1));
        let box_w = if inner.w.is_finite() { inner.w } else { w };
        let box_h = if inner.h.is_finite() { inner.h } else { h };
        if place {
            for (i, a) in sizes.iter().enumerate() {
                let c = self.kid(e, i);
                let cs = self.shape(c);
                let cw = if cs.max_width == Some(INF) { box_w } else { a.w };
                let ch = if cs.max_height == Some(INF) { box_h } else { a.h };
                let (sx, sy) = cs.align_self.unwrap_or((ax, ay));
                self.put(
                    c,
                    origin.0 + offset(scale, sx, inner.w - cw),
                    origin.1 + offset(scale, sy, inner.h - ch),
                    cw,
                    ch,
                );
            }
        }
        let a0 = sizes[0];
        let top = offset(scale, ay, inner.h - a0.h);
        self.sizes = sizes;
        Some(Answer { w, h, first: top + a0.first, last: top + a0.last })
    }

    fn fits(&mut self, env: &mut Env, e: u32, inner: Size, place: bool, origin: (f64, f64)) -> Option<Answer> {
        let n = self.count(e);
        let mut choice = n - 1;
        let mut chosen = Answer::of(0.0, 0.0);
        for i in 0..n {
            let c = self.kid(e, i);
            if i + 1 < n && inner.w.is_finite() {
                let natural = self.ask(env, c, Size { w: INF, h: INF })?;
                if natural.w > inner.w + 0.5 {
                    continue;
                }
            }
            choice = i;
            chosen = self.ask(env, c, Size { w: inner.w, h: INF })?;
            break;
        }
        let c = self.kid(e, choice);
        if inner.h.is_finite() {
            let fill = self.shape(c).max_height == Some(INF)
                || (self.nodes[e as usize].parent != NONE
                    && self.kind(self.nodes[e as usize].parent) == NodeKind::Vstack
                    && self.flexible(c, true));
            if fill {
                let a = self.ask(env, c, inner)?;
                chosen = Answer { w: a.w, h: inner.h, ..a };
            } else if chosen.h > inner.h {
                chosen = self.ask(env, c, inner)?;
            }
        }
        if place {
            let node = &mut self.nodes[e as usize];
            if node.choice != choice as u32 {
                node.choice = choice as u32;
            }
            for i in 0..n {
                let k = self.kid(e, i);
                let lost = i != choice;
                if self.nodes[k as usize].lost != lost {
                    self.nodes[k as usize].lost = lost;
                    self.choices = true;
                }
                if lost {
                    self.put(k, origin.0, origin.1, 0.0, 0.0);
                } else {
                    let w = if self.shape(k).max_width == Some(INF) && inner.w.is_finite() {
                        inner.w
                    } else {
                        chosen.w.min(if inner.w.is_finite() { inner.w } else { chosen.w })
                    };
                    self.put(k, origin.0, origin.1, w, chosen.h);
                }
            }
        }
        Some(chosen)
    }

    fn batch(&mut self, env: &mut Env, e: u32, p: Size) -> Option<Vec<Answer>> {
        let mut sizes = mem::take(&mut self.sizes);
        sizes.clear();
        let mut waiting = false;
        for i in 0..self.count(e) {
            let c = self.kid(e, i);
            match self.ask(env, c, p) {
                Some(a) => sizes.push(a),
                None => {
                    waiting = true;
                    sizes.push(Answer::of(0.0, 0.0));
                }
            }
        }
        if waiting {
            self.sizes = sizes;
            return None;
        }
        Some(sizes)
    }

    fn list(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        place: bool,
        origin: (f64, f64),
        across: bool,
    ) -> Option<Answer> {
        let spacing = self.shape(e).spacing.unwrap_or(0.0);
        let width = if across { inner.h } else { inner.w };
        let p = if across { Size { w: INF, h: width } } else { Size { w: width, h: INF } };
        let sizes = self.batch(env, e, p)?;
        let mut y = 0.0;
        let mut most = 0.0f64;
        self.open_rows.clear();
        let (mut first, mut last) = (f64::NAN, f64::NAN);
        let mut hosted = false;
        for (i, a) in sizes.iter().enumerate() {
            let c = self.kid(e, i);
            let tag = (self.nodes[c as usize].lazy, self.nodes[c as usize].row);
            hosted |= tag.0 != NONE;
            y = self.enter_row(tag, y, if i > 0 { spacing } else { 0.0 }, spacing, 1, place);
            let (main, cross) = if across { (a.w, a.h) } else { (a.h, a.w) };
            if place {
                let cross = if width.is_finite() { width } else { cross };
                if across {
                    self.put(c, origin.0 + y, origin.1, main, cross);
                } else {
                    self.put(c, origin.0, origin.1 + y, cross, main);
                }
            }
            if i == 0 {
                first = y + a.first;
            }
            last = y + a.last;
            y += main;
            most = most.max(cross);
        }
        y = self.enter_row((NONE, 0), y, 0.0, spacing, 1, place);
        if !hosted {
            y += self.unbuilt_rows(env.items, e, y, spacing, place);
        }
        let cross = if width.is_finite() { width } else { most };
        self.sizes = sizes;
        Some(if across { Answer::of(y, cross) } else { Answer { w: cross, h: y, first, last } })
    }

    fn unbuilt_rows(&mut self, items: &Items, host: u32, start: f64, spacing: f64, place: bool) -> f64 {
        let stamp = self.stamp;
        let mut height = 0.0;
        for region in &mut self.regions {
            if region.free || region.host != host || region.heights.is_empty() {
                continue;
            }
            let live = self.nodes.get(region.item as usize).is_some_and(|n| n.live && n.id == region.id);
            if !live || items.lazy(region.item).is_none() {
                continue;
            }
            if place {
                region.start = start + height;
                region.placed = stamp;
            }
            if region.parent.0 == NONE {
                height += region.heights.offset(region.heights.len(), spacing);
            }
        }
        height
    }

    #[inline]
    fn enter_row(&mut self, tag: (u32, u64), y: f64, gap: f64, spacing: f64, columns: u64, place: bool) -> f64 {
        match self.open_rows.last_mut() {
            None if tag.0 == NONE => y + gap,
            Some(open) if open.region == tag.0 && columns == 1 && tag.1 == open.row + 1 => {
                if place {
                    self.measured.push((open.region, open.row, y - open.top));
                }
                (open.row, open.top) = (tag.1, y + gap);
                y + gap
            }
            _ => self.enter_any_row(tag, y, gap, spacing, columns, place),
        }
    }

    fn enter_any_row(&mut self, tag: (u32, u64), mut y: f64, gap: f64, spacing: f64, columns: u64, place: bool) -> f64 {
        let (scale, halves_up) = (self.pixels(), self.halves_up);
        match self.open_rows.last_mut() {
            Some(open) if open.region == tag.0 => {
                let row = tag.1 / columns;
                if row == open.row {
                    return y + gap;
                }
                if place {
                    self.measured.push((open.region, open.row, y - open.top));
                }
                y += gap;
                if row > open.row + 1 {
                    let heights = &self.regions[tag.0 as usize].heights;
                    y = whole(
                        y + heights.offset(row, spacing) - heights.offset(open.row + 1, spacing),
                        scale,
                        halves_up,
                    );
                }
                (open.row, open.top) = (row, y);
                return y;
            }
            _ => {}
        }
        let mut path = mem::take(&mut self.row_path);
        path.clear();
        let mut at = tag;
        while at.0 != NONE {
            path.push((at.0, at.1 / columns));
            at = self.regions[at.0 as usize].parent;
        }
        path.reverse();
        let shared = self.open_rows.iter().zip(&path).take_while(|(o, p)| (o.region, o.row) == **p).count();
        let mut left = None;
        while self.open_rows.len() > shared
            && let Some(open) = self.open_rows.pop()
        {
            if place {
                self.measured.push((open.region, open.row, y - open.top));
            }
            if self.open_rows.len() == shared && path.get(shared).is_some_and(|p| p.0 == open.region) {
                left = Some(open.row);
            } else {
                y = whole(y + self.rows_after(open.region, open.row, spacing), scale, halves_up);
            }
        }
        y += gap;
        for &(region, row) in &path[shared..] {
            let stamp = self.stamp;
            let r = &mut self.regions[region as usize];
            if r.columns != columns {
                r.columns = columns;
                r.heights = Heights::new(r.list.len.div_ceil(columns));
            }
            if let Some(last) = left.take() {
                if row > last + 1 {
                    y = whole(
                        y + r.heights.offset(row, spacing) - r.heights.offset(last + 1, spacing),
                        scale,
                        halves_up,
                    );
                }
            } else {
                if place {
                    r.start = y;
                    r.placed = stamp;
                }
                y = whole(y + r.heights.offset(row, spacing), scale, halves_up);
            }
            self.open_rows.push(OpenRow { region, row, top: y });
        }
        self.row_path = path;
        y
    }

    fn rows_after(&self, region: u32, row: u64, spacing: f64) -> f64 {
        let heights = &self.regions[region as usize].heights;
        heights.offset(heights.len(), spacing) - heights.offset(row + 1, spacing)
    }

    fn grid_list(&mut self, env: &mut Env, e: u32, inner: Size, place: bool, origin: (f64, f64)) -> Option<Answer> {
        let s = self.shapes[self.nodes[e as usize].shape as usize];
        let spacing = self.gap(s.spacing, 8.0);
        let row_spacing = s.row_spacing.unwrap_or(spacing);
        let scale = self.pixels();
        let mut w = if inner.w.is_finite() {
            inner.w
        } else {
            s.columns as f64 * self.whole(80.0) + spacing * (s.columns as f64 - 1.0)
        };
        if let Some(fixed) = s.width
            && fixed.is_finite()
        {
            w = w.min((fixed - s.padding.h()).max(0.0));
        }
        let mut columns_of = s.columns as usize;
        if s.min_cell_width > 0.0 {
            columns_of = (((w + spacing) / (s.min_cell_width + spacing)).floor() as i64).clamp(1, 64) as usize;
        }
        let (cell, extra) = columns((w - spacing * (columns_of as f64 - 1.0)).max(0.0), columns_of, scale);
        let p = Size { w: cell, h: if s.cell_height > 0.0 { s.cell_height } else { INF } };
        let mut sizes = self.batch(env, e, p)?;
        for (k, size) in sizes.iter_mut().enumerate() {
            let c = self.kid(e, k);
            if self.spans(c) {
                let Some(a) = self.ask(env, c, Size { w, h: INF }) else {
                    self.sizes = sizes;
                    return None;
                };
                *size = a;
            }
        }
        let mut y = 0.0;
        let mut k = 0;
        self.open_rows.clear();
        while k < sizes.len() {
            let c = self.kid(e, k);
            let region = self.nodes[c as usize].lazy;
            let line = |l: &Layout, j: usize| {
                let n = &l.nodes[l.kid(e, j) as usize];
                (n.lazy, if n.lazy == NONE { 0 } else { n.row / columns_of as u64 })
            };
            let tag = line(self, k);
            let spans = self.spans(c);
            let mut end = k + 1;
            while !spans && end < sizes.len() && end - k < columns_of && (region == NONE || line(self, end) == tag) {
                let next = self.kid(e, end);
                if region == NONE && (self.nodes[next as usize].lazy != NONE || self.spans(next)) {
                    break;
                }
                end += 1;
            }
            let row = (region, self.nodes[c as usize].row);
            y = self.enter_row(row, y, if k > 0 { row_spacing } else { 0.0 }, row_spacing, columns_of as u64, place);
            let h = if spans {
                sizes[k].h
            } else if s.cell_height > 0.0 {
                s.cell_height
            } else {
                sizes[k..end].iter().map(|a| a.h).fold(0.0, f64::max)
            };
            if place {
                for (j, a) in sizes.iter().enumerate().take(end).skip(k) {
                    let c = self.kid(e, j);
                    let n = &self.nodes[c as usize];
                    let column_at = if n.lazy == NONE { j - k } else { (n.row % columns_of as u64) as usize };
                    let (x, width) = column(cell, extra, columns_of, spacing, column_at, scale);
                    let room = if spans { w } else { width };
                    let cw = if self.shape(c).width.is_none() { room } else { a.w.min(room) };
                    self.put(c, origin.0 + x, origin.1 + y, cw, a.h);
                }
            }
            y += h;
            k = end;
        }
        y = self.enter_row((NONE, 0), y, 0.0, row_spacing, columns_of as u64, place);
        self.sizes = sizes;
        Some(Answer::of(w, y.max(0.0)))
    }

    fn spans(&self, c: u32) -> bool {
        let shape = self.shape(c);
        self.nodes[c as usize].lazy == NONE && (shape.section || shape.sticky != 0)
    }

    fn grid(&mut self, env: &mut Env, e: u32, inner: Size, place: bool, origin: (f64, f64)) -> Option<Answer> {
        let s = self.shapes[self.nodes[e as usize].shape as usize];
        let n = s.columns as usize;
        let spacing = self.gap(s.spacing, 8.0);
        let scale = self.pixels();
        let width = if inner.w.is_finite() { inner.w } else { n as f64 * self.whole(80.0) };
        let (cell, extra) = columns((width - spacing * (n as f64 - 1.0)).max(0.0), n, scale);
        let sizes = self.batch(env, e, Size { w: cell, h: INF })?;
        let mut y = 0.0;
        let mut k = 0;
        while k < sizes.len() {
            let end = sizes.len().min(k + n);
            let h = sizes[k..end].iter().map(|a| a.h).fold(0.0, f64::max);
            if place {
                for j in k..end {
                    let c = self.kid(e, j);
                    let (x, w) = column(cell, extra, n, spacing, j - k, scale);
                    self.put(c, origin.0 + x, origin.1 + y, w, h);
                }
            }
            y += h + spacing;
            k = end;
        }
        self.sizes = sizes;
        Some(Answer::of(width, (y - spacing).max(0.0)))
    }

    fn wrap(&mut self, env: &mut Env, e: u32, inner: Size, place: bool, origin: (f64, f64)) -> Option<Answer> {
        let spacing = self.gap(self.shape(e).spacing, 6.0);
        let limit = if inner.w.is_finite() { inner.w } else { f64::MAX };
        let sizes = self.batch(env, e, Size { w: inner.w, h: INF })?;
        let (mut x, mut y, mut line, mut most) = (0.0, 0.0, 0.0f64, 0.0f64);
        for (i, a) in sizes.iter().enumerate() {
            if x > 0.0 && x + a.w > limit {
                y += line + spacing;
                x = 0.0;
                line = 0.0;
            }
            if place {
                let c = self.kid(e, i);
                self.put(c, origin.0 + x, origin.1 + y, a.w, a.h);
            }
            x += a.w + spacing;
            line = line.max(a.h);
            most = most.max(x - spacing);
        }
        self.sizes = sizes;
        Some(Answer::of(most, y + line))
    }

    fn scroll(&mut self, env: &mut Env, e: u32, inner: Size, place: bool, origin: (f64, f64)) -> Option<Answer> {
        let sizes = self.batch(env, e, Size { w: inner.w, h: INF })?;
        let own = *self.shape(e);
        let mut y = own.inset_top;
        let mut w = 0.0f64;
        if place && inner.h.is_finite() && own.bottom {
            let mut total = own.inset_top + own.inset_bottom;
            let mut fills = false;
            for (i, a) in sizes.iter().enumerate() {
                total += a.h;
                fills |= self.shape(self.kid(e, i)).max_height == Some(INF);
            }
            if !fills {
                y += (inner.h - total).max(0.0);
            }
        }
        for (i, a) in sizes.iter().enumerate() {
            let c = self.kid(e, i);
            let s = self.shape(c);
            let fills = s.max_height == Some(INF) && inner.h.is_finite();
            let h = if fills { a.h.max(inner.h - y - own.inset_bottom) } else { a.h };
            if place {
                let cw = if inner.w.is_finite() {
                    a.w.max(if s.max_width == Some(INF) { inner.w } else { a.w })
                } else {
                    a.w
                };
                self.put(c, origin.0, origin.1 + y, cw, h);
            }
            y += h;
            w = w.max(a.w);
        }
        self.sizes = sizes;
        y += own.inset_bottom;
        if place {
            self.record(e, w, y + own.padding.v(), 0.0);
        }
        Some(Answer::of(if inner.w.is_finite() { inner.w } else { w }, if inner.h.is_finite() { inner.h } else { y }))
    }

    fn hscroll(&mut self, env: &mut Env, e: u32, inner: Size, place: bool, origin: (f64, f64)) -> Option<Answer> {
        let sizes = self.batch(env, e, Size { w: INF, h: inner.h })?;
        let mut x = 0.0;
        let mut h = 0.0f64;
        for (i, a) in sizes.iter().enumerate() {
            let c = self.kid(e, i);
            let ch = if self.shape(c).max_height == Some(INF) && inner.h.is_finite() { inner.h } else { a.h };
            if place {
                self.put(c, origin.0 + x, origin.1, a.w, ch);
            }
            x += a.w;
            h = h.max(ch);
        }
        self.sizes = sizes;
        if place {
            let pad = self.shape(e).padding;
            self.record(e, x + pad.h(), if inner.h.is_finite() { inner.h } else { h } + pad.v(), 0.0);
        }
        Some(Answer::of(if inner.w.is_finite() { inner.w } else { x }, if inner.h.is_finite() { inner.h } else { h }))
    }

    fn pages(&mut self, env: &mut Env, e: u32, inner: Size, place: bool, origin: (f64, f64)) -> Option<Answer> {
        let (mut w, mut h) = (inner.w, inner.h);
        if !w.is_finite() || !h.is_finite() {
            let sizes = self.batch(env, e, inner)?;
            let most_w = sizes.iter().map(|a| a.w).fold(0.0, f64::max);
            let most_h = sizes.iter().map(|a| a.h).fold(0.0, f64::max);
            self.sizes = sizes;
            if !w.is_finite() {
                w = most_w;
            }
            if !h.is_finite() {
                h = most_h;
            }
        }
        if place {
            let count = self.count(e);
            for i in 0..count {
                let c = self.kid(e, i);
                self.put(c, origin.0 + i as f64 * w, origin.1, w, h);
            }
            let pad = self.shape(e).padding;
            self.record(e, count as f64 * w + pad.h(), h + pad.v(), w);
        }
        Some(Answer::of(w, h))
    }

    fn record(&mut self, e: u32, width: f64, height: f64, page: f64) {
        let k = self.scrolling(e);
        let s = &mut self.scrolls[k];
        s.content = Size { w: width, h: height };
        s.page = page;
        s.laid = true;
    }

    fn scrolling(&mut self, e: u32) -> usize {
        let n = &self.nodes[e as usize];
        let id = n.id;
        if let Some(s) = self.scrolls.get(n.scroll as usize)
            && s.id == id
            && !s.free
        {
            return n.scroll as usize;
        }
        let fresh = Scrolling {
            item: e,
            id,
            free: false,
            laid: false,
            opened: false,
            content: Size { w: 0.0, h: 0.0 },
            page: 0.0,
            extent: Extent::default(),
            at: 0.0,
            rest: 0.0,
            stood: Stood::default(),
            stood_in: self.turn.wrapping_sub(1),
            sent: false,
            scrolled: false,
            held: true,
            glides: false,
            selected: 0,
            paged: 0.0,
            revealed: None,
            shift: 0.0,
            anchors: Anchors::default(),
            aimed: None,
            turned: false,
            width: 0.0,
        };
        let spare = (0..self.scrolls.len()).find(|&k| {
            let s = &self.scrolls[k];
            s.free || self.nodes.get(s.item as usize).is_none_or(|n| !n.live || n.id != s.id || n.scroll != k as u32)
        });
        let k = match spare {
            Some(k) => {
                self.scrolls[k] = fresh;
                k
            }
            None => {
                self.scrolls.push(fresh);
                self.scrolls.len() - 1
            }
        };
        self.nodes[e as usize].scroll = k as u32;
        k
    }

    fn in_tree(&self, e: u32) -> bool {
        let mut at = e;
        loop {
            let Some(n) = self.nodes.get(at as usize) else { return false };
            if !n.live || self.shapes[n.shape as usize].hidden || n.lost {
                return false;
            }
            if n.parent == NONE {
                return at == self.shown_root;
            }
            at = n.parent;
        }
    }

    fn inside(&self, e: u32, scroll: u32) -> bool {
        let mut at = self.nodes[e as usize].parent;
        while at != NONE && at != scroll {
            at = self.nodes[at as usize].parent;
        }
        at == scroll
    }

    fn anchor(&self, scroll: u32, top: f64) -> Anchors {
        let mut at = scroll;
        let mut found = Anchors::default();
        loop {
            let base_y = if at == scroll { 0.0 } else { self.within(at, scroll).1 };
            let (s, l) = self.nodes[at as usize].kids;
            let kids = &self.kids[s as usize..(s + l) as usize];
            let first = kids.partition_point(|&c| {
                let f = self.nodes[c as usize].frame;
                base_y + f.y + f.height <= top + 0.5
            });
            let Some(&c) = kids.get(first) else {
                if self.nodes[at as usize].kind == NodeKind::List {
                    return Anchors::default();
                }
                return found;
            };
            let n = &self.nodes[c as usize];
            if matches!(n.kind, NodeKind::List | NodeKind::Vstack) && n.kids.1 > 0 {
                found = Anchors::default();
                found.push(c, n.id, base_y + n.frame.y, n.row);
                at = c;
                continue;
            }
            found = Anchors::default();
            for &k in kids[first..].iter().take(ANCHORS) {
                let n = &self.nodes[k as usize];
                found.push(k, n.id, base_y + n.frame.y, n.row);
            }
            return found;
        }
    }

    fn was_inserted(&self, env: &Env, a: u32) -> bool {
        let is_inserted = |list, row| self.inserted.iter().any(|p| p.0 == list && (p.1..p.2).contains(&row));
        let mut rows = rows_around(env.items, a).enumerate();
        !self.inserted.is_empty()
            && rows.any(|(outer, (list, row))| (outer == 0 || list == self.slid) && is_inserted(list, row))
    }

    fn was_slid(&self, env: &Env, a: u32) -> bool {
        self.slid != NO_ITEM && rows_around(env.items, a).any(|(list, _)| list == self.slid)
    }

    fn owner(&self, e: u32) -> u32 {
        let mut at = self.nodes[e as usize].parent;
        while at != NONE && !self.nodes[at as usize].kind.is_scroll() {
            at = self.nodes[at as usize].parent;
        }
        at
    }

    fn within(&self, e: u32, scroll: u32) -> (f64, f64) {
        let (mut x, mut y) = (0.0, 0.0);
        let mut at = e;
        while at != scroll && at != NONE {
            let f = self.nodes[at as usize].frame;
            x += f.x;
            y += f.y;
            at = self.nodes[at as usize].parent;
        }
        (x, y)
    }

    fn along(&self, e: u32, scroll: u32) -> f64 {
        let x = self.within(e, scroll).0;
        let s = &self.nodes[scroll as usize];
        if s.right_to_left() { s.frame.width - x - self.nodes[e as usize].frame.width } else { x }
    }

    fn reversed(&self, host: u32, scroll: u32, across: bool) -> bool {
        across && self.nodes[host as usize].right_to_left() != self.nodes[scroll as usize].right_to_left()
    }

    fn far_end(&self, r: usize, host: u32, scroll: u32) -> f64 {
        let width = self.nodes[host as usize].frame.width;
        self.along(host, scroll) + width - self.regions[r].start - self.shape(host).padding.leading
    }

    fn start_in(&self, e: u32, scroll: u32, across: bool) -> f64 {
        if across { self.along(e, scroll) } else { self.within(e, scroll).1 }
    }

    fn live_scroll(&self, k: usize) -> bool {
        let s = &self.scrolls[k];
        !s.free
            && s.laid
            && self.nodes.get(s.item as usize).is_some_and(|n| n.live && n.id == s.id && n.scroll == k as u32)
    }

    fn go(&mut self, k: usize, to: f64, motion: Motion) {
        let n = &self.nodes[self.scrolls[k].item as usize];
        let pins = self.shapes[n.shape as usize].bottom && n.kind == NodeKind::Scroll;
        let s = &mut self.scrolls[k];
        if pins {
            s.held = to >= s.extent.max - 0.5;
        }
        if to == s.rest && (motion != Motion::Jump || to == s.at) {
            return;
        }
        s.rest = to;
        s.stood.rest = to;
        s.sent = true;
        s.glides = false;
        if motion == Motion::Jump {
            s.at = to;
            s.stood = Stood { at: to, rest: to, end: s.extent.max };
        }
        let (item, id) = (s.item, s.id);
        self.moves.retain(|m| m.item != item);
        self.moves.push(Move { item, id, to, motion });
    }

    fn follow(&mut self, env: &mut Env) {
        let mut before = mem::take(&mut self.before);
        before.clear();
        for k in 0..self.scrolls.len() {
            if !self.live_scroll(k) {
                self.scrolls[k].free = true;
                continue;
            }
            let e = self.scrolls[k].item;
            if !self.in_tree(e) {
                continue;
            }
            let n = &self.nodes[e as usize];
            let across = n.kind == NodeKind::Hscroll;
            let turned = across && n.right_to_left();
            let shape = self.shapes[n.shape as usize];
            let frame = n.frame;
            let count = self.count(e) as i64;
            let still = !across && !shape.pager;
            let mut moved = false;
            let anchors = self.scrolls[k].anchors;
            if still && anchors.len > 0 {
                let kept = |&&(a, id, ..): &&(u32, u64, f64, u64)| {
                    self.nodes.get(a as usize).is_some_and(|n| n.live && n.id == id)
                        && self.in_tree(a)
                        && self.inside(a, e)
                };
                let in_place = |a: &&(u32, u64, f64, u64)| kept(a) && self.nodes[a.0 as usize].row == a.3;
                let list = &anchors.list[..anchors.len];
                let found = list
                    .iter()
                    .find(|a| kept(a) && !self.was_inserted(env, a.0))
                    .or_else(|| list.iter().find(|a| in_place(a) && !self.was_slid(env, a.0)));
                let d = found.map_or(0.0, |&(a, _, y, _)| self.within(a, e).1 - y);
                if d.abs() > 1e-6 {
                    let s = &mut self.scrolls[k];
                    s.stand(self.turn, s.extent.max);
                    s.shift += d;
                    s.at += d;
                    s.rest += d;
                    s.stood = Stood { at: s.stood.at + d, rest: s.stood.rest + d, end: s.stood.end + d };
                    for i in 0..self.count(e) {
                        self.reframe::<true>(self.kid(e, i));
                    }
                    self.framed.sort_unstable();
                    self.framed.dedup();
                    moved = true;
                }
                if found.is_none() {
                    self.scrolls[k].anchors = Anchors::default();
                }
            }
            let s = &mut self.scrolls[k];
            let viewport = if across { frame.width } else { frame.height };
            let length = if across { s.content.w } else { s.content.h };
            let max = (length - viewport).max(0.0);
            let extent = Extent { min: 0.0, max, ready_from: 0.0, ready_to: length };
            let old = s.extent;
            s.extent = extent;
            let flipped = mem::replace(&mut s.turned, turned) != turned;
            let resized = mem::replace(&mut s.width, frame.width) != frame.width && turned;
            before.push((k, old, !s.opened || moved || flipped || resized));
            if flipped && s.opened {
                let (item, id, to) = (s.item, s.id, s.rest);
                self.moves.retain(|m| m.item != item);
                self.moves.push(Move { item, id, to, motion: Motion::Jump });
            }
            let s = &mut self.scrolls[k];
            if moved {
                s.anchors = Anchors::default();
            }
            let opened = mem::replace(&mut s.opened, true);
            if shape.pager {
                let selected = shape.selection.clamp(0, (count - 1).max(0));
                let target = (selected as f64 * s.page).clamp(0.0, max);
                let shown = mem::replace(&mut s.selected, selected);
                let changed = shown != selected;
                let page = s.page;
                let resized = mem::replace(&mut s.paged, page) != page;
                let comes_from = old.ready_to > 0.0 && shown < count && !resized;
                let rest = s.rest;
                let on_page = page > 0.0 && (rest / page).round() * page == rest;
                if !opened || (changed && !comes_from) || (!changed && old.max != max) {
                    self.go(k, target, Motion::Jump);
                } else if changed || (on_page && rest != target) {
                    if !changed {
                        self.bounced.push((e, selected));
                    }
                    self.go(k, target, Motion::Page);
                }
            } else if !across && shape.bottom && s.held {
                if !opened || (s.rest - max).abs() > 1e-6 + max.abs() * f64::from(f32::EPSILON) {
                    self.go(k, max, Motion::Jump);
                }
            } else {
                if max != old.max || moved || !opened {
                    s.stand(self.turn, old.max);
                    let Stood { at, rest, end } = s.stood;
                    s.at = if at < 0.0 {
                        at
                    } else if at > end && opened {
                        at - (end - max).max(0.0)
                    } else {
                        at.min(max)
                    };
                    s.rest = rest;
                }
                s.rest = s.rest.clamp(0.0, max);
                if !across && shape.bottom && s.heads_to() >= max - 0.5 {
                    s.held = true;
                }
                if across {
                    self.reveal(env, k, opened);
                }
            }
        }
        self.inserted.clear();
        self.slid = NO_ITEM;
        self.follow_regions(env);
        self.reaim();
        for &(k, old, fresh) in &before {
            if fresh || self.scrolls[k].extent != old {
                self.extended.push(self.scrolls[k].item);
            }
            let s = &self.scrolls[k];
            let e = s.item;
            let n = &self.nodes[e as usize];
            if n.kind == NodeKind::Scroll && !self.shapes[n.shape as usize].pager {
                let resting = s.at <= 0.5 || (self.shapes[n.shape as usize].bottom && s.held);
                self.scrolls[k].anchors = if resting { Anchors::default() } else { self.anchor(e, self.scrolls[k].at) };
            }
        }
        self.before = before;
        self.settle_sticky();
    }

    fn follow_regions(&mut self, env: &mut Env) {
        self.put_away(env);
        let measured = mem::take(&mut self.measured);
        let mut rows = mem::take(&mut self.region_rows);
        for r in 0..self.regions.len() {
            let region = &self.regions[r];
            if region.free {
                continue;
            }
            let item = region.item;
            let host = region.host;
            if host == NONE || !self.in_tree(host) {
                continue;
            }
            rows.clear();
            rows.extend(env.items.children(item).iter().map(|&x| env.items.row_index(x)));
            let spacing = self.row_gap(host);
            let columns = self.regions[r].columns.max(1);
            let len = self.regions[r].list.len;
            let across = self.nodes[host as usize].kind == NodeKind::Hlist;
            let scroll = self.owner(host);
            let scrolled = scroll != NONE
                && self.nodes[scroll as usize].kind == if across { NodeKind::Hscroll } else { NodeKind::Scroll };
            let reversed = scrolled && self.reversed(host, scroll, across);
            let far = if reversed { self.far_end(r, host, scroll) } else { 0.0 };
            let (rest, viewport, top, behind) = if scrolled {
                let s = &self.scrolls[self.nodes[scroll as usize].scroll as usize];
                let f = self.nodes[scroll as usize].frame;
                let at = self.start_in(host, scroll, across);
                let start = self.regions[r].start
                    + if across { self.shape(host).padding.leading } else { self.shape(host).padding.top };
                let viewport = if across { f.width } else { f.height };
                let near = s.near(viewport);
                if reversed {
                    (far - near - viewport, viewport, 0.0, 0.0)
                } else {
                    (near, viewport, at + start, (near - s.at).max(0.0))
                }
            } else {
                (0.0, if across { self.width } else { self.height }, 0.0, 0.0)
            };
            let rest = if self.regions[r].placed == self.stamp {
                let bottom = scrolled && {
                    let s = &self.scrolls[self.nodes[scroll as usize].scroll as usize];
                    self.shapes[self.nodes[scroll as usize].shape as usize].bottom && s.held
                };
                let estimate = self.regions[r].heights.estimate();
                let mut changed = false;
                let mut last = u64::MAX;
                let mut hint = Hint::default();
                let mut next = Some(0);
                for &row in env.items.children(item) {
                    let line = env.items.row_index(row) / columns;
                    if line == last {
                        continue;
                    }
                    last = line;
                    let h = match next.map(|m| in_order(&measured, m, r as u32, line)) {
                        Some(Some(m)) => {
                            next = Some(m + 1);
                            measured[m].2
                        }
                        _ => {
                            next = None;
                            measured.iter().find(|m| m.0 == r as u32 && m.1 == line).map_or(0.0, |m| m.2)
                        }
                    };
                    changed |= self.regions[r].heights.set_from(&mut hint, line, h);
                }
                if changed {
                    self.remark.push(host);
                }
                let heights = &self.regions[r].heights;
                let line = if bottom { heights.len() } else { heights.row_at_by(estimate, rest - top, spacing) };
                let moved = heights.offset(line, spacing) - heights.offset_by(estimate, line, spacing);
                if scrolled && (bottom || rest - top > 0.5) { rest + moved } else { rest }
            } else {
                rest
            };
            let heights = &self.regions[r].heights;
            let lines = heights.len();
            if lines == 0 {
                continue;
            }
            let viewport = if viewport.is_finite() && viewport > 0.0 { viewport } else { 1.0 };
            let row = |y: f64| heights.row_at(y - top, spacing);
            let cells = |(a, b): (u64, u64)| (a * columns, (b * columns).min(len));
            let need = cells((row(rest - viewport), row(rest + 2.0 * viewport) + 1));
            let build = cells((row(rest - 1.5 * viewport), row(rest + 2.5 * viewport) + 1));
            let keep = cells((row(rest - 2.0 * viewport), row(rest + 3.0 * viewport) + 1));
            let covered = need.1 - need.0 <= rows.len() as u64 && {
                let a = rows.partition_point(|&x| x < need.0);
                let b = rows.partition_point(|&x| x < need.1);
                (b - a) as u64 == need.1 - need.0
            };
            let pin = env.items.pinned_row(item).map_or((0, 0), |r| cells((r / columns, r / columns + 1)));
            let (a, b) = (rows.partition_point(|&x| x < pin.0), rows.partition_point(|&x| x < pin.1));
            let pin_built = (b - a) as u64 == pin.1 - pin.0;
            let header = env.items.header(item);
            let drop_header = |rows: &mut Vec<u64>| {
                if let Some(h) = header
                    && rows.first() == Some(&h)
                    && (h < keep.0 || rows.get(1).is_none_or(|&next| next != h + 1))
                {
                    rows.remove(0);
                }
            };
            drop_header(&mut rows);
            let (a, b) = (rows.partition_point(|&x| x < pin.0), rows.partition_point(|&x| x < pin.1));
            if a == 0 || rows[a - 1] + 1 != pin.0 || rows.get(b) != Some(&pin.1) {
                rows.drain(a..b);
            }
            drop_header(&mut rows);
            let stray = rows.first().is_some_and(|&x| x < keep.0)
                || rows.last().is_some_and(|&x| x >= keep.1)
                || rows.windows(2).any(|w| w[1] != w[0] + 1);
            let sticks = scrolled && !across && columns == 1;
            self.windows.retain(|w| w.item != item);
            if !covered || stray || !pin_built || (sticks && env.items.needs_header(item)) {
                let scrolls = scrolled && self.scrolls[self.nodes[scroll as usize].scroll as usize].scrolled;
                let inset = if sticks { self.shape(scroll).inset_top } else { 0.0 };
                let top = if sticks || scrolls { row(rest - behind + inset) * columns } else { 0 };
                self.windows.push(Window { item, from: build.0, to: build.1, keep, pin, top, sticks, scrolls });
            }
            if scrolled && let (Some(&a), Some(&b)) = (rows.first(), rows.last()) {
                let k = self.nodes[scroll as usize].scroll as usize;
                let extent = self.scrolls[k].extent;
                let (a, b) = if pin.0 == pin.1 {
                    (a, b)
                } else {
                    (if a == pin.1 { pin.0 } else { a }, if b + 1 == pin.0 { pin.1 - 1 } else { b })
                };
                let (a, b) = (a / columns, b / columns);
                let (from, to) = if reversed {
                    let to = if a == 0 { extent.ready_to } else { far - heights.offset(a, spacing) };
                    let from =
                        if b + 1 >= lines { extent.min } else { far - (heights.offset(b + 1, spacing) - spacing) };
                    (from, to)
                } else {
                    let from = if a == 0 { extent.min } else { top + heights.offset(a, spacing) };
                    let to =
                        if b + 1 >= lines { extent.ready_to } else { top + heights.offset(b + 1, spacing) - spacing };
                    (from, to)
                };
                let ready = (from.max(extent.ready_from), to.min(extent.ready_to));
                let s = &mut self.scrolls[k];
                s.extent.ready_from = ready.0;
                s.extent.ready_to = ready.1;
            }
        }
        self.measured = measured;
        self.region_rows = rows;
    }

    fn row_gap(&self, host: u32) -> f64 {
        let shape = self.shape(host);
        if shape.grid {
            shape.row_spacing.unwrap_or(self.gap(shape.spacing, 8.0))
        } else {
            shape.spacing.unwrap_or(0.0)
        }
    }

    fn row_holds(&self, row: (u32, u64), mut at: (u32, u64)) -> bool {
        while at.0 != NONE && at.0 != row.0 {
            at = self.regions[at.0 as usize].parent;
        }
        at == row
    }

    fn row_place(&self, scroll: u32, r: usize, row: u64) -> Option<(f64, f64, bool)> {
        let region = self.regions.get(r).filter(|g| !g.free)?;
        let host = region.host;
        if host == NONE || !self.in_tree(host) || !self.inside(host, scroll) || row >= region.list.len {
            return None;
        }
        let across = self.nodes[scroll as usize].kind == NodeKind::Hscroll;
        let mut span: Option<(f64, f64)> = None;
        let laid = !self.remark.contains(&host);
        for i in 0..self.count(host) {
            let c = self.kid(host, i);
            let n = &self.nodes[c as usize];
            if laid && n.placed && self.row_holds((r as u32, row), (n.lazy, n.row)) {
                let a = self.start_in(c, scroll, across);
                let b = a + if across { n.frame.width } else { n.frame.height };
                span = Some(span.map_or((a, b), |s| (s.0.min(a), s.1.max(b))));
            }
        }
        if let Some((a, b)) = span {
            return Some((a, b - a, !self.windows.iter().any(|w| w.item == region.item)));
        }
        let line = row / region.columns.max(1);
        let padding = self.shape(host).padding;
        let heights = &region.heights;
        let length = heights.height(line).unwrap_or(heights.estimate());
        let offset = heights.offset(line, self.row_gap(host));
        if self.reversed(host, scroll, across) {
            return Some((self.far_end(r, host, scroll) - offset - length, length, false));
        }
        let top =
            self.start_in(host, scroll, across) + region.start + if across { padding.leading } else { padding.top };
        Some((top + offset, length, false))
    }

    fn aim_span(&self, k: usize, scroll: u32, start: f64, length: f64, edge: &str, max: f64) -> Option<f64> {
        let n = &self.nodes[scroll as usize];
        let s = &self.scrolls[k];
        let (viewport, lo, hi) = if n.kind == NodeKind::Hscroll {
            (n.frame.width, 0.0, 0.0)
        } else {
            (n.frame.height, self.shapes[n.shape as usize].inset_top, self.shapes[n.shape as usize].inset_bottom)
        };
        let visible = viewport - lo - hi;
        let current = s.rest;
        let to = match edge {
            "top" | "leading" | "start" => start - lo,
            "center" => start - lo - (visible - length) / 2.0,
            "bottom" | "trailing" | "end" => start + length - visible - lo,
            _ if start - lo < current => start - lo,
            _ if start + length > current + lo + visible => (start - lo).min(start + length - visible - lo),
            _ => return None,
        };
        Some(to.clamp(0.0, max))
    }

    fn reaim(&mut self) {
        if let Some((e, id, aim, animated)) = self.settling.take()
            && self.nodes.get(e as usize).is_some_and(|n| n.live && n.id == id)
        {
            self.scroll_at(e, &aim, animated);
            self.stop_settling();
        }
        for k in 0..self.scrolls.len() {
            let Some((r, row, edge, inside, motion)) = self.scrolls[k].aimed.clone() else { continue };
            if !self.live_scroll(k) {
                self.scrolls[k].aimed = None;
                continue;
            }
            let scroll = self.scrolls[k].item;
            let Some((start, length, exact)) = self.row_place(scroll, r, row) else {
                self.scrolls[k].aimed = None;
                continue;
            };
            if exact {
                self.scrolls[k].aimed = None;
            }
            let laid = !self.remark.contains(&self.regions[r].host);
            let max = if laid { self.scrolls[k].extent.max } else { f64::INFINITY };
            let to = self.aim_span(k, scroll, start + inside, length, &edge, max).unwrap_or(self.scrolls[k].rest);
            let sending = self.moves.iter().any(|m| m.item == scroll);
            if sending || (to - self.scrolls[k].rest).abs() > 0.5 {
                self.go(k, to, motion);
            }
        }
    }

    pub fn load_more(&self, into: &mut Vec<(u32, u32, f64)>) {
        for &i in &self.listed {
            let n = &self.nodes[i as usize];
            if !self.shapes[n.shape as usize].load_more || !self.is_shown(i) {
                continue;
            }
            let scroll = if n.kind == NodeKind::Scroll { i } else { self.owner(i) };
            if scroll == NONE || self.nodes[scroll as usize].kind != NodeKind::Scroll {
                continue;
            }
            let k = self.nodes[scroll as usize].scroll as usize;
            if k >= self.scrolls.len() || !self.live_scroll(k) || !self.scrolls[k].laid {
                continue;
            }
            let s = &self.scrolls[k];
            let f = &self.nodes[scroll as usize];
            let end = if scroll == i {
                s.content.h - self.shapes[f.shape as usize].inset_bottom
            } else {
                self.start_in(i, scroll, false) + n.frame.height
            };
            let is_above = scroll != i && s.at > 0.0 && end <= s.at + 0.5;
            into.push((i, scroll, if is_above { f64::INFINITY } else { end - s.at - f.frame.height }));
        }
    }

    pub fn holds(&self, item: u32, id: u64) -> bool {
        self.nodes.get(item as usize).is_some_and(|n| n.live && n.id == id)
    }

    pub fn short_of_rows(&self, item: u32) -> bool {
        let Some(s) = self.scrolls.get(self.nodes[item as usize].scroll as usize) else { return false };
        if !self.regions.iter().any(|r| !r.free && self.owner(r.host) == item) {
            return false;
        }
        let f = self.nodes[item as usize].frame;
        let viewport = if self.nodes[item as usize].kind == NodeKind::Hscroll { f.width } else { f.height };
        let e = s.extent;
        let length = e.max + viewport;
        let near = s.near(viewport);
        let early = e.ready_from > e.min + 0.5 && near - viewport < e.ready_from;
        let late = e.ready_to < length - 0.5 && near + 2.0 * viewport > e.ready_to;
        let far = e.ready_from < near - 2.0 * viewport || e.ready_to > near + 3.0 * viewport;
        early || late || far
    }

    pub fn edit_rows(&mut self, edits: &[RowEdit]) {
        for edit in edits {
            for r in 0..self.regions.len() {
                let region = &mut self.regions[r];
                if region.free || region.list.id != edit.list {
                    continue;
                }
                let columns = region.columns.max(1);
                if edit.moved != NO_ITEM && (region.item != edit.moved || columns == 1) {
                    if region.item == edit.moved {
                        self.shift_rows(r, edit);
                    }
                    continue;
                }
                let item = region.item;
                self.inserted.extend(added_rows(region.list.len, &edit.changes).map(|(from, to)| (item, from, to)));
                if columns == 1 {
                    for &(first, removed, added) in &edit.changes {
                        region.heights.remove(first, removed);
                        region.heights.insert(first, added);
                    }
                } else {
                    let line = edit.changes.iter().map(|c| c.0).min().unwrap_or(0) / columns;
                    let lines = region.heights.len();
                    region.heights.remove(line, lines.saturating_sub(line));
                    region.heights.insert(line, edit.len.div_ceil(columns).saturating_sub(line));
                }
                region.list = LongList { len: edit.len, version: region.list.version + 1, ..region.list };
                let (host, key) = (region.host, region.key);
                if host != NONE {
                    self.remark.push(host);
                }
                self.move_rows(r as u32, key, &edit.changes);
            }
        }
    }

    fn shift_rows(&mut self, r: usize, edit: &RowEdit) {
        let [(from, 1, 0), (to, 0, 1)] = edit.changes[..] else { return };
        let moved = |row: u64| match row {
            _ if row == from => to,
            _ if from < to && (from + 1..=to).contains(&row) => row - 1,
            _ if to < from && (to..from).contains(&row) => row + 1,
            _ => row,
        };
        let region = &mut self.regions[r];
        region.heights.shift(from, to);
        let (host, key, item) = (region.host, region.key, region.item);
        if host != NONE {
            self.remark.push(host);
        }
        for p in self.inserted.iter_mut().filter(|p| p.0 == item && p.1 < p.2) {
            let (first, last) = (p.1, p.2 - 1);
            let ends = [first, last, (first + 1).min(last), last.saturating_sub(1).max(first)].map(moved);
            *p = (p.0, ends.into_iter().fold(u64::MAX, u64::min), ends.into_iter().fold(0, u64::max) + 1);
        }
        self.inserted.push((item, to, to + 1));
        for inner in &mut self.regions {
            if !inner.free && inner.parent.0 == r as u32 && inner.parent.1 != NO_ROW {
                inner.parent.1 = moved(inner.parent.1);
            }
        }
        let inside: Vec<(u64, u64, u32)> = self.unbuilt.keys().filter(|at| at.0 == key).copied().collect();
        let rows: Vec<Region> = inside.iter().filter_map(|at| self.unbuilt.remove(at)).collect();
        for (at, inner) in inside.iter().zip(rows) {
            self.unbuilt.insert((key, moved(at.1), at.2), inner);
        }
    }

    fn move_rows(&mut self, region: u32, key: u64, changes: &[(u64, u64, u64)]) {
        let moved = |mut row: u64| {
            for &(first, removed, added) in changes {
                if row >= first && row != NO_ROW {
                    row = if row < first + removed { NO_ROW } else { row - removed + added };
                }
            }
            row
        };
        for inner in &mut self.regions {
            if !inner.free && inner.parent.0 == region {
                inner.parent.1 = moved(inner.parent.1);
            }
        }
        let inside: Vec<(u64, u64, u32)> = self.unbuilt.keys().filter(|at| at.0 == key).copied().collect();
        let rows: Vec<Region> = inside.iter().filter_map(|at| self.unbuilt.remove(at)).collect();
        let mut gone = Vec::new();
        for (at, inner) in inside.iter().zip(rows) {
            match moved(at.1) {
                NO_ROW => gone.push(inner.key),
                row => {
                    self.unbuilt.insert((key, row, at.2), inner);
                }
            }
        }
        self.forget(gone);
    }

    pub fn take_windows(&mut self, into: &mut Vec<Window>) {
        into.append(&mut self.windows);
    }

    pub fn stop_settling(&mut self) {
        if !self.unsettled() {
            self.settling = None;
        }
    }

    pub fn unsettled(&self) -> bool {
        !self.windows.is_empty() || !self.remark.is_empty()
    }

    fn reveal(&mut self, env: &mut Env, k: usize, opened: bool) {
        let e = self.scrolls[k].item;
        let id = match env.items.value_of(env.document, e, PropKey::Text) {
            Some(Value::String(s)) => s,
            _ => Rc::from(""),
        };
        let s = &mut self.scrolls[k];
        let content = s.content.w;
        if id.is_empty() {
            if s.revealed.as_ref().is_some_and(|(r, _)| !r.is_empty()) {
                s.revealed = Some((id, content));
            }
            return;
        }
        if s.revealed.as_ref().is_some_and(|(r, w)| *r == id && *w == content) {
            return;
        }
        let viewport = self.nodes[e as usize].frame.width;
        if viewport <= 0.0 {
            return;
        }
        let Some(target) = self.find_in(env, e, &id) else { return };
        let s = &mut self.scrolls[k];
        let had = s.revealed.replace((id, content)).is_some();
        if content < viewport {
            return;
        }
        let max = s.extent.max;
        let visible = s.rest;
        let x = self.along(target, e);
        let width = self.nodes[target as usize].frame.width;
        let offset = if self.shapes[self.nodes[e as usize].shape as usize].centred {
            (x + width / 2.0 - viewport / 2.0).clamp(0.0, max)
        } else {
            if x >= visible - 0.5 && x + width <= visible + viewport + 0.5 {
                return;
            }
            let mut to = x;
            if width <= viewport {
                to = if x + width > viewport / 2.0 { x - ((viewport - width) / 2.0).floor() } else { 0.0 };
            }
            to.clamp(0.0, max).round()
        };
        if offset != visible {
            self.go(k, offset, if had && opened { Motion::Spring } else { Motion::Jump });
        }
    }

    fn settle_sticky(&mut self) {
        let mut listed = mem::take(&mut self.listed);
        listed.retain(|&i| {
            let n = &self.nodes[i as usize];
            let keep = n.live && self.shapes[n.shape as usize].listed();
            if !keep {
                if n.sticky.is_some() {
                    self.stuck.push(i);
                }
                let n = &mut self.nodes[i as usize];
                n.listed = false;
                n.sticky = None;
            }
            keep
        });
        for &i in &listed {
            let n = &self.nodes[i as usize];
            let mut sticky = None;
            if self.shapes[n.shape as usize].sticky != 0 && n.parent != NONE && self.in_tree(i) {
                let scroll = self.owner(i);
                if scroll != NONE && self.nodes[scroll as usize].kind == NodeKind::Scroll {
                    let p = n.parent;
                    let parent = &self.nodes[p as usize];
                    let (s, l) = parent.kids;
                    let kids = &self.kids[s as usize..(s + l) as usize];
                    let after = kids.iter().position(|&c| c == i).map_or(&[][..], |at| &kids[at + 1..]);
                    let next = after.iter().find(|&&c| self.shapes[self.nodes[c as usize].shape as usize].sticky != 0);
                    let height = n.shown.height;
                    let limit = if self.shapes[n.shape as usize].sticky == 2 {
                        INF
                    } else {
                        match next {
                            Some(&c) => self.nodes[c as usize].shown.y - height,
                            None => parent.shown.height - self.shapes[parent.shape as usize].padding.bottom - height,
                        }
                    };
                    let owner = &self.nodes[scroll as usize];
                    sticky =
                        Some(Sticky { scroll: owner.id, inset: self.shapes[owner.shape as usize].inset_top, limit });
                }
            }
            if self.nodes[i as usize].sticky.as_deref() != sticky.as_ref() {
                self.nodes[i as usize].sticky = sticky.map(Box::new);
                self.stuck.push(i);
            }
        }
        self.listed = listed;
        self.stuck.sort_unstable();
        self.stuck.dedup();
    }

    fn find_in(&self, env: &Env, from: u32, id: &str) -> Option<u32> {
        let mut walk = vec![from];
        while let Some(e) = walk.pop() {
            if e != from && env.items.value_of(env.document, e, PropKey::Id).is_some_and(|v| v.as_str() == Some(id)) {
                return Some(e);
            }
            for i in (0..self.count(e)).rev() {
                let c = self.kid(e, i);
                if !self.nodes[c as usize].lost {
                    walk.push(c);
                }
            }
        }
        None
    }

    pub fn find(&self, env: &Env, id: &str) -> Option<u32> {
        if self.root == NONE {
            return None;
        }
        if env.items.value_of(env.document, self.root, PropKey::Id).is_some_and(|v| v.as_str() == Some(id)) {
            return Some(self.root);
        }
        self.find_in(env, self.root, id)
    }

    pub fn scroll_to(&mut self, env: &Env, id: &str, aim: &Aim, animated: bool) -> Option<u32> {
        let e = self.find(env, id)?;
        self.scroll_at(e, aim, animated)
    }

    pub fn has_scrolled(&self) -> bool {
        self.scrolled
    }

    pub fn end_scrolls(&mut self) {
        self.turn = self.turn.wrapping_add(1);
        if mem::take(&mut self.scrolled) {
            for s in &mut self.scrolls {
                s.scrolled = false;
            }
        }
    }

    pub fn scroll_item(&self, id: u64) -> Option<u32> {
        (0..self.scrolls.len()).find(|&k| self.scrolls[k].id == id && self.live_scroll(k)).map(|k| self.scrolls[k].item)
    }

    pub fn scroll_at(&mut self, e: u32, aim: &Aim, animated: bool) -> Option<u32> {
        if e as usize >= self.nodes.len() {
            return None;
        }
        self.settling = None;
        if *aim == Aim::Near {
            self.settling = Some((e, self.nodes[e as usize].id, Aim::Near, animated));
            return self.show(e, animated);
        }
        let kind = self.nodes[e as usize].kind;
        let scroll = if kind.is_scroll() { e } else { self.owner(e) };
        if scroll == NONE {
            return None;
        }
        let k = self.nodes[scroll as usize].scroll as usize;
        if k >= self.scrolls.len() || !self.live_scroll(k) {
            return None;
        }
        let n = &self.nodes[scroll as usize];
        let across = n.kind == NodeKind::Hscroll;
        let motion = if animated && matches!(aim, Aim::Line(_)) { Motion::Line } else { self.motion(scroll, animated) };
        let max = self.scrolls[k].extent.max;
        self.scrolls[k].aimed = None;
        let to = match aim {
            Aim::Offset(o) if scroll == e => o.clamp(0.0, max),
            Aim::Page(pages) if scroll == e => {
                let shape = &self.shapes[n.shape as usize];
                let (viewport, insets) =
                    if across { (n.frame.width, 0.0) } else { (n.frame.height, shape.inset_top + shape.inset_bottom) };
                let page = (viewport - insets - PAGE_OVERLAP).max(1.0);
                (self.scrolls[k].rest + pages * page).clamp(0.0, max)
            }
            Aim::Line(lines) if scroll == e => {
                let shape = &self.shapes[n.shape as usize];
                let shows = (n.frame.height - shape.inset_top - shape.inset_bottom).max(1.0);
                (self.scrolls[k].rest + lines * LINE * shows).clamp(0.0, max)
            }
            Aim::Offset(o) => {
                let start = self.start_in(e, scroll, across);
                self.aim_span(k, scroll, start + o, 0.0, "top", max)?
            }
            Aim::Page(_) | Aim::Line(_) | Aim::Near => return None,
            &Aim::Inside(nth, row, inside) => {
                let r = self.regions_of(e, scroll).nth(nth)?;
                let (start, length, exact) = self.row_place(scroll, r, row)?;
                if !exact {
                    self.scrolls[k].aimed = Some((r, row, "top".into(), inside, motion));
                }
                self.aim_span(k, scroll, start + inside, length, "top", max)?
            }
            Aim::Edge(a) if scroll == e => {
                self.settling = Some((e, n.id, aim.clone(), animated));
                if matches!(&**a, "bottom" | "trailing" | "end") { max } else { 0.0 }
            }
            Aim::Edge(a) => {
                let f = self.nodes[e as usize].frame;
                let start = self.start_in(e, scroll, across);
                let length = if across { f.width } else { f.height };
                self.aim_span(k, scroll, start, length, a, max)?
            }
            Aim::Row(row, a) => {
                let r = self.regions_of(e, scroll).next()?;
                let (start, length, exact) = self.row_place(scroll, r, *row)?;
                if !exact {
                    self.scrolls[k].aimed = Some((r, *row, a.clone(), 0.0, motion));
                }
                self.aim_span(k, scroll, start, length, a, max).unwrap_or(self.scrolls[k].rest)
            }
        };
        self.go(k, to, motion);
        Some(scroll)
    }

    pub fn shows_row(&self, list: u32, row: u64) -> bool {
        let scroll = self.owner(list);
        scroll != NONE && self.regions_of(list, scroll).next().is_some_and(|r| self.row_place(scroll, r, row).is_some())
    }

    pub fn shows(&self, e: u32) -> bool {
        self.in_tree(e) && self.owner(e) != NONE
    }

    pub fn scroll_to_views(&mut self, views: &[u32], edge: &str, animated: bool) -> Option<u32> {
        self.settling = None;
        let scroll = self.owner(*views.first()?);
        let k = self.nodes.get(scroll as usize)?.scroll as usize;
        if k >= self.scrolls.len() || !self.live_scroll(k) {
            return None;
        }
        let across = self.kind(scroll) == NodeKind::Hscroll;
        let spans = views.iter().filter(|&&e| self.owner(e) == scroll).map(|&e| {
            let f = self.nodes[e as usize].frame;
            let start = self.start_in(e, scroll, across);
            (start, start + if across { f.width } else { f.height })
        });
        let (start, end) = spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        let max = self.scrolls[k].extent.max;
        self.scrolls[k].aimed = None;
        let to = self.aim_span(k, scroll, start, end - start, edge, max)?;
        self.go(k, to, self.motion(scroll, animated));
        Some(scroll)
    }

    fn motion(&self, scroll: u32, animated: bool) -> Motion {
        let n = &self.nodes[scroll as usize];
        match (animated, n.kind == NodeKind::Hscroll, self.shapes[n.shape as usize].pager) {
            (false, ..) => Motion::Jump,
            (true, false, _) => Motion::Ease,
            (true, true, false) => Motion::Spring,
            (true, true, true) => Motion::Page,
        }
    }

    fn regions_of(&self, e: u32, scroll: u32) -> impl Iterator<Item = usize> + '_ {
        (0..self.regions.len()).filter(move |&r| {
            let g = &self.regions[r];
            let outer = g.parent.0 == NONE;
            !g.free && (g.item == e || (outer && (g.host == e || (scroll == e && self.owner(g.host) == e))))
        })
    }

    fn landmarks(&self) -> Vec<u32> {
        let mut found = Vec::new();
        let mut walk = Vec::new();
        if self.root != NONE {
            walk.push(self.root);
        }
        while let Some(e) = walk.pop() {
            let is_host = self.regions.iter().any(|g| !g.free && g.host == e && g.parent.0 == NONE);
            if self.kind(e).is_scroll() || is_host {
                found.push(e);
            }
            let kids = (0..self.count(e)).rev().map(|i| self.kid(e, i));
            walk.extend(kids.filter(|&c| self.nodes[c as usize].lazy == NONE && !self.nodes[c as usize].lost));
        }
        found
    }

    pub fn landmark(&self, order: usize) -> Option<u32> {
        self.landmarks().get(order).copied()
    }

    pub fn resting(&self) -> Vec<(u32, usize, Aim)> {
        let landmarks = self.landmarks();
        let order = |e: u32| landmarks.iter().position(|&l| l == e);
        let mut out = Vec::new();
        for &e in &landmarks {
            let n = &self.nodes[e as usize];
            let shape = &self.shapes[n.shape as usize];
            let Some(s) = self.scrolls.get(n.scroll as usize).filter(|s| s.id == n.id && !s.free) else { continue };
            if shape.pager || (shape.bottom && s.held) || !self.in_tree(e) {
                continue;
            }
            let at = s.at.clamp(0.0, s.extent.max.max(0.0));
            let top = at + if n.kind == NodeKind::Hscroll { 0.0 } else { shape.inset_top };
            let hosts = landmarks.iter().copied().filter(|&h| h != e && self.owner(h) == e);
            let mut rows = hosts.filter_map(|host| {
                self.regions_of(host, e).enumerate().filter_map(|(nth, r)| self.row_under(e, host, nth, r, top)).last()
            });
            let (place, aim) = rows.next_back().unwrap_or((e, Aim::Offset(at)));
            out.extend(order(place).map(|order| (place, order, aim)));
        }
        out
    }

    fn row_under(&self, scroll: u32, host: u32, nth: usize, r: usize, top: f64) -> Option<(u32, Aim)> {
        let region = &self.regions[r];
        let (first, ..) = self.row_place(scroll, r, 0)?;
        if top <= first {
            return None;
        }
        let row = region.heights.row_at(top - first, self.row_gap(host)) * region.columns.max(1);
        let row = row.min(region.list.len - 1);
        let (start, ..) = self.row_place(scroll, r, row)?;
        Some((host, Aim::Inside(nth, row, top - start)))
    }

    fn show(&mut self, e: u32, animated: bool) -> Option<u32> {
        if !self.is_shown(e) {
            return None;
        }
        let mut f = self.nodes[e as usize].frame;
        let mut innermost = None;
        let mut at = self.nodes[e as usize].parent;
        while at != NONE {
            let n = &self.nodes[at as usize];
            let (own, kind, scroll) = (n.frame, n.kind, n.scroll as usize);
            let shape = self.shapes[n.shape as usize];
            if kind.is_scroll() && scroll < self.scrolls.len() && self.live_scroll(scroll) {
                innermost = innermost.or(Some(at));
                let across = kind == NodeKind::Hscroll;
                let turned = across && n.right_to_left();
                let viewport = if across { own.width } else { own.height };
                let (start, length) = match (across, turned) {
                    (true, true) => (viewport - f.x - f.width, f.width),
                    (true, false) => (f.x, f.width),
                    _ => (f.y, f.height),
                };
                let (lo, hi) = if across {
                    (0.0, viewport)
                } else {
                    (shape.inset_top + self.covered(at, e, start), viewport - shape.inset_bottom)
                };
                let spare = NEAR.min((hi - lo - length) / 2.0).max(0.0);
                let (before, after) = (start - spare - lo, start + length + spare - hi);
                let rest = self.scrolls[scroll].rest;
                let to = if length > hi - lo && (before..=after).contains(&rest) {
                    rest
                } else if start - lo < rest {
                    before
                } else if start + length - hi > rest {
                    after.min(before)
                } else {
                    rest
                };
                let to = to.clamp(0.0, self.scrolls[scroll].extent.max.max(0.0));
                if !shape.pager && (to - rest).abs() > 0.5 {
                    self.scrolls[scroll].aimed = None;
                    let motion = match (animated, across) {
                        (false, _) => Motion::Jump,
                        (true, false) => Motion::Ease,
                        (true, true) => Motion::Spring,
                    };
                    self.go(scroll, to, motion);
                }
                let start = start - self.scrolls[scroll].rest;
                let (a, b) = (start.clamp(0.0, viewport), (start + length).clamp(0.0, viewport));
                if turned {
                    (f.x, f.width) = (viewport - b, b - a);
                } else if across {
                    (f.x, f.width) = (a, b - a);
                } else {
                    (f.y, f.height) = (a, b - a);
                }
            }
            f.x += own.x;
            f.y += own.y;
            at = self.nodes[at as usize].parent;
        }
        innermost
    }

    fn covered(&self, scroll: u32, e: u32, start: f64) -> f64 {
        let mut last = (f64::NEG_INFINITY, 0.0);
        for &i in &self.listed {
            let n = &self.nodes[i as usize];
            if n.sticky.is_some() && i != e && self.owner(i) == scroll && !self.inside(e, i) {
                let y = self.within(i, scroll).1;
                if y <= start && y > last.0 {
                    last = (y, n.frame.height);
                }
            }
        }
        last.1
    }

    pub fn scroll_around(&self, item: u32) -> Option<u32> {
        Some(self.owner(item)).filter(|&s| s != NONE)
    }

    pub fn is_grid(&self, item: u32) -> bool {
        self.shape(item).grid
    }

    pub fn place_in_scroll(&self, item: u32, across: bool) -> Option<(f64, f64, f64)> {
        let scroll = self.owner(item);
        let wanted = if across { NodeKind::Hscroll } else { NodeKind::Scroll };
        if scroll == NONE || self.nodes[scroll as usize].kind != wanted {
            return None;
        }
        let (x, y) = (self.along(item, scroll), self.within(item, scroll).1);
        let (f, own) = (self.nodes[item as usize].frame, self.nodes[scroll as usize].frame);
        let k = self.nodes[scroll as usize].scroll as usize;
        let rest = self.scrolls.get(k).filter(|_| self.live_scroll(k))?.rest;
        if across {
            return Some((x - rest, f.width, own.width));
        }
        let shape = self.shape(scroll);
        Some((y - rest - shape.inset_top, f.height, own.height - shape.inset_top - shape.inset_bottom))
    }

    pub fn scrolled(&mut self, id: u64, at: f64, rest: f64, glides: bool) -> Option<(u32, Option<Paged>)> {
        let k = (0..self.scrolls.len()).find(|&k| self.scrolls[k].id == id && self.live_scroll(k))?;
        let (at, rest) = if self.turned_scroll(self.scrolls[k].item) { (0.0 - at, 0.0 - rest) } else { (at, rest) };
        let s = &mut self.scrolls[k];
        let (old_at, old_rest) = (s.at, s.rest);
        let (at, rest) = (at + s.shift, rest + s.shift);
        if (rest - old_rest).abs() > 0.5 {
            s.aimed = None;
            self.settling = None;
        }
        s.at = at;
        s.rest = rest;
        s.stood = Stood { at, rest, end: s.extent.max };
        s.sent = false;
        s.glides = glides;
        s.scrolled |= (at, rest) != (old_at, old_rest);
        self.scrolled |= s.scrolled;
        let item = s.item;
        let shape = self.shapes[self.nodes[item as usize].shape as usize];
        if shape.bottom && self.nodes[item as usize].kind == NodeKind::Scroll {
            s.held = s.heads_to() >= s.extent.max - 0.5;
        }
        if self.nodes[item as usize].kind == NodeKind::Scroll && !shape.pager && at != old_at {
            let resting = at <= 0.5 || (shape.bottom && self.scrolls[k].held);
            self.scrolls[k].anchors = if resting { Anchors::default() } else { self.anchor(item, at) };
        }
        let s = &mut self.scrolls[k];
        self.moves.retain(|m| m.item != item);
        if !shape.pager || s.page <= 0.0 {
            return Some((item, None));
        }
        let page = (rest / s.page).round();
        let paged = if (rest - page * s.page).abs() <= 0.5 && rest != old_rest {
            let last = (self.count(item) as i64 - 1).max(0);
            Some(Paged::Settling((page as i64).clamp(0, last)))
        } else if at != old_at {
            Some(Paged::Moving(at / s.page))
        } else {
            None
        };
        Some((item, paged))
    }

    pub fn selected(&self, item: u32) -> i64 {
        let n = &self.nodes[item as usize];
        let last = (self.count(item) as i64 - 1).max(0);
        self.shapes[n.shape as usize].selection.clamp(0, last)
    }

    pub fn selected_child(&self, item: u32) -> Option<u32> {
        (self.count(item) > 0).then(|| self.kid(item, self.selected(item) as usize))
    }

    pub fn listed(&self) -> &[u32] {
        &self.listed
    }

    pub fn slots(&self, item: u32) -> (u32, u32) {
        let s = &self.shapes[self.nodes[item as usize].shape as usize];
        (s.scroll_slot, s.geometry_slot)
    }

    pub fn is_shown(&self, item: u32) -> bool {
        self.in_tree(item) && self.nodes[item as usize].placed
    }

    pub fn offset(&self, item: u32) -> Option<f64> {
        let n = self.nodes.get(item as usize)?;
        let s = self.scrolls.get(n.scroll as usize)?;
        (s.id == n.id && !s.free).then_some(s.at)
    }

    pub fn position(&self, item: u32) -> Option<f64> {
        let n = self.nodes.get(item as usize)?;
        let s = self.scrolls.get(n.scroll as usize)?;
        let at = if self.turned_scroll(item) { 0.0 - s.at } else { s.at - s.shift };
        (s.id == n.id && !s.free).then_some(at)
    }

    pub fn overflows(&self, item: u32) -> bool {
        self.extent(item).is_some_and(|e| e.max - e.min > 0.5)
    }

    pub fn has_more(&self, item: u32, down: bool) -> bool {
        let (Some(at), Some(e)) = (self.position(item), self.extent(item)) else { return false };
        let to = self.target(item).unwrap_or(at);
        if down { e.max - at.min(to) >= 1.0 } else { at.max(to) - e.min >= 1.0 }
    }

    pub fn length(&self, item: u32) -> Option<f64> {
        let n = self.nodes.get(item as usize)?;
        let s = self.scrolls.get(n.scroll as usize)?;
        (s.id == n.id && !s.free).then_some(if n.kind == NodeKind::Hscroll { s.content.w } else { s.content.h })
    }

    pub fn target(&self, item: u32) -> Option<f64> {
        let n = self.nodes.get(item as usize)?;
        let s = self.scrolls.get(n.scroll as usize)?;
        let rest = if self.turned_scroll(item) { 0.0 - s.rest } else { s.rest - s.shift };
        (s.id == n.id && !s.free).then_some(rest)
    }

    pub fn offset_value(&self, item: u32) -> Value {
        number(self.offset(item).unwrap_or(0.0))
    }

    pub fn geometry(&self, item: u32) -> Value {
        let n = &self.nodes[item as usize];
        let (mut x, mut y) = (0.0, 0.0);
        let mut at = item;
        while at != NONE {
            let f = self.nodes[at as usize].frame;
            x += f.x;
            y += f.y;
            at = self.nodes[at as usize].parent;
        }
        let mut pairs: Vec<(Rc<str>, Value)> = vec![
            ("width".into(), number(n.frame.width)),
            ("height".into(), number(n.frame.height)),
            ("rootX".into(), number(x)),
            ("rootY".into(), number(y)),
        ];
        if n.kind.is_scroll()
            && let Some(s) = self.scrolls.get(n.scroll as usize).filter(|s| s.id == n.id && !s.free)
        {
            let across = n.kind == NodeKind::Hscroll;
            let (ox, oy) = if across { (s.at, 0.0) } else { (0.0, s.at) };
            let max_y = (s.content.h - n.frame.height).max(0.0);
            pairs.extend([
                ("x".into(), number(ox)),
                ("y".into(), number(oy)),
                ("contentWidth".into(), number(s.content.w)),
                ("contentHeight".into(), number(s.content.h)),
                ("fromBottom".into(), number((max_y - oy).max(0.0))),
                ("fromTrailing".into(), number((s.content.w - n.frame.width - ox).max(0.0))),
            ]);
        }
        Value::Record(Record::from_pairs(pairs))
    }

    fn report(&mut self, rounded: bool) {
        let mut moved = mem::take(&mut self.moved);
        if rounded {
            moved.clear();
            if self.root != NONE {
                moved.push(self.root);
            }
            if self.top != self.root {
                moved.push(self.top);
            }
        }
        let tick = self.tick;
        let mut walk = mem::take(&mut self.walk);
        for &m in &moved {
            let mut at = self.nodes[m as usize].parent;
            let mut covered = false;
            while at != NONE {
                if self.nodes[at as usize].has(tick, MOVED) {
                    covered = true;
                    break;
                }
                at = self.nodes[at as usize].parent;
            }
            if covered {
                continue;
            }
            walk.clear();
            walk.push(m);
            if self.turns {
                self.reframe_all::<true>(&mut walk);
            } else {
                self.reframe_all::<false>(&mut walk);
            }
        }
        self.walk = walk;
        moved.clear();
        self.moved = moved;
        self.framed.sort_unstable();
        self.framed.dedup();
    }

    fn keep_from_start(&mut self, widened: &mut [(u32, f64)]) {
        widened.sort_unstable_by_key(|w| w.0);
        for &(e, _) in widened.iter() {
            for i in 0..self.count(e) {
                let c = self.kid(e, i);
                self.nodes[c as usize].set(self.tick, HELD);
            }
        }
        for n in &mut self.nodes {
            if n.parent == NONE || n.transparent() || n.has(self.tick, HELD) {
                continue;
            }
            let first = widened.partition_point(|w| w.0 < n.parent);
            let by: f64 = widened[first..].iter().take_while(|w| w.0 == n.parent).map(|w| w.1).sum();
            n.frame.x += by;
            n.shown.x += by;
        }
    }

    fn reframe_all<const TURNS: bool>(&mut self, walk: &mut Vec<u32>) {
        while let Some(e) = walk.pop() {
            self.reframe::<TURNS>(e);
            for i in 0..self.count(e) {
                walk.push(self.kid(e, i));
            }
        }
    }

    fn reframe<const TURNS: bool>(&mut self, e: u32) {
        let scale = self.pixels();
        let round = |v: f64| (v * scale).round();
        let parent = self.nodes[e as usize].parent;
        let (base, corner) = if parent == NONE {
            ((0.0, 0.0), (0.0, 0.0))
        } else if self.nodes[parent as usize].kind.is_scroll() {
            ((0.0, 0.0), (0.0, self.lifted(e) * scale))
        } else {
            let p = &self.nodes[parent as usize];
            (p.abs, (round(p.abs.0), round(p.abs.1)))
        };
        let n = &mut self.nodes[e as usize];
        let f = n.frame;
        let abs = (base.0 + f.x, base.1 + f.y);
        n.abs = abs;
        let (x0, y0) = (round(abs.0), round(abs.1));
        let (x1, y1) = (round(abs.0 + f.width), round(abs.1 + f.height));
        let shown = Rect {
            x: (x0 - corner.0) / scale,
            y: (y0 - corner.1) / scale,
            width: (x1 - x0) / scale,
            height: (y1 - y0) / scale,
        };
        if shown != n.shown || n.has(self.tick, RETEXT) {
            if TURNS && self.watches {
                if n.right_to_left()
                    && shown.width != n.shown.width
                    && !matches!(n.kind, NodeKind::Text | NodeKind::Spacer)
                {
                    let widened = &mut self.shifts.get_or_insert_default().widened;
                    if !n.has(self.tick, FRESH) || !widened.is_empty() {
                        widened.push((e, shown.width - n.shown.width));
                    }
                }
                n.set(self.tick, FRAMED);
            }
            n.shown = shown;
            self.framed.push(e);
        }
    }
}

#[cfg(test)]
mod sizes {
    #[test]
    fn a_node_stays_small() {
        assert!(size_of::<super::Node>() <= 352, "{}", size_of::<super::Node>());
    }
}
