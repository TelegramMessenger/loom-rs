use std::iter::successors;
use std::mem;

use super::shape::{Shape, shape_of, template_of};
use super::{
    Env, FRESH, INF, KEPT_SCROLLS, Layout, MARKED, NO_ROW, NONE, Node, RIGHT_TO_LEFT, Rect, Region, SEEN, Saved, Size,
    TRANSPARENT, Task,
};
use crate::heights::Heights;
use crate::items::{Items, NO_ITEM};
use crate::{LongList, NodeKind, PropKey};

impl Layout {
    pub fn size_changed(&mut self, item: u32) {
        if !self.remark.contains(&item) {
            self.remark.push(item);
        }
    }

    pub fn update(&mut self, env: &mut Env, everything: bool) {
        self.framed.clear();
        if let Some(s) = self.shifts.as_deref_mut() {
            s.flipped.clear();
            s.shifted.clear();
        }
        self.extended.clear();
        self.stuck.clear();
        if let Some(e) = self.extra.as_deref_mut() {
            e.relifted.clear();
        }
        self.choices = false;
        self.run(env, everything);
    }

    pub fn again(&mut self, env: &mut Env) {
        self.run(env, false);
    }

    pub fn go_on(&mut self, env: &mut Env, everything: bool) {
        self.run(env, everything);
    }

    pub fn is_laid(&self) -> bool {
        self.top != NONE
    }

    fn run(&mut self, env: &mut Env, everything: bool) {
        if !self.has_a_size() {
            return;
        }
        self.stamp += 1;
        if self.tick == u32::MAX {
            self.tick = 0;
            for n in &mut self.nodes {
                n.tick = 0;
                n.marks = 0;
            }
        }
        self.tick += 1;
        self.dirty.clear();
        self.saved.clear();
        self.moved.clear();
        if let Some(s) = self.shifts.as_deref_mut() {
            s.widened.clear();
        }
        self.measured.clear();
        let mut remark = mem::take(&mut self.remark);
        for &e in &remark {
            if self.nodes.get(e as usize).is_some_and(|n| n.live) {
                self.mark(e);
            }
        }
        remark.clear();
        self.remark = remark;
        let mut changes_room = self.resized;
        let top = env.items.root();
        if top == NO_ITEM {
            (self.top, self.root, self.shown_root) = (NONE, NONE, NONE);
            return;
        }
        let fresh_root =
            self.top != top || self.nodes.get(top as usize).is_none_or(|n| !n.live || n.id != env.items.id(top));
        for &i in env.drawing.refreshed() {
            let Some(n) = self.nodes.get(i as usize) else { continue };
            if !n.live || n.id != env.items.id(i) {
                continue;
            }
            let shape = shape_of(env.document, env.items, i);
            let template = template_of(env.items, i);
            if n.transparent() {
                self.enlist(i, &shape);
                self.set_shape(i, template, &shape);
                continue;
            }
            if shape != self.raw[self.nodes[i as usize].shape as usize] {
                let old = &self.raw[self.nodes[i as usize].shape as usize];
                changes_room |= old.tallest().max(shape.tallest()) > self.highest()
                    || old.broadest().max(shape.broadest()) > self.widest();
                self.enlist(i, &shape);
                self.set_shape(i, template, &shape);
                self.mark(i);
                let parent = self.nodes[i as usize].parent;
                if parent != NONE {
                    self.mark(parent);
                }
            }
            let version = env.drawing.version(i) as u32;
            if version != self.nodes[i as usize].version {
                self.nodes[i as usize].version = version;
                self.mark(i);
            }
            let right_to_left = env.drawing.right_to_left(i);
            if right_to_left != self.nodes[i as usize].right_to_left() {
                let shifts = self.shifts.get_or_insert_default();
                shifts.flipped.push((i, self.nodes[i as usize].shown.width));
                shifts.shifted.push(i);
                self.nodes[i as usize].turn(right_to_left);
                self.turns |= right_to_left;
                self.mark(i);
            }
        }
        if fresh_root || env.drawing.structure() {
            self.find_root(env, top);
            self.restructure(env, self.root);
        }
        let root = self.root;
        let everything = mem::take(&mut self.rescaled) || everything;
        if everything {
            for i in 0..self.nodes.len() {
                let n = &mut self.nodes[i];
                if n.live && !n.transparent() {
                    n.cached = 0;
                    n.overflow = false;
                    n.needs_place = true;
                    n.subtree = true;
                }
            }
            self.dirty.clear();
        } else if changes_room {
            self.mark_what_the_room_limits();
        }
        self.decide_whole_pagers_again(everything);
        self.settle(env);
        let view = Size { w: self.width, h: self.height };
        let a = self.size_now(env, root, view);
        let frame = Rect {
            x: 0.0,
            y: 0.0,
            width: if view.w.is_finite() { view.w } else { a.w },
            height: if view.h.is_finite() { view.h } else { a.h },
        };
        let n = &mut self.nodes[root as usize];
        let resized = !n.placed || n.laid.w != frame.width || n.laid.h != frame.height;
        if n.frame != frame || !n.placed {
            for e in [top, root] {
                let n = &mut self.nodes[e as usize];
                n.frame = frame;
                n.placed = true;
                self.moved_node(e);
            }
        }
        let n = &self.nodes[root as usize];
        if resized || n.needs_place || n.subtree {
            self.tasks.push(Task::Place { e: root, start: NONE });
            self.drive(env);
        }
        let rounded = mem::take(&mut self.resized);
        self.report(rounded);
        if let Some(mut shifts) = self.shifts.take() {
            shifts.shifted.extend(shifts.widened.iter().map(|w| w.0));
            if !shifts.widened.is_empty() && (env.drawing.structure() || env.drawing.has_leaving()) {
                self.keep_from_start(&mut shifts.widened);
            }
            self.shifts = Some(shifts);
        }
        self.follow(env);
    }

    fn enlist(&mut self, i: u32, shape: &Shape) {
        let n = &mut self.nodes[i as usize];
        if shape.listed() && !n.listed {
            n.listed = true;
            self.listed.push(i);
        }
    }

    fn find_root(&mut self, env: &mut Env, top: u32) {
        let (document, items) = (env.document, env.items);
        let mut view = top;
        let mut hidden = false;
        let alone = loop {
            let &[inside] = items.children(view) else { break false };
            view = inside;
            match document.nodes[items.node(view) as usize].kind {
                NodeKind::ForEach => break false,
                kind if kind.is_transparent() => {
                    self.ensure(env, view, top);
                    hidden |= self.shapes[self.nodes[view as usize].shape as usize].hidden;
                }
                _ => break items.value_of(document, view, PropKey::Alone).is_some(),
            }
        };
        let root = if alone { view } else { top };
        if self.top == top && self.root != top && self.root != root {
            self.nodes[self.root as usize].parent = top;
        }
        (self.top, self.root, self.shown_root) = (top, root, if alone && hidden { NONE } else { root });
        if alone {
            self.ensure(env, top, NONE);
            self.nodes[top as usize].kids = (0, 0);
        }
    }

    fn restructure(&mut self, env: &mut Env, root: u32) {
        let tick = self.tick;
        let items = env.items;
        self.spare.clear();
        let mut walk = mem::take(&mut self.walk);
        walk.clear();
        walk.push(root);
        let mut flat = mem::take(&mut self.flat);
        while let Some(i) = walk.pop() {
            self.ensure(env, i, NONE);
            let start = self.spare.len();
            let mut retagged = false;
            flat.clear();
            flat.extend(items.children(i).iter().rev().map(|&c| (c, NONE, 0)));
            while let Some((c, region, row)) = flat.pop() {
                self.ensure(env, c, i);
                let n = &mut self.nodes[c as usize];
                if self.shapes[n.shape as usize].hidden {
                    n.kids = (0, 0);
                    continue;
                }
                if n.transparent() {
                    if let Some(list) = items.lazy(c) {
                        let r = self.region(c, items, list, i, (region, row));
                        flat.extend(items.children(c).iter().rev().map(|&x| (x, r, items.row_index(x))));
                    } else {
                        flat.extend(items.children(c).iter().rev().map(|&x| (x, region, row)));
                    }
                } else {
                    let n = &mut self.nodes[c as usize];
                    retagged |= n.lazy != region || n.row != row;
                    n.lazy = region;
                    n.row = row;
                    self.spare.push(c);
                }
            }
            let new = &self.spare[start..];
            let (s, l) = self.nodes[i as usize].kids;
            let old = self.kids.get(s as usize..(s + l) as usize).unwrap_or(&[]);
            let changed = old != new || retagged;
            for &c in new {
                self.nodes[c as usize].parent = i;
            }
            walk.extend(new.iter().rev());
            self.nodes[i as usize].kids = (start as u32, (self.spare.len() - start) as u32);
            if changed {
                self.mark(i);
            }
        }
        self.walk = walk;
        self.flat = flat;
        mem::swap(&mut self.kids, &mut self.spare);
        let root_node = &mut self.nodes[root as usize];
        root_node.parent = NONE;
        for n in &mut self.nodes {
            if n.live && !n.has(tick, SEEN) {
                n.live = false;
            }
        }
    }

    fn region(&mut self, item: u32, items: &Items, list: LongList, host: u32, parent: (u32, u64)) -> u32 {
        let (id, node) = (items.id(item), items.node(item));
        let found = self.regions.iter().position(|r| !r.free && r.item == item && r.id == id);
        let r = match found {
            Some(r) => r,
            None => {
                let r = match self.regions.iter().position(|r| r.free) {
                    Some(r) => r,
                    None => {
                        self.regions.push(Region {
                            key: 0,
                            item,
                            id,
                            node,
                            list,
                            heights: Heights::default(),
                            host,
                            parent,
                            start: 0.0,
                            placed: 0,
                            columns: 1,
                            is_whole: false,
                            free: true,
                        });
                        self.regions.len() - 1
                    }
                };
                let known = match self.regions.get(parent.0 as usize) {
                    Some(p) => self.unbuilt.remove(&(p.key, parent.1, node)),
                    None => None,
                };
                let (key, columns, mut heights) = match known {
                    Some(known) => (known.key, known.columns, known.heights),
                    None => {
                        self.last_region += 1;
                        (self.last_region, 1, Heights::default())
                    }
                };
                let lines = list.len.div_ceil(columns);
                heights.remove(lines, heights.len().saturating_sub(lines));
                heights.insert(heights.len(), lines - heights.len());
                self.regions[r] = Region {
                    key,
                    item,
                    id,
                    node,
                    list,
                    heights,
                    host,
                    parent,
                    start: 0.0,
                    placed: 0,
                    columns,
                    is_whole: false,
                    free: false,
                };
                self.mark(host);
                return r as u32;
            }
        };
        let region = &mut self.regions[r];
        region.host = host;
        if region.parent != parent {
            region.parent = parent;
            self.mark(host);
        }
        let region = &mut self.regions[r];
        if region.list != list {
            let replaced = region.list.id != list.id || region.heights.len() != list.len.div_ceil(region.columns);
            if replaced {
                region.heights = Heights::new(list.len.div_ceil(region.columns));
            }
            region.list = list;
            let key = region.key;
            self.mark(host);
            if replaced {
                self.forget(vec![key]);
            }
        }
        r as u32
    }

    pub(super) fn forget(&mut self, mut keys: Vec<u64>) {
        while !keys.is_empty() && !self.unbuilt.is_empty() {
            keys.sort_unstable();
            let mut inside = Vec::new();
            self.unbuilt.retain(|at, region| {
                let gone = keys.binary_search(&at.0).is_ok();
                if gone {
                    inside.push(region.key);
                }
                !gone
            });
            keys = inside;
        }
    }

    pub(super) fn put_away(&mut self, env: &Env) {
        let mut dead = Vec::new();
        for (r, region) in self.regions.iter().enumerate() {
            let there = self.nodes.get(region.item as usize).is_some_and(|n| n.live && n.id == region.id);
            if !region.free && (!there || env.items.lazy(region.item).is_none()) {
                dead.push((r as u32, false));
            }
        }
        for k in 0..dead.len() {
            let mut at = self.regions[dead[k].0 as usize].parent;
            while at.0 != NONE && at.1 != NO_ROW && dead.binary_search_by_key(&at.0, |d| d.0).is_ok() {
                at = self.regions[at.0 as usize].parent;
            }
            dead[k].1 = at.0 != NONE && at.1 != NO_ROW;
        }
        let mut gone = Vec::new();
        for &(r, kept) in &dead {
            let region = &mut self.regions[r as usize];
            region.free = true;
            let (key, parent, node) = (region.key, region.parent, region.node);
            let heights = mem::take(&mut region.heights);
            if kept {
                let region = Region { heights, ..*region };
                self.unbuilt.insert((self.regions[parent.0 as usize].key, parent.1, node), region);
            } else {
                gone.push(key);
            }
        }
        self.forget(gone);
    }

    #[cold]
    fn make_again(&mut self, i: u32) {
        let n = &self.nodes[i as usize];
        if n.right_to_left() {
            self.shifts.get_or_insert_default().widened.push((i, -n.shown.width));
        }
    }

    fn ensure(&mut self, env: &mut Env, i: u32, parent: u32) {
        let items = env.items;
        if self.nodes.len() <= i as usize {
            self.nodes.resize_with(i as usize + 1, Node::default);
        }
        let id = items.id(i);
        let tick = self.tick;
        let n = &self.nodes[i as usize];
        let again = n.id == id;
        if !n.live || !again {
            let kind = match env.document.nodes[items.node(i) as usize].kind {
                _ if items.is_row(i) => NodeKind::Group,
                kind if parent == NONE && kind.is_transparent() => NodeKind::Zstack,
                kind => kind,
            };
            let transparent = kind.is_transparent();
            let shape = shape_of(env.document, items, i);
            if again {
                self.make_again(i);
            }
            let n = &mut self.nodes[i as usize];
            let listed = n.listed;
            let old = n.shape;
            *n = Node {
                id,
                live: true,
                bits: if transparent { TRANSPARENT } else { 0 }
                    | if env.drawing.right_to_left(i) { RIGHT_TO_LEFT } else { 0 },
                kind,
                shape: 0,
                version: env.drawing.version(i) as u32,
                tick,
                marks: FRESH,
                listed,
                ..Node::default()
            };
            self.turns |= n.right_to_left();
            let at = self.intern(template_of(items, i), &shape);
            self.nodes[i as usize].shape = at;
            self.release(old);
            self.enlist(i, &shape);
            if !transparent {
                self.mark(i);
            }
        }
        let n = &mut self.nodes[i as usize];
        n.set(tick, SEEN);
        if parent != NONE && n.transparent() {
            n.parent = parent;
        }
    }

    fn had_no_width(&mut self) -> bool {
        self.extra.as_deref_mut().is_some_and(|extra| mem::take(&mut extra.had_no_width))
    }

    fn mark_what_the_room_limits(&mut self) {
        let (is_high, is_wide) = (self.has_scrolls_without_height, self.width == INF || self.had_no_width());
        if !is_high && !is_wide {
            return;
        }
        for e in 0..self.nodes.len() as u32 {
            let n = &self.nodes[e as usize];
            if n.live
                && (n.kind == NodeKind::Scroll && n.may_scroll_if_lower() || is_wide && n.kind == NodeKind::Hscroll)
            {
                self.mark(e);
            }
        }
    }

    fn decide_whole_pagers_again(&mut self, everything: bool) {
        for r in 0..self.regions.len() {
            let Region { host, is_whole, free, .. } = self.regions[r];
            if free || !is_whole {
                continue;
            }
            let parent = |layout: &Layout, e: u32| Some(layout.nodes[e as usize].parent).filter(|&p| p != NONE);
            let mut around = successors(Some(host), |&e| parent(self, e));
            if !everything && !self.resized && !around.any(|e| self.nodes[e as usize].has(self.tick, MARKED)) {
                continue;
            }
            self.regions[r].is_whole = false;
            let mut at = Some(host);
            while let Some(e) = at {
                let n = &mut self.nodes[e as usize];
                (n.cached, n.overflow, n.next) = (0, false, 0);
                at = parent(self, e);
            }
            self.flag_up(host);
        }
    }

    fn mark(&mut self, e: u32) {
        let n = &mut self.nodes[e as usize];
        if !n.has(self.tick, MARKED) {
            n.set(self.tick, MARKED);
            self.dirty.push((0, e));
        }
    }

    fn flag_up(&mut self, e: u32) {
        self.nodes[e as usize].needs_place = true;
        let mut at = self.nodes[e as usize].parent;
        while at != NONE {
            let n = &mut self.nodes[at as usize];
            if n.subtree {
                break;
            }
            n.subtree = true;
            at = n.parent;
        }
    }

    pub(super) fn clear(&mut self, e: u32) {
        let n = &mut self.nodes[e as usize];
        let saved = Saved { entries: n.cache, count: n.cached, overflow: n.overflow, scrolls: n.bits & KEPT_SCROLLS };
        n.saved = if n.has(self.tick, FRESH) || n.cached == 0 {
            NONE
        } else {
            self.saved.push(saved);
            (self.saved.len() - 1) as u32
        };
        n.cached = 0;
        n.overflow = false;
        n.next = 0;
        self.flag_up(e);
    }
}
