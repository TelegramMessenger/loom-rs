use crate::curve::{Curve, EASE_OUT};
use crate::drawing::{CHANGE_ADDED, Drawing, Look, Style};
use crate::items::{Items, NO_ITEM};
use crate::layout::{Layout, Rect};
use crate::{Document, PropKey};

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

const COLOR: usize = 0;
const PROPERTIES: [(u32, usize, usize); 12] = [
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
];
const SIZE: usize = 24;

type Values = [f64; SIZE];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Running {
    pub id: u64,
    pub item: u32,
    pub owner: u64,
    pub property: u32,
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
}

pub struct Changes<'a> {
    pub document: &'a Document,
    pub items: &'a Items,
    pub drawing: &'a Drawing,
    pub layout: &'a Layout,
    pub now: f64,
    pub animation: f64,
    pub structural: f64,
    pub still: bool,
}

#[derive(Default)]
pub struct Animations {
    sent: Vec<Option<Sent>>,
    runs: Vec<Running>,
    fresh: Vec<Running>,
    changed: Vec<u32>,
    made: u64,
    until: f64,
    animation: f64,
}

fn color(c: u32) -> [f64; 4] {
    [c >> 24, (c >> 16) & 255, (c >> 8) & 255, c & 255].map(|v| f64::from(v) / 255.0)
}

fn read(values: &Values, offset: usize, len: usize) -> [f64; 4] {
    if len == COLOR {
        return color(values[offset] as u32);
    }
    let mut out = [0.0; 4];
    out[..len].copy_from_slice(&values[offset..offset + len]);
    out
}

fn values(look: &Look, frame: Rect) -> Values {
    let mut v = [0.0; SIZE];
    v[..4].copy_from_slice(&[frame.x, frame.y, frame.width, frame.height]);
    let Some(s) = look.style.as_deref() else {
        v[4] = 1.0;
        v[7] = 1.0;
        v[8] = 1.0;
        return v;
    };
    v[4] = s.opacity;
    v[5..7].copy_from_slice(&[s.offset.0, s.offset.1]);
    v[7..9].copy_from_slice(&[s.scale.0, s.scale.1]);
    v[9] = s.rotation;
    v[10..12].copy_from_slice(&[s.tilt.0, s.tilt.1]);
    v[12..16].copy_from_slice(&s.corners_in(frame.width, frame.height));
    v[16] = f64::from(s.background);
    if let Some(b) = &s.border {
        v[17] = f64::from(b.color);
        let w = b.widths;
        v[18] = if w.iter().all(|x| *x == w[0]) { w[0] } else { f64::NAN };
    }
    if let Some(h) = &s.shadow {
        v[19..23].copy_from_slice(&[h.opacity, h.radius, h.x, h.y]);
    }
    v[23] = s.blur;
    v
}

fn same(a: &[f64], b: &[f64]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

impl Animations {
    pub fn runs(&self, item: u32) -> &[Running] {
        let first = self.runs.partition_point(|r| r.item < item);
        let last = first + self.runs[first..].partition_point(|r| r.item == item);
        &self.runs[first..last]
    }

    pub fn changed(&self) -> &[u32] {
        &self.changed
    }

    pub fn animation(&self) -> f64 {
        self.animation
    }

    pub fn moving_until(&self) -> f64 {
        self.until
    }

    pub fn frame_at(&self, item: u32, frame: Rect, now: f64) -> Rect {
        match self.runs(item).iter().find(|r| r.property == FRAME) {
            Some(r) => {
                let [x, y, width, height] = r.value(now);
                Rect { x: frame.x + x - r.to[0], y: frame.y + y - r.to[1], width, height }
            }
            None => frame,
        }
    }

    pub fn style_at(&self, item: u32, style: Option<&Style>, now: f64) -> Option<Style> {
        let runs = self.runs(item);
        if !runs.iter().any(|r| matches!(r.property, OFFSET | SCALE | ROTATION | TILT)) {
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
                matrix: s.matrix,
                ..Style::default()
            },
            None => Style::default(),
        };
        for r in runs {
            let [a, b, ..] = r.value(now);
            match r.property {
                OFFSET => out.offset = (a, b),
                SCALE => out.scale = (a, b),
                ROTATION => out.rotation = a,
                TILT => out.tilt = (a, b),
                _ => {}
            }
        }
        Some(out)
    }

    fn find(&self, item: u32, property: u32) -> Option<usize> {
        self.runs.binary_search_by_key(&(item, property), |r| (r.item, r.property)).ok()
    }

    pub fn update(&mut self, c: &Changes) {
        let now = c.now;
        self.changed.clear();
        if c.drawing.restructured() {
            for (item, slot) in self.sent.iter_mut().enumerate() {
                if slot.as_ref().is_some_and(|s| c.drawing.position(item as u32, s.id).is_none()) {
                    *slot = None;
                }
            }
        }
        let sent = &self.sent;
        self.runs.retain(|r| {
            r.end() > now && sent.get(r.item as usize).and_then(Option::as_ref).is_some_and(|s| s.id == r.owner)
        });
        let (level, everything) = if c.still {
            (None, false)
        } else if c.animation > 0.0 {
            (Some(Curve::timed(EASE_OUT, c.animation)), true)
        } else if c.structural > 0.0 && c.drawing.structure() {
            (Some(Curve::timed(EASE_OUT, c.structural)), false)
        } else {
            (None, false)
        };
        self.animation = level.map_or(0.0, |l| l.duration);
        let entries = c.drawing.entries();
        for &(position, what) in c.drawing.changes() {
            let entry = &entries[position as usize];
            let item = entry.item;
            let new = values(c.drawing.look(entry), c.layout.frame(item));
            let parent = if entry.parent == NO_ITEM { 0 } else { entries[entry.parent as usize].id };
            if self.sent.len() <= item as usize {
                self.sent.resize_with(item as usize + 1, || None);
            }
            let fresh = what & CHANGE_ADDED != 0 || self.sent[item as usize].as_ref().is_none_or(|s| s.id != entry.id);
            if fresh {
                self.sent[item as usize] = Some(Sent { id: entry.id, parent, values: new });
                let first = self.runs.partition_point(|r| r.item < item);
                for r in self.runs[first..].iter_mut().take_while(|r| r.item == item) {
                    r.dead = true;
                }
                continue;
            }
            let Some(old) = self.sent[item as usize].take() else { continue };
            let rehosted = old.parent != parent;
            let curve_of = |key| {
                if c.still || rehosted {
                    return None;
                }
                c.items.value_of(c.document, item, key).and_then(|v| Curve::parse(&v))
            };
            let own = curve_of(PropKey::Animation);
            let recolor = curve_of(PropKey::ColorAnimation);
            let mut touched = false;
            for (property, offset, len) in PROPERTIES {
                let width = if len == COLOR { 1 } else { len };
                if same(&old.values[offset..offset + width], &new[offset..offset + width]) {
                    continue;
                }
                let to = read(&new, offset, len);
                let existing = self.find(item, property).filter(|&i| !self.runs[i].dead);
                let mut curve = if rehosted {
                    None
                } else if len == COLOR && recolor.is_some() {
                    recolor
                } else if own.is_some() {
                    own
                } else if everything || property == FRAME {
                    level
                } else {
                    None
                };
                let from = existing.map_or_else(|| read(&old.values, offset, len), |i| self.runs[i].value(now));
                if from.iter().chain(&to).any(|v| v.is_nan()) {
                    curve = None;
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
                            self.runs[i].to = to;
                            self.runs[i].id = self.made;
                        }
                        touched = true;
                    }
                    (None, None) => {}
                }
            }
            self.sent[item as usize] = Some(Sent { id: old.id, parent, values: new });
            if touched {
                self.changed.push(position);
            }
        }
        self.runs.retain(|r| !r.dead);
        if !self.fresh.is_empty() {
            self.runs.append(&mut self.fresh);
            self.runs.sort_unstable_by_key(|r| (r.item, r.property));
        }
        self.until = self.runs.iter().map(Running::end).fold(f64::NEG_INFINITY, f64::max);
    }
}
