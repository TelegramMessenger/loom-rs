use core::{mem, ptr};
use std::rc::Rc;

use loom_page::Value;
use loom_page::curve::Shape;
use loom_page::drawing::{
    Align, CHANGE_ADDED, CHANGE_CONTENT, CHANGE_LIFT, CHANGE_STYLE, Content, ControlKind, Drawing, Entry, Fit,
    GradientKind, Kind, LineEnd, LineJoin, Look, Style, SwipeAction, Text, Truncation,
};
use loom_page::keyframes::Track;
use loom_page::layout::{Layout, Lift, Rect};
use loom_page::look::{Edge, Font};
use loom_page::motion::{Animations, Running, Runs};

use crate::ffi::views::*;
use crate::page::Storage;

fn string(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

fn point((x, y): (f64, f64)) -> LoomPoint {
    LoomPoint { x, y }
}

fn font(f: &Font) -> LoomFont {
    LoomFont { family: string(&f.family), size: f.size, weight: f.weight, flags: f.flags }
}

enum Parts {
    None,
    Text(LoomText, Vec<LoomRun>),
    Image(LoomImage),
    Path(Box<(LoomPath, Vec<LoomPathStep>, Vec<LoomPoint>)>),
    Control(Box<(LoomControl, Vec<LoomString>)>),
    Field(Box<LoomFieldItem>),
    Content(LoomContent),
    Scroll(LoomScroll),
}

struct Stored {
    id: u64,
    seen: u64,
    width: f64,
    height: f64,
    look: Rc<Look>,
    style: Option<Box<LoomStyle>>,
    rare: Option<Box<Rare>>,
    sticky: Option<Box<LoomSticky>>,
    swipe: Option<Box<(LoomSwipe, Vec<LoomSwipeAction>)>>,
    parts: Parts,
    animations: Vec<LoomAnimation>,
    keys: Vec<LoomKeyFrame>,
    modifiers: Option<Box<(Storage, LoomValue)>>,
}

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

impl Stored {
    fn shadow_color(&self) -> Option<u32> {
        let rare = self.rare.as_ref()?;
        self.style.as_ref().filter(|s| !s.shadow.is_null()).map(|_| rare.shadow.color)
    }

    #[inline(never)]
    fn keep_fading_shadow(&mut self, color: u32) {
        if self.shadow_color().is_some() {
            return;
        }
        let rare = self.rare.get_or_insert_default();
        rare.shadow = LoomShadow { color, opacity: 0.0, radius: 0.0, x: 0.0, y: 0.0 };
        let (width, height) = (self.width, self.height);
        let plain = || Box::new(LoomStyle { material: string(""), ..style_of(&Style::default(), None, width, height) });
        self.style.get_or_insert_with(plain).shadow = &raw const rare.shadow;
    }
}

#[inline]
fn animate(stored: &mut Stored, runs: Runs, tracks: &[Track]) {
    if !runs.is_empty() || !tracks.is_empty() || !stored.animations.is_empty() {
        write_animations(stored, &runs, tracks);
    }
}

#[inline(never)]
fn write_animations(stored: &mut Stored, runs: &Runs, tracks: &[Track]) {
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

fn follow(stored: &mut Stored, layout: Option<&Layout>, item: u32) {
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

fn bounds(parts: &mut Parts) -> Option<&mut LoomRect> {
    match parts {
        Parts::Image(i) => Some(&mut i.bounds),
        Parts::Control(c) => Some(&mut c.0.bounds),
        Parts::Field(f) => Some(&mut f.bounds),
        Parts::Content(c) => Some(&mut c.bounds),
        _ => None,
    }
}

fn edges(stored: &mut Stored) -> Option<[f64; 4]> {
    let (width, height) = (stored.width, stored.height);
    bounds(&mut stored.parts).map(|b| [b.x, b.y, width - b.x - b.width, height - b.y - b.height])
}

pub(crate) fn text(t: &Text, max_width: f64, within: Option<Rect>, runs: &mut Vec<LoomRun>) -> LoomText {
    runs.clear();
    runs.extend(t.runs.iter().map(|r| LoomRun {
        text: string(&r.text),
        image: string(&r.image),
        image_size: point(r.image_size),
        font: font(&r.font),
        color: r.color,
        flags: r.flags,
    }));
    LoomText {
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
    }
}

pub(crate) fn measure(look: &Look, max_width: f64, max_height: f64, ask: impl FnOnce(&LoomMeasure) -> bool) -> bool {
    let mut parts = parts(look, 0.0, 0.0);
    let (kind, as_) = match &mut parts {
        Parts::Image(i) => (LOOM_ITEM_IMAGE, LoomMeasureAs { image: i }),
        Parts::Control(c) => {
            let (c, titles) = &mut **c;
            c.titles = titles.as_ptr();
            (LOOM_ITEM_CONTROL, LoomMeasureAs { control: c })
        }
        Parts::Field(f) => (LOOM_ITEM_FIELD, LoomMeasureAs { field: &**f }),
        Parts::Content(c) => (LOOM_ITEM_CONTENT, LoomMeasureAs { content: c }),
        _ => return false,
    };
    ask(&LoomMeasure { kind, as_, max_width, max_height })
}

fn parts(look: &Look, width: f64, height: f64) -> Parts {
    match &look.content {
        Content::None => Parts::None,
        Content::Text(t) => {
            let mut runs = Vec::new();
            let text = text(t, f64::INFINITY, None, &mut runs);
            Parts::Text(text, runs)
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
            Parts::Path(Box::new((path, p.shape.steps.clone(), points)))
        }
        Content::Control(c) => {
            let titles: Vec<LoomString> = c.titles.iter().map(|t| string(t)).collect();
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
            Parts::Control(Box::new((control, titles)))
        }
        Content::Field(f) => Parts::Field(Box::new(LoomFieldItem {
            text: string(&f.text),
            placeholder: string(&f.placeholder),
            look: string(&f.look),
            font: font(&f.font),
            color: f.color,
            max_lines: f.max_lines,
            max_length: f.max_length,
            secret: f.secret,
            bounds: ZERO,
        })),
        Content::Content { name, tint } => {
            Parts::Content(LoomContent { name: string(name), tint: *tint, bounds: ZERO })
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

fn store(id: u64, look: &Rc<Look>, width: f64, height: f64) -> Box<Stored> {
    let look = Rc::clone(look);
    let mut stored = Box::new(Stored {
        id,
        seen: 0,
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
        stored.modifiers = Some(Box::new((storage, value)));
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
        stored.swipe = Some(Box::new((swipe, actions)));
    }
    let s = &mut *stored;
    match &mut s.parts {
        Parts::Text(text, runs) => text.runs = runs.as_ptr(),
        Parts::Path(p) => {
            let (path, steps, points) = &mut **p;
            path.steps = steps.as_ptr();
            path.points = points.as_ptr();
        }
        Parts::Control(c) => c.0.titles = c.1.as_ptr(),
        _ => {}
    }
    if let Some(style) = &s.look.style {
        if style.gradient.is_some() || style.border.is_some() || style.shadow.is_some() || style.matrix.is_some() {
            s.rare = Some(Box::default());
        }
        let rare = s.rare.as_deref_mut();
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
        s.style = Some(Box::new(style_of(style, rare, width, height)));
    }
    stored
}

fn sized(look: &Look) -> bool {
    matches!(look.content, Content::Path(_))
        || look.style.as_ref().is_some_and(|s| s.corners_in(1.0, 1.0) != s.corners_in(2.0, 2.0))
}

fn item(entry: &Entry, stored: &Stored, frame: Rect, leaving: bool) -> LoomItem {
    let look = &stored.look;
    let as_ = match &stored.parts {
        Parts::None => LoomItemAs { text: ptr::null() },
        Parts::Text(t, _) => LoomItemAs { text: t },
        Parts::Image(i) => LoomItemAs { image: i },
        Parts::Path(p) => LoomItemAs { path: &p.0 },
        Parts::Control(c) => LoomItemAs { control: &c.0 },
        Parts::Field(f) => LoomItemAs { field: &**f },
        Parts::Content(c) => LoomItemAs { content: c },
        Parts::Scroll(s) => LoomItemAs { scroll: s },
    };
    LoomItem {
        id: entry.id,
        parent: entry.parent,
        end: entry.end,
        kind: match look.kind {
            Kind::Group => LOOM_ITEM_GROUP,
            Kind::Text => LOOM_ITEM_TEXT,
            Kind::Image => LOOM_ITEM_IMAGE,
            Kind::Path => LOOM_ITEM_PATH,
            Kind::Control => LOOM_ITEM_CONTROL,
            Kind::Field => LOOM_ITEM_FIELD,
            Kind::Content => LOOM_ITEM_CONTENT,
            Kind::Scroll => LOOM_ITEM_SCROLL,
        },
        flags: look.flags | if leaving { LOOM_IS_LEAVING } else { 0 },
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

#[derive(Default)]
pub struct Drawn {
    stored: Vec<Option<Box<Stored>>>,
    items: Vec<LoomItem>,
    lifts: Vec<LoomLift>,
    changes: Vec<LoomChange>,
    removed: Vec<u64>,
    seen: u64,
    reloaded: bool,
}

impl Drawn {
    pub fn reload(&mut self) {
        self.reloaded = true;
    }

    pub fn update(&mut self, drawing: &Drawing, layout: Option<&Layout>, animations: &Animations) {
        self.changes.clear();
        self.removed.clear();
        if mem::take(&mut self.reloaded) {
            self.removed.extend(self.items.iter().filter(|i| i.parent == LOOM_NO_INDEX).map(|i| i.id));
        }
        self.removed.extend_from_slice(drawing.removed());
        let entries = drawing.entries();
        let fades = animations.fades();
        let frame = |item: u32| layout.map_or(Rect::default(), |l| l.frame(item));
        for &(at, mut what) in drawing.changes() {
            let entry = &entries[at as usize];
            let f = frame(entry.item);
            let slot = entry.item as usize;
            if self.stored.len() <= slot {
                self.stored.resize_with(slot + 1, || None);
            }
            let look = drawing.shared_look(entry);
            let before = self.stored[slot].as_deref_mut().and_then(edges);
            let fading = if fades { self.fading_shadow(entry, animations.runs(entry.item)) } else { None };
            if what & (CHANGE_ADDED | CHANGE_STYLE | CHANGE_CONTENT) != 0 {
                self.stored[slot] = Some(store(entry.id, look, f.width, f.height));
            } else if let Some(stored) = &mut self.stored[slot]
                && (stored.width != f.width || stored.height != f.height)
                && sized(look)
            {
                let old_corners = stored.style.as_ref().map(|s| s.corners);
                *stored = store(entry.id, look, f.width, f.height);
                if matches!(stored.parts, Parts::Path(..)) {
                    what |= CHANGE_CONTENT;
                }
                if stored.style.as_ref().map(|s| s.corners) != old_corners {
                    what |= CHANGE_STYLE;
                }
            }
            if let Some(stored) = &mut self.stored[slot] {
                animate(stored, animations.runs(entry.item), animations.tracks(entry.item));
                follow(stored, layout, entry.item);
                stored.width = f.width;
                stored.height = f.height;
                if let Some(color) = fading {
                    stored.keep_fading_shadow(color);
                }
                if let Parts::Text(t, _) = &mut stored.parts {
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
                    if what & CHANGE_ADDED == 0 && before.zip(after).is_some_and(|(a, b)| a.iter().zip(&b).any(differs))
                    {
                        what |= CHANGE_CONTENT;
                    }
                }
            }
            let what = if what & CHANGE_LIFT != 0 { (what & !CHANGE_LIFT) | CHANGE_STYLE } else { what };
            self.changes
                .push(LoomChange { index: at, what: if what & CHANGE_ADDED != 0 { CHANGE_ADDED } else { what } });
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
                let f = frame(entry.item);
                if slot.as_ref().is_none_or(|s| s.id != entry.id) {
                    let mut stored = store(entry.id, drawing.shared_look(entry), f.width, f.height);
                    animate(&mut stored, animations.runs(entry.item), animations.tracks(entry.item));
                    follow(&mut stored, layout, entry.item);
                    if let Parts::Text(t, _) = &mut stored.parts {
                        if let Some(l) = layout {
                            t.bounds = rect(l.text_box(entry.item));
                            t.max_width = t.bounds.width;
                        } else {
                            t.max_width = f64::INFINITY;
                        }
                    }
                    if let (Some(l), Some(b)) = (layout, bounds(&mut stored.parts)) {
                        *b = rect(l.content_box(entry.item));
                    }
                    *slot = Some(stored);
                }
                let stored = slot.as_mut().unwrap_or_else(|| unreachable!());
                stored.seen = self.seen;
                self.items.push(item(entry, stored, f, drawing.leaving(entry)));
            }
            for slot in &mut self.stored {
                if slot.as_ref().is_some_and(|s| s.seen != self.seen) {
                    *slot = None;
                }
            }
        } else {
            for change in &self.changes {
                let entry = &entries[change.index as usize];
                if let Some(stored) = &self.stored[entry.item as usize] {
                    self.items[change.index as usize] = item(entry, stored, frame(entry.item), drawing.leaving(entry));
                }
            }
        }
        self.lift(drawing, layout.map_or(&[], Layout::lifts));
    }

    #[inline(never)]
    fn fading_shadow(&self, entry: &Entry, runs: Runs) -> Option<u32> {
        let stored = self.stored[entry.item as usize].as_deref().filter(|s| s.id == entry.id)?;
        if runs.iter().any(Running::fades_a_shadow) { stored.shadow_color() } else { None }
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

    pub fn looks(&self) -> Vec<Rc<Look>> {
        self.stored.iter().flatten().map(|s| s.look.clone()).collect()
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
