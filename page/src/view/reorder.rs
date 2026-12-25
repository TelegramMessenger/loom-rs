use std::rc::Rc;

use super::View;
use super::focus::{Spot, WHOLE};
use crate::document::{Document, Node, PropKey};
use crate::drawing::{Changed, Drawing, Entry, IS_DISABLED, RowStops, TAKES_FOCUS, is_visual};
use crate::items::{Cx, Items, NO_ITEM, Order};
use crate::keys::Key;
use crate::layout::Layout;

pub(super) const BACK: u8 = 1;
pub(super) const AHEAD: u8 = 2;
pub(super) const ACROSS: u8 = 4;
pub(super) const BY_KEYS: u8 = 8;

const NAMES: [&str; 4] = ["Move up", "Move down", "Move earlier", "Move later"];
const HELP: [&str; 2] =
    ["Press Alt+Shift+Up or Alt+Shift+Down to move it", "Press Alt+Shift+Left or Alt+Shift+Right to move it"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ways {
    pub(super) item: u32,
    pub(super) id: u64,
    pub(super) ways: u8,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Words(Vec<Rc<str>>);

impl Words {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn actions(&self, ways: u8) -> impl Iterator<Item = &Rc<str>> {
        let first = if ways & ACROSS != 0 { 2 } else { 0 };
        directions(ways).filter_map(move |ahead| self.0.get(first + usize::from(ahead)))
    }

    pub(super) fn help(&self, ways: u8) -> Option<&Rc<str>> {
        let at = NAMES.len() + usize::from(ways & ACROSS != 0);
        self.0.get(at).filter(|_| ways & BY_KEYS != 0)
    }
}

fn directions(ways: u8) -> impl Iterator<Item = bool> {
    [(BACK, false), (AHEAD, true)].into_iter().filter(move |w| ways & w.0 != 0).map(|w| w.1)
}

struct Top {
    list: u32,
    row: u32,
    index: u64,
    item: u32,
    id: u64,
    has_focus: bool,
    is_fixed: bool,
    at: usize,
}

#[derive(Default)]
pub(super) struct Search {
    pub(super) ways: Vec<Ways>,
    tops: Vec<Top>,
    near: Vec<u32>,
}

fn beside(items: &Items, layout: &Layout, list: u32, row: u32, ahead: bool, tops: &mut Vec<u32>) -> Option<u64> {
    let count = items.row_count(list);
    let mut index = items.row_index(row);
    loop {
        index = if ahead { index.checked_add(1).filter(|&i| i < count)? } else { index.checked_sub(1)? };
        let Some(next) = items.row_at(list, index) else { return Some(index) };
        layout.row_tops(items, next, tops);
        if !tops.is_empty() {
            return Some(index);
        }
    }
}

fn movable_row(document: &Document, items: &Items, drawing: &Drawing, entry: &Entry) -> Option<(u32, u32)> {
    let around = drawing.entries().get(entry.parent as usize).map_or(NO_ITEM, |e| e.item);
    let mut row = entry.item;
    while row != around && row != NO_ITEM {
        let list = items.parent(row);
        if is_movable(document, items, row) {
            return Some((list, row));
        }
        row = list;
    }
    None
}

fn takes_focus(drawing: &Drawing, entry: &Entry) -> bool {
    drawing.look(entry).flags & TAKES_FOCUS != 0 && !drawing.leaving(entry)
}

fn find_tops(document: &Document, items: &Items, drawing: &Drawing, tops: &mut Vec<Top>) {
    let entries = drawing.entries();
    tops.clear();
    for (at, entry) in entries.iter().enumerate() {
        if drawing.leaving(entry) {
            continue;
        }
        let Some((list, row)) = movable_row(document, items, drawing, entry) else { continue };
        let inside = &entries[at..entry.end as usize];
        let has_focus = inside.iter().any(|e| takes_focus(drawing, e));
        if has_focus || inside.iter().any(|e| drawing.has_words(e.item)) {
            let index = items.row_index(row);
            tops.push(Top { list, row, index, item: entry.item, id: entry.id, has_focus, is_fixed: false, at });
        }
    }
    tops.sort_unstable_by_key(|t| (t.list, t.index, !t.has_focus, t.at));
    tops.dedup_by_key(|t| t.row);
}

fn is_movable(document: &Document, items: &Items, row: u32) -> bool {
    let list = items.parent(row);
    items.is_row(row) && list != NO_ITEM && document.nodes[items.node(list) as usize].prop(PropKey::OnMove).is_some()
}

pub(super) fn has_one_view(document: &Document, list: &Node) -> bool {
    match list.children[..] {
        [only] => is_visual(document.nodes[only as usize].kind),
        _ => false,
    }
}

fn find_rows(document: &Document, items: &Items, stops: &mut RowStops) {
    let RowStops { changed, rows, .. } = stops;
    rows.clear();
    for Changed { item, around } in changed.drain(..) {
        let mut at = item;
        while at != around && at != NO_ITEM && items.has(at) {
            if is_movable(document, items, at) {
                rows.push((0, at));
            }
            at = items.parent(at);
        }
    }
    if rows.len() < 2 {
        return;
    }
    for (depth, row) in rows.iter_mut() {
        let mut at = items.parent(*row);
        while at != NO_ITEM {
            *depth += 1;
            at = items.parent(at);
        }
    }
    rows.sort_unstable_by(|a, b| b.cmp(a));
    rows.dedup();
}

fn find_row_tops(document: &Document, items: &Items, drawing: &Drawing, row: u32, stops: &mut RowStops) {
    let RowStops { tops, walk, .. } = stops;
    tops.clear();
    walk.clear();
    walk.extend(items.children(row));
    while let Some(item) = walk.pop() {
        if drawing.look_of(item).is_some() {
            let at = drawing.position(item, items.id(item));
            tops.extend(at.filter(|&at| !drawing.leaving(&drawing.entries()[at as usize])));
        } else if !is_movable(document, items, item) {
            walk.extend(items.children(item));
        }
    }
    tops.sort_unstable();
}

impl View {
    fn row_along(&self, item: u32, name: &str) -> Option<((u32, u32, u32), bool)> {
        let layout = &self.drawing.as_ref()?.2;
        let mut inside = item;
        loop {
            let found = self.reorderable(inside).ok()?;
            let list = found.0;
            match name {
                "up" | "down" if layout.stacks_down(list) => return Some((found, name == "down")),
                "left" | "right" => {
                    if let Some(stack) = layout.stack_across(list) {
                        return Some((found, self.facing(stack, name) == "right"));
                    }
                }
                _ => {}
            }
            inside = list;
        }
    }

    pub(super) fn moves_row(&self, at: Spot, key: &Key) -> bool {
        let Some(name) = key.reorders() else { return false };
        let look = self.drawing.as_ref().and_then(|d| d.0.look_of(at.item));
        look.is_some_and(|l| l.flags & IS_DISABLED == 0) && self.row_along(at.item, name).is_some()
    }

    pub(super) fn move_focused_row(&mut self, name: &str, repeats: bool) {
        let Some(at) = self.focused() else { return };
        let Some((found, ahead)) = self.row_along(at.item, name).filter(|_| !self.dragging()) else { return };
        self.move_beside(found, ahead);
        self.show(at, !repeats);
    }

    pub(super) fn move_spoken_row(&mut self, at: Spot, index: usize) {
        let ways = self.speech.as_ref().map_or(0, |s| s.ways_of(at.item, at.id));
        let Some(ahead) = directions(ways).nth(index) else { return };
        let Ok(found) = self.reorderable(at.item) else { return };
        self.move_beside(found, ahead);
        self.show(Spot { part: WHOLE, ..at }, true);
    }

    fn move_beside(&mut self, (list, action, row): (u32, u32, u32), ahead: bool) {
        let Some(drawing) = &self.drawing else { return };
        let Some(to) = beside(&self.items, &drawing.2, list, row, ahead, &mut Vec::new()) else { return };
        let was = self.items.row_index(row);
        let Ok((from, _)) = self.list_place(list, row, None) else { return };
        let Some(to) = (from + to).checked_sub(was) else { return };
        _ = self.send_row((list, action, row), to);
    }

    pub(super) fn send_row(&mut self, (list, action, row): (u32, u32, u32), to: u64) -> Result<(), &'static str> {
        if self.moving.is_some() || self.items.order().is_some() {
            return Err("a move is still landing");
        }
        let (from, mark) = self.list_place(list, row, Some(to))?;
        if from == to {
            return Ok(());
        }
        let View { logic, document, slots, machine, work, items, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        items.set_order(&mut cx, Order { at: list, id: items.id(list), from, to }, row, mark);
        self.run_move(list, action, from, to);
        Ok(())
    }

    pub(super) fn settle_row_stops(&mut self) {
        let View { logic, document, slots, machine, work, items, drawing, .. } = self;
        let Some(d) = drawing else { return };
        let (drawing, theme, layout) = &mut **d;
        let Some(mut stops) = drawing.take_row_stops() else { return };
        find_rows(document, items, &mut stops);
        let cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        for k in 0..stops.rows.len() {
            let row = stops.rows[k].1;
            let list = items.parent(row);
            find_row_tops(document, items, drawing, row, &mut stops);
            let tops = &stops.tops;
            let entries = drawing.entries();
            let inside = |top: u32| &entries[top as usize..entries[top as usize].end as usize];
            let takes =
                |e: &Entry| (drawing.takes_focus_itself(e.item) || drawing.is_row_stop(e.item)) && !drawing.leaving(e);
            let is_taken = |&top: &u32| {
                let (own, others) = (&entries[top as usize], &inside(top)[1..]);
                drawing.takes_focus_itself(own.item) || others.iter().any(takes)
            };
            let mut own = tops.iter().copied().filter(|&top| !drawing.is_quiet(entries[top as usize].item));
            let first = own.next();
            let moves = layout.stacks_down(list) || layout.stack_across(list).is_some();
            let stop = first.filter(|_| moves && !tops.iter().any(is_taken) && !items.is_fixed_now(&cx, list, row));
            let says = |top: &u32| inside(*top).iter().any(|e| drawing.has_words(e.item));
            let stop = stop.map(|first| if says(&first) { first } else { own.find(says).unwrap_or(first) });
            for &top in tops {
                drawing.set_row_stop(top, stop == Some(top), theme.screen_reader);
            }
        }
        drawing.give_row_stops(stops);
    }

    pub(super) fn words_for_moving(&mut self) -> Words {
        let host = self.machine.host();
        Words(NAMES.iter().chain(&HELP).map(|key| host.string(key, &[]).unwrap_or_else(|| Rc::from(*key))).collect())
    }

    pub(super) fn find_ways(&mut self, search: &mut Search, from_nothing: bool) {
        let View { logic, document, slots, machine, work, items, drawing, .. } = self;
        let Search { ways: found, tops, near } = search;
        found.clear();
        let Some(d) = drawing else { return };
        let (drawing, _, layout) = &**d;
        find_tops(document, items, drawing, tops);
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        let mut is_fixed = |items: &mut Items, list, row| {
            if from_nothing { items.is_fixed_row(&mut cx, list, row) } else { items.is_fixed_now(&cx, list, row) }
        };
        for top in tops.iter_mut() {
            top.is_fixed = is_fixed(items, top.list, top.row);
        }
        for (at, &Top { list, row, index: from, item, id, has_focus, is_fixed: stays, .. }) in tops.iter().enumerate() {
            let mut ways = if layout.stacks_down(list) {
                0
            } else if layout.stack_across(list).is_some() {
                ACROSS
            } else {
                continue;
            };
            if stays {
                continue;
            }
            for (way, ahead) in [(BACK, false), (AHEAD, true)] {
                let next = if ahead { from.checked_add(1) } else { from.checked_sub(1) };
                let other = tops.get(if ahead { at + 1 } else { at.wrapping_sub(1) });
                let can_go = match other.filter(|t| t.list == list && Some(t.index) == next) {
                    Some(other) => !other.is_fixed,
                    None => beside(items, layout, list, row, ahead, near).is_some_and(|to| {
                        let mut passed = if ahead { from + 1..to + 1 } else { to..from };
                        !passed.any(|i| items.row_at(list, i).is_some_and(|row| is_fixed(items, list, row)))
                    }),
                };
                if can_go {
                    ways |= way;
                }
            }
            if ways & (BACK | AHEAD) != 0 {
                found.push(Ways { item, id, ways: if has_focus { ways | BY_KEYS } else { ways } });
            }
        }
        found.sort_unstable_by_key(|w| w.item);
    }
}
