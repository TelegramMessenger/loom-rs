use super::View;
use super::focus::{Spot, WHOLE};
use super::spoken::{Facts, MENU, PRESS};
use crate::document::PropKey;
use crate::drawing::{Content, ControlKind};
use crate::pointer::Run;
use crate::value::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Press,
    Menu,
    Show,
    Other(u32),
}

impl View {
    pub fn act(&mut self, id: u64, part: u32, act: Act) {
        let speech = self.speech.as_ref();
        let said = speech.and_then(|s| s.entries().iter().find(|s| s.id == id && s.part == part));
        let Some(said) = said else { return };
        let (spot, flags) = (Spot { item: said.item, id, part }, said.flags);
        if self.position(spot).is_none() {
            return;
        }
        match act {
            Act::Press if flags & PRESS != 0 => self.press_for_reader(spot),
            Act::Menu if flags & MENU != 0 => _ = self.open_menu(spot, false),
            Act::Show => self.show(spot, true),
            Act::Other(index) if (index as usize) < said.actions.len() => self.run_named(spot, index as usize),
            _ => {}
        }
    }

    fn press_for_reader(&mut self, spot: Spot) {
        let Some(look) = self.drawing.as_ref().and_then(|d| d.0.look_of(spot.item)) else { return };
        let control = match &look.content {
            Content::Control(c) => Some((c.kind, c.value)),
            _ => None,
        };
        if spot.part != WHOLE {
            match control {
                Some(_) => _ = self.changed(spot.id, Value::Int(i64::from(spot.part)), true),
                None => self.press(spot),
            }
            return;
        }
        let Some(action) = self.prop_action(spot.item, PropKey::OnAccessibilityPress) else {
            return self.press(spot);
        };
        if let Some((kind, value)) = control
            && kind.flips()
            && (kind != ControlKind::RadioButton || value == 0.0)
            && let Some(slot) = self.binding(spot.item)
        {
            let on = Value::Bool(value == 0.0);
            if self.set(slot, on.clone())
                && let Some(action) = self.prop_action(spot.item, PropKey::OnChange)
            {
                self.run_one(Run { action, item: spot.item, args: vec![on], scope: None });
            }
        }
        self.run_one(Run { action, item: spot.item, args: Vec::new(), scope: None });
    }

    fn run_named(&mut self, spot: Spot, index: usize) {
        let facts = Facts::of(&self.document, &self.items, spot.item);
        if let Some((at, _)) = facts.actions().nth(index) {
            if let Some(action) = self.prop_action(spot.item, PropKey::OnAccessibilityAction) {
                self.run_one(Run { action, item: spot.item, args: vec![Value::Int(at as i64)], scope: None });
            }
            return;
        }
        let index = index - facts.actions().count();
        let look = self.drawing.as_ref().and_then(|d| d.0.look_of(spot.item));
        if let Some(id) = look.and_then(|l| l.swipes().nth(index)).map(|a| a.id.clone()) {
            _ = self.changed(spot.id, Value::String(id), true);
            return;
        }
        let swipes = look.map_or(0, |l| l.swipes().count());
        self.move_spoken_row(spot, index - swipes);
    }
}
