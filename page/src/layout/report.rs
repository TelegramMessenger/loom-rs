use std::mem;

use super::shape::number;
use super::{FRAMED, FRESH, HELD, Layout, MOVED, NONE, RETEXT, Rect};
use crate::{NodeKind, Record, Value};

const MEASURES: [&str; 10] =
    ["width", "height", "rootX", "rootY", "x", "y", "contentWidth", "contentHeight", "fromBottom", "fromTrailing"];

#[derive(Clone, Copy, PartialEq)]
pub struct Geometry {
    measures: [f64; MEASURES.len()],
    scrolls: bool,
}

impl Geometry {
    pub fn record(&self) -> Value {
        let count = if self.scrolls { MEASURES.len() } else { 4 };
        let pairs = MEASURES.iter().zip(self.measures).take(count);
        Value::Record(Record::from_pairs(pairs.map(|(&name, v)| (name.into(), number(v)))))
    }
}

impl Layout {
    pub fn selected(&self, item: u32) -> i64 {
        let n = &self.nodes[item as usize];
        let last = (self.page_count(item) - 1).max(0);
        self.shapes[n.shape as usize].selection.clamp(0, last)
    }

    pub(super) fn pages_in(&self, pager: u32) -> Option<usize> {
        let is_live = |item: u32, id: u64| self.nodes.get(item as usize).is_some_and(|n| n.live && n.id == id);
        self.shape(pager).pager.then_some(())?;
        self.regions.iter().position(|r| !r.free && r.host == pager && r.parent.0 == NONE && is_live(r.item, r.id))
    }

    pub(super) fn page_count(&self, pager: u32) -> i64 {
        self.pages_in(pager).map_or(self.count(pager) as i64, |r| self.regions[r].list.len as i64)
    }

    pub fn selected_child(&self, item: u32) -> Option<u32> {
        let selected = self.selected(item);
        if self.pages_in(item).is_none() {
            return (self.count(item) > 0).then(|| self.kid(item, selected as usize));
        }
        let mut pages = (0..self.count(item)).map(|i| self.kid(item, i));
        pages.find(|&page| self.nodes[page as usize].row == selected as u64)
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

    pub fn geometry(&self, item: u32) -> Geometry {
        let n = &self.nodes[item as usize];
        let (mut x, mut y) = (0.0, 0.0);
        let mut at = item;
        while at != NONE {
            let f = self.nodes[at as usize].frame;
            x += f.x;
            y += f.y;
            at = self.nodes[at as usize].parent;
        }
        let mut measures = [0.0; MEASURES.len()];
        measures[..4].copy_from_slice(&[n.frame.width, n.frame.height, x, y]);
        let mut scrolls = false;
        if n.kind.is_scroll()
            && let Some(s) = self.scrolls.get(n.scroll as usize).filter(|s| s.id == n.id && !s.free)
        {
            let across = n.kind == NodeKind::Hscroll;
            let (ox, oy) = if across { (s.at, 0.0) } else { (0.0, s.at) };
            let max_y = (s.content.h - n.frame.height).max(0.0);
            let (from_bottom, from_trailing) = (max_y - oy, s.content.w - n.frame.width - ox);
            let scrolled = [ox, oy, s.content.w, s.content.h, from_bottom.max(0.0), from_trailing.max(0.0)];
            measures[4..].copy_from_slice(&scrolled);
            scrolls = true;
        }
        Geometry { measures: measures.map(|v| if v.is_finite() { v } else { 0.0 }), scrolls }
    }

    pub(super) fn report(&mut self, rounded: bool) {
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

    pub(super) fn keep_from_start(&mut self, widened: &mut [(u32, f64)]) {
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

    pub(super) fn reframe<const TURNS: bool>(&mut self, e: u32) {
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
            let was = mem::replace(&mut n.shown, shown);
            if let Some(on_screen) = self.on_screen_mut() {
                on_screen.frames.push((e, was));
            }
            self.framed.push(e);
        }
    }
}
