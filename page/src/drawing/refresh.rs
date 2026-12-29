use std::mem;
use std::rc::Rc;

use super::describe::{Describer, FONT_KEYS, Props, placed, styling, takes_focus};
use super::{
    Animated, CHANGE_ADDED, CHANGE_ANIMATIONS, CHANGE_CONTENT, CHANGE_FRAME, CHANGE_LIFT, CHANGE_SHADE, CHANGE_STYLE,
    Content, Context, Drawing, FIXES_ROW, HAS_WORDS, IS_FOCUSED, IS_PASSED, IS_QUIET, IS_STOP, Kind, Parting, Shared,
    Slot, Style, TAB_PASSES, TAKES_FOCUS, TAKES_OWN, direction_of, empty, is_visual, layout_of, next_layout,
};
use crate::items::{ADDED, CHILDREN, FIXED, Items, NO_ITEM, PROPS};
use crate::layout::Layout;
use crate::look::{FontSpec, Theme};
use crate::{Document, NodeKind, PropKey, PropValue, Value};

fn shade(old: Option<&Style>, new: Option<&mut Style>) -> u32 {
    let old = old.and_then(|style| style.shadow.as_deref());
    let new = new.and_then(|style| style.shadow.as_deref_mut());
    let (Some(old), Some(new)) = (old, new) else { return 0 };
    if new.opacity == 0.0 {
        new.color = old.color;
    }
    if new.color == old.color { 0 } else { CHANGE_SHADE }
}

impl Drawing {
    pub fn update(&mut self, document: &Document, items: &Items, theme: &Theme, everything: bool) {
        self.prepare(document, items, theme, everything);
        self.finish(items, None);
    }

    pub fn prepare(&mut self, document: &Document, items: &Items, theme: &Theme, everything: bool) {
        self.clear_buried();
        self.changes.clear();
        self.removed.clear();
        self.parted.clear();
        self.returned.clear();
        self.matched.clear();
        self.ghosts.clear();
        self.restructured = false;
        self.structure = false;
        self.rearranged = false;
        self.again(document, items, theme, everything);
    }

    pub fn again(&mut self, document: &Document, items: &Items, theme: &Theme, everything: bool) {
        self.refreshed.clear();
        self.stamp += 1;
        let root = items.root();
        let is_new = root != NO_ITEM && self.slots.get(root as usize).is_none_or(|slot| slot.id != items.id(root));
        let is_hidden = || self.slots.get(root as usize).is_some_and(|slot| slot.hidden);
        let is_mostly_new = || !is_hidden() && 2 * items.changes().count() > items.len();
        let walks_all = everything || is_new || self.order.is_empty() && is_mostly_new();
        let mut structure = walks_all;
        self.rearranged |= items.rearranged();
        self.structure |= !items.removed().is_empty();
        if let Some(stops) = &mut self.row_stops {
            for (item, _) in items.changes().filter(|c| c.1 & CHILDREN != 0) {
                stops.note(item);
            }
        }
        if root != NO_ITEM {
            if walks_all {
                self.refresh(document, items, theme, root, true, &mut structure);
            } else {
                let mut depths = mem::take(&mut self.depths);
                depths.clear();
                for (item, flags) in items.changes() {
                    let mut depth = 0;
                    let mut at = items.parent(item);
                    while at != NO_ITEM {
                        depth += 1;
                        at = items.parent(at);
                    }
                    depths.push((depth, item, flags));
                }
                depths.sort_unstable();
                for &(_, item, flags) in &depths {
                    self.structure |= flags & (ADDED | CHILDREN) != 0;
                    let slot = self.slots.get(item as usize);
                    if slot.is_none_or(|s| s.stamp != self.stamp || s.id != items.id(item))
                        && !(flags == PROPS && self.restyle_in_place(document, items, theme, item))
                    {
                        self.refresh(document, items, theme, item, false, &mut structure);
                    }
                }
                self.depths = depths;
            }
        }
        self.structure |= structure;
        self.rearranged |= structure;
    }

    pub fn finish(&mut self, items: &Items, layout: Option<&Layout>) {
        self.finish_parting(items, layout, Parting::default());
    }

    pub fn finish_parting(&mut self, items: &Items, layout: Option<&Layout>, parting: Parting) {
        if parting.still {
            self.drop_ghosts();
        }
        let expired = mem::take(&mut self.expired);
        if self.structure || expired || layout.is_some_and(Layout::choices_changed) {
            self.rebuild(items, layout, parting);
        }
        let mut touched = mem::take(&mut self.touched);
        for i in touched.drain(..) {
            let slot = &mut self.slots[i as usize];
            if slot.pending != 0 && slot.shown == slot.id {
                let what = if slot.pending & CHANGE_ADDED != 0 { CHANGE_ADDED } else { slot.pending };
                self.changes.push((slot.position, what));
            }
            slot.pending = 0;
        }
        self.touched = touched;
        if let Some(layout) = layout {
            let lists = [
                (layout.framed(), CHANGE_FRAME),
                (layout.extended(), CHANGE_CONTENT),
                (layout.stuck(), CHANGE_STYLE),
                (layout.relifted(), CHANGE_LIFT),
            ];
            for (list, what) in lists {
                for &item in list {
                    if let Some(slot) = self.slots.get(item as usize)
                        && slot.look.is_some()
                        && slot.shown == slot.id
                    {
                        self.changes.push((slot.position, what));
                    }
                }
            }
            for &parent in layout.shifted() {
                let Some(at) = self.slots.get(parent as usize).and_then(|s| self.position(parent, s.id)) else {
                    continue;
                };
                let mut next = at + 1;
                while next < self.order[at as usize].end {
                    let child = &self.order[next as usize];
                    if !layout.is_framed(child.item) {
                        self.changes.push((next, CHANGE_FRAME));
                    }
                    next = child.end;
                }
            }
        }
        self.merge_changes();
    }

    pub(super) fn refresh(
        &mut self,
        document: &Document,
        items: &Items,
        theme: &Theme,
        item: u32,
        all: bool,
        structure: &mut bool,
    ) {
        let mut walk = mem::take(&mut self.walk);
        walk.clear();
        walk.push(item);
        while let Some(i) = walk.pop() {
            if self.slots.len() <= i as usize {
                self.slots.resize_with(i as usize + 1, Slot::default);
            }
            let parent = items.parent(i);
            let inherited = if parent == NO_ITEM {
                Shared::root(theme.right_to_left)
            } else {
                self.slots[parent as usize].context.clone()
            };
            let fresh = !self.slots[i as usize].live || self.slots[i as usize].id != items.id(i);
            let (context, look, (hidden, holds_focus, in_row), animated) = if items.is_row(i) {
                (inherited, None, (items.is_shut(i), false, 0), None)
            } else {
                self.described += 1;
                let props = Props::of(document, items, i);
                let animated = Animated::of(&props);
                let mut font = FontSpec::default();
                let mut inherits = true;
                debug_assert!(FONT_KEYS.is_sorted_by_key(|&k| k as usize));
                for key in FONT_KEYS {
                    if let Some(v) = props.raw(key) {
                        font.take(key, v);
                        inherits = false;
                    }
                }
                let node = &document.nodes[items.node(i) as usize];
                let kind = node.kind;
                let state = self.state_of(i, items.id(i));
                let tap = kind == NodeKind::Button || node.prop(PropKey::OnTap).is_some();
                let quiet = props.text(PropKey::AccessibilityRole) == Some("none");
                let turned = inherited.0.right_to_left;
                let right_to_left = props.raw(PropKey::LayoutDirection).and_then(direction_of).unwrap_or(turned);
                inherits &= !tap
                    && !quiet
                    && props.get(PropKey::Foreground).is_none()
                    && !props.truthy(PropKey::Disabled)
                    && right_to_left == inherited.0.right_to_left;
                let in_tapped = inherited.0.tapped;
                let context = if inherits {
                    inherited
                } else {
                    let made = Context {
                        font: font.merged(&inherited.0.font),
                        foreground: props.get(PropKey::Foreground).cloned().or_else(|| inherited.0.foreground.clone()),
                        disabled: inherited.0.disabled || props.truthy(PropKey::Disabled),
                        quiet: quiet || inherited.0.quiet,
                        tapped: tap || in_tapped,
                        state: if tap { state } else { inherited.0.state },
                        right_to_left,
                    };
                    let kept = &self.slots[i as usize].context;
                    if made == *inherited.0 {
                        inherited
                    } else if made == *kept.0 {
                        kept.clone()
                    } else if !tap {
                        Shared(Rc::new(made))
                    } else {
                        match &self.tapped_context {
                            Some(last) if made == *last.0 => last.clone(),
                            _ => self.tapped_context.insert(Shared(Rc::new(made))).clone(),
                        }
                    }
                };
                let hidden = props.truthy(PropKey::Hidden) || items.is_shut(i);
                let mut holds_focus = false;
                let mut in_row = 0;
                if self.row_stops.is_some() {
                    in_row |= if context.0.quiet { IS_QUIET } else { 0 };
                    in_row |= if FIXED.iter().any(|&key| props.truthy(key)) { FIXES_ROW } else { 0 };
                }
                let mut look = Describer {
                    props: &props,
                    theme,
                    scale: self.scale,
                    halves_up: self.halves_up,
                    context: &context.0,
                    state,
                    turned,
                }
                .look(kind, parent == NO_ITEM);
                if let Some(look) = &mut look {
                    self.raise_look(items, i, kind, look);
                    let takes = takes_focus(node, &props, look, in_tapped);
                    let was_stop = !fresh && self.slots[i as usize].in_row & IS_STOP != 0;
                    in_row |= if was_stop && !takes { IS_STOP } else { 0 };
                    holds_focus = !context.0.quiet && (takes || in_row & IS_STOP != 0);
                    if holds_focus && !context.0.disabled {
                        look.flags |= TAKES_FOCUS;
                    }
                    if self.focused == Some((i, items.id(i))) {
                        look.flags |= IS_FOCUSED;
                    }
                    if self.row_stops.is_some() {
                        let is_text = matches!(look.content, Content::Text(_));
                        let label = props.get(PropKey::AccessibilityLabel);
                        let has_words = is_text || label.is_some_and(|l| l.as_str() != Some(""));
                        in_row |= if has_words { HAS_WORDS } else { 0 };
                        in_row |= if takes && look.flags & TAKES_FOCUS != 0 { TAKES_OWN } else { 0 };
                    }
                    if holds_focus || self.row_stops.is_some() {
                        let is_passed = props.get(PropKey::Focusable).is_some_and(|v| !v.is_null() && !v.is_truthy());
                        look.flags |= if is_passed { TAB_PASSES } else { 0 };
                        in_row |= if is_passed { IS_PASSED } else { 0 };
                    }
                }
                (context, look, (hidden, holds_focus, in_row), animated)
            };
            let stamp = self.stamp;
            let slot = &mut self.slots[i as usize];
            let context_changed = fresh || (!Rc::ptr_eq(&slot.context.0, &context.0) && *slot.context.0 != *context.0);
            if fresh {
                *structure |= !items.passed(i);
                slot.id = items.id(i);
                slot.live = true;
                slot.held = false;
                slot.pending = CHANGE_ADDED;
                slot.version += 1;
                debug_assert!(slot.look.is_none());
                slot.look = look.map(|mut l| {
                    if let Content::Text(t) = &mut l.content {
                        t.layout = next_layout();
                    }
                    Rc::new(l)
                });
            } else {
                if slot.hidden != hidden {
                    *structure = true;
                }
                match (&mut slot.look, look) {
                    (Some(old), Some(mut new)) => {
                        let mut parted = None;
                        if let (Content::Text(o), Content::Text(n)) = (&old.content, &mut new.content) {
                            n.layout = if o.same_layout(n) {
                                o.layout
                            } else {
                                parted = Some(o.layout);
                                next_layout()
                            };
                        }
                        let same_content = old.content == new.content;
                        if let (Content::Text(o), Content::Text(n)) = (&old.content, &new.content)
                            && !same_content
                            && old.kind == new.kind
                            && animated.as_deref().is_some_and(|a| !a.content.is_empty())
                            && !o.runs.iter().map(|r| &r.text).eq(n.runs.iter().map(|r| &r.text))
                        {
                            self.swaps.push((i, old.clone()));
                        } else if let Some(layout) = parted {
                            self.forgotten.push(layout);
                        }
                        if old.kind != new.kind || !same_content {
                            slot.version += 1;
                        }
                        if old.kind != new.kind {
                            slot.replaced = true;
                            *structure = true;
                        } else {
                            let shade = shade(old.style.as_deref(), new.style.as_deref_mut());
                            if old.style != new.style {
                                slot.pending |= CHANGE_STYLE | shade;
                            }
                            if !same_content
                                || old.flags != new.flags
                                || old.name != new.name
                                || old.swipe != new.swipe
                                || old.app != new.app
                            {
                                slot.pending |= CHANGE_CONTENT;
                            }
                        }
                        *old = Rc::new(new);
                    }
                    (old, new) => {
                        *structure |= old.is_some() != new.is_some();
                        slot.version += 1;
                        if let Some(layout) = layout_of(old) {
                            self.forgotten.push(layout);
                        }
                        *old = new.map(Rc::new);
                    }
                }
            }
            slot.hidden = hidden;
            slot.holds_focus = holds_focus;
            if mem::replace(&mut slot.in_row, in_row) != in_row
                && !fresh
                && let Some(stops) = &mut self.row_stops
            {
                stops.note(i);
            }
            let frames = |a: &Option<Box<Animated>>| a.as_deref().and_then(|a| a.keyframes.clone());
            if !fresh && frames(&slot.animated) != frames(&animated) {
                slot.pending |= CHANGE_ANIMATIONS;
            }
            self.moving = self.moving + usize::from(animated.is_some()) - usize::from(slot.animated.is_some());
            slot.animated = animated;
            slot.context = context;
            slot.stamp = stamp;
            self.touched.push(i);
            self.refreshed.push(i);
            if theme.screen_reader {
                self.heard.push(i);
            }
            if all || context_changed {
                walk.extend(items.children(i).iter().rev());
            }
        }
        self.walk = walk;
    }

    pub fn renew(&mut self, items: &Items, theme: &Theme, has_new_assets: bool) {
        let Drawing { slots, stamp, touched, refreshed, forgotten, described, .. } = self;
        let wording = theme.wording();
        for (item, slot) in (0u32..).zip(slots.iter_mut()) {
            let is_in_page = slot.live && items.has(item) && items.id(item) == slot.id;
            let Some(shared) = slot.look.as_mut().filter(|_| is_in_page) else { continue };
            let is_reworded = shared.wording().is_some_and(|own| *own != wording);
            if !(is_reworded || has_new_assets && shared.uses_assets()) {
                continue;
            }
            let look = Rc::make_mut(shared);
            if let Some(own) = look.wording_mut() {
                own.clone_from(&wording);
            }
            if let Content::Text(text) = &mut look.content {
                forgotten.push(text.layout);
                text.layout = next_layout();
            }
            *described += 1;
            slot.version += 1;
            slot.pending |= CHANGE_CONTENT;
            slot.stamp = *stamp;
            touched.push(item);
            refreshed.push(item);
        }
    }

    fn restyle_in_place(&mut self, document: &Document, items: &Items, theme: &Theme, item: u32) -> bool {
        let touched = items.touched(item);
        let i = item as usize;
        if touched == 0 || touched >> 63 != 0 || items.is_row(item) {
            return false;
        }
        if self.raised.as_deref().is_some_and(|r| items.is_inside(item, r.row)) {
            return false;
        }
        let Some(slot) = self.slots.get(i) else { return false };
        let Some(look) = slot.look.as_ref().filter(|_| slot.live && slot.id == items.id(item)) else { return false };
        let node = &document.nodes[items.node(item) as usize];
        if !is_visual(node.kind) {
            return false;
        }
        let path = look.kind == Kind::Path;
        let plain = look.kind == Kind::Text && node.prop(PropKey::Spans).is_none();
        let mut only_placed = true;
        let mut styled = false;
        let mut text = None;
        let mut k = 0;
        for p in &node.props {
            if !matches!(p.value, PropValue::Expr(_) | PropValue::Binding(_)) {
                continue;
            }
            if touched & 1 << k.min(63) != 0 {
                match styling(p.key, path) {
                    _ if plain && p.key == PropKey::Text => text = Some(k),
                    0 => return false,
                    1 => {
                        only_placed = false;
                        styled = true;
                    }
                    _ => styled = true,
                }
            }
            k += 1;
        }
        let state = self.state_of(item, items.id(item));
        self.described += 1;
        let turned = self.right_to_left(items.parent(item));
        let slot = &mut self.slots[i];
        let Some(shared) = slot.look.as_mut() else { return false };
        if let Some(k) = text {
            let new = match items.values(item).get(k) {
                Some(Value::String(s)) => s.clone(),
                Some(v) if !v.is_null() => v.text().into(),
                _ => empty(),
            };
            let differs = matches!(&shared.content, Content::Text(t) if t.runs.first().is_some_and(|r| r.text != new));
            if differs {
                let swapped = slot.animated.as_deref().is_some_and(|a| !a.content.is_empty());
                if swapped {
                    self.swaps.push((item, shared.clone()));
                }
                if let Content::Text(t) = &mut Rc::make_mut(shared).content
                    && let Some(run) = t.runs.first_mut()
                {
                    run.text = new;
                    if !swapped {
                        self.forgotten.push(t.layout);
                    }
                    t.layout = next_layout();
                }
                slot.version += 1;
                slot.pending |= CHANGE_CONTENT;
            }
            if !styled {
                slot.stamp = self.stamp;
                self.touched.push(item);
                self.refreshed.push(item);
                return true;
            }
        }
        let look = Rc::make_mut(shared);
        if only_placed && let Some(style) = look.style.as_deref_mut() {
            let before = (style.offset, style.scale, style.rotation, style.opacity);
            placed(style, document, items, item, turned);
            if before != (style.offset, style.scale, style.rotation, style.opacity) {
                slot.pending |= CHANGE_STYLE;
                if *style == Style::default() {
                    look.style = None;
                }
            }
            slot.stamp = self.stamp;
            self.touched.push(item);
            self.refreshed.push(item);
            return true;
        }
        let mut style = if only_placed {
            let mut style = Style::default();
            placed(&mut style, document, items, item, turned);
            style
        } else {
            let props = Props::of(document, items, item);
            Describer {
                props: &props,
                theme,
                scale: self.scale,
                halves_up: self.halves_up,
                context: &slot.context.0,
                state,
                turned,
            }
            .style(node.kind, look.kind)
        };
        let old = look.style.as_deref();
        let shade = shade(old, Some(&mut style));
        if old.map_or(style != Style::default(), |o| *o != style) {
            slot.pending |= CHANGE_STYLE | shade;
            match &mut look.style {
                Some(b) if style != Style::default() => **b = style,
                _ => look.style = (style != Style::default()).then(|| Box::new(style)),
            }
        }
        slot.stamp = self.stamp;
        self.touched.push(item);
        self.refreshed.push(item);
        true
    }
}
