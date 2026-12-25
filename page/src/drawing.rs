use std::mem;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::curve::Curve;
use crate::items::{ADDED, CHILDREN, FIXED, Items, NO_ITEM, PROPS};
use crate::layout::{Layout, whole};
use crate::look::{EdgeGradient, Font, FontSpec, ITALIC, MONOSPACED, Theme, font_size, weight};
use crate::motion::SLIDE;
use crate::path::{self, Shape};
use crate::{Document, Node, NodeKind, Prop, PropKey, PropValue, Record, Value};

pub const CHANGE_ADDED: u32 = 1;
pub const CHANGE_FRAME: u32 = 2;
pub const CHANGE_STYLE: u32 = 4;
pub const CHANGE_CONTENT: u32 = 8;
pub const CHANGE_ANIMATIONS: u32 = 16;
pub const CHANGE_CHILDREN: u32 = 32;
pub const CHANGE_LIFT: u32 = 64;
const INSERTED: usize = 16;

pub const IS_DISABLED: u32 = 2;
pub const IS_HOVERED: u32 = 4;
pub const IS_PRESSED: u32 = 8;
pub const PRESS_OPACITY: f64 = 0.6;
pub const IS_FOCUSED: u32 = 16;
pub const TAKES_FOCUS: u32 = 32;
pub const IS_REVEALED: u32 = 64;
pub const IS_RIGHT_TO_LEFT: u32 = 128;
pub const IS_LANDING: u32 = 256;

pub const RUN_UNDERLINE: u32 = 1;
pub const RUN_STRIKETHROUGH: u32 = 2;
pub const RUN_LINK: u32 = 4;
pub const RUN_STARTS_LINK: u32 = 8;
pub const RUN_SPOILER: u32 = 16;

pub const SCROLL_ACROSS: u32 = 1;
pub const SCROLL_HIDES_BAR: u32 = 2;
pub const SCROLL_BOUNCES_START: u32 = 4;
pub const SCROLL_BOUNCES_END: u32 = 8;
pub const SCROLL_PAGES: u32 = 16;

const KEYS: usize = PropKey::ALL.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Group,
    Text,
    Image,
    Path,
    Control,
    Field,
    Content,
    Scroll,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    Natural,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Truncation {
    End,
    Middle,
    Start,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Stretch,
    Inside,
    Fill,
    Center,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientKind {
    Linear,
    Radial,
    Conic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnd {
    Flat,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineJoin {
    Sharp,
    Round,
    Flat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    Switch,
    Slider,
    Progress,
    Spinner,
    Segments,
    CheckBox,
    RadioButton,
    ComboBox,
}

impl ControlKind {
    pub fn flips(self) -> bool {
        matches!(self, ControlKind::Switch | ControlKind::CheckBox | ControlKind::RadioButton)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub kind: GradientKind,
    pub start: (f64, f64),
    pub end: (f64, f64),
    pub stops: Vec<(f64, u32)>,
}

impl Gradient {
    fn average(&self) -> u32 {
        let sum = |of: &dyn Fn(u32) -> u32| self.stops.iter().map(|&(_, color)| u64::from(of(color))).sum::<u64>();
        let alpha = sum(&|color| color >> 24);
        if alpha == 0 {
            return 0;
        }
        let count = self.stops.len() as u64;
        let channel = |shift: u32| ((sum(&|c| (c >> 24) * (c >> shift & 255)) + alpha / 2) / alpha) << shift;
        (((alpha + count / 2) / count) << 24 | channel(16) | channel(8) | channel(0)) as u32
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Border {
    pub color: u32,
    pub widths: [f64; 4],
    pub dash: f64,
    pub gap: f64,
    pub dash_start: f64,
    pub background_inside: bool,
    pub gradient: Option<Rc<EdgeGradient>>,
    pub at_once: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub color: u32,
    pub opacity: f64,
    pub radius: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub opacity: f64,
    pub fade: f64,
    pub anchor: (f64, f64),
    pub offset: (f64, f64),
    pub shift: (f64, f64),
    pub scale: (f64, f64),
    pub grow: (f64, f64),
    pub tilt: (f64, f64),
    pub rotation: f64,
    pub perspective: f64,
    pub matrix: Option<Box<[f64; 16]>>,
    pub background: u32,
    pub at_once: bool,
    pub gradient: Option<Box<Gradient>>,
    pub material: Rc<str>,
    pub border: Option<Box<Border>>,
    pub shadow: Option<Box<Shadow>>,
    pub corners: [f64; 4],
    pub round: bool,
    pub smooth_corners: bool,
    pub clips: bool,
    pub hides_back: bool,
    pub mirrored: bool,
    pub blur: f64,
}

impl Default for Style {
    fn default() -> Style {
        Style {
            opacity: 1.0,
            fade: 1.0,
            anchor: (0.5, 0.5),
            offset: (0.0, 0.0),
            shift: (0.0, 0.0),
            scale: (1.0, 1.0),
            grow: (1.0, 1.0),
            tilt: (0.0, 0.0),
            rotation: 0.0,
            perspective: 0.0,
            matrix: None,
            background: 0,
            at_once: false,
            gradient: None,
            material: empty(),
            border: None,
            shadow: None,
            corners: [0.0; 4],
            round: false,
            smooth_corners: false,
            clips: false,
            hides_back: false,
            mirrored: false,
            blur: 0.0,
        }
    }
}

impl Style {
    pub fn corners_in(&self, width: f64, height: f64) -> [f64; 4] {
        let half = (width.min(height) / 2.0).max(0.0);
        if self.round {
            return [half; 4];
        }
        self.corners.map(|c| c.min(half))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub text: Rc<str>,
    pub image: Rc<str>,
    pub image_size: (f64, f64),
    pub font: Font,
    pub color: u32,
    pub flags: u32,
    pub link: Rc<str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub layout: u64,
    pub runs: Vec<Run>,
    pub align: Align,
    pub truncation: Truncation,
    pub max_lines: u32,
    pub line_height: f64,
    pub right_to_left: bool,
}

impl Text {
    fn same_layout(&self, other: &Text) -> bool {
        self.align == other.align
            && self.right_to_left == other.right_to_left
            && self.truncation == other.truncation
            && self.max_lines == other.max_lines
            && self.line_height == other.line_height
            && self.runs.len() == other.runs.len()
            && self.runs.iter().zip(&other.runs).all(|(a, b)| {
                a.text == b.text
                    && a.image == b.image
                    && a.image_size == b.image_size
                    && a.font == b.font
                    && a.flags == b.flags
            })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PathLook {
    pub shape: Rc<Shape>,
    pub even_odd: bool,
    pub fill: u32,
    pub line: u32,
    pub line_width: f64,
    pub line_end: LineEnd,
    pub line_join: LineJoin,
    pub line_from: f64,
    pub line_to: f64,
    pub dash: f64,
    pub gap: f64,
    pub dash_start: f64,
}

impl PathLook {
    pub fn points_in(&self, width: f64, height: f64) -> Vec<(f64, f64)> {
        self.shape.fitted(width, height)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub kind: ControlKind,
    pub look: Rc<str>,
    pub value: f64,
    pub mixed: bool,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub ticks: f64,
    pub titles: Vec<Rc<str>>,
    pub tint: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub text: Rc<str>,
    pub placeholder: Rc<str>,
    pub look: Rc<str>,
    pub font: Font,
    pub color: u32,
    pub max_lines: u32,
    pub max_length: u32,
    pub secret: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scroll {
    pub flags: u32,
    pub bar: (f64, f64),
    pub look: Rc<str>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    None,
    Text(Text),
    Image { name: Rc<str>, fit: Fit, tint: u32 },
    Path(PathLook),
    Control(Control),
    Field(Field),
    Content { name: Rc<str>, tint: u32 },
    Scroll(Scroll),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SwipeAction {
    pub id: Rc<str>,
    pub title: Rc<str>,
    pub icon: Rc<str>,
    pub color: u32,
    pub icon_color: u32,
    pub text_color: u32,
    pub destructive: bool,
    pub fill: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Swipe {
    pub leading: Vec<SwipeAction>,
    pub trailing: Vec<SwipeAction>,
    pub edge: f64,
    pub trailing_inset: f64,
    pub pills: bool,
    pub surface: u32,
    pub surface_radius: f64,
    pub surface_inset: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub kind: Kind,
    pub flags: u32,
    pub name: Rc<str>,
    pub style: Option<Box<Style>>,
    pub content: Content,
    pub swipe: Option<Box<Swipe>>,
    pub app: Option<Rc<Vec<Value>>>,
}

impl Look {
    pub fn swipes(&self) -> impl Iterator<Item = &SwipeAction> {
        self.swipe.iter().flat_map(|s| s.leading.iter().chain(&s.trailing))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Animated {
    pub transition: Rc<str>,
    pub curve: Option<Curve>,
    pub colors: Option<Curve>,
    pub matched: Rc<str>,
    pub keyframes: Option<Value>,
    pub content: Rc<str>,
}

impl Animated {
    fn of(props: &Props) -> Option<Box<Animated>> {
        const KEYS: [PropKey; 6] = [
            PropKey::Transition,
            PropKey::Animation,
            PropKey::ColorAnimation,
            PropKey::MatchedGeometry,
            PropKey::Keyframes,
            PropKey::ContentTransition,
        ];
        if KEYS.iter().all(|&k| props.get(k).is_none()) {
            return None;
        }
        let animated = Animated {
            transition: props.string(PropKey::Transition),
            curve: props.get(PropKey::Animation).and_then(Curve::parse),
            colors: props.get(PropKey::ColorAnimation).and_then(Curve::parse),
            matched: props.string(PropKey::MatchedGeometry),
            keyframes: props.get(PropKey::Keyframes).filter(|v| matches!(v, Value::Record(_))).cloned(),
            content: props.string(PropKey::ContentTransition),
        };
        let none = animated.transition.is_empty()
            && animated.curve.is_none()
            && animated.colors.is_none()
            && animated.matched.is_empty()
            && animated.keyframes.is_none()
            && animated.content.is_empty();
        (!none).then(|| Box::new(animated))
    }

    pub fn exit(&self) -> Option<&str> {
        match &*self.transition {
            "none" => Some("none"),
            t => t.split_once('|').map(|(_, exit)| exit).filter(|e| !e.is_empty()),
        }
    }

    pub fn appear(&self) -> &str {
        self.transition.split_once('|').map_or(&*self.transition, |(appear, _)| appear)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub item: u32,
    pub id: u64,
    pub parent: u32,
    pub end: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Context {
    font: FontSpec,
    foreground: Option<Value>,
    disabled: bool,
    quiet: bool,
    tapped: bool,
    state: u32,
    right_to_left: bool,
}

#[derive(Clone)]
struct Shared(Rc<Context>);

thread_local! {
    static PLAIN: Shared = Shared(Rc::new(Context::default()));
    static PLAIN_RIGHT_TO_LEFT: Shared = Shared(Rc::new(Context { right_to_left: true, ..Context::default() }));
}

impl Default for Shared {
    fn default() -> Shared {
        PLAIN.with(Shared::clone)
    }
}

impl Shared {
    fn root(right_to_left: bool) -> Shared {
        if right_to_left { PLAIN_RIGHT_TO_LEFT.with(Shared::clone) } else { Shared::default() }
    }
}

fn direction_of(value: &Value) -> Option<bool> {
    match value.as_str()? {
        "rightToLeft" | "rtl" => Some(true),
        "leftToRight" | "ltr" => Some(false),
        _ => None,
    }
}

#[derive(Default)]
struct Slot {
    id: u64,
    live: bool,
    buried: bool,
    context: Shared,
    look: Option<Rc<Look>>,
    hidden: bool,
    holds_focus: bool,
    in_row: u8,
    pending: u32,
    stamp: u64,
    seen: u64,
    shown: u64,
    position: u32,
    kids: u64,
    replaced: bool,
    version: u64,
    leaving: bool,
    held: bool,
    animated: Option<Box<Animated>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Parting {
    pub moves: bool,
    pub still: bool,
}

struct Leaving {
    parent: (u32, u64),
    after: (u32, u64),
    entries: Vec<(u32, u64, u32, u32)>,
    until: f64,
}

#[derive(Default)]
pub struct Drawing {
    scale: f64,
    halves_up: bool,
    slots: Vec<Slot>,
    order: Vec<Entry>,
    touched: Vec<u32>,
    changes: Vec<(u32, u32)>,
    removed: Vec<u64>,
    restructured: bool,
    structure: bool,
    rearranged: bool,
    expired: bool,
    row_stops: Option<Box<RowStops>>,
    refreshed: Vec<u32>,
    heard: Vec<u32>,
    stamp: u64,
    forgotten: Vec<u64>,
    walk: Vec<u32>,
    depths: Vec<(u32, u32, u8)>,
    gone: Vec<bool>,
    lit: Vec<(u32, u64)>,
    pressed: Option<(u32, u64)>,
    focused: Option<(u32, u64)>,
    revealed: Vec<(u32, u64)>,
    tapped_context: Option<Shared>,
    leaving: Vec<Leaving>,
    parted: Vec<u32>,
    returned: Vec<u32>,
    released: Vec<u32>,
    buried: Vec<u32>,
    before: Vec<Entry>,
    matched: Vec<(Rc<str>, u32)>,
    fresh: Vec<Rc<str>>,
    moving: usize,
    swaps: Vec<(u32, Rc<Look>)>,
    ghosts: Vec<(u32, u64, u32, u64)>,
    described: u64,
    climb: Vec<(u32, u32, bool)>,
    hashes: Vec<u64>,
    raised: Option<Box<Raised>>,
}

#[derive(Debug, Default)]
struct Raised {
    row: u32,
    id: u64,
    plates: Vec<u32>,
    plate: u32,
    behind: Option<u32>,
    corners: [f64; 4],
    until: f64,
}

fn is_opaque(color: u32) -> bool {
    color >> 24 == 255
}

fn over(color: u32, opaque: u32) -> u32 {
    let alpha = color >> 24;
    let channel = |shift: u32| {
        let (above, below) = (color >> shift & 255, opaque >> shift & 255);
        ((above * alpha + below * (255 - alpha) + 127) / 255) << shift
    };
    0xff00_0000 | channel(16) | channel(8) | channel(0)
}

pub const LIFT_SHADOW: Shadow = Shadow { color: 0xff00_0000, opacity: 0.22, radius: 12.0, x: 0.0, y: 4.0 };

static LAYOUTS: AtomicU64 = AtomicU64::new(0);

fn next_layout() -> u64 {
    LAYOUTS.fetch_add(1, Ordering::Relaxed) + 1
}

fn layout_of(look: &Option<Rc<Look>>) -> Option<u64> {
    match look.as_deref().map(|l| &l.content) {
        Some(Content::Text(t)) => Some(t.layout),
        _ => None,
    }
}

pub(crate) fn is_visual(kind: NodeKind) -> bool {
    !kind.is_transparent() && kind != NodeKind::Spacer
}

const IS_QUIET: u8 = 1;
const FIXES_ROW: u8 = 2;
const HAS_WORDS: u8 = 4;
const TAKES_OWN: u8 = 8;
const IS_STOP: u8 = 16;

#[derive(Clone, Copy)]
pub(crate) struct Changed {
    pub(crate) item: u32,
    pub(crate) around: u32,
}

#[derive(Default)]
pub(crate) struct RowStops {
    has_split_rows: bool,
    pub(crate) changed: Vec<Changed>,
    pub(crate) rows: Vec<(u32, u32)>,
    pub(crate) tops: Vec<u32>,
    pub(crate) walk: Vec<u32>,
    before: Vec<(u32, bool)>,
}

impl RowStops {
    fn note(&mut self, item: u32) {
        self.changed.push(Changed { item, around: NO_ITEM });
    }
}

const OWN: u16 = 1 << 15;
const NOT_SHOWN: u64 = 0;

struct Props<'a> {
    places: [u16; KEYS],
    app: Vec<u16>,
    props: &'a [Prop],
    own: &'a [Value],
}

impl<'a> Props<'a> {
    fn of(document: &'a Document, items: &'a Items, item: u32) -> Props<'a> {
        let mut places = [0; KEYS];
        let mut app = Vec::new();
        let mut k = 0;
        let own = items.values(item);
        let props = &document.nodes[items.node(item) as usize].props[..];
        for (at, p) in props.iter().enumerate().take(usize::from(OWN) - 1) {
            match &p.value {
                PropValue::Constant(_) => places[p.key as usize] = at as u16 + 1,
                PropValue::Expr(_) | PropValue::Binding(_) => {
                    if k < own.len() {
                        places[p.key as usize] = OWN | (k as u16 + 1);
                    }
                    k += 1;
                }
                _ => {}
            }
            if p.key == PropKey::AppModifier && places[p.key as usize] != 0 {
                app.push(places[p.key as usize]);
            }
        }
        Props { places, app, props, own }
    }

    fn app(&self) -> Option<Rc<Vec<Value>>> {
        if self.app.is_empty() {
            return None;
        }
        let app: Vec<_> =
            self.app.iter().filter_map(|&place| self.at(place)).filter(|v| !v.is_null()).cloned().collect();
        (!app.is_empty()).then(|| Rc::new(app))
    }

    fn raw(&self, key: PropKey) -> Option<&'a Value> {
        self.at(self.places[key as usize])
    }

    fn at(&self, place: u16) -> Option<&'a Value> {
        if place == 0 {
            None
        } else if place & OWN != 0 {
            self.own.get(usize::from(place & !OWN) - 1)
        } else {
            match &self.props.get(usize::from(place) - 1)?.value {
                PropValue::Constant(c) => Some(c),
                _ => None,
            }
        }
    }

    fn get(&self, key: PropKey) -> Option<&'a Value> {
        self.raw(key).filter(|v| !v.is_null())
    }

    fn number(&self, key: PropKey) -> Option<f64> {
        self.get(key).and_then(Value::as_finite_double)
    }

    fn text(&self, key: PropKey) -> Option<&'a str> {
        self.get(key).and_then(Value::as_str)
    }

    fn truthy(&self, key: PropKey) -> bool {
        self.get(key).is_some_and(Value::is_truthy)
    }

    fn string(&self, key: PropKey) -> Rc<str> {
        match self.get(key) {
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.text().into(),
            None => empty(),
        }
    }
}

const FONT_KEYS: [PropKey; 8] = [
    PropKey::Font,
    PropKey::FontSize,
    PropKey::FontWeight,
    PropKey::Monospaced,
    PropKey::LineHeight,
    PropKey::LineHeightPoints,
    PropKey::FontDesign,
    PropKey::Italic,
];

pub fn empty() -> Rc<str> {
    thread_local! { static EMPTY: Rc<str> = Rc::from(""); }
    EMPTY.with(Rc::clone)
}

fn field<'a>(record: &'a Record, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| record.get(k)).filter(|v| !v.is_null())
}

fn number_of(record: &Record, keys: &[&str]) -> Option<f64> {
    field(record, keys).and_then(Value::as_finite_double)
}

fn pair_of(value: &Value) -> Option<(f64, f64)> {
    match value {
        Value::List(l) if l.len() == 2 => Some((l[0].as_finite_double()?, l[1].as_finite_double()?)),
        Value::Record(r) => Some((number_of(r, &["x"])?, number_of(r, &["y"])?)),
        _ => None,
    }
}

fn anchor_of(value: &Value) -> Option<(f64, f64)> {
    if let Some(name) = value.as_str() {
        return Some(match name {
            "center" => (0.5, 0.5),
            "leading" | "left" => (0.0, 0.5),
            "trailing" | "right" => (1.0, 0.5),
            "top" => (0.5, 0.0),
            "bottom" => (0.5, 1.0),
            "topLeading" | "topLeft" => (0.0, 0.0),
            "topTrailing" | "topRight" => (1.0, 0.0),
            "bottomLeading" | "bottomLeft" => (0.0, 1.0),
            "bottomTrailing" | "bottomRight" => (1.0, 1.0),
            _ => return None,
        });
    }
    pair_of(value)
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_list().map(|l| l.iter().filter_map(Value::as_finite_double).collect()).unwrap_or_default()
}

fn dashes(value: &Value) -> (f64, f64, f64) {
    let (pattern, phase) = match value {
        Value::Record(r) => {
            (field(r, &["pattern", "value"]).map(numbers).unwrap_or_default(), number_of(r, &["phase"]))
        }
        v => (numbers(v), None),
    };
    let dash = pattern.first().copied().unwrap_or(0.0).max(0.0);
    let gap = pattern.get(1).copied().unwrap_or(dash).max(0.0);
    (dash, gap, phase.unwrap_or(0.0))
}

fn matrix_of(value: &Value) -> Option<[f64; 16]> {
    let list = match value {
        Value::Record(r) => numbers(field(r, &["matrix", "value"])?),
        v => numbers(v),
    };
    match list.len() {
        6 => {
            let [a, b, c, d, tx, ty] = [list[0], list[1], list[2], list[3], list[4], list[5]];
            Some([a, b, 0.0, 0.0, c, d, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, tx, ty, 0.0, 1.0])
        }
        16 => list.try_into().ok(),
        _ => None,
    }
}

struct Describer<'a> {
    props: &'a Props<'a>,
    theme: &'a Theme,
    scale: f64,
    halves_up: bool,
    context: &'a Context,
    state: u32,
    turned: bool,
}

impl Describer<'_> {
    fn color(&self, key: PropKey) -> Option<u32> {
        self.props.get(key).and_then(|v| self.theme.color(v))
    }

    fn shade(&self, key: PropKey) -> Option<(u32, Option<&str>)> {
        let value = self.props.get(key)?;
        Some((self.theme.color(value)?, value.as_str()))
    }

    fn token(&self, name: &str) -> u32 {
        self.theme.token(name).unwrap_or(0)
    }

    fn foreground(&self) -> Option<u32> {
        self.lit(PropKey::PressTint, PropKey::HoverTint)
            .and_then(|v| self.theme.color(v))
            .or_else(|| self.context.foreground.as_ref().and_then(|v| self.theme.color(v)))
    }

    fn lit(&self, pressed: PropKey, hovered: PropKey) -> Option<&Value> {
        let state = self.context.state;
        let p = &self.props;
        (state & IS_PRESSED != 0)
            .then(|| p.get(pressed))
            .flatten()
            .or_else(|| (state & (IS_HOVERED | IS_PRESSED) != 0).then(|| p.get(hovered)).flatten())
    }

    fn font(&self) -> (Font, f64) {
        self.theme.font(&self.context.font)
    }

    fn corners(&self, style: &mut Style) {
        let base = self.props.number(PropKey::CornerRadius).unwrap_or(0.0).max(0.0);
        style.corners = [base; 4];
        if let Some(Value::Record(r)) = self.props.get(PropKey::Corners) {
            let all = number_of(r, &["all"]).unwrap_or(base).max(0.0);
            let corner = |k: &str| number_of(r, &[k]).unwrap_or(all).max(0.0);
            style.corners =
                [corner("topLeading"), corner("topTrailing"), corner("bottomTrailing"), corner("bottomLeading")];
            if self.context.right_to_left {
                style.corners.swap(0, 1);
                style.corners.swap(2, 3);
            }
            style.smooth_corners = r.get("curve").and_then(Value::as_str) == Some("continuous");
        }
    }

    fn border(&self) -> Option<Border> {
        let (hovered, pressed) = (self.state & (IS_HOVERED | IS_PRESSED) != 0, self.state & IS_PRESSED != 0);
        let versions = [(PropKey::PressBorder, pressed), (PropKey::HoverBorder, hovered), (PropKey::BorderColor, true)];
        let found = versions.iter().filter(|v| v.1).find_map(|&(key, _)| {
            let value = self.props.get(key)?;
            Some((self.theme.color(value)?, self.theme.gradient(value)))
        });
        let (color, gradient) = found.unwrap_or_else(|| (self.token("separator"), None));
        let at_once = gradient.is_some() || versions[..2].iter().any(|v| self.props.get(v.0).is_some());
        let (dash, gap, dash_start) = self.props.get(PropKey::Dash).map(dashes).unwrap_or_default();
        let background_inside = self.props.text(PropKey::BorderBackground) == Some("inner");
        if let Some(Value::Record(r)) = self.props.get(PropKey::BorderSides) {
            let side = |k: &str| whole(number_of(r, &[k]).unwrap_or(0.0).max(0.0), self.scale, self.halves_up);
            let (left, right) =
                if self.context.right_to_left { ("trailing", "leading") } else { ("leading", "trailing") };
            let widths = [side(left), side("top"), side(right), side("bottom")];
            return widths.iter().any(|&w| w > 0.0).then_some(Border {
                color,
                widths,
                dash: 0.0,
                gap: 0.0,
                dash_start: 0.0,
                background_inside,
                gradient,
                at_once,
            });
        }
        let width = whole(self.props.number(PropKey::BorderWidth).unwrap_or(0.0), self.scale, self.halves_up);
        (width > 0.0).then_some(Border {
            color,
            widths: [width; 4],
            dash,
            gap,
            dash_start,
            background_inside,
            gradient,
            at_once,
        })
    }

    fn shadow(&self) -> Option<Shadow> {
        if let Some(Value::Record(r)) = self.props.get(PropKey::ShadowStyle) {
            let radius = number_of(r, &["radius"]).unwrap_or(6.0).max(0.0);
            return Some(Shadow {
                color: field(r, &["color"]).and_then(|v| self.theme.color(v)).unwrap_or(0xff00_0000),
                opacity: number_of(r, &["opacity"]).unwrap_or(0.18).clamp(0.0, 1.0),
                radius,
                x: number_of(r, &["x"]).unwrap_or(0.0),
                y: number_of(r, &["y"]).unwrap_or(radius / 3.0),
            });
        }
        let radius = self.props.number(PropKey::Shadow)?;
        (radius > 0.0).then_some(Shadow { color: 0xff00_0000, opacity: 0.18, radius, x: 0.0, y: radius / 3.0 })
    }

    fn gradient(&self) -> Option<Gradient> {
        let Some(Value::Record(r)) = self.props.get(PropKey::Gradient) else { return None };
        let colors: Vec<u32> =
            field(r, &["colors"])?.as_list()?.iter().map(|c| self.theme.color(c).unwrap_or(0)).collect();
        if colors.is_empty() {
            return None;
        }
        let at = field(r, &["stops", "locations"]).map(numbers).unwrap_or_default();
        let last = (colors.len() - 1).max(1) as f64;
        let stops = colors
            .iter()
            .enumerate()
            .map(|(i, &c)| (at.get(i).copied().unwrap_or(i as f64 / last).clamp(0.0, 1.0), c))
            .collect();
        let center = field(r, &["center"]).and_then(pair_of).unwrap_or((0.5, 0.5));
        let (kind, start, end) = match r.get("type").and_then(Value::as_str) {
            Some("radial") => (GradientKind::Radial, center, (center.0 + 0.5, center.1 + 0.5)),
            Some("conic") => {
                let (sin, cos) = number_of(r, &["startAngle"]).unwrap_or(0.0).to_radians().sin_cos();
                (GradientKind::Conic, center, (center.0 + cos * 0.5, center.1 + sin * 0.5))
            }
            _ => match (field(r, &["start"]).and_then(pair_of), field(r, &["end"]).and_then(pair_of)) {
                (Some(s), Some(e)) => (GradientKind::Linear, s, e),
                _ => {
                    let (sin, cos) = number_of(r, &["angle"]).unwrap_or(90.0).to_radians().sin_cos();
                    (GradientKind::Linear, (0.5 - cos / 2.0, 0.5 - sin / 2.0), (0.5 + cos / 2.0, 0.5 + sin / 2.0))
                }
            },
        };
        let (start, end) = match (self.context.right_to_left, kind) {
            (false, _) => (start, end),
            (true, GradientKind::Radial) => ((1.0 - start.0, start.1), (1.5 - start.0, end.1)),
            (true, _) => ((1.0 - start.0, start.1), (1.0 - end.0, end.1)),
        };
        Some(Gradient { kind, start, end, stops })
    }

    fn style(&self, kind: NodeKind, look: Kind) -> Style {
        let p = &self.props;
        let mut s = Style { opacity: p.number(PropKey::Opacity).unwrap_or(1.0).clamp(0.0, 1.0), ..Style::default() };
        if let Some(a) = p.get(PropKey::Anchor).and_then(anchor_of) {
            s.anchor = if self.context.right_to_left { (1.0 - a.0, a.1) } else { a };
        }
        let x = p.number(PropKey::OffsetX).unwrap_or(0.0);
        s.offset = (if self.turned { 0.0 - x } else { x }, p.number(PropKey::OffsetY).unwrap_or(0.0));
        let scale = p.number(PropKey::Scale).unwrap_or(1.0);
        s.scale = (scale * p.number(PropKey::ScaleX).unwrap_or(1.0), scale * p.number(PropKey::ScaleY).unwrap_or(1.0));
        s.rotation = p.number(PropKey::Rotation).unwrap_or(0.0);
        s.matrix = p.get(PropKey::Transform).and_then(matrix_of).map(Box::new);
        let mut named = None;
        s.background = match (kind, look) {
            (_, Kind::Path) => 0,
            (NodeKind::Divider, _) => self
                .color(PropKey::Foreground)
                .or_else(|| self.color(PropKey::Background))
                .unwrap_or_else(|| self.token("separator")),
            _ => {
                let own = match kind {
                    NodeKind::Rect | NodeKind::Circle => {
                        self.shade(PropKey::Background).or_else(|| self.shade(PropKey::Foreground))
                    }
                    _ => self.shade(PropKey::Background),
                };
                let backdrop = match p.get(PropKey::Backdrop) {
                    Some(Value::Record(r)) => field(r, &["material"]),
                    _ => None,
                };
                let is_field = look == Kind::Field;
                match (own, backdrop) {
                    (Some((color, name)), backdrop) => {
                        named = backdrop.and_then(Value::as_str).or(name);
                        color
                    }
                    (None, Some(name)) => {
                        named = name.as_str();
                        let color = self.theme.color(name);
                        color.unwrap_or_else(|| if is_field { self.token("surface") } else { 0 })
                    }
                    (None, None) if is_field => {
                        named = Some("surface");
                        self.token("surface")
                    }
                    (None, None) => 0,
                }
            }
        };
        let pressed = self.state & IS_PRESSED != 0;
        let hovered = self.state & (IS_HOVERED | IS_PRESSED) != 0;
        let lit = pressed.then(|| self.shade(PropKey::PressColor)).flatten();
        let lit = lit.or_else(|| hovered.then(|| self.shade(PropKey::HoverColor)).flatten());
        if let Some((color, name)) = lit {
            s.background = color;
            named = name;
        }
        if let Some(material) = named.and_then(|name| self.theme.material(name)) {
            s.material = material;
        }
        if pressed {
            if let Some(k) = p.number(PropKey::PressScale) {
                s.grow = (k, k);
            } else if [PropKey::PressColor, PropKey::HoverColor, PropKey::PressBorder, PropKey::HoverBorder]
                .iter()
                .all(|&key| p.get(key).is_none())
            {
                s.fade = p.number(PropKey::PressOpacity).unwrap_or(PRESS_OPACITY).clamp(0.0, 1.0);
            }
        }
        s.gradient = self.gradient().map(Box::new);
        if look != Kind::Path {
            s.border = self.border().map(Box::new);
        }
        s.shadow = self.shadow().map(Box::new);
        self.corners(&mut s);
        s.round = kind == NodeKind::Circle;
        s.clips = p.truthy(PropKey::Clip) || look == Kind::Scroll;
        s.mirrored = self.context.right_to_left && p.truthy(PropKey::FlipsForRightToLeft);
        s
    }

    fn swipe(&self) -> Option<Swipe> {
        let r = self.props.get(PropKey::Reveal)?.as_record()?;
        let runs = |p: &Prop| p.key == PropKey::OnReveal && matches!(p.value, PropValue::Action(_));
        if !self.props.props.iter().any(runs) {
            return None;
        }
        let actions = |key: &str| -> Vec<SwipeAction> {
            let Some(list) = r.get(key).and_then(Value::as_list) else { return Vec::new() };
            list.iter()
                .filter_map(Value::as_record)
                .map(|o| {
                    let text = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").into();
                    let color = |k: &str| o.get(k).and_then(|v| self.theme.color(v)).unwrap_or(0);
                    let on = |k: &str| o.get(k).is_some_and(Value::is_truthy);
                    SwipeAction {
                        id: text("id"),
                        title: text("title"),
                        icon: text("icon"),
                        color: color("color"),
                        icon_color: color("iconColor"),
                        text_color: color("textColor"),
                        destructive: on("destructive"),
                        fill: on("fill"),
                    }
                })
                .collect()
        };
        let number = |k: &str, or: f64| r.get(k).and_then(Value::as_finite_double).unwrap_or(or);
        let swipe = Swipe {
            leading: actions("leading"),
            trailing: actions("trailing"),
            edge: number("edge", 0.0).max(0.0),
            trailing_inset: number("trailingInset", 0.0).max(0.0),
            pills: r.get("style").and_then(Value::as_str) == Some("pills"),
            surface: r.get("surface").and_then(|v| self.theme.color(v)).unwrap_or(0),
            surface_radius: number("surfaceRadius", 14.0).max(0.0),
            surface_inset: number("surfaceInset", 3.0).max(0.0),
        };
        (!swipe.leading.is_empty() || !swipe.trailing.is_empty()).then_some(swipe)
    }

    fn runs(&self, base: Font) -> Vec<Run> {
        let p = &self.props;
        let color = self.foreground().unwrap_or_else(|| self.token("text"));
        let mut flags = 0;
        if p.truthy(PropKey::Underline) {
            flags |= RUN_UNDERLINE;
        }
        if p.truthy(PropKey::Strikethrough) {
            flags |= RUN_STRIKETHROUGH;
        }
        let plain = |text: Rc<str>| Run {
            text,
            image: empty(),
            image_size: (0.0, 0.0),
            font: base.clone(),
            color,
            flags,
            link: empty(),
        };
        match p.get(PropKey::Spans).and_then(Value::as_list) {
            Some(spans) => {
                let link = self.theme.token("link").or_else(|| self.theme.token("accent")).unwrap_or(color);
                let mut runs: Vec<Run> =
                    spans.iter().filter_map(Value::as_record).map(|r| self.span(r, &plain, link)).collect();
                for i in 0..runs.len() {
                    let goes_on = i > 0 && runs[i - 1].flags & RUN_LINK != 0 && runs[i - 1].link == runs[i].link;
                    if runs[i].flags & RUN_LINK != 0 && !goes_on {
                        runs[i].flags |= RUN_STARTS_LINK;
                    }
                }
                runs
            }
            None => vec![plain(p.string(PropKey::Text))],
        }
    }

    fn span(&self, r: &Record, plain: &dyn Fn(Rc<str>) -> Run, link: u32) -> Run {
        let text = match r.get("text") {
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.text().into(),
            None => empty(),
        };
        let mut run = plain(text);
        let on = |k: &str| r.get(k).is_some_and(Value::is_truthy);
        if let Some(w) = r.get("weight").and_then(weight) {
            run.font.weight = w;
        }
        if let Some(s) = r.get("size").and_then(font_size) {
            run.font.size = s.clamp(1.0, 200.0);
        }
        match r.get("italic") {
            Some(v) if v.is_truthy() => run.font.flags |= ITALIC,
            Some(_) => run.font.flags &= !ITALIC,
            None => {}
        }
        if on("mono") {
            run.font.flags |= MONOSPACED;
        }
        if on("rounded") {
            run.font.family = "rounded".into();
        }
        if on("strike") {
            run.flags |= RUN_STRIKETHROUGH;
        }
        if on("underline") {
            run.flags |= RUN_UNDERLINE;
        }
        if on("spoiler") && self.state & IS_REVEALED == 0 {
            run.flags |= RUN_SPOILER;
        }
        let target = match r.get("link") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(v) => Some(v.text().into()),
        };
        if let Some(target) = target.filter(|t: &Rc<str>| !t.is_empty()) {
            run.flags |= RUN_LINK;
            run.color = link;
            run.link = target;
        }
        if let Some(c) = field(r, &["color"]).and_then(|c| self.theme.color(c)) {
            run.color = c;
        }
        if let Some(Value::String(image)) = r.get("image") {
            run.image = image.clone();
            run.image_size = (run.font.size, run.font.size);
        }
        run
    }

    fn text(&self) -> Text {
        let p = &self.props;
        let (base, line_height) = self.font();
        let truncation = match p.text(PropKey::Truncation) {
            Some("middle") => Truncation::Middle,
            Some("head" | "start") => Truncation::Start,
            _ => Truncation::End,
        };
        let mut max_lines = p.number(PropKey::LineLimit).unwrap_or(0.0).clamp(0.0, u32::MAX as f64) as u32;
        if max_lines == 0 && truncation != Truncation::End {
            max_lines = 1;
        }
        Text {
            layout: 0,
            runs: self.runs(base),
            align: match p.text(PropKey::TextAlign) {
                Some("center") => Align::Center,
                Some("trailing" | "end") => Align::End,
                Some("natural") => Align::Natural,
                _ => Align::Start,
            },
            truncation,
            max_lines,
            line_height,
            right_to_left: self.context.right_to_left,
        }
    }

    fn path(&self) -> Option<PathLook> {
        let p = &self.props;
        let data = p.text(PropKey::PathData).filter(|d| !d.trim().is_empty())?;
        let shape = path::parse(data).unwrap_or_default();
        let width = whole(p.number(PropKey::BorderWidth).unwrap_or(0.0).max(0.0), self.scale, self.halves_up);
        let (line_from, line_to) = match p.get(PropKey::Stroke) {
            Some(Value::Record(r)) => {
                (number_of(r, &["start"]).unwrap_or(0.0), number_of(r, &["end", "value"]).unwrap_or(1.0))
            }
            Some(v) => (0.0, v.as_finite_double().unwrap_or(1.0)),
            None => (0.0, 1.0),
        };
        let (dash, gap, dash_start) = p.get(PropKey::Dash).map(dashes).unwrap_or_default();
        Some(PathLook {
            shape: Rc::new(shape),
            even_odd: p.text(PropKey::FillRule) == Some("evenOdd"),
            fill: self.color(PropKey::Background).or_else(|| self.color(PropKey::Foreground)).unwrap_or(0),
            line: if width > 0.0 {
                self.color(PropKey::BorderColor).unwrap_or_else(|| self.token("separator"))
            } else {
                0
            },
            line_width: width,
            line_end: match p.text(PropKey::LineCap) {
                Some("round") => LineEnd::Round,
                Some("square") => LineEnd::Square,
                _ => LineEnd::Flat,
            },
            line_join: match p.text(PropKey::LineJoin) {
                Some("round") => LineJoin::Round,
                Some("bevel") => LineJoin::Flat,
                _ => LineJoin::Sharp,
            },
            line_from: line_from.clamp(0.0, 1.0),
            line_to: line_to.clamp(0.0, 1.0),
            dash,
            gap,
            dash_start,
        })
    }

    fn control(&self, kind: NodeKind) -> Control {
        let p = &self.props;
        let value = p.get(PropKey::Binding).or_else(|| p.get(PropKey::Value));
        let number = value.and_then(Value::as_finite_double).unwrap_or(0.0);
        let control = match kind {
            NodeKind::Toggle => ControlKind::Switch,
            NodeKind::CheckBox => ControlKind::CheckBox,
            NodeKind::RadioButton => ControlKind::RadioButton,
            NodeKind::Slider => ControlKind::Slider,
            NodeKind::Spinner => ControlKind::Spinner,
            NodeKind::Segments => ControlKind::Segments,
            NodeKind::ComboBox => ControlKind::ComboBox,
            _ => ControlKind::Progress,
        };
        let value = if control.flips() { f64::from(value.is_some_and(Value::is_truthy)) } else { number };
        let titles = p
            .get(PropKey::Steps)
            .and_then(Value::as_list)
            .map(|l| {
                l.iter()
                    .map(|t| match t {
                        Value::String(s) => s.clone(),
                        Value::Record(r) => r.get("title").map(|t| Rc::from(t.text())).unwrap_or_else(|| "".into()),
                        v => v.text().into(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Control {
            kind: control,
            look: "".into(),
            value,
            mixed: control == ControlKind::CheckBox && p.get(PropKey::Markers).is_some_and(Value::is_truthy),
            min: p.number(PropKey::MinValue).unwrap_or(0.0),
            max: p.number(PropKey::MaxValue).unwrap_or(1.0),
            step: p.number(PropKey::Step).unwrap_or(0.0).max(0.0),
            ticks: p.number(PropKey::Ticks).unwrap_or(0.0).max(0.0),
            titles,
            tint: self.color(PropKey::Tint).or_else(|| self.color(PropKey::Foreground)).unwrap_or(0),
        }
    }

    fn field(&self, kind: NodeKind) -> Field {
        let p = &self.props;
        let text = match p.get(PropKey::Binding).or_else(|| p.get(PropKey::Text)) {
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.text().into(),
            None => empty(),
        };
        let (font, _) = self.font();
        Field {
            text,
            placeholder: p.string(PropKey::Placeholder),
            look: match kind {
                NodeKind::SearchField => "search",
                _ => "",
            }
            .into(),
            font,
            color: self.foreground().unwrap_or_else(|| self.token("text")),
            max_lines: p.number(PropKey::LineLimit).map_or(1, |n| n.clamp(0.0, u32::MAX as f64) as u32),
            max_length: p.number(PropKey::Limit).map_or(0, |n| n.clamp(0.0, u32::MAX as f64) as u32),
            secret: p.truthy(PropKey::Secure),
        }
    }

    fn look(&self, kind: NodeKind, root: bool) -> Option<Look> {
        if !is_visual(kind) {
            return root.then(|| Look {
                kind: Kind::Group,
                flags: 0,
                name: empty(),
                style: None,
                content: Content::None,
                swipe: None,
                app: None,
            });
        }
        let p = &self.props;
        let path = match kind {
            NodeKind::Rect if p.get(PropKey::PathData).is_some() => self.path(),
            _ => None,
        };
        let (look, content) = match kind {
            _ if path.is_some() => (Kind::Path, Content::Path(path.unwrap_or_else(|| unreachable!()))),
            NodeKind::Text => (Kind::Text, Content::Text(self.text())),
            NodeKind::Image => {
                let tint = self.foreground().unwrap_or(0);
                let name = match self.lit(PropKey::PressImage, PropKey::HoverImage) {
                    Some(Value::String(name)) if !name.is_empty() => name.clone(),
                    _ => p.string(PropKey::Image),
                };
                let fit = match p.text(PropKey::ContentMode).unwrap_or("") {
                    "center" => Fit::Center,
                    "fill" | "aspectFill" => Fit::Fill,
                    "stretch" | "resize" => Fit::Stretch,
                    m if m.starts_with("slice") || m.starts_with("nine") || m.starts_with("viewport") => Fit::Stretch,
                    _ => Fit::Inside,
                };
                (Kind::Image, Content::Image { name, fit, tint })
            }
            NodeKind::Toggle
            | NodeKind::CheckBox
            | NodeKind::RadioButton
            | NodeKind::Slider
            | NodeKind::Progress
            | NodeKind::Spinner
            | NodeKind::Segments
            | NodeKind::ComboBox => (Kind::Control, Content::Control(self.control(kind))),
            NodeKind::TextField | NodeKind::SearchField => (Kind::Field, Content::Field(self.field(kind))),
            NodeKind::Scroll | NodeKind::Hscroll => {
                let mut flags = SCROLL_BOUNCES_START | SCROLL_BOUNCES_END;
                if kind == NodeKind::Hscroll {
                    flags |= SCROLL_ACROSS;
                }
                if p.truthy(PropKey::Pager) {
                    flags |= SCROLL_PAGES;
                }
                if p.get(PropKey::ScrollIndicators).is_some_and(|v| !v.is_truthy()) {
                    flags |= SCROLL_HIDES_BAR;
                }
                flags &= !match p.get(PropKey::Elastic) {
                    Some(Value::String(s)) => match &**s {
                        "" | "none" | "false" | "off" => SCROLL_BOUNCES_START | SCROLL_BOUNCES_END,
                        "top" => SCROLL_BOUNCES_END,
                        "bottom" => SCROLL_BOUNCES_START,
                        _ => 0,
                    },
                    Some(v) if !v.is_truthy() => SCROLL_BOUNCES_START | SCROLL_BOUNCES_END,
                    _ => 0,
                };
                let bar = p.get(PropKey::ScrollerInsets).and_then(Value::as_record).map_or((0.0, 0.0), |r| {
                    let side = |name: &str| r.get(name).and_then(Value::as_finite_double).unwrap_or(0.0);
                    (side("top"), side("bottom"))
                });
                (Kind::Scroll, Content::Scroll(Scroll { flags, bar, look: empty() }))
            }
            NodeKind::Vstack
            | NodeKind::Hstack
            | NodeKind::Zstack
            | NodeKind::Grid
            | NodeKind::Wrap
            | NodeKind::Button
            | NodeKind::Fits
            | NodeKind::List
            | NodeKind::Hlist
            | NodeKind::Rect
            | NodeKind::Circle
            | NodeKind::Divider => (Kind::Group, Content::None),
            NodeKind::Media => {
                let tint = self.color(PropKey::Tint).or_else(|| self.foreground()).unwrap_or(0);
                (Kind::Content, Content::Content { name: p.string(PropKey::Image), tint })
            }
            other => {
                let tint = self.color(PropKey::Tint).or_else(|| self.foreground()).unwrap_or(0);
                (Kind::Content, Content::Content { name: other.name().into(), tint })
            }
        };
        let style = self.style(kind, look);
        let mut flags = 0;
        if self.context.disabled {
            flags |= IS_DISABLED;
        }
        if self.context.right_to_left {
            flags |= IS_RIGHT_TO_LEFT;
        }
        flags |= self.state & (IS_HOVERED | IS_PRESSED);
        Some(Look {
            kind: look,
            flags,
            name: p.string(PropKey::Id),
            style: (style != Style::default()).then(|| Box::new(style)),
            content,
            swipe: if look == Kind::Field { None } else { self.swipe().map(Box::new) },
            app: p.app(),
        })
    }
}

fn takes_focus(node: &Node, props: &Props, look: &Look, in_row: bool) -> bool {
    let acts = |key| matches!(node.prop(key), Some(PropValue::Action(_)));
    let tapped = acts(PropKey::OnTap) || acts(PropKey::OnLongPress);
    let is_the_row_s = in_row
        && (node.kind.flips() || matches!(props.text(PropKey::AccessibilityRole), Some("checkBox" | "radioButton")));
    if is_the_row_s {
        return false;
    }
    match &look.content {
        Content::Field(_) => true,
        Content::Control(c) if matches!(c.kind, ControlKind::Progress | ControlKind::Spinner) => tapped,
        Content::Control(_) => {
            tapped || acts(PropKey::OnChange) || matches!(node.prop(PropKey::Binding), Some(PropValue::Binding(_)))
        }
        Content::Text(t) => tapped || t.runs.iter().any(|r| r.flags & RUN_LINK != 0),
        Content::Content { .. } => tapped || props.truthy(PropKey::TakesFocus),
        _ => tapped || node.kind == NodeKind::Button,
    }
}

fn styling(key: PropKey, path: bool) -> u8 {
    match key {
        PropKey::OffsetX
        | PropKey::OffsetY
        | PropKey::Opacity
        | PropKey::Rotation
        | PropKey::Scale
        | PropKey::ScaleX
        | PropKey::ScaleY => 2,
        PropKey::Anchor
        | PropKey::Backdrop
        | PropKey::BorderBackground
        | PropKey::BorderSides
        | PropKey::Clip
        | PropKey::CornerRadius
        | PropKey::Corners
        | PropKey::Gradient
        | PropKey::HoverBorder
        | PropKey::HoverColor
        | PropKey::PressBorder
        | PropKey::PressColor
        | PropKey::PressOpacity
        | PropKey::PressScale
        | PropKey::Shadow
        | PropKey::ShadowStyle
        | PropKey::Transform => 1,
        PropKey::Background | PropKey::BorderColor | PropKey::BorderWidth | PropKey::Dash if !path => 1,
        _ => 0,
    }
}

fn placed(style: &mut Style, document: &Document, items: &Items, item: u32, turned: bool) {
    let (mut offset, mut scale, mut across, mut down) = ((0.0, 0.0), 1.0, 1.0, 1.0);
    let (mut rotation, mut opacity) = (0.0, 1.0);
    let own = items.values(item);
    let mut k = 0;
    for p in &document.nodes[items.node(item) as usize].props {
        let value = match &p.value {
            PropValue::Constant(c) => Some(c),
            PropValue::Expr(_) | PropValue::Binding(_) => {
                k += 1;
                own.get(k - 1)
            }
            _ => None,
        };
        let Some(n) = value.and_then(Value::as_finite_double) else { continue };
        match p.key {
            PropKey::OffsetX => offset.0 = n,
            PropKey::OffsetY => offset.1 = n,
            PropKey::Scale => scale = n,
            PropKey::ScaleX => across = n,
            PropKey::ScaleY => down = n,
            PropKey::Rotation => rotation = n,
            PropKey::Opacity => opacity = n,
            _ => {}
        }
    }
    style.offset = if turned { (0.0 - offset.0, offset.1) } else { offset };
    style.scale = (scale * across, scale * down);
    style.rotation = rotation;
    style.opacity = opacity.clamp(0.0, 1.0);
}

fn leaves(owner: Option<&Animated>, own: Option<&Animated>, parting: Parting) -> bool {
    if parting.still {
        return false;
    }
    match owner.and_then(Animated::exit) {
        Some("none") => false,
        Some(_) => true,
        None => own.is_some_and(|a| !a.transition.is_empty() && !a.transition.contains('|')) || parting.moves,
    }
}

fn mix(hash: u64, id: u64) -> u64 {
    (hash ^ id).wrapping_mul(0x0100_0000_01b3).rotate_left(5)
}

impl Drawing {
    pub fn new() -> Drawing {
        Drawing::default()
    }

    pub fn over(moves_rows: bool, has_split_rows: bool) -> Drawing {
        let row_stops = moves_rows.then(|| Box::new(RowStops { has_split_rows, ..RowStops::default() }));
        Drawing { row_stops, ..Drawing::default() }
    }

    pub fn rescale(&mut self, scale: f64) -> bool {
        let changed = self.scale != scale;
        self.scale = scale;
        changed
    }

    pub fn round_halves(&mut self, up: bool) {
        self.halves_up = up;
    }

    pub fn entries(&self) -> &[Entry] {
        &self.order
    }

    pub fn look(&self, entry: &Entry) -> &Look {
        self.slots[entry.item as usize].look.as_deref().unwrap_or_else(|| unreachable!())
    }

    pub fn shared_look(&self, entry: &Entry) -> &Rc<Look> {
        self.slots[entry.item as usize].look.as_ref().unwrap_or_else(|| unreachable!())
    }

    pub fn changes(&self) -> &[(u32, u32)] {
        &self.changes
    }

    pub fn removed(&self) -> &[u64] {
        &self.removed
    }

    pub fn described(&self) -> u64 {
        self.described
    }

    pub fn restructured(&self) -> bool {
        self.restructured
    }

    pub fn only_scrolled(&self) -> bool {
        self.structure && !self.rearranged
    }

    pub fn structure(&self) -> bool {
        self.structure
    }

    pub fn refreshed(&self) -> &[u32] {
        &self.refreshed
    }

    pub fn take_heard(&mut self) -> Vec<u32> {
        mem::take(&mut self.heard)
    }

    pub fn give_heard(&mut self, mut heard: Vec<u32>) {
        heard.clear();
        self.heard = heard;
    }

    pub fn look_of(&self, item: u32) -> Option<&Look> {
        self.slots.get(item as usize).and_then(|s| s.look.as_deref())
    }

    pub fn holds_focus(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.holds_focus)
    }

    pub fn is_row_stop(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.in_row & IS_STOP != 0)
    }

    pub(crate) fn takes_focus_itself(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.in_row & TAKES_OWN != 0)
    }

    pub fn is_quiet(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.context.0.quiet)
    }

    pub fn has_words(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.in_row & HAS_WORDS != 0)
    }

    pub(crate) fn take_row_stops(&mut self) -> Option<Box<RowStops>> {
        self.row_stops.take_if(|r| !r.changed.is_empty())
    }

    pub(crate) fn give_row_stops(&mut self, row_stops: Box<RowStops>) {
        self.row_stops = Some(row_stops);
    }

    pub fn set_row_stop(&mut self, position: u32, on: bool, is_heard: bool) {
        let item = self.order[position as usize].item;
        let slot = &mut self.slots[item as usize];
        if (slot.in_row & IS_STOP != 0) == on {
            return;
        }
        slot.in_row ^= IS_STOP;
        slot.holds_focus = on;
        let takes = if on && !slot.context.0.disabled { TAKES_FOCUS } else { 0 };
        if let Some(look) = &mut slot.look
            && look.flags & TAKES_FOCUS != takes
        {
            Rc::make_mut(look).flags ^= TAKES_FOCUS;
            self.flag(position, CHANGE_CONTENT);
        }
        if is_heard {
            self.heard.push(item);
        }
    }

    pub fn position(&self, item: u32, id: u64) -> Option<u32> {
        self.slots.get(item as usize).filter(|s| s.shown == id).map(|s| s.position)
    }

    pub fn has_leaving(&self) -> bool {
        !self.leaving.is_empty()
    }

    pub fn flag(&mut self, position: u32, what: u32) {
        match self.changes.binary_search_by_key(&position, |c| c.0) {
            Ok(at) => {
                if self.changes[at].1 & CHANGE_ADDED == 0 {
                    self.changes[at].1 |= what;
                }
            }
            Err(at) => self.changes.insert(at, (position, what)),
        }
    }

    pub fn flag_all(&mut self, positions: &[u32], what: u32) {
        let known = self.changes.len();
        for &position in positions {
            match self.changes[..known].binary_search_by_key(&position, |c| c.0) {
                Ok(at) if self.changes[at].1 & CHANGE_ADDED != 0 => {}
                Ok(at) => self.changes[at].1 |= what,
                Err(_) => self.changes.push((position, what)),
            }
        }
        if self.changes.len() - known > INSERTED {
            self.merge_changes();
            return;
        }
        let mut k = known;
        while k < self.changes.len() {
            match self.changes[..k].binary_search_by_key(&self.changes[k].0, |c| c.0) {
                Ok(_) => {
                    self.changes.swap_remove(k);
                }
                Err(at) => {
                    self.changes[at..=k].rotate_right(1);
                    k += 1;
                }
            }
        }
    }

    fn merge_changes(&mut self) {
        self.changes.sort_unstable();
        let mut kept = 0;
        for k in 0..self.changes.len() {
            let (at, what) = self.changes[k];
            if kept > 0 && self.changes[kept - 1].0 == at {
                let merged = self.changes[kept - 1].1 | what;
                self.changes[kept - 1].1 = if merged & CHANGE_ADDED != 0 { CHANGE_ADDED } else { merged };
            } else {
                self.changes[kept] = (at, what);
                kept += 1;
            }
        }
        self.changes.truncate(kept);
    }

    pub fn focus(&mut self, to: Option<(u32, u64)>) {
        let old = mem::replace(&mut self.focused, to);
        if old == to {
            return;
        }
        for (spot, on) in [(old, false), (to, true)] {
            let Some((item, id)) = spot else { continue };
            let Some(slot) = self.slots.get_mut(item as usize).filter(|s| s.id == id) else { continue };
            let Some(look) = &mut slot.look else { continue };
            if (look.flags & IS_FOCUSED != 0) == on {
                continue;
            }
            Rc::make_mut(look).flags ^= IS_FOCUSED;
            if let Some(position) = self.position(item, id) {
                self.flag(position, CHANGE_CONTENT);
            }
        }
    }

    pub fn raise(&mut self, document: &Document, items: &Items, theme: &Theme, row: Option<(u32, u64)>, now: f64) {
        let mut structure = false;
        if let Some(mut r) = self.raised.take() {
            let item = r.row;
            let is_here = items.has(item) && items.id(item) == r.id;
            let lands = r.until < f64::INFINITY;
            let stays = if lands { is_here && row.is_none() && now < r.until } else { row == Some((item, r.id)) };
            let drops = is_here && row.is_none() && !lands && !theme.less_motion;
            if drops {
                r.until = now + SLIDE;
            }
            let recolored = stays && is_here && self.surround(items, theme, &mut r);
            if stays || drops {
                self.raised = Some(r);
            }
            if is_here && (!stays || recolored) {
                self.refresh(document, items, theme, item, true, &mut structure);
            }
            if stays {
                self.structure |= structure;
                self.rearranged |= structure;
                return;
            }
        }
        if let Some((item, id)) = row {
            let mut raised = Box::new(Raised { row: item, id, until: f64::INFINITY, ..Raised::default() });
            self.surround(items, theme, &mut raised);
            self.raised = Some(raised);
            self.refresh(document, items, theme, item, true, &mut structure);
        }
        self.structure |= structure;
        self.rearranged |= structure;
    }

    fn surround(&self, items: &Items, theme: &Theme, r: &mut Raised) -> bool {
        r.plates.clear();
        let mut corners = None;
        let mut at = items.parent(r.row);
        while at != NO_ITEM && (!r.plates.iter().any(|&p| is_opaque(p)) || corners.is_none()) {
            let style = self.slots.get(at as usize).and_then(|s| s.look.as_deref()).and_then(|l| l.style.as_deref());
            if let Some(style) = style {
                let shade = style.gradient.as_deref().map_or(0, Gradient::average);
                r.plates.extend([shade, style.background].into_iter().filter(|&color| color != 0));
                if corners.is_none() && style.clips {
                    corners = Some(style.corners);
                }
            }
            at = items.parent(at);
        }
        r.plates.extend(theme.colors.get("background"));
        let nearest = r.plates.iter().position(|&p| is_opaque(p));
        let behind = nearest.map(|k| r.plates[..k].iter().rev().fold(r.plates[k], |under, &p| over(p, under)));
        let plate = r.plates.iter().rev().copied().max_by_key(|p| p >> 24).unwrap_or(0);
        let around = (plate, behind, corners.unwrap_or_default());
        let changed = around != (r.plate, r.behind, r.corners);
        (r.plate, r.behind, r.corners) = around;
        changed
    }

    fn raise_look(&self, items: &Items, i: u32, kind: NodeKind, look: &mut Look) {
        let Some(r) = self.raised.as_deref() else { return };
        if items.id(r.row) != r.id || !items.is_inside(i, r.row) {
            return;
        }
        let lands = r.until < f64::INFINITY;
        let mut at = items.parent(i);
        while at != r.row && self.slots.get(at as usize).is_none_or(|s| s.look.is_none()) {
            at = items.parent(at);
        }
        let is_top = at == r.row;
        if is_top && lands {
            look.flags |= IS_LANDING;
        }
        if kind == NodeKind::Divider {
            if !lands {
                look.style.get_or_insert_with(Box::default).opacity = 0.0;
            }
            return;
        }
        if !is_top || lands && r.behind.is_none() {
            return;
        }
        let style = look.style.get_or_insert_with(Box::default);
        if let Some(behind) = r.behind.filter(|_| style.material.is_empty()) {
            style.background = over(style.background, behind);
            style.at_once = true;
            if let Some(border) = style.border.as_deref_mut().filter(|b| b.background_inside) {
                border.color = over(border.color, behind);
                border.gradient = border.gradient.as_ref().map(|g| g.recolored(|c| over(c, behind)));
                border.at_once = true;
            }
        } else if style.background == 0 && style.gradient.is_none() && style.material.is_empty() {
            style.background = r.plate;
        }
        if lands {
            return;
        }
        style.shadow = Some(Box::new(LIFT_SHADOW));
        if style.corners == [0.0; 4] && !style.round {
            style.corners = r.corners;
        }
    }

    pub fn reveal(&mut self, item: u32, id: u64) {
        let slots = &self.slots;
        self.revealed.retain(|&(i, d)| slots.get(i as usize).is_some_and(|s| s.id == d && s.live));
        if self.revealed.contains(&(item, id)) {
            return;
        }
        let Some(slot) = self.slots.get_mut(item as usize).filter(|s| s.id == id) else { return };
        self.revealed.push((item, id));
        let Some(look) = &mut slot.look else { return };
        let Content::Text(text) = &mut Rc::make_mut(look).content else { return };
        for run in &mut text.runs {
            run.flags &= !RUN_SPOILER;
        }
        slot.version += 1;
        if let Some(position) = self.position(item, id) {
            self.flag(position, CHANGE_CONTENT);
        }
    }

    pub fn right_to_left(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.context.0.right_to_left)
    }

    pub fn mirrored(&self, item: u32) -> bool {
        self.look_of(item).and_then(|l| l.style.as_deref()).is_some_and(|s| s.mirrored)
    }

    pub fn version(&self, item: u32) -> u64 {
        self.slots.get(item as usize).map_or(0, |s| s.version)
    }

    fn state_of(&self, item: u32, id: u64) -> u32 {
        let mut state = 0;
        if self.lit.contains(&(item, id)) {
            state |= IS_HOVERED;
        }
        if self.pressed == Some((item, id)) {
            state |= IS_PRESSED;
        }
        if self.revealed.contains(&(item, id)) {
            state |= IS_REVEALED;
        }
        state
    }

    pub fn restyle(
        &mut self,
        document: &Document,
        items: &Items,
        theme: &Theme,
        lit: impl Iterator<Item = (u32, u64)>,
        pressed: Option<(u32, u64)>,
        changed: &[(u32, u64)],
    ) {
        self.clear_buried();
        self.lit.clear();
        self.lit.extend(lit);
        self.pressed = pressed;
        let mut structure = false;
        for &(item, id) in changed {
            let gone = self.slots.get(item as usize).is_some_and(|s| s.id == id && !s.live);
            if !gone && items.has(item) && items.id(item) == id && !items.is_row(item) {
                self.refresh(document, items, theme, item, false, &mut structure);
            }
        }
        self.structure |= structure;
        self.rearranged |= structure;
    }

    pub fn update(&mut self, document: &Document, items: &Items, theme: &Theme, everything: bool) {
        self.prepare(document, items, theme, everything);
        self.finish(items, None);
    }

    pub fn prepare(&mut self, document: &Document, items: &Items, theme: &Theme, everything: bool) {
        self.clear_buried();
        self.changes.clear();
        self.removed.clear();
        self.parted.clear();
        self.returned.clear();
        self.matched.clear();
        self.ghosts.clear();
        self.restructured = false;
        self.structure = false;
        self.rearranged = false;
        self.again(document, items, theme, everything);
    }

    pub fn again(&mut self, document: &Document, items: &Items, theme: &Theme, everything: bool) {
        self.refreshed.clear();
        self.stamp += 1;
        let root = items.root();
        let mut structure = everything || self.order.is_empty();
        self.rearranged |= items.rearranged();
        self.structure |= !items.removed().is_empty();
        if let Some(stops) = &mut self.row_stops {
            for (item, _) in items.changes().filter(|c| c.1 & CHILDREN != 0) {
                stops.note(item);
            }
        }
        if root != NO_ITEM {
            if everything || self.order.is_empty() {
                self.refresh(document, items, theme, root, true, &mut structure);
            } else {
                let mut depths = mem::take(&mut self.depths);
                depths.clear();
                for (item, flags) in items.changes() {
                    let mut depth = 0;
                    let mut at = items.parent(item);
                    while at != NO_ITEM {
                        depth += 1;
                        at = items.parent(at);
                    }
                    depths.push((depth, item, flags));
                }
                depths.sort_unstable();
                for &(_, item, flags) in &depths {
                    self.structure |= flags & (ADDED | CHILDREN) != 0;
                    let slot = self.slots.get(item as usize);
                    if slot.is_none_or(|s| s.stamp != self.stamp || s.id != items.id(item))
                        && !(flags == PROPS && self.restyle_in_place(document, items, theme, item))
                    {
                        self.refresh(document, items, theme, item, false, &mut structure);
                    }
                }
                self.depths = depths;
            }
        }
        self.structure |= structure;
        self.rearranged |= structure;
    }

    pub fn finish(&mut self, items: &Items, layout: Option<&Layout>) {
        self.finish_parting(items, layout, Parting::default());
    }

    pub fn finish_parting(&mut self, items: &Items, layout: Option<&Layout>, parting: Parting) {
        let expired = mem::take(&mut self.expired);
        if self.structure || expired || layout.is_some_and(Layout::choices_changed) {
            self.rebuild(items, layout, parting);
        }
        let mut touched = mem::take(&mut self.touched);
        for i in touched.drain(..) {
            let slot = &mut self.slots[i as usize];
            if slot.pending != 0 && slot.shown == slot.id {
                let what = if slot.pending & CHANGE_ADDED != 0 { CHANGE_ADDED } else { slot.pending };
                self.changes.push((slot.position, what));
            }
            slot.pending = 0;
        }
        self.touched = touched;
        if let Some(layout) = layout {
            let lists = [
                (layout.framed(), CHANGE_FRAME),
                (layout.extended(), CHANGE_CONTENT),
                (layout.stuck(), CHANGE_STYLE),
                (layout.relifted(), CHANGE_LIFT),
            ];
            for (list, what) in lists {
                for &item in list {
                    if let Some(slot) = self.slots.get(item as usize)
                        && slot.look.is_some()
                        && slot.shown == slot.id
                    {
                        self.changes.push((slot.position, what));
                    }
                }
            }
            for &parent in layout.shifted() {
                let Some(at) = self.slots.get(parent as usize).and_then(|s| self.position(parent, s.id)) else {
                    continue;
                };
                let mut next = at + 1;
                while next < self.order[at as usize].end {
                    let child = &self.order[next as usize];
                    if !layout.is_framed(child.item) {
                        self.changes.push((next, CHANGE_FRAME));
                    }
                    next = child.end;
                }
            }
        }
        self.merge_changes();
    }

    fn refresh(
        &mut self,
        document: &Document,
        items: &Items,
        theme: &Theme,
        item: u32,
        all: bool,
        structure: &mut bool,
    ) {
        let mut walk = mem::take(&mut self.walk);
        walk.clear();
        walk.push(item);
        while let Some(i) = walk.pop() {
            if self.slots.len() <= i as usize {
                self.slots.resize_with(i as usize + 1, Slot::default);
            }
            let parent = items.parent(i);
            let inherited = if parent == NO_ITEM {
                Shared::root(theme.right_to_left)
            } else {
                self.slots[parent as usize].context.clone()
            };
            let fresh = !self.slots[i as usize].live || self.slots[i as usize].id != items.id(i);
            let (context, look, (hidden, holds_focus, in_row), animated) = if items.is_row(i) {
                (inherited, None, (false, false, 0), None)
            } else {
                self.described += 1;
                let props = Props::of(document, items, i);
                let animated = Animated::of(&props);
                let mut font = FontSpec::default();
                let mut inherits = true;
                debug_assert!(FONT_KEYS.is_sorted_by_key(|&k| k as usize));
                for key in FONT_KEYS {
                    if let Some(v) = props.raw(key) {
                        font.take(key, v);
                        inherits = false;
                    }
                }
                let node = &document.nodes[items.node(i) as usize];
                let kind = node.kind;
                let state = self.state_of(i, items.id(i));
                let tap = kind == NodeKind::Button || node.prop(PropKey::OnTap).is_some();
                let quiet = props.text(PropKey::AccessibilityRole) == Some("none");
                let turned = inherited.0.right_to_left;
                let right_to_left = props.raw(PropKey::LayoutDirection).and_then(direction_of).unwrap_or(turned);
                inherits &= !tap
                    && !quiet
                    && props.get(PropKey::Foreground).is_none()
                    && !props.truthy(PropKey::Disabled)
                    && right_to_left == inherited.0.right_to_left;
                let in_tapped = inherited.0.tapped;
                let context = if inherits {
                    inherited
                } else {
                    let made = Context {
                        font: font.merged(&inherited.0.font),
                        foreground: props.get(PropKey::Foreground).cloned().or_else(|| inherited.0.foreground.clone()),
                        disabled: inherited.0.disabled || props.truthy(PropKey::Disabled),
                        quiet: quiet || inherited.0.quiet,
                        tapped: tap || in_tapped,
                        state: if tap { state } else { inherited.0.state },
                        right_to_left,
                    };
                    let kept = &self.slots[i as usize].context;
                    if made == *inherited.0 {
                        inherited
                    } else if made == *kept.0 {
                        kept.clone()
                    } else if !tap {
                        Shared(Rc::new(made))
                    } else {
                        match &self.tapped_context {
                            Some(last) if made == *last.0 => last.clone(),
                            _ => self.tapped_context.insert(Shared(Rc::new(made))).clone(),
                        }
                    }
                };
                let hidden = props.truthy(PropKey::Hidden);
                let mut holds_focus = false;
                let mut in_row = 0;
                if self.row_stops.is_some() {
                    in_row |= if context.0.quiet { IS_QUIET } else { 0 };
                    in_row |= if FIXED.iter().any(|&key| props.truthy(key)) { FIXES_ROW } else { 0 };
                }
                let mut look = Describer {
                    props: &props,
                    theme,
                    scale: self.scale,
                    halves_up: self.halves_up,
                    context: &context.0,
                    state,
                    turned,
                }
                .look(kind, parent == NO_ITEM);
                if let Some(look) = &mut look {
                    self.raise_look(items, i, kind, look);
                    let takes = takes_focus(node, &props, look, in_tapped);
                    let was_stop = !fresh && self.slots[i as usize].in_row & IS_STOP != 0;
                    in_row |= if was_stop && !takes { IS_STOP } else { 0 };
                    holds_focus = !context.0.quiet && (takes || in_row & IS_STOP != 0);
                    if holds_focus && !context.0.disabled {
                        look.flags |= TAKES_FOCUS;
                    }
                    if self.focused == Some((i, items.id(i))) {
                        look.flags |= IS_FOCUSED;
                    }
                    if self.row_stops.is_some() {
                        let is_text = matches!(look.content, Content::Text(_));
                        let label = props.get(PropKey::AccessibilityLabel);
                        let has_words = is_text || label.is_some_and(|l| l.as_str() != Some(""));
                        in_row |= if has_words { HAS_WORDS } else { 0 };
                        in_row |= if takes && look.flags & TAKES_FOCUS != 0 { TAKES_OWN } else { 0 };
                    }
                }
                (context, look, (hidden, holds_focus, in_row), animated)
            };
            let stamp = self.stamp;
            let slot = &mut self.slots[i as usize];
            let context_changed = fresh || (!Rc::ptr_eq(&slot.context.0, &context.0) && *slot.context.0 != *context.0);
            if fresh {
                *structure |= !items.passed(i);
                slot.id = items.id(i);
                slot.live = true;
                slot.held = false;
                slot.pending = CHANGE_ADDED;
                slot.version += 1;
                debug_assert!(slot.look.is_none());
                slot.look = look.map(|mut l| {
                    if let Content::Text(t) = &mut l.content {
                        t.layout = next_layout();
                    }
                    Rc::new(l)
                });
            } else {
                if slot.hidden != hidden {
                    *structure = true;
                }
                match (&mut slot.look, look) {
                    (Some(old), Some(mut new)) => {
                        let mut parted = None;
                        if let (Content::Text(o), Content::Text(n)) = (&old.content, &mut new.content) {
                            n.layout = if o.same_layout(n) {
                                o.layout
                            } else {
                                parted = Some(o.layout);
                                next_layout()
                            };
                        }
                        let same_content = old.content == new.content;
                        if let (Content::Text(o), Content::Text(n)) = (&old.content, &new.content)
                            && !same_content
                            && old.kind == new.kind
                            && animated.as_deref().is_some_and(|a| !a.content.is_empty())
                            && !o.runs.iter().map(|r| &r.text).eq(n.runs.iter().map(|r| &r.text))
                        {
                            self.swaps.push((i, old.clone()));
                        } else if let Some(layout) = parted {
                            self.forgotten.push(layout);
                        }
                        if old.kind != new.kind || !same_content {
                            slot.version += 1;
                        }
                        if old.kind != new.kind {
                            slot.replaced = true;
                            *structure = true;
                        } else {
                            if old.style != new.style {
                                slot.pending |= CHANGE_STYLE;
                            }
                            if !same_content
                                || old.flags != new.flags
                                || old.name != new.name
                                || old.swipe != new.swipe
                                || old.app != new.app
                            {
                                slot.pending |= CHANGE_CONTENT;
                            }
                        }
                        *old = Rc::new(new);
                    }
                    (old, new) => {
                        *structure |= old.is_some() != new.is_some();
                        slot.version += 1;
                        if let Some(layout) = layout_of(old) {
                            self.forgotten.push(layout);
                        }
                        *old = new.map(Rc::new);
                    }
                }
            }
            slot.hidden = hidden;
            slot.holds_focus = holds_focus;
            if mem::replace(&mut slot.in_row, in_row) != in_row
                && !fresh
                && let Some(stops) = &mut self.row_stops
            {
                stops.note(i);
            }
            let frames = |a: &Option<Box<Animated>>| a.as_deref().and_then(|a| a.keyframes.clone());
            if !fresh && frames(&slot.animated) != frames(&animated) {
                slot.pending |= CHANGE_ANIMATIONS;
            }
            self.moving = self.moving + usize::from(animated.is_some()) - usize::from(slot.animated.is_some());
            slot.animated = animated;
            slot.context = context;
            slot.stamp = stamp;
            self.touched.push(i);
            self.refreshed.push(i);
            if theme.screen_reader {
                self.heard.push(i);
            }
            if all || context_changed {
                walk.extend(items.children(i).iter().rev());
            }
        }
        self.walk = walk;
    }

    fn restyle_in_place(&mut self, document: &Document, items: &Items, theme: &Theme, item: u32) -> bool {
        let touched = items.touched(item);
        let i = item as usize;
        if touched == 0 || touched >> 63 != 0 || items.is_row(item) {
            return false;
        }
        if self.raised.as_deref().is_some_and(|r| items.is_inside(item, r.row)) {
            return false;
        }
        let Some(slot) = self.slots.get(i) else { return false };
        let Some(look) = slot.look.as_ref().filter(|_| slot.live && slot.id == items.id(item)) else { return false };
        let node = &document.nodes[items.node(item) as usize];
        if !is_visual(node.kind) {
            return false;
        }
        let path = look.kind == Kind::Path;
        let plain = look.kind == Kind::Text && node.prop(PropKey::Spans).is_none();
        let mut only_placed = true;
        let mut styled = false;
        let mut text = None;
        let mut k = 0;
        for p in &node.props {
            if !matches!(p.value, PropValue::Expr(_) | PropValue::Binding(_)) {
                continue;
            }
            if touched & 1 << k.min(63) != 0 {
                match styling(p.key, path) {
                    _ if plain && p.key == PropKey::Text => text = Some(k),
                    0 => return false,
                    1 => {
                        only_placed = false;
                        styled = true;
                    }
                    _ => styled = true,
                }
            }
            k += 1;
        }
        let state = self.state_of(item, items.id(item));
        self.described += 1;
        let turned = self.right_to_left(items.parent(item));
        let slot = &mut self.slots[i];
        let Some(shared) = slot.look.as_mut() else { return false };
        if let Some(k) = text {
            let new = match items.values(item).get(k) {
                Some(Value::String(s)) => s.clone(),
                Some(v) if !v.is_null() => v.text().into(),
                _ => empty(),
            };
            let differs = matches!(&shared.content, Content::Text(t) if t.runs.first().is_some_and(|r| r.text != new));
            if differs {
                let swapped = slot.animated.as_deref().is_some_and(|a| !a.content.is_empty());
                if swapped {
                    self.swaps.push((item, shared.clone()));
                }
                if let Content::Text(t) = &mut Rc::make_mut(shared).content
                    && let Some(run) = t.runs.first_mut()
                {
                    run.text = new;
                    if !swapped {
                        self.forgotten.push(t.layout);
                    }
                    t.layout = next_layout();
                }
                slot.version += 1;
                slot.pending |= CHANGE_CONTENT;
            }
            if !styled {
                slot.stamp = self.stamp;
                self.touched.push(item);
                self.refreshed.push(item);
                return true;
            }
        }
        let look = Rc::make_mut(shared);
        if only_placed && let Some(style) = look.style.as_deref_mut() {
            let before = (style.offset, style.scale, style.rotation, style.opacity);
            placed(style, document, items, item, turned);
            if before != (style.offset, style.scale, style.rotation, style.opacity) {
                slot.pending |= CHANGE_STYLE;
                if *style == Style::default() {
                    look.style = None;
                }
            }
            slot.stamp = self.stamp;
            self.touched.push(item);
            self.refreshed.push(item);
            return true;
        }
        let style = if only_placed {
            let mut style = Style::default();
            placed(&mut style, document, items, item, turned);
            style
        } else {
            let props = Props::of(document, items, item);
            Describer {
                props: &props,
                theme,
                scale: self.scale,
                halves_up: self.halves_up,
                context: &slot.context.0,
                state,
                turned,
            }
            .style(node.kind, look.kind)
        };
        let old = look.style.as_deref();
        if old.map_or(style != Style::default(), |o| *o != style) {
            slot.pending |= CHANGE_STYLE;
            match &mut look.style {
                Some(b) if style != Style::default() => **b = style,
                _ => look.style = (style != Style::default()).then(|| Box::new(style)),
            }
        }
        slot.stamp = self.stamp;
        self.touched.push(item);
        self.refreshed.push(item);
        true
    }

    fn rebuild(&mut self, items: &Items, layout: Option<&Layout>, parting: Parting) {
        self.restructured = true;
        let old = mem::replace(&mut self.order, mem::take(&mut self.before));
        self.order.clear();
        let stamp = self.stamp;
        let root = items.root();
        let mut walk = mem::take(&mut self.climb);
        walk.clear();
        if root != NO_ITEM {
            walk.push((root, NO_ITEM, false));
        }
        while let Some((item, parent, closing)) = walk.pop() {
            if closing {
                let end = self.order.len() as u32;
                self.order[parent as usize].end = end;
                continue;
            }
            let slot = &mut self.slots[item as usize];
            if slot.hidden || layout.is_some_and(|l| !l.shown(item)) {
                continue;
            }
            let mut inner = parent;
            if slot.look.is_some() {
                let position = self.order.len() as u32;
                slot.position = position;
                slot.seen = stamp;
                self.order.push(Entry { item, id: slot.id, parent, end: position + 1 });
                walk.push((item, position, true));
                inner = position;
            }
            walk.extend(items.children(item).iter().rev().map(|&c| (c, inner, false)));
        }
        self.climb = walk;
        self.take_back(stamp);
        self.fresh.clear();
        let quiet = parting.still || self.moving == 0 && !parting.moves;
        if !quiet {
            for e in &self.order {
                let slot = &self.slots[e.item as usize];
                if slot.shown != e.id
                    && let Some(a) = slot.animated.as_deref()
                    && !a.matched.is_empty()
                    && (parting.moves || a.curve.is_some())
                {
                    self.fresh.push(a.matched.clone());
                }
            }
        }
        let mut gone = mem::take(&mut self.gone);
        gone.clear();
        for (k, e) in old.iter().enumerate() {
            let slot = &self.slots[e.item as usize];
            let inside_gone = e.parent != NO_ITEM && gone[e.parent as usize];
            if slot.leaving && slot.id == e.id {
                gone.push(true);
                continue;
            }
            let missing = slot.id != e.id || slot.seen != stamp || slot.replaced || inside_gone;
            if missing {
                let reported = slot.id == e.id && slot.shown != e.id;
                let matched = slot.id == e.id && self.is_matched(e.item);
                if matched && !reported {
                    let name = self.slots[e.item as usize].animated.as_deref().map(|a| a.matched.clone());
                    self.matched.extend(name.map(|n| (n, k as u32)));
                }
                if !inside_gone && !reported {
                    let slot = &self.slots[e.item as usize];
                    let leaves = !quiet
                        && slot.id == e.id
                        && !items.passed(e.item)
                        && !slot.replaced
                        && !matched
                        && slot.look.is_some()
                        && leaves(self.exit_owner(items, e.item), slot.animated.as_deref(), parting);
                    if leaves {
                        let anchor = self.anchor(&old, k as u32, stamp);
                        self.leave(&old, k as u32, anchor, stamp);
                    } else {
                        self.removed.push(e.id);
                        if !self.leaving.is_empty() {
                            let anchor = self.anchor(&old, k as u32, stamp);
                            let parent = if e.parent == NO_ITEM { 0 } else { old[e.parent as usize].id };
                            for block in &mut self.leaving {
                                if block.parent.1 == parent && block.after.1 == e.id {
                                    block.after = anchor;
                                }
                            }
                        }
                    }
                }
                let slot = &mut self.slots[e.item as usize];
                if slot.id == e.id && !slot.leaving {
                    slot.shown = NOT_SHOWN;
                }
            }
            gone.push(missing);
        }
        self.gone = gone;
        if self.row_stops.is_some() {
            self.note_neighbours(&old);
        }
        self.before = old;
        if !self.leaving.is_empty() {
            self.splice(stamp);
        }
        let mut kids = mem::take(&mut self.hashes);
        kids.clear();
        kids.resize(self.order.len(), 0);
        for e in &self.order {
            if e.parent != NO_ITEM {
                kids[e.parent as usize] = mix(kids[e.parent as usize], e.id);
            }
        }
        for (e, &hash) in self.order.iter().zip(&kids) {
            let slot = &mut self.slots[e.item as usize];
            slot.replaced = false;
            if slot.shown != e.id {
                slot.shown = e.id;
                slot.pending = CHANGE_ADDED;
                slot.kids = hash;
                self.touched.push(e.item);
                if let Some(stops) = &mut self.row_stops {
                    let is_noted =
                        |p: &&Entry| self.slots[p.item as usize].pending & (CHANGE_ADDED | CHANGE_CHILDREN) != 0;
                    let around = self.order.get(e.parent as usize).filter(is_noted).map_or(NO_ITEM, |p| p.item);
                    stops.changed.push(Changed { item: e.item, around });
                }
            } else if slot.kids != hash {
                slot.pending |= CHANGE_CHILDREN;
                slot.kids = hash;
                self.touched.push(e.item);
                if let Some(stops) = &mut self.row_stops {
                    stops.note(e.item);
                }
            }
        }
        self.hashes = kids;
    }

    fn note_neighbours(&mut self, old: &[Entry]) {
        let Some(stops) = self.row_stops.as_mut().filter(|s| s.has_split_rows) else { return };
        let RowStops { changed, before, .. } = &mut **stops;
        before.clear();
        before.resize(old.len() + 1, (NO_ITEM, false));
        for (e, &is_gone) in old.iter().zip(&self.gone) {
            if e.parent != NO_ITEM && self.gone[e.parent as usize] {
                continue;
            }
            let around = old.get(e.parent as usize).map_or(NO_ITEM, |p| p.item);
            let (last, is_cut) = &mut before[e.parent.wrapping_add(1) as usize];
            let position = |item: u32| self.slots[item as usize].position;
            if is_gone {
                if !mem::replace(is_cut, true) && *last != NO_ITEM {
                    changed.push(Changed { item: *last, around });
                }
                continue;
            }
            if mem::take(is_cut) || *last != NO_ITEM && position(*last) > position(e.item) {
                changed.push(Changed { item: e.item, around });
            }
            *last = e.item;
        }
    }

    fn take_back(&mut self, stamp: u64) {
        let mut k = 0;
        while k < self.leaving.len() {
            let is_back = |s: &Slot, id| s.id == id && s.leaving && s.seen == stamp;
            if !self.leaving[k].entries.iter().any(|e| is_back(&self.slots[e.0 as usize], e.1)) {
                k += 1;
                continue;
            }
            let block = self.leaving.remove(k);
            let mut back = Vec::with_capacity(block.entries.len());
            for &(item, id, parent, _) in &block.entries {
                let slot = &mut self.slots[item as usize];
                let returns = is_back(slot, id);
                let around = parent == NO_ITEM || back[parent as usize];
                back.push(returns);
                if slot.id == id {
                    slot.leaving = false;
                }
                if returns && around {
                    slot.pending |= CHANGE_CONTENT | CHANGE_STYLE;
                    self.touched.push(item);
                    self.returned.push(item);
                    if let Some(stops) = &mut self.row_stops {
                        stops.note(item);
                    }
                    continue;
                }
                if around {
                    self.removed.push(id);
                }
                if slot.id == id {
                    slot.shown = NOT_SHOWN;
                }
                if !returns && (slot.id != id || slot.held) {
                    self.forget(item);
                    self.released.push(item);
                }
            }
        }
    }

    pub fn exit_owner(&self, items: &Items, item: u32) -> Option<&Animated> {
        let mut at = item;
        loop {
            let slot = self.slots.get(at as usize)?;
            if let Some(a) = slot.animated.as_deref()
                && a.exit().is_some()
            {
                return Some(a);
            }
            at = items.parent(at);
            if at == NO_ITEM || self.slots.get(at as usize).is_none_or(|s| s.look.is_some()) {
                return self.slots[item as usize].animated.as_deref();
            }
        }
    }

    fn kept(&self, e: &Entry, stamp: u64) -> bool {
        let slot = &self.slots[e.item as usize];
        slot.id == e.id && (slot.leaving || slot.seen == stamp && !slot.replaced)
    }

    fn anchor(&self, old: &[Entry], k: u32, stamp: u64) -> (u32, u64) {
        let parent = old[k as usize].parent;
        let mut at = k;
        loop {
            if at == 0 || at - 1 == parent {
                return (NO_ITEM, 0);
            }
            let mut j = at - 1;
            while old[j as usize].parent != parent {
                j = old[j as usize].parent;
            }
            let e = &old[j as usize];
            if self.kept(e, stamp) {
                return (e.item, e.id);
            }
            at = j;
        }
    }

    fn is_matched(&self, item: u32) -> bool {
        self.slots[item as usize]
            .animated
            .as_deref()
            .is_some_and(|a| !a.matched.is_empty() && self.fresh.contains(&a.matched))
    }

    fn leave(&mut self, old: &[Entry], k: u32, after: (u32, u64), stamp: u64) {
        let top = old[k as usize];
        let parent = if top.parent == NO_ITEM {
            (NO_ITEM, 0)
        } else {
            (old[top.parent as usize].item, old[top.parent as usize].id)
        };
        let mut entries: Vec<(u32, u64, u32, u32)> = Vec::new();
        let mut map = vec![NO_ITEM; (top.end - k) as usize];
        let mut j = k;
        while j < top.end {
            let e = old[j as usize];
            let rel = if j == k { NO_ITEM } else { map[(e.parent - k) as usize] };
            let slot = &self.slots[e.item as usize];
            let there = slot.id == e.id && slot.shown == e.id && (slot.leaving || slot.seen != stamp);
            let lost = j != k && (rel == NO_ITEM || !there);
            let hidden = !lost && j != k && self.is_matched(e.item);
            if lost || hidden {
                if hidden {
                    self.removed.push(e.id);
                }
                j = e.end;
                continue;
            }
            map[(j - k) as usize] = entries.len() as u32;
            entries.push((e.item, e.id, rel, 0));
            j += 1;
        }
        for n in (0..entries.len()).rev() {
            let end = entries[n].3.max(n as u32 + 1);
            entries[n].3 = end;
            let rel = entries[n].2;
            if rel != NO_ITEM {
                entries[rel as usize].3 = entries[rel as usize].3.max(end);
            }
        }
        let ids: Vec<u64> = entries.iter().map(|e| e.1).collect();
        self.leaving.retain(|b| !ids.contains(&b.entries[0].1));
        for &(item, ..) in &entries {
            self.slots[item as usize].leaving = true;
        }
        if let Some(stops) = &mut self.row_stops {
            stops.note(parent.0);
        }
        let slot = &mut self.slots[top.item as usize];
        slot.pending |= CHANGE_CONTENT | CHANGE_STYLE;
        self.touched.push(top.item);
        self.parted.push(top.item);
        self.leaving.push(Leaving { parent, after, entries, until: f64::INFINITY });
    }

    fn live(&self, (item, id): (u32, u64), stamp: u64) -> bool {
        item == NO_ITEM
            || self.slots.get(item as usize).is_some_and(|s| s.id == id && s.seen == stamp && !s.leaving && !s.replaced)
    }

    fn splice(&mut self, stamp: u64) {
        let mut dropped = Vec::new();
        for (b, block) in self.leaving.iter().enumerate() {
            if !self.live(block.parent, stamp) {
                dropped.push(b);
            }
        }
        for &b in dropped.iter().rev() {
            let block = self.leaving.remove(b);
            for &(item, id, ..) in &block.entries {
                self.part_with(item, id);
            }
        }
        if self.leaving.is_empty() {
            return;
        }
        let mut index: Vec<(u64, u64, u32)> =
            self.leaving.iter().enumerate().map(|(b, l)| (l.parent.1, l.after.1, b as u32)).collect();
        index.sort_unstable();
        let mut placed = vec![false; self.leaving.len()];
        let base = mem::take(&mut self.order);
        let mut out: Vec<Entry> =
            Vec::with_capacity(base.len() + self.leaving.iter().map(|l| l.entries.len()).sum::<usize>());
        struct Open {
            end: u32,
            out: u32,
            id: u64,
            last: u64,
        }
        let mut stack = vec![Open { end: u32::MAX, out: NO_ITEM, id: 0, last: 0 }];
        let emit = |open: &mut Open, out: &mut Vec<Entry>, placed: &mut Vec<bool>, slots: &mut Vec<Slot>| {
            let mut back: Vec<u64> = Vec::new();
            loop {
                let from = index.partition_point(|x| (x.0, x.1) < (open.id, open.last));
                let Some(&(_, _, b)) = index[from..]
                    .iter()
                    .take_while(|x| (x.0, x.1) == (open.id, open.last))
                    .find(|x| !placed[x.2 as usize])
                else {
                    match back.pop() {
                        Some(last) => {
                            open.last = last;
                            continue;
                        }
                        None => return,
                    }
                };
                back.push(open.last);
                placed[b as usize] = true;
                let block = &self.leaving[b as usize];
                let start = out.len() as u32;
                for &(item, id, rel, end) in &block.entries {
                    let parent = if rel == NO_ITEM { open.out } else { start + rel };
                    let slot = &mut slots[item as usize];
                    slot.position = out.len() as u32;
                    out.push(Entry { item, id, parent, end: start + end });
                }
                open.last = block.entries[0].1;
            }
        };
        let mut slots = mem::take(&mut self.slots);
        for e in &base {
            while stack.len() > 1 && stack.last().is_some_and(|o| o.end <= slots[e.item as usize].position) {
                let mut open = stack.pop().unwrap_or_else(|| unreachable!());
                emit(&mut open, &mut out, &mut placed, &mut slots);
                let end = out.len() as u32;
                out[open.out as usize].end = end;
                stack.last_mut().unwrap_or_else(|| unreachable!()).last = open.id;
            }
            let parent = stack.last_mut().unwrap_or_else(|| unreachable!());
            emit(parent, &mut out, &mut placed, &mut slots);
            let at = out.len() as u32;
            let end = e.end;
            slots[e.item as usize].position = at;
            out.push(Entry { item: e.item, id: e.id, parent: parent.out, end: at + 1 });
            stack.push(Open { end, out: at, id: e.id, last: 0 });
        }
        while let Some(mut open) = stack.pop() {
            emit(&mut open, &mut out, &mut placed, &mut slots);
            if open.out != NO_ITEM {
                let end = out.len() as u32;
                out[open.out as usize].end = end;
                if let Some(up) = stack.last_mut() {
                    up.last = open.id;
                }
            }
        }
        self.slots = slots;
        self.order = out;
    }

    pub fn part_texts(&mut self, items: &mut Items, layout: &mut Layout, still: bool) {
        let mut swaps = mem::take(&mut self.swaps);
        for (item, look) in swaps.drain(..) {
            let slot = &self.slots[item as usize];
            let id = slot.id;
            let Some(entry) = self.order.get(slot.position as usize).filter(|e| e.item == item && e.id == id) else {
                self.forgotten.extend(layout_of(&Some(look)));
                continue;
            };
            if still || items.id(item) != id || self.slots[item as usize].hidden {
                self.forgotten.extend(layout_of(&Some(look)));
                continue;
            }
            let parent = match entry.parent {
                NO_ITEM => (NO_ITEM, 0),
                p => (self.order[p as usize].item, self.order[p as usize].id),
            };
            let (ghost, ghost_id) = items.reserve(item);
            layout.copy(item, ghost, parent.0);
            if self.slots.len() <= ghost as usize {
                self.slots.resize_with(ghost as usize + 1, Slot::default);
            }
            let animated = self.slots[item as usize].animated.clone().map(|mut a| {
                a.keyframes = None;
                a.matched = empty();
                a
            });
            let had = usize::from(self.slots[ghost as usize].animated.is_some());
            self.moving = self.moving + usize::from(animated.is_some()) - had;
            self.slots[ghost as usize] =
                Slot { id: ghost_id, look: Some(look), leaving: true, held: true, animated, ..Slot::default() };
            self.leaving.push(Leaving {
                parent,
                after: (item, id),
                entries: vec![(ghost, ghost_id, NO_ITEM, 1)],
                until: f64::INFINITY,
            });
            self.ghosts.push((ghost, ghost_id, item, id));
            self.structure = true;
            self.rearranged = true;
        }
        self.swaps = swaps;
    }

    pub fn ghosts(&self) -> &[(u32, u64, u32, u64)] {
        &self.ghosts
    }

    pub fn before(&self) -> &[Entry] {
        &self.before
    }

    pub fn matched(&self) -> &[(Rc<str>, u32)] {
        &self.matched
    }

    pub fn leaving(&self, entry: &Entry) -> bool {
        self.slots.get(entry.item as usize).is_some_and(|s| s.leaving && s.id == entry.id)
    }

    pub fn holds(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.leaving)
    }

    pub fn keeps(&mut self, item: u32) -> bool {
        if self.holds(item) {
            self.slots[item as usize].held = true;
            return true;
        }
        self.forget(item);
        self.bury(item);
        false
    }

    fn forget(&mut self, item: u32) {
        if let Some(slot) = self.slots.get_mut(item as usize)
            && slot.animated.take().is_some()
        {
            self.moving -= 1;
        }
    }

    pub fn returned(&self) -> &[u32] {
        &self.returned
    }

    pub fn parted(&self) -> &[u32] {
        &self.parted
    }

    pub fn leave_until(&mut self, item: u32, until: f64) {
        if let Some(block) = self.leaving.iter_mut().find(|b| b.entries[0].0 == item) {
            block.until = until;
        }
    }

    pub fn next_due(&self) -> f64 {
        let lands = self.raised.as_deref().map_or(f64::INFINITY, |r| r.until);
        self.leaving.iter().map(|b| b.until).fold(lands, f64::min)
    }

    pub fn expire(&mut self, now: f64) {
        let mut k = 0;
        while k < self.leaving.len() {
            if self.leaving[k].until > now {
                k += 1;
                continue;
            }
            let block = self.leaving.remove(k);
            self.removed.push(block.entries[0].1);
            for other in &mut self.leaving {
                if other.parent.1 == block.parent.1 && other.after.1 == block.entries[0].1 {
                    other.after = block.after;
                }
            }
            for &(item, id, ..) in &block.entries {
                self.part_with(item, id);
            }
            self.expired = true;
        }
    }

    fn part_with(&mut self, item: u32, id: u64) {
        let slot = &mut self.slots[item as usize];
        if slot.id == id {
            slot.leaving = false;
            slot.shown = NOT_SHOWN;
            if !slot.held {
                return;
            }
            self.forget(item);
        }
        self.released.push(item);
    }

    pub fn take_released(&mut self, out: &mut Vec<u32>) {
        for k in 0..self.released.len() {
            self.bury(self.released[k]);
        }
        out.append(&mut self.released);
    }

    fn bury(&mut self, item: u32) {
        if let Some(slot) = self.slots.get_mut(item as usize)
            && !slot.buried
        {
            slot.live = false;
            slot.buried = true;
            self.forgotten.extend(layout_of(&slot.look));
            self.buried.push(item);
        }
    }

    fn clear_buried(&mut self) {
        for item in self.buried.drain(..) {
            let slot = &mut self.slots[item as usize];
            if mem::take(&mut slot.buried) {
                slot.look = None;
            }
        }
    }

    pub fn forget_all(&mut self) {
        self.clear_buried();
        for slot in &self.slots {
            self.forgotten.extend(layout_of(&slot.look));
        }
        for (_, look) in &self.swaps {
            self.forgotten.extend(layout_of(&Some(look.clone())));
        }
    }

    pub fn forgotten(&mut self) -> std::vec::Drain<'_, u64> {
        self.forgotten.drain(..)
    }

    pub fn appearing(&self, items: &Items, item: u32) -> Option<&str> {
        let own = self.slots.get(item as usize)?.animated.as_deref().map_or("", |a| &*a.transition);
        if !own.is_empty() {
            return Some(own);
        }
        let mut at = items.parent(item);
        while at != NO_ITEM {
            let slot = self.slots.get(at as usize)?;
            if slot.animated.as_deref().is_some_and(|a| &*a.transition == "none") {
                return None;
            }
            if slot.look.is_some() {
                break;
            }
            at = items.parent(at);
        }
        Some("")
    }

    pub fn pressed(&self) -> Option<(u32, u64)> {
        self.pressed
    }

    pub fn moving(&self) -> bool {
        self.moving > 0
    }

    pub fn animated(&self, item: u32) -> Option<&Animated> {
        self.slots.get(item as usize).and_then(|s| s.animated.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_are_held_to_half_the_shorter_side() {
        let style = Style { corners: [4.0, 30.0, 0.0, 10.0], ..Style::default() };
        assert_eq!(style.corners_in(40.0, 20.0), [4.0, 10.0, 0.0, 10.0]);
        let round = Style { round: true, ..Style::default() };
        assert_eq!(round.corners_in(40.0, 20.0), [10.0; 4]);
    }
}
