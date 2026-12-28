use std::mem;

use super::containers::in_order;
use super::shape::rows_around;
use super::{
    ANCHORS, Anchors, Env, Extent, Layout, Motion, Move, NONE, ON_A_PAGE, PAGES_PASSED, Region, Scrolling, Size, Stood,
    Window,
};
use crate::NodeKind;
use crate::heights::Hint;
use crate::items::{Items, NO_ITEM};
use crate::limits::COLLECTION_ITEMS;

impl Layout {
    pub(super) fn record(&mut self, e: u32, width: f64, height: f64, page: f64) {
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

    pub(super) fn in_tree(&self, e: u32) -> bool {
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

    pub(super) fn inside(&self, e: u32, scroll: u32) -> bool {
        let mut at = self.nodes[e as usize].parent;
        while at != NONE && at != scroll {
            at = self.nodes[at as usize].parent;
        }
        at == scroll
    }

    pub(super) fn anchor(&self, scroll: u32, top: f64) -> Anchors {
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

    pub(super) fn owner(&self, e: u32) -> u32 {
        let mut at = self.nodes[e as usize].parent;
        while at != NONE && !self.nodes[at as usize].kind.is_scroll() {
            at = self.nodes[at as usize].parent;
        }
        at
    }

    pub(super) fn within(&self, e: u32, scroll: u32) -> (f64, f64) {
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

    pub(super) fn along(&self, e: u32, scroll: u32) -> f64 {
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

    pub(super) fn start_in(&self, e: u32, scroll: u32, across: bool) -> f64 {
        if across { self.along(e, scroll) } else { self.within(e, scroll).1 }
    }

    pub(super) fn live_scroll(&self, k: usize) -> bool {
        let s = &self.scrolls[k];
        !s.free
            && s.laid
            && self.nodes.get(s.item as usize).is_some_and(|n| n.live && n.id == s.id && n.scroll == k as u32)
    }

    pub(super) fn go(&mut self, k: usize, to: f64, motion: Motion) {
        let motion = if self.moves_at_once() { Motion::Jump } else { motion };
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

    pub(super) fn follow(&mut self, env: &mut Env) {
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
                let count = self.page_count(e);
                let s = &mut self.scrolls[k];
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
            if self.shape(host).pager {
                self.follow_pages(env.items, r, &rows);
                continue;
            }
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

    fn follow_pages(&mut self, items: &Items, r: usize, built: &[u64]) {
        let Region { item, host, list, is_whole, .. } = self.regions[r];
        let k = self.nodes[host as usize].scroll as usize;
        self.windows.retain(|w| w.item != item);
        if list.len == 0 || k >= self.scrolls.len() {
            return;
        }
        let s = &self.scrolls[k];
        let width = s.page;
        let last = list.len - 1;
        let shown_at = |x: f64| {
            let page = if width > 0.0 { x / width } else { s.selected as f64 };
            let page = if (page - page.round()).abs() < ON_A_PAGE { page.round() } else { page };
            ((page.floor() as u64).min(last), (page.ceil() as u64).min(last) + 1)
        };
        let beside = |(from, to): (u64, u64), pages: u64| (from.saturating_sub(pages), (to + pages).min(list.len));
        let mut aim = shown_at(s.near(width));
        let mut pin = items.pinned_row(item).map_or((0, 0), |row| (row, row + 1));
        let now = shown_at(s.at);
        let both = (aim.0.min(now.0), aim.1.max(now.1));
        if both.1 - both.0 <= PAGES_PASSED {
            aim = both;
        } else if pin.0 == pin.1 {
            pin = now;
        }
        let (mut build, mut keep, mut leave) = (beside(aim, 1), beside(aim, 2), beside(aim, 3));
        if is_whole {
            build = (0, list.len.min(COLLECTION_ITEMS as u64));
            (keep, leave) = (build, build);
        }
        let has = |(from, to): (u64, u64)| {
            let within = built.partition_point(|&x| x < to) - built.partition_point(|&x| x < from);
            within as u64 == to - from
        };
        let is_near = |x: &u64| (leave.0..leave.1).contains(x) || (pin.0..pin.1).contains(x);
        if !has(build) || !has(pin) || !built.iter().all(is_near) {
            let scrolls = !built.is_empty();
            let window = Window { item, from: build.0, to: build.1, keep, pin, top: now.0, sticks: false, scrolls };
            self.windows.push(window);
        }
        let from = built.partition_point(|&x| x < build.0);
        let ready = built[from..].iter().zip(build.0..).take_while(|(a, b)| **a == *b).count() as u64;
        let extent = &mut self.scrolls[k].extent;
        extent.ready_from = build.0 as f64 * width;
        if build.0 + ready < list.len {
            extent.ready_to = (build.0 + ready) as f64 * width;
        }
    }

    pub(super) fn row_gap(&self, host: u32) -> f64 {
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

    pub(super) fn row_place(&self, scroll: u32, r: usize, row: u64) -> Option<(f64, f64, bool)> {
        let region = self.regions.get(r).filter(|g| !g.free)?;
        let host = region.host;
        let is_inside = host != NONE && (host == scroll || self.inside(host, scroll));
        if !is_inside || !self.in_tree(host) || row >= region.list.len {
            return None;
        }
        if self.shape(host).pager {
            let k = self.nodes[host as usize].scroll as usize;
            let width = self.scrolls.get(k)?.page;
            return Some((row as f64 * width, width, true));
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

    pub(super) fn aim_span(&self, k: usize, scroll: u32, start: f64, length: f64, edge: &str, max: f64) -> Option<f64> {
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
}
