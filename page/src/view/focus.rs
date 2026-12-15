use std::mem;
use std::rc::Rc;

use super::{Event, View};
use crate::document::{PropKey, PropValue};
use crate::drawing::{
    Content, ControlKind, Drawing, Entry, IS_DISABLED, Kind, RUN_LINK, SCROLL_ACROSS, SCROLL_PAGES, TAKES_FOCUS, Text,
};
use crate::items::NO_ITEM;
use crate::keys::{Key, Taken};
use crate::layout::Layout;
use crate::pointer::{ALT, COMMAND, CONTROL, Run, SHIFT};
use crate::value::Value;

pub const WHOLE: u32 = u32::MAX;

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
}

pub(super) enum Wanted {
    Item(Rc<str>, Vec<Value>),
    Back,
}

#[derive(Default)]
pub(super) struct Focus {
    at: Option<Spot>,
    clicked: Option<Spot>,
    in_app: bool,
    heard: Option<(u32, u32, Vec<Value>)>,
    pub(super) wanted: Option<Wanted>,
    moved: bool,
}

impl Focus {
    pub(super) fn owes_update(&self) -> bool {
        self.moved || self.wanted.is_some()
    }

    fn is_idle(&self) -> bool {
        self.at.is_none() && self.clicked.is_none() && !self.owes_update()
    }
}

type Place = (u32, u32);

fn order(part: u32) -> u32 {
    part.wrapping_add(1)
}

fn links(text: &Text) -> impl Iterator<Item = u32> + '_ {
    let runs = &text.runs;
    (0..runs.len())
        .filter(|&i| {
            let is_link = runs[i].flags & RUN_LINK != 0;
            is_link && (i == 0 || runs[i - 1].flags & RUN_LINK == 0 || runs[i - 1].link != runs[i].link)
        })
        .map(|i| i as u32)
}

fn off_page(drawing: &Drawing, layout: &Layout, e: u32) -> bool {
    let entries = drawing.entries();
    let parent = entries[e as usize].parent;
    if parent == NO_ITEM {
        return false;
    }
    let pager = &entries[parent as usize];
    matches!(&drawing.look(pager).content, Content::Scroll(s) if s.flags & SCROLL_PAGES != 0)
        && layout.selected_child(pager.item) != Some(entries[e as usize].item)
}

impl View {
    pub fn focused(&self) -> Option<Spot> {
        self.focus.at
    }

    fn prop_action(&self, item: u32, key: PropKey) -> Option<u32> {
        match self.document.nodes[self.items.node(item) as usize].prop(key) {
            Some(PropValue::Action(a)) => Some(*a as u32),
            _ => None,
        }
    }

    fn handles(&self, item: u32, key: PropKey) -> Option<u32> {
        let look = self.drawing.as_ref()?.0.look_of(item)?;
        if look.flags & IS_DISABLED != 0 { None } else { self.prop_action(item, key) }
    }

    fn is_own_stop(&self, entry: &Entry) -> bool {
        let Some(d) = &self.drawing else { return false };
        let look = d.0.look(entry);
        look.flags & TAKES_FOCUS != 0
            && (look.kind != Kind::Text
                || self.prop_action(entry.item, PropKey::OnTap).is_some()
                || self.prop_action(entry.item, PropKey::OnLongPress).is_some())
    }

    fn is_stop(&self, entry: &Entry, part: u32) -> bool {
        if part == WHOLE {
            return self.is_own_stop(entry);
        }
        let Some(d) = &self.drawing else { return false };
        let look = d.0.look(entry);
        look.flags & TAKES_FOCUS != 0 && matches!(&look.content, Content::Text(t) if links(t).any(|l| l == part))
    }

    fn walk(&self, range: (u32, u32), mut found: impl FnMut(Place, Spot) -> bool) {
        let Some(d) = &self.drawing else { return };
        let (drawing, _, layout) = &**d;
        let entries = drawing.entries();
        let mut e = range.0;
        while e < range.1.min(entries.len() as u32) {
            let entry = &entries[e as usize];
            if drawing.leaving(entry) || off_page(drawing, layout, e) {
                e = entry.end;
                continue;
            }
            let look = drawing.look(entry);
            if look.flags & TAKES_FOCUS != 0 {
                let spot = |part| Spot { item: entry.item, id: entry.id, part };
                if self.is_own_stop(entry) && !found((e, order(WHOLE)), spot(WHOLE)) {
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
            e += 1;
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
        let mut out = None;
        self.walk((0, u32::MAX), |place, spot| {
            if forward {
                if from.is_none_or(|f| place > f) {
                    out = Some(spot);
                }
                out.is_none()
            } else {
                let before = from.is_none_or(|f| place < f);
                if before {
                    out = Some(spot);
                }
                before
            }
        });
        out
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
        self.walk((e, entry.end), |_, spot| {
            out = Some(spot);
            false
        });
        out
    }

    fn is_reachable(&self, e: u32) -> bool {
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

    fn position(&self, spot: Spot) -> Option<u32> {
        let drawing = &self.drawing.as_ref()?.0;
        let e = drawing.position(spot.item, spot.id)?;
        let entry = drawing.entries().get(e as usize)?;
        (entry.id == spot.id && !drawing.leaving(entry)).then_some(e)
    }

    fn can_hold(&self, spot: Spot) -> bool {
        let Some(e) = self.position(spot) else { return false };
        let Some(d) = &self.drawing else { return false };
        let entry = d.0.entries()[e as usize];
        (d.0.look(&entry).flags & IS_DISABLED != 0 || self.is_stop(&entry, spot.part)) && self.is_reachable(e)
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

    fn is_the_app_s(&self, spot: Spot) -> bool {
        let Some(look) = self.drawing.as_ref().and_then(|d| d.0.look_of(spot.item)) else { return false };
        match look.kind {
            Kind::Field => true,
            Kind::Content => {
                self.items.value_of(&self.document, spot.item, PropKey::TakesFocus).is_some_and(|v| v.is_truthy())
            }
            _ => false,
        }
    }

    fn set_focus(&mut self, to: Option<Spot>) {
        self.focus.clicked = None;
        if self.focus.at == to {
            return;
        }
        let old = mem::replace(&mut self.focus.at, to);
        self.focus.moved = true;
        self.focus.in_app = to.is_some_and(|t| self.is_the_app_s(t));
        if old.map(|s| s.id) == to.map(|s| s.id) {
            return;
        }
        let args = |on: bool| [Value::Bool(on), Value::Bool(on), Value::Bool(true)];
        if let Some((action, item, scope)) = self.focus.heard.take() {
            self.perform(action, item, &scope, &args(false));
        }
        if let Some(to) = to
            && let Some(action) = self.prop_action(to.item, PropKey::OnFocus)
        {
            let scope = self.items.scope(to.item).to_vec();
            self.perform(action, to.item, &scope, &args(true));
            self.focus.heard = Some((action, to.item, scope));
        }
    }

    fn send_keyboard(&mut self, id: u64, args: Vec<Value>) {
        self.events.push_back(Event::Focus { id, args });
    }

    pub fn focus(&mut self, to: To) -> u64 {
        let spot = match to {
            To::Nothing => {
                self.set_focus(None);
                return 0;
            }
            To::First => self.next_stop(None, true),
            To::Last => self.next_stop(None, false),
            To::Item(id, part) => {
                let e = self.drawing.as_ref().and_then(|d| d.0.entries().iter().position(|e| e.id == id));
                e.and_then(|e| self.stop_in(e as u32, part))
            }
        };
        let Some(spot) = spot else { return 0 };
        self.set_focus(Some(spot));
        if self.focus.in_app && to != To::Item(spot.id, spot.part) {
            self.send_keyboard(spot.id, Vec::new());
        }
        spot.id
    }

    pub(super) fn click(&mut self) {
        let Some(hit) = self.pointing.under() else { return };
        let Some(d) = &self.drawing else { return };
        let entries = d.0.entries();
        let spot = |e: &Entry| Spot { item: e.item, id: e.id, part: WHOLE };
        let link = self.pointing.pressed_link().and_then(|(t, run)| {
            let Content::Text(text) = &d.0.look_of(t.item)?.content else { return None };
            let part = links(text).take_while(|&l| l <= run).last()?;
            Some(Spot { item: t.item, id: t.id, part })
        });
        let clicked = link.unwrap_or_else(|| {
            let mut at = hit.entry;
            while at != NO_ITEM {
                let e = &entries[at as usize];
                if self.is_own_stop(e) {
                    return spot(e);
                }
                at = e.parent;
            }
            spot(&entries[hit.entry as usize])
        });
        self.focus.clicked = Some(clicked);
    }

    pub(super) fn tab(&mut self, key: &Key) -> Taken {
        if key.modifiers & (CONTROL | COMMAND | ALT) != 0 {
            return Taken::Unused;
        }
        let forward = key.modifiers & SHIFT == 0;
        let from = if key.field == 0 {
            let spot = self.focus.clicked.or(self.focus.at);
            spot.and_then(|s| Some((self.position(s)?, order(s.part))))
        } else {
            let entries = self.drawing.as_ref().map_or(&[][..], |d| d.0.entries());
            entries.iter().position(|e| e.id == key.field).map(|e| (e as u32, order(WHOLE)))
        };
        let Some(spot) = self.next_stop(from, forward) else {
            self.set_focus(None);
            return if forward { Taken::LeavesForward } else { Taken::LeavesBack };
        };
        self.set_focus(Some(spot));
        if key.field != 0 || self.focus.in_app {
            self.send_keyboard(spot.id, Vec::new());
        }
        Taken::Used
    }

    pub(super) fn focus_takes(&mut self, key: &Key) -> bool {
        let Some(at) = self.focus.at.filter(|_| !self.focus.in_app) else { return false };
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

    pub(super) fn clear_focus(&mut self) -> bool {
        let had = self.focus.at.is_some();
        self.set_focus(None);
        had
    }

    fn can_press(&self, spot: Spot) -> bool {
        let Some(look) = self.drawing.as_ref().and_then(|d| d.0.look_of(spot.item)) else { return false };
        match &look.content {
            Content::Control(c) => {
                c.kind == ControlKind::Switch || self.prop_action(spot.item, PropKey::OnTap).is_some()
            }
            _ => true,
        }
    }

    fn press(&mut self, spot: Spot) {
        let Some(look) = self.drawing.as_ref().and_then(|d| d.0.look_of(spot.item)) else { return };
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
            Content::Control(c) if c.kind == ControlKind::Switch => {
                let on = c.value == 0.0;
                _ = self.changed(spot.id, Value::Bool(on), false);
            }
            _ => {
                if let Some(action) = self.handles(spot.item, PropKey::OnTap) {
                    self.run_at_middle(action, spot.item, PropKey::TapPoint, spot);
                } else if let Some(action) = self.handles(spot.item, PropKey::OnLongPress) {
                    self.run_one(Run { action, item: spot.item, args: Vec::new(), scope: None });
                }
            }
        }
    }

    fn run_one(&mut self, run: Run) {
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
                self.corners(id, now).map_or((0.0, 0.0), |c| (x - c[0].0, y - c[0].1))
            };
            args.extend([own_x, own_y, x, y].map(Value::Double));
        }
        self.run_one(Run { action, item, args, scope: None });
    }

    fn open_link(&mut self, spot: Spot, url: Rc<str>) {
        match self.around(spot.item, |view, item| Some((view.handles(item, PropKey::OnLink)?, item))) {
            Some((action, item)) => {
                self.run_one(Run { action, item, args: vec![Value::String(url)], scope: None });
            }
            None => self.follow_link(url),
        }
    }

    fn around<T>(&self, item: u32, test: impl Fn(&View, u32) -> Option<T>) -> Option<T> {
        let mut at = item;
        while at != NO_ITEM {
            if !self.items.is_row(at)
                && let Some(found) = test(self, at)
            {
                return Some(found);
            }
            at = self.items.parent(at);
        }
        None
    }

    fn open_menu(&mut self, spot: Spot, repeats: bool) -> bool {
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

    pub(super) fn scroll_for_keys(&self) -> Option<u64> {
        let (drawing, _, layout) = &**self.drawing.as_ref()?;
        let entries = drawing.entries();
        let scrolls = |e: &Entry| {
            matches!(&drawing.look(e).content, Content::Scroll(s) if s.flags & SCROLL_ACROSS == 0)
                && !drawing.leaving(e)
                && layout.overflows(e.item)
        };
        let mut at = self.focus.at.and_then(|s| self.position(s)).unwrap_or(NO_ITEM);
        while at != NO_ITEM {
            let e = &entries[at as usize];
            if scrolls(e) {
                return Some(e.id);
            }
            at = e.parent;
        }
        entries.iter().find(|e| scrolls(e)).map(|e| e.id)
    }

    pub(super) fn settle_focus(&mut self) {
        if self.focus.is_idle() {
            return;
        }
        if let Some(clicked) = self.focus.clicked
            && self.position(clicked).is_none()
        {
            let place = self.place_after_update(clicked);
            let entries = self.drawing.as_ref().map_or(&[][..], |d| d.0.entries());
            let entry = place.and_then(|p| entries.get(p.0 as usize));
            self.focus.clicked = entry.map(|e| Spot { item: e.item, id: e.id, part: WHOLE });
        }
        if let Some(at) = self.focus.at
            && !self.can_hold(at)
        {
            let from = self.place_after_update(at);
            let next = self.next_stop(from, true).or_else(|| self.next_stop(from, false));
            let clicked = self.focus.clicked;
            let had_keyboard = self.focus.in_app;
            self.set_focus(next);
            self.focus.clicked = clicked;
            if had_keyboard || self.focus.in_app {
                self.send_keyboard(next.map_or(0, |s| s.id), Vec::new());
            }
        }
        match self.focus.wanted.take() {
            Some(Wanted::Item(name, args)) => {
                let named = self
                    .drawing
                    .as_ref()
                    .and_then(|d| d.0.entries().iter().position(|e| d.0.look(e).name == name && !d.0.leaving(e)));
                if let Some(spot) = named.and_then(|e| self.stop_in(e as u32, WHOLE)) {
                    self.set_focus(Some(spot));
                    self.send_keyboard(spot.id, args);
                }
            }
            Some(Wanted::Back) => {
                self.set_focus(None);
                self.send_keyboard(0, Vec::new());
            }
            None => {}
        }
        if mem::take(&mut self.focus.moved)
            && let Some(d) = &mut self.drawing
        {
            d.0.focus(self.focus.at.map(|s| (s.item, s.id)));
        }
    }
}
