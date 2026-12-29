use core::mem::{self, offset_of};
use core::ops::Deref;
use core::ptr;
use std::cell::Cell;
use std::rc::Rc;

use loom_page::Value;
use loom_page::curve::Shape;
use loom_page::drawing::{
    Align, CHANGE_ADDED, CHANGE_CHILDREN, CHANGE_CONTENT, CHANGE_FRAME, CHANGE_LIFT, CHANGE_SHADE, CHANGE_STYLE,
    Content, ControlKind, Drawing, Entry, Fit, GradientKind, Kind, LineEnd, LineJoin, Look, Run, Style, SwipeAction,
    Text, Truncation,
};
use loom_page::keyframes::Track;
use loom_page::layout::{Layout, Lift, Rect};
use loom_page::look::{self, Edge, Font};
use loom_page::motion::{Animations, Running, Runs};

use crate::ffi::{self, views::*};
use crate::frame::{Fixed, Picture};
use crate::page::Storage;
use crate::panics::{trip, words as string};

fn point((x, y): (f64, f64)) -> LoomPoint {
    LoomPoint { x, y }
}

fn font(f: &Font) -> LoomFont {
    LoomFont { family: string(&f.family), size: f.size, weight: f.weight, flags: f.flags }
}

pub trait Form {
    type Wording: Copy;
    type Shown;
    type Kept<T>: Deref<Target = T> + From<T>;
    type List<T>: Deref<Target = [T]> + FromIterator<T>;
    const NOT_SHOWN: Self::Shown;

    fn wording(from: &look::Wording) -> Self::Wording;
    fn unshared<T>(kept: &mut Self::Kept<T>) -> &mut T;
}

pub struct ForView;

impl Form for ForView {
    type Wording = ();
    type Shown = ();
    type Kept<T> = Box<T>;
    type List<T> = Vec<T>;
    const NOT_SHOWN: () = ();

    fn wording(_: &look::Wording) {}

    fn unshared<T>(kept: &mut Box<T>) -> &mut T {
        kept
    }
}

#[derive(Clone, Copy)]
pub struct ForPort;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Wording {
    text_scale: f64,
    language: LoomString,
}

pub struct PortShown {
    item: ffi::LoomItem,
    lift: Option<LoomLift>,
    first_picture: u64,
}

impl Form for ForPort {
    type Wording = Wording;
    type Shown = PortShown;
    type Kept<T> = Rc<T>;
    type List<T> = Rc<[T]>;
    const NOT_SHOWN: PortShown = PortShown {
        item: ffi::LoomItem {
            id: 0,
            kind: LOOM_ITEM_GROUP,
            flags: 0,
            frame: ZERO,
            name: LoomString { data: ptr::null(), size: 0 },
            style: ptr::null(),
            sticky: ptr::null(),
            lift: ptr::null(),
            swipe: ptr::null(),
            animations: ptr::null(),
            animation_count: 0,
            modifiers: ptr::null(),
            as_: ffi::LoomItemAs { text: ptr::null() },
        },
        lift: None,
        first_picture: 0,
    };

    fn wording(from: &look::Wording) -> Wording {
        Wording { text_scale: from.text_scale(), language: string(from.language()) }
    }

    fn unshared<T>(kept: &mut Rc<T>) -> &mut T {
        Rc::get_mut(kept).unwrap_or_else(|| unreachable!())
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Worded<T, F: Form> {
    plain: T,
    wording: F::Wording,
}

impl<T, F: Form> Worded<T, F> {
    fn new(plain: T, wording: &look::Wording) -> Worded<T, F> {
        Worded { plain, wording: F::wording(wording) }
    }

    pub fn as_plain(&self) -> *const T {
        ptr::from_ref(self).cast()
    }
}

macro_rules! same_layout {
    ($($name:ident)*) => {
        $(const _: () = {
            assert!(size_of::<Worded<$name, ForPort>>() == size_of::<ffi::$name>());
            assert!(offset_of!(Worded<$name, ForPort>, wording) == offset_of!(ffi::$name, text_scale));
            assert!(offset_of!($name, bounds) == offset_of!(ffi::$name, bounds));
        };)*
    };
}

same_layout!(LoomText LoomControl LoomFieldItem LoomContent);

type PathParts = (LoomPath, Vec<LoomPathStep>, Vec<LoomPoint>);

enum Parts<F: Form> {
    None,
    Text(Worded<LoomText, F>, F::List<LoomRun>),
    Image(LoomImage),
    Path(F::Kept<PathParts>),
    Control(Box<(Worded<LoomControl, F>, F::List<LoomString>)>),
    Field(Box<Worded<LoomFieldItem, F>>),
    Content(Worded<LoomContent, F>),
    Scroll(LoomScroll),
}

impl Parts<ForPort> {
    fn unplaced(&self) -> Parts<ForPort> {
        let mut parts = match self {
            Parts::None => Parts::None,
            Parts::Text(text, runs) => Parts::Text(*text, runs.clone()),
            Parts::Image(image) => Parts::Image(*image),
            Parts::Path(path) => Parts::Path(path.clone()),
            Parts::Control(control) => Parts::Control(control.clone()),
            Parts::Field(field) => Parts::Field(field.clone()),
            Parts::Content(content) => Parts::Content(*content),
            Parts::Scroll(s) => Parts::Scroll(LoomScroll { min: 0.0, max: 0.0, ready_from: 0.0, ready_to: 0.0, ..*s }),
        };
        if let Some(bounds) = bounds(&mut parts) {
            *bounds = ZERO;
        }
        parts
    }
}

pub struct Stored<F: Form> {
    shown: F::Shown,
    id: u64,
    seen: Cell<u64>,
    width: f64,
    height: f64,
    look: Rc<Look>,
    style: Option<F::Kept<LoomStyle>>,
    rare: Option<F::Kept<Rare>>,
    sticky: Option<Box<LoomSticky>>,
    swipe: Option<F::Kept<(LoomSwipe, Vec<LoomSwipeAction>)>>,
    parts: Parts<F>,
    animations: Vec<LoomAnimation>,
    keys: Vec<LoomKeyFrame>,
    modifiers: Option<F::Kept<(Storage, LoomValue)>>,
}

pub type PortItem = Stored<ForPort>;

struct Rare {
    gradient: LoomGradient,
    stops: Vec<LoomStop>,
    border: LoomBorder,
    edge: LoomEdgeGradient,
    edge_stops: Vec<LoomStop>,
    shadow: LoomShadow,
    matrix: [f64; 16],
}

impl Default for Rare {
    fn default() -> Rare {
        Rare {
            gradient: LoomGradient {
                kind: LOOM_GRADIENT_LINEAR,
                start: point((0.0, 0.0)),
                end: point((0.0, 0.0)),
                stops: ptr::null(),
                stop_count: 0,
            },
            stops: Vec::new(),
            border: LoomBorder {
                color: 0,
                left: 0.0,
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                dash: 0.0,
                gap: 0.0,
                dash_start: 0.0,
                background_inside: false,
                gradient: ptr::null(),
            },
            edge: LoomEdgeGradient {
                from: LOOM_EDGE_TOP,
                share: false,
                length: 0.0,
                stops: ptr::null(),
                stop_count: 0,
            },
            edge_stops: Vec::new(),
            shadow: LoomShadow { color: 0, opacity: 0.0, radius: 0.0, x: 0.0, y: 0.0 },
            matrix: [0.0; 16],
        }
    }
}

fn style_of(style: &Style, rare: Option<&Rare>, width: f64, height: f64) -> LoomStyle {
    LoomStyle {
        opacity: style.opacity,
        fade: style.fade,
        anchor: point(style.anchor),
        offset: point(style.offset),
        shift: point(style.shift),
        scale: point(style.scale),
        grow: point(style.grow),
        tilt: point(style.tilt),
        rotation: style.rotation,
        perspective: style.perspective,
        matrix: rare.filter(|_| style.matrix.is_some()).map_or(ptr::null(), |r| r.matrix.as_ptr()),
        background: style.background,
        gradient: rare.filter(|_| style.gradient.is_some()).map_or(ptr::null(), |r| &r.gradient),
        material: string(&style.material),
        border: rare.filter(|_| style.border.is_some()).map_or(ptr::null(), |r| &r.border),
        shadow: rare.filter(|_| style.shadow.is_some()).map_or(ptr::null(), |r| &r.shadow),
        corners: style.corners_in(width, height),
        smooth_corners: style.smooth_corners,
        clips: style.clips,
        hides_back: style.hides_back,
        mirrored: style.mirrored,
        blur: style.blur,
    }
}

impl<F: Form> Stored<F> {
    fn shadow_color(&self) -> Option<u32> {
        let rare = self.rare.as_ref()?;
        self.style.as_ref().filter(|s| !s.shadow.is_null()).map(|_| rare.shadow.color)
    }

    #[inline(never)]
    fn keep_fading_shadow(&mut self, color: u32) {
        if self.shadow_color().is_some() {
            return;
        }
        let rare = F::unshared(self.rare.get_or_insert_with(|| Rare::default().into()));
        rare.shadow = LoomShadow { color, opacity: 0.0, radius: 0.0, x: 0.0, y: 0.0 };
        let (width, height) = (self.width, self.height);
        let plain = || LoomStyle { material: string(""), ..style_of(&Style::default(), None, width, height) }.into();
        F::unshared(self.style.get_or_insert_with(plain)).shadow = &raw const rare.shadow;
    }
}

#[inline]
fn animate<F: Form>(stored: &mut Stored<F>, runs: Runs, tracks: &[Track]) {
    if !runs.is_empty() || !tracks.is_empty() || !stored.animations.is_empty() {
        write_animations(stored, &runs, tracks);
    }
}

#[inline(never)]
fn write_animations<F: Form>(stored: &mut Stored<F>, runs: &Runs, tracks: &[Track]) {
    let Stored { animations, keys, .. } = stored;
    animations.clear();
    keys.clear();
    for r in runs.iter() {
        let (from, to) = r.keys();
        keys.push(LoomKeyFrame { at: 0.0, value: from, curve: r.curve.shape.into() });
        keys.push(LoomKeyFrame { at: 1.0, value: to, curve: Shape::Linear.into() });
        animations.push(LoomAnimation {
            id: r.id,
            property: r.property,
            components: r.components,
            reverses: false,
            start: r.start,
            duration: r.curve.duration,
            times: 1.0,
            keys: ptr::null(),
            key_count: 2,
        });
    }
    for t in tracks {
        let last = t.keys.len() - 1;
        keys.extend(t.keys.iter().enumerate().map(|(k, key)| LoomKeyFrame {
            at: key.at,
            value: key.value,
            curve: if k == last { Shape::Linear.into() } else { key.curve.into() },
        }));
        animations.push(LoomAnimation {
            id: t.id,
            property: t.property,
            components: t.components,
            reverses: t.reverses,
            start: t.start,
            duration: t.duration,
            times: t.times,
            keys: ptr::null(),
            key_count: t.keys.len(),
        });
    }
    let mut at = 0;
    for animation in animations {
        animation.keys = keys[at..].as_ptr();
        at += animation.key_count;
    }
}

fn follow<F: Form>(stored: &mut Stored<F>, layout: Option<&Layout>, item: u32) {
    let Some(layout) = layout else { return };
    if let Parts::Scroll(s) = &mut stored.parts
        && let Some(e) = layout.extent(item)
    {
        s.min = e.min;
        s.max = e.max;
        s.ready_from = e.ready_from;
        s.ready_to = e.ready_to;
    }
    match (layout.sticky(item), &mut stored.sticky) {
        (Some(s), Some(kept)) => **kept = LoomSticky { scroll: s.scroll, inset: s.inset, limit: s.limit },
        (Some(s), kept) => *kept = Some(Box::new(LoomSticky { scroll: s.scroll, inset: s.inset, limit: s.limit })),
        (None, kept) => *kept = None,
    }
}

fn rect(r: Rect) -> LoomRect {
    LoomRect { x: r.x, y: r.y, width: r.width, height: r.height }
}

fn same_rect(a: &LoomRect, b: &LoomRect) -> bool {
    a.x == b.x && a.y == b.y && a.width == b.width && a.height == b.height
}

const ZERO: LoomRect = LoomRect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 };

fn bounds<F: Form>(parts: &mut Parts<F>) -> Option<&mut LoomRect> {
    match parts {
        Parts::Image(i) => Some(&mut i.bounds),
        Parts::Control(c) => Some(&mut c.0.plain.bounds),
        Parts::Field(f) => Some(&mut f.plain.bounds),
        Parts::Content(c) => Some(&mut c.plain.bounds),
        _ => None,
    }
}

fn edges<F: Form>(stored: &Stored<F>) -> Option<[f64; 4]> {
    let b = match &stored.parts {
        Parts::Image(i) => &i.bounds,
        Parts::Control(c) => &c.0.plain.bounds,
        Parts::Field(f) => &f.plain.bounds,
        Parts::Content(c) => &c.plain.bounds,
        _ => return None,
    };
    Some([b.x, b.y, stored.width - b.x - b.width, stored.height - b.y - b.height])
}

fn run(r: &Run) -> LoomRun {
    LoomRun {
        text: string(&r.text),
        image: string(&r.image),
        image_size: point(r.image_size),
        font: font(&r.font),
        color: r.color,
        flags: r.flags,
    }
}

pub(crate) fn text<F: Form>(
    t: &Text,
    max_width: f64,
    within: Option<Rect>,
    runs: &mut Vec<LoomRun>,
) -> Worded<LoomText, F> {
    runs.clear();
    runs.extend(t.runs.iter().map(run));
    text_of(t, max_width, within, runs)
}

fn text_of<F: Form>(t: &Text, max_width: f64, within: Option<Rect>, runs: &[LoomRun]) -> Worded<LoomText, F> {
    let text = LoomText {
        layout: t.layout,
        max_width,
        runs: runs.as_ptr(),
        run_count: runs.len(),
        align: match t.align {
            Align::Start => LOOM_ALIGN_START,
            Align::Center => LOOM_ALIGN_CENTER,
            Align::End => LOOM_ALIGN_END,
            Align::Natural => LOOM_ALIGN_NATURAL,
        },
        truncation: match t.truncation {
            Truncation::End => LOOM_TRUNCATE_END,
            Truncation::Middle => LOOM_TRUNCATE_MIDDLE,
            Truncation::Start => LOOM_TRUNCATE_START,
        },
        max_lines: t.max_lines,
        line_height: t.line_height,
        bounds: within.map_or(ZERO, rect),
        right_to_left: t.right_to_left,
    };
    Worded::new(text, &t.wording)
}

pub(crate) fn measure(look: &Look, max_width: f64, max_height: f64, ask: impl FnOnce(&LoomMeasure) -> bool) -> bool {
    let mut parts = parts::<ForPort>(look, 0.0, 0.0);
    let (kind, as_) = match &mut parts {
        Parts::Image(i) => (LOOM_ITEM_IMAGE, LoomMeasureAs { image: i }),
        Parts::Control(c) => {
            let (c, titles) = &mut **c;
            c.plain.titles = titles.as_ptr();
            (LOOM_ITEM_CONTROL, LoomMeasureAs { control: c.as_plain() })
        }
        Parts::Field(f) => (LOOM_ITEM_FIELD, LoomMeasureAs { field: f.as_plain() }),
        Parts::Content(c) => (LOOM_ITEM_CONTENT, LoomMeasureAs { content: c.as_plain() }),
        _ => return false,
    };
    ask(&LoomMeasure { kind, as_, max_width, max_height })
}

fn parts<F: Form>(look: &Look, width: f64, height: f64) -> Parts<F> {
    match &look.content {
        Content::None => Parts::None,
        Content::Text(t) => {
            let runs: F::List<LoomRun> = t.runs.iter().map(run).collect();
            Parts::Text(text_of(t, f64::INFINITY, None, &runs), runs)
        }
        Content::Image { name, fit, tint } => Parts::Image(LoomImage {
            name: string(name),
            fit: match fit {
                Fit::Stretch => LOOM_FIT_STRETCH,
                Fit::Inside => LOOM_FIT_INSIDE,
                Fit::Fill => LOOM_FIT_FILL,
                Fit::Center => LOOM_FIT_CENTER,
            },
            tint: *tint,
            bounds: ZERO,
        }),
        Content::Path(p) => {
            let points: Vec<LoomPoint> = p.points_in(width, height).into_iter().map(point).collect();
            let path = LoomPath {
                steps: ptr::null(),
                step_count: p.shape.steps.len(),
                points: ptr::null(),
                point_count: points.len(),
                even_odd: p.even_odd,
                fill: p.fill,
                line: p.line,
                line_width: p.line_width,
                line_end: match p.line_end {
                    LineEnd::Flat => LOOM_LINE_END_FLAT,
                    LineEnd::Round => LOOM_LINE_END_ROUND,
                    LineEnd::Square => LOOM_LINE_END_SQUARE,
                },
                line_join: match p.line_join {
                    LineJoin::Sharp => LOOM_LINE_JOIN_SHARP,
                    LineJoin::Round => LOOM_LINE_JOIN_ROUND,
                    LineJoin::Flat => LOOM_LINE_JOIN_FLAT,
                },
                line_from: p.line_from,
                line_to: p.line_to,
                dash: p.dash,
                gap: p.gap,
                dash_start: p.dash_start,
            };
            Parts::Path((path, p.shape.steps.clone(), points).into())
        }
        Content::Control(c) => {
            let titles: F::List<LoomString> = c.titles.iter().map(|t| string(t)).collect();
            let control = LoomControl {
                kind: match c.kind {
                    ControlKind::Switch => LOOM_CONTROL_SWITCH,
                    ControlKind::Slider => LOOM_CONTROL_SLIDER,
                    ControlKind::Progress => LOOM_CONTROL_PROGRESS,
                    ControlKind::Spinner => LOOM_CONTROL_SPINNER,
                    ControlKind::Segments => LOOM_CONTROL_SEGMENTS,
                    ControlKind::CheckBox => LOOM_CONTROL_CHECK_BOX,
                    ControlKind::RadioButton => LOOM_CONTROL_RADIO_BUTTON,
                    ControlKind::ComboBox => LOOM_CONTROL_COMBO_BOX,
                },
                look: string(&c.look),
                value: c.value,
                mixed: c.mixed,
                min: c.min,
                max: c.max,
                step: c.step,
                ticks: c.ticks,
                titles: ptr::null(),
                title_count: titles.len(),
                tint: c.tint,
                bounds: ZERO,
            };
            Parts::Control(Box::new((Worded::new(control, &c.wording), titles)))
        }
        Content::Field(f) => {
            let field = LoomFieldItem {
                text: string(&f.text),
                placeholder: string(&f.placeholder),
                look: string(f.look()),
                font: font(&f.font),
                color: f.color,
                max_lines: f.max_lines,
                max_length: f.max_length,
                secret: f.secret,
                bounds: ZERO,
            };
            Parts::Field(Box::new(Worded::new(field, &f.wording)))
        }
        Content::Content { name, tint, wording } => {
            Parts::Content(Worded::new(LoomContent { name: string(name), tint: *tint, bounds: ZERO }, wording))
        }
        Content::Scroll(s) => Parts::Scroll(LoomScroll {
            flags: s.flags,
            min: 0.0,
            max: 0.0,
            ready_from: 0.0,
            ready_to: 0.0,
            bar_start: s.bar.0,
            bar_end: s.bar.1,
            look: string(&s.look),
        }),
    }
}

fn first<T>(list: &impl Deref<Target = [T]>) -> *const T {
    list.as_ptr()
}

fn store<F: Form>(id: u64, look: &Rc<Look>, width: f64, height: f64) -> Box<Stored<F>> {
    let look = Rc::clone(look);
    let mut stored = Box::new(Stored {
        shown: F::NOT_SHOWN,
        id,
        seen: Cell::new(0),
        width,
        height,
        style: None,
        rare: None,
        sticky: None,
        swipe: None,
        parts: parts(&look, width, height),
        look,
        animations: Vec::new(),
        keys: Vec::new(),
        modifiers: None,
    });
    if let Some(app) = &stored.look.app {
        let mut storage = Storage::default();
        let value = storage.value(&Value::List(app.clone()));
        stored.modifiers = Some((storage, value).into());
    }
    if let Some(w) = &stored.look.swipe {
        let action = |a: &SwipeAction| LoomSwipeAction {
            id: string(&a.id),
            title: string(&a.title),
            icon: string(&a.icon),
            color: a.color,
            icon_color: a.icon_color,
            text_color: a.text_color,
            destructive: a.destructive,
            fill: a.fill,
        };
        let actions: Vec<LoomSwipeAction> = w.leading.iter().chain(&w.trailing).map(action).collect();
        let swipe = LoomSwipe {
            leading: actions.as_ptr(),
            leading_count: w.leading.len(),
            trailing: actions[w.leading.len()..].as_ptr(),
            trailing_count: w.trailing.len(),
            edge: w.edge,
            trailing_inset: w.trailing_inset,
            pills: w.pills,
            surface: w.surface,
            surface_radius: w.surface_radius,
            surface_inset: w.surface_inset,
        };
        stored.swipe = Some((swipe, actions).into());
    }
    let s = &mut *stored;
    match &mut s.parts {
        Parts::Text(text, runs) => text.plain.runs = first(runs),
        Parts::Path(p) => {
            let (path, steps, points) = F::unshared::<PathParts>(p);
            path.steps = steps.as_ptr();
            path.points = points.as_ptr();
        }
        Parts::Control(c) => c.0.plain.titles = first(&c.1),
        _ => {}
    }
    if let Some(style) = &s.look.style {
        if style.gradient.is_some() || style.border.is_some() || style.shadow.is_some() || style.matrix.is_some() {
            s.rare = Some(Rare::default().into());
        }
        let rare = s.rare.as_mut().map(F::unshared::<Rare>);
        let rare = rare.map(|r| {
            if let Some(g) = &style.gradient {
                r.stops = g.stops.iter().map(|&(at, color)| LoomStop { at, color }).collect();
                r.gradient = LoomGradient {
                    kind: match g.kind {
                        GradientKind::Linear => LOOM_GRADIENT_LINEAR,
                        GradientKind::Radial => LOOM_GRADIENT_RADIAL,
                        GradientKind::Conic => LOOM_GRADIENT_CONIC,
                    },
                    start: point(g.start),
                    end: point(g.end),
                    stops: r.stops.as_ptr(),
                    stop_count: r.stops.len(),
                };
            }
            if let Some(b) = &style.border {
                let [left, top, right, bottom] = b.widths;
                if let Some(g) = &b.gradient {
                    r.edge_stops = g.stops.iter().map(|&(at, color)| LoomStop { at, color }).collect();
                    r.edge = LoomEdgeGradient {
                        from: match g.from {
                            Edge::Top => LOOM_EDGE_TOP,
                            Edge::Bottom => LOOM_EDGE_BOTTOM,
                            Edge::Left => LOOM_EDGE_LEFT,
                            Edge::Right => LOOM_EDGE_RIGHT,
                        },
                        share: g.share,
                        length: g.length,
                        stops: r.edge_stops.as_ptr(),
                        stop_count: r.edge_stops.len(),
                    };
                }
                r.border = LoomBorder {
                    color: b.color,
                    left,
                    top,
                    right,
                    bottom,
                    dash: b.dash,
                    gap: b.gap,
                    dash_start: b.dash_start,
                    background_inside: b.background_inside,
                    gradient: if b.gradient.is_some() { &raw const r.edge } else { ptr::null() },
                };
            }
            if let Some(h) = &style.shadow {
                r.shadow = LoomShadow { color: h.color, opacity: h.opacity, radius: h.radius, x: h.x, y: h.y };
            }
            if let Some(m) = &style.matrix {
                r.matrix = **m;
            }
            &*r
        });
        s.style = Some(style_of(style, rare, width, height).into());
    }
    stored
}

fn sized(look: &Look) -> bool {
    matches!(look.content, Content::Path(_))
        || look.style.as_ref().is_some_and(|s| s.corners_in(0.0, 0.0) != s.corners_in(2.0, 2.0))
}

fn kind(look: &Look) -> LoomItemKind {
    match look.kind {
        Kind::Group => LOOM_ITEM_GROUP,
        Kind::Text => LOOM_ITEM_TEXT,
        Kind::Image => LOOM_ITEM_IMAGE,
        Kind::Path => LOOM_ITEM_PATH,
        Kind::Control => LOOM_ITEM_CONTROL,
        Kind::Field => LOOM_ITEM_FIELD,
        Kind::Content => LOOM_ITEM_CONTENT,
        Kind::Scroll => LOOM_ITEM_SCROLL,
    }
}

fn flags(look: &Look, leaving: bool) -> LoomItemFlags {
    look.flags | if leaving { LOOM_IS_LEAVING } else { 0 }
}

fn item(entry: &Entry, stored: &Stored<ForView>, frame: Rect, leaving: bool) -> LoomItem {
    let look = &stored.look;
    let as_ = match &stored.parts {
        Parts::None => LoomItemAs { text: ptr::null() },
        Parts::Text(t, _) => LoomItemAs { text: &t.plain },
        Parts::Image(i) => LoomItemAs { image: i },
        Parts::Path(p) => LoomItemAs { path: &p.0 },
        Parts::Control(c) => LoomItemAs { control: &c.0.plain },
        Parts::Field(f) => LoomItemAs { field: &f.plain },
        Parts::Content(c) => LoomItemAs { content: &c.plain },
        Parts::Scroll(s) => LoomItemAs { scroll: s },
    };
    LoomItem {
        id: entry.id,
        parent: entry.parent,
        end: entry.end,
        kind: kind(look),
        flags: flags(look, leaving),
        frame: rect(frame),
        name: string(&look.name),
        style: stored.style.as_deref().map_or(ptr::null(), |s| s),
        sticky: stored.sticky.as_deref().map_or(ptr::null(), |s| s),
        lift: ptr::null(),
        swipe: stored.swipe.as_ref().map_or(ptr::null(), |s| &s.0),
        animations: if stored.animations.is_empty() { ptr::null() } else { stored.animations.as_ptr() },
        animation_count: stored.animations.len(),
        modifiers: stored.modifiers.as_ref().map_or(ptr::null(), |m| &m.1),
        as_,
    }
}

struct Moment<'a> {
    drawing: &'a Drawing,
    layout: Option<&'a Layout>,
    animations: &'a Animations,
}

impl Moment<'_> {
    fn frame(&self, item: u32) -> Rect {
        self.layout.map_or(Rect::default(), |l| l.frame(item))
    }

    fn lift(&self, item: u32) -> Option<LoomLift> {
        let lift = self.layout?.lift(item)?;
        Some(LoomLift { scroll: lift.scroll, at: LoomPoint { x: lift.x, y: lift.y } })
    }

    fn make<F: Form>(&self, entry: &Entry) -> Box<Stored<F>> {
        let (f, layout) = (self.frame(entry.item), self.layout);
        let mut stored = store(entry.id, self.drawing.shared_look(entry), f.width, f.height);
        animate(&mut stored, self.animations.runs(entry.item), self.animations.tracks(entry.item));
        follow(&mut stored, layout, entry.item);
        if let Parts::Text(t, _) = &mut stored.parts {
            if let Some(l) = layout {
                t.plain.bounds = rect(l.text_box(entry.item));
                t.plain.max_width = t.plain.bounds.width;
            } else {
                t.plain.max_width = f64::INFINITY;
            }
        }
        if let (Some(l), Some(b)) = (layout, bounds(&mut stored.parts)) {
            *b = rect(l.content_box(entry.item));
        }
        stored
    }

    fn fades_a_shadow(&self, entry: &Entry) -> bool {
        self.animations.runs(entry.item).iter().any(Running::fades_a_shadow)
    }

    fn settle<F: Form>(
        &self,
        stored: &mut Stored<F>,
        entry: &Entry,
        before: Option<[f64; 4]>,
        fading: Option<u32>,
        mut what: u32,
    ) -> u32 {
        let (f, layout) = (self.frame(entry.item), self.layout);
        animate(stored, self.animations.runs(entry.item), self.animations.tracks(entry.item));
        follow(stored, layout, entry.item);
        stored.width = f.width;
        stored.height = f.height;
        if let Some(color) = fading {
            stored.keep_fading_shadow(color);
        }
        if let Parts::Text(t, _) = &mut stored.parts {
            let t = &mut t.plain;
            let within = layout.map_or(LoomRect { x: 0.0, y: 0.0, width: f64::INFINITY, height: 0.0 }, |l| {
                rect(l.text_box(entry.item))
            });
            if t.max_width != within.width || !same_rect(&t.bounds, &within) {
                t.max_width = within.width;
                t.bounds = within;
                if what & CHANGE_ADDED == 0 {
                    what |= CHANGE_CONTENT;
                }
            }
        }
        if let (Some(l), Some(b)) = (layout, bounds(&mut stored.parts)) {
            *b = rect(l.content_box(entry.item));
            let after = edges(stored);
            let differs = |(a, b): (&f64, &f64)| (a - b).abs() > 1e-6;
            if what & CHANGE_ADDED == 0 && before.zip(after).is_some_and(|(a, b)| a.iter().zip(&b).any(differs)) {
                what |= CHANGE_CONTENT;
            }
        }
        what
    }
}

fn change(at: u32, what: u32) -> LoomChange {
    let what = if what & CHANGE_LIFT != 0 { what | CHANGE_STYLE } else { what } & !(CHANGE_LIFT | CHANGE_SHADE);
    LoomChange { index: at, what: if what & CHANGE_ADDED != 0 { CHANGE_ADDED } else { what } }
}

fn resized<F: Form>(old: &Stored<F>, new: &Stored<F>) -> u32 {
    let is_path = matches!(new.parts, Parts::Path(..));
    let corners = |s: &Stored<F>| s.style.as_ref().map(|s| s.corners);
    (if is_path { CHANGE_CONTENT } else { 0 }) | if corners(new) != corners(old) { CHANGE_STYLE } else { 0 }
}

pub trait Sheet: Default {
    fn reload(&mut self);
    fn update(&mut self, drawing: &Drawing, layout: Option<&Layout>, animations: &Animations);
    fn fill(&self, update: &mut LoomUpdate);
}

#[derive(Default)]
pub struct Drawn {
    stored: Vec<Option<Box<Stored<ForView>>>>,
    items: Vec<LoomItem>,
    lifts: Vec<LoomLift>,
    changes: Vec<LoomChange>,
    removed: Vec<u64>,
    seen: u64,
    reloaded: bool,
}

impl Sheet for Drawn {
    fn reload(&mut self) {
        self.reloaded = true;
    }

    fn update(&mut self, drawing: &Drawing, layout: Option<&Layout>, animations: &Animations) {
        Drawn::update(self, drawing, layout, animations);
    }

    fn fill(&self, update: &mut LoomUpdate) {
        Drawn::fill(self, update);
    }
}

impl Drawn {
    pub fn update(&mut self, drawing: &Drawing, layout: Option<&Layout>, animations: &Animations) {
        self.changes.clear();
        self.removed.clear();
        if mem::take(&mut self.reloaded) {
            self.removed.extend(self.items.iter().filter(|i| i.parent == LOOM_NO_INDEX).map(|i| i.id));
        }
        self.removed.extend_from_slice(drawing.removed());
        let now = Moment { drawing, layout, animations };
        let entries = drawing.entries();
        let fades = animations.fades();
        for &(at, mut what) in drawing.changes() {
            let entry = &entries[at as usize];
            let f = now.frame(entry.item);
            let slot = entry.item as usize;
            if self.stored.len() <= slot {
                self.stored.resize_with(slot + 1, || None);
            }
            let look = drawing.shared_look(entry);
            let before = self.stored[slot].as_deref().and_then(edges);
            let fading = if fades { self.fading_shadow(entry, &now) } else { None };
            if what & (CHANGE_ADDED | CHANGE_STYLE | CHANGE_CONTENT) != 0 {
                self.stored[slot] = Some(store(entry.id, look, f.width, f.height));
            } else if let Some(stored) = &mut self.stored[slot]
                && (stored.width != f.width || stored.height != f.height)
                && sized(look)
            {
                let old = mem::replace(stored, store(entry.id, look, f.width, f.height));
                what |= resized(&old, stored);
            }
            if let Some(stored) = &mut self.stored[slot] {
                what = now.settle(stored, entry, before, fading, what);
            }
            self.changes.push(change(at, what));
        }
        if drawing.restructured() {
            self.seen += 1;
            self.items.clear();
            for entry in entries {
                let at = entry.item as usize;
                if self.stored.len() <= at {
                    self.stored.resize_with(at + 1, || None);
                }
                let slot = &mut self.stored[at];
                if slot.as_ref().is_none_or(|s| s.id != entry.id) {
                    *slot = Some(now.make(entry));
                }
                let stored = slot.as_mut().unwrap_or_else(|| unreachable!());
                stored.seen.set(self.seen);
                self.items.push(item(entry, stored, now.frame(entry.item), drawing.leaving(entry)));
            }
            for slot in &mut self.stored {
                if slot.as_ref().is_some_and(|s| s.seen.get() != self.seen) {
                    *slot = None;
                }
            }
        } else {
            for change in &self.changes {
                let entry = &entries[change.index as usize];
                if let Some(stored) = &self.stored[entry.item as usize] {
                    self.items[change.index as usize] =
                        item(entry, stored, now.frame(entry.item), drawing.leaving(entry));
                }
            }
        }
        self.lift(drawing, layout.map_or(&[], Layout::lifts));
    }

    #[inline(never)]
    fn fading_shadow(&self, entry: &Entry, now: &Moment) -> Option<u32> {
        let stored = self.stored[entry.item as usize].as_deref().filter(|s| s.id == entry.id)?;
        if now.fades_a_shadow(entry) { stored.shadow_color() } else { None }
    }

    fn lift(&mut self, drawing: &Drawing, lifted: &[(u32, Lift)]) {
        self.lifts.clear();
        self.lifts.extend(lifted.iter().map(|(_, l)| LoomLift { scroll: l.scroll, at: LoomPoint { x: l.x, y: l.y } }));
        for (&(item, _), lift) in lifted.iter().zip(&self.lifts) {
            if let Some(Some(stored)) = self.stored.get(item as usize)
                && let Some(at) = drawing.position(item, stored.id)
            {
                self.items[at as usize].lift = lift;
            }
        }
    }

    pub fn fill(&self, update: &mut LoomUpdate) {
        update.items = self.items.as_ptr();
        update.item_count = self.items.len();
        update.changes = self.changes.as_ptr();
        update.change_count = self.changes.len();
        update.removed = self.removed.as_ptr();
        update.removed_count = self.removed.len();
    }
}

fn same_lift(a: Option<LoomLift>, b: Option<LoomLift>) -> bool {
    let plain = |l: LoomLift| (l.scroll, l.at.x, l.at.y);
    a.map(plain) == b.map(plain)
}

fn show(s: &mut PortItem, entry: &Entry, now: &Moment, first_picture: u64) {
    s.shown.first_picture = first_picture;
    s.shown.lift = now.lift(entry.item);
    let as_ = match &s.parts {
        Parts::None => ffi::LoomItemAs { text: ptr::null() },
        Parts::Text(t, _) => ffi::LoomItemAs { text: (&raw const *t).cast() },
        Parts::Image(i) => ffi::LoomItemAs { image: i },
        Parts::Path(p) => ffi::LoomItemAs { path: &p.0 },
        Parts::Control(c) => ffi::LoomItemAs { control: (&raw const c.0).cast() },
        Parts::Field(f) => ffi::LoomItemAs { field: (&raw const **f).cast() },
        Parts::Content(c) => ffi::LoomItemAs { content: (&raw const *c).cast() },
        Parts::Scroll(s) => ffi::LoomItemAs { scroll: s },
    };
    s.shown.item = ffi::LoomItem {
        id: entry.id,
        kind: kind(&s.look),
        flags: flags(&s.look, now.drawing.leaving(entry)),
        frame: rect(now.frame(entry.item)),
        name: string(&s.look.name),
        style: s.style.as_deref().map_or(ptr::null(), |s| s),
        sticky: s.sticky.as_deref().map_or(ptr::null(), |s| s),
        lift: s.shown.lift.as_ref().map_or(ptr::null(), |l| l),
        swipe: s.swipe.as_ref().map_or(ptr::null(), |s| &s.0),
        animations: if s.animations.is_empty() { ptr::null() } else { s.animations.as_ptr() },
        animation_count: s.animations.len(),
        modifiers: s.modifiers.as_ref().map_or(ptr::null(), |m| &m.1),
        as_,
    };
}

fn shown(item: &Fixed<PortItem>) -> *const ffi::LoomItem {
    unsafe { &raw const (*item.as_ptr()).shown.item }
}

impl PortItem {
    pub fn first_picture(&self) -> u64 {
        self.shown.first_picture
    }

    fn is_made_of(&self, look: &Rc<Look>, width: f64, height: f64) -> bool {
        Rc::ptr_eq(&self.look, look) && (self.width == width && self.height == height || !sized(look))
    }

    fn moved(&self, width: f64, height: f64) -> Box<PortItem> {
        Box::new(Stored {
            shown: ForPort::NOT_SHOWN,
            id: self.id,
            seen: Cell::new(0),
            width,
            height,
            look: Rc::clone(&self.look),
            style: self.style.clone(),
            rare: self.rare.clone(),
            sticky: None,
            swipe: self.swipe.clone(),
            parts: self.parts.unplaced(),
            animations: Vec::new(),
            keys: Vec::new(),
            modifiers: self.modifiers.clone(),
        })
    }

    fn is_still(&self, entry: &Entry, now: &Moment) -> bool {
        self.animations.is_empty()
            && now.animations.runs(entry.item).is_empty()
            && now.animations.tracks(entry.item).is_empty()
    }

    fn is_as_drawn(&self, entry: &Entry, now: &Moment) -> bool {
        let PortShown { item, lift, .. } = &self.shown;
        item.flags == flags(&self.look, now.drawing.leaving(entry))
            && same_rect(&item.frame, &rect(now.frame(entry.item)))
            && same_lift(*lift, now.lift(entry.item))
    }
}

#[derive(Default)]
pub struct Shared {
    stored: Vec<Option<Fixed<PortItem>>>,
    left: Vec<Fixed<PortItem>>,
    picture: Rc<Picture>,
    last_text: u64,
    changes: Vec<LoomChange>,
    removed: Vec<u64>,
    seen: u64,
    reloaded: bool,
    is_held: bool,
}

impl Sheet for Shared {
    fn reload(&mut self) {
        self.reloaded = true;
    }

    fn update(&mut self, drawing: &Drawing, layout: Option<&Layout>, animations: &Animations) {
        self.changes.clear();
        self.removed.clear();
        if mem::take(&mut self.reloaded) {
            self.removed.extend(self.picture.outermost());
        }
        self.removed.extend_from_slice(drawing.removed());
        let is_new = drawing.restructured();
        if !is_new && drawing.changes().is_empty() {
            return;
        }
        let now = Moment { drawing, layout, animations };
        let entries = drawing.entries();
        let mut places = self.picture.places().clone();
        for &(at, what) in drawing.changes() {
            let entry = &entries[at as usize];
            let what = self.renew(entry, what, &now);
            trip!("a changed item");
            self.changes.push(change(at, what));
            if !is_new && let Some(stored) = &self.stored[entry.item as usize] {
                let item = shown(stored);
                if places[at as usize].item != item {
                    Rc::make_mut(&mut places)[at as usize].item = item;
                }
            }
        }
        if is_new {
            places = Rc::new(self.place(entries, &now));
        }
        self.picture = self.picture.followed_by(places, self.last_text, mem::take(&mut self.left));
    }

    fn fill(&self, update: &mut LoomUpdate) {
        update.changes = self.changes.as_ptr();
        update.change_count = self.changes.len();
        update.removed = self.removed.as_ptr();
        update.removed_count = self.removed.len();
    }
}

impl Shared {
    fn renew(&mut self, entry: &Entry, mut what: u32, now: &Moment) -> u32 {
        let slot = entry.item as usize;
        if self.stored.len() <= slot {
            self.stored.resize_with(slot + 1, || None);
        }
        let old = self.stored[slot].as_deref().filter(|s| s.id == entry.id);
        if what == CHANGE_CHILDREN && old.is_some_and(|old| old.is_still(entry, now) && old.is_as_drawn(entry, now)) {
            return what;
        }
        let f = now.frame(entry.item);
        let look = now.drawing.shared_look(entry);
        let is_restyled = what & (CHANGE_ADDED | CHANGE_STYLE | CHANGE_CONTENT) != 0;
        let mut made = match old {
            Some(old) if !is_restyled && old.is_made_of(look, f.width, f.height) => {
                if !self.is_held {
                    return self.settle(entry, what, now);
                }
                old.moved(f.width, f.height)
            }
            _ => store(entry.id, look, f.width, f.height),
        };
        let (mut before, mut fading) = (None, None);
        if let Some(old) = old {
            before = edges(old);
            if !is_restyled || now.fades_a_shadow(entry) {
                fading = old.shadow_color();
            }
            if !is_restyled {
                if (old.width != f.width || old.height != f.height) && sized(&made.look) {
                    what |= resized(old, &made);
                }
                if let (Parts::Text(old, _), Parts::Text(new, _)) = (&old.parts, &mut made.parts) {
                    new.plain.max_width = old.plain.max_width;
                    new.plain.bounds = old.plain.bounds;
                }
            }
        }
        what = now.settle(&mut made, entry, before, fading, what);
        self.put(slot, made, entry, now);
        what
    }

    fn settle(&mut self, entry: &Entry, what: u32, now: &Moment) -> u32 {
        let Some(item) = &mut self.stored[entry.item as usize] else { unreachable!() };
        let s = unsafe { item.unshared() };
        let (before, fading, first_picture) = (edges(s), s.shadow_color(), s.first_picture());
        let what = now.settle(s, entry, before, fading, what);
        show(s, entry, now, first_picture);
        what
    }

    fn put(&mut self, slot: usize, made: Box<PortItem>, entry: &Entry, now: &Moment) {
        if let Parts::Text(t, _) = &made.parts {
            self.last_text = self.last_text.max(t.plain.layout);
        }
        match &mut self.stored[slot] {
            Some(old) if !self.is_held && old.id == entry.id => {
                let s = unsafe { old.unshared() };
                let first_picture = s.first_picture();
                *s = *made;
                show(s, entry, now, first_picture);
            }
            stored => {
                let mut made = Fixed::from(made);
                show(unsafe { made.unshared() }, entry, now, self.picture.next_number());
                self.left.extend(stored.replace(made));
            }
        }
    }

    fn place(&mut self, entries: &[Entry], now: &Moment) -> Vec<ffi::LoomPlace> {
        let mut places = Vec::with_capacity(entries.len());
        self.seen += 1;
        for entry in entries {
            let at = entry.item as usize;
            if self.stored.len() <= at {
                self.stored.resize_with(at + 1, || None);
            }
            match self.stored[at].as_deref() {
                Some(s) if s.id != entry.id => self.put(at, now.make(entry), entry, now),
                None => self.put(at, now.make(entry), entry, now),
                Some(s) if !s.is_as_drawn(entry, now) => _ = self.renew(entry, CHANGE_FRAME, now),
                Some(_) => {}
            }
            let stored = self.stored[at].as_ref().unwrap_or_else(|| unreachable!());
            stored.seen.set(self.seen);
            trip!("a place");
            places.push(ffi::LoomPlace { parent: entry.parent, end: entry.end, item: shown(stored) });
        }
        for slot in &mut self.stored {
            self.left.extend(slot.take_if(|s| s.seen.get() != self.seen));
        }
        places
    }

    pub fn hold(&mut self, is_held: bool) {
        self.is_held = is_held;
    }

    pub fn picture(&self) -> &Rc<Picture> {
        &self.picture
    }

    pub fn take_lists(&mut self) -> (Vec<LoomChange>, Vec<u64>) {
        (mem::take(&mut self.changes), mem::take(&mut self.removed))
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let mut left = mem::take(&mut self.left);
        left.extend(self.stored.drain(..).flatten());
        self.picture.leave_items(left);
    }
}
