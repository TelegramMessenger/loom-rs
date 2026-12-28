use std::mem;
use std::rc::Rc;

use super::{
    CHANGE_ADDED, CHANGE_CONTENT, Content, Drawing, Entry, Gradient, HAS_WORDS, INSERTED, IS_FOCUSED, IS_HOVERED,
    IS_LANDING, IS_PASSED, IS_PRESSED, IS_REVEALED, IS_STOP, LIFT_SHADOW, Look, RUN_SPOILER, Raised, RowStops,
    TAKES_FOCUS, TAKES_OWN, is_opaque, over,
};
use crate::items::{Items, NO_ITEM};
use crate::look::Theme;
use crate::motion::SLIDE;
use crate::{Document, NodeKind};

impl Drawing {
    pub fn entries(&self) -> &[Entry] {
        &self.order
    }

    pub fn look(&self, entry: &Entry) -> &Look {
        self.slots[entry.item as usize].look.as_deref().unwrap_or_else(|| unreachable!())
    }

    pub fn shared_look(&self, entry: &Entry) -> &Rc<Look> {
        self.slots[entry.item as usize].look.as_ref().unwrap_or_else(|| unreachable!())
    }

    pub fn changes(&self) -> &[(u32, u32)] {
        &self.changes
    }

    pub fn removed(&self) -> &[u64] {
        &self.removed
    }

    pub fn described(&self) -> u64 {
        self.described
    }

    pub fn restructured(&self) -> bool {
        self.restructured
    }

    pub fn only_scrolled(&self) -> bool {
        self.structure && !self.rearranged
    }

    pub fn structure(&self) -> bool {
        self.structure
    }

    pub fn refreshed(&self) -> &[u32] {
        &self.refreshed
    }

    pub fn take_heard(&mut self) -> Vec<u32> {
        mem::take(&mut self.heard)
    }

    pub fn give_heard(&mut self, mut heard: Vec<u32>) {
        heard.clear();
        self.heard = heard;
    }

    pub fn look_of(&self, item: u32) -> Option<&Look> {
        self.slots.get(item as usize).and_then(|s| s.look.as_deref())
    }

    pub fn is_hidden(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.hidden)
    }

    pub fn unshown(&self, ids: &[u64], mut found: impl FnMut(u32)) {
        for (item, slot) in self.slots.iter().enumerate() {
            if slot.live && slot.shown != slot.id && ids.binary_search(&slot.id).is_ok() {
                found(item as u32);
            }
        }
    }

    pub fn holds_focus(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.holds_focus)
    }

    pub fn is_row_stop(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.in_row & IS_STOP != 0)
    }

    pub(crate) fn takes_focus_itself(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.in_row & TAKES_OWN != 0)
    }

    pub(crate) fn tab_passes(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.in_row & IS_PASSED != 0)
    }

    pub fn is_quiet(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.context.0.quiet)
    }

    pub fn has_words(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.in_row & HAS_WORDS != 0)
    }

    pub(crate) fn take_row_stops(&mut self) -> Option<Box<RowStops>> {
        self.row_stops.take_if(|r| !r.changed.is_empty())
    }

    pub(crate) fn give_row_stops(&mut self, row_stops: Box<RowStops>) {
        self.row_stops = Some(row_stops);
    }

    pub fn set_row_stop(&mut self, position: u32, on: bool, is_heard: bool) {
        let item = self.order[position as usize].item;
        let slot = &mut self.slots[item as usize];
        if (slot.in_row & IS_STOP != 0) == on {
            return;
        }
        slot.in_row ^= IS_STOP;
        slot.holds_focus = on;
        let takes = if on && !slot.context.0.disabled { TAKES_FOCUS } else { 0 };
        if let Some(look) = &mut slot.look
            && look.flags & TAKES_FOCUS != takes
        {
            Rc::make_mut(look).flags ^= TAKES_FOCUS;
            self.flag(position, CHANGE_CONTENT);
        }
        if is_heard {
            self.heard.push(item);
        }
    }

    pub fn position(&self, item: u32, id: u64) -> Option<u32> {
        self.slots.get(item as usize).filter(|s| s.shown == id).map(|s| s.position)
    }

    pub fn has_leaving(&self) -> bool {
        !self.leaving.is_empty()
    }

    pub fn flag(&mut self, position: u32, what: u32) {
        match self.changes.binary_search_by_key(&position, |c| c.0) {
            Ok(at) => {
                if self.changes[at].1 & CHANGE_ADDED == 0 {
                    self.changes[at].1 |= what;
                }
            }
            Err(at) => self.changes.insert(at, (position, what)),
        }
    }

    pub fn flag_all(&mut self, positions: &[u32], what: u32) {
        let known = self.changes.len();
        for &position in positions {
            match self.changes[..known].binary_search_by_key(&position, |c| c.0) {
                Ok(at) if self.changes[at].1 & CHANGE_ADDED != 0 => {}
                Ok(at) => self.changes[at].1 |= what,
                Err(_) => self.changes.push((position, what)),
            }
        }
        if self.changes.len() - known > INSERTED {
            self.merge_changes();
            return;
        }
        let mut k = known;
        while k < self.changes.len() {
            match self.changes[..k].binary_search_by_key(&self.changes[k].0, |c| c.0) {
                Ok(_) => {
                    self.changes.swap_remove(k);
                }
                Err(at) => {
                    self.changes[at..=k].rotate_right(1);
                    k += 1;
                }
            }
        }
    }

    pub(super) fn merge_changes(&mut self) {
        self.changes.sort_unstable();
        let mut kept = 0;
        for k in 0..self.changes.len() {
            let (at, what) = self.changes[k];
            if kept > 0 && self.changes[kept - 1].0 == at {
                let merged = self.changes[kept - 1].1 | what;
                self.changes[kept - 1].1 = if merged & CHANGE_ADDED != 0 { CHANGE_ADDED } else { merged };
            } else {
                self.changes[kept] = (at, what);
                kept += 1;
            }
        }
        self.changes.truncate(kept);
    }

    pub fn focus(&mut self, to: Option<(u32, u64)>) {
        let old = mem::replace(&mut self.focused, to);
        if old == to {
            return;
        }
        for (spot, on) in [(old, false), (to, true)] {
            let Some((item, id)) = spot else { continue };
            let Some(slot) = self.slots.get_mut(item as usize).filter(|s| s.id == id) else { continue };
            let Some(look) = &mut slot.look else { continue };
            if (look.flags & IS_FOCUSED != 0) == on {
                continue;
            }
            Rc::make_mut(look).flags ^= IS_FOCUSED;
            if let Some(position) = self.position(item, id) {
                self.flag(position, CHANGE_CONTENT);
            }
        }
    }

    pub fn raise(&mut self, document: &Document, items: &Items, theme: &Theme, row: Option<(u32, u64)>, now: f64) {
        let mut structure = false;
        if let Some(mut r) = self.raised.take() {
            let item = r.row;
            let is_here = items.has(item) && items.id(item) == r.id;
            let lands = r.until < f64::INFINITY;
            let stays = if lands { is_here && row.is_none() && now < r.until } else { row == Some((item, r.id)) };
            let drops = is_here && row.is_none() && !lands && !theme.less_motion;
            if drops {
                r.until = now + SLIDE;
            }
            let recolored = stays && is_here && self.surround(items, theme, &mut r);
            if stays || drops {
                self.raised = Some(r);
            }
            if is_here && (!stays || recolored) {
                self.refresh(document, items, theme, item, true, &mut structure);
            }
            if stays {
                self.structure |= structure;
                self.rearranged |= structure;
                return;
            }
        }
        if let Some((item, id)) = row {
            let mut raised = Box::new(Raised { row: item, id, until: f64::INFINITY, ..Raised::default() });
            self.surround(items, theme, &mut raised);
            self.raised = Some(raised);
            self.refresh(document, items, theme, item, true, &mut structure);
        }
        self.structure |= structure;
        self.rearranged |= structure;
    }

    fn surround(&self, items: &Items, theme: &Theme, r: &mut Raised) -> bool {
        r.plates.clear();
        let mut corners = None;
        let mut at = items.parent(r.row);
        while at != NO_ITEM && (!r.plates.iter().any(|&p| is_opaque(p)) || corners.is_none()) {
            let style = self.slots.get(at as usize).and_then(|s| s.look.as_deref()).and_then(|l| l.style.as_deref());
            if let Some(style) = style {
                let shade = style.gradient.as_deref().map_or(0, Gradient::average);
                r.plates.extend([shade, style.background].into_iter().filter(|&color| color != 0));
                if corners.is_none() && style.clips {
                    corners = Some(style.corners);
                }
            }
            at = items.parent(at);
        }
        r.plates.extend(theme.colors.get("background"));
        let nearest = r.plates.iter().position(|&p| is_opaque(p));
        let behind = nearest.map(|k| r.plates[..k].iter().rev().fold(r.plates[k], |under, &p| over(p, under)));
        let plate = r.plates.iter().rev().copied().max_by_key(|p| p >> 24).unwrap_or(0);
        let around = (plate, behind, corners.unwrap_or_default());
        let changed = around != (r.plate, r.behind, r.corners);
        (r.plate, r.behind, r.corners) = around;
        changed
    }

    pub(super) fn raise_look(&self, items: &Items, i: u32, kind: NodeKind, look: &mut Look) {
        let Some(r) = self.raised.as_deref() else { return };
        if items.id(r.row) != r.id || !items.is_inside(i, r.row) {
            return;
        }
        let lands = r.until < f64::INFINITY;
        let mut at = items.parent(i);
        while at != r.row && self.slots.get(at as usize).is_none_or(|s| s.look.is_none()) {
            at = items.parent(at);
        }
        let is_top = at == r.row;
        if is_top && lands {
            look.flags |= IS_LANDING;
        }
        if kind == NodeKind::Divider {
            if !lands {
                look.style.get_or_insert_with(Box::default).opacity = 0.0;
            }
            return;
        }
        if !is_top || lands && r.behind.is_none() {
            return;
        }
        let style = look.style.get_or_insert_with(Box::default);
        if let Some(behind) = r.behind.filter(|_| style.material.is_empty()) {
            style.background = over(style.background, behind);
            style.at_once = true;
            if let Some(border) = style.border.as_deref_mut().filter(|b| b.background_inside) {
                border.color = over(border.color, behind);
                border.gradient = border.gradient.as_ref().map(|g| g.recolored(|c| over(c, behind)));
                border.at_once = true;
            }
        } else if style.background == 0 && style.gradient.is_none() && style.material.is_empty() {
            style.background = r.plate;
        }
        if lands {
            return;
        }
        style.shadow = Some(Box::new(LIFT_SHADOW));
        if style.corners == [0.0; 4] && !style.round {
            style.corners = r.corners;
        }
    }

    pub fn reveal(&mut self, item: u32, id: u64) {
        let slots = &self.slots;
        self.revealed.retain(|&(i, d)| slots.get(i as usize).is_some_and(|s| s.id == d && s.live));
        if self.revealed.contains(&(item, id)) {
            return;
        }
        let Some(slot) = self.slots.get_mut(item as usize).filter(|s| s.id == id) else { return };
        self.revealed.push((item, id));
        let Some(look) = &mut slot.look else { return };
        let Content::Text(text) = &mut Rc::make_mut(look).content else { return };
        for run in &mut text.runs {
            run.flags &= !RUN_SPOILER;
        }
        slot.version += 1;
        if let Some(position) = self.position(item, id) {
            self.flag(position, CHANGE_CONTENT);
        }
    }

    pub fn right_to_left(&self, item: u32) -> bool {
        self.slots.get(item as usize).is_some_and(|s| s.context.0.right_to_left)
    }

    pub fn mirrored(&self, item: u32) -> bool {
        self.look_of(item).and_then(|l| l.style.as_deref()).is_some_and(|s| s.mirrored)
    }

    pub fn version(&self, item: u32) -> u64 {
        self.slots.get(item as usize).map_or(0, |s| s.version)
    }

    pub(super) fn state_of(&self, item: u32, id: u64) -> u32 {
        let mut state = 0;
        if self.lit.contains(&(item, id)) {
            state |= IS_HOVERED;
        }
        if self.pressed == Some((item, id)) {
            state |= IS_PRESSED;
        }
        if self.revealed.contains(&(item, id)) {
            state |= IS_REVEALED;
        }
        state
    }

    pub fn restyle(
        &mut self,
        document: &Document,
        items: &Items,
        theme: &Theme,
        lit: impl Iterator<Item = (u32, u64)>,
        pressed: Option<(u32, u64)>,
        changed: &[(u32, u64)],
    ) {
        self.clear_buried();
        self.lit.clear();
        self.lit.extend(lit);
        self.pressed = pressed;
        let mut structure = false;
        for &(item, id) in changed {
            let gone = self.slots.get(item as usize).is_some_and(|s| s.id == id && !s.live);
            if !gone && items.has(item) && items.id(item) == id && !items.is_row(item) {
                self.refresh(document, items, theme, item, false, &mut structure);
            }
        }
        self.structure |= structure;
        self.rearranged |= structure;
    }
}
