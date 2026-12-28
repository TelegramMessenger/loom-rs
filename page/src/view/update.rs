use std::mem;

use super::drag::Drag;
use super::state::{CHANGED, State};
use super::{Event, OSCILLATION, Published, ROW_PASSES, View};
use crate::drawing::{CHANGE_ANIMATIONS, Parting};
use crate::handlers::NONE;
use crate::items::{Cx, ENVIRONMENT, NO_ITEM, slot_bit};
use crate::layout::Env;
use crate::motion::{Changes, Plays};
use crate::vm::equal_in_other_kinds;
use crate::{PropKey, PropValue, Value};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    First,
    AfterMeasure,
    Again,
}

impl Published {
    pub(super) fn settle(&mut self) {
        self.at = f64::NEG_INFINITY;
        self.is_measured = false;
    }
}

impl View {
    pub fn needs_update(&self) -> bool {
        if self.is_refused() {
            return false;
        }
        self.owes_beginning() || self.owes_update() || self.next() < self.reported
    }

    pub(super) fn restates(&self) -> bool {
        self.relabel || !self.changed.is_empty() || !self.edits.is_empty() || self.items.owes_instances()
    }

    pub(super) fn owes_update(&self) -> bool {
        self.is_laid || self.owes_layout() || self.unsettled()
    }

    fn owes_layout(&self) -> bool {
        self.restates()
            || !self.requests.is_empty()
            || self.drawing.is_some() && (self.focus.owes_update() || self.lists.is_waiting())
            || !self.sized.is_empty()
            || self.retheme
            || self.reword
            || self.renew
            || self.relayout
            || self.pointing.needs_restyle()
            || self.pointing.owes_kept()
            || self.moving.is_some_and(|k| !self.awaits.is_running(k))
            || self.items.order_unshown()
            || self.items.order_slid()
            || self.drag.as_deref().is_some_and(Drag::owes_update)
    }

    fn unsettled(&self) -> bool {
        self.drawing.as_ref().is_some_and(|d| d.2.unsettled())
    }

    fn remeasure(&mut self) {
        if self.sized.is_empty() {
            return;
        }
        if let Some(d) = &mut self.drawing {
            let (drawing, _, layout) = &mut **d;
            self.sized.sort_unstable();
            self.sized.dedup();
            for e in drawing.entries() {
                if self.sized.binary_search(&e.id).is_ok() {
                    layout.size_changed(e.item);
                }
            }
            if self.is_laid {
                drawing.unshown(&self.sized, |item| layout.size_changed(item));
            }
        }
        self.sized.clear();
    }

    pub fn update(&mut self, now: f64) {
        self.run_update(now);
        self.pointing.tell_kept();
        self.reported = self.next();
    }

    pub fn measure(&mut self, now: f64) -> (f64, f64) {
        if !self.has_begun() && !self.begin(now) {
            return (0.0, 0.0);
        }
        self.build_waiting_items();
        self.start_clock(now);
        self.refresh();
        let was_ever_laid = self.drawing.as_ref().is_none_or(|d| d.2.is_laid());
        if self.owes_layout() || !self.is_laid && (self.unsettled() || !was_ever_laid) {
            self.end_moved_order();
            let mask = self.changed_mask();
            if let Some(d) = self.drag.as_deref_mut() {
                d.state_changed(mask);
            }
            self.remember_before();
            if let Some(drawing) = &mut self.drawing {
                drawing.2.keep_screen();
            }
            self.lay_out(false);
            self.is_laid = self.drawing.is_some();
            if let Some(drawing) = &mut self.drawing {
                drawing.0.mark_gone(self.items.parting());
                drawing.2.order_screen();
            }
        }
        self.natural_size()
    }

    pub fn natural_size(&self) -> (f64, f64) {
        let Some(drawing) = &self.drawing else { return (0.0, 0.0) };
        let (drawing, _, layout) = &**drawing;
        let root = self.items.root();
        if root == NO_ITEM || drawing.is_hidden(root) || !layout.shown(root) {
            return (0.0, 0.0);
        }
        let frame = layout.frame(root);
        (frame.width, frame.height)
    }

    fn end_moved_order(&mut self) {
        if self.moving.is_some_and(|k| !self.awaits.is_running(k)) {
            self.moving = None;
            self.items.end_order();
        }
    }

    fn remember_before(&mut self) {
        let restates = self.restates() || self.is_laid && self.restated;
        let Some(drawing) = &mut self.drawing else { return };
        let (drawing, _, layout) = &mut **drawing;
        self.pressing |= self.pointing.pressed().map(|t| (t.item, t.id)) != drawing.pressed();
        let hint =
            self.animation > 0.0 || self.structural > 0.0 && restates || self.pressing || self.items.order().is_some();
        self.animations.catch_up(drawing, layout, hint);
        layout.watch_widths(self.animations.follows() || self.structural > 0.0);
    }

    fn note_places_before(&mut self) {
        let may_leave = self.owes_update() && self.drawing.as_ref().is_some_and(|d| d.2.has_scrolls());
        if may_leave
            && self.has_matched()
            && let Some(drawing) = &mut self.drawing
        {
            drawing.2.note_places_before();
        }
    }

    fn lay_out(&mut self, sends: bool) {
        self.remeasure();
        self.published.iter_mut().filter(|p| p.is_measured).for_each(Published::settle);
        self.recompute(if self.is_laid { Pass::AfterMeasure } else { Pass::First });
        if self.drawing.is_none() {
            return;
        }
        let mut pass = 0;
        loop {
            self.aim(sends);
            let paged = self.page_back();
            if pass == 2 || !(self.publish(None, true, !sends) || paged) {
                break;
            }
            pass += 1;
            self.refresh();
            self.recompute(Pass::Again);
        }
    }

    fn run_update(&mut self, now: f64) {
        if !self.has_begun() && !self.begin(now) {
            return;
        }
        self.build_waiting_items();
        self.run_to(now);
        self.end_moved_order();
        let owed_layout = !self.is_laid || self.owes_layout();
        self.follow_drag(false);
        self.remember_before();
        self.note_places_before();
        if owed_layout || self.owes_layout() {
            self.lay_out(true);
        }
        self.is_laid = false;
        self.published.iter_mut().for_each(|p| p.is_measured = false);
        if let Some(drawing) = &mut self.drawing {
            drawing.2.forget_screen();
        }
        self.date();
        if self.drawing.is_none() {
            self.items.take_reordered();
            return;
        }
        self.aim(true);
        self.load_more(None);
        self.place_drag();
        let at_once = self.drawing.as_ref().is_some_and(|d| d.2.moves_at_once());
        let given = mem::take(&mut self.plays);
        let plays = if at_once { Plays::Nothing } else { given };
        let recolors = mem::take(&mut self.recolors);
        let plays_all = plays == Plays::Everything;
        self.animated = mem::take(&mut self.animation);
        let curve = self.curve.take();
        let pressing = mem::take(&mut self.pressing);
        let caught = self.drag.as_deref_mut().map_or(0.0, Drag::take_caught);
        let View {
            drawing,
            items,
            document,
            animations,
            clock,
            animated,
            restated,
            structural,
            events,
            drag,
            row_edits,
            ..
        } = self;
        if let Some(drawing) = drawing {
            let (drawing, theme, layout) = &mut **drawing;
            let scrolled = layout.has_scrolled();
            let scrolls = *restated && *structural > 0.0 && scrolled;
            let structural = if *restated && !(scrolled && drawing.only_scrolled()) { *structural } else { 0.0 };
            let animation = *animated;
            drawing.expire(clock.now);
            let slide = items.take_reordered();
            let moves = plays_all && (animation > 0.0 || structural > 0.0);
            let parting = Parting { moves, still: !plays_all, sent_off: animations.sent_off() };
            drawing.finish_parting(items, Some(layout), parting);
            items.recycle(|item| drawing.keeps(item));
            let mut released = Vec::new();
            drawing.take_released(&mut released);
            for item in released.drain(..) {
                items.release(item);
            }
            if drawing.restructured() && !events.is_empty() {
                let is_drawn = |id| drawing.entries().iter().any(|e| e.id == id);
                events.retain(|e| !matches!(e, Event::Scroll { id, .. } if !is_drawn(*id)));
            }
            if animations.fades() {
                animations.flag_faded(drawing, clock.now);
            }
            animations.update(&Changes {
                document,
                items,
                drawing,
                layout,
                theme,
                now: clock.now,
                animation,
                curve: curve.as_deref(),
                structural,
                plays,
                at_once,
                recolors,
                pressing,
                appear: *restated && plays_all,
                scrolls,
                slide,
                lifted: drag.as_deref().map_or(&[], Drag::tops),
                caught,
                landing: drag.as_deref().map_or(&[], Drag::landing),
            });
            layout.end_scrolls();
            layout.forget_places_before();
            layout.move_as_asked();
            row_edits.clear();
            if let Some(d) = drag.as_deref_mut() {
                d.landed();
            }
            drawing.flag_all(animations.changed(), CHANGE_ANIMATIONS);
            for &(item, until) in animations.leaving() {
                drawing.leave_until(item, until);
            }
        }
        if let Some(drawing) = &mut self.drawing {
            for layout in drawing.0.forgotten() {
                self.machine.host().forget_text(layout);
            }
        }
        self.settle_row_stops();
        self.settle_focus(at_once);
        self.speak();
        self.recheck();
    }

    pub(super) fn changed_mask(&self) -> u64 {
        let relabeled = if self.relabel { ENVIRONMENT } else { 0 };
        self.changed.iter().fold(relabeled, |mask, &s| mask | slot_bit(s as usize))
    }

    fn recompute(&mut self, pass: Pass) {
        let again = pass == Pass::Again;
        let relabel = !again && mem::take(&mut self.relabel);
        let mask = self.changed_mask() | if relabel { ENVIRONMENT } else { 0 };
        for &s in &self.changed {
            self.dirty[s as usize] &= !CHANGED;
        }
        if let Some(gates) = &mut self.gates {
            gates.note(&self.changed, &self.slots);
        }
        self.changed.clear();
        let edits = if again { Vec::new() } else { mem::take(&mut self.edits) };
        let restates = mask != 0 || self.items.owes_instances();
        self.unspoken |= restates;
        if !again {
            let has_scrolled = self.drawing.as_ref().is_some_and(|d| d.2.has_scrolled());
            if pass == Pass::First {
                self.items.start_update(has_scrolled);
                self.row_edits.clear();
                self.restated = false;
            } else {
                self.items.go_on(has_scrolled);
            }
            self.restated |= restates || !edits.is_empty();
        } else if let Some(d) = self.drag.as_deref_mut() {
            d.state_changed(mask);
        }
        let View { logic, document, slots, machine, work, items, row_edits, .. } = self;
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        items.update(&mut cx, mask, edits);
        let known = row_edits.len();
        items.take_edits(row_edits);
        self.relayout = false;
        let View { drawing, document, items, machine, retheme, remeasure, reword, renew, .. } = self;
        let View { pointing, plays, drag, clock, .. } = self;
        if let Some(drawing) = drawing {
            let (drawing, theme, layout) = &mut **drawing;
            let is_still = *plays != Plays::Everything || layout.moves_at_once();
            layout.edit_rows(&row_edits[known..]);
            if again {
                drawing.again(document, items, theme, false);
                drawing.part_texts(items, layout, is_still);
                layout.again(&mut Env { document, items, drawing, host: machine.host() });
            } else {
                let retheme = mem::take(retheme);
                let everything = mem::take(remeasure) || retheme;
                if pass == Pass::First {
                    drawing.prepare(document, items, theme, retheme);
                } else {
                    drawing.again(document, items, theme, retheme);
                }
                let has_new_assets = mem::take(renew);
                if mem::take(reword) || has_new_assets {
                    drawing.renew(items, theme, has_new_assets);
                }
                for t in pointing.reveals() {
                    drawing.reveal(t.item, t.id);
                }
                let changed: Vec<(u32, u64)> = pointing.restyled().iter().map(|t| (t.item, t.id)).collect();
                let pair = |t: Option<crate::pointer::Target>| t.map(|t| (t.item, t.id));
                let lit = pointing.lit_all().iter().map(|t| (t.item, t.id));
                drawing.restyle(document, items, theme, lit, pair(pointing.pressed()), &changed);
                drawing.raise(document, items, theme, drag.as_deref().and_then(Drag::row), clock.now);
                if pass == Pass::AfterMeasure {
                    drawing.forget_unseen_texts();
                }
                drawing.part_texts(items, layout, is_still);
                let mut env = Env { document, items, drawing, host: machine.host() };
                if pass == Pass::First {
                    layout.update(&mut env, everything);
                } else {
                    layout.go_on(&mut env, everything);
                }
            }
        }
        self.settle_rows();
    }

    pub(super) fn settle_rows(&mut self) {
        for _ in 0..ROW_PASSES {
            let View { logic, document, slots, machine, work, items, drawing, windows, row_edits, plays, .. } = self;
            let Some(drawing) = drawing else { return };
            let (drawing, theme, layout) = &mut **drawing;
            if !layout.unsettled() {
                return;
            }
            layout.take_windows(windows);
            let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
            for w in windows.drain(..) {
                items.window(&mut cx, &w, row_edits);
            }
            drawing.again(document, items, theme, false);
            let is_still = *plays != Plays::Everything || layout.moves_at_once();
            drawing.part_texts(items, layout, is_still);
            layout.again(&mut Env { document, items, drawing, host: machine.host() });
        }
    }

    pub(super) fn publish(&mut self, scrolled: Option<u32>, guarded: bool, is_measured: bool) -> bool {
        let now = self.clock.now;
        let View { drawing, document, items, slots, dirty, changed, fresh, published, watch, .. } = self;
        let Some(drawing) = drawing else { return false };
        let layout = &drawing.2;
        if layout.listed().is_empty() {
            return false;
        }
        let mut state = State { slots, dirty, changed, fresh, watch };
        let mut wrote_any = false;
        let mut runs = Vec::new();
        for &item in layout.listed() {
            if scrolled.is_some_and(|s| s != item) || !layout.is_shown(item) {
                continue;
            }
            let (scroll_slot, geometry_slot) = layout.slots(item);
            let mut wrote = false;
            let mut changed = false;
            let mut write = |slot: u32, value: Value| {
                let old = state.slots[slot as usize].clone();
                if state.set(slot as usize, value) {
                    wrote = true;
                    changed |= !equal_in_other_kinds(&old, &state.slots[slot as usize]);
                }
            };
            if scroll_slot != NONE {
                write(scroll_slot, layout.offset_value(item));
            }
            if geometry_slot != NONE {
                let value = layout.geometry(item);
                let id = items.id(item);
                let at = match published.iter().position(|p| p.item == item && p.id == id) {
                    Some(at) => at,
                    None => {
                        published.push(Published {
                            item,
                            id,
                            value: Value::Null,
                            previous: Value::Null,
                            at: 0.0,
                            is_measured,
                        });
                        published.len() - 1
                    }
                };
                let p = &mut published[at];
                let bounced = guarded && value == p.previous && now - p.at < OSCILLATION;
                if value != p.value && !bounced {
                    p.previous = mem::replace(&mut p.value, value.clone());
                    p.at = now;
                    p.is_measured = is_measured;
                    write(geometry_slot, value);
                }
            }
            if !wrote {
                continue;
            }
            wrote_any = true;
            if !changed {
                continue;
            }
            let node = &document.nodes[items.node(item) as usize];
            if let Some(PropValue::Action(action)) = node.prop(PropKey::OnChange) {
                let value = if node.kind.is_scroll() { layout.offset_value(item) } else { layout.geometry(item) };
                runs.push((*action as u32, item, value));
            }
        }
        if published.len() > 2 * layout.listed().len() + 8 {
            published.retain(|p| layout.is_shown(p.item) && items.id(p.item) == p.id);
        }
        for (action, item, value) in runs {
            let scope = self.items.scope(item).to_vec();
            self.perform(action, item, &scope, &[value]);
        }
        wrote_any
    }
}
