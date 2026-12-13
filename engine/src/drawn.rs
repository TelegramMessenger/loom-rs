use core::ptr;

use loom_page::drawing::{
    Align, CHANGE_ADDED, CHANGE_CONTENT, CHANGE_STYLE, Content, ControlKind, Drawing, Entry, Fit, GradientKind, Kind,
    LineEnd, LineJoin, Look, Truncation,
};
use loom_page::look::Font;

use crate::ffi::*;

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
    Path(LoomPath, Vec<LoomPathStep>, Vec<LoomPoint>),
    Control(LoomControl, Vec<LoomString>),
    Field(LoomFieldItem),
    Content(LoomContent),
    Scroll(LoomScroll),
}

struct Stored {
    id: u64,
    seen: u64,
    look: Look,
    style: Option<LoomStyle>,
    gradient: LoomGradient,
    stops: Vec<LoomStop>,
    border: LoomBorder,
    shadow: LoomShadow,
    matrix: [f64; 16],
    parts: Parts,
}

fn parts(look: &Look, width: f64, height: f64) -> Parts {
    match &look.content {
        Content::None => Parts::None,
        Content::Text(t) => {
            let runs = t
                .runs
                .iter()
                .map(|r| LoomRun {
                    text: string(&r.text),
                    image: string(&r.image),
                    image_size: point(r.image_size),
                    font: font(&r.font),
                    color: r.color,
                    flags: r.flags,
                })
                .collect();
            let text = LoomText {
                layout: t.layout,
                max_width: f64::INFINITY,
                runs: ptr::null(),
                run_count: t.runs.len(),
                align: match t.align {
                    Align::Start => LOOM_ALIGN_START,
                    Align::Center => LOOM_ALIGN_CENTER,
                    Align::End => LOOM_ALIGN_END,
                },
                truncation: match t.truncation {
                    Truncation::End => LOOM_TRUNCATE_END,
                    Truncation::Middle => LOOM_TRUNCATE_MIDDLE,
                    Truncation::Start => LOOM_TRUNCATE_START,
                },
                max_lines: t.max_lines,
                line_height: t.line_height,
            };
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
            Parts::Path(path, p.shape.steps.clone(), points)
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
                },
                look: string(&c.look),
                value: c.value,
                min: c.min,
                max: c.max,
                step: c.step,
                titles: ptr::null(),
                title_count: titles.len(),
                tint: c.tint,
            };
            Parts::Control(control, titles)
        }
        Content::Field(f) => Parts::Field(LoomFieldItem {
            text: string(&f.text),
            placeholder: string(&f.placeholder),
            look: string(&f.look),
            font: font(&f.font),
            color: f.color,
            max_lines: f.max_lines,
            max_length: f.max_length,
            secret: f.secret,
        }),
        Content::Content { name, tint } => Parts::Content(LoomContent { name: string(name), tint: *tint }),
        Content::Scroll(s) => Parts::Scroll(LoomScroll {
            flags: s.flags,
            min: 0.0,
            max: 0.0,
            ready_from: 0.0,
            ready_to: 0.0,
            bar_start: 0.0,
            bar_end: 0.0,
            look: string(&s.look),
        }),
    }
}

fn store(id: u64, look: &Look, width: f64, height: f64) -> Box<Stored> {
    let look = look.clone();
    let mut stored = Box::new(Stored {
        id,
        seen: 0,
        style: None,
        gradient: LoomGradient {
            kind: LOOM_GRADIENT_LINEAR,
            start: point((0.0, 0.0)),
            end: point((0.0, 0.0)),
            stops: ptr::null(),
            stop_count: 0,
        },
        stops: Vec::new(),
        border: LoomBorder { color: 0, left: 0.0, top: 0.0, right: 0.0, bottom: 0.0, dash: 0.0, gap: 0.0 },
        shadow: LoomShadow { color: 0, opacity: 0.0, radius: 0.0, x: 0.0, y: 0.0 },
        matrix: [0.0; 16],
        parts: parts(&look, width, height),
        look,
    });
    let s = &mut *stored;
    match &mut s.parts {
        Parts::Text(text, runs) => text.runs = runs.as_ptr(),
        Parts::Path(path, steps, points) => {
            path.steps = steps.as_ptr();
            path.points = points.as_ptr();
        }
        Parts::Control(control, titles) => control.titles = titles.as_ptr(),
        _ => {}
    }
    if let Some(style) = &s.look.style {
        if let Some(g) = &style.gradient {
            s.stops = g.stops.iter().map(|&(at, color)| LoomStop { at, color }).collect();
            s.gradient = LoomGradient {
                kind: match g.kind {
                    GradientKind::Linear => LOOM_GRADIENT_LINEAR,
                    GradientKind::Radial => LOOM_GRADIENT_RADIAL,
                    GradientKind::Conic => LOOM_GRADIENT_CONIC,
                },
                start: point(g.start),
                end: point(g.end),
                stops: s.stops.as_ptr(),
                stop_count: s.stops.len(),
            };
        }
        if let Some(b) = &style.border {
            let [left, top, right, bottom] = b.widths;
            s.border = LoomBorder { color: b.color, left, top, right, bottom, dash: b.dash, gap: b.gap };
        }
        if let Some(h) = &style.shadow {
            s.shadow = LoomShadow { color: h.color, opacity: h.opacity, radius: h.radius, x: h.x, y: h.y };
        }
        if let Some(m) = &style.matrix {
            s.matrix = *m;
        }
        s.style = Some(LoomStyle {
            opacity: style.opacity,
            fade: 1.0,
            anchor: point(style.anchor),
            offset: point(style.offset),
            shift: point((0.0, 0.0)),
            scale: point(style.scale),
            grow: point((1.0, 1.0)),
            tilt: point(style.tilt),
            rotation: style.rotation,
            perspective: style.perspective,
            matrix: if style.matrix.is_some() { s.matrix.as_ptr() } else { ptr::null() },
            background: style.background,
            gradient: if style.gradient.is_some() { &s.gradient } else { ptr::null() },
            material: string(&style.material),
            border: if style.border.is_some() { &s.border } else { ptr::null() },
            shadow: if style.shadow.is_some() { &s.shadow } else { ptr::null() },
            corners: style.corners_in(width, height),
            smooth_corners: style.smooth_corners,
            clips: style.clips,
            hides_back: style.hides_back,
            blur: style.blur,
        });
    }
    stored
}

fn item(entry: &Entry, stored: &Stored) -> LoomItem {
    let look = &stored.look;
    let as_ = match &stored.parts {
        Parts::None => LoomItemAs { text: ptr::null() },
        Parts::Text(t, _) => LoomItemAs { text: t },
        Parts::Image(i) => LoomItemAs { image: i },
        Parts::Path(p, _, _) => LoomItemAs { path: p },
        Parts::Control(c, _) => LoomItemAs { control: c },
        Parts::Field(f) => LoomItemAs { field: f },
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
        flags: look.flags,
        frame: LoomRect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
        name: string(&look.name),
        style: stored.style.as_ref().map_or(ptr::null(), |s| s),
        sticky: ptr::null(),
        animations: ptr::null(),
        animation_count: 0,
        as_,
    }
}

#[derive(Default)]
pub struct Drawn {
    stored: Vec<Option<Box<Stored>>>,
    items: Vec<LoomItem>,
    changes: Vec<LoomChange>,
    removed: Vec<u64>,
    seen: u64,
}

impl Drawn {
    pub fn update(&mut self, drawing: &Drawing) {
        self.changes.clear();
        self.removed.clear();
        self.removed.extend_from_slice(drawing.removed());
        let entries = drawing.entries();
        for &(at, what) in drawing.changes() {
            let entry = &entries[at as usize];
            if what & (CHANGE_ADDED | CHANGE_STYLE | CHANGE_CONTENT) != 0 {
                let at = entry.item as usize;
                if self.stored.len() <= at {
                    self.stored.resize_with(at + 1, || None);
                }
                self.stored[at] = Some(store(entry.id, drawing.look(entry), 0.0, 0.0));
            }
            self.changes.push(LoomChange { index: at, what });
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
                    *slot = Some(store(entry.id, drawing.look(entry), 0.0, 0.0));
                }
                let stored = slot.as_mut().unwrap_or_else(|| unreachable!());
                stored.seen = self.seen;
                self.items.push(item(entry, stored));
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
                    self.items[change.index as usize] = item(entry, stored);
                }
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
