use std::cell::RefCell;
use std::rc::Rc;

use crate::document::{Document, NodeKind, PropKey, PropValue};
use crate::drawing::{
    Content, Drawing, IS_DISABLED, Kind, RUN_LINK, RUN_SPOILER, RUN_STARTS_LINK, SCROLL_ACROSS, SCROLL_PAGES, Style,
};
use crate::host::Host;
use crate::items::{Items, NO_ITEM, Name};
use crate::layout::{Layout, number};
use crate::motion::Animations;
use crate::value::Value;

pub const MOVE: u32 = 0;
pub const DOWN: u32 = 1;
pub const UP: u32 = 2;
pub const WHEEL: u32 = 3;
pub const LEAVE: u32 = 4;
pub const CANCEL: u32 = 5;
pub const MAGNIFY: u32 = 6;
pub const ROTATE: u32 = 7;

pub const MOUSE: u32 = 0;
pub const TOUCH: u32 = 1;
pub const PEN: u32 = 2;

pub const LEFT: u32 = 0;
pub const RIGHT: u32 = 1;

pub const SHIFT: u32 = 1;
pub const CONTROL: u32 = 2;
pub const ALT: u32 = 4;
pub const COMMAND: u32 = 8;

pub const PHASE_NONE: u32 = 0;
pub const PHASE_BEGAN: u32 = 1;
pub const PHASE_CHANGED: u32 = 2;
pub const PHASE_ENDED: u32 = 3;
pub const PHASE_CANCELLED: u32 = 4;

pub const USED: u32 = 1;
pub const KEEPS: u32 = 2;
pub const KEEPS_ACROSS: u32 = 4;
pub const KEEPS_DOWN: u32 = 8;
pub const FOCUSES: u32 = 16;

pub const CURSOR_ARROW: u32 = 0;
pub const CURSOR_HAND: u32 = 1;
pub const CURSOR_TEXT: u32 = 2;
pub const CURSOR_RESIZE_X: u32 = 3;
pub const CURSOR_RESIZE_Y: u32 = 4;

pub const LONG_PRESS: f64 = 0.35;
pub const LONG_PRESS_SLOP: f64 = 2.0;
pub const TOUCH_SLOP: f64 = 10.0;
pub const DRAG_START: f64 = 3.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    pub action: u32,
    pub kind: u32,
    pub id: u32,
    pub button: u32,
    pub modifiers: u32,
    pub clicks: u32,
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub phase: u32,
    pub momentum: bool,
    pub precise: bool,
    pub taken: bool,
    pub amount: f64,
    pub time: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contact {
    pub kind: u32,
    pub id: u32,
}

impl Pointer {
    pub fn contact(&self) -> Contact {
        Contact { kind: self.kind, id: self.id }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointerResult {
    pub flags: u32,
    pub item: u64,
    pub scroll: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub entry: u32,
    pub item: u32,
    pub id: u64,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub item: u32,
    pub id: u64,
}

pub struct HeldMenu {
    hit: Hit,
    press: Pointer,
    due: f64,
    from: (f64, f64),
}

impl HeldMenu {
    fn action(&self, scene: &Scene) -> Option<u32> {
        let Hit { item, id, .. } = self.hit;
        let opens = is_shown(scene, Target { item, id }) && !disabled(scene, item);
        if opens { action(scene, item, PropKey::OnMenu) } else { None }
    }

    pub fn open(&self, scene: &Scene, runs: &mut Vec<Run>) {
        if let Some(a) = self.action(scene) {
            let args = point(scene, PropKey::MenuPoint, self.hit, &self.press);
            runs.push(Run { action: a, item: self.hit.item, args, held: None });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lifting {
    pub row: Target,
    pub pointer: Contact,
    pub y: f64,
    pub now: f64,
    pub waited: bool,
    pub holds: bool,
}

pub struct Run {
    pub action: u32,
    pub item: u32,
    pub args: Vec<Value>,
    pub held: Option<Heard>,
}

pub struct Heard {
    pub action: u32,
    pub item: u32,
    pub scope: Vec<Value>,
    pub(crate) inside: Option<Name>,
}

impl Heard {
    pub fn of(items: &Items, action: u32, item: u32) -> Heard {
        Heard { action, item, scope: items.scope(item).to_vec(), inside: items.hold_instance(item) }
    }
}

pub struct Scene<'a> {
    pub document: &'a Document,
    pub items: &'a Items,
    pub drawing: &'a Drawing,
    pub layout: &'a Layout,
    pub host: RefCell<&'a mut dyn Host>,
    pub motion: &'a Animations,
    pub now: f64,
}

#[derive(Clone, Copy)]
struct Track {
    id: u64,
    across: bool,
    at: f64,
    before: f64,
}

struct Step {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    style: Option<Style>,
    scrolled: (f64, f64),
}

enum Visit {
    Enter(u32, f64, f64),
    Leave(Hit, f64, f64, usize),
}

#[derive(Default)]
pub struct Finder {
    stack: Vec<Visit>,
    tracks: Vec<Track>,
}

impl Finder {
    pub fn hits(&mut self, scene: &Scene, x: f64, y: f64, out: &mut Vec<Hit>) {
        out.clear();
        self.stack.clear();
        self.tracks.clear();
        if x.is_finite() && y.is_finite() && !scene.drawing.entries().is_empty() {
            self.visit(scene, x, y, out);
        }
    }

    pub fn place(&mut self, scene: &Scene, target: u32) -> Option<[(f64, f64); 4]> {
        let entries = scene.drawing.entries();
        let mut chain = Vec::new();
        let mut at = target;
        while at != u32::MAX {
            chain.push(at);
            at = entries.get(at as usize)?.parent;
        }
        self.tracks.clear();
        let mut steps: Vec<Step> = Vec::with_capacity(chain.len());
        for &e in chain.iter().rev() {
            let entry = &entries[e as usize];
            let (x, y, w, h) = self.frame(scene, e);
            let look = scene.drawing.look(entry);
            let mut scrolled = (0.0, 0.0);
            for t in &mut self.tracks {
                t.before += if t.across { x } else { y };
            }
            if let Content::Scroll(s) = &look.content {
                let across = s.flags & SCROLL_ACROSS != 0;
                let at = scene.layout.position_on_screen(entry.item).unwrap_or(0.0);
                scrolled = if across { (at, 0.0) } else { (0.0, at) };
                self.tracks.push(Track { id: entry.id, across, at, before: 0.0 });
            }
            let style = scene.motion.style_at(entry.item, look.style.as_deref(), scene.now);
            steps.push(Step { x, y, w, h, style: style.or_else(|| look.style.as_deref().cloned()), scrolled });
        }
        let last = steps.last()?;
        let mut corners = [(0.0, 0.0), (last.w, 0.0), (last.w, last.h), (0.0, last.h)];
        for k in (0..steps.len()).rev() {
            let s = &steps[k];
            for c in &mut corners {
                let (x, y) = forward(s.style.as_ref(), c.0, c.1, s.w, s.h);
                *c = (x + s.x, y + s.y);
            }
            if k > 0 {
                let (sx, sy) = steps[k - 1].scrolled;
                for c in &mut corners {
                    *c = (c.0 - sx, c.1 - sy);
                }
            }
        }
        Some(corners)
    }

    fn frame(&self, scene: &Scene, e: u32) -> (f64, f64, f64, f64) {
        let entry = &scene.drawing.entries()[e as usize];
        let f = scene.motion.frame_at(entry.item, scene.layout.frame_on_screen(entry.item), scene.now);
        let (mut fx, mut fy) = (f.x, f.y);
        if let Some(st) = scene.layout.sticky_on_screen(entry.item)
            && let Some(t) = self.tracks.iter().rev().find(|t| t.id == st.scroll)
        {
            let edge = t.at - t.before + st.inset;
            if t.across {
                fx = fx.max(edge).min(st.limit);
            } else {
                fy = fy.max(edge).min(st.limit);
            }
        }
        (fx, fy, f.width, f.height)
    }

    fn visit(&mut self, scene: &Scene, x: f64, y: f64, out: &mut Vec<Hit>) {
        let entries = scene.drawing.entries();
        let mut stack = std::mem::take(&mut self.stack);
        stack.push(Visit::Enter(0, x, y));
        while let Some(step) = stack.pop() {
            let (e, px, py) = match step {
                Visit::Enter(e, px, py) => (e, px, py),
                Visit::Leave(hit, fx, fy, mark) => {
                    self.tracks.truncate(mark);
                    for t in &mut self.tracks {
                        t.before -= if t.across { fx } else { fy };
                    }
                    out.push(hit);
                    continue;
                }
            };
            let entry = entries[e as usize];
            if scene.drawing.leaving(&entry) {
                continue;
            }
            let (fx, fy, w, h) = self.frame(scene, e);
            let look = scene.drawing.look(&entry);
            let moved = scene.motion.style_at(entry.item, look.style.as_deref(), scene.now);
            let Some((lx, ly)) = inverse(moved.as_ref().or(look.style.as_deref()), px - fx, py - fy, w, h) else {
                continue;
            };
            if !(lx >= 0.0 && ly >= 0.0 && lx <= w && ly <= h) {
                continue;
            }
            let (mut cx, mut cy) = (lx, ly);
            for t in &mut self.tracks {
                t.before += if t.across { fx } else { fy };
            }
            let mark = self.tracks.len();
            if let Content::Scroll(s) = &look.content {
                let across = s.flags & SCROLL_ACROSS != 0;
                let at = scene.layout.position_on_screen(entry.item).unwrap_or(0.0);
                if across {
                    cx += at;
                } else {
                    cy += at;
                }
                self.tracks.push(Track { id: entry.id, across, at, before: 0.0 });
            }
            let hit = Hit { entry: e, item: entry.item, id: entry.id, x: lx, y: ly };
            stack.push(Visit::Leave(hit, fx, fy, mark));
            let mut stays = false;
            for above in [false, true] {
                if above && !stays {
                    break;
                }
                let mut c = e + 1;
                while c < entry.end {
                    let child = &entries[c as usize];
                    if scene.layout.sticky_on_screen(child.item).is_some() == above {
                        stack.push(Visit::Enter(c, cx, cy));
                    } else {
                        stays = true;
                    }
                    c = child.end;
                }
            }
        }
        self.stack = stack;
    }
}

fn linear(style: &Style) -> [f64; 4] {
    let mut m = [1.0, 0.0, 0.0, 1.0];
    if let Some(t) = &style.matrix {
        m = [t[0], t[1], t[4], t[5]];
    }
    let (sin, cos) = style.rotation.to_radians().sin_cos();
    let r = [cos, sin, -sin, cos];
    m = [m[0] * r[0] + m[1] * r[2], m[0] * r[1] + m[1] * r[3], m[2] * r[0] + m[3] * r[2], m[2] * r[1] + m[3] * r[3]];
    let (sx, sy) = (style.scale.0 * style.grow.0, style.scale.1 * style.grow.1);
    [m[0] * sx, m[1] * sy, m[2] * sx, m[3] * sy]
}

fn moved(style: &Style) -> (f64, f64) {
    let (mx, my) = style.matrix.as_deref().map_or((0.0, 0.0), |t| (t[12], t[13]));
    let (sin, cos) = style.rotation.to_radians().sin_cos();
    let (rx, ry) = (mx * cos - my * sin, mx * sin + my * cos);
    let (sx, sy) = (style.scale.0 * style.grow.0, style.scale.1 * style.grow.1);
    (rx * sx + style.offset.0 + style.shift.0, ry * sy + style.offset.1 + style.shift.1)
}

pub fn forward(style: Option<&Style>, x: f64, y: f64, w: f64, h: f64) -> (f64, f64) {
    let Some(style) = style else { return (x, y) };
    let x = if style.mirrored { w - x } else { x };
    let (ax, ay) = (style.anchor.0 * w, style.anchor.1 * h);
    let m = linear(style);
    let (vx, vy) = (x - ax, y - ay);
    let (tx, ty) = moved(style);
    (ax + vx * m[0] + vy * m[2] + tx, ay + vx * m[1] + vy * m[3] + ty)
}

pub fn inverse(style: Option<&Style>, x: f64, y: f64, w: f64, h: f64) -> Option<(f64, f64)> {
    let Some(style) = style else { return Some((x, y)) };
    let (ax, ay) = (style.anchor.0 * w, style.anchor.1 * h);
    let m = linear(style);
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-12 || !det.is_finite() {
        return None;
    }
    let (tx, ty) = moved(style);
    let (ux, uy) = (x - ax - tx, y - ay - ty);
    let vx = (ux * m[3] - uy * m[2]) / det;
    let vy = (uy * m[0] - ux * m[1]) / det;
    Some((if style.mirrored { w - ax - vx } else { ax + vx }, ay + vy))
}

pub(crate) fn action_of(document: &Document, items: &Items, item: u32, key: PropKey) -> Option<u32> {
    match document.nodes[items.node(item) as usize].prop(key) {
        Some(PropValue::Action(a)) => Some(*a as u32),
        _ => None,
    }
}

fn action(scene: &Scene, item: u32, key: PropKey) -> Option<u32> {
    action_of(scene.document, scene.items, item, key)
}

fn flag(scene: &Scene, item: u32, key: PropKey) -> bool {
    scene.items.value_of(scene.document, item, key).is_some_and(|v| v.is_truthy())
}

fn disabled(scene: &Scene, item: u32) -> bool {
    scene.drawing.look_of(item).is_some_and(|l| l.flags & IS_DISABLED != 0)
}

fn around(scene: &Scene, item: u32) -> Option<u32> {
    let mut outer = item;
    while outer != NO_ITEM && scene.drawing.look_of(outer).is_none() {
        outer = scene.items.parent(outer);
    }
    (outer != NO_ITEM).then_some(outer)
}

fn is_movable_row(scene: &Scene, item: u32) -> bool {
    let parent = scene.items.parent(item);
    scene.items.is_row(item)
        && parent != NO_ITEM
        && scene.document.nodes[scene.items.node(parent) as usize].prop(PropKey::OnMove).is_some()
}

fn movable_row(scene: &Scene, item: u32) -> Option<u32> {
    let mut at = item;
    while at != NO_ITEM && !is_movable_row(scene, at) {
        at = scene.items.parent(at);
    }
    (at != NO_ITEM).then_some(at)
}

fn has_handle(scene: &Scene, row: u32) -> bool {
    let mut inside = vec![row];
    while let Some(item) = inside.pop() {
        if flag(scene, item, PropKey::MoveHandle) {
            return true;
        }
        inside.extend(scene.items.children(item).iter().copied().filter(|&c| !is_movable_row(scene, c)));
    }
    false
}

fn kind(scene: &Scene, item: u32) -> Option<Kind> {
    scene.drawing.look_of(item).map(|l| l.kind)
}

fn live(scene: &Scene, t: Target) -> bool {
    scene.items.has(t.item)
        && scene.items.id(t.item) == t.id
        && scene.drawing.look_of(t.item).is_some()
        && !scene.drawing.is_gone(t.item)
}

fn is_shown(scene: &Scene, t: Target) -> bool {
    let at = scene.drawing.position(t.item, t.id);
    at.and_then(|at| scene.drawing.entries().get(at as usize)).is_some_and(|e| !scene.drawing.leaving(e))
}

pub(crate) fn only_shows(document: &Document, items: &Items, item: u32) -> bool {
    let node = &document.nodes[items.node(item) as usize];
    let acts = [PropKey::OnTap, PropKey::OnLongPress, PropKey::OnChange].iter();
    (node.kind.flips() || matches!(node.kind, NodeKind::Progress | NodeKind::Spinner))
        && !matches!(node.prop(PropKey::Binding), Some(PropValue::Binding(_)))
        && !acts.copied().any(|key| action_of(document, items, item, key).is_some())
}

fn interactive(scene: &Scene, item: u32) -> bool {
    (matches!(kind(scene, item), Some(Kind::Control | Kind::Field)) && !only_shows(scene.document, scene.items, item))
        || (!disabled(scene, item)
            && (action(scene, item, PropKey::OnTap).is_some() || action(scene, item, PropKey::OnLongPress).is_some()))
}

fn hoverable(scene: &Scene, item: u32) -> bool {
    !disabled(scene, item)
        && ([PropKey::HoverColor, PropKey::HoverBorder]
            .iter()
            .any(|&key| scene.items.value_of(scene.document, item, key).is_some())
            || interactive(scene, item))
}

fn handles(scene: &Scene, item: u32, key: PropKey) -> bool {
    !disabled(scene, item) && action(scene, item, key).is_some()
}

fn control(scene: &Scene, item: u32, scroll_only: bool) -> bool {
    match kind(scene, item) {
        Some(Kind::Scroll) => true,
        _ if scroll_only => false,
        Some(Kind::Field) => true,
        _ => interactive(scene, item) || action(scene, item, PropKey::OnPress).is_some(),
    }
}

fn cursor_named(name: &str) -> u32 {
    match name {
        "pointingHand" | "pointer" => CURSOR_HAND,
        "iBeam" | "text" | "iBeamVertical" => CURSOR_TEXT,
        "resizeLeftRight" | "resizeLeft" | "resizeRight" => CURSOR_RESIZE_X,
        "resizeUpDown" | "resizeUp" | "resizeDown" => CURSOR_RESIZE_Y,
        _ => CURSOR_ARROW,
    }
}

fn modifier_names(modifiers: u32) -> Value {
    let mut names = Vec::new();
    for (bit, name) in [(SHIFT, "shift"), (CONTROL, "ctrl"), (ALT, "option"), (COMMAND, "cmd")] {
        if modifiers & bit != 0 {
            names.push(Value::String(name.into()));
        }
    }
    Value::list(names)
}

fn point(scene: &Scene, key: PropKey, hit: Hit, p: &Pointer) -> Vec<Value> {
    if !flag(scene, hit.item, key) {
        return Vec::new();
    }
    vec![number(logical(scene, hit.item, hit.x)), number(hit.y), number(p.x), number(p.y), modifier_names(p.modifiers)]
}

pub(crate) fn logical(scene: &Scene, item: u32, x: f64) -> f64 {
    if scene.layout.right_to_left(item) { scene.layout.frame_on_screen(item).width - x } else { x }
}

fn forward_of(scene: &Scene, item: u32, dx: f64) -> f64 {
    if scene.layout.right_to_left(item) { -dx } else { dx }
}

fn end_press(scene: &Scene, press: Option<(Target, f64, f64)>, runs: &mut Vec<Run>) {
    if let Some((t, x, y)) = press
        && live(scene, t)
        && let Some(a) = action(scene, t.item, PropKey::OnPress)
    {
        let args = vec![Value::Bool(false), number(x), number(y)];
        runs.push(Run { action: a, item: t.item, args, held: None });
    }
}

fn phase_name(phase: u32) -> &'static str {
    match phase {
        PHASE_BEGAN => "began",
        PHASE_CHANGED => "changed",
        PHASE_ENDED => "ended",
        PHASE_CANCELLED => "cancelled",
        _ => "",
    }
}

struct Press {
    pointer: Contact,
    x: f64,
    y: f64,
    tap: Option<Target>,
    inside: bool,
    drag: Option<(Target, f64, f64)>,
    dragging: bool,
    press: Option<(Target, f64, f64)>,
    link: Option<(Target, u32)>,
    spoiler: Option<Target>,
    long: Option<(Target, f64)>,
    menu: Option<Box<HeldMenu>>,
    held: bool,
    opened: bool,
    lift: Option<(Target, Option<f64>)>,
    now: (f64, f64),
}

impl Press {
    fn stop_waiting(&mut self) {
        self.long = None;
        self.menu = None;
        self.lift.take_if(|(_, due)| due.is_some());
    }
}

struct Hovered {
    target: Target,
    heard: Heard,
    place: Option<(f64, f64)>,
}

fn place_in(scene: &Scene, hit: &Hit) -> (f64, f64) {
    (logical(scene, hit.item, hit.x), hit.y)
}

fn hovering(inside: bool, place: Option<(f64, f64)>) -> Vec<Value> {
    match place {
        Some((x, y)) => vec![Value::Bool(inside), number(x), number(y)],
        None => vec![Value::Bool(inside)],
    }
}

#[derive(Default)]
pub struct Pointing {
    finder: Finder,
    hits: Vec<Hit>,
    found: Vec<Hit>,
    at: Option<(f64, f64)>,
    press: Option<Press>,
    menu_press: Option<u32>,
    acting: Option<[u32; 2]>,
    held_menu: Option<Box<HeldMenu>>,
    hovered: Vec<Hovered>,
    now: Vec<Hit>,
    lit: Option<Target>,
    pressed: Option<Target>,
    wheel: Option<Target>,
    coasting: bool,
    restyled: Vec<Target>,
    cursor: u32,
    tooltip: Option<(u64, Rc<str>)>,
    unhandled: Option<Rc<str>>,
    reveals: Vec<Target>,
    pinch: Option<Option<Target>>,
    turn: Option<Option<Target>>,
    hold_time: f64,
    drag_distance: f64,
    hover_keeps_press: bool,
    hover_includes_parents: bool,
    lit_all: Vec<Target>,
    lit_next: Vec<Target>,
    lifting: Option<Lifting>,
    lifted: bool,
    moves_rows: bool,
    has_handles: bool,
    kept: Option<Contact>,
    kept_told: Option<Contact>,
}

impl Pointing {
    pub fn over(moves_rows: bool, has_handles: bool) -> Pointing {
        Pointing { moves_rows, has_handles, ..Pointing::default() }
    }

    pub fn set_gestures(
        &mut self,
        hold_time: f64,
        drag_distance: f64,
        hover_keeps_press: bool,
        hover_includes_parents: bool,
    ) {
        self.hold_time = hold_time;
        self.drag_distance = drag_distance;
        self.hover_keeps_press = hover_keeps_press;
        self.hover_includes_parents = hover_includes_parents;
    }

    fn hold_time(&self) -> f64 {
        if self.hold_time > 0.0 { self.hold_time } else { LONG_PRESS }
    }

    fn drag_distance(&self) -> f64 {
        if self.drag_distance > 0.0 { self.drag_distance } else { DRAG_START }
    }

    pub fn next(&self) -> f64 {
        let Some(press) = &self.press else { return f64::INFINITY };
        let menu = press.menu.as_ref().map(|m| m.due);
        [press.long.map(|(_, due)| due), self.lift_due(), menu].into_iter().flatten().fold(f64::INFINITY, f64::min)
    }

    pub fn lift_due(&self) -> Option<f64> {
        self.press.as_ref()?.lift?.1
    }

    pub fn lift_candidate(&self) -> Option<Target> {
        self.press.as_ref()?.lift.map(|(row, _)| row)
    }

    pub fn refuse_lift(&mut self) {
        if let Some(press) = &mut self.press {
            press.lift = None;
        }
    }

    pub fn take_lifting(&mut self) -> Option<Lifting> {
        self.lifting.take()
    }

    pub fn keep(&mut self, pointer: Contact) {
        self.kept = Some(pointer);
    }

    pub fn kept(&self) -> Option<u32> {
        self.kept.map(|c| c.id)
    }

    pub fn owes_kept(&self) -> bool {
        self.kept != self.kept_told
    }

    pub fn tell_kept(&mut self) {
        self.kept_told = self.kept;
    }

    pub fn keep_as(&mut self, old: &Pointing) {
        self.kept = old.kept;
        self.kept_told = old.kept_told;
    }

    pub fn let_go(&mut self, p: &Pointer) {
        let ends = p.action == CANCEL || p.button == LEFT && matches!(p.action, DOWN | UP);
        self.kept.take_if(|kept| ends && *kept == p.contact());
    }

    pub fn holds_menu(&self) -> bool {
        self.held_menu.is_some()
    }

    pub fn take_held_menu(&mut self) -> Option<Box<HeldMenu>> {
        self.held_menu.take()
    }

    pub fn follow(&mut self, p: &Pointer) {
        let distance = self.drag_distance();
        self.held_menu.take_if(|m| (p.x - m.from.0).hypot(p.y - m.from.1) >= distance);
        match p.action {
            UP | CANCEL if p.kind != MOUSE => {
                self.at = None;
                self.hits.clear();
            }
            MOVE | UP => self.at = Some((p.x, p.y)),
            LEAVE => self.at = None,
            _ => {}
        }
    }

    pub fn set_lifted(&mut self, lifted: bool) {
        self.lifted = lifted;
    }

    pub fn cursor(&self) -> u32 {
        self.cursor
    }

    pub fn tooltip(&self) -> Option<&(u64, Rc<str>)> {
        self.tooltip.as_ref()
    }

    pub fn lit(&self) -> Option<Target> {
        self.lit
    }

    pub fn lit_all(&self) -> &[Target] {
        &self.lit_all
    }

    pub fn pressed(&self) -> Option<Target> {
        self.pressed
    }

    pub fn restyled(&mut self) -> Vec<Target> {
        std::mem::take(&mut self.restyled)
    }

    pub fn needs_restyle(&self) -> bool {
        !self.restyled.is_empty() || !self.reveals.is_empty()
    }

    pub fn reveals(&mut self) -> Vec<Target> {
        std::mem::take(&mut self.reveals)
    }

    pub fn find(&mut self, scene: &Scene, x: f64, y: f64) -> Option<u64> {
        let mut found = std::mem::take(&mut self.found);
        self.finder.hits(scene, x, y, &mut found);
        let id = found.first().map(|h| h.id);
        self.found = found;
        id
    }

    pub fn corners(&mut self, scene: &Scene, id: u64) -> Option<[(f64, f64); 4]> {
        let e = scene.drawing.entries().iter().position(|e| e.id == id)?;
        self.finder.place(scene, e as u32)
    }

    pub fn hit_on(&self, id: u64) -> Option<Hit> {
        self.hits.iter().find(|h| h.id == id).copied()
    }

    pub fn acting(&self) -> Option<[u32; 2]> {
        self.acting
    }

    fn act_on(&mut self, t: Target) {
        if let (Some(hit), Some(acting)) = (self.hit_of(t), &mut self.acting) {
            acting[0] = hit.entry;
        }
    }

    fn acting_at(&self, scene: &Scene) -> Option<[u32; 2]> {
        let top = self.hits.first()?.entry;
        let acts = self.first(|h| interactive(scene, h.item)).map_or(top, |h| h.entry);
        let holds_top = (acts..scene.drawing.entries()[acts as usize].end).contains(&top);
        Some([if holds_top { top } else { acts }, top])
    }

    pub fn is_dragging(&self) -> bool {
        self.press.as_ref().is_some_and(|p| p.dragging)
    }

    pub fn is_held(&self) -> bool {
        self.press.as_ref().is_some_and(|p| p.held)
    }

    pub fn pressed_link(&self) -> Option<(Target, u32)> {
        self.press.as_ref().and_then(|p| p.link)
    }

    fn focuses(&self, scene: &Scene) -> bool {
        let says = |h: &Hit| {
            let takes = scene.items.value_of(scene.document, h.item, PropKey::TakesFocus);
            takes.filter(|v| !v.is_null()).map(|v| v.is_truthy())
        };
        let top = self.first(|h| says(h) == Some(false) || control(scene, h.item, false));
        let app_s = |h: &Hit| match kind(scene, h.item) {
            Some(Kind::Field) => true,
            Some(Kind::Content) => {
                says(h) == Some(true) || scene.items.is_truthy(scene.document, h.item, PropKey::Focusable)
            }
            _ => false,
        };
        !self.hits.is_empty() && !self.hits.first().is_some_and(app_s) && top.is_none_or(|h| says(&h) != Some(false))
    }

    pub fn take_link(&mut self) -> Option<Rc<str>> {
        self.unhandled.take()
    }

    fn spoiler_at(&self, scene: &Scene) -> Option<Target> {
        let h = self.hits.iter().find(|h| matches!(kind(scene, h.item), Some(Kind::Text)))?;
        let Content::Text(text) = &scene.drawing.look_of(h.item)?.content else { return None };
        if !text.runs.iter().any(|r| r.flags & RUN_SPOILER != 0) || disabled(scene, h.item) {
            return None;
        }
        let reveals = scene.items.value_of(scene.document, h.item, PropKey::RevealsSpoilers);
        if reveals.is_some_and(|v| !v.is_null() && !v.is_truthy()) {
            return None;
        }
        let f = scene.layout.frame_on_screen(h.item);
        let within = scene.layout.text_box(h.item);
        let run = scene.host.borrow_mut().text_at(text, within, (f.width, f.height), (h.x, h.y))?;
        text.runs.get(run as usize).filter(|r| r.flags & RUN_SPOILER != 0)?;
        Some(Target { item: h.item, id: h.id })
    }

    fn link_at(&self, scene: &Scene) -> Option<(Target, u32, Rc<str>)> {
        let h = self.hits.iter().find(|h| matches!(kind(scene, h.item), Some(Kind::Text)))?;
        let Content::Text(text) = &scene.drawing.look_of(h.item)?.content else { return None };
        if !text.runs.iter().any(|r| r.flags & RUN_LINK != 0) || disabled(scene, h.item) {
            return None;
        }
        let f = scene.layout.frame_on_screen(h.item);
        let within = scene.layout.text_box(h.item);
        let run = scene.host.borrow_mut().text_at(text, within, (f.width, f.height), (h.x, h.y))?;
        let r = text.runs.get(run as usize).filter(|r| r.flags & RUN_LINK != 0)?;
        let start = text.runs[..=run as usize].iter().rposition(|r| r.flags & RUN_STARTS_LINK != 0)?;
        Some((Target { item: h.item, id: h.id }, start as u32, r.link.clone()))
    }

    fn row_under(&self, scene: &Scene) -> Option<Target> {
        let items = scene.items;
        let mut at = self.hits.first()?.item;
        while at != NO_ITEM {
            let parent = items.parent(at);
            if is_movable_row(scene, at)
                && scene.layout.stacks_down(parent)
                && !around(scene, parent).is_some_and(|stack| disabled(scene, stack))
            {
                return Some(Target { item: at, id: items.id(at) });
            }
            at = parent;
        }
        None
    }

    fn is_on_handle(&self, scene: &Scene, row: u32) -> bool {
        self.hits.iter().any(|h| flag(scene, h.item, PropKey::MoveHandle) && movable_row(scene, h.item) == Some(row))
    }

    fn first(&self, test: impl Fn(&Hit) -> bool) -> Option<Hit> {
        self.hits.iter().copied().find(|h| test(h))
    }

    fn handler(&self, scene: &Scene, key: PropKey, scroll_only: bool) -> Option<Hit> {
        let h = self.first(|h| handles(scene, h.item, key))?;
        if !flag(scene, h.item, PropKey::YieldsToControls) {
            return Some(h);
        }
        let end = scene.drawing.entries()[h.entry as usize].end;
        let within = |o: &Hit| o.entry >= h.entry && o.entry < end;
        let top = self.first(|o| within(o) || control(scene, o.item, scroll_only))?;
        within(&top).then_some(h)
    }

    fn gesture(&mut self, scene: &Scene, p: &Pointer, runs: &mut Vec<Run>, result: &mut PointerResult) {
        let key = if p.action == MAGNIFY { PropKey::OnMagnify } else { PropKey::OnRotate };
        let ended = p.phase == PHASE_ENDED || p.phase == PHASE_CANCELLED;
        let latched = if p.action == MAGNIFY { self.pinch } else { self.turn };
        let target = match latched {
            Some(t) if ended || p.phase != PHASE_BEGAN => t,
            _ if ended => None,
            _ => {
                if let Some(press) = self.press.as_mut().filter(|press| press.pointer.kind != MOUSE) {
                    press.stop_waiting();
                }
                self.handler(scene, key, false).map(|h| Target { item: h.item, id: h.id })
            }
        };
        let latched = (!ended).then_some(target);
        if p.action == MAGNIFY {
            self.pinch = latched;
        } else {
            self.turn = latched;
        }
        let Some(t) = target.filter(|&t| live(scene, t)) else { return };
        let Some(a) = action(scene, t.item, key) else { return };
        let (x, y) = match self.hit_of(t) {
            Some(h) => (h.x, h.y),
            None => {
                scene.drawing.position(t.item, t.id).and_then(|e| self.finder.place(scene, e)).map_or((0.0, 0.0), |c| {
                    let across = if scene.drawing.mirrored(t.item) { c[0].0 - p.x } else { p.x - c[0].0 };
                    (across, p.y - c[0].1)
                })
            }
        };
        let x = logical(scene, t.item, x);
        let args =
            vec![number(p.amount), Value::Bool(ended), number(x), number(y), Value::Bool(p.phase == PHASE_CANCELLED)];
        runs.push(Run { action: a, item: t.item, args, held: None });
        result.flags |= USED;
    }

    fn hit_of(&self, t: Target) -> Option<Hit> {
        self.hits.iter().copied().find(|h| h.item == t.item && h.id == t.id)
    }

    fn set_lit(&mut self, scene: &Scene, t: Option<Target>) {
        let mut all = std::mem::take(&mut self.lit_next);
        all.clear();
        if let Some(t) = t {
            all.push(t);
            if self.hover_includes_parents {
                let entries = scene.drawing.entries();
                let entry = self
                    .hit_of(t)
                    .map(|h| h.entry as usize)
                    .or_else(|| entries.iter().position(|e| e.item == t.item && e.id == t.id));
                let mut parent = entry.map_or(NO_ITEM, |e| entries[e].parent);
                while let Some(e) = entries.get(parent as usize) {
                    if hoverable(scene, e.item) {
                        all.push(Target { item: e.item, id: e.id });
                    }
                    parent = e.parent;
                }
            }
        }
        if self.lit_all != all {
            self.restyled.extend(self.lit_all.iter().copied());
            self.restyled.extend(all.iter().copied());
            std::mem::swap(&mut self.lit_all, &mut all);
        }
        self.lit_next = all;
        self.lit = t;
    }

    fn set_pressed(&mut self, t: Option<Target>) {
        if self.pressed != t {
            self.restyled.extend(self.pressed);
            self.restyled.extend(t);
            self.pressed = t;
        }
    }

    pub fn event(&mut self, scene: &Scene, p: &Pointer, runs: &mut Vec<Run>) -> PointerResult {
        let mut hits = std::mem::take(&mut self.hits);
        self.finder.hits(scene, p.x, p.y, &mut hits);
        self.hits = hits;
        let mut result = PointerResult { item: self.hits.first().map_or(0, |h| h.id), ..PointerResult::default() };
        match p.action {
            LEAVE => {
                self.at = None;
                self.hits.clear();
                result.item = 0;
                self.hover(scene, runs);
            }
            MOVE => {
                self.at = Some((p.x, p.y));
                self.hover(scene, runs);
                self.track(scene, p, runs, &mut result);
            }
            DOWN => {
                self.at = Some((p.x, p.y));
                self.acting = self.acting_at(scene);
                self.hover(scene, runs);
                if p.button == RIGHT {
                    self.menu_press = Some(p.id);
                } else if p.button == LEFT {
                    self.down(scene, p, runs, &mut result);
                }
                if self.focuses(scene) {
                    result.flags |= FOCUSES;
                }
                if p.kind != MOUSE {
                    result.scroll = self.scroll_under(scene, None);
                    if self.swiped(scene).is_some() {
                        result.flags |= KEEPS_ACROSS;
                    }
                }
            }
            UP => {
                self.at = Some((p.x, p.y));
                self.acting = self.acting_at(scene);
                if p.button == RIGHT && self.menu_press.take_if(|id| *id == p.id).is_some() {
                    self.menu(scene, p, runs, &mut result);
                }
                self.up(scene, p, runs, &mut result);
                if p.kind != MOUSE {
                    self.at = None;
                    self.hits.clear();
                }
                self.hover(scene, runs);
            }
            MAGNIFY | ROTATE => self.gesture(scene, p, runs, &mut result),
            CANCEL => {
                self.menu_press.take_if(|id| *id == p.id);
                if self.press.as_ref().is_some_and(|press| press.pointer.id == p.id) {
                    self.cancel(scene, runs);
                }
                if p.kind != MOUSE {
                    self.at = None;
                    self.hits.clear();
                }
                self.hover(scene, runs);
            }
            WHEEL => {
                self.at = Some((p.x, p.y));
                self.wheel(scene, p, runs, &mut result);
            }
            _ => {}
        }
        if !self.lifted {
            self.look(scene);
        }
        result
    }

    pub fn recheck(&mut self, scene: &Scene, runs: &mut Vec<Run>) {
        if self.lifted {
            return;
        }
        let Some((x, y)) = self.at else {
            self.hits.clear();
            if !self.hovered.is_empty() {
                self.hover(scene, runs);
            }
            self.look(scene);
            return;
        };
        let mut hits = std::mem::take(&mut self.hits);
        self.finder.hits(scene, x, y, &mut hits);
        self.hits = hits;
        self.hover(scene, runs);
        if let Some(press) = &mut self.press
            && press.tap.is_some_and(|t| !live(scene, t))
        {
            press.tap = None;
        }
        self.look(scene);
    }

    fn look(&mut self, scene: &Scene) {
        let hand = self.spoiler_at(scene).is_some() || self.link_at(scene).is_some();
        let mut cursor = if hand { CURSOR_HAND } else { CURSOR_ARROW };
        let mut tooltip = None;
        for h in &self.hits {
            if cursor == CURSOR_ARROW
                && let Some(Value::String(name)) = scene.items.value_of(scene.document, h.item, PropKey::Cursor)
                && !name.is_empty()
            {
                cursor = cursor_named(&name);
            }
            if tooltip.is_none()
                && let Some(Value::String(text)) = scene.items.value_of(scene.document, h.item, PropKey::Tooltip)
                && !text.is_empty()
            {
                tooltip = Some((h.id, text));
            }
        }
        self.cursor = cursor;
        self.tooltip = tooltip;
        let held = self.press.as_ref().and_then(|p| p.tap).filter(|_| self.hover_keeps_press);
        let lit = held.or_else(|| self.first(|h| hoverable(scene, h.item)).map(|h| Target { item: h.item, id: h.id }));
        self.set_lit(scene, lit);
        if let Some(t) = self.pressed
            && !live(scene, t)
        {
            self.pressed = None;
        }
    }

    fn hover(&mut self, scene: &Scene, runs: &mut Vec<Run>) {
        let mut now = std::mem::take(&mut self.now);
        now.clear();
        for h in &self.hits {
            if handles(scene, h.item, PropKey::OnHover) {
                now.push(*h);
            }
        }
        for k in (0..self.hovered.len()).rev() {
            let t = self.hovered[k].target;
            if !now.iter().any(|h| h.item == t.item && h.id == t.id) {
                let Hovered { heard, place, .. } = self.hovered.remove(k);
                let args = hovering(false, place);
                runs.push(Run { action: heard.action, item: t.item, args, held: Some(heard) });
            }
        }
        for h in now.iter().rev() {
            let target = Target { item: h.item, id: h.id };
            if let Some(known) = self.hovered.iter_mut().find(|known| known.target == target) {
                let Some(was) = &mut known.place else { continue };
                let place = place_in(scene, h);
                if std::mem::replace(was, place) != place {
                    let args = hovering(true, Some(place));
                    runs.push(Run { action: known.heard.action, item: h.item, args, held: None });
                }
            } else if let Some(a) = action(scene, h.item, PropKey::OnHover) {
                let place = flag(scene, h.item, PropKey::HoverPoint).then(|| place_in(scene, h));
                self.hovered.push(Hovered { target, heard: Heard::of(scene.items, a, h.item), place });
                runs.push(Run { action: a, item: h.item, args: hovering(true, place), held: None });
            }
        }
        self.now = now;
    }

    fn menu(&mut self, scene: &Scene, p: &Pointer, runs: &mut Vec<Run>, result: &mut PointerResult) {
        let Some(h) = self.first(|h| action(scene, h.item, PropKey::OnMenu).is_some() && !disabled(scene, h.item))
        else {
            return;
        };
        let a = action(scene, h.item, PropKey::OnMenu).unwrap_or_else(|| unreachable!());
        let args = point(scene, PropKey::MenuPoint, h, p);
        runs.push(Run { action: a, item: h.item, args, held: None });
        result.flags |= USED;
    }

    fn down(&mut self, scene: &Scene, p: &Pointer, runs: &mut Vec<Run>, result: &mut PointerResult) {
        if self.press.is_some() {
            self.cancel(scene, runs);
        }
        if self.hits.first().is_some_and(|h| only_shows(scene.document, scene.items, h.item)) {
            result.item = self.first(|h| !only_shows(scene.document, scene.items, h.item)).map_or(0, |h| h.id);
        }
        let spoiler = self.spoiler_at(scene);
        let link = if spoiler.is_some() { None } else { self.link_at(scene) };
        let tap = if link.is_some() || spoiler.is_some() { None } else { self.first(|h| interactive(scene, h.item)) };
        let on_press = self.handler(scene, PropKey::OnPress, false);
        let drag = self.handler(scene, PropKey::OnDrag, false);
        if let Some(t) = spoiler {
            self.act_on(t);
        }
        let target = |h: Hit| Target { item: h.item, id: h.id };
        let mut press = Press {
            pointer: p.contact(),
            x: p.x,
            y: p.y,
            tap: None,
            inside: true,
            drag: drag.map(|h| (target(h), logical(scene, h.item, h.x), h.y)),
            dragging: false,
            press: on_press.map(|h| (target(h), logical(scene, h.item, h.x), h.y)),
            link: link.as_ref().map(|l| (l.0, l.1)),
            spoiler,
            long: None,
            menu: None,
            held: false,
            opened: false,
            lift: None,
            now: (p.x, p.y),
        };
        let control = tap.is_some_and(|h| matches!(kind(scene, h.item), Some(Kind::Control | Kind::Field)));
        let mut on_handle = false;
        if self.moves_rows
            && !p.taken
            && !control
            && link.is_none()
            && spoiler.is_none()
            && let Some(row) = self.row_under(scene)
            && drag.is_none_or(|d| !scene.items.is_inside(d.item, row.item))
        {
            on_handle = self.has_handles && self.is_on_handle(scene, row.item);
            press.lift = if on_handle {
                Some((row, None))
            } else if self.has_handles && has_handle(scene, row.item) {
                None
            } else if p.kind == MOUSE {
                Some((row, None))
            } else {
                self.kept.is_none().then(|| (row, Some(p.time + self.hold_time())))
            };
        }
        let may_hold = p.kind != MOUSE && !p.taken && !control && !on_handle;
        let menu = if may_hold { self.menu_to_hold(scene, tap) } else { None };
        if let Some(hit) = menu.filter(|_| self.kept.is_none()) {
            let due = p.time + self.hold_time();
            press.menu = Some(Box::new(HeldMenu { hit, press: *p, due, from: (p.x, p.y) }));
        }
        if let Some(h) = on_press
            && let Some(a) = action(scene, h.item, PropKey::OnPress)
        {
            runs.push(Run {
                action: a,
                item: h.item,
                args: vec![Value::Bool(true), number(logical(scene, h.item, h.x)), number(h.y)],
                held: None,
            });
            result.flags |= USED;
        }
        if let Some(h) = tap {
            let t = target(h);
            if matches!(kind(scene, h.item), Some(Kind::Control | Kind::Field)) {
                result.item = h.id;
            } else {
                press.tap = Some(t);
                result.flags |= USED;
                if menu.is_none() && !on_handle && handles(scene, h.item, PropKey::OnLongPress) {
                    press.long = Some((t, p.time + self.hold_time()));
                }
                if flag(scene, h.item, PropKey::TapOnPress)
                    && let Some(a) = action(scene, h.item, PropKey::OnTap)
                {
                    let args = point(scene, PropKey::TapPoint, h, p);
                    runs.push(Run { action: a, item: h.item, args, held: None });
                    press.opened = true;
                }
                self.set_pressed(Some(t));
            }
        }
        if drag.is_some() {
            result.flags |= USED | KEEPS;
        }
        if link.is_some() || spoiler.is_some() || press.menu.is_some() {
            result.flags |= USED;
        }
        self.press = Some(press);
    }

    fn track(&mut self, scene: &Scene, p: &Pointer, runs: &mut Vec<Run>, result: &mut PointerResult) {
        let drag_start = self.drag_distance();
        let Some(press) = &mut self.press else { return };
        if press.pointer.id != p.id {
            return;
        }
        press.now = (p.x, p.y);
        let (dx, dy) = (p.x - press.x, p.y - press.y);
        let slop = if p.kind == MOUSE { LONG_PRESS_SLOP } else { TOUCH_SLOP };
        if !press.held && (dx.abs() > slop || dy.abs() > slop) {
            press.stop_waiting();
        }
        if let Some((row, None)) = press.lift
            && (dx * dx + dy * dy).sqrt() >= drag_start
        {
            self.raise(scene, row, false, runs);
            result.flags |= USED | KEEPS;
            return;
        }
        if let Some((t, gx, gy)) = press.drag {
            if !press.dragging && (dx * dx + dy * dy).sqrt() >= drag_start && live(scene, t) {
                press.dragging = true;
                press.tap = None;
                press.long = None;
                press.menu = None;
                press.lift = None;
            }
            if press.dragging {
                if let Some(a) = action(scene, t.item, PropKey::OnDrag) {
                    let dx = forward_of(scene, t.item, dx);
                    let args = vec![number(dx), number(dy), Value::Bool(false), number(gx), number(gy)];
                    runs.push(Run { action: a, item: t.item, args, held: None });
                }
                result.flags |= USED | KEEPS;
            }
        }
        if let Some(t) = press.tap {
            press.inside = self.hits.iter().any(|h| h.item == t.item && h.id == t.id);
            let pressed = press.inside.then_some(t);
            self.set_pressed(pressed);
        }
    }

    fn raise(&mut self, scene: &Scene, row: Target, waited: bool, runs: &mut Vec<Run>) {
        let Some(press) = self.press.take() else { return };
        let now = press.now.1;
        let y = if waited { now } else { press.y };
        let holds = waited && press.drag.is_none();
        self.lifting = Some(Lifting { row, pointer: press.pointer, y, now, waited, holds });
        self.lifted = true;
        self.held_menu = press.menu.map(|m| Box::new(HeldMenu { from: press.now, ..*m }));
        self.cursor = CURSOR_ARROW;
        self.tooltip = None;
        self.set_pressed(None);
        end_press(scene, press.press, runs);
    }

    fn up(&mut self, scene: &Scene, p: &Pointer, runs: &mut Vec<Run>, result: &mut PointerResult) {
        let Some(press) = self.press.take_if(|press| press.pointer.id == p.id && p.button == LEFT) else { return };
        self.set_pressed(None);
        if let Some((t, x, y)) = press.press
            && live(scene, t)
            && let Some(a) = action(scene, t.item, PropKey::OnPress)
        {
            let (x, y) = self.hit_of(t).map_or((x, y), |h| (logical(scene, h.item, h.x), h.y));
            runs.push(Run {
                action: a,
                item: t.item,
                args: vec![Value::Bool(false), number(x), number(y)],
                held: None,
            });
            result.flags |= USED;
        }
        if press.dragging {
            if let Some((t, gx, gy)) = press.drag
                && live(scene, t)
                && let Some(a) = action(scene, t.item, PropKey::OnDrag)
            {
                let dx = forward_of(scene, t.item, p.x - press.x);
                let args = vec![number(dx), number(p.y - press.y), Value::Bool(true), number(gx), number(gy)];
                runs.push(Run { action: a, item: t.item, args, held: None });
            }
            result.flags |= USED;
            return;
        }
        if press.held {
            result.flags |= USED;
            return;
        }
        if let Some(t) = press.spoiler {
            result.flags |= USED;
            if self.spoiler_at(scene) == Some(t) {
                self.reveals.push(t);
            }
            return;
        }
        if let Some((t, run)) = press.link {
            result.flags |= USED;
            let Some((at, now, url)) = self.link_at(scene) else { return };
            if at != t || now != run {
                return;
            }
            self.act_on(t);
            match self.first(|h| handles(scene, h.item, PropKey::OnLink)) {
                Some(h) => {
                    let a = action(scene, h.item, PropKey::OnLink).unwrap_or_else(|| unreachable!());
                    runs.push(Run { action: a, item: h.item, args: vec![Value::String(url)], held: None });
                }
                None => self.unhandled = Some(url),
            }
            return;
        }
        let Some(t) = press.tap.filter(|&t| live(scene, t)) else { return };
        let Some(h) = self.hit_of(t) else { return };
        result.flags |= USED;
        if p.clicks == 2
            && let Some(d) = self.first(|h| handles(scene, h.item, PropKey::OnDoubleTap))
            && let Some(a) = action(scene, d.item, PropKey::OnDoubleTap)
        {
            let x = logical(scene, d.item, d.x);
            runs.push(Run { action: a, item: d.item, args: vec![number(x), number(d.y)], held: None });
        }
        if press.opened {
            return;
        }
        if let Some(a) = action(scene, h.item, PropKey::OnTap) {
            let args = point(scene, PropKey::TapPoint, h, p);
            runs.push(Run { action: a, item: h.item, args, held: None });
        }
    }

    pub fn due(&mut self, scene: &Scene, now: f64, runs: &mut Vec<Run>) {
        let Some(press) = &mut self.press else { return };
        if let Some((t, _)) = press.long.take_if(|(_, due)| *due <= now) {
            press.held = true;
            if live(scene, t)
                && let Some(a) = action(scene, t.item, PropKey::OnLongPress)
            {
                press.lift = None;
                runs.push(Run { action: a, item: t.item, args: Vec::new(), held: None });
            }
        }
        if let Some((row, Some(due))) = press.lift
            && due <= now
        {
            self.raise(scene, row, true, runs);
            return;
        }
        let menu = press.menu.take_if(|m| m.due <= now);
        let Some(menu) = menu.filter(|m| m.action(scene).is_some()) else { return };
        press.held = true;
        press.tap = None;
        let pressed = press.press.take();
        if press.drag.take().is_none() {
            self.kept = Some(press.pointer);
        }
        self.set_pressed(None);
        end_press(scene, pressed, runs);
        menu.open(scene, runs);
    }

    fn menu_to_hold(&self, scene: &Scene, tap: Option<Hit>) -> Option<Hit> {
        let at = self.hits.iter().position(|h| handles(scene, h.item, PropKey::OnMenu))?;
        let long = tap.filter(|h| handles(scene, h.item, PropKey::OnLongPress));
        let nearer = long.and_then(|t| self.hits.iter().position(|h| h.entry == t.entry)).is_some_and(|k| k <= at);
        (!nearer).then(|| self.hits[at])
    }

    fn cancel(&mut self, scene: &Scene, runs: &mut Vec<Run>) {
        let Some(press) = self.press.take() else { return };
        self.set_pressed(None);
        end_press(scene, press.press, runs);
        if press.dragging
            && let Some((t, gx, gy)) = press.drag
            && live(scene, t)
            && let Some(a) = action(scene, t.item, PropKey::OnDrag)
        {
            let args = vec![number(0.0), number(0.0), Value::Bool(true), number(gx), number(gy)];
            runs.push(Run { action: a, item: t.item, args, held: None });
        }
    }

    fn swallowed(&self, scene: &Scene) -> bool {
        let Some(top) = self.hits.first() else { return false };
        let entries = scene.drawing.entries();
        let mut at = top.entry;
        while at != u32::MAX {
            let e = &entries[at as usize];
            if flag(scene, e.item, PropKey::SwallowsScroll) {
                return true;
            }
            at = e.parent;
        }
        false
    }

    fn blocks_paging(&self, scene: &Scene) -> bool {
        let Some(top) = self.hits.first() else { return false };
        let entries = scene.drawing.entries();
        let mut at = top.entry;
        while at != u32::MAX {
            let e = &entries[at as usize];
            if flag(scene, e.item, PropKey::BlocksPaging) {
                return true;
            }
            at = e.parent;
        }
        false
    }

    fn scroll_under(&self, scene: &Scene, across: Option<bool>) -> u64 {
        let blocked = across == Some(true) && self.blocks_paging(scene);
        for h in &self.hits {
            let Some(look) = scene.drawing.look_of(h.item) else { continue };
            let Content::Scroll(s) = &look.content else { continue };
            let sideways = s.flags & SCROLL_ACROSS != 0;
            if across.is_some_and(|a| a != sideways) {
                continue;
            }
            if blocked && s.flags & SCROLL_PAGES != 0 {
                continue;
            }
            if across.is_some() && !scene.layout.overflows(h.item) {
                continue;
            }
            return h.id;
        }
        0
    }

    fn wheel(&mut self, scene: &Scene, p: &Pointer, runs: &mut Vec<Run>, result: &mut PointerResult) {
        let ends = p.phase == PHASE_ENDED || p.phase == PHASE_CANCELLED;
        let target = if p.momentum && (self.wheel.is_some() || self.coasting) {
            let t = self.wheel.filter(|&t| live(scene, t));
            if ends {
                self.wheel = None;
                self.coasting = false;
            }
            if t.is_none() {
                result.flags |= USED;
                return;
            }
            t
        } else if p.momentum {
            None
        } else if p.precise && p.phase != PHASE_NONE {
            if p.phase == PHASE_BEGAN {
                self.coasting = false;
                self.wheel = if self.swallowed(scene) { None } else { self.scroll_handler(scene) };
            }
            let t = self.wheel.filter(|&t| live(scene, t));
            if ends && t.is_some() {
                self.coasting = true;
            }
            t
        } else if self.swallowed(scene) {
            None
        } else {
            self.scroll_handler(scene)
        };
        if let Some(t) = target
            && let Some(a) = action(scene, t.item, PropKey::OnScroll)
        {
            let (x, y) = self.hit_of(t).map_or((0.0, 0.0), |h| (logical(scene, h.item, h.x), h.y));
            let args = vec![
                number(forward_of(scene, t.item, p.dx)),
                number(p.dy),
                Value::String(phase_name(p.phase).into()),
                Value::Bool(p.momentum),
                number(x),
                number(y),
                number(p.time),
                Value::Bool(p.precise),
                modifier_names(p.modifiers),
            ];
            runs.push(Run { action: a, item: t.item, args, held: None });
            result.flags |= USED;
            return;
        }
        if self.swallowed(scene) {
            result.flags |= USED;
            return;
        }
        let across = p.modifiers & SHIFT != 0 || p.dx.abs() > p.dy.abs();
        if across
            && p.precise
            && let Some(row) = self.swiped(scene)
        {
            result.item = row;
            result.flags |= USED;
            return;
        }
        result.scroll = self.scroll_under(scene, Some(across));
    }

    fn swiped(&self, scene: &Scene) -> Option<u64> {
        self.hits.iter().find_map(|h| {
            let swipe = scene.drawing.look_of(h.item)?.swipe.as_ref()?;
            if disabled(scene, h.item) {
                return None;
            }
            let width = scene.layout.frame_on_screen(h.item).width;
            let near = swipe.edge <= 0.0 || h.x <= swipe.edge || h.x >= width - swipe.edge;
            near.then_some(h.id)
        })
    }

    fn scroll_handler(&self, scene: &Scene) -> Option<Target> {
        self.handler(scene, PropKey::OnScroll, true).map(|h| Target { item: h.item, id: h.id })
    }
}
