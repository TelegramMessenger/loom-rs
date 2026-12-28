use std::cmp::Ordering;
use std::mem;

use super::focus::Finger;
use super::{Event, View};
use crate::items::{Changed, Cx, Items, NO_ITEM, Order};
use crate::layout::{Lane, Layout, Lift, Rect};
use crate::pointer::{
    CANCEL, Contact, DOWN, KEEPS, LEAVE, LEFT, Lifting, MOUSE, MOVE, Pointer, PointerResult, UP, USED,
};

const GLIDE_SHARE: f64 = 0.2;
const GLIDE_ZONE: f64 = 64.0;
const GLIDE_FASTEST: f64 = 1500.0;
const GLIDE_STEP: f64 = 0.1;
const GLIDE_SLACK: f64 = 0.5;
const ROUNDING: f64 = 1e-6;

#[derive(Clone, Copy, Default)]
struct Glide {
    list: u64,
    speed: f64,
    until: f64,
}

#[derive(Default)]
pub(super) struct Drag {
    live: bool,
    pointer: Contact,
    at: u32,
    row: u32,
    row_id: u64,
    press: f64,
    now: f64,
    start: f64,
    offset: f64,
    top: f64,
    delta: f64,
    origin: f64,
    base: f64,
    list: u64,
    speed: f64,
    until: f64,
    glide: Glide,
    rested: bool,
    scrolling: u64,
    fixed_ahead: Option<(u32, u64, bool)>,
    unchecked: Changed,
    dirty: bool,
    caught: f64,
    tops: Vec<u32>,
    near: Vec<u32>,
    lifts: Vec<(u32, Lift)>,
    drawn: Vec<(u32, Rect)>,
    landing: Vec<(u32, Rect)>,
}

impl Drag {
    pub(super) fn is_live(&self) -> bool {
        self.live
    }

    pub(super) fn owes_update(&self) -> bool {
        self.live && self.dirty
    }

    pub(super) fn row(&self) -> Option<(u32, u64)> {
        self.live.then_some((self.row, self.row_id))
    }

    pub(super) fn state_changed(&mut self, changed: &Changed) {
        self.unchecked.add(changed);
    }

    pub(super) fn take_caught(&mut self) -> f64 {
        mem::take(&mut self.caught)
    }

    pub(super) fn landing(&self) -> &[(u32, Rect)] {
        &self.landing
    }

    pub(super) fn landed(&mut self) {
        self.landing.clear();
    }

    fn land(&mut self) {
        self.live = false;
        self.landing.clear();
        self.landing.extend_from_slice(&self.drawn);
    }

    pub(super) fn tops(&self) -> &[u32] {
        if self.live { &self.tops } else { &[] }
    }

    pub(super) fn gliding(&self) -> Option<u64> {
        (self.glide.speed != 0.0).then_some(self.glide.list)
    }

    pub(super) fn scrolled(&mut self, list: u64, rests: bool) {
        self.dirty |= self.live;
        self.rested |= rests && list == self.glide.list;
        if rests && list == self.scrolling {
            self.scrolling = 0;
        }
    }

    pub(super) fn sent_to_scroll(&mut self, list: u64) {
        self.scrolling = list;
        if list == self.glide.list {
            self.glide = Glide::default();
        }
    }

    fn place(&mut self, lane: &Lane, height: f64) -> f64 {
        let top = self.start + (self.now - self.press) + (lane.offset - self.offset) - (lane.base - self.base);
        let last = lane.high - height;
        self.top = top.min(last).max(lane.low);
        if top <= lane.low + ROUNDING && lane.is_at_start() {
            f64::NEG_INFINITY
        } else if top >= last - ROUNDING && lane.is_at_end() {
            f64::INFINITY
        } else {
            self.top + height / 2.0
        }
    }

    fn steer(&mut self, lane: &Lane) {
        self.list = lane.scroll;
        (self.speed, self.until) = if lane.scroll == 0 || self.origin.is_nan() {
            (0.0, 0.0)
        } else {
            glide_of(self.now - self.origin - (lane.base - self.base) + lane.offset, lane)
        };
        self.until -= lane.shift;
    }

    fn glide_owed(&self) -> Option<[Glide; 2]> {
        let speed = if self.live && self.list != self.scrolling { self.speed } else { 0.0 };
        let now = Glide { list: self.list, speed, until: if speed != 0.0 { self.until } else { 0.0 } };
        let sent = self.glide;
        if sent.list != now.list && sent.speed != 0.0 {
            let stop = Glide { list: sent.list, ..Glide::default() };
            return Some([stop, if now.speed != 0.0 { now } else { Glide::default() }]);
        }
        let changes = if now.speed == 0.0 || sent.speed == 0.0 {
            now.speed != sent.speed
        } else {
            self.rested
                || now.speed.signum() != sent.speed.signum()
                || (now.speed - sent.speed).abs() >= GLIDE_STEP * sent.speed.abs()
                || (now.until - sent.until).abs() > GLIDE_SLACK
        };
        changes.then_some([now, Glide::default()])
    }
}

fn glide_of(pointer: f64, lane: &Lane) -> (f64, f64) {
    let zone = ((lane.high - lane.low) * GLIDE_SHARE).min(GLIDE_ZONE);
    if zone <= 0.0 {
        return (0.0, 0.0);
    }
    let back = lane.low + zone - pointer;
    let ahead = pointer - (lane.high - zone);
    let (depth, until) = if back > 0.0 && !lane.is_at_start() {
        (-back, lane.offset - (lane.low - lane.begin))
    } else if ahead > 0.0 && !lane.is_at_end() {
        (ahead, lane.offset + (lane.end - lane.high))
    } else {
        return (0.0, 0.0);
    };
    let share = (depth.abs() / zone).min(1.0);
    (GLIDE_FASTEST * share * share * depth.signum(), until)
}

#[derive(Clone, Copy)]
enum Beyond {
    Drawn(u64, f64),
    Unbuilt,
    End,
}

struct Slots<'a, 'b> {
    items: &'a mut Items,
    cx: &'a mut Cx<'b>,
    layout: &'a Layout,
    near: &'a mut Vec<u32>,
    order: Order,
    space: u32,
}

impl Slots<'_, '_> {
    fn row(&self, to: u64, index: u64) -> Option<u32> {
        let listed = Order { to, ..self.order }.listed(index);
        self.items.row_at(self.order.at, self.order.shown(listed))
    }

    fn middle(&mut self, row: u32) -> Option<f64> {
        self.layout.row_tops(self.items, row, self.near);
        self.layout.span(self.near, self.space).map(|(start, end)| (start + end) / 2.0)
    }

    fn beyond(&mut self, to: u64, down: bool) -> Beyond {
        let mut index = to;
        loop {
            let Some(next) = (if down { index.checked_add(1) } else { index.checked_sub(1) }) else {
                return Beyond::End;
            };
            index = next;
            match self.row(to, index).map(|row| self.middle(row)) {
                Some(Some(middle)) => return Beyond::Drawn(index, middle),
                Some(None) => {}
                None if index < self.items.row_count(self.order.at) => return Beyond::Unbuilt,
                None => return Beyond::End,
            }
        }
    }

    fn is_fixed(&mut self, to: u64, index: u64) -> bool {
        let (first, last) = if index > to { (to + 1, index) } else { (index, to - 1) };
        (first..=last).any(|i| {
            let row = self.row(to, i);
            row.is_some_and(|row| self.items.is_fixed_row(self.cx, self.order.at, row))
        })
    }

    fn passed(&mut self, to: u64, down: bool, centre: f64) -> Option<u64> {
        let Beyond::Drawn(index, middle) = self.beyond(to, down) else { return None };
        let passed = if down { centre >= middle } else { centre <= middle };
        (passed && !self.is_fixed(to, index)).then_some(index)
    }

    fn near(&mut self, held: u32, start: u64, centre: f64) -> (u64, Option<u64>) {
        let Order { at, from, .. } = self.order;
        if self.items.is_fixed_row(self.cx, at, held) {
            return (from, None);
        }
        let mut to = start;
        while let Some(next) = self.passed(to, true, centre) {
            to = next;
        }
        while to <= start
            && let Some(next) = self.passed(to, false, centre)
        {
            to = next;
        }
        while to != from {
            let beside = if to > from { to - 1 } else { to + 1 };
            if self.row(to, beside).is_none_or(|row| self.middle(row).is_some()) {
                break;
            }
            to = beside;
        }
        if !matches!(self.beyond(to, true), Beyond::Unbuilt) && !matches!(self.beyond(to, false), Beyond::Unbuilt) {
            return (to, None);
        }
        let goal = self.layout.row_under_place(at, self.space, centre).map(|(under, middle)| match under.cmp(&to) {
            Ordering::Greater if centre < middle => under - 1,
            Ordering::Less if centre > middle => under + 1,
            _ => under,
        });
        (to, goal.filter(|&goal| goal != to))
    }
}

fn is_at_the_end(items: &Items, at: u32, stack: u32, down: bool) -> bool {
    let mut item = at;
    while item != stack && items.parent(item) != NO_ITEM {
        let around = items.children(items.parent(item));
        if (if down { around.last() } else { around.first() }) != Some(&item) {
            return false;
        }
        item = items.parent(item);
    }
    true
}

impl View {
    pub(super) fn dragging(&self) -> bool {
        self.drag.as_deref().is_some_and(Drag::is_live)
    }

    pub(super) fn drag_pointer(&mut self, p: &Pointer) -> Option<PointerResult> {
        let d = self.drag.as_deref_mut().filter(|d| d.live)?;
        let is_another = p.kind != MOUSE && p.action == DOWN && p.button == LEFT;
        if p.contact() != d.pointer || is_another {
            if p.action == DOWN {
                self.cancel_drag();
            }
            return None;
        }
        let used = PointerResult { flags: USED | KEEPS, item: 0, scroll: 0 };
        self.pointing.follow(p);
        match p.action {
            MOVE => {
                d.now = p.y;
                d.dirty = true;
                Some(used)
            }
            UP if p.button == LEFT => {
                d.now = p.y;
                self.follow_drag(true);
                let menu = self.pointing.take_held_menu().filter(|_| self.dragging());
                let moves = self.drop_drag();
                if let Some(menu) = menu.filter(|_| !moves) {
                    self.open_held_menu(&menu);
                }
                Some(PointerResult { flags: USED, ..used })
            }
            CANCEL => {
                self.cancel_drag();
                Some(PointerResult::default())
            }
            DOWN | UP | LEAVE => Some(used),
            _ => None,
        }
    }

    pub(super) fn may_lift(&mut self) -> bool {
        let Some(row) = self.pointing.lift_candidate() else { return false };
        let lifts = self.items.is_built(row.item, row.id)
            && self.moving.is_none()
            && self.items.order().is_none()
            && self.reorderable(row.item).is_ok_and(|(at, _, row)| self.list_place(at, row, None).is_ok());
        if !lifts {
            self.pointing.refuse_lift();
        }
        lifts
    }

    pub(super) fn lift(&mut self, l: Lifting) -> bool {
        self.focus.finger = Finger::Done;
        let lifted = self.items.is_built(l.row.item, l.row.id);
        let place = if lifted { self.reorderable(l.row.item).ok() } else { None };
        let placed = place.and_then(|(at, _, row)| self.list_place(at, row, None).ok().map(|_| (at, row)));
        let Some((at, row)) = placed.filter(|_| self.moving.is_none() && self.items.order().is_none()) else {
            self.pointing.set_lifted(false);
            return false;
        };
        let mut d = self.drag.take().unwrap_or_default();
        let found = self.drawing.as_ref().and_then(|drawing| {
            let layout = &drawing.2;
            layout.row_tops(&self.items, row, &mut d.tops);
            let lane = layout.lane(&d.tops)?;
            Some((lane, layout.span(&d.tops, lane.space)?))
        });
        let Some((lane, span)) = found else {
            self.drag = Some(d);
            self.pointing.set_lifted(false);
            return false;
        };
        d.origin = if lane.scroll == 0 {
            f64::NAN
        } else if let Some(hit) = self.pointing.hit_on(lane.scroll).filter(|_| !l.waited) {
            l.now - hit.y
        } else {
            let corners = self.corners(lane.scroll, self.clock.now);
            corners.map_or(f64::NAN, |c| c.iter().fold(f64::INFINITY, |y, c| y.min(c.1)))
        };
        if l.holds {
            self.pointing.keep(l.pointer);
        }
        let View { logic, document, slots, machine, work, items, .. } = self;
        items.start_drag(&Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work }, at, row);
        d.live = true;
        d.pointer = l.pointer;
        d.at = at;
        d.row = row;
        d.row_id = items.id(row);
        d.press = l.y;
        d.now = l.now;
        d.start = span.0;
        d.offset = lane.offset;
        d.base = lane.base;
        d.top = span.0;
        d.delta = 0.0;
        d.list = lane.scroll;
        d.scrolling = 0;
        d.unchecked = Changed::default();
        d.speed = 0.0;
        d.caught = l.y - l.now;
        d.dirty = true;
        self.drag = Some(d);
        true
    }

    pub(super) fn follow_drag(&mut self, dropping: bool) {
        let Some(mut d) = self.drag.take() else { return };
        if self.restated || self.restates() {
            d.fixed_ahead = None;
        }
        d.unchecked.add(&self.all_changed());
        if d.live {
            d.dirty = false;
            if !self.slot_drag(&mut d, dropping) {
                d.live = false;
                self.pointing.set_lifted(false);
                self.machine.host().lift(NO_ITEM, &[]);
            }
        }
        self.drag = Some(d);
        if !dropping {
            self.glide_drag();
        }
    }

    fn glide_drag(&mut self) {
        let Some(d) = self.drag.as_deref_mut() else { return };
        let owed = d.glide_owed();
        d.rested = false;
        let Some(owed) = owed else { return };
        for glide in owed.into_iter().filter(|g| g.list != 0) {
            self.events.push_back(Event::Glide { id: glide.list, speed: glide.speed, until: glide.until });
            d.glide = glide;
        }
    }

    fn slot_drag(&mut self, d: &mut Drag, dropping: bool) -> bool {
        d.speed = 0.0;
        let Some((order, row)) = self.items.dragged() else { return false };
        let View { logic, document, slots, machine, work, items, drawing, edits, pointing, .. } = self;
        let Some(drawing) = drawing else { return true };
        let layout = &drawing.2;
        layout.row_tops(items, row, &mut d.tops);
        let Some(lane) = layout.lane(&d.tops) else { return true };
        let Some((start, end)) = layout.span(&d.tops, lane.space) else { return true };
        d.steer(&lane);
        if pointing.holds_menu() {
            d.speed = 0.0;
        }
        let centre = d.place(&lane, end - start);
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        let at = order.at;
        let edited = items.lazy(at).is_some_and(|list| edits.iter().any(|e| e.list == list.id));
        let changed = mem::take(&mut d.unchecked);
        let start = if edited { order.to } else { items.pushed_back(&mut cx, order, &changed, edits) };
        let mut slots = Slots { items, cx: &mut cx, layout, near: &mut d.near, order, space: lane.space };
        let (mut to, goal) = slots.near(row, start, centre);
        if let Some(goal) = goal {
            if !dropping && edited {
                d.dirty = true;
            } else {
                to = if dropping && edited { goal } else { slots.items.slot_towards(slots.cx, at, to, goal) };
                if to != goal && (goal > to) == (d.speed > 0.0) {
                    d.speed = 0.0;
                }
            }
        }
        if d.speed != 0.0 {
            let down = d.speed > 0.0;
            let stops = match slots.beyond(to, down) {
                Beyond::Drawn(index, _) => {
                    let next = slots.row(to, index).map(|next| (next, slots.items.id(next)));
                    let known = d.fixed_ahead.filter(|&(row, id, _)| next == Some((row, id)));
                    let fixed = known.map_or_else(|| slots.is_fixed(to, index), |known| known.2);
                    d.fixed_ahead = next.map(|(row, id)| (row, id, fixed));
                    fixed
                }
                Beyond::Unbuilt => false,
                Beyond::End => !is_at_the_end(slots.items, at, lane.stack, down),
            };
            if stops || slots.items.is_fixed_row(slots.cx, at, row) {
                d.speed = 0.0;
            }
        }
        if to != order.to {
            drawing.2.reordered(at, order.to, to);
        }
        items.move_drag(to);
        true
    }

    pub(super) fn place_drag(&mut self) {
        let View { logic, document, slots, machine, work, items, drawing, drag, restated, .. } = self;
        let Some(d) = drag.as_deref_mut() else { return };
        let Some(drawing) = drawing else { return };
        let layout = &mut drawing.2;
        d.lifts.clear();
        d.dirty |= d.live && items.dragged().is_none();
        if d.live
            && let Some((order, row)) = items.dragged()
        {
            d.dirty |= items.is_fixed_by(&logic.plans, order.at, &d.unchecked);
            layout.row_tops(items, row, &mut d.tops);
            if let Some(lane) = layout.lane(&d.tops)
                && let Some((start, end)) = layout.span(&d.tops, lane.space)
            {
                let centre = d.place(&lane, end - start);
                if !d.dirty && (*restated || !layout.framed().is_empty()) {
                    let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
                    let near = &mut d.near;
                    let mut slots = Slots { items, cx: &mut cx, layout, near, order, space: lane.space };
                    let (to, goal) = slots.near(row, order.to, centre);
                    let to = goal.map_or(to, |goal| slots.items.slot_towards(slots.cx, order.at, to, goal));
                    d.dirty = to != order.to;
                }
                d.delta = d.top - start;
                d.drawn.clear();
                for &t in &d.tops {
                    let (x, y) = layout.place_in(t, lane.space);
                    let y = y + d.delta - if lane.scroll != 0 { lane.offset } else { 0.0 };
                    d.lifts.push((t, Lift { scroll: lane.scroll, x, y }));
                    let f = layout.exact_frame(t);
                    d.drawn.push((t, Rect { y: f.y + d.delta, ..f }));
                }
            }
        }
        layout.set_lifts(&d.lifts);
    }

    pub(super) fn drop_drag(&mut self) -> bool {
        let Some(d) = self.drag.as_deref_mut().filter(|d| d.live) else { return false };
        d.land();
        let (at, row) = (d.at, d.row);
        self.glide_drag();
        self.pointing.set_lifted(false);
        let action = self.reorderable(row).ok().map(|(_, action, _)| action);
        let restates = self.restates();
        let View { logic, document, slots, machine, work, items, edits, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        let dropped = if restates { items.dropped_at(&mut cx, edits) } else { items.order().map(|o| (o.from, o.to)) };
        items.end_drag(&mut cx);
        let moved = dropped.filter(|(from, to)| from != to).zip(action);
        match moved {
            Some(((from, to), action)) => self.run_move((at, action, row), from, to),
            None => self.items.end_order(),
        }
        moved.is_some()
    }

    pub(super) fn cancel_drag(&mut self) {
        let Some(d) = self.drag.as_deref_mut().filter(|d| d.live) else { return };
        d.land();
        self.glide_drag();
        self.pointing.set_lifted(false);
        let View { logic, document, slots, machine, work, items, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        items.end_drag(&mut cx);
        items.end_order();
    }
}
