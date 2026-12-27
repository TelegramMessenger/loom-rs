use std::mem;
use std::rc::Rc;

use super::{
    Animated, CHANGE_ADDED, CHANGE_CHILDREN, CHANGE_CONTENT, CHANGE_STYLE, Changed, Crossing, Drawing, Entry, IS_GONE,
    Leaving, NOT_SHOWN, Parting, RowStops, Slot, empty, layout_of,
};
use crate::items::{Items, NO_ITEM};
use crate::layout::Layout;

fn leaves(owner: Option<&Animated>, own: Option<&Animated>, parting: Parting) -> bool {
    if parting.still {
        return false;
    }
    match owner.and_then(Animated::exit) {
        Some("none") => false,
        Some(_) => true,
        None => own.is_some_and(|a| !a.transition.is_empty() && !a.transition.contains('|')) || parting.moves,
    }
}

fn mix(hash: u64, id: u64) -> u64 {
    (hash ^ id).wrapping_mul(0x0100_0000_01b3).rotate_left(5)
}

impl Drawing {
    pub(super) fn drop_ghosts(&mut self) {
        for (ghost, id, ..) in mem::take(&mut self.ghosts) {
            self.leaving.retain(|b| b.entries[0].1 != id);
            self.part_with(ghost, id);
        }
    }

    pub(super) fn rebuild(&mut self, items: &Items, layout: Option<&Layout>, parting: Parting) {
        self.restructured = true;
        let old = mem::replace(&mut self.order, mem::take(&mut self.before));
        self.order.clear();
        let stamp = self.stamp;
        let root = items.root();
        let mut walk = mem::take(&mut self.climb);
        walk.clear();
        if root != NO_ITEM {
            walk.push((root, NO_ITEM, false));
        }
        while let Some((item, parent, closing)) = walk.pop() {
            if closing {
                let end = self.order.len() as u32;
                self.order[parent as usize].end = end;
                continue;
            }
            let slot = &mut self.slots[item as usize];
            if slot.hidden || layout.is_some_and(|l| !l.shown(item)) {
                continue;
            }
            let mut inner = parent;
            if slot.look.is_some() {
                let position = self.order.len() as u32;
                slot.position = position;
                slot.seen = stamp;
                self.order.push(Entry { item, id: slot.id, parent, end: position + 1 });
                walk.push((item, position, true));
                inner = position;
            }
            walk.extend(items.children(item).iter().rev().map(|&c| (c, inner, false)));
        }
        self.climb = walk;
        self.take_back(stamp);
        self.fresh.clear();
        let quiet = parting.still || self.moving == 0 && !parting.moves;
        if !quiet {
            for e in &self.order {
                let slot = &self.slots[e.item as usize];
                if slot.shown != e.id
                    && let Some(a) = slot.animated.as_deref()
                    && !a.matched.is_empty()
                    && (parting.moves || a.curve.is_some())
                {
                    self.fresh.push(a.matched.clone());
                }
            }
        }
        self.fresh.extend_from_slice(parting.sent_off);
        let mut gone = mem::take(&mut self.gone);
        gone.clear();
        for (k, e) in old.iter().enumerate() {
            let slot = &self.slots[e.item as usize];
            let inside_gone = e.parent != NO_ITEM && gone[e.parent as usize];
            if slot.leaving && slot.id == e.id {
                gone.push(true);
                continue;
            }
            let missing = slot.id != e.id || slot.seen != stamp || slot.replaced || inside_gone;
            if missing {
                let reported = slot.id == e.id && slot.shown != e.id;
                let matched = slot.id == e.id && self.is_matched(e.item);
                if matched && !reported {
                    let name = self.slots[e.item as usize].animated.as_deref().map(|a| a.matched.clone());
                    self.matched.extend(name.map(|n| (n, k as u32)));
                }
                if !inside_gone && !reported {
                    let slot = &self.slots[e.item as usize];
                    let leaves = !quiet
                        && slot.id == e.id
                        && !items.passed(e.item)
                        && !slot.replaced
                        && !matched
                        && slot.look.is_some()
                        && leaves(self.exit_owner(items, e.item), slot.animated.as_deref(), parting);
                    if leaves {
                        let anchor = self.anchor(&old, k as u32, stamp);
                        self.leave(&old, k as u32, anchor, stamp);
                    } else {
                        self.removed.push(e.id);
                        if !self.leaving.is_empty() {
                            let anchor = self.anchor(&old, k as u32, stamp);
                            let parent = if e.parent == NO_ITEM { 0 } else { old[e.parent as usize].id };
                            for block in &mut self.leaving {
                                if block.parent.1 == parent && block.after.1 == e.id {
                                    block.after = anchor;
                                }
                            }
                        }
                    }
                }
                let slot = &mut self.slots[e.item as usize];
                if slot.id == e.id && !slot.leaving {
                    slot.shown = NOT_SHOWN;
                }
            }
            gone.push(missing);
        }
        self.gone = gone;
        if self.row_stops.is_some() {
            self.note_neighbours(&old);
        }
        self.before = old;
        if !self.leaving.is_empty() {
            self.splice(stamp);
        }
        let mut kids = mem::take(&mut self.hashes);
        kids.clear();
        kids.resize(self.order.len(), 0);
        for e in &self.order {
            if e.parent != NO_ITEM {
                kids[e.parent as usize] = mix(kids[e.parent as usize], e.id);
            }
        }
        for (e, &hash) in self.order.iter().zip(&kids) {
            let slot = &mut self.slots[e.item as usize];
            slot.replaced = false;
            if slot.shown != e.id {
                slot.shown = e.id;
                slot.pending = CHANGE_ADDED;
                slot.kids = hash;
                self.touched.push(e.item);
                if let Some(stops) = &mut self.row_stops {
                    let is_noted =
                        |p: &&Entry| self.slots[p.item as usize].pending & (CHANGE_ADDED | CHANGE_CHILDREN) != 0;
                    let around = self.order.get(e.parent as usize).filter(is_noted).map_or(NO_ITEM, |p| p.item);
                    stops.changed.push(Changed { item: e.item, around });
                }
            } else if slot.kids != hash {
                slot.pending |= CHANGE_CHILDREN;
                slot.kids = hash;
                self.touched.push(e.item);
                if let Some(stops) = &mut self.row_stops {
                    stops.note(e.item);
                }
            }
        }
        self.hashes = kids;
    }

    fn note_neighbours(&mut self, old: &[Entry]) {
        let Some(stops) = self.row_stops.as_mut().filter(|s| s.has_split_rows) else { return };
        let RowStops { changed, before, .. } = &mut **stops;
        before.clear();
        before.resize(old.len() + 1, (NO_ITEM, false));
        for (e, &is_gone) in old.iter().zip(&self.gone) {
            if e.parent != NO_ITEM && self.gone[e.parent as usize] {
                continue;
            }
            let around = old.get(e.parent as usize).map_or(NO_ITEM, |p| p.item);
            let (last, is_cut) = &mut before[e.parent.wrapping_add(1) as usize];
            let position = |item: u32| self.slots[item as usize].position;
            if is_gone {
                if !mem::replace(is_cut, true) && *last != NO_ITEM {
                    changed.push(Changed { item: *last, around });
                }
                continue;
            }
            if mem::take(is_cut) || *last != NO_ITEM && position(*last) > position(e.item) {
                changed.push(Changed { item: e.item, around });
            }
            *last = e.item;
        }
    }

    fn take_back(&mut self, stamp: u64) {
        let mut k = 0;
        while k < self.leaving.len() {
            let is_back = |s: &Slot, id| s.id == id && s.leaving && s.seen == stamp;
            if !self.leaving[k].entries.iter().any(|e| is_back(&self.slots[e.0 as usize], e.1)) {
                k += 1;
                continue;
            }
            let block = self.leaving.remove(k);
            let mut back = Vec::with_capacity(block.entries.len());
            for &(item, id, parent, _) in &block.entries {
                let slot = &mut self.slots[item as usize];
                let returns = is_back(slot, id);
                let around = parent == NO_ITEM || back[parent as usize];
                back.push(returns);
                if slot.id == id {
                    slot.leaving = false;
                }
                if returns && around {
                    slot.pending |= CHANGE_CONTENT | CHANGE_STYLE;
                    self.touched.push(item);
                    self.returned.push(item);
                    if let Some(stops) = &mut self.row_stops {
                        stops.note(item);
                    }
                    continue;
                }
                if around {
                    self.removed.push(id);
                }
                if slot.id == id {
                    slot.shown = NOT_SHOWN;
                }
                if !returns && (slot.id != id || slot.held) {
                    self.forget(item);
                    self.released.push(item);
                }
            }
        }
    }

    pub fn exit_owner(&self, items: &Items, item: u32) -> Option<&Animated> {
        let mut at = item;
        loop {
            let slot = self.slots.get(at as usize)?;
            if let Some(a) = slot.animated.as_deref()
                && a.exit().is_some()
            {
                return Some(a);
            }
            at = items.parent(at);
            if at == NO_ITEM || self.slots.get(at as usize).is_none_or(|s| s.look.is_some()) {
                return self.slots[item as usize].animated.as_deref();
            }
        }
    }

    fn kept(&self, e: &Entry, stamp: u64) -> bool {
        let slot = &self.slots[e.item as usize];
        slot.id == e.id && (slot.leaving || slot.seen == stamp && !slot.replaced)
    }

    fn anchor(&self, old: &[Entry], k: u32, stamp: u64) -> (u32, u64) {
        let parent = old[k as usize].parent;
        let mut at = k;
        loop {
            if at == 0 || at - 1 == parent {
                return (NO_ITEM, 0);
            }
            let mut j = at - 1;
            while old[j as usize].parent != parent {
                j = old[j as usize].parent;
            }
            let e = &old[j as usize];
            if self.kept(e, stamp) {
                return (e.item, e.id);
            }
            at = j;
        }
    }

    fn is_matched(&self, item: u32) -> bool {
        self.slots[item as usize]
            .animated
            .as_deref()
            .is_some_and(|a| !a.matched.is_empty() && self.fresh.contains(&a.matched))
    }

    fn leave(&mut self, old: &[Entry], k: u32, after: (u32, u64), stamp: u64) {
        let top = old[k as usize];
        let parent = if top.parent == NO_ITEM {
            (NO_ITEM, 0)
        } else {
            (old[top.parent as usize].item, old[top.parent as usize].id)
        };
        let mut entries: Vec<(u32, u64, u32, u32)> = Vec::new();
        let mut map = vec![NO_ITEM; (top.end - k) as usize];
        let mut j = k;
        while j < top.end {
            let e = old[j as usize];
            let rel = if j == k { NO_ITEM } else { map[(e.parent - k) as usize] };
            let slot = &self.slots[e.item as usize];
            let there = slot.id == e.id && slot.shown == e.id && (slot.leaving || slot.seen != stamp);
            let lost = j != k && (rel == NO_ITEM || !there);
            let hidden = !lost && j != k && self.is_matched(e.item);
            if lost || hidden {
                if hidden {
                    self.removed.push(e.id);
                }
                j = e.end;
                continue;
            }
            map[(j - k) as usize] = entries.len() as u32;
            entries.push((e.item, e.id, rel, 0));
            j += 1;
        }
        for n in (0..entries.len()).rev() {
            let end = entries[n].3.max(n as u32 + 1);
            entries[n].3 = end;
            let rel = entries[n].2;
            if rel != NO_ITEM {
                entries[rel as usize].3 = entries[rel as usize].3.max(end);
            }
        }
        let ids: Vec<u64> = entries.iter().map(|e| e.1).collect();
        self.leaving.retain(|b| !ids.contains(&b.entries[0].1));
        for &(item, ..) in &entries {
            self.slots[item as usize].leaving = true;
        }
        if let Some(stops) = &mut self.row_stops {
            stops.note(parent.0);
        }
        let slot = &mut self.slots[top.item as usize];
        slot.pending |= CHANGE_CONTENT | CHANGE_STYLE;
        self.touched.push(top.item);
        self.parted.push(top.item);
        self.leaving.push(Leaving { parent, after, entries, until: f64::INFINITY });
    }

    fn live(&self, (item, id): (u32, u64), stamp: u64) -> bool {
        item == NO_ITEM
            || self.slots.get(item as usize).is_some_and(|s| s.id == id && s.seen == stamp && !s.leaving && !s.replaced)
    }

    fn splice(&mut self, stamp: u64) {
        let mut dropped = Vec::new();
        for (b, block) in self.leaving.iter().enumerate() {
            let (item, id, ..) = block.entries[0];
            let mut ghosts = self.ghosts.iter().filter(|g| (g.0, g.1) == (item, id));
            if !self.live(block.parent, stamp) || ghosts.any(|g| !self.live((g.2, g.3), stamp)) {
                dropped.push(b);
            }
        }
        for &b in dropped.iter().rev() {
            let block = self.leaving.remove(b);
            for &(item, id, ..) in &block.entries {
                self.part_with(item, id);
            }
        }
        if self.leaving.is_empty() {
            return;
        }
        let mut index: Vec<(u64, u64, u32)> =
            self.leaving.iter().enumerate().map(|(b, l)| (l.parent.1, l.after.1, b as u32)).collect();
        index.sort_unstable();
        let mut placed = vec![false; self.leaving.len()];
        let base = mem::take(&mut self.order);
        let mut out: Vec<Entry> =
            Vec::with_capacity(base.len() + self.leaving.iter().map(|l| l.entries.len()).sum::<usize>());
        struct Open {
            end: u32,
            out: u32,
            id: u64,
            last: u64,
        }
        let mut stack = vec![Open { end: u32::MAX, out: NO_ITEM, id: 0, last: 0 }];
        let emit = |open: &mut Open, out: &mut Vec<Entry>, placed: &mut Vec<bool>, slots: &mut Vec<Slot>| {
            let mut back: Vec<u64> = Vec::new();
            loop {
                let from = index.partition_point(|x| (x.0, x.1) < (open.id, open.last));
                let Some(&(_, _, b)) = index[from..]
                    .iter()
                    .take_while(|x| (x.0, x.1) == (open.id, open.last))
                    .find(|x| !placed[x.2 as usize])
                else {
                    match back.pop() {
                        Some(last) => {
                            open.last = last;
                            continue;
                        }
                        None => return,
                    }
                };
                back.push(open.last);
                placed[b as usize] = true;
                let block = &self.leaving[b as usize];
                let start = out.len() as u32;
                for &(item, id, rel, end) in &block.entries {
                    let parent = if rel == NO_ITEM { open.out } else { start + rel };
                    let slot = &mut slots[item as usize];
                    slot.position = out.len() as u32;
                    out.push(Entry { item, id, parent, end: start + end });
                }
                open.last = block.entries[0].1;
            }
        };
        let mut slots = mem::take(&mut self.slots);
        for e in &base {
            while stack.len() > 1 && stack.last().is_some_and(|o| o.end <= slots[e.item as usize].position) {
                let mut open = stack.pop().unwrap_or_else(|| unreachable!());
                emit(&mut open, &mut out, &mut placed, &mut slots);
                let end = out.len() as u32;
                out[open.out as usize].end = end;
                stack.last_mut().unwrap_or_else(|| unreachable!()).last = open.id;
            }
            let parent = stack.last_mut().unwrap_or_else(|| unreachable!());
            emit(parent, &mut out, &mut placed, &mut slots);
            let at = out.len() as u32;
            let end = e.end;
            slots[e.item as usize].position = at;
            out.push(Entry { item: e.item, id: e.id, parent: parent.out, end: at + 1 });
            stack.push(Open { end, out: at, id: e.id, last: 0 });
        }
        while let Some(mut open) = stack.pop() {
            emit(&mut open, &mut out, &mut placed, &mut slots);
            if open.out != NO_ITEM {
                let end = out.len() as u32;
                out[open.out as usize].end = end;
                if let Some(up) = stack.last_mut() {
                    up.last = open.id;
                }
            }
        }
        self.slots = slots;
        self.order = out;
    }

    pub fn forget_unseen_texts(&mut self) {
        let Drawing { swaps, ghosts, slots, forgotten, .. } = self;
        swaps.retain(|(item, look)| {
            let is_shown = !ghosts.iter().any(|g| (g.2, g.3) == (*item, slots[*item as usize].id));
            if !is_shown {
                forgotten.extend(layout_of(&Some(look.clone())));
            }
            is_shown
        });
    }

    pub fn part_texts(&mut self, items: &mut Items, layout: &mut Layout, still: bool) {
        let mut swaps = mem::take(&mut self.swaps);
        for (item, look) in swaps.drain(..) {
            let slot = &self.slots[item as usize];
            let id = slot.id;
            let Some(entry) = self.order.get(slot.position as usize).filter(|e| e.item == item && e.id == id) else {
                self.forgotten.extend(layout_of(&Some(look)));
                continue;
            };
            if still || items.id(item) != id || self.slots[item as usize].hidden {
                self.forgotten.extend(layout_of(&Some(look)));
                continue;
            }
            let parent = match entry.parent {
                NO_ITEM => (NO_ITEM, 0),
                p => (self.order[p as usize].item, self.order[p as usize].id),
            };
            let (ghost, ghost_id) = items.reserve(item);
            layout.copy(item, ghost, parent.0);
            if self.slots.len() <= ghost as usize {
                self.slots.resize_with(ghost as usize + 1, Slot::default);
            }
            let animated = self.slots[item as usize].animated.clone().map(|mut a| {
                a.keyframes = None;
                a.matched = empty();
                a
            });
            let had = usize::from(self.slots[ghost as usize].animated.is_some());
            self.moving = self.moving + usize::from(animated.is_some()) - had;
            self.slots[ghost as usize] =
                Slot { id: ghost_id, look: Some(look), leaving: true, held: true, animated, ..Slot::default() };
            self.leaving.push(Leaving {
                parent,
                after: (item, id),
                entries: vec![(ghost, ghost_id, NO_ITEM, 1)],
                until: f64::INFINITY,
            });
            self.ghosts.push((ghost, ghost_id, item, id));
            self.structure = true;
            self.rearranged = true;
        }
        self.swaps = swaps;
    }

    pub fn ghosts(&self) -> &[(u32, u64, u32, u64)] {
        &self.ghosts
    }

    pub fn before(&self) -> &[Entry] {
        &self.before
    }

    pub fn matched(&self) -> &[(Rc<str>, u32)] {
        &self.matched
    }

    pub fn leaving(&self, entry: &Entry) -> bool {
        let parts = |s: &Slot| (s.leaving || s.in_row & IS_GONE != 0) && s.id == entry.id;
        self.slots.get(entry.item as usize).is_some_and(parts)
    }

    pub fn is_gone(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.in_row & IS_GONE != 0)
    }

    fn matched_name(&self, item: u32) -> Option<&Rc<str>> {
        let animated = self.slots[item as usize].animated.as_deref()?;
        (!animated.matched.is_empty()).then_some(&animated.matched)
    }

    pub fn standing(&self) -> impl Iterator<Item = (u32, &Rc<str>)> {
        let stands = |(at, e): (u32, &Entry)| {
            let slot = &self.slots[e.item as usize];
            (slot.id == e.id && slot.shown == e.id && !slot.leaving)
                .then(|| self.matched_name(e.item))?
                .map(|n| (at, n))
        };
        (0..).zip(&self.order).filter_map(stands)
    }

    pub fn crossing(&self, items: &Items, layout: &Layout, arrives: bool) -> Crossing {
        let mut crossing = Crossing::default();
        if !arrives && !self.structure && !layout.choices_changed() {
            return crossing;
        }
        let root = items.root();
        let mut stays = vec![false; self.slots.len()];
        let mut walk = Vec::from_iter((root != NO_ITEM).then_some(root));
        while let Some(item) = walk.pop() {
            let slot = &self.slots[item as usize];
            if slot.hidden || !layout.shown(item) {
                continue;
            }
            stays[item as usize] = true;
            let is_new = arrives || slot.shown != slot.id && !items.passed(item);
            if is_new && slot.look.is_some() {
                crossing.comes.extend(self.matched_name(item).map(|name| (item, name.clone())));
            }
            walk.extend(items.children(item).iter().rev());
        }
        if !arrives {
            let is_gone = |at: u32| !stays[self.order[at as usize].item as usize];
            let goes = self.standing().filter(|&(at, _)| is_gone(at));
            crossing.goes.extend(goes.map(|(at, name)| (at, name.clone())));
            let is_new = |name: &Rc<str>| crossing.comes.iter().any(|c| c.1 == *name);
            let own: Vec<Rc<str>> = crossing.goes.iter().map(|g| g.1.clone()).filter(is_new).collect();
            crossing.comes.retain(|c| !own.contains(&c.1));
            crossing.goes.retain(|g| !own.contains(&g.1));
        }
        crossing
    }

    pub fn mark_gone(&mut self, items: &[u32]) {
        for &item in items {
            if let Some(slot) = self.slots.get_mut(item as usize) {
                slot.in_row |= IS_GONE;
            }
        }
    }

    pub fn holds(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.leaving)
    }

    pub fn keeps(&mut self, item: u32) -> bool {
        if self.holds(item) {
            self.slots[item as usize].held = true;
            return true;
        }
        self.forget(item);
        self.bury(item);
        false
    }

    fn forget(&mut self, item: u32) {
        if let Some(slot) = self.slots.get_mut(item as usize)
            && slot.animated.take().is_some()
        {
            self.moving -= 1;
        }
    }

    pub fn returned(&self) -> &[u32] {
        &self.returned
    }

    pub fn parted(&self) -> &[u32] {
        &self.parted
    }

    pub fn leave_until(&mut self, item: u32, until: f64) {
        if let Some(block) = self.leaving.iter_mut().find(|b| b.entries[0].0 == item) {
            block.until = until;
        }
    }

    pub fn next_due(&self) -> f64 {
        let lands = self.raised.as_deref().map_or(f64::INFINITY, |r| r.until);
        self.leaving.iter().map(|b| b.until).fold(lands, f64::min)
    }

    pub fn expire(&mut self, now: f64) {
        let mut k = 0;
        while k < self.leaving.len() {
            if self.leaving[k].until > now {
                k += 1;
                continue;
            }
            let block = self.leaving.remove(k);
            self.removed.push(block.entries[0].1);
            for other in &mut self.leaving {
                if other.parent.1 == block.parent.1 && other.after.1 == block.entries[0].1 {
                    other.after = block.after;
                }
            }
            for &(item, id, ..) in &block.entries {
                self.part_with(item, id);
            }
            self.expired = true;
        }
    }

    fn part_with(&mut self, item: u32, id: u64) {
        let slot = &mut self.slots[item as usize];
        if slot.id == id {
            slot.leaving = false;
            slot.shown = NOT_SHOWN;
            if !slot.held {
                return;
            }
            self.forget(item);
        }
        self.released.push(item);
    }

    pub fn take_released(&mut self, out: &mut Vec<u32>) {
        for k in 0..self.released.len() {
            self.bury(self.released[k]);
        }
        out.append(&mut self.released);
    }

    fn bury(&mut self, item: u32) {
        if let Some(slot) = self.slots.get_mut(item as usize)
            && !slot.buried
        {
            slot.live = false;
            slot.buried = true;
            self.forgotten.extend(layout_of(&slot.look));
            self.buried.push(item);
        }
    }

    pub(super) fn clear_buried(&mut self) {
        for item in self.buried.drain(..) {
            let slot = &mut self.slots[item as usize];
            if mem::take(&mut slot.buried) {
                slot.look = None;
            }
        }
    }

    pub fn forget_all(&mut self) {
        self.clear_buried();
        for slot in &self.slots {
            self.forgotten.extend(layout_of(&slot.look));
        }
        for (_, look) in &self.swaps {
            self.forgotten.extend(layout_of(&Some(look.clone())));
        }
    }

    pub fn forgotten(&mut self) -> std::vec::Drain<'_, u64> {
        self.forgotten.drain(..)
    }

    pub fn appearing(&self, items: &Items, item: u32) -> Option<&str> {
        let own = self.slots.get(item as usize)?.animated.as_deref().map_or("", |a| &*a.transition);
        if !own.is_empty() {
            return Some(own);
        }
        let mut at = items.parent(item);
        while at != NO_ITEM {
            let slot = self.slots.get(at as usize)?;
            if slot.animated.as_deref().is_some_and(|a| &*a.transition == "none") {
                return None;
            }
            if slot.look.is_some() {
                break;
            }
            at = items.parent(at);
        }
        Some("")
    }

    pub fn pressed(&self) -> Option<(u32, u64)> {
        self.pressed
    }

    pub fn moving(&self) -> bool {
        self.moving > 0
    }

    pub fn animated(&self, item: u32) -> Option<&Animated> {
        self.slots.get(item as usize).and_then(|s| s.animated.as_deref())
    }
}
