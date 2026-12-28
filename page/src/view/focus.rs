use std::mem;
use std::rc::Rc;

use super::lists::{Step, TRIES, Waiting};
use super::{Event, View};
use crate::document::{Document, PropKey};
use crate::drawing::{
    Content, Control, ControlKind, Drawing, Entry, IS_DISABLED, Kind, RUN_STARTS_LINK, SCROLL_ACROSS, SCROLL_PAGES,
    TAKES_FOCUS, Text,
};
use crate::items::{Items, NO_ITEM};
use crate::keys::{Key, Taken};
use crate::layout::Layout;
use crate::pointer::{
    ALT, CANCEL, COMMAND, CONTROL, FOCUSES, Heard, LEFT, MOVE, Pointer, Run, SHIFT, TOUCH, UP, action_of, only_shows,
};
use crate::value::Value;

pub const WHOLE: u32 = u32::MAX;
const SLIDER_STEPS: f64 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub item: u32,
    pub id: u64,
    pub part: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Nothing,
    Item(u64, u32),
    First,
    Last,
    Pressed,
}

pub(super) enum Wanted {
    Item(Rc<str>, Vec<Value>),
    Kept { name: Rc<str>, part: u32, had_keyboard: bool, by_press: bool },
    Back,
}

#[derive(Clone, Copy, Default)]
struct Clicked {
    top: Option<Spot>,
    acts: Option<Spot>,
}

#[derive(Clone, Copy, Default)]
pub(super) enum Finger {
    #[default]
    Done,
    Pressed(u32),
    Changed(u32),
}

#[derive(Default)]
pub(super) struct Focus {
    at: Option<Spot>,
    clicked: Clicked,
    pub(super) finger: Finger,
    by_press: bool,
    in_app: bool,
    heard: Option<Heard>,
    pub(super) wanted: Option<Wanted>,
    moved: bool,
    radio_group: Option<(u32, u64)>,
}

impl Focus {
    pub(super) fn owes_update(&self) -> bool {
        self.moved || self.wanted.is_some()
    }

    fn is_idle(&self) -> bool {
        self.at.is_none() && self.clicked.top.is_none() && !self.owes_update()
    }
}

pub(super) type Place = (u32, u32);

pub(super) fn slider_step(c: &Control) -> f64 {
    if c.step > 0.0 { c.step } else { (c.max - c.min).abs() / SLIDER_STEPS }
}

fn order(part: u32) -> u32 {
    part.wrapping_add(1)
}

pub(super) fn links(text: &Text) -> impl Iterator<Item = u32> + '_ {
    text.runs.iter().enumerate().filter(|(_, r)| r.flags & RUN_STARTS_LINK != 0).map(|(i, _)| i as u32)
}

pub(super) fn off_page(drawing: &Drawing, layout: &Layout, e: u32) -> bool {
    let entries = drawing.entries();
    let parent = entries[e as usize].parent;
    if parent == NO_ITEM {
        return false;
    }
    let pager = &entries[parent as usize];
    matches!(&drawing.look(pager).content, Content::Scroll(s) if s.flags & SCROLL_PAGES != 0)
        && layout.selected_child(pager.item) != Some(entries[e as usize].item)
}

fn views_around(items: &Items, item: u32) -> impl Iterator<Item = u32> + '_ {
    let up = |at: u32| Some(at).filter(|&at| at != NO_ITEM);
    std::iter::successors(up(item), move |&at| up(items.parent(at))).filter(|&at| !items.is_row(at))
}

fn takes_click(document: &Document, items: &Items, drawing: &Drawing, item: u32) -> bool {
    drawing.look_of(item).is_some_and(|l| matches!(l.content, Content::Control(_)))
        && !only_shows(document, items, item)
}

pub(super) fn tap_around(document: &Document, items: &Items, drawing: &Drawing, item: u32) -> Option<(u32, u32)> {
    if takes_click(document, items, drawing, item) {
        return None;
    }
    let action = |at, key| action_of(document, items, at, key);
    let (tap, at) = views_around(items, item)
        .filter(|&at| drawing.look_of(at).is_some_and(|l| l.flags & IS_DISABLED == 0))
        .map(|at| (action(at, PropKey::OnTap), at))
        .find(|&(tap, at)| tap.is_some() || action(at, PropKey::OnLongPress).is_some())?;
    Some((tap?, at))
}

impl View {
    pub fn focused(&self) -> Option<Spot> {
        self.focus.at
    }

    pub(super) fn prop_action(&self, item: u32, key: PropKey) -> Option<u32> {
        action_of(&self.document, &self.items, item, key)
    }

    fn handles(&self, item: u32, key: PropKey) -> Option<u32> {
        let look = self.drawing.as_ref()?.0.look_of(item)?;
        if look.flags & IS_DISABLED != 0 { None } else { self.prop_action(item, key) }
    }

    pub(super) fn is_own_stop(&self, entry: &Entry) -> bool {
        self.is_stop(entry, WHOLE)
    }

    fn stop_at(&self, spot: Spot) -> bool {
        let entries = self.drawing.as_ref().map_or(&[][..], |d| d.0.entries());
        self.position(spot).is_some_and(|e| self.is_own_stop(&entries[e as usize]))
    }

    fn is_stop(&self, entry: &Entry, part: u32) -> bool {
        let Some(d) = &self.drawing else { return false };
        d.0.look(entry).flags & TAKES_FOCUS != 0 && self.has_part(entry, part)
    }

    fn has_part(&self, entry: &Entry, part: u32) -> bool {
        let Some(d) = &self.drawing else { return false };
        let look = d.0.look(entry);
        if part != WHOLE {
            return matches!(&look.content, Content::Text(t) if links(t).any(|l| l == part));
        }
        look.kind != Kind::Text
            || d.0.is_row_stop(entry.item)
            || self.prop_action(entry.item, PropKey::OnTap).is_some()
            || self.prop_action(entry.item, PropKey::OnLongPress).is_some()
    }

    pub(super) fn walk(&self, range: (u32, u32), found: impl FnMut(Place, Spot) -> bool) {
        self.walk_rows(range, true, None, found);
    }

    pub(super) fn walk_rows(
        &self,
        range: (u32, u32),
        only_current: bool,
        left: Option<u32>,
        mut found: impl FnMut(Place, Spot) -> bool,
    ) {
        let Some(d) = &self.drawing else { return };
        let (drawing, _, layout) = &**d;
        let entries = drawing.entries();
        let end = range.1.min(entries.len() as u32);
        let mut e = range.0;
        let mut lists: Vec<(u32, u32)> = Vec::new();
        let mut passed: Option<Vec<u32>> = None;
        let mut is_passed = |e| {
            let known = || self.passed(range, left);
            self.is_radio(e) && passed.get_or_insert_with(known).binary_search(&e).is_ok()
        };
        loop {
            while let Some((_, after)) = lists.pop_if(|l| e >= l.0) {
                e = after;
            }
            if e >= end {
                return;
            }
            let entry = &entries[e as usize];
            if drawing.leaving(entry) || off_page(drawing, layout, e) {
                e = entry.end;
                continue;
            }
            let look = drawing.look(entry);
            if look.flags & TAKES_FOCUS != 0 {
                let spot = |part| Spot { item: entry.item, id: entry.id, part };
                if self.is_own_stop(entry) && !is_passed(e) && !found((e, order(WHOLE)), spot(WHOLE)) {
                    return;
                }
                if let Content::Text(text) = &look.content {
                    for part in links(text) {
                        if !found((e, order(part)), spot(part)) {
                            return;
                        }
                    }
                }
            }
            e = if !only_current || !self.is_list(entry) {
                e + 1
            } else if let Some(kid) = self.current_row(e) {
                lists.push((entries[kid as usize].end, entry.end));
                kid
            } else {
                entry.end
            };
        }
    }

    pub fn stops(&self) -> Vec<Spot> {
        let mut out = Vec::new();
        self.walk((0, u32::MAX), |_, spot| {
            out.push(spot);
            true
        });
        out
    }

    fn next_stop(&self, from: Option<Place>, forward: bool) -> Option<Spot> {
        self.next_stop_beyond(None, from, forward)
    }

    fn next_stop_beyond(&self, group: Option<u32>, from: Option<Place>, forward: bool) -> Option<Spot> {
        let mut out = None;
        self.walk_rows((0, u32::MAX), true, group, |place, spot| {
            if forward {
                if from.is_none_or(|f| place > f) && self.is_in_tab_order(spot) {
                    out = Some(spot);
                }
                out.is_none()
            } else {
                let before = from.is_none_or(|f| place < f);
                if before && self.is_in_tab_order(spot) {
                    out = Some(spot);
                }
                before
            }
        });
        out
    }

    pub(super) fn is_in_tab_order(&self, spot: Spot) -> bool {
        self.drawing.as_ref().is_none_or(|d| !d.0.tab_passes(spot.item))
    }

    fn stop_in(&self, e: u32, part: u32) -> Option<Spot> {
        let entry = *self.drawing.as_ref()?.0.entries().get(e as usize)?;
        if !self.is_reachable(e) {
            return None;
        }
        if part != WHOLE {
            return self.is_stop(&entry, part).then_some(Spot { item: entry.item, id: entry.id, part });
        }
        let mut out = None;
        self.walk((e, entry.end), |(at, _), spot| {
            let is_in_tab_order = self.is_in_tab_order(spot);
            if out.is_none() || is_in_tab_order {
                out = Some(spot);
            }
            !is_in_tab_order && at != e
        });
        out
    }

    pub(super) fn is_reachable(&self, e: u32) -> bool {
        let Some(d) = &self.drawing else { return false };
        let entries = d.0.entries();
        let mut at = e;
        while at != NO_ITEM {
            if d.0.leaving(&entries[at as usize]) || off_page(&d.0, &d.2, at) {
                return false;
            }
            at = entries[at as usize].parent;
        }
        true
    }

    pub(super) fn position(&self, spot: Spot) -> Option<u32> {
        let drawing = &self.drawing.as_ref()?.0;
        let e = drawing.position(spot.item, spot.id)?;
        let entry = drawing.entries().get(e as usize)?;
        (entry.id == spot.id && !drawing.leaving(entry)).then_some(e)
    }

    fn can_hold(&self, spot: Spot) -> bool {
        let Some(e) = self.position(spot) else { return false };
        let Some(d) = &self.drawing else { return false };
        let entry = d.0.entries()[e as usize];
        d.0.holds_focus(spot.item) && self.has_part(&entry, spot.part) && self.is_reachable(e)
    }

    fn place_after_update(&self, spot: Spot) -> Option<Place> {
        if let Some(e) = self.position(spot) {
            return Some((e, order(spot.part)));
        }
        let before = self.drawing.as_ref()?.0.before();
        let was = before.iter().position(|e| e.id == spot.id)?;
        before[..was].iter().rev().find_map(|e| {
            let e = self.position(Spot { item: e.item, id: e.id, part: WHOLE })?;
            Some((e, u32::MAX))
        })
    }

    pub(super) fn is_the_app_s(&self, spot: Spot) -> bool {
        let Some(look) = self.drawing.as_ref().and_then(|d| d.0.look_of(spot.item)) else { return false };
        match look.kind {
            Kind::Field => true,
            Kind::Content => [PropKey::TakesFocus, PropKey::Focusable]
                .into_iter()
                .any(|key| self.items.is_truthy(&self.document, spot.item, key)),
            _ => false,
        }
    }

    pub(super) fn set_focus(&mut self, to: Option<Spot>) {
        self.focus.by_press = false;
        let clicked = mem::take(&mut self.focus.clicked);
        if self.focus.at == to {
            if clicked.top.is_some() {
                self.remember_rows(to);
            }
            return;
        }
        self.lists.passed = None;
        let old = mem::replace(&mut self.focus.at, to);
        if self.focus.in_app
            && let Some(old) = old
        {
            self.events.retain(|e| !matches!(e, Event::Focus { id, .. } if *id == old.id));
        }
        self.focus.moved = true;
        self.remember_rows(to);
        self.focus.in_app = to.is_some_and(|t| self.is_the_app_s(t));
        self.focus.radio_group = to.and_then(|s| self.radio_group(s));
        if old.map(|s| s.id) == to.map(|s| s.id) {
            return;
        }
        let args = |on: bool| [Value::Bool(on), Value::Bool(on), Value::Bool(true)];
        if let Some(held) = self.focus.heard.take() {
            self.perform_last(held, &args(false));
        }
        if let Some(to) = to
            && let Some(action) = self.prop_action(to.item, PropKey::OnFocus)
        {
            let scope = self.items.scope(to.item).to_vec();
            self.perform(action, to.item, &scope, &args(true));
            self.focus.heard = Some(Heard::of(&self.items, action, to.item));
        }
    }

    fn send_keyboard(&mut self, id: u64, args: Vec<Value>) {
        self.events.push_back(Event::Focus { id, args });
    }

    pub fn focused_in_app(&self) -> Option<u64> {
        self.focus.at.filter(|_| self.focus.in_app).map(|s| s.id)
    }

    pub fn focus(&mut self, to: To) -> u64 {
        self.lists.stop_waiting();
        let spot = match to {
            To::Nothing => {
                self.set_focus(None);
                return 0;
            }
            To::First => self.next_stop(None, true),
            To::Last => self.next_stop(None, false),
            To::Pressed => return self.focus_clicked(),
            To::Item(id, part) => {
                let e = self.drawing.as_ref().and_then(|d| d.0.entries().iter().position(|e| e.id == id));
                e.and_then(|e| self.stop_in(e as u32, part))
            }
        };
        let Some(spot) = spot else { return 0 };
        self.set_focus(Some(spot));
        self.show(spot, true);
        if self.focus.in_app && to != To::Item(spot.id, spot.part) {
            self.send_keyboard(spot.id, Vec::new());
        }
        spot.id
    }

    pub(super) fn finger_focuses(&mut self, p: &Pointer, is_held: bool) -> bool {
        let takes = match (self.focus.finger, p.action) {
            (Finger::Pressed(id) | Finger::Changed(id), _) if id != p.id => return false,
            (Finger::Pressed(_), MOVE) => self.pointing.is_dragging(),
            (Finger::Pressed(_), UP) => !is_held && self.is_over_clicked(),
            (Finger::Changed(_), MOVE | UP) => true,
            _ => false,
        };
        if takes || matches!(p.action, UP | CANCEL) {
            self.focus.finger = Finger::Done;
        }
        takes && self.focus.clicked.acts.is_some()
    }

    pub(super) fn finger_changes(&mut self, id: u64) {
        if let Finger::Pressed(finger) = self.focus.finger
            && self.focus.clicked.acts.is_some_and(|c| c.id == id)
        {
            self.focus.finger = Finger::Changed(finger);
        }
    }

    fn is_over_clicked(&self) -> bool {
        let clicked = self.focus.clicked.acts.and_then(|c| self.position(c));
        let (Some(e), Some(over), Some(d)) = (clicked, self.pointing.acting(), &self.drawing) else { return false };
        let within = e..d.0.entries()[e as usize].end;
        over.iter().any(|o| within.contains(o))
    }

    fn focus_clicked(&mut self) -> u64 {
        let clicked = self.focus.clicked;
        let Some(acts) = clicked.acts else { return 0 };
        let stop = self.position(acts).and_then(|e| {
            let entry = self.drawing.as_ref()?.0.entries().get(e as usize)?;
            (self.is_stop(entry, acts.part) && self.is_reachable(e)).then_some(acts)
        });
        if let Some(stop) = stop {
            self.set_focus(Some(stop));
            if self.focus.in_app {
                self.send_keyboard(stop.id, Vec::new());
            }
        } else if self.focus.in_app {
            self.set_focus(None);
            self.focus.clicked = clicked;
        }
        self.focus.by_press = true;
        stop.map_or(0, |s| s.id)
    }

    pub(super) fn click(&mut self, p: &Pointer, flags: &mut u32) {
        self.focus.finger = Finger::Done;
        if p.kind == TOUCH && *flags & FOCUSES != 0 {
            *flags &= !FOCUSES;
            if !p.taken {
                self.focus.finger = Finger::Pressed(p.id);
            }
        }
        let Some([acts, top]) = self.pointing.acting() else { return };
        let link = self.pointing.pressed_link().map(|(t, part)| Spot { item: t.item, id: t.id, part });
        self.focus.clicked = Clicked {
            top: link.or_else(|| self.own_stop_around(top)),
            acts: link.filter(|_| p.button == LEFT).or_else(|| self.own_stop_around(acts)),
        };
    }

    fn own_stop_around(&self, over: u32) -> Option<Spot> {
        let entries = self.drawing.as_ref()?.0.entries();
        let mut at = over;
        while at != NO_ITEM && !self.is_own_stop(&entries[at as usize]) {
            at = entries[at as usize].parent;
        }
        let e = &entries[if at == NO_ITEM { over } else { at } as usize];
        Some(Spot { item: e.item, id: e.id, part: WHOLE })
    }

    pub(super) fn tab(&mut self, key: &Key) -> Taken {
        if key.modifiers & (CONTROL | COMMAND | ALT) != 0 {
            return Taken::Unused;
        }
        let is_elsewhere = key.field != 0 && self.focus.at.is_none_or(|s| s.id != key.field);
        if is_elsewhere {
            self.lists.stop_waiting();
        } else if self.lists.is_waiting() {
            return Taken::by(self.lists.wait(key));
        }
        let forward = key.modifiers & SHIFT == 0;
        if key.field != 0 {
            self.focus.clicked = Clicked::default();
        } else if let Some(clicked) = self.focus.clicked.top {
            self.remember_click(clicked);
        }
        match self.tab_stop(key.field, forward) {
            Step::To(spot) => {
                self.tab_to(spot, key, key.field != 0);
                Taken::Used
            }
            Step::Unbuilt(rows, row) => {
                self.search(rows, row, forward, !key.repeats);
                Taken::by(self.lists.wait(key))
            }
            Step::Stay => {
                self.set_focus(None);
                if forward { Taken::LeavesForward } else { Taken::LeavesBack }
            }
        }
    }

    fn tab_to(&mut self, spot: Spot, key: &Key, had_keyboard: bool) {
        self.set_focus(Some(spot));
        self.show(spot, !key.repeats);
        if had_keyboard || self.focus.in_app {
            self.send_keyboard(spot.id, Vec::new());
        }
    }

    pub(super) fn play(&mut self, key: &Waiting) -> bool {
        let Waiting { name, modifiers, repeats } = *key;
        let key = Key { name, modifiers, field: 0, down: true, repeats, sends: false };
        if name != "tab" {
            self.focus_takes(&key);
            return true;
        }
        let forward = modifiers & SHIFT == 0;
        let asked = self.lists.searched;
        if self.lists.tries < TRIES {
            self.go_on_around_a_dropped_list();
        }
        let mut step = self.tab_stop(0, forward);
        if let Step::Unbuilt(rows, row) = step
            && self.lists.tries < TRIES
            && asked == Some((rows, mark(row, forward)))
        {
            self.lists.searched = None;
            step = self.tab_stop(0, forward);
        }
        if let Step::Unbuilt(rows, row) = step {
            if self.lists.tries < TRIES {
                self.search(rows, row, forward, !repeats);
                return false;
            }
            self.lists.passed = self.tabbed_from().map(|from| (from, forward));
            step = self.tab_stop(0, forward);
        }
        self.lists.searched = None;
        let from = self.tabbed_from().filter(|_| asked.is_some());
        if let Some(from) = from {
            self.show(from, !repeats);
        }
        match step {
            Step::To(spot) => self.tab_to(spot, &key, self.focus.in_app),
            _ => self.lists.passed = self.tabbed_from().map(|from| (from, forward)),
        }
        true
    }

    fn tabbed_from(&self) -> Option<Spot> {
        self.focus.clicked.top.or(self.focus.at)
    }

    fn search(&mut self, rows: u32, row: u64, forward: bool, animated: bool) {
        self.lists.searched = Some((rows, mark(row, forward)));
        self.lists.within = self.within(rows, forward);
        self.ask_for(rows, row, animated);
    }

    fn tab_stop(&self, field: u64, forward: bool) -> Step {
        let spot = if field == 0 {
            self.tabbed_from()
        } else {
            let entries = self.drawing.as_ref().map_or(&[][..], |d| d.0.entries());
            entries.iter().find(|e| e.id == field).map(|e| Spot { item: e.item, id: e.id, part: WHOLE })
        };
        let from = spot.and_then(|s| Some((self.position(s)?, order(s.part))));
        let is_in = |s: &Spot| self.focus.at == Some(*s) || self.stop_at(*s);
        let group = spot.filter(is_in).and_then(|s| self.group_around(s));
        let next = self.next_stop_beyond(group, from, forward);
        spot.and_then(|s| self.next_row(s, next, forward)).or(next.map(Step::To)).unwrap_or(Step::Stay)
    }

    pub(super) fn focus_takes(&mut self, key: &Key) -> bool {
        let Some(at) = self.focus.at.filter(|_| !self.focus.in_app) else { return false };
        let is_press = matches!(key.name, "space" | "return" | "menu");
        let waits = self.lists.is_waiting() || self.items.order_unshown();
        if waits && (is_press || key.moves().is_some()) {
            return self.lists.wait(key);
        }
        if self.moves_row(at, key) {
            if self.owes_update() {
                return self.lists.wait(key);
            }
            self.move_focused_row(key.name, key.repeats);
            return true;
        }
        if self.opens_titles(at, key) {
            if !key.repeats {
                self.open_titles(at);
            }
            return true;
        }
        if let Some(name) = key.moves() {
            if self.adjusts(at, name) {
                if self.owes_update() {
                    return self.lists.wait(key);
                }
                self.adjust(at, name);
                return true;
            }
            if self.move_in_group(name, key.repeats) {
                return true;
            }
            return match self.move_in_list(name, key.repeats) {
                Some(false) => self.lists.wait(key),
                moved => moved.is_some(),
            };
        }
        match key.name {
            "space" | "return" if self.can_press(at) => {
                if !key.repeats {
                    self.press(at);
                }
                true
            }
            "menu" => self.open_menu(at, key.repeats),
            _ => false,
        }
    }

    pub(super) fn adjusts(&self, spot: Spot, name: &str) -> bool {
        let Some(look) = self.drawing.as_ref().and_then(|d| d.0.look_of(spot.item)) else { return false };
        let Content::Control(c) = &look.content else { return false };
        match c.kind {
            ControlKind::Slider => matches!(name, "left" | "right" | "up" | "down" | "home" | "end"),
            ControlKind::Segments => matches!(name, "left" | "right" | "home" | "end"),
            ControlKind::ComboBox => matches!(name, "up" | "down" | "home" | "end"),
            _ => false,
        }
    }

    fn opens_titles(&self, spot: Spot, key: &Key) -> bool {
        let Some(look) = self.drawing.as_ref().and_then(|d| d.0.look_of(spot.item)) else { return false };
        let opens = match key.name {
            "return" | "space" | "f4" => key.is_plain(),
            "up" | "down" => key.modifiers & (SHIFT | CONTROL | COMMAND | ALT) == ALT,
            _ => false,
        };
        opens && matches!(&look.content, Content::Control(c) if c.kind == ControlKind::ComboBox)
    }

    pub(super) fn open_titles(&mut self, spot: Spot) {
        let Some(look) = self.drawing.as_ref().and_then(|d| d.0.look_of(spot.item)) else { return };
        if look.flags & IS_DISABLED == 0 {
            self.events.push_back(Event::Choose { id: spot.id });
        }
    }

    pub(super) fn facing<'a>(&self, item: u32, name: &'a str) -> &'a str {
        let turned = self.drawing.as_ref().is_some_and(|d| d.2.right_to_left(item));
        match name {
            "left" if turned => "right",
            "right" if turned => "left",
            _ => name,
        }
    }

    pub(super) fn adjust(&mut self, spot: Spot, name: &str) {
        let name = self.facing(spot.item, name);
        let Some(look) = self.drawing.as_ref().and_then(|d| d.0.look_of(spot.item)) else { return };
        let Content::Control(c) = &look.content else { return };
        let value = match (c.kind, name) {
            (ControlKind::Slider, _) => {
                let step = slider_step(c);
                let to = match name {
                    "right" | "up" => c.value + step,
                    "home" => c.min,
                    "end" => c.max,
                    _ => c.value - step,
                };
                Value::Double(to.clamp(c.min.min(c.max), c.max.max(c.min)))
            }
            _ => {
                let last = (c.titles.len() as i64 - 1).max(0);
                let at = c.value as i64;
                Value::Int(match name {
                    "left" | "up" => (at - 1).clamp(0, last),
                    "right" | "down" => (at + 1).clamp(0, last),
                    "home" => 0,
                    _ => last,
                })
            }
        };
        let same = match &value {
            Value::Int(n) => *n as f64 == c.value,
            v => v.as_finite_double() == Some(c.value),
        };
        if look.flags & IS_DISABLED == 0 && !same {
            _ = self.changed(spot.id, value, true);
        }
    }

    pub(super) fn clear_focus(&mut self) -> bool {
        self.lists.stop_waiting();
        if self.focus.by_press {
            return false;
        }
        let had = self.focus.at.is_some();
        self.set_focus(None);
        had
    }

    fn leaves_press_to_tap_around(&self, item: u32) -> bool {
        let Some(d) = &self.drawing else { return false };
        d.0.is_row_stop(item) && !takes_click(&self.document, &self.items, &d.0, item)
    }

    fn can_press(&self, spot: Spot) -> bool {
        let Some(d) = &self.drawing else { return false };
        let Some(look) = d.0.look_of(spot.item) else { return false };
        match &look.content {
            _ if self.leaves_press_to_tap_around(spot.item) => {
                tap_around(&self.document, &self.items, &d.0, spot.item).is_some()
            }
            Content::Control(c) => {
                c.kind.flips()
                    || self.prop_action(spot.item, PropKey::OnTap).is_some()
                    || self.prop_action(spot.item, PropKey::OnLongPress).is_some()
            }
            _ => true,
        }
    }

    pub(super) fn press(&mut self, spot: Spot) {
        let Some(drawing) = self.drawing.as_ref().map(|d| &d.0) else { return };
        if self.leaves_press_to_tap_around(spot.item) {
            if let Some((action, item)) = tap_around(&self.document, &self.items, drawing, spot.item) {
                self.run_at_middle(action, item, PropKey::TapPoint, spot);
            }
            return;
        }
        let Some(look) = drawing.look_of(spot.item) else { return };
        if look.flags & IS_DISABLED != 0 {
            return;
        }
        match &look.content {
            Content::Text(text) if spot.part != WHOLE => {
                if let Some(run) = text.runs.get(spot.part as usize) {
                    let url = run.link.clone();
                    self.open_link(spot, url);
                }
            }
            Content::Control(c) if c.kind.flips() => {
                let on = c.value == 0.0;
                _ = self.changed(spot.id, Value::Bool(on), false);
            }
            Content::Control(c) if c.kind == ControlKind::ComboBox => self.open_titles(spot),
            _ => {
                if let Some(action) = self.handles(spot.item, PropKey::OnTap) {
                    self.run_at_middle(action, spot.item, PropKey::TapPoint, spot);
                } else if let Some(action) = self.handles(spot.item, PropKey::OnLongPress) {
                    self.run_one(Run { action, item: spot.item, args: Vec::new(), held: None });
                }
            }
        }
    }

    pub(super) fn run_one(&mut self, run: Run) {
        let mut runs = mem::take(&mut self.runs);
        runs.push(run);
        self.perform_runs(&mut runs);
        self.runs = runs;
    }

    fn run_at_middle(&mut self, action: u32, item: u32, point: PropKey, spot: Spot) {
        let mut args = Vec::new();
        if self.items.value_of(&self.document, item, point).is_some_and(|v| v.is_truthy()) {
            let now = self.clock.now;
            let middle = |c: [(f64, f64); 4]| ((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0);
            let (x, y) = self.corners(spot.id, now).map_or((0.0, 0.0), middle);
            let (own_x, own_y) = if item == spot.item {
                let f = self.drawing.as_ref().map(|d| d.2.frame(item)).unwrap_or_default();
                (f.width / 2.0, f.height / 2.0)
            } else {
                let id = self.items.id(item);
                let own = self.corners(id, now).map_or((0.0, 0.0), |c| (x - c[0].0, y - c[0].1));
                match self.drawing.as_ref().map(|d| &d.2).filter(|l| l.right_to_left(item)) {
                    Some(layout) => {
                        let mirrored = self.drawing.as_ref().is_some_and(|d| d.0.mirrored(item));
                        let across = if mirrored { -own.0 } else { own.0 };
                        (layout.frame(item).width - across, own.1)
                    }
                    None => own,
                }
            };
            args.extend([own_x, own_y, x, y].map(Value::Double));
            args.push(Value::list(Vec::new()));
        }
        self.run_one(Run { action, item, args, held: None });
    }

    fn open_link(&mut self, spot: Spot, url: Rc<str>) {
        match self.around(spot.item, |view, item| Some((view.handles(item, PropKey::OnLink)?, item))) {
            Some((action, item)) => {
                self.run_one(Run { action, item, args: vec![Value::String(url)], held: None });
            }
            None => self.follow_link(url),
        }
    }

    fn around<T>(&self, item: u32, test: impl Fn(&View, u32) -> Option<T>) -> Option<T> {
        views_around(&self.items, item).find_map(|at| test(self, at))
    }

    pub(super) fn open_menu(&mut self, spot: Spot, repeats: bool) -> bool {
        let found = self.around(spot.item, |view, item| {
            let menu = view.handles(item, PropKey::OnMenu);
            let named = view.prop_action(item, PropKey::OnAccessibilityAction).is_some();
            (menu.is_some() || named).then_some((item, menu))
        });
        let Some((item, Some(action))) = found else { return false };
        if !repeats {
            self.run_at_middle(action, item, PropKey::MenuPoint, spot);
        }
        true
    }

    pub(super) fn scroll_for_keys(&self, down: Option<bool>) -> Option<u64> {
        let (drawing, _, layout) = &**self.drawing.as_ref()?;
        let entries = drawing.entries();
        let scrolls = |e: &Entry| {
            matches!(&drawing.look(e).content, Content::Scroll(s) if s.flags & SCROLL_ACROSS == 0)
                && !drawing.leaving(e)
                && layout.overflows(e.item)
        };
        let moves = |e: &Entry| down.is_none_or(|down| layout.has_more(e.item, down));
        let mut is_inside = false;
        let mut at = self.focus.at.and_then(|s| self.position(s)).unwrap_or(NO_ITEM);
        while at != NO_ITEM {
            let e = &entries[at as usize];
            if scrolls(e) {
                if moves(e) {
                    return Some(e.id);
                }
                is_inside = true;
            }
            at = e.parent;
        }
        let first = entries.iter().find(|e| scrolls(e)).filter(|e| !is_inside && moves(e));
        first.map(|e| e.id)
    }

    fn named(&self, name: &str) -> Option<u32> {
        let drawing = &self.drawing.as_ref()?.0;
        let is_it = |e: &Entry| !name.is_empty() && *drawing.look(e).name == *name && !drawing.leaving(e);
        drawing.entries().iter().position(is_it).map(|e| e as u32)
    }

    pub(super) fn keep_focus(&self) -> Option<Wanted> {
        let at = self.focus.at?;
        let look = self.drawing.as_ref()?.0.look_of(at.item)?;
        Some(Wanted::Kept {
            name: look.name.clone(),
            part: at.part,
            had_keyboard: self.focus.in_app,
            by_press: self.focus.by_press,
        })
    }

    fn spot_after_update(&self, spot: Spot) -> Option<Spot> {
        if self.position(spot).is_some() {
            return Some(spot);
        }
        let place = self.place_after_update(spot)?;
        let e = self.drawing.as_ref()?.0.entries().get(place.0 as usize)?;
        Some(Spot { item: e.item, id: e.id, part: WHOLE })
    }

    pub(super) fn settle_focus(&mut self, at_once: bool) {
        if self.focus.is_idle() && self.lists.is_empty() {
            return;
        }
        let Clicked { top, acts } = self.focus.clicked;
        let after = |spot: Option<Spot>| spot.and_then(|s| self.spot_after_update(s));
        let new_top = after(top);
        self.focus.clicked = Clicked { top: new_top, acts: if acts == top { new_top } else { after(acts) } };
        if let Some(at) = self.focus.at
            && !self.can_hold(at)
        {
            self.lists.stop_waiting();
            let from = self.place_after_update(at);
            let next = from
                .and_then(|place| self.radio_beside(self.focus.radio_group?, place))
                .or_else(|| from.and_then(|place| self.neighbour(place)))
                .or_else(|| self.next_stop(from, true))
                .or_else(|| self.next_stop(from, false));
            let clicked = self.focus.clicked;
            let (had_keyboard, by_press) = (self.focus.in_app, self.focus.by_press);
            self.set_focus(next);
            self.focus.by_press = by_press;
            self.focus.clicked = clicked;
            if had_keyboard || self.focus.in_app {
                self.send_keyboard(next.map_or(0, |s| s.id), Vec::new());
            }
        } else if self.logic.has_radios && self.drawing.as_ref().is_some_and(|d| d.0.restructured()) {
            self.focus.radio_group = self.focus.at.and_then(|s| self.radio_group(s));
        }
        match self.focus.wanted.take() {
            Some(Wanted::Kept { name, part, had_keyboard, by_press }) => {
                let named = self.named(&name);
                let spot = named.and_then(|e| self.stop_in(e, part).or_else(|| self.stop_in(e, WHOLE)));
                self.set_focus(spot);
                self.focus.by_press = by_press;
                if had_keyboard || self.focus.in_app {
                    self.send_keyboard(spot.map_or(0, |s| s.id), Vec::new());
                }
            }
            Some(Wanted::Item(name, args)) => {
                if let Some(spot) = self.named(&name).and_then(|e| self.stop_in(e, WHOLE)) {
                    self.lists.stop_waiting();
                    self.set_focus(Some(spot));
                    self.show(spot, !at_once);
                    self.send_keyboard(spot.id, args);
                }
            }
            Some(Wanted::Back) => {
                self.lists.stop_waiting();
                self.set_focus(None);
                self.send_keyboard(0, Vec::new());
            }
            None => {}
        }
        self.forget_lists();
        self.play_waiting();
        if mem::take(&mut self.focus.moved)
            && let Some(d) = &mut self.drawing
        {
            d.0.focus(self.focus.at.map(|s| (s.item, s.id)));
        }
    }
}

pub(super) fn mark(row: u64, forward: bool) -> u64 {
    if forward { row } else { row + 1 }
}
