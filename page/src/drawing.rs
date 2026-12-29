use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::curve::Curve;
use crate::items::NO_ITEM;
use crate::look::{EdgeGradient, Font, FontSpec, Wording};
use crate::path::Shape;
use crate::{NodeKind, PropKey, Value};
use describe::Props;

mod access;
mod describe;
mod parting;
mod refresh;

pub const CHANGE_ADDED: u32 = 1;
pub const CHANGE_FRAME: u32 = 2;
pub const CHANGE_STYLE: u32 = 4;
pub const CHANGE_CONTENT: u32 = 8;
pub const CHANGE_ANIMATIONS: u32 = 16;
pub const CHANGE_CHILDREN: u32 = 32;
pub const CHANGE_LIFT: u32 = 64;
pub const CHANGE_SHADE: u32 = 128;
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
pub const TAB_PASSES: u32 = 512;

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
    pub wording: Wording,
}

impl Text {
    fn same_layout(&self, other: &Text) -> bool {
        self.align == other.align
            && self.right_to_left == other.right_to_left
            && self.wording == other.wording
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
    pub wording: Wording,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub text: Rc<str>,
    pub placeholder: Rc<str>,
    pub searches: bool,
    pub font: Font,
    pub color: u32,
    pub max_lines: u32,
    pub max_length: u32,
    pub secret: bool,
    pub wording: Wording,
}

impl Field {
    pub fn look(&self) -> &'static str {
        if self.searches { "search" } else { "" }
    }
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
    Content { name: Rc<str>, tint: u32, wording: Wording },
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
    fn wording_mut(&mut self) -> Option<&mut Wording> {
        match &mut self.content {
            Content::Text(t) => Some(&mut t.wording),
            Content::Control(c) => Some(&mut c.wording),
            Content::Field(f) => Some(&mut f.wording),
            Content::Content { wording, .. } => Some(wording),
            _ => None,
        }
    }

    fn wording(&self) -> Option<&Wording> {
        match &self.content {
            Content::Text(t) => Some(&t.wording),
            Content::Control(c) => Some(&c.wording),
            Content::Field(f) => Some(&f.wording),
            Content::Content { wording, .. } => Some(wording),
            _ => None,
        }
    }

    fn uses_assets(&self) -> bool {
        self.swipe.is_some() || self.wording().is_some() || matches!(self.content, Content::Image { .. })
    }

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
pub struct Parting<'a> {
    pub moves: bool,
    pub still: bool,
    pub sent_off: &'a [Rc<str>],
}

#[derive(Default)]
pub struct Crossing {
    pub comes: Vec<(u32, Rc<str>)>,
    pub goes: Vec<(u32, Rc<str>)>,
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
const IS_PASSED: u8 = 64;
const IS_GONE: u8 = 32;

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

const NOT_SHOWN: u64 = 0;

pub fn empty() -> Rc<str> {
    thread_local! { static EMPTY: Rc<str> = Rc::from(""); }
    EMPTY.with(Rc::clone)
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
