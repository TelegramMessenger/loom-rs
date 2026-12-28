use std::cell::RefCell;
use std::mem;
use std::rc::Rc;

use super::drag::Drag;
use super::{Cx, Event, Place, View};
use crate::drawing::{Content, ControlKind, Field, IS_DISABLED};
use crate::items::NO_ITEM;
use crate::keys::{self, Key as Press, Taken};
use crate::layout::{Aim, Paged};
use crate::pointer::{
    COMMAND, CONTROL, DOWN, FOCUSES, HeldMenu, KEEPS, MOUSE, Pointer, PointerResult, Pointing, Run, Scene, USED,
};
use crate::{PropKey, PropValue, Value, vm};

impl View {
    pub fn pointer(&mut self, p: &Pointer) -> PointerResult {
        self.pointing.let_go(p);
        if let Some(result) = self.drag_pointer(p) {
            return result;
        }
        let is_held = self.pointing.is_held();
        let mut runs = mem::take(&mut self.runs);
        let View { drawing, document, items, pointing, machine, animations, clock, .. } = self;
        let now = clock.now;
        let mut result = match drawing {
            Some(d) => {
                let (drawing, _, layout) = &**d;
                pointing.event(
                    &Scene {
                        document,
                        items,
                        drawing,
                        layout,
                        host: RefCell::new(machine.host()),
                        motion: animations,
                        now,
                    },
                    p,
                    &mut runs,
                )
            }
            None => PointerResult::default(),
        };
        if self.finger_focuses(p, is_held) {
            result.flags |= FOCUSES;
        }
        self.perform_runs(&mut runs);
        self.runs = runs;
        if p.action == DOWN {
            if self.may_lift() {
                let at_once = p.kind != MOUSE && self.pointing.lift_due().is_none();
                result.flags |= if at_once { USED | KEEPS } else { USED };
            }
            self.click(p, &mut result.flags);
        }
        if let Some(lifting) = self.pointing.take_lifting() {
            self.lift(lifting);
        }
        if let Some(url) = self.pointing.take_link() {
            self.follow_link(url);
        }
        result
    }

    pub(super) fn follow_link(&mut self, url: Rc<str>) {
        if !self.tell(".link", &[Value::String(url.clone())]) {
            self.report_states();
            self.events.push_back(Event::Named { name: "link".into(), args: vec![Value::String(url)] });
        }
    }

    pub(super) fn binding(&self, item: u32) -> Option<usize> {
        let node = &self.document.nodes[self.items.node(item) as usize];
        node.props.iter().find_map(|p| match p.value {
            PropValue::Binding(s) if p.key == PropKey::Binding => Some(s as usize),
            _ => None,
        })
    }

    pub fn changed(&mut self, id: u64, value: Value, done: bool) -> Result<(), &'static str> {
        self.finger_changes(id);
        let d = self.drawing.as_ref().ok_or("no item has that id")?;
        let drawing = &d.0;
        let entry = drawing.entries().iter().find(|e| e.id == id).ok_or("no item has that id")?;
        let item = entry.item;
        if drawing.leaving(entry) {
            return Err("no item has that id");
        }
        let look = drawing.look(entry);
        if look.flags & IS_DISABLED != 0 {
            return Err("the item is disabled");
        }
        let node = &self.document.nodes[self.items.node(item) as usize];
        let action = |key: PropKey| match node.prop(key) {
            Some(PropValue::Action(a)) => Some(*a as u32),
            _ => None,
        };
        let scope = self.items.scope(item).to_vec();
        let is_control = matches!(look.content, Content::Control(_));
        if look.swipes().next().is_some() && (!is_control || value.as_str().is_some()) {
            let chosen = value.as_str().ok_or("a swipe action is its id, a string")?;
            if !look.swipes().any(|a| &*a.id == chosen) {
                return Err("the row has no swipe action with that id");
            }
            if let Some(a) = action(PropKey::OnReveal) {
                self.perform(a, item, &scope, &[value]);
            }
            return Ok(());
        }
        let binding = self.binding(item);
        let (value, switch, field) = match &look.content {
            Content::Control(c) => match c.kind {
                ControlKind::RadioButton if c.value != 0.0 || matches!(value, Value::Bool(false)) => return Ok(()),
                kind if kind.flips() => match value {
                    Value::Bool(b) => (Value::Bool(b), true, false),
                    _ => return Err("a switch, a check box or a radio button takes true or false"),
                },
                ControlKind::Slider => {
                    let n = value.as_finite_double().ok_or("a slider takes a number")?;
                    (Value::Double(n.clamp(c.min.min(c.max), c.max.max(c.min))), false, false)
                }
                ControlKind::Segments | ControlKind::ComboBox => {
                    let n = value.as_int().filter(|&n| n >= 0 && (n as usize) < c.titles.len().max(1));
                    (
                        Value::Int(n.ok_or("segments and combo boxes take the index of one of their titles")?),
                        false,
                        false,
                    )
                }
                _ => return Err("the user can't change that item"),
            },
            Content::Field(f) => {
                let text = value.as_str().ok_or("a field takes a string")?;
                let text: Rc<str> = match f.max_length {
                    0 => text.into(),
                    most => crate::text::cut(text, most as usize).into(),
                };
                (Value::String(text), false, true)
            }
            _ => return Err("the user can't change that item"),
        };
        let tap = action(PropKey::OnTap);
        let on_change = action(PropKey::OnChange);
        let frame = d.2.frame(item);
        let point = node.prop(PropKey::TapPoint).is_some().then(|| {
            vec![
                Value::Double(frame.width / 2.0),
                Value::Double(frame.height / 2.0),
                Value::Int(0),
                Value::Int(0),
                Value::list(Vec::new()),
            ]
        });
        let changed = binding.is_none_or(|slot| {
            let old = self.slots[slot].clone();
            self.set(slot, value.clone()) && !vm::equal_in_other_kinds(&old, &value)
        });
        if changed && let Some(a) = on_change {
            self.perform(a, item, &scope, &[value]);
        }
        let taps = if field { done } else { switch && changed && on_change.is_none() };
        if taps && let Some(a) = tap {
            self.perform(a, item, &scope, &point.unwrap_or_default());
        }
        Ok(())
    }

    fn tell_taking(&mut self, dotted: &'static str, args: &[Value]) -> bool {
        self.passed = false;
        self.tell(dotted, args) && !self.passed
    }

    pub fn key(&mut self, key: &Press) -> Result<Taken, &'static str> {
        let code = keys::code(key.name).ok_or("no key has that name")?;
        if !self.has_begun() {
            return Ok(Taken::Unused);
        }
        if key.down && key.name == "escape" && self.dragging() {
            self.cancel_drag();
            return Ok(Taken::Used);
        }
        let held = self.keys.iter().position(|&k| k == code);
        if !key.down {
            let told = held.map(|at| self.keys.swap_remove(at)).is_some();
            return Ok(Taken::by(told && self.tell_taking(".keyUp", &[Value::string(key.name)])));
        }
        if key.field != 0 {
            return Ok(match key.name {
                _ if key.is_for_field() && self.field_key(key) => Taken::Used,
                "tab" => self.tab(key),
                _ => Taken::Unused,
            });
        }
        if self.focus_takes(key) {
            return Ok(Taken::Used);
        }
        if key.is_for_page(self.takes_tab) {
            if held.is_none() {
                self.keys.push(code);
            }
            if self.tell_taking(".key", &[Value::string(key.name), key.held()]) {
                return Ok(Taken::Used);
            }
        }
        Ok(match key.name {
            "tab" => self.tab(key),
            "escape" => Taken::by(self.clear_focus()),
            _ => Taken::by(match (key.scrolls(), key.goes_down()) {
                (Some(aim), _) => self.scroll_by_key(aim, !key.repeats),
                (_, Some(down)) => self.scroll_by_line(down),
                _ => false,
            }),
        })
    }

    fn field_key(&mut self, key: &Press) -> bool {
        if self.logic.handlers.handler(self.document.engine_name(".fieldKey")).is_none() {
            return false;
        }
        let Some(d) = &self.drawing else { return false };
        let field = d.0.entries().iter().find(|e| e.id == key.field);
        let Some(field) = field else { return false };
        let Content::Field(shown) = &d.0.look(field).content else { return false };
        if self.is_return_of_the_field(key, field.item, shown) {
            return false;
        }
        let mut item = field.item;
        let id = loop {
            if item == NO_ITEM {
                return false;
            }
            let id = self.items.value_of(&self.document, item, PropKey::Id).map_or_else(String::new, |v| v.text());
            if !id.is_empty() {
                break id;
            }
            item = self.items.parent(item);
        };
        let args = [Value::string(key.name), Value::string(&id), Value::Bool(key.sends), key.held()];
        self.tell_taking(".fieldKey", &args)
    }

    fn is_return_of_the_field(&self, key: &Press, item: u32, shown: &Field) -> bool {
        let adds_a_line = shown.max_lines != 1 && !key.sends;
        key.name == "return"
            && key.modifiers & (CONTROL | COMMAND) == 0
            && (adds_a_line || self.prop_action(item, PropKey::OnTap).is_some())
            && self.document.meta.get("fieldsKeepReturn").is_some_and(Value::is_truthy)
    }

    pub(super) fn scroll_by_key(&mut self, aim: Aim, animated: bool) -> bool {
        let Some(scroll) = self.scroll_for_keys(None) else { return false };
        self.requests.push((Place::Scroll(scroll), aim, animated));
        true
    }

    fn scroll_by_line(&mut self, down: bool) -> bool {
        if self.focused().is_some_and(|at| self.adjusts(at, "left")) {
            return false;
        }
        let Some(scroll) = self.scroll_for_keys(Some(down)) else { return false };
        self.requests.push((Place::Scroll(scroll), Aim::Line(if down { 1.0 } else { -1.0 }), true));
        true
    }

    pub fn pointing(&self) -> &Pointing {
        &self.pointing
    }

    pub fn item_at(&mut self, x: f64, y: f64, now: f64) -> u64 {
        let View { drawing, document, items, pointing, machine, animations, .. } = self;
        let Some(d) = drawing else { return 0 };
        let (drawing, _, layout) = &**d;
        pointing
            .find(
                &Scene {
                    document,
                    items,
                    drawing,
                    layout,
                    host: RefCell::new(machine.host()),
                    motion: animations,
                    now,
                },
                x,
                y,
            )
            .unwrap_or(0)
    }

    pub fn corners(&mut self, id: u64, now: f64) -> Option<[(f64, f64); 4]> {
        let View { drawing, document, items, pointing, machine, animations, .. } = self;
        let d = drawing.as_ref()?;
        let (drawing, _, layout) = &**d;
        pointing.corners(
            &Scene { document, items, drawing, layout, host: RefCell::new(machine.host()), motion: animations, now },
            id,
        )
    }

    pub(super) fn recheck(&mut self) {
        let mut runs = mem::take(&mut self.runs);
        let View { drawing, document, items, pointing, machine, animations, clock, .. } = self;
        let now = clock.now;
        if let Some(d) = drawing {
            let (drawing, _, layout) = &**d;
            pointing.recheck(
                &Scene {
                    document,
                    items,
                    drawing,
                    layout,
                    host: RefCell::new(machine.host()),
                    motion: animations,
                    now,
                },
                &mut runs,
            );
        }
        self.perform_runs(&mut runs);
        self.runs = runs;
    }

    pub(super) fn pointer_due(&mut self, now: f64) {
        if self.pointing.next() > now {
            return;
        }
        if self.pointing.lift_due().is_some_and(|due| due <= now) {
            self.may_lift();
        }
        let mut runs = mem::take(&mut self.runs);
        let View { drawing, document, items, pointing, machine, animations, .. } = self;
        if let Some(d) = drawing {
            let (drawing, _, layout) = &**d;
            pointing.due(
                &Scene {
                    document,
                    items,
                    drawing,
                    layout,
                    host: RefCell::new(machine.host()),
                    motion: animations,
                    now,
                },
                now,
                &mut runs,
            );
        }
        self.perform_runs(&mut runs);
        self.runs = runs;
        let Some(lifting) = self.pointing.take_lifting() else { return };
        let kept = lifting.holds.then_some(lifting.pointer);
        if !self.lift(lifting)
            && let Some(menu) = self.pointing.take_held_menu()
            && self.open_held_menu(&menu)
            && let Some(pointer) = kept
        {
            self.pointing.keep(pointer);
        }
    }

    pub(super) fn open_held_menu(&mut self, menu: &HeldMenu) -> bool {
        let mut runs = mem::take(&mut self.runs);
        let View { drawing, document, items, machine, animations, clock, .. } = self;
        if let Some(d) = drawing {
            let (drawing, _, layout) = &**d;
            let host = RefCell::new(machine.host());
            menu.open(&Scene { document, items, drawing, layout, host, motion: animations, now: clock.now }, &mut runs);
        }
        let opens = !runs.is_empty();
        self.perform_runs(&mut runs);
        self.runs = runs;
        opens
    }

    fn is_gone(&self, item: u32) -> bool {
        self.drawing.as_ref().is_some_and(|d| d.0.is_gone(item))
    }

    pub(super) fn perform_runs(&mut self, runs: &mut Vec<Run>) {
        for run in runs.drain(..) {
            if let Some(held) = run.held {
                self.perform_last(held, &run.args);
            } else if self.items.has(run.item) && !self.is_gone(run.item) {
                let scope = self.items.scope(run.item).to_vec();
                self.perform(run.action, run.item, &scope, &run.args);
            }
        }
    }

    pub fn scrolled(&mut self, id: u64, at: f64, rest: f64) -> bool {
        let glides = self.drag.as_deref().and_then(Drag::gliding) == Some(id);
        let Some(drawing) = &mut self.drawing else { return false };
        let layout = &mut drawing.2;
        layout.scrolled_on_screen(id, at);
        if self.moves.iter().any(|m| m.id == id) {
            self.recheck();
            self.drag_scrolled(id, at, rest);
            return true;
        }
        let Some((item, paged)) = layout.scrolled(id, at, rest, glides) else { return false };
        let selected = layout.selected(item);
        let node = &self.document.nodes[self.items.node(item) as usize];
        let on_page = match node.prop(PropKey::OnPage) {
            Some(PropValue::Action(a)) => Some(*a as u32),
            _ => None,
        };
        let binding = self.binding(item);
        let on_change = match node.prop(PropKey::OnChange) {
            Some(PropValue::Action(a)) => Some(*a as u32),
            _ => None,
        };
        let scope = self.items.scope(item).to_vec();
        match paged {
            Some(Paged::Settling(page)) => {
                if page != selected {
                    if let Some(slot) = binding {
                        self.set(slot, Value::Int(page));
                    } else if let Some(action) = on_change
                        && let Some(chosen) = self.value_of_page(item, page)
                    {
                        self.perform(action, item, &scope, &[chosen]);
                    }
                }
                if let Some(action) = on_page {
                    self.perform(action, item, &scope, &[Value::Double(page as f64), Value::Bool(true)]);
                }
            }
            Some(Paged::Moving(position)) => {
                if let Some(action) = on_page {
                    self.perform(action, item, &scope, &[Value::Double(position), Value::Bool(false)]);
                }
            }
            None => {}
        }
        self.publish(Some(item), false, false);
        self.load_more(Some(item));
        self.recheck();
        if self.drawing.as_ref().is_some_and(|d| d.2.short_of_rows(item)) {
            self.relayout = true;
        }
        self.drag_scrolled(id, at, rest);
        true
    }

    fn value_of_page(&mut self, pager: u32, page: i64) -> Option<Value> {
        let View { logic, document, slots, machine, work, items, .. } = self;
        if items.page_of(pager).is_none() {
            return Some(Value::Int(page));
        }
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        items.key_of_page(&mut cx, pager, page as u64)
    }

    fn drag_scrolled(&mut self, id: u64, at: f64, rest: f64) {
        if let Some(d) = self.drag.as_deref_mut() {
            d.scrolled(id, (at - rest).abs() < 0.5);
        }
    }
}
