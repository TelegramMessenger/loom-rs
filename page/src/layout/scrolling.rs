use std::mem;
use std::rc::Rc;

use super::{
    Aim, Anchors, Env, INF, LINE, Layout, Motion, NEAR, NO_ROW, NONE, PAGE_OVERLAP, Paged, Region, Sticky, Stood,
    Window,
};
use crate::items::{NO_ITEM, Piece, RowEdit, added_rows, edited};
use crate::{LongList, NodeKind, PropKey, Value};

impl Layout {
    pub fn load_more(&self, into: &mut Vec<(u32, u32, f64)>) {
        for &i in &self.listed {
            let n = &self.nodes[i as usize];
            if !self.shapes[n.shape as usize].load_more || !self.is_shown(i) {
                continue;
            }
            let scroll = if n.kind == NodeKind::Scroll { i } else { self.owner(i) };
            if scroll == NONE || self.nodes[scroll as usize].kind != NodeKind::Scroll {
                continue;
            }
            let k = self.nodes[scroll as usize].scroll as usize;
            if k >= self.scrolls.len() || !self.live_scroll(k) || !self.scrolls[k].laid {
                continue;
            }
            let s = &self.scrolls[k];
            let f = &self.nodes[scroll as usize];
            let end = if scroll == i {
                s.content.h - self.shapes[f.shape as usize].inset_bottom
            } else {
                self.start_in(i, scroll, false) + n.frame.height
            };
            let is_above = scroll != i && s.at > 0.0 && end <= s.at + 0.5;
            into.push((i, scroll, if is_above { f64::INFINITY } else { end - s.at - f.frame.height }));
        }
    }

    pub fn holds(&self, item: u32, id: u64) -> bool {
        self.nodes.get(item as usize).is_some_and(|n| n.live && n.id == id)
    }

    pub fn short_of_rows(&self, item: u32) -> bool {
        let Some(s) = self.scrolls.get(self.nodes[item as usize].scroll as usize) else { return false };
        if !self.regions.iter().any(|r| !r.free && (self.owner(r.host) == item || r.host == item)) {
            return false;
        }
        let f = self.nodes[item as usize].frame;
        let viewport = if self.nodes[item as usize].kind == NodeKind::Hscroll { f.width } else { f.height };
        let e = s.extent;
        let length = e.max + viewport;
        let near = s.near(viewport);
        let early = e.ready_from > e.min + 0.5 && near - viewport < e.ready_from;
        let late = e.ready_to < length - 0.5 && near + 2.0 * viewport > e.ready_to;
        let far = e.ready_from < near - 2.0 * viewport || e.ready_to > near + 3.0 * viewport;
        early || late || far
    }

    pub fn edit_rows(&mut self, edits: &[RowEdit]) {
        for edit in edits {
            for r in 0..self.regions.len() {
                let region = &mut self.regions[r];
                if region.free || region.list.id != edit.list {
                    continue;
                }
                let columns = region.columns.max(1);
                if edit.moved != NO_ITEM && (region.item != edit.moved || columns == 1) {
                    if region.item == edit.moved {
                        self.shift_rows(r, edit);
                    }
                    continue;
                }
                let item = region.item;
                let pieces = edited(region.list.len, &edit.changes);
                self.inserted.extend(added_rows(&pieces).map(|(from, to)| (item, from, to)));
                if let [(first, removed, added)] = edit.changes[..]
                    && columns == 1
                {
                    region.heights.remove(first, removed);
                    region.heights.insert(first, added);
                } else if columns == 1 {
                    region.heights.edit(&pieces);
                } else {
                    let line = edit.changes.iter().map(|c| c.0).min().unwrap_or(0) / columns;
                    let lines = region.heights.len();
                    region.heights.remove(line, lines.saturating_sub(line));
                    region.heights.insert(line, edit.len.div_ceil(columns).saturating_sub(line));
                }
                region.list = LongList { len: edit.len, version: region.list.version + 1, ..region.list };
                let (host, key) = (region.host, region.key);
                if host != NONE {
                    self.remark.push(host);
                }
                self.move_rows(r as u32, key, &pieces);
            }
        }
    }

    fn shift_rows(&mut self, r: usize, edit: &RowEdit) {
        let [(from, 1, 0), (to, 0, 1)] = edit.changes[..] else { return };
        let moved = |row: u64| match row {
            _ if row == from => to,
            _ if from < to && (from + 1..=to).contains(&row) => row - 1,
            _ if to < from && (to..from).contains(&row) => row + 1,
            _ => row,
        };
        let region = &mut self.regions[r];
        region.heights.shift(from, to);
        let (host, key, item) = (region.host, region.key, region.item);
        if host != NONE {
            self.remark.push(host);
        }
        for p in self.inserted.iter_mut().filter(|p| p.0 == item && p.1 < p.2) {
            let (first, last) = (p.1, p.2 - 1);
            let ends = [first, last, (first + 1).min(last), last.saturating_sub(1).max(first)].map(moved);
            *p = (p.0, ends.into_iter().fold(u64::MAX, u64::min), ends.into_iter().fold(0, u64::max) + 1);
        }
        self.inserted.push((item, to, to + 1));
        for inner in &mut self.regions {
            if !inner.free && inner.parent.0 == r as u32 && inner.parent.1 != NO_ROW {
                inner.parent.1 = moved(inner.parent.1);
            }
        }
        let inside: Vec<(u64, u64, u32)> = self.unbuilt.keys().filter(|at| at.0 == key).copied().collect();
        let rows: Vec<Region> = inside.iter().filter_map(|at| self.unbuilt.remove(at)).collect();
        for (at, inner) in inside.iter().zip(rows) {
            self.unbuilt.insert((key, moved(at.1), at.2), inner);
        }
    }

    fn move_rows(&mut self, region: u32, key: u64, pieces: &[Piece]) {
        let mut place = 0;
        let kept = pieces.iter().filter_map(|&(is_kept, first, len)| {
            place += len;
            is_kept.then_some((first, len, place - len))
        });
        let kept: Vec<(u64, u64, u64)> = kept.collect();
        let moved = |row: u64| {
            let k = kept.partition_point(|piece| piece.0 <= row);
            let piece = k.checked_sub(1).map(|k| kept[k]).filter(|&(first, len, _)| row < first + len);
            piece.map_or(NO_ROW, |(first, _, place)| place + row - first)
        };
        for inner in &mut self.regions {
            if !inner.free && inner.parent.0 == region {
                inner.parent.1 = moved(inner.parent.1);
            }
        }
        let inside: Vec<(u64, u64, u32)> = self.unbuilt.keys().filter(|at| at.0 == key).copied().collect();
        let rows: Vec<Region> = inside.iter().filter_map(|at| self.unbuilt.remove(at)).collect();
        let mut gone = Vec::new();
        for (at, inner) in inside.iter().zip(rows) {
            match moved(at.1) {
                NO_ROW => gone.push(inner.key),
                row => {
                    self.unbuilt.insert((key, row, at.2), inner);
                }
            }
        }
        self.forget(gone);
    }

    pub fn take_windows(&mut self, into: &mut Vec<Window>) {
        into.append(&mut self.windows);
    }

    pub fn stop_settling(&mut self) {
        if !self.unsettled() {
            self.settling = None;
        }
    }

    pub fn unsettled(&self) -> bool {
        !self.windows.is_empty() || !self.remark.is_empty()
    }

    pub(super) fn reveal(&mut self, env: &mut Env, k: usize, opened: bool) {
        let e = self.scrolls[k].item;
        let named = env.items.value_of(env.document, e, PropKey::Text);
        let s = &mut self.scrolls[k];
        let content = s.content.w;
        let Some(Value::String(id)) = named.filter(|id| id.as_str() != Some("")) else {
            if s.revealed.as_ref().is_some_and(|(r, _)| !r.is_empty()) {
                s.revealed = Some((Rc::from(""), content));
            }
            return;
        };
        if s.revealed.as_ref().is_some_and(|(r, w)| *r == id && *w == content) {
            return;
        }
        let viewport = self.nodes[e as usize].frame.width;
        if viewport <= 0.0 {
            return;
        }
        let Some(target) = self.find_in(env, e, &id) else { return };
        let s = &mut self.scrolls[k];
        let had = s.revealed.replace((id, content)).is_some();
        if content < viewport {
            return;
        }
        let max = s.extent.max;
        let visible = s.rest;
        let x = self.along(target, e);
        let width = self.nodes[target as usize].frame.width;
        let offset = if self.shapes[self.nodes[e as usize].shape as usize].centred {
            (x + width / 2.0 - viewport / 2.0).clamp(0.0, max)
        } else {
            if x >= visible - 0.5 && x + width <= visible + viewport + 0.5 {
                return;
            }
            let mut to = x;
            if width <= viewport {
                to = if x + width > viewport / 2.0 { x - ((viewport - width) / 2.0).floor() } else { 0.0 };
            }
            to.clamp(0.0, max).round()
        };
        if offset != visible {
            self.go(k, offset, if had && opened { Motion::Spring } else { Motion::Jump });
        }
    }

    fn stick(&mut self, item: u32, sticky: Option<Sticky>) {
        let was = mem::replace(&mut self.nodes[item as usize].sticky, sticky.map(Box::new));
        if let Some(on_screen) = self.on_screen_mut() {
            on_screen.sticky.push((item, was.map(|s| *s)));
        }
    }

    pub(super) fn settle_sticky(&mut self) {
        let mut listed = mem::take(&mut self.listed);
        listed.retain(|&i| {
            let n = &self.nodes[i as usize];
            let keep = n.live && self.shapes[n.shape as usize].listed();
            if !keep {
                if n.sticky.is_some() {
                    self.stuck.push(i);
                }
                self.stick(i, None);
                self.nodes[i as usize].listed = false;
            }
            keep
        });
        for &i in &listed {
            let n = &self.nodes[i as usize];
            let mut sticky = None;
            if self.shapes[n.shape as usize].sticky != 0 && n.parent != NONE && self.in_tree(i) {
                let scroll = self.owner(i);
                if scroll != NONE && self.nodes[scroll as usize].kind == NodeKind::Scroll {
                    let p = n.parent;
                    let parent = &self.nodes[p as usize];
                    let (s, l) = parent.kids;
                    let kids = &self.kids[s as usize..(s + l) as usize];
                    let after = kids.iter().position(|&c| c == i).map_or(&[][..], |at| &kids[at + 1..]);
                    let next = after.iter().find(|&&c| self.shapes[self.nodes[c as usize].shape as usize].sticky != 0);
                    let height = n.shown.height;
                    let limit = if self.shapes[n.shape as usize].sticky == 2 {
                        INF
                    } else {
                        match next {
                            Some(&c) => self.nodes[c as usize].shown.y - height,
                            None => parent.shown.height - self.shapes[parent.shape as usize].padding.bottom - height,
                        }
                    };
                    let owner = &self.nodes[scroll as usize];
                    sticky =
                        Some(Sticky { scroll: owner.id, inset: self.shapes[owner.shape as usize].inset_top, limit });
                }
            }
            if self.nodes[i as usize].sticky.as_deref() != sticky.as_ref() {
                self.stick(i, sticky);
                self.stuck.push(i);
            }
        }
        self.listed = listed;
        self.stuck.sort_unstable();
        self.stuck.dedup();
    }

    fn find_in(&self, env: &Env, from: u32, id: &str) -> Option<u32> {
        let mut walk = vec![from];
        while let Some(e) = walk.pop() {
            if e != from && env.items.value_of(env.document, e, PropKey::Id).is_some_and(|v| v.as_str() == Some(id)) {
                return Some(e);
            }
            for i in (0..self.count(e)).rev() {
                let c = self.kid(e, i);
                if !self.nodes[c as usize].lost {
                    walk.push(c);
                }
            }
        }
        None
    }

    pub fn find(&self, env: &Env, id: &str) -> Option<u32> {
        if self.root == NONE {
            return None;
        }
        if env.items.value_of(env.document, self.root, PropKey::Id).is_some_and(|v| v.as_str() == Some(id)) {
            return Some(self.root);
        }
        self.find_in(env, self.root, id)
    }

    pub fn scroll_to(&mut self, env: &Env, id: &str, aim: &Aim, animated: bool) -> Option<u32> {
        let e = self.find(env, id)?;
        self.scroll_at(e, aim, animated)
    }

    pub fn has_scrolled(&self) -> bool {
        self.scrolled
    }

    pub fn end_scrolls(&mut self) {
        self.turn = self.turn.wrapping_add(1);
        if mem::take(&mut self.scrolled) {
            for s in &mut self.scrolls {
                s.scrolled = false;
            }
        }
    }

    pub fn scroll_item(&self, id: u64) -> Option<u32> {
        (0..self.scrolls.len()).find(|&k| self.scrolls[k].id == id && self.live_scroll(k)).map(|k| self.scrolls[k].item)
    }

    pub fn scroll_at(&mut self, e: u32, aim: &Aim, animated: bool) -> Option<u32> {
        if e as usize >= self.nodes.len() {
            return None;
        }
        self.settling = None;
        if *aim == Aim::Near {
            self.settling = Some((e, self.nodes[e as usize].id, Aim::Near, animated));
            return self.show(e, animated);
        }
        let kind = self.nodes[e as usize].kind;
        let scroll = if kind.is_scroll() { e } else { self.owner(e) };
        if scroll == NONE {
            return None;
        }
        let k = self.nodes[scroll as usize].scroll as usize;
        if k >= self.scrolls.len() || !self.live_scroll(k) {
            return None;
        }
        let n = &self.nodes[scroll as usize];
        let across = n.kind == NodeKind::Hscroll;
        let motion = if animated && matches!(aim, Aim::Line(_)) { Motion::Line } else { self.motion(scroll, animated) };
        let max = self.scrolls[k].extent.max;
        self.scrolls[k].aimed = None;
        let to = match aim {
            Aim::Offset(o) if scroll == e => o.clamp(0.0, max),
            Aim::Page(pages) if scroll == e => {
                let shape = &self.shapes[n.shape as usize];
                let (viewport, insets) =
                    if across { (n.frame.width, 0.0) } else { (n.frame.height, shape.inset_top + shape.inset_bottom) };
                let page = (viewport - insets - PAGE_OVERLAP).max(1.0);
                (self.scrolls[k].rest + pages * page).clamp(0.0, max)
            }
            Aim::Line(lines) if scroll == e => {
                let shape = &self.shapes[n.shape as usize];
                let shows = (n.frame.height - shape.inset_top - shape.inset_bottom).max(1.0);
                (self.scrolls[k].rest + lines * LINE * shows).clamp(0.0, max)
            }
            Aim::Offset(o) => {
                let start = self.start_in(e, scroll, across);
                self.aim_span(k, scroll, start + o, 0.0, "top", max)?
            }
            Aim::Page(_) | Aim::Line(_) | Aim::Near => return None,
            &Aim::Inside(nth, row, inside) => {
                let r = self.regions_of(e, scroll).nth(nth)?;
                let (start, length, exact) = self.row_place(scroll, r, row)?;
                if !exact {
                    self.scrolls[k].aimed = Some((r, row, "top".into(), inside, motion));
                }
                self.aim_span(k, scroll, start + inside, length, "top", max)?
            }
            Aim::Edge(a) if scroll == e => {
                self.settling = Some((e, n.id, aim.clone(), animated));
                if matches!(&**a, "bottom" | "trailing" | "end") { max } else { 0.0 }
            }
            Aim::Edge(a) => {
                let f = self.nodes[e as usize].frame;
                let start = self.start_in(e, scroll, across);
                let length = if across { f.width } else { f.height };
                self.aim_span(k, scroll, start, length, a, max)?
            }
            Aim::Row(row, a) => {
                let r = self.regions_of(e, scroll).next()?;
                let (start, length, exact) = self.row_place(scroll, r, *row)?;
                if !exact {
                    self.scrolls[k].aimed = Some((r, *row, a.clone(), 0.0, motion));
                }
                self.aim_span(k, scroll, start, length, a, max).unwrap_or(self.scrolls[k].rest)
            }
        };
        self.go(k, to, motion);
        Some(scroll)
    }

    pub fn shows_row(&self, list: u32, row: u64) -> bool {
        let scroll = self.owner(list);
        scroll != NONE && self.regions_of(list, scroll).next().is_some_and(|r| self.row_place(scroll, r, row).is_some())
    }

    pub fn shows(&self, e: u32) -> bool {
        self.in_tree(e) && self.owner(e) != NONE
    }

    pub fn scroll_to_views(&mut self, views: &[u32], edge: &str, animated: bool) -> Option<u32> {
        self.settling = None;
        let scroll = self.owner(*views.first()?);
        let k = self.nodes.get(scroll as usize)?.scroll as usize;
        if k >= self.scrolls.len() || !self.live_scroll(k) {
            return None;
        }
        let across = self.kind(scroll) == NodeKind::Hscroll;
        let spans = views.iter().filter(|&&e| self.owner(e) == scroll).map(|&e| {
            let f = self.nodes[e as usize].frame;
            let start = self.start_in(e, scroll, across);
            (start, start + if across { f.width } else { f.height })
        });
        let (start, end) = spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        let max = self.scrolls[k].extent.max;
        self.scrolls[k].aimed = None;
        let to = self.aim_span(k, scroll, start, end - start, edge, max)?;
        self.go(k, to, self.motion(scroll, animated));
        Some(scroll)
    }

    fn motion(&self, scroll: u32, animated: bool) -> Motion {
        let n = &self.nodes[scroll as usize];
        match (animated, n.kind == NodeKind::Hscroll, self.shapes[n.shape as usize].pager) {
            (false, ..) => Motion::Jump,
            (true, false, _) => Motion::Ease,
            (true, true, false) => Motion::Spring,
            (true, true, true) => Motion::Page,
        }
    }

    fn regions_of(&self, e: u32, scroll: u32) -> impl Iterator<Item = usize> + '_ {
        (0..self.regions.len()).filter(move |&r| {
            let g = &self.regions[r];
            let outer = g.parent.0 == NONE;
            !g.free && (g.item == e || (outer && (g.host == e || (scroll == e && self.owner(g.host) == e))))
        })
    }

    fn landmarks(&self) -> Vec<u32> {
        let mut found = Vec::new();
        let mut walk = Vec::new();
        if self.root != NONE {
            walk.push(self.root);
        }
        while let Some(e) = walk.pop() {
            let is_host = self.regions.iter().any(|g| !g.free && g.host == e && g.parent.0 == NONE);
            if self.kind(e).is_scroll() || is_host {
                found.push(e);
            }
            let kids = (0..self.count(e)).rev().map(|i| self.kid(e, i));
            walk.extend(kids.filter(|&c| self.nodes[c as usize].lazy == NONE && !self.nodes[c as usize].lost));
        }
        found
    }

    pub fn landmark(&self, order: usize) -> Option<u32> {
        self.landmarks().get(order).copied()
    }

    pub fn resting(&self) -> Vec<(u32, usize, Aim)> {
        let landmarks = self.landmarks();
        let order = |e: u32| landmarks.iter().position(|&l| l == e);
        let mut out = Vec::new();
        for &e in &landmarks {
            let n = &self.nodes[e as usize];
            let shape = &self.shapes[n.shape as usize];
            let Some(s) = self.scrolls.get(n.scroll as usize).filter(|s| s.id == n.id && !s.free) else { continue };
            if shape.pager || (shape.bottom && s.held) || !self.in_tree(e) {
                continue;
            }
            let at = s.at.clamp(0.0, s.extent.max.max(0.0));
            let top = at + if n.kind == NodeKind::Hscroll { 0.0 } else { shape.inset_top };
            let hosts = landmarks.iter().copied().filter(|&h| h != e && self.owner(h) == e);
            let mut rows = hosts.filter_map(|host| {
                self.regions_of(host, e).enumerate().filter_map(|(nth, r)| self.row_under(e, host, nth, r, top)).last()
            });
            let (place, aim) = rows.next_back().unwrap_or((e, Aim::Offset(at)));
            out.extend(order(place).map(|order| (place, order, aim)));
        }
        out
    }

    fn row_under(&self, scroll: u32, host: u32, nth: usize, r: usize, top: f64) -> Option<(u32, Aim)> {
        let region = &self.regions[r];
        let (first, ..) = self.row_place(scroll, r, 0)?;
        if top <= first {
            return None;
        }
        let row = region.heights.row_at(top - first, self.row_gap(host)) * region.columns.max(1);
        let row = row.min(region.list.len - 1);
        let (start, ..) = self.row_place(scroll, r, row)?;
        Some((host, Aim::Inside(nth, row, top - start)))
    }

    fn show(&mut self, e: u32, animated: bool) -> Option<u32> {
        if !self.is_shown(e) {
            return None;
        }
        let mut f = self.nodes[e as usize].frame;
        let mut innermost = None;
        let mut at = self.nodes[e as usize].parent;
        while at != NONE {
            let n = &self.nodes[at as usize];
            let (own, kind, scroll) = (n.frame, n.kind, n.scroll as usize);
            let shape = self.shapes[n.shape as usize];
            if kind.is_scroll() && scroll < self.scrolls.len() && self.live_scroll(scroll) {
                innermost = innermost.or(Some(at));
                let across = kind == NodeKind::Hscroll;
                let turned = across && n.right_to_left();
                let viewport = if across { own.width } else { own.height };
                let (start, length) = match (across, turned) {
                    (true, true) => (viewport - f.x - f.width, f.width),
                    (true, false) => (f.x, f.width),
                    _ => (f.y, f.height),
                };
                let (lo, hi) = if across {
                    (0.0, viewport)
                } else {
                    (shape.inset_top + self.covered(at, e, start), viewport - shape.inset_bottom)
                };
                let spare = NEAR.min((hi - lo - length) / 2.0).max(0.0);
                let (before, after) = (start - spare - lo, start + length + spare - hi);
                let rest = self.scrolls[scroll].rest;
                let to = if length > hi - lo && (before..=after).contains(&rest) {
                    rest
                } else if start - lo < rest {
                    before
                } else if start + length - hi > rest {
                    after.min(before)
                } else {
                    rest
                };
                let to = to.clamp(0.0, self.scrolls[scroll].extent.max.max(0.0));
                if !shape.pager && (to - rest).abs() > 0.5 {
                    self.scrolls[scroll].aimed = None;
                    let motion = match (animated, across) {
                        (false, _) => Motion::Jump,
                        (true, false) => Motion::Ease,
                        (true, true) => Motion::Spring,
                    };
                    self.go(scroll, to, motion);
                }
                let start = start - self.scrolls[scroll].rest;
                let (a, b) = (start.clamp(0.0, viewport), (start + length).clamp(0.0, viewport));
                if turned {
                    (f.x, f.width) = (viewport - b, b - a);
                } else if across {
                    (f.x, f.width) = (a, b - a);
                } else {
                    (f.y, f.height) = (a, b - a);
                }
            }
            f.x += own.x;
            f.y += own.y;
            at = self.nodes[at as usize].parent;
        }
        innermost
    }

    fn covered(&self, scroll: u32, e: u32, start: f64) -> f64 {
        let mut last = (f64::NEG_INFINITY, 0.0);
        for &i in &self.listed {
            let n = &self.nodes[i as usize];
            if n.sticky.is_some() && i != e && self.owner(i) == scroll && !self.inside(e, i) {
                let y = self.within(i, scroll).1;
                if y <= start && y > last.0 {
                    last = (y, n.frame.height);
                }
            }
        }
        last.1
    }

    pub fn scroll_around(&self, item: u32) -> Option<u32> {
        Some(self.owner(item)).filter(|&s| s != NONE)
    }

    pub fn is_grid(&self, item: u32) -> bool {
        self.shape(item).grid
    }

    pub fn place_in_scroll(&self, item: u32, across: bool) -> Option<(f64, f64, f64)> {
        let scroll = self.owner(item);
        let wanted = if across { NodeKind::Hscroll } else { NodeKind::Scroll };
        if scroll == NONE || self.nodes[scroll as usize].kind != wanted {
            return None;
        }
        let (x, y) = (self.along(item, scroll), self.within(item, scroll).1);
        let (f, own) = (self.nodes[item as usize].frame, self.nodes[scroll as usize].frame);
        let k = self.nodes[scroll as usize].scroll as usize;
        let rest = self.scrolls.get(k).filter(|_| self.live_scroll(k))?.rest;
        if across {
            return Some((x - rest, f.width, own.width));
        }
        let shape = self.shape(scroll);
        Some((y - rest - shape.inset_top, f.height, own.height - shape.inset_top - shape.inset_bottom))
    }

    pub fn scrolled(&mut self, id: u64, at: f64, rest: f64, glides: bool) -> Option<(u32, Option<Paged>)> {
        let k = (0..self.scrolls.len()).find(|&k| self.scrolls[k].id == id && self.live_scroll(k))?;
        let (at, rest) = if self.turned_scroll(self.scrolls[k].item) { (0.0 - at, 0.0 - rest) } else { (at, rest) };
        let s = &mut self.scrolls[k];
        let (old_at, old_rest) = (s.at, s.rest);
        let (at, rest) = (at + s.shift, rest + s.shift);
        if (rest - old_rest).abs() > 0.5 {
            s.aimed = None;
            self.settling = None;
        }
        s.at = at;
        s.rest = rest;
        s.stood = Stood { at, rest, end: s.extent.max };
        s.sent = false;
        s.glides = glides;
        s.scrolled |= (at, rest) != (old_at, old_rest);
        self.scrolled |= s.scrolled;
        let item = s.item;
        let shape = self.shapes[self.nodes[item as usize].shape as usize];
        if shape.bottom && self.nodes[item as usize].kind == NodeKind::Scroll {
            s.held = s.heads_to() >= s.extent.max - 0.5;
        }
        if self.nodes[item as usize].kind == NodeKind::Scroll && !shape.pager && at != old_at {
            let resting = at <= 0.5 || (shape.bottom && self.scrolls[k].held);
            self.scrolls[k].anchors = if resting { Anchors::default() } else { self.anchor(item, at) };
        }
        self.moves.retain(|m| m.item != item);
        let s = &self.scrolls[k];
        if !shape.pager || s.page <= 0.0 {
            return Some((item, None));
        }
        self.turn_goes_on(item);
        let s = &self.scrolls[k];
        let page = (rest / s.page).round();
        let paged = if (rest - page * s.page).abs() <= 0.5 && rest != old_rest {
            let last = (self.page_count(item) - 1).max(0);
            Some(Paged::Settling((page as i64).clamp(0, last)))
        } else if at != old_at {
            Some(Paged::Moving(at / s.page))
        } else {
            None
        };
        Some((item, paged))
    }
}
