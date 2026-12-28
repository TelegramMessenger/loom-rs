use super::View;
use super::focus::{Place, Spot, WHOLE, off_page};
use super::spoken::{Facts, Role};
use crate::document::{Document, Node, NodeKind, PropKey, PropValue};
use crate::drawing::{Content, Drawing, Entry, Kind};
use crate::items::{Items, NO_ITEM};
use crate::layout::Layout;
use crate::pointer::action_of;
use crate::value::Value;

#[derive(Clone, Copy, Debug)]
pub(super) struct Radio {
    pub(super) entry: u32,
    pub(super) group: u32,
    pub(super) place: u64,
    pub(super) places: u64,
    is_chosen: bool,
}

impl Radio {
    pub(super) fn at(entry: u32, is_chosen: bool) -> Radio {
        Radio { entry, group: NO_ITEM, place: 0, places: 0, is_chosen }
    }
}

pub(super) fn has_radios(document: &Document) -> bool {
    let is_one = |n: &Node| {
        n.kind == NodeKind::RadioButton
            || match n.prop(PropKey::AccessibilityRole) {
                Some(PropValue::Constant(role)) => role.as_str().and_then(Role::of) == Some(Role::RadioButton),
                role => role.is_some(),
            }
    };
    document.nodes.iter().any(is_one)
}

pub(super) fn group(entries: &[Entry], radios: &mut [Radio]) {
    for i in 0..radios.len() {
        let before = i.checked_sub(1).map(|b| radios[b].entry);
        let after = radios.get(i + 1).map(|r| r.entry);
        let holds_another =
            |at: u32| before.is_some_and(|b| at <= b) || after.is_some_and(|a| entries[at as usize].end > a);
        let mut at = entries[radios[i].entry as usize].parent;
        while at != NO_ITEM && !holds_another(at) {
            at = entries[at as usize].parent;
        }
        radios[i].group = at;
    }
    radios.sort_unstable_by_key(|r| (r.group, r.entry));
    for members in radios.chunk_by_mut(|a, b| a.group == b.group) {
        let places = members.len() as u64;
        for (r, place) in members.iter_mut().zip(1..) {
            (r.place, r.places) = (place, places);
            if places == 1 || r.group == NO_ITEM {
                *r = Radio::at(r.entry, r.is_chosen);
            }
        }
    }
    radios.sort_unstable_by_key(|r| r.entry);
}

pub(super) struct Page<'a> {
    pub(super) document: &'a Document,
    pub(super) items: &'a Items,
    pub(super) drawing: &'a Drawing,
    pub(super) layout: &'a Layout,
}

impl Page<'_> {
    fn acts(&self, item: u32, key: PropKey) -> bool {
        action_of(self.document, self.items, item, key).is_some()
    }

    fn kind(&self, item: u32) -> NodeKind {
        self.document.nodes[self.items.node(item) as usize].kind
    }

    fn taps(&self, item: u32) -> bool {
        self.kind(item) == NodeKind::Button || self.acts(item, PropKey::OnTap)
    }

    fn value(&self, item: u32, key: PropKey) -> Option<Value> {
        self.items.value_of(self.document, item, key).filter(|v| !v.is_null())
    }

    fn role(&self, item: u32) -> Option<Role> {
        Role::of(self.value(item, PropKey::AccessibilityRole)?.as_str()?)
    }

    fn is_unspoken(&self, item: u32) -> bool {
        self.value(item, PropKey::AccessibilityRole).is_some_and(|v| v.as_str() == Some("none"))
    }

    fn around(&self, e: u32) -> impl Iterator<Item = u32> + '_ {
        let entries = self.drawing.entries();
        let up = |at: u32| Some(at).filter(|&at| at != NO_ITEM);
        std::iter::successors(up(entries[e as usize].parent), move |&at| up(entries[at as usize].parent))
    }

    fn is_list(&self, item: u32) -> bool {
        matches!(self.kind(item), NodeKind::List | NodeKind::Hlist)
    }

    pub(super) fn is_in_a_list(&self, e: u32) -> bool {
        let entries = self.drawing.entries();
        self.around(e).any(|at| self.is_list(entries[at as usize].item))
    }

    pub(super) fn can_be_one(&self, item: u32) -> bool {
        self.drawing.look_of(item).is_some_and(|look| match (&look.content, look.kind) {
            (Content::Control(c), _) => c.kind.flips(),
            (_, Kind::Field) => false,
            (_, Kind::Content) => ![PropKey::TakesFocus, PropKey::Focusable]
                .into_iter()
                .any(|key| self.items.is_truthy(self.document, item, key)),
            _ => !self.is_list(item),
        })
    }

    fn is_an_empty_text(&self, item: u32) -> bool {
        let look = self.drawing.look_of(item).filter(|look| matches!(look.content, Content::Text(_)));
        look.is_some_and(|look| Facts::of(self.document, self.items, item).are_of_an_empty_text(look))
    }

    fn is_selected(&self, item: u32) -> bool {
        self.value(item, PropKey::AccessibilitySelected).is_some_and(|v| v.is_truthy())
    }

    fn is_on(&self, item: u32, state: bool, is_row: bool) -> bool {
        let shows = match self.value(item, PropKey::AccessibilityValue) {
            Some(value) if is_row && !matches!(value, Value::String(_)) => value.is_truthy(),
            _ => state && (self.kind(item) == NodeKind::RadioButton || !self.kind(item).flips()),
        };
        shows || self.is_selected(item)
    }

    fn own_state(&self, item: u32) -> Option<(Role, bool)> {
        let role = self.role(item).filter(|r| r.is_state());
        match &self.drawing.look_of(item)?.content {
            Content::Control(c) if c.kind.flips() => {
                let shown = match self.kind(item) {
                    NodeKind::RadioButton => Role::RadioButton,
                    _ => Role::Switch,
                };
                Some((role.unwrap_or(shown), c.value != 0.0))
            }
            Content::Control(c) => Some((role?, c.value != 0.0)),
            _ => {
                let value = self.value(item, PropKey::AccessibilityValue);
                Some((role?, value.map_or_else(|| self.is_selected(item), |v| v.is_truthy())))
            }
        }
    }

    fn state_within(&self, e: u32) -> Option<(Role, bool)> {
        let entries = self.drawing.entries();
        let mut at = e + 1;
        while at < entries[e as usize].end {
            let entry = &entries[at as usize];
            let item = entry.item;
            if self.is_hidden(at) || self.taps(item) {
                at = entry.end;
                continue;
            }
            let acts = self.acts(item, PropKey::OnLongPress) || self.acts(item, PropKey::OnAccessibilityPress);
            if !acts && let Some(state) = self.own_state(item) {
                return Some(state);
            }
            at += 1;
        }
        None
    }

    fn is_hidden(&self, e: u32) -> bool {
        let entry = &self.drawing.entries()[e as usize];
        self.drawing.leaving(entry) || off_page(self.drawing, self.layout, e) || self.is_unspoken(entry.item)
    }

    pub(super) fn chosen(&self, e: u32) -> Option<bool> {
        let entries = self.drawing.entries();
        let item = entries[e as usize].item;
        if !self.can_be_one(item) {
            return None;
        }
        let taps = self.taps(item);
        let is_flipped = self.kind(item).flips();
        let is_row = self.role(item).is_none() && !is_flipped;
        let state = if is_row {
            if taps { self.state_within(e) } else { None }
        } else {
            let is_named_otherwise = self.role(item).is_some_and(|r| r != Role::RadioButton);
            let acts = taps || self.acts(item, PropKey::OnLongPress) || self.acts(item, PropKey::OnAccessibilityPress);
            let is_the_row_s = !acts
                && !self.drawing.is_row_stop(item)
                && self.around(e).any(|at| self.taps(entries[at as usize].item));
            let is_said = !is_named_otherwise && !is_the_row_s && !self.is_an_empty_text(item);
            self.own_state(item).filter(|_| is_said)
        };
        state.filter(|s| s.0 == Role::RadioButton).map(|s| self.is_on(item, s.1, is_row))
    }

    fn all(&self) -> Vec<Radio> {
        let entries = self.drawing.entries();
        let mut radios = Vec::new();
        let mut e = 0;
        while let Some(entry) = entries.get(e as usize) {
            if self.is_hidden(e) || self.is_list(entry.item) {
                e = entry.end;
                continue;
            }
            if let Some(is_chosen) = self.chosen(e) {
                radios.push(Radio::at(e, is_chosen));
            }
            e += 1;
        }
        group(entries, &mut radios);
        radios
    }
}

impl View {
    fn page(&self) -> Option<Page<'_>> {
        let (drawing, _, layout) = &**self.drawing.as_ref()?;
        Some(Page { document: &self.document, items: &self.items, drawing, layout })
    }

    pub(super) fn is_chosen_radio(&self, e: u32) -> bool {
        self.logic.has_radios && self.page().is_some_and(|p| p.chosen(e) == Some(true))
    }

    pub(super) fn is_radio(&self, e: u32) -> bool {
        self.logic.has_radios && self.page().is_some_and(|p| !p.is_in_a_list(e) && p.chosen(e).is_some())
    }

    pub(super) fn is_on_radio(&self, spot: Option<Spot>) -> bool {
        let spot = spot.filter(|s| self.logic.has_radios && s.part == WHOLE);
        spot.and_then(|s| self.position(s)).is_some_and(|e| self.is_radio(e))
    }

    fn radios(&self) -> Vec<Radio> {
        self.page().map_or_else(Vec::new, |p| p.all())
    }

    fn spot_of(&self, radio: &Radio) -> Option<Spot> {
        let entry = self.drawing.as_ref()?.0.entries().get(radio.entry as usize)?;
        self.is_own_stop(entry).then_some(Spot { item: entry.item, id: entry.id, part: WHOLE })
    }

    pub(super) fn group_around(&self, spot: Spot) -> Option<u32> {
        if !self.is_on_radio(Some(spot)) {
            return None;
        }
        let e = self.position(spot)?;
        self.radios().iter().find(|r| r.entry == e).map(|r| r.group).filter(|&g| g != NO_ITEM)
    }

    pub(super) fn passed(&self, range: (u32, u32), left: Option<u32>) -> Vec<u32> {
        let is_in = |r: &Radio| r.group != NO_ITEM && (range.0..range.1).contains(&r.entry);
        let mut stops: Vec<Radio> =
            self.radios().into_iter().filter(|r| is_in(r) && self.spot_of(r).is_some()).collect();
        stops.sort_by_key(|r| r.group);
        let mut passed = Vec::with_capacity(stops.len());
        for members in stops.chunk_by(|a, b| a.group == b.group) {
            let is_entered = |r: &&Radio| self.spot_of(r).is_some_and(|spot| self.is_in_tab_order(spot));
            let entered = members.iter().filter(is_entered);
            let chosen = entered.clone().find(|r| r.is_chosen).or_else(|| entered.clone().next());
            let chosen = chosen.or_else(|| members.iter().find(|r| r.is_chosen));
            let enters = chosen.unwrap_or(&members[0]);
            let others = members.iter().filter(|r| left == Some(r.group) || r.entry != enters.entry);
            passed.extend(others.map(|r| r.entry));
        }
        passed.sort_unstable();
        passed
    }

    pub(super) fn move_in_group(&mut self, name: &str, repeats: bool) -> bool {
        let Some(was) = self.focused() else { return false };
        let forward = match self.facing(was.item, name) {
            "down" | "right" => true,
            "up" | "left" => false,
            _ => return false,
        };
        let Some(group) = self.group_around(was) else { return false };
        let from = self.position(was);
        let radios = self.radios();
        let stops = |r: &Radio| self.spot_of(r).filter(|_| r.group == group);
        let next = if forward {
            radios.iter().filter(|r| Some(r.entry) > from).find_map(stops)
        } else {
            radios.iter().rev().filter(|r| Some(r.entry) < from).find_map(stops)
        };
        let to = next.unwrap_or(was);
        self.set_focus(Some(to));
        self.show(to, !repeats);
        true
    }

    pub(super) fn radio_group(&self, spot: Spot) -> Option<(u32, u64)> {
        let group = self.group_around(spot)?;
        self.drawing.as_ref()?.0.entries().get(group as usize).map(|e| (e.item, e.id))
    }

    pub(super) fn radio_beside(&self, (item, id): (u32, u64), (after, _): Place) -> Option<Spot> {
        let group = self.position(Spot { item, id, part: WHOLE })?;
        let end = self.drawing.as_ref()?.0.entries()[group as usize].end;
        let radios = self.radios();
        let is_left = |r: &&Radio| (group..end).contains(&r.entry) && !(group + 1..end).contains(&r.group);
        let mut stops = radios.iter().filter(is_left).filter_map(|r| Some((r.entry, self.spot_of(r)?)));
        let mut last = None;
        let next = stops.find_map(|(entry, spot)| {
            last = Some(spot);
            (entry > after).then_some(spot)
        });
        next.or(last)
    }
}
