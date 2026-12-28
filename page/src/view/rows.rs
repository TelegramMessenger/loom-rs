use std::mem;
use std::rc::Rc;

use super::gates::Shown;
use super::state::{SEARCHED, State};
use super::{Event, Found, Place, Unbuilt, View};
use crate::items::{Cx, NO_ITEM, OWNED, RowEdit};
use crate::layout::{Aim, Env, Layout};
use crate::limits::{LONG_LIST_ROWS, ROWS_READ_FOR_A_KEY};
use crate::{LongList, NodeKind, PropKey, PropValue, Value, vm};

fn long_len(value: &Value, id: u64) -> Option<u64> {
    match value {
        Value::LongList(l) if l.id == id => Some(l.len),
        Value::List(items) => items.iter().find_map(|v| long_len(v, id)),
        Value::Record(r) => r.iter().find_map(|(_, v)| long_len(v, id)),
        _ => None,
    }
}

pub(super) struct LongIn {
    list: u64,
    slot: u32,
    path: Box<[u32]>,
}

fn find_long_lists(value: &Value, path: &mut Vec<u32>, found: &mut impl FnMut(u64, &[u32])) {
    let mut each = |values: &[Value]| {
        for (at, value) in (0..).zip(values).filter(|(_, value)| can_hold_long_lists(value)) {
            path.push(at);
            find_long_lists(value, path, found);
            path.pop();
        }
    };
    match value {
        Value::List(items) => each(items),
        Value::Record(record) => each(record.values()),
        Value::LongList(list) => found(list.id, path),
        _ => {}
    }
}

fn can_hold_long_lists(value: &Value) -> bool {
    matches!(value, Value::List(_) | Value::Record(_) | Value::LongList(_))
}

fn inside_mut<'a>(mut value: &'a mut Value, path: &[u32]) -> Option<&'a mut Value> {
    for &at in path {
        value = match value {
            Value::List(items) => Rc::make_mut(items).get_mut(at as usize)?,
            Value::Record(record) => record.value_mut(at as usize)?,
            _ => return None,
        };
    }
    Some(value)
}

fn has_long_list(value: &Value) -> bool {
    match value {
        Value::LongList(_) => true,
        Value::List(items) => items.iter().any(has_long_list),
        Value::Record(record) => record.values().iter().any(has_long_list),
        _ => false,
    }
}

fn set_len(value: &mut Value, id: u64, len: u64) -> bool {
    let mut paths = Vec::new();
    find_long_lists(value, &mut Vec::new(), &mut |list, path| {
        if list == id {
            paths.push(path.to_vec());
        }
    });
    for path in &paths {
        set_len_at(value, path, len);
    }
    !paths.is_empty()
}

fn set_len_at(value: &mut Value, path: &[u32], len: u64) {
    if let Some(Value::LongList(list)) = inside_mut(value, path) {
        *list = Rc::new(LongList { len, version: list.version.wrapping_add(1), ..**list });
    }
}

pub(super) fn row_request(args: &[Value]) -> Option<(Place, Aim, bool)> {
    let id = args.first().and_then(Value::as_str)?;
    let place = Place::Row(id.into(), args.get(1)?.clone());
    let (edge, animated) = match args.get(2) {
        animated @ Some(Value::Bool(_)) => ("", animated),
        edge => (edge.and_then(Value::as_str).unwrap_or(""), args.get(3)),
    };
    Some((place, Aim::Edge(edge.into()), animated.is_none_or(Value::is_truthy)))
}

pub(super) fn scroll_request(to: bool, args: &[Value]) -> Option<(Place, Aim, bool)> {
    let id = args.first().and_then(Value::as_str)?;
    let mut animated = args.get(2);
    let aim = if to {
        let row = match args.get(1) {
            Some(Value::Int(row)) => Some((*row).max(0) as u64),
            Some(Value::Double(row)) if row.is_finite() => Some(row.max(0.0) as u64),
            _ => None,
        };
        match row {
            Some(row) => {
                let edge = args.get(2).and_then(Value::as_str);
                if edge.is_some() {
                    animated = args.get(3);
                }
                Aim::Row(row, edge.unwrap_or("").into())
            }
            None => Aim::Edge(args.get(1).and_then(Value::as_str).unwrap_or("").into()),
        }
    } else {
        Aim::Offset(args.get(1).and_then(Value::as_finite_double)?)
    };
    Some((Place::Named(id.into()), aim, animated.is_none_or(Value::is_truthy)))
}

impl View {
    pub fn move_row(&mut self, id: &str, to: u64) -> Result<(), &'static str> {
        let Some(found) = self.find(id) else { return Err("no item has that id") };
        let found = self.reorderable(found)?;
        self.send_row(found, to)
    }

    pub(super) fn reorderable(&self, item: u32) -> Result<(u32, u32, u32), &'static str> {
        let mut row = item;
        loop {
            if row == NO_ITEM {
                return Err("neither it nor a row around it is in a loop with .onMove { … }");
            }
            let parent = self.items.parent(row);
            if self.items.is_row(row)
                && parent != NO_ITEM
                && let Some(PropValue::Action(action)) =
                    self.document.nodes[self.items.node(parent) as usize].prop(PropKey::OnMove)
            {
                return Ok((parent, *action as u32, row));
            }
            row = parent;
        }
    }

    pub(super) fn list_place(&mut self, at: u32, row: u32, to: Option<u64>) -> Result<(u64, usize), &'static str> {
        let restates = self.restates();
        let View { logic, document, slots, machine, work, items, edits, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        let pending = items.lazy(at).and_then(|l| edits.iter().find(|e| e.list == l.id));
        let from = if restates { items.list_index(&mut cx, at, row, edits) } else { Some(items.row_index(row)) };
        let from = from.ok_or("no item has that id")?;
        items.may_move(&mut cx, at, from, to.unwrap_or(from), pending.is_some())?;
        Ok((from, pending.map_or(0, |e| e.changes.len())))
    }

    pub(super) fn run_move(&mut self, (at, action, row): (u32, u32, u32), from: u64, to: u64) {
        let node = &self.document.nodes[self.items.node(at) as usize];
        let (base, takes_keys) = (usize::from(node.locals), node.prop(PropKey::MoveKeys).is_some());
        let Some(&start) = self.logic.handlers.actions.get(action as usize) else { return };
        let next = if takes_keys {
            let next = if to > from { to + 1 } else { to };
            let View { logic, document, slots, machine, work, items, .. } = self;
            let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
            let Some(next) = items.next_key(&mut cx, at, next, from) else { return items.end_order() };
            Some(next)
        } else {
            None
        };
        self.locals.clear();
        self.locals.extend(self.items.outer(at).iter().take(base).cloned());
        self.locals.extend([Value::Int(from as i64), Value::Int(to as i64)]);
        if let Some(next) = next {
            self.locals.extend([self.items.key(row).clone(), next]);
        }
        let key = self.awaits.start(self.items.numbers(), self.here(action, at));
        self.moving = Some(key);
        self.run_at(start, Some(key), None);
    }

    fn find(&self, id: &str) -> Option<u32> {
        let mut stack = vec![self.items.root()];
        while let Some(item) = stack.pop() {
            if self.items.value_of(&self.document, item, PropKey::Id).is_some_and(|v| v.as_str() == Some(id)) {
                return Some(item);
            }
            stack.extend(self.items.children(item).iter().rev());
        }
        None
    }

    pub fn rows_changed(&mut self, list: u64, changes: &[(u64, u64, u64)]) -> Result<(), &'static str> {
        if list & OWNED != 0 {
            return Err("no long list has that id");
        }
        self.find_long_lists();
        let from = self.long_lists.partition_point(|one| one.list < list);
        let to = self.long_lists.partition_point(|one| one.list <= list);
        let known = self.edits.iter().find(|e| e.list == list).map(|e| e.len);
        let mut len = known
            .or_else(|| {
                self.long_lists[from..to].first().and_then(|one| long_len(&self.slots[one.slot as usize], list))
            })
            .or_else(|| self.items.long_len(list))
            .or_else(|| self.items.find_in_instances(&self.logic.plans, |v| long_len(v, list)))
            .ok_or("no long list has that id")?;
        for &(first, removed, added) in changes {
            if first > len || removed > len - first {
                return Err("a change is outside the list");
            }
            len = (len - removed).checked_add(added).ok_or("a change is outside the list")?;
        }
        if len > LONG_LIST_ROWS {
            return Err("the list would be longer than memory allows");
        }
        if changes.is_empty() {
            return Ok(());
        }
        match self.edits.iter_mut().find(|e| e.list == list) {
            Some(edit) => {
                edit.changes.extend_from_slice(changes);
                edit.len = len;
            }
            None => self.edits.push(RowEdit { list, changes: changes.to_vec(), len, moved: NO_ITEM }),
        }
        for k in from..to {
            let one = &self.long_lists[k];
            let slot = one.slot as usize;
            set_len_at(&mut self.slots[slot], &one.path, len);
            let View { slots, dirty, changed, fresh, watch, .. } = self;
            State { slots, dirty, changed, fresh, watch }.mark(slot);
            self.dirty[slot] |= SEARCHED;
            self.note_given(slot);
        }
        self.items.change_in_instances(&self.logic.plans, |v| set_len(v, list, len), has_long_list);
        Ok(())
    }

    fn find_long_lists(&mut self) {
        let View { slots, dirty, long_lists, .. } = self;
        if dirty.iter().all(|flags| flags & SEARCHED != 0) {
            return;
        }
        long_lists.retain(|one| dirty[one.slot as usize] & SEARCHED != 0);
        for (slot, flags) in dirty.iter_mut().enumerate().filter(|(_, flags)| **flags & SEARCHED == 0) {
            *flags |= SEARCHED;
            find_long_lists(&slots[slot], &mut Vec::new(), &mut |list, path| {
                long_lists.push(LongIn { list, slot: slot as u32, path: path.into() });
            });
        }
        long_lists.sort_unstable_by_key(|one| (one.list, one.slot));
    }

    pub fn rows_held(&self, list: u64, from: u64) -> Option<(u64, u64)> {
        self.items.held(&self.document, &self.logic.plans, list, from, &self.edits)
    }

    pub(super) fn load_more(&mut self, scrolled: Option<u32>) {
        let Some(drawing) = &self.drawing else { return };
        let mut pages = mem::take(&mut self.pages);
        drawing.2.load_more(&mut pages);
        for (item, scroll, remaining) in pages.drain(..) {
            if scrolled.is_some_and(|s| s != scroll) {
                continue;
            }
            let Some(Value::Record(more)) = self.items.value_of(&self.document, item, PropKey::LoadMore) else {
                continue;
            };
            if !more.get("enabled").is_none_or(Value::is_truthy) {
                continue;
            }
            let name = more.get("id").and_then(Value::as_str).unwrap_or("list");
            let view = (item, self.items.id(item));
            let Some(drawing) = &self.drawing else { break };
            let shown = Shown { items: &self.items, layout: &drawing.2, document: &self.document };
            let gates = self.gates.get_or_insert_default();
            if gates.fire(name, view, shown, &more, remaining, &self.slots) {
                self.tell(".loadMore", &[Value::string(name)]);
            }
        }
        if let (Some(gates), Some(drawing)) = (&mut self.gates, &self.drawing) {
            gates.forget_others(Shown { items: &self.items, layout: &drawing.2, document: &self.document });
        }
        self.pages = pages;
    }

    pub(super) fn aim(&mut self, sends: bool) {
        let View { drawing, document, items, machine, requests, logic, slots, work, .. } = self;
        let Some(drawing) = drawing else { return };
        let (drawing, _, layout) = &mut **drawing;
        if !requests.is_empty() {
            let mut short = false;
            let mut unbuilt: Vec<Unbuilt> = Vec::new();
            let mut looked: Vec<(Rc<str>, Value, Option<Found>)> = Vec::new();
            for (place, aim, animated) in requests.drain(..) {
                let animated = animated && !layout.moves_at_once();
                let id = match place {
                    Place::Named(id) => id,
                    Place::Row(id, key) => {
                        let Aim::Edge(edge) = aim else { continue };
                        let known = looked.iter().position(|(of, k, _)| *of == id && vm::equal(k, &key));
                        let nth = known.unwrap_or_else(|| {
                            let env = Env { document, items, drawing, host: machine.host() };
                            let inside = layout.find(&env, &id);
                            let mut cx =
                                Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
                            let mut unread = ROWS_READ_FOR_A_KEY;
                            let found = inside.and_then(|e| {
                                items.loops_in(e).into_iter().find_map(|at| {
                                    if items.lazy(at).is_some() {
                                        let row = items.row_with_key(&mut cx, at, &key, &mut unread)?;
                                        return layout.shows_row(at, row).then_some(Found::Listed(at, row));
                                    }
                                    items.rows_with_key(at, &key).find_map(|row| {
                                        let mut views = items.views_of(document, row);
                                        views.retain(|&e| layout.shows(e));
                                        (!views.is_empty()).then_some(Found::Shown(views))
                                    })
                                })
                            });
                            looked.push((id, key, found));
                            looked.len() - 1
                        });
                        let scroll = match &looked[nth].2 {
                            Some(Found::Listed(at, row)) => layout.scroll_at(*at, &Aim::Row(*row, edge), animated),
                            Some(Found::Shown(views)) => layout.scroll_to_views(views, &edge, animated),
                            None => None,
                        };
                        unbuilt.retain(|late| Some(late.scroll) != scroll);
                        short |= scroll.is_some_and(|s| layout.short_of_rows(s));
                        continue;
                    }
                    Place::Ordered(order) => {
                        let scroll = layout.landmark(order).and_then(|e| layout.scroll_at(e, &aim, animated));
                        unbuilt.retain(|late| Some(late.scroll) != scroll);
                        short |= scroll.is_some_and(|s| layout.short_of_rows(s));
                        continue;
                    }
                    Place::Scroll(id) => {
                        let scroll = layout.scroll_item(id).and_then(|e| layout.scroll_at(e, &aim, animated));
                        unbuilt.retain(|late| Some(late.scroll) != scroll);
                        short |= scroll.is_some_and(|s| layout.short_of_rows(s));
                        continue;
                    }
                    Place::Item(item, id) => {
                        if items.has(item) && items.id(item) == id {
                            let mut scroll = layout.scroll_at(item, &aim, animated);
                            while let Some(s) = scroll {
                                unbuilt.retain(|late| late.scroll != s);
                                short |= layout.short_of_rows(s);
                                scroll = layout.scroll_around(s);
                            }
                        }
                        continue;
                    }
                };
                let env = Env { document, items, drawing, host: machine.host() };
                let mut scroll = layout.scroll_to(&env, &id, &aim, animated);
                unbuilt.retain(|late| Some(late.scroll) != scroll);
                let in_row = |row: u64, kind: NodeKind| match &aim {
                    Aim::Edge(edge) => Some(Aim::Row(row, edge.clone())),
                    Aim::Offset(offset) if !kind.is_scroll() => Some(Aim::Inside(0, row, *offset)),
                    _ => None,
                };
                if scroll.is_none() && matches!(aim, Aim::Edge(_) | Aim::Offset(_)) {
                    let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
                    if let Some((list, row, kind)) = items.find_row(&mut cx, &id)
                        && let Some(to_row) = in_row(row, kind)
                    {
                        scroll = layout.scroll_at(list, &to_row, animated);
                        unbuilt.retain(|late| Some(late.scroll) != scroll);
                        if let Some(scroll) = scroll.filter(|_| !kind.is_scroll()) {
                            unbuilt.push(Unbuilt { scroll, list, row, id, aim, animated });
                        }
                    }
                }
                if let Some(scroll) = scroll {
                    short |= layout.short_of_rows(scroll);
                }
            }
            let mut env = Env { document, items, drawing, host: machine.host() };
            if short || !unbuilt.is_empty() {
                layout.again(&mut env);
                self.settle_rows();
                self.aim_again(unbuilt);
            }
            if let Some(drawing) = &mut self.drawing {
                drawing.2.stop_settling();
            }
        }
        let View { drawing, moves, events, drag, .. } = self;
        let Some(drawing) = drawing else { return };
        let layout = &mut drawing.2;
        layout.take_moves(moves);
        if !sends {
            return;
        }
        for m in moves.drain(..) {
            if let Some(d) = drag.as_deref_mut() {
                d.sent_to_scroll(m.id);
            }
            events.retain(|e| !matches!(e, Event::Scroll { id, .. } if *id == m.id));
            events.push_back(Event::Scroll { id: m.id, to: m.to, motion: m.motion });
        }
    }

    fn aim_again(&mut self, unbuilt: Vec<Unbuilt>) {
        for Unbuilt { scroll, list, row, id, aim, animated } in unbuilt {
            let by_id = |env: &Env, layout: &mut Layout| layout.scroll_to(env, &id, &aim, animated);
            let moved = self.scroll_and_settle(by_id);
            let Aim::Offset(offset) = aim else { continue };
            if offset == 0.0 || moved == Some(scroll) {
                continue;
            }
            self.scroll_and_settle(|_, layout| layout.scroll_at(list, &Aim::Inside(0, row, 0.0), animated));
            if moved.is_none() && self.scroll_and_settle(by_id).is_none() {
                self.scroll_and_settle(|_, layout| layout.scroll_at(list, &Aim::Inside(0, row, offset), animated));
            }
        }
    }

    fn scroll_and_settle(&mut self, scroll: impl FnOnce(&Env, &mut Layout) -> Option<u32>) -> Option<u32> {
        let View { drawing, document, items, machine, .. } = self;
        let (drawing, _, layout) = &mut **drawing.as_mut()?;
        let mut env = Env { document, items, drawing, host: machine.host() };
        let scroll = scroll(&env, layout)?;
        if layout.short_of_rows(scroll) {
            layout.again(&mut env);
            self.settle_rows();
        }
        Some(scroll)
    }

    pub(super) fn page_back(&mut self) -> bool {
        let Some(drawing) = &mut self.drawing else { return false };
        drawing.2.take_bounced(&mut self.bounced);
        if self.bounced.is_empty() {
            return false;
        }
        let mut ran = false;
        for (item, page) in mem::take(&mut self.bounced) {
            let node = &self.document.nodes[self.items.node(item) as usize];
            if let Some(PropValue::Action(action)) = node.prop(PropKey::OnPage) {
                let action = *action as u32;
                let scope = self.items.scope(item).to_vec();
                self.perform(action, item, &scope, &[Value::Double(page as f64), Value::Bool(true)]);
                ran = true;
            }
        }
        ran
    }
}
