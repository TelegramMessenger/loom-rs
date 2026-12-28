use std::mem;

use super::focus::{Spot, WHOLE, mark};
use super::{Place, View};
use crate::document::{NodeKind, PropKey};
use crate::drawing::{Content, Entry};
use crate::items::NO_ITEM;
use crate::keys::Key;
use crate::layout::{Aim, Rect};

pub(super) const TRIES: u32 = 4;
const WAITING: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Waiting {
    pub(super) name: &'static str,
    pub(super) modifiers: u32,
    pub(super) repeats: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    list: (u32, u64),
    kid: (u32, u64),
    holds: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Within {
    rows: (u32, u64),
    list: (u32, u64),
    outer: Option<(u32, u64)>,
}

#[derive(Default)]
pub(super) struct Lists {
    rows: Vec<Row>,
    waiting: Vec<Waiting>,
    pub(super) tries: u32,
    pub(super) searched: Option<(u32, u64)>,
    pub(super) within: Option<Within>,
    pub(super) passed: Option<(Spot, bool)>,
}

#[derive(Clone, Copy, Debug)]
enum Part {
    Kid(u32),
    Unbuilt(u32, u64, u64),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Step {
    To(Spot),
    Unbuilt(u32, u64),
    Stay,
}

struct Way {
    forward: bool,
    across: bool,
    grid: bool,
    from: Rect,
    until: Option<f64>,
}

impl Lists {
    pub(super) fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.waiting.is_empty()
    }

    pub(super) fn stop_waiting(&mut self) {
        self.waiting.clear();
        self.tries = 0;
        self.searched = None;
        self.passed = None;
    }

    pub(super) fn wait(&mut self, key: &Key) -> bool {
        let Some(name) = key.static_name() else { return false };
        if self.waiting.len() < WAITING {
            self.waiting.push(Waiting { name, modifiers: key.modifiers, repeats: key.repeats });
        }
        true
    }
}

impl View {
    fn entry(&self, e: u32) -> Option<&Entry> {
        self.drawing.as_ref()?.0.entries().get(e as usize)
    }

    fn entry_of(&self, (item, id): (u32, u64)) -> Option<u32> {
        self.position(Spot { item, id, part: WHOLE })
    }

    fn kind_of(&self, entry: &Entry) -> NodeKind {
        self.document.nodes[self.items.node(entry.item) as usize].kind
    }

    pub(super) fn is_list(&self, entry: &Entry) -> bool {
        matches!(self.kind_of(entry), NodeKind::List | NodeKind::Hlist)
    }

    fn lists_around(&self, e: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        let mut kid = e;
        std::iter::from_fn(move || {
            loop {
                let list = self.entry(kid)?.parent;
                if list == NO_ITEM {
                    return None;
                }
                let found = (list, kid);
                kid = list;
                if self.is_list(self.entry(list)?) {
                    return Some(found);
                }
            }
        })
    }

    fn kids(&self, list: u32) -> impl Iterator<Item = u32> + '_ {
        let end = self.entry(list).map_or(0, |e| e.end);
        let mut at = list + 1;
        std::iter::from_fn(move || {
            while at < end {
                let entry = self.entry(at)?;
                let kid = at;
                at = entry.end;
                if !self.drawing.as_ref()?.0.leaving(entry) {
                    return Some(kid);
                }
            }
            None
        })
    }

    fn parts(&self, list: u32, item: u32, searched: Option<(u32, u64)>, out: &mut Vec<Part>) -> Option<usize> {
        let mut within = vec![(item, 0, 0)];
        let mut place = None;
        let mut gap = |out: &mut Vec<Part>, at: u32, first: u64, end: u64| {
            let row = searched.filter(|&(rows, row)| place.is_none() && rows == at && row <= end);
            let cut = row.map_or(first, |r| r.1.max(first));
            if first < cut {
                out.push(Part::Unbuilt(at, first, cut));
            }
            if row.is_some() {
                place = Some(out.len());
            }
            if cut < end {
                out.push(Part::Unbuilt(at, cut, end));
            }
        };
        while let Some((at, k, next)) = within.last_mut() {
            let rows = self.items.lazy(*at);
            let Some(&child) = self.items.children(*at).get(*k) else {
                if let Some(rows) = rows {
                    gap(out, *at, *next, rows.len);
                }
                within.pop();
                continue;
            };
            *k += 1;
            if rows.is_some() {
                let index = self.items.row_index(child);
                gap(out, *at, *next, index);
                *next = index + 1;
            }
            let is_drawn = self.drawing.as_ref().is_some_and(|d| d.0.look_of(child).is_some());
            if self.items.is_row(child) || !is_drawn {
                within.push((child, 0, 0));
            } else if let Some(e) = self.entry_of((child, self.items.id(child)))
                && self.entry(e).is_some_and(|entry| entry.parent == list)
            {
                out.push(Part::Kid(e));
            }
        }
        place
    }

    pub(super) fn current_row(&self, list: u32) -> Option<u32> {
        let entry = self.entry(list)?;
        if let Some(row) = self.lists.rows.iter().find(|r| r.list == (entry.item, entry.id))
            && let Some(kid) = self.entry_of(row.kid)
            && self.entry(kid)?.parent == list
            && (row.holds || self.tab_stop_in(kid, false, true).is_some())
        {
            return Some(kid);
        }
        let across = self.kind_of(entry) == NodeKind::Hlist;
        let layout = &self.drawing.as_ref()?.2;
        let mut nearest = None;
        for kid in self.kids(list) {
            let tabbed = self.tab_stop_in(kid, false, true);
            let Some(stop) = tabbed.or_else(|| self.any_stop(kid)) else { continue };
            let is_passed = tabbed.is_none();
            let selected = |item| {
                let value = self.items.value_of(&self.document, item, PropKey::AccessibilitySelected);
                value.is_some_and(|v| v.is_truthy())
            };
            let item = self.entry(kid)?.item;
            let chosen = |e| self.is_chosen_radio(e);
            let is_marked =
                || selected(item) || selected(stop.item) || chosen(kid) || self.position(stop).is_some_and(chosen);
            if !is_passed && is_marked() {
                return Some(kid);
            }
            let place = layout.place_in_scroll(item, across);
            let hidden = place.map_or(0.0, |(start, length, room)| (-start).max(start + length - room).max(0.0));
            let hidden = if hidden <= 0.5 { 0.0 } else { hidden };
            if nearest.is_none_or(|(_, least)| (is_passed, hidden) < least) {
                nearest = Some((kid, (is_passed, hidden)));
            }
        }
        nearest.map(|n| n.0)
    }

    fn tab_stop_in(&self, kid: u32, only_current: bool, first: bool) -> Option<Spot> {
        let end = self.entry(kid)?.end;
        let mut out = None;
        self.walk_rows((kid, end), only_current, None, |_, spot| {
            if self.is_in_tab_order(spot) {
                out = Some(spot);
            }
            !first || out.is_none()
        });
        out
    }

    fn any_stop(&self, kid: u32) -> Option<Spot> {
        let end = self.entry(kid)?.end;
        let mut out = None;
        self.walk_rows((kid, end), false, None, |_, spot| {
            out = Some(spot);
            false
        });
        out
    }

    fn first_stop(&self, kid: u32) -> Option<Spot> {
        self.tab_stop_in(kid, true, true).or_else(|| self.first_that_takes_focus(kid))
    }

    fn first_that_takes_focus(&self, kid: u32) -> Option<Spot> {
        let end = self.entry(kid)?.end;
        let mut out = None;
        self.walk((kid, end), |_, spot| {
            out = Some(spot);
            false
        });
        out
    }

    pub(super) fn remember_rows(&mut self, spot: Option<Spot>) {
        for row in &mut self.lists.rows {
            row.holds = false;
        }
        let found = spot.and_then(|s| self.position(s));
        let around: Vec<(u32, u32)> = found.map_or_else(Vec::new, |e| self.lists_around(e).collect());
        for (list, kid) in around {
            self.remember_row(list, kid, true);
        }
        self.pin_rows();
    }

    fn remember_row(&mut self, list: u32, kid: u32, holds: bool) {
        let pair = |e: Option<&Entry>| e.map(|e| (e.item, e.id));
        let (Some(list), Some(kid)) = (pair(self.entry(list)), pair(self.entry(kid))) else { return };
        let row = Row { list, kid, holds };
        match self.lists.rows.iter_mut().find(|r| r.list == list) {
            Some(old) => *old = row,
            None => self.lists.rows.push(row),
        }
    }

    fn pin_rows(&mut self) {
        let held = self.lists.rows.iter().filter(|r| r.holds);
        let left = self.lists.rows.iter().filter(|r| !r.holds);
        self.items.pin(held.chain(left).map(|r| r.kid));
    }

    pub(super) fn remember_click(&mut self, clicked: Spot) {
        let Some(e) = self.position(clicked) else { return };
        let mut around: Vec<(u32, u32)> = self.lists_around(e).collect();
        if self.entry(e).is_some_and(|entry| self.is_list(entry)) {
            around.push((e, e));
        }
        for (list, kid) in around {
            let mut chosen = None;
            for k in self.kids(list) {
                if self.tab_stop_in(k, true, true).is_none() {
                    continue;
                }
                chosen = Some(k);
                if k >= kid {
                    break;
                }
            }
            if let Some(chosen) = chosen {
                self.remember_row(list, chosen, false);
            }
        }
        self.pin_rows();
    }

    pub(super) fn neighbour(&self, (after, part): (u32, u32)) -> Option<Spot> {
        let held = self.lists.rows.iter().filter(|r| r.holds);
        let mut lists: Vec<(u32, Option<u32>)> = held
            .filter_map(|r| Some((self.entry_of(r.list)?, self.entry_of(r.kid))))
            .filter(|l| self.is_reachable(l.0))
            .collect();
        lists.sort_unstable_by_key(|l| std::cmp::Reverse(l.0));
        lists.into_iter().find_map(|(list, kid)| {
            if let Some(kid) = kid {
                let mut inside = None;
                self.walk((kid, self.entry(kid)?.end), |place, spot| {
                    let is_in_tab_order = self.is_in_tab_order(spot);
                    let is_next = is_in_tab_order && place > (after, part);
                    if is_next || inside.is_none_or(|i| is_in_tab_order && !self.is_in_tab_order(i)) {
                        inside = Some(spot);
                    }
                    !is_next
                });
                if inside.is_some() {
                    return inside;
                }
            }
            let after = kid.unwrap_or(after);
            let mut before = None;
            for kid in self.kids(list) {
                let Some(first) = self.first_stop(kid) else { continue };
                if kid > after {
                    return Some(first);
                }
                before = Some(first);
            }
            before
        })
    }

    pub(super) fn within(&self, rows: u32, forward: bool) -> Option<Within> {
        let around = |item: u32| Some(self.items.parent(item)).filter(|&at| at != NO_ITEM);
        let place = |item: u32| (item, self.items.id(item));
        let mut above = std::iter::successors(around(rows), |&at| around(at));
        let list = above.by_ref().map(place).find(|&at| self.entry_of(at).is_some())?;
        let outer = above.find_map(|at| {
            let rows = around(at).filter(|&rows| self.items.is_row(at) && self.items.lazy(rows).is_some())?;
            Some((rows, mark(self.items.row_index(at), forward)))
        });
        Some(Within { rows: place(rows), list, outer })
    }

    pub(super) fn go_on_around_a_dropped_list(&mut self) {
        let Some(within) = self.lists.within.filter(|_| self.lists.searched.is_some()) else { return };
        if !self.items.is_built(within.rows.0, within.rows.1) || self.entry_of(within.list).is_none() {
            self.lists.searched = within.outer;
        }
    }

    fn fresh(&self, parts: &[Part], place: Option<usize>, forward: bool) -> Option<std::ops::Range<usize>> {
        let Some((rows, _)) = self.lists.searched else { return Some(0..parts.len()) };
        let holds = |part: &Part| match part {
            Part::Kid(k) => self.entry(*k).is_some_and(|e| self.is_within(rows, e.item)),
            Part::Unbuilt(..) => false,
        };
        let inside = || parts.iter().position(holds).map(|i| if forward { i } else { i + 1 });
        let place = place.or_else(inside)?;
        Some(if forward { place..parts.len() } else { 0..place })
    }

    fn gap_within(&self, kid: u32, forward: bool) -> Option<Step> {
        let (item, end) = self.entry(kid).map(|e| (e.item, e.end))?;
        let mut lists: Vec<u32> = (kid..end)
            .filter(|&e| self.entry(e).is_some_and(|l| self.is_list(l)) && self.scrolls_with(e, kid))
            .collect();
        if !forward {
            lists.reverse();
        }
        let mut is_past = self.lists.searched.is_none_or(|s| !self.is_within(s.0, item));
        for list in lists {
            let mut parts = Vec::new();
            let place = self.parts(list, self.entry(list)?.item, self.lists.searched, &mut parts);
            let fresh = if is_past { Some(0..parts.len()) } else { self.fresh(&parts, place, forward) };
            is_past |= fresh.is_some();
            let mut gaps = parts[fresh.unwrap_or(0..0)].iter().filter_map(|p| match *p {
                Part::Unbuilt(rows, first, last) => Some((rows, first, last)),
                Part::Kid(_) => None,
            });
            if let Some((rows, first, last)) = if forward { gaps.next() } else { gaps.next_back() } {
                return Some(Step::Unbuilt(rows, if forward { first } else { last - 1 }));
            }
        }
        None
    }

    fn scrolls_with(&self, entry: u32, around: u32) -> bool {
        let mut at = entry;
        while let Some(e) = self.entry(at) {
            if self.drawing.as_ref().is_some_and(|d| matches!(d.0.look(e).content, Content::Scroll(_))) {
                return false;
            }
            if at == around {
                return true;
            }
            at = e.parent;
        }
        false
    }

    fn is_within(&self, item: u32, around: u32) -> bool {
        let mut at = item;
        while at != NO_ITEM && self.items.has(at) {
            if at == around {
                return true;
            }
            at = self.items.parent(at);
        }
        false
    }

    pub(super) fn next_row(&self, from: Spot, next: Option<Spot>, forward: bool) -> Option<Step> {
        let next = next.and_then(|n| self.position(n));
        let is_app_s = self.is_the_app_s(from);
        let mut no_right = is_app_s || self.adjusts(from, "right");
        let mut no_down = is_app_s || self.adjusts(from, "down");
        let asks = self.lists.passed != Some((from, forward));
        for (list, kid) in self.lists_around(self.position(from)?) {
            if next.is_some_and(|n| kid <= n && self.entry(kid).is_some_and(|k| n < k.end)) {
                return None;
            }
            let entry = self.entry(list)?;
            let down = self.kind_of(entry) == NodeKind::List;
            let right = !down || self.drawing.as_ref()?.2.is_grid(entry.item);
            if down && no_down || right && no_right {
                let mut parts = Vec::new();
                let place = self.parts(list, entry.item, self.lists.searched, &mut parts);
                let here = parts.iter().position(|p| matches!(p, Part::Kid(k) if *k == kid))?;
                let fresh = self.fresh(&parts, place, forward);
                let ahead = if forward { here + 1..parts.len() } else { 0..here };
                for i in 0..ahead.len() {
                    let i = if forward { ahead.start + i } else { ahead.end - 1 - i };
                    let is_fresh = fresh.as_ref().is_some_and(|f| f.contains(&i));
                    match parts[i] {
                        Part::Unbuilt(..) if !is_fresh => {}
                        Part::Unbuilt(..) if !asks => return None,
                        Part::Unbuilt(rows, first, last) => {
                            return Some(Step::Unbuilt(rows, if forward { first } else { last - 1 }));
                        }
                        Part::Kid(k) => {
                            if let Some(spot) = self.tab_stop_in(k, true, forward) {
                                return Some(Step::To(spot));
                            }
                            if is_fresh && let Some(gap) = self.gap_within(k, forward) {
                                return asks.then_some(gap);
                            }
                        }
                    }
                }
            }
            no_down |= down;
            no_right |= right;
        }
        None
    }

    pub(super) fn ask_for(&mut self, rows: u32, row: u64, animated: bool) {
        let id = self.items.id(rows);
        self.requests.push((Place::Item(rows, id), Aim::Row(row, "".into()), animated));
    }

    fn step(&self, name: &str) -> Option<Step> {
        let at = self.position(self.focused()?)?;
        let (list, kid) = self.lists_around(at).find(|&(list, _)| {
            let Some(entry) = self.entry(list) else { return false };
            let down = self.kind_of(entry) == NodeKind::List;
            match name {
                "up" | "down" | "pageUp" | "pageDown" => down,
                "left" | "right" => !down || self.drawing.as_ref().is_some_and(|d| d.2.is_grid(entry.item)),
                _ => true,
            }
        })?;
        let layout = &self.drawing.as_ref()?.2;
        let entry = self.entry(list)?;
        let name = self.facing(entry.item, name);
        let item = self.entry(kid)?.item;
        let across = self.kind_of(entry) == NodeKind::Hlist;
        let mut parts = Vec::new();
        self.parts(list, entry.item, None, &mut parts);
        let here = parts.iter().position(|p| matches!(p, Part::Kid(k) if *k == kid))?;
        let from = layout.frame(item);
        let mut way = Way { forward: true, across, grid: layout.is_grid(entry.item), from, until: None };
        way.forward = matches!(name, "down" | "right" | "pageDown" | "home");
        let room = layout.place_in_scroll(item, across).map_or(f64::INFINITY, |p| p.2);
        match name {
            "pageDown" => way.until = Some(from.y + room),
            "pageUp" => way.until = Some(from.y + from.height - room),
            "left" | "right" | "home" | "end" => way.grid = false,
            _ => {}
        }
        Some(match name {
            "home" | "end" => self.choose(&parts, &way),
            _ if way.forward => self.choose(&parts[here + 1..], &way),
            _ => self.choose(&parts[..here], &way),
        })
    }

    fn choose(&self, parts: &[Part], way: &Way) -> Step {
        let Some(d) = &self.drawing else { return Step::Stay };
        let middle = |r: &Rect| r.x + r.width / 2.0;
        let mut best: Option<(Spot, f64, f64)> = None;
        let mut at = 0;
        while at < parts.len() {
            let part = parts[if way.forward { at } else { parts.len() - 1 - at }];
            at += 1;
            let kid = match part {
                Part::Unbuilt(rows, first, last) => {
                    if best.is_some() && way.until.is_none() {
                        break;
                    }
                    return Step::Unbuilt(rows, if way.forward { first } else { last - 1 });
                }
                Part::Kid(kid) => kid,
            };
            let Some(entry) = self.entry(kid) else { continue };
            let f = d.2.frame(entry.item);
            if way.grid && (f.y - way.from.y).abs() <= 0.5 {
                continue;
            }
            let Some(stop) = self.first_stop(kid) else { continue };
            let off = (middle(&f) - middle(&way.from)).abs();
            let same_line = best.is_some_and(|(_, y, _)| (y - f.y).abs() <= 0.5);
            let past = way
                .until
                .is_some_and(|until| if way.forward { f.y + f.height > until + 0.5 } else { f.y < until - 0.5 });
            match best {
                Some((_, _, least)) if way.grid && same_line => {
                    if off < least {
                        best = Some((stop, f.y, off));
                    }
                }
                Some(_) if way.until.is_none() || past => break,
                _ => {
                    best = Some((stop, f.y, off));
                    if !way.grid && (way.until.is_none() || past) {
                        break;
                    }
                }
            }
        }
        debug_assert!(!way.across || !way.grid);
        best.map_or(Step::Stay, |b| Step::To(b.0))
    }

    pub(super) fn move_in_list(&mut self, name: &'static str, repeats: bool) -> Option<bool> {
        let was = self.focused()?;
        Some(match self.step(name)? {
            Step::To(spot) if spot != was => {
                self.set_focus(Some(spot));
                self.show(spot, !repeats);
                true
            }
            Step::Unbuilt(rows, row) => {
                self.ask_for(rows, row, !repeats);
                false
            }
            Step::To(_) | Step::Stay => {
                let key = Key { name, modifiers: 0, field: 0, down: true, repeats, sends: false };
                match key.scrolls().filter(|_| !self.lies_ahead(was, name)) {
                    Some(aim) => _ = self.scroll_by_key(aim, !repeats),
                    None => self.show(was, !repeats),
                }
                true
            }
        })
    }

    fn lies_ahead(&self, spot: Spot, name: &str) -> bool {
        let place = self.drawing.as_ref().and_then(|d| d.2.place_in_scroll(spot.item, false));
        place.is_some_and(|(start, length, room)| match name {
            "pageUp" => start < -0.5,
            "pageDown" => start + length > room + 0.5,
            _ => false,
        })
    }

    pub(super) fn show(&mut self, spot: Spot, animated: bool) {
        self.requests.push((Place::Item(spot.item, spot.id), Aim::Near, animated));
    }

    pub(super) fn play_waiting(&mut self) {
        let mut waiting = mem::take(&mut self.lists.waiting);
        let mut done = 0;
        for key in &waiting {
            let adjusted = self.focused().filter(|&at| key.modifiers == 0 && self.adjusts(at, key.name));
            let is_press = matches!(key.name, "space" | "return" | "menu");
            let moves_row = !is_press && key.name != "tab" && key.modifiers != 0;
            let needs_rest = is_press || moves_row || adjusted.is_some();
            if self.items.order_unshown() || needs_rest && self.owes_update() {
                self.lists.tries = 0;
                break;
            }
            let moved = match key.name {
                "space" | "return" | "menu" | "tab" => self.play(key),
                name if moves_row => {
                    self.move_focused_row(name, key.repeats);
                    true
                }
                name => match adjusted {
                    Some(at) => {
                        self.adjust(at, name);
                        true
                    }
                    None => {
                        self.move_in_group(name, key.repeats) || self.move_in_list(name, key.repeats).unwrap_or(true)
                    }
                },
            };
            if !moved {
                self.lists.tries += 1;
                if self.lists.tries > TRIES {
                    done = waiting.len();
                }
                break;
            }
            self.lists.tries = 0;
            done += 1;
        }
        waiting.drain(..done);
        if waiting.is_empty() {
            self.lists.tries = 0;
        }
        self.lists.waiting = waiting;
    }

    pub(super) fn forget_lists(&mut self) {
        let mut rows = mem::take(&mut self.lists.rows);
        let had = rows.len();
        rows.retain(|r| self.entry_of(r.list).is_some() && self.entry_of(r.kid).is_some());
        let changed = rows.len() != had;
        self.lists.rows = rows;
        if changed {
            self.pin_rows();
        }
    }
}
