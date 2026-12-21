use super::View;
use crate::items::{Cx, Order};
use crate::layout::{Lift, Rect};
use crate::pointer::{CANCEL, DOWN, KEEPS, LEAVE, LEFT, Lifting, MOVE, Pointer, PointerResult, UP, USED};

#[derive(Default)]
pub(super) struct Drag {
    live: bool,
    pointer: u32,
    at: u32,
    row: u32,
    row_id: u64,
    press: f64,
    now: f64,
    start: f64,
    offset: f64,
    top: f64,
    delta: f64,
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

    pub(super) fn take_caught(&mut self) -> f64 {
        std::mem::take(&mut self.caught)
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
}

impl View {
    pub(super) fn dragging(&self) -> bool {
        self.drag.as_deref().is_some_and(Drag::is_live)
    }

    pub(super) fn drag_pointer(&mut self, p: &Pointer) -> Option<PointerResult> {
        let d = self.drag.as_deref_mut().filter(|d| d.live)?;
        if p.id != d.pointer {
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
                self.follow_drag();
                self.drop_drag();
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
        let lifts = self.items.has(row.item)
            && self.items.id(row.item) == row.id
            && self.moving.is_none()
            && self.items.order().is_none()
            && self.reorderable(row.item).is_ok_and(|(at, _, row)| self.list_place(at, row, None).is_ok());
        if !lifts {
            self.pointing.refuse_lift();
        }
        lifts
    }

    pub(super) fn lift(&mut self, l: Lifting, now: f64) {
        let lifted = self.items.has(l.row.item) && self.items.id(l.row.item) == l.row.id;
        let place = if lifted { self.reorderable(l.row.item).ok() } else { None };
        let placed = place.and_then(|(at, _, row)| self.list_place(at, row, None).ok().map(|p| (at, row, p)));
        let Some((at, row, (from, mark))) = placed.filter(|_| self.moving.is_none() && self.items.order().is_none())
        else {
            self.pointing.set_lifted(false);
            return;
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
            return;
        };
        let View { logic, document, slots, machine, work, items, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        items.start_drag(&mut cx, Order { at, id: items.id(at), from, to: from }, row, mark);
        d.live = true;
        d.pointer = l.pointer;
        d.at = at;
        d.row = row;
        d.row_id = items.id(row);
        d.press = l.y;
        d.now = now;
        d.start = span.0;
        d.offset = lane.offset;
        d.top = span.0;
        d.delta = 0.0;
        d.caught = l.y - now;
        d.dirty = true;
        self.drag = Some(d);
    }

    pub(super) fn follow_drag(&mut self) {
        let Some(mut d) = self.drag.take() else { return };
        if d.live {
            d.dirty = false;
            if !self.slot_drag(&mut d) && self.items.order().is_none() {
                d.live = false;
                self.pointing.set_lifted(false);
            }
        }
        self.drag = Some(d);
    }

    fn slot_drag(&mut self, d: &mut Drag) -> bool {
        let Some((order, row)) = self.items.dragged() else { return self.items.order().is_some() };
        let View { logic, document, slots, machine, work, items, drawing, .. } = self;
        let Some(drawing) = drawing else { return true };
        let layout = &drawing.2;
        layout.row_tops(items, row, &mut d.tops);
        let Some(lane) = layout.lane(&d.tops) else { return true };
        let Some((start, end)) = layout.span(&d.tops, lane.space) else { return true };
        let height = end - start;
        let top = d.start + (d.now - d.press) + (lane.offset - d.offset);
        let top = top.min(lane.high - height).max(lane.low);
        d.top = top;
        let centre = top + height / 2.0;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        let at = order.at;
        let mut to = order.to;
        while let Some(next) = items.row_at(at, to + 1) {
            layout.row_tops(items, next, &mut d.near);
            let Some((a, b)) = layout.span(&d.near, lane.space) else { break };
            if centre < (a + b) / 2.0 || items.is_fixed_row(&mut cx, at, next) {
                break;
            }
            to += 1;
        }
        while to <= order.to {
            if to == 0 {
                break;
            }
            let Some(next) = items.row_at(at, to - 1) else { break };
            layout.row_tops(items, next, &mut d.near);
            let Some((a, b)) = layout.span(&d.near, lane.space) else { break };
            if centre > (a + b) / 2.0 || items.is_fixed_row(&mut cx, at, next) {
                break;
            }
            to -= 1;
        }
        if to != order.to {
            drawing.2.reordered(at, order.to, to);
        }
        items.move_drag(to);
        true
    }

    pub(super) fn place_drag(&mut self) {
        let Some(d) = self.drag.as_deref_mut() else { return };
        let Some(drawing) = &mut self.drawing else { return };
        let layout = &mut drawing.2;
        d.lifts.clear();
        if d.live
            && let Some((_, row)) = self.items.dragged()
        {
            layout.row_tops(&self.items, row, &mut d.tops);
            if let Some(lane) = layout.lane(&d.tops)
                && let Some((start, _)) = layout.span(&d.tops, lane.space)
            {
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

    pub(super) fn drop_drag(&mut self) {
        let Some(d) = self.drag.as_deref_mut().filter(|d| d.live) else { return };
        d.land();
        let (at, row) = (d.at, d.row);
        self.pointing.set_lifted(false);
        let action = self.reorderable(row).ok().map(|(_, action, _)| action);
        let View { logic, document, slots, machine, work, items, edits, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        let pending = items.lazy(at).and_then(|l| edits.iter().find(|e| e.list == l.id));
        let dropped = items.dropped_at(&mut cx, pending);
        items.end_drag(&mut cx);
        match (dropped, action) {
            (Some((from, to)), Some(action)) if from != to => self.run_move(at, action, from, to),
            _ => self.items.end_order(),
        }
    }

    pub(super) fn cancel_drag(&mut self) {
        let Some(d) = self.drag.as_deref_mut().filter(|d| d.live) else { return };
        d.land();
        self.pointing.set_lifted(false);
        let View { logic, document, slots, machine, work, items, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        items.end_drag(&mut cx);
        items.end_order();
    }
}
