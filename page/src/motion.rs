use crate::curve::{Curve, DEFAULT, EASE_OUT};
use crate::drawing::{
    CHANGE_ADDED, CHANGE_CONTENT, CHANGE_FRAME, CHANGE_STYLE, Content, Drawing, Entry, Look, SCROLL_ACROSS, Style,
};
use crate::items::{Items, NO_ITEM};
use crate::keyframes::{self, ALL, FOREGROUND, Track};
use crate::layout::{Layout, Rect};
use crate::look::Theme;
use crate::transition::{self, FADE, GROW, Moves, Owner, SHIFT};
use crate::vm::equal;
use crate::{Document, Value};

pub const FRAME: u32 = 0;
pub const OPACITY: u32 = 1;
pub const OFFSET: u32 = 2;
pub const SCALE: u32 = 3;
pub const ROTATION: u32 = 4;
pub const TILT: u32 = 5;
pub const CORNERS: u32 = 9;
pub const BACKGROUND: u32 = 10;
pub const BORDER_COLOR: u32 = 12;
pub const BORDER_WIDTH: u32 = 13;
pub const SHADOW: u32 = 14;
pub const BLUR: u32 = 15;
pub const VALUE: u32 = 17;

const COLOR: usize = 0;
const ACROSS: u8 = 1;
const WIDE: u8 = 4;
const FRAMED: [(u32, usize, usize); 2] = [(FRAME, 0, 4), (CORNERS, 12, 4)];

const PROPERTIES: [(u32, usize, usize); 16] = [
    (FRAME, 0, 4),
    (OPACITY, 4, 1),
    (OFFSET, 5, 2),
    (SCALE, 7, 2),
    (ROTATION, 9, 1),
    (TILT, 10, 2),
    (CORNERS, 12, 4),
    (BACKGROUND, 16, COLOR),
    (BORDER_COLOR, 17, COLOR),
    (BORDER_WIDTH, 18, 1),
    (SHADOW, 19, 4),
    (BLUR, 23, 1),
    (FADE, 24, 1),
    (SHIFT, 25, 2),
    (GROW, 27, 2),
    (VALUE, 29, 1),
];
const SIZE: usize = 30;
const PRESSED: std::ops::Range<usize> = 24..29;

type Values = [f64; SIZE];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Running {
    pub id: u64,
    pub item: u32,
    pub owner: u64,
    pub property: u32,
    pub components: u8,
    pub from: [f64; 4],
    pub to: [f64; 4],
    pub start: f64,
    pub curve: Curve,
    dead: bool,
}

impl Running {
    pub fn end(&self) -> f64 {
        self.start + self.curve.duration
    }

    pub fn value(&self, now: f64) -> [f64; 4] {
        let progress = if self.curve.duration > 0.0 {
            self.curve.shape.at((now - self.start) / self.curve.duration)
        } else if now >= self.start {
            1.0
        } else {
            0.0
        };
        std::array::from_fn(|k| self.from[k] + (self.to[k] - self.from[k]) * progress)
    }

    pub fn fades_a_shadow(&self) -> bool {
        self.property == SHADOW && self.to[0] <= 0.0
    }

    fn rests(&self) -> bool {
        self.property == FRAME && self.from.iter().zip(&self.to).all(|(from, to)| (from - to).abs() < 1e-9)
    }

    pub fn keys(&self) -> ([f64; 4], [f64; 4]) {
        if self.property == FRAME {
            (std::array::from_fn(|k| self.from[k] - self.to[k]), [0.0; 4])
        } else {
            (self.from, self.to)
        }
    }
}

struct Sent {
    id: u64,
    parent: u64,
    values: Values,
    keyframes: Option<Value>,
}

pub const SLIDE: f64 = 0.25;
const RELEASE: f64 = 0.25;
const LIFT: f64 = 0.15;
const CATCH_UP: f64 = 0.2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Plays {
    #[default]
    Everything,
    OwnCurves,
    Nothing,
}

pub struct Changes<'a> {
    pub document: &'a Document,
    pub items: &'a Items,
    pub drawing: &'a Drawing,
    pub layout: &'a Layout,
    pub theme: &'a Theme,
    pub now: f64,
    pub animation: f64,
    pub curve: Option<&'a Curve>,
    pub structural: f64,
    pub plays: Plays,
    pub recolors: bool,
    pub pressing: bool,
    pub appear: bool,
    pub scrolls: bool,
    pub slide: u32,
    pub lifted: &'a [u32],
    pub caught: f64,
    pub landing: &'a [(u32, Rect)],
}

#[derive(Default)]
pub struct Animations {
    sent: Vec<Option<Sent>>,
    runs: Vec<Running>,
    fresh: Vec<Running>,
    order: Vec<u64>,
    spare: Vec<Running>,
    changed: Vec<u32>,
    made: u64,
    until: f64,
    animation: f64,
    started: bool,
    stale: bool,
    held: bool,
    held_until: f64,
    fades: bool,
    leaving: Vec<(u32, f64)>,
    matched: Vec<(std::rc::Rc<str>, Rect)>,
    tracks: Vec<Track>,
    edges: Option<Box<Edges>>,
}

#[derive(Default)]
struct Edges {
    glides: Vec<Running>,
    before: Vec<Running>,
}

#[derive(Clone, Copy)]
pub struct Runs<'a> {
    own: &'a [Running],
    edge: Option<Running>,
}

impl Runs<'_> {
    pub fn iter(&self) -> impl Iterator<Item = &Running> + Clone {
        let edge = self.edge.as_ref();
        let stays =
            move |r: &&Running| edge.is_none_or(|e| r.property != e.property || r.components & e.components == 0);
        self.own.iter().filter(stays).chain(edge.filter(|e| !e.dead))
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        match &self.edge {
            None => self.own.is_empty(),
            Some(edge) => edge.dead && self.iter().next().is_none(),
        }
    }

    pub fn len(&self) -> usize {
        self.iter().count()
    }

    pub fn to_vec(&self) -> Vec<Running> {
        self.iter().copied().collect()
    }
}

#[inline]
fn from_start(layout: &Layout, entries: &[Entry], entry: &Entry) -> Rect {
    if !layout.turns() || entry.parent == NO_ITEM {
        return layout.frame(entry.item);
    }
    layout.from_start(entry.item, entries[entry.parent as usize].item)
}

fn start_of(layout: &Layout, entry: &Entry, frame: Rect) -> f64 {
    if layout.right_to_left(entry.item) { frame.x + frame.width } else { frame.x }
}

fn scrolled(c: &Changes, entry: &Entry) -> (f64, f64) {
    let Content::Scroll(s) = &c.drawing.look(entry).content else { return (0.0, 0.0) };
    let at = c.layout.position(entry.item).unwrap_or(0.0);
    if s.flags & SCROLL_ACROSS != 0 { (at, 0.0) } else { (0.0, at) }
}

fn runs_of(runs: &[Running], item: u32) -> &[Running] {
    let first = runs.partition_point(|r| r.item < item);
    let last = first + runs[first..].partition_point(|r| r.item == item);
    &runs[first..last]
}

fn plays_along(a: &Running, b: &Running) -> bool {
    a.start == b.start && a.curve == b.curve
}

fn widens_alike(a: &Running, b: &Running) -> bool {
    plays_along(a, b) && a.from[2] - a.to[2] == b.from[2] - b.to[2]
}

fn mix(hash: u64, id: u64) -> u64 {
    (hash ^ id).wrapping_mul(0x0100_0000_01b3).rotate_left(5)
}

fn color(c: u32) -> [f64; 4] {
    [c >> 24, (c >> 16) & 255, (c >> 8) & 255, c & 255].map(|v| f64::from(v) / 255.0)
}

fn meet(from: &mut [f64; 4], to: &mut [f64; 4]) {
    if from[0] == 0.0 {
        from[1..].copy_from_slice(&to[1..]);
    } else if to[0] == 0.0 {
        to[1..].copy_from_slice(&from[1..]);
    }
}

fn read(values: &Values, offset: usize, len: usize) -> [f64; 4] {
    if len == COLOR {
        if values[offset].is_nan() {
            return [f64::NAN; 4];
        }
        return color(values[offset] as u32);
    }
    let mut out = [0.0; 4];
    out[..len].copy_from_slice(&values[offset..offset + len]);
    out
}

fn values(look: &Look, frame: Rect) -> Values {
    let mut v = [0.0; SIZE];
    if let Content::Control(control) = &look.content {
        v[29] = control.value;
    }
    v[..4].copy_from_slice(&[frame.x, frame.y, frame.width, frame.height]);
    let Some(s) = look.style.as_deref() else {
        for k in [4, 7, 8, 24, 27, 28] {
            v[k] = 1.0;
        }
        return v;
    };
    v[24] = s.fade;
    v[25..27].copy_from_slice(&[s.shift.0, s.shift.1]);
    v[27..29].copy_from_slice(&[s.grow.0, s.grow.1]);
    v[4] = s.opacity;
    v[5..7].copy_from_slice(&[s.offset.0, s.offset.1]);
    v[7..9].copy_from_slice(&[s.scale.0, s.scale.1]);
    v[9] = s.rotation;
    v[10..12].copy_from_slice(&[s.tilt.0, s.tilt.1]);
    v[12..16].copy_from_slice(&s.corners_in(frame.width, frame.height));
    v[16] = if s.at_once { f64::NAN } else { f64::from(s.background) };
    if let Some(b) = &s.border {
        v[17] = if b.at_once { f64::NAN } else { f64::from(b.color) };
        let w = b.widths;
        v[18] = if w.iter().all(|x| *x == w[0]) { w[0] } else { f64::NAN };
    }
    if let Some(h) = &s.shadow {
        v[19..23].copy_from_slice(&[h.opacity, h.radius, h.x, h.y]);
    }
    v[23] = s.blur;
    v
}

fn reframe(values: &mut Values, look: &Look, frame: Rect) {
    values[..4].copy_from_slice(&[frame.x, frame.y, frame.width, frame.height]);
    if let Some(style) = look.style.as_deref() {
        values[12..16].copy_from_slice(&style.corners_in(frame.width, frame.height));
    }
}

fn whole(property: u32) -> u8 {
    match PROPERTIES.iter().find(|p| p.0 == property) {
        Some(&(_, _, len)) if len != COLOR => (1 << len) - 1,
        _ => ALL,
    }
}

fn put(into: &mut [f64; 4], from: [f64; 4], mask: u8) {
    for k in 0..4 {
        if mask & 1 << k != 0 {
            into[k] = from[k];
        }
    }
}

fn same(a: &[f64], b: &[f64]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

impl Animations {
    #[inline]
    pub fn runs(&self, item: u32) -> Runs<'_> {
        let own = runs_of(&self.runs, item);
        match self.edges.as_deref() {
            Some(e) => Runs { own, edge: self.edge(&e.glides, item, own) },
            None => Runs { own, edge: None },
        }
    }

    pub fn tracks(&self, item: u32) -> &[Track] {
        let first = self.tracks.partition_point(|t| t.item < item);
        let last = first + self.tracks[first..].partition_point(|t| t.item == item);
        &self.tracks[first..last]
    }

    pub fn changed(&self) -> &[u32] {
        &self.changed
    }

    #[inline]
    pub fn fades(&self) -> bool {
        self.fades
    }

    #[inline(never)]
    pub fn next_faded(&self) -> f64 {
        self.runs.iter().filter(|r| r.fades_a_shadow()).map(Running::end).fold(f64::INFINITY, f64::min)
    }

    #[inline(never)]
    pub fn flag_faded(&self, drawing: &mut Drawing, now: f64) {
        let ended = self.runs.iter().filter(|r| r.fades_a_shadow() && r.end() <= now);
        let faded: Vec<u32> = ended.filter_map(|r| drawing.position(r.item, r.owner)).collect();
        drawing.flag_all(&faded, CHANGE_STYLE);
    }

    pub fn animation(&self) -> f64 {
        self.animation
    }

    pub fn catch_up(&mut self, drawing: &Drawing, layout: &Layout, hint: bool) {
        if !self.stale || !hint && !drawing.moving() && self.runs.is_empty() && self.tracks.is_empty() {
            return;
        }
        self.stale = false;
        let entries = drawing.entries();
        for e in entries {
            let item = e.item as usize;
            if self.sent.len() <= item {
                self.sent.resize_with(item + 1, || None);
            }
            let parent = if e.parent == NO_ITEM { 0 } else { entries[e.parent as usize].id };
            let keyframes = drawing.animated(e.item).and_then(|a| a.keyframes.clone());
            let values = values(drawing.look(e), from_start(layout, entries, e));
            self.sent[item] = Some(Sent { id: e.id, parent, values, keyframes });
        }
    }

    pub fn next_release(&self) -> f64 {
        if self.held { self.held_until } else { f64::INFINITY }
    }

    pub fn follows(&self) -> bool {
        self.started && !self.stale
    }

    pub fn moving_until(&self) -> f64 {
        self.until
    }

    pub fn frame_at(&self, item: u32, frame: Rect, now: f64) -> Rect {
        self.moved(self.runs(item).iter(), item, frame, now)
    }

    fn moved<'a>(&self, runs: impl Iterator<Item = &'a Running>, item: u32, frame: Rect, now: f64) -> Rect {
        let mut at = [frame.x, frame.y, frame.width, frame.height];
        for r in runs.filter(|r| r.property == FRAME) {
            let v = r.value(now);
            let moved = std::array::from_fn(|k| at[k] + v[k] - r.to[k]);
            put(&mut at, moved, r.components);
        }
        for t in self.tracks(item).iter().filter(|t| t.property == FRAME) {
            if let Some(v) = t.value(now) {
                let moved = std::array::from_fn(|k| at[k] + v[k]);
                put(&mut at, moved, t.components);
            }
        }
        let [x, y, width, height] = at;
        Rect { x, y, width, height }
    }

    pub fn style_at(&self, item: u32, style: Option<&Style>, now: f64) -> Option<Style> {
        let runs = self.runs(item);
        let moving = |p: u32| matches!(p, OFFSET | SCALE | ROTATION | TILT | SHIFT | GROW);
        let tracks = self.tracks(item);
        if !runs.iter().any(|r| moving(r.property)) && !tracks.iter().any(|t| moving(t.property)) {
            return None;
        }
        let mut out = match style {
            Some(s) => Style {
                anchor: s.anchor,
                offset: s.offset,
                shift: s.shift,
                scale: s.scale,
                grow: s.grow,
                tilt: s.tilt,
                rotation: s.rotation,
                matrix: s.matrix.clone(),
                ..Style::default()
            },
            None => Style::default(),
        };
        let played = tracks.iter().filter_map(|t| t.value(now).map(|v| (t.property, t.components, v)));
        for (property, mask, v) in runs.iter().map(|r| (r.property, r.components, r.value(now))).chain(played) {
            let pair = match property {
                OFFSET => &mut out.offset,
                SCALE => &mut out.scale,
                TILT => &mut out.tilt,
                SHIFT => &mut out.shift,
                GROW => &mut out.grow,
                ROTATION if mask & 1 != 0 => {
                    out.rotation = v[0];
                    continue;
                }
                _ => continue,
            };
            let mut both = [pair.0, pair.1, 0.0, 0.0];
            put(&mut both, v, mask);
            *pair = (both[0], both[1]);
        }
        Some(out)
    }

    pub fn leaving(&self) -> &[(u32, f64)] {
        &self.leaving
    }

    fn current(&self, item: u32, property: u32, values: &Values, now: f64) -> [f64; 4] {
        let (_, offset, len) = PROPERTIES[PROPERTIES.iter().position(|p| p.0 == property).unwrap_or(0)];
        let mut out = read(values, offset, len);
        if let Some(i) = self.find(item, property).filter(|&i| !self.runs[i].dead) {
            put(&mut out, self.runs[i].value(now), self.runs[i].components);
        }
        out
    }

    fn start(&mut self, mut run: Running, now: f64) {
        if let Some(i) = self.find(run.item, run.property) {
            self.runs[i].dead = true;
        }
        if let Some(r) = self.fresh.iter_mut().find(|r| r.item == run.item && r.property == run.property) {
            r.dead = true;
        }
        self.made += 1;
        run.id = self.made;
        run.start = now + run.curve.delay;
        self.fresh.push(run);
    }

    fn play(&mut self, item: u32, owner: u64, moves: &Moves, values: &Values, now: f64, entering: bool) -> f64 {
        let mut end = now;
        for m in moves.iter() {
            let here = self.current(item, m.property, values, now);
            let width = if m.property == FADE { 1 } else { 2 };
            let mut there = here;
            there[..width].copy_from_slice(&m.value[..width]);
            if m.property == SHIFT && entering {
                there[0] += here[0];
                there[1] += here[1];
            }
            let (from, to) = if entering { (there, here) } else { (here, there) };
            let property = m.property;
            let run = Running {
                id: 0,
                item,
                owner,
                property,
                components: whole(property),
                from,
                to,
                start: now,
                curve: m.curve,
                dead: false,
            };
            self.start(run, now);
            end = end.max(now + m.curve.delay + m.curve.duration);
        }
        end
    }

    fn place(&self, entries: &[Entry], at: u32, c: &Changes, sent: bool) -> Rect {
        let entry = &entries[at as usize];
        let frame = if sent {
            match self.sent.get(entry.item as usize).and_then(Option::as_ref).filter(|s| s.id == entry.id) {
                Some(s) => {
                    let [x, y, width, height] = read(&s.values, 0, 4);
                    self.moved(runs_of(&self.runs, entry.item).iter(), entry.item, Rect { x, y, width, height }, c.now)
                }
                None => from_start(c.layout, entries, entry),
            }
        } else {
            from_start(c.layout, entries, entry)
        };
        if entry.parent == NO_ITEM {
            return frame;
        }
        let up = self.place(entries, entry.parent, c, sent);
        let parent = &entries[entry.parent as usize];
        let (sx, sy) = scrolled(c, parent);
        Rect { x: start_of(c.layout, parent, up) + frame.x - sx, y: up.y + frame.y - sy, ..frame }
    }

    fn frames(&mut self, c: &Changes, entry: &Entry, had: Option<Value>, what: u32) -> (Option<Value>, bool) {
        let item = entry.item;
        if had.is_none() && self.tracks.is_empty() && c.drawing.animated(item).is_none_or(|a| a.keyframes.is_none()) {
            return (None, false);
        }
        let record = c.drawing.animated(item).and_then(|a| a.keyframes.clone());
        let restart = match (&record, &had) {
            (Some(new), Some(old)) => !equal(new, old),
            (new, old) => new.is_some() != old.is_some(),
        };
        let live = !self.tracks(item).is_empty();
        if !restart && (!live || what & CHANGE_FRAME == 0) {
            return (record, false);
        }
        let kept = if restart { None } else { self.tracks(item).first().map(|t| t.start) };
        self.tracks.retain(|t| t.item != item);
        if let Some(Value::Record(r)) = &record
            && let Some((timing, planned)) = keyframes::plan(
                r,
                c.theme,
                c.drawing.look(entry).style.as_deref(),
                c.layout.frame(item),
                c.layout.turned(item),
            )
        {
            for p in planned {
                self.made += 1;
                self.tracks.push(Track {
                    id: self.made,
                    item,
                    owner: entry.id,
                    property: p.property,
                    components: p.components,
                    start: kept.unwrap_or(c.now + timing.delay),
                    duration: timing.duration,
                    times: timing.times,
                    reverses: timing.reverses,
                    keys: p.keys,
                });
            }
            self.tracks.sort_by_key(|t| (t.item, t.property, t.components));
        }
        (record, true)
    }

    fn moving(&self, item: u32) -> bool {
        let first = self.runs.partition_point(|r| r.item < item);
        self.runs.get(first).is_some_and(|r| r.item == item) || !self.tracks(item).is_empty()
    }

    fn find(&self, item: u32, property: u32) -> Option<usize> {
        self.runs.binary_search_by_key(&(item, property), |r| (r.item, r.property)).ok()
    }

    fn inside_new(&self, c: &Changes, entry: &Entry) -> bool {
        entry.parent != NO_ITEM
            && c.drawing
                .changes()
                .binary_search_by_key(&entry.parent, |change| change.0)
                .is_ok_and(|k| c.drawing.changes()[k].1 & CHANGE_ADDED != 0)
    }

    fn hold(&mut self, c: &Changes, entry: &Entry, curve: Curve, values: &Values) -> bool {
        let entries = c.drawing.entries();
        let (mut x, mut y) = (0.0, 0.0);
        let mut above = entry.parent;
        while above != NO_ITEM {
            let parent = &entries[above as usize];
            if let Some(run) =
                self.fresh.iter().find(|r| r.item == parent.item && r.property == FRAME && !r.dead && r.curve == curve)
            {
                x += run.from[0] - run.to[0];
                if c.layout.right_to_left(parent.item) {
                    x += run.from[2] - run.to[2];
                }
                y += run.from[1] - run.to[1];
            }
            above = parent.parent;
        }
        let least = if c.layout.turns() { 1e-9 } else { 0.0 };
        if x.abs() <= least && y.abs() <= least {
            return false;
        }
        let to = read(values, 0, 4);
        let run = Running {
            id: 0,
            item: entry.item,
            owner: entry.id,
            property: FRAME,
            components: whole(FRAME),
            from: [to[0] - x, to[1] - y, to[2], to[3]],
            to,
            start: c.now,
            curve,
            dead: false,
        };
        self.start(run, c.now);
        true
    }

    fn arrive(&mut self, c: &Changes, entry: &Entry, values: &Values) -> bool {
        let item = entry.item;
        let animated = c.drawing.animated(item);
        if animated.is_none() && self.animation <= 0.0 {
            return false;
        }
        let own = animated.and_then(|a| a.curve);
        let entries = c.drawing.entries();
        let frame = from_start(c.layout, entries, entry);
        let name = animated.map_or("", |a| &*a.matched);
        if !name.is_empty()
            && (self.animation > 0.0 || own.is_some())
            && let Some(k) = self.matched.iter().position(|m| *m.0 == *name)
        {
            let (_, old) = self.matched.swap_remove(k);
            let (x, y) = if entry.parent == NO_ITEM {
                (0.0, 0.0)
            } else {
                let around = self.place(entries, entry.parent, c, false);
                let parent = &entries[entry.parent as usize];
                let (sx, sy) = scrolled(c, parent);
                (start_of(c.layout, parent, around) - sx, around.y - sy)
            };
            let from = [old.x - x, old.y - y, old.width, old.height];
            let to = [frame.x, frame.y, frame.width, frame.height];
            let level =
                (self.animation > 0.0).then(|| c.curve.copied().unwrap_or(Curve::timed(EASE_OUT, self.animation)));
            let curve = own.or(level).unwrap_or(Curve::response(0.5, 0.0));
            let run = Running {
                id: 0,
                item,
                owner: entry.id,
                property: FRAME,
                components: whole(FRAME),
                from,
                to,
                start: c.now,
                curve,
                dead: false,
            };
            self.start(run, c.now);
            return true;
        }
        let Some(transition) = c.drawing.appearing(c.items, item) else { return false };
        if transition.is_empty() && self.inside_new(c, entry) {
            return false;
        }
        let moves = transition::appear(
            transition,
            &Owner {
                curve: own,
                given: c.curve.copied(),
                level: self.animation,
                size: (frame.width, frame.height),
                right: c.layout.reach(item),
                turned: c.layout.turned(item),
            },
        );
        if moves.is_empty() {
            return false;
        }
        self.play(item, entry.id, &moves, values, c.now, true);
        true
    }

    pub fn update(&mut self, c: &Changes) {
        let now = c.now;
        self.changed.clear();
        self.leaving.clear();
        self.matched.clear();
        let plays_all = c.plays == Plays::Everything;
        let (level, everything) = if !plays_all {
            (None, false)
        } else if c.animation > 0.0 {
            (Some(c.curve.copied().unwrap_or(Curve::timed(EASE_OUT, c.animation))), true)
        } else if c.structural > 0.0 && c.drawing.structure() {
            (Some(Curve::timed(EASE_OUT, c.structural)), false)
        } else {
            (None, false)
        };
        let slide = (c.slide != NO_ITEM && plays_all && !c.theme.less_motion).then(|| Curve::timed(DEFAULT, SLIDE));
        let level = if slide.is_some() && !everything { None } else { level };
        self.animation = level.or(slide).map_or(0.0, |l| l.duration);
        self.held = c.scrolls;
        self.held_until = now + RELEASE;
        let quiet = !c.scrolls
            && level.is_none()
            && slide.is_none()
            && !c.pressing
            && !c.drawing.moving()
            && self.runs.is_empty()
            && self.tracks.is_empty()
            && c.drawing.ghosts().is_empty()
            && c.drawing.parted().is_empty()
            && c.drawing.returned().is_empty()
            && c.drawing.matched().is_empty()
            && c.lifted.is_empty()
            && c.landing.is_empty();
        if quiet {
            self.stale = true;
            if !self.sent.is_empty() {
                self.sent = Vec::new();
            }
            self.started = true;
            self.until = f64::NEG_INFINITY;
            return;
        }
        let unknown = self.stale;
        if !c.layout.flipped().is_empty() {
            self.flip(c);
        }
        for (name, at) in c.drawing.matched() {
            let rect = self.place(c.drawing.before(), *at, c, true);
            self.matched.push((name.clone(), rect));
        }
        if c.drawing.restructured() {
            for (item, slot) in self.sent.iter_mut().enumerate() {
                if slot.as_ref().is_some_and(|s| c.drawing.position(item as u32, s.id).is_none()) {
                    *slot = None;
                }
            }
        }
        let sent = &self.sent;
        let alive =
            |item: u32, owner: u64| sent.get(item as usize).and_then(Option::as_ref).is_some_and(|s| s.id == owner);
        self.runs.retain(|r| r.end() > now && alive(r.item, r.owner));
        self.tracks.retain(|t| t.end() > now && alive(t.item, t.owner));
        let taken: Vec<(Vec<Running>, Vec<Track>)> = c
            .drawing
            .ghosts()
            .iter()
            .map(|&(_, _, text, id)| {
                let runs = runs_of(&self.runs, text).iter().filter(|r| r.owner == id).copied().collect();
                (runs, self.tracks(text).iter().filter(|t| t.owner == id).cloned().collect())
            })
            .collect();
        let entries = c.drawing.entries();
        let landing: Vec<(u32, Rect)> =
            c.landing.iter().map(|&(item, drawn)| (item, self.place_dropped(c, item, drawn))).collect();
        let idle =
            level.is_none() && slide.is_none() && !c.drawing.moving() && self.runs.is_empty() && self.tracks.is_empty();
        let (outside, all) = (level, everything);
        let moves = plays_all && !c.theme.less_motion;
        let lift = plays_all.then(|| Curve::timed(EASE_OUT, LIFT));
        let land = moves.then(|| Curve::timed(DEFAULT, SLIDE));
        for &(position, what) in c.drawing.changes() {
            let entry = &entries[position as usize];
            let item = entry.item;
            let lifted = c.lifted.contains(&item);
            if self.edges.is_some() && what & CHANGE_STYLE != 0 && self.rests_elsewhere(c, entry) {
                self.changed.push(position);
            }
            let landed = landing.iter().find(|l| l.0 == item).map(|l| l.1);
            if let (Some(drawn), Some(Some(old))) = (landed, self.sent.get_mut(item as usize)) {
                old.values[..4].copy_from_slice(&[drawn.x, drawn.y, drawn.width, drawn.height]);
            }
            let sliding = slide.is_some() && c.items.is_inside(item, c.slide) && !lifted;
            let (level, everything) = if landed.is_some() {
                (land, false)
            } else if lifted {
                (None, false)
            } else if sliding {
                (slide, false)
            } else {
                (outside, all)
            };
            let styled = what & CHANGE_STYLE != 0
                || what & CHANGE_CONTENT != 0 && matches!(c.drawing.look(entry).content, Content::Control(_));
            let parent = if entry.parent == NO_ITEM { 0 } else { entries[entry.parent as usize].id };
            if self.sent.len() <= item as usize {
                self.sent.resize_with(item as usize + 1, || None);
            }
            let fresh = what & CHANGE_ADDED != 0 || self.sent[item as usize].as_ref().is_none_or(|s| s.id != entry.id);
            let frame = || from_start(c.layout, entries, entry);
            if unknown && !fresh {
                let had = self.sent[item as usize].as_ref().and_then(|s| s.keyframes.clone());
                let (keyframes, framed) = self.frames(c, entry, had, what);
                let values = values(c.drawing.look(entry), frame());
                self.sent[item as usize] = Some(Sent { id: entry.id, parent, values, keyframes });
                if framed {
                    self.changed.push(position);
                }
                continue;
            }
            let animated = if idle { None } else { c.drawing.animated(item) };
            if !fresh
                && !lifted
                && landed.is_none()
                && level.is_none()
                && animated.is_none()
                && !styled
                && (idle || !self.moving(item))
                && let Some(old) = self.sent[item as usize].as_mut()
                && old.keyframes.is_none()
                && old.parent == parent
            {
                if what & CHANGE_FRAME != 0 {
                    reframe(&mut old.values, c.drawing.look(entry), frame());
                }
                continue;
            }
            let new = match self.sent[item as usize].as_ref() {
                Some(old) if !fresh && !styled => {
                    let mut new = old.values;
                    reframe(&mut new, c.drawing.look(entry), frame());
                    new
                }
                _ => values(c.drawing.look(entry), frame()),
            };
            if fresh {
                let first = self.runs.partition_point(|r| r.item < item);
                for r in self.runs[first..].iter_mut().take_while(|r| r.item == item) {
                    r.dead = true;
                }
                self.tracks.retain(|t| t.item != item);
                let (keyframes, framed) = self.frames(c, entry, None, what);
                self.sent[item as usize] = Some(Sent { id: entry.id, parent, values: new, keyframes });
                let comes = !c.drawing.leaving(entry) && !c.items.passed(item);
                let held = self.started
                    && comes
                    && level.is_some_and(|curve| !self.inside_new(c, entry) && self.hold(c, entry, curve, &new));
                let arrived = self.started && c.appear && comes && self.arrive(c, entry, &new);
                if framed | held | arrived {
                    self.changed.push(position);
                }
                continue;
            }
            if level.is_none()
                && !lifted
                && animated.is_none()
                && !self.moving(item)
                && let Some(old) = self.sent[item as usize].as_mut()
                && old.keyframes.is_none()
                && old.parent == parent
                && same(&old.values[PRESSED], &new[PRESSED])
            {
                old.values = new;
                continue;
            }
            let Some(old) = self.sent[item as usize].take() else { continue };
            let rehosted = old.parent != parent;
            let (own, recolor) = match animated {
                Some(a) if c.plays != Plays::Nothing && !rehosted => (a.curve, a.colors),
                _ => (None, None),
            };
            let mut touched = false;
            let properties: &[_] = if !styled { &FRAMED } else { &PROPERTIES };
            for &(property, offset, len) in properties {
                let width = if len == COLOR { 1 } else { len };
                if same(&old.values[offset..offset + width], &new[offset..offset + width]) {
                    continue;
                }
                let mut to = read(&new, offset, len);
                let existing = self.find(item, property).filter(|&i| !self.runs[i].dead);
                if lifted && property == FRAME {
                    if let Some(i) = existing {
                        self.runs[i].dead = true;
                        touched = true;
                    }
                    continue;
                }
                let pressed = matches!(property, FADE | GROW | SHIFT);
                let mut curve = if rehosted {
                    None
                } else if pressed {
                    let is_down = to[0] < read(&old.values, offset, len)[0];
                    (c.plays != Plays::Nothing).then(|| transition::press(property, is_down))
                } else if landed.is_some() && c.plays != Plays::OwnCurves {
                    level
                } else if lifted && c.plays != Plays::OwnCurves {
                    lift
                } else if len == COLOR && recolor.is_some() {
                    recolor
                } else if own.is_some() {
                    own
                } else if everything || property == FRAME {
                    level
                } else {
                    None
                };
                let mut from = existing.map_or_else(|| read(&old.values, offset, len), |i| self.runs[i].value(now));
                if from.iter().chain(&to).any(|v| v.is_nan()) {
                    curve = None;
                } else if len == COLOR {
                    meet(&mut from, &mut to);
                }
                match (curve, existing) {
                    (Some(curve), _) => {
                        if let Some(i) = existing {
                            self.runs[i].dead = true;
                        }
                        self.made += 1;
                        self.fresh.push(Running {
                            id: self.made,
                            item,
                            owner: entry.id,
                            property,
                            components: whole(property),
                            from,
                            to,
                            start: now + curve.delay,
                            curve,
                            dead: false,
                        });
                        touched = true;
                    }
                    (None, Some(i)) => {
                        if rehosted && property == FRAME || to.iter().any(|v| v.is_nan()) {
                            self.runs[i].dead = true;
                        } else {
                            self.made += 1;
                            if len == COLOR {
                                let run = &mut self.runs[i];
                                meet(&mut run.from, &mut to);
                            }
                            self.runs[i].to = to;
                            self.runs[i].id = self.made;
                        }
                        touched = true;
                    }
                    (None, None) => {}
                }
                self.fades |= property == SHADOW && to[0] <= 0.0;
            }
            let (keyframes, framed) = self.frames(c, entry, old.keyframes, what);
            touched |= framed;
            self.sent[item as usize] = Some(Sent { id: old.id, parent, values: new, keyframes });
            if lifted && c.caught != 0.0 && moves {
                if let Some(i) = self.find(item, SHIFT).filter(|&i| !self.runs[i].dead) {
                    self.runs[i].dead = true;
                }
                self.made += 1;
                let curve = Curve::response(CATCH_UP, 0.0);
                self.fresh.push(Running {
                    id: self.made,
                    item,
                    owner: entry.id,
                    property: SHIFT,
                    components: whole(SHIFT),
                    from: [0.0, c.caught, 0.0, 0.0],
                    to: [0.0; 4],
                    start: now,
                    curve,
                    dead: false,
                });
                touched = true;
            }
            if touched {
                self.changed.push(position);
            }
        }
        for &item in c.drawing.returned() {
            let Some(sent) = self.sent.get(item as usize).and_then(Option::as_ref) else { continue };
            let (owner, values) = (sent.id, sent.values);
            let Some(position) = c.drawing.position(item, owner) else { continue };
            let first = self.runs.partition_point(|r| r.item < item);
            let mut touched = false;
            for r in self.runs[first..].iter_mut().take_while(|r| r.item == item) {
                let Some(&(_, offset, len)) = PROPERTIES.iter().find(|p| p.0 == r.property) else { continue };
                let home = read(&values, offset, len);
                let is_home = (0..4).all(|k| r.components & 1 << k == 0 || same(&r.to[k..=k], &home[k..=k]));
                if r.dead || is_home {
                    continue;
                }
                r.dead = true;
                touched = true;
                if c.plays != Plays::Nothing {
                    self.made += 1;
                    let start = now + r.curve.delay;
                    let turned = Running { id: self.made, from: r.value(now), to: home, start, dead: false, ..*r };
                    self.fresh.push(turned);
                }
            }
            if touched {
                self.changed.push(position);
            }
        }
        for &item in c.drawing.parted() {
            let Some(position) =
                self.sent.get(item as usize).and_then(Option::as_ref).and_then(|s| c.drawing.position(item, s.id))
            else {
                continue;
            };
            let entry = entries[position as usize];
            let owner = c.drawing.exit_owner(c.items, item);
            let values = self.sent[item as usize].as_ref().map_or([0.0; SIZE], |s| s.values);
            let frame = c.layout.frame(item);
            let moves = transition::exit(
                owner.map_or("", |a| &*a.transition),
                &Owner {
                    curve: owner.and_then(|a| a.curve),
                    given: c.curve.filter(|_| plays_all).copied(),
                    level: self.animation,
                    size: (frame.width, frame.height),
                    right: c.layout.reach(item),
                    turned: c.layout.turned(item),
                },
            );
            let until = self.play(item, entry.id, &moves, &values, now, false);
            self.leaving.push((item, until));
            self.changed.push(position);
        }
        for (&(ghost, ghost_id, text, text_id), (runs, tracks)) in c.drawing.ghosts().iter().zip(taken) {
            let (Some(at), Some(to)) = (c.drawing.position(ghost, ghost_id), c.drawing.position(text, text_id)) else {
                continue;
            };
            let kind = c.drawing.animated(text).map_or("", |a| &*a.content);
            let (out, into) = transition::content(kind, c.layout.frame(ghost).height);
            let entry = &entries[at as usize];
            let old = values(c.drawing.look(entry), from_start(c.layout, entries, entry));
            let parent = if entry.parent == NO_ITEM { 0 } else { entries[entry.parent as usize].id };
            if self.sent.len() <= ghost as usize {
                self.sent.resize_with(ghost as usize + 1, || None);
            }
            self.sent[ghost as usize] = Some(Sent { id: ghost_id, parent, values: old, keyframes: None });
            let mut moving = old;
            for mut r in runs {
                if let Some(&(_, offset, len)) = PROPERTIES.iter().find(|p| p.0 == r.property)
                    && len != COLOR
                {
                    let mut here = read(&moving, offset, len);
                    put(&mut here, r.value(now), r.components);
                    moving[offset..offset + len].copy_from_slice(&here[..len]);
                }
                self.made += 1;
                (r.id, r.item, r.owner) = (self.made, ghost, ghost_id);
                self.fresh.push(r);
            }
            if !tracks.is_empty() {
                for mut t in tracks {
                    self.made += 1;
                    (t.id, t.item, t.owner) = (self.made, ghost, ghost_id);
                    self.tracks.push(t);
                }
                self.tracks.sort_by_key(|t| (t.item, t.property, t.components));
            }
            let until = self.play(ghost, ghost_id, &out, &moving, now, false);
            self.leaving.push((ghost, until));
            let new = self.sent.get(text as usize).and_then(Option::as_ref).map_or([0.0; SIZE], |s| s.values);
            self.play(text, text_id, &into, &new, now, true);
            self.changed.extend([at, to]);
        }
        if c.recolors {
            self.recolor_tracks(c);
        }
        self.started = true;
        let tracks = &self.tracks;
        let free = |r: &mut Running| {
            let first = tracks.partition_point(|t| (t.item, t.property) < (r.item, r.property));
            for t in tracks[first..].iter().take_while(|t| (t.item, t.property) == (r.item, r.property)) {
                r.components &= !t.components;
            }
            !r.dead && r.components != 0
        };
        self.runs.retain_mut(free);
        self.fresh.retain_mut(free);
        if self.fresh.len() >= 1 << 24 {
            self.runs.append(&mut self.fresh);
            self.runs.sort_by_key(|r| (r.item, r.property));
        } else if !self.fresh.is_empty() {
            self.order.clear();
            let key = |r: &Running, i: usize| u64::from(r.item) << 32 | u64::from(r.property) << 24 | i as u64;
            self.order.extend(self.fresh.iter().enumerate().map(|(i, r)| key(r, i)));
            self.order.sort_unstable();
            let mut merged = std::mem::take(&mut self.spare);
            merged.clear();
            merged.reserve(self.runs.len() + self.fresh.len());
            let mut old = self.runs.iter().peekable();
            for &k in &self.order {
                let (item, property) = ((k >> 32) as u32, (k >> 24 & 0xff) as u32);
                while let Some(r) = old.next_if(|r| (r.item, r.property) <= (item, property)) {
                    merged.push(*r);
                }
                merged.push(self.fresh[(k & 0xff_ffff) as usize]);
            }
            merged.extend(old);
            self.fresh.clear();
            self.spare = std::mem::replace(&mut self.runs, merged);
        }
        if self.fades {
            self.fades = self.runs.iter().any(Running::fades_a_shadow);
        }
        let ends = self.runs.iter().map(Running::end).chain(self.tracks.iter().map(Track::end));
        self.until = ends.fold(f64::NEG_INFINITY, f64::max);
        if self.edges.is_some() || c.layout.turns() && !self.runs.is_empty() {
            self.follow_edges(c);
        }
    }

    #[inline(never)]
    fn recolor_tracks(&mut self, c: &Changes) {
        for track in self.tracks.iter_mut().filter(|t| matches!(t.property, BACKGROUND | FOREGROUND)) {
            let Some(position) = c.drawing.position(track.item, track.owner) else { continue };
            let record = c.drawing.animated(track.item).and_then(|a| a.keyframes.as_ref());
            let Some(Value::Record(record)) = record else { continue };
            let planned = keyframes::plan(record, c.theme, None, Rect::default(), false);
            let line = planned.and_then(|(_, lines)| lines.into_iter().find(|l| l.property == track.property));
            if let Some(line) = line.filter(|l| l.keys != track.keys) {
                self.made += 1;
                track.id = self.made;
                track.keys = line.keys;
                self.changed.push(position);
            }
        }
    }

    fn rests_elsewhere(&self, c: &Changes, entry: &Entry) -> bool {
        let Some(Some(sent)) = self.sent.get(entry.item as usize) else { return false };
        let style = c.drawing.look(entry).style.as_deref();
        let (offset, shift) = style.map_or((0.0, 0.0), |s| (s.offset.0, s.shift.0));
        (sent.values[5] != offset || sent.values[25] != shift) && self.runs(entry.item).edge.is_some()
    }

    fn place_dropped(&self, c: &Changes, item: u32, drawn: Rect) -> Rect {
        let entries = c.drawing.entries();
        let parent = c.drawing.position(item, c.items.id(item)).map(|at| entries[at as usize].parent);
        let Some(parent) = parent.filter(|&p| p != NO_ITEM).map(|p| entries[p as usize].item) else { return drawn };
        if !c.layout.right_to_left(parent) {
            return drawn;
        }
        let width = self
            .sent
            .get(parent as usize)
            .and_then(Option::as_ref)
            .map_or(c.layout.frame(parent).width, |s| s.values[2]);
        Rect { x: drawn.x - width, ..drawn }
    }

    #[inline(never)]
    fn flip(&mut self, c: &Changes) {
        let turned = |&(item, width): &(u32, f64)| {
            let laid = Rect { x: 0.0, y: 0.0, width, height: 0.0 };
            let drawn = self.moved(runs_of(&self.runs, item).iter(), item, laid, c.now).width;
            (c.items.id(item), if c.layout.right_to_left(item) { -drawn } else { drawn })
        };
        let mut turned: Vec<(u64, f64)> = c.layout.flipped().iter().map(turned).collect();
        turned.sort_by_key(|t| t.0);
        let turned: Vec<(u64, f64)> =
            turned.chunk_by(|a, b| a.0 == b.0).filter(|turns| turns.len() % 2 == 1).map(|turns| turns[0]).collect();
        for (child, sent) in self.sent.iter_mut().enumerate() {
            let Some(sent) = sent else { continue };
            let Ok(k) = turned.binary_search_by_key(&sent.parent, |t| t.0) else { continue };
            let by = turned[k].1;
            sent.values[0] += by;
            if let Ok(i) = self.runs.binary_search_by_key(&(child as u32, FRAME), |r| (r.item, r.property)) {
                self.runs[i].from[0] += by;
                self.runs[i].to[0] += by;
            }
        }
    }

    #[inline(never)]
    fn follow_edges(&mut self, c: &Changes) {
        let glides = self.runs.iter().filter(|r| {
            r.property == FRAME && r.components & WIDE != 0 && r.from[2] != r.to[2] && c.layout.right_to_left(r.item)
        });
        let sent = self.edges.as_deref().map_or(&[][..], |e| &e.glides);
        let is_sent =
            |r: &Running| sent.binary_search_by_key(&r.owner, |g| g.owner).is_ok_and(|k| widens_alike(&sent[k], r));
        if glides.clone().count() == sent.len() && glides.clone().all(is_sent) {
            return;
        }
        let mut edges = self.edges.take().unwrap_or_default();
        std::mem::swap(&mut edges.glides, &mut edges.before);
        edges.glides.clear();
        edges.glides.extend(glides);
        edges.glides.sort_unstable_by_key(|g| g.owner);
        let entries = c.drawing.entries();
        let mut tell = |glide: &Running| {
            let Some(at) = c.drawing.position(glide.item, glide.owner) else { return };
            let mut next = at + 1;
            while next < entries[at as usize].end {
                self.changed.push(next);
                next = entries[next as usize].end;
            }
        };
        let mut before = edges.before.iter().peekable();
        for glide in &mut edges.glides {
            while let Some(old) = before.next_if(|old| old.owner < glide.owner) {
                if old.end() > c.now {
                    tell(old);
                }
            }
            match before.next_if(|old| old.owner == glide.owner).filter(|old| widens_alike(old, glide)) {
                Some(old) => glide.id = old.id,
                None => tell(glide),
            }
        }
        before.filter(|old| old.end() > c.now).for_each(tell);
        self.edges = Some(edges).filter(|e| !e.glides.is_empty());
    }

    #[inline(never)]
    fn edge(&self, glides: &[Running], item: u32, own: &[Running]) -> Option<Running> {
        if glides.is_empty() {
            return None;
        }
        let sent = self.sent.get(item as usize)?.as_ref()?;
        let glide = &glides[glides.binary_search_by_key(&sent.parent, |g| g.owner).ok()?];
        let by = glide.from[2] - glide.to[2];
        let places = [(FRAME, 0), (SHIFT, 25), (OFFSET, 5)];
        let across = |property: u32| own.iter().find(|r| r.property == property && r.components & ACROSS != 0);
        let alike = |r: &&Running| plays_along(r, glide);
        if let Some(r) = places.iter().find_map(|p| across(p.0).filter(alike)) {
            let mut both = *r;
            both.from[0] += by;
            both.id = mix(mix(0, glide.id), r.id);
            both.dead = both.rests();
            return Some(both);
        }
        let tracks = self.tracks(item);
        let played = |p: u32| tracks.iter().any(|t| t.property == p && t.components & ACROSS != 0);
        let &(property, at) = places.iter().find(|p| across(p.0).is_none() && !played(p.0))?;
        let rest = if property == FRAME { 0.0 } else { sent.values[at] };
        Some(Running {
            id: mix(mix(mix(0, glide.id), u64::from(property)), rest.to_bits()),
            item,
            owner: sent.id,
            property,
            components: ACROSS,
            from: [rest + by, 0.0, 0.0, 0.0],
            to: [rest, 0.0, 0.0, 0.0],
            ..*glide
        })
    }
}
