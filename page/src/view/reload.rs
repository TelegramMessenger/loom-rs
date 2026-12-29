use std::collections::VecDeque;
use std::mem;
use std::sync::Arc;

use super::actions::cancel_calls;
use super::drag::Drag;
use super::state::same;
use super::{Event, LENGTH_SLOT, Logic, Place, SCALE_SLOT, View};
use crate::host::Host;
use crate::items::Items;
use crate::layout::Aim;
use crate::motion::Plays;
use crate::time::is_handle;
use crate::{Document, PropKey, Value};

fn is_alike(a: &Value, b: &Value) -> bool {
    let is_number = |v: &Value| matches!(v, Value::Int(_) | Value::Double(_));
    let is_list = |v: &Value| matches!(v, Value::List(_) | Value::LongList(_));
    a.is_null()
        || b.is_null()
        || is_number(a) && is_number(b)
        || is_list(a) && is_list(b)
        || mem::discriminant(a) == mem::discriminant(b)
}

impl View {
    pub fn reload(&mut self, logic: Arc<Logic>, document: Document, host: Box<dyn Host>) {
        self.report_states();
        let (slots, given): (Vec<Value>, Vec<bool>) = self.slots_for(&document).into_iter().unzip();
        let mut items = Items::numbered(self.items.take_numbers());
        if self.drawing.is_some() {
            items.defer();
        }
        if self.items.stops() {
            items.stop_at_mistakes();
        }
        let mut view = View::open(logic, document, host, items, slots);
        view.clock.number_after(&self.clock);
        view.watch_as(self.watch.take());
        view.events = self.last_events(view.document.functions.len() as u32);
        if let Some(id) = self.drag.as_deref().and_then(Drag::gliding) {
            view.events.push_back(Event::Glide { id, speed: 0.0, until: 0.0 });
        }
        if let Some(drawing) = &mut self.drawing {
            view.set_theme(mem::take(&mut drawing.1));
            if drawing.2.moves_at_once() {
                view.hide();
            }
            view.relayout = true;
            if let Some(new) = &mut view.drawing {
                new.2.follow_largest(&drawing.2);
            }
        }
        if let Some((width, height, scale)) = self.size {
            view.resize(width, height, scale);
        }
        view.plays = Plays::Nothing;
        view.pointing.keep_as(&self.pointing);
        view.requests = self.resting();
        view.focus.wanted = self.keep_focus();
        view.begin_as(self.start.take(), &given);
        *self = view;
    }

    fn resting(&self) -> Vec<(Place, Aim, bool)> {
        let Some(drawing) = &self.drawing else { return Vec::new() };
        let mut out = Vec::new();
        for (item, order, aim) in drawing.2.resting() {
            let place = match self.items.value_of(&self.document, item, PropKey::Id).map(|v| v.text()) {
                Some(id) if !id.is_empty() => Place::Named(id.into()),
                _ => Place::Ordered(order),
            };
            out.push((place, aim, false));
        }
        out
    }

    fn slots_for(&self, document: &Document) -> Vec<(Value, bool)> {
        let kept = |name: &str, first: &Value| {
            if name == SCALE_SLOT || name.starts_with(LENGTH_SLOT) {
                return None;
            }
            let slot = self.slot(name)?;
            let value = &self.slots[slot];
            let was_changed = !same(self.first_value(slot), value);
            let was_given = self.start.as_ref().is_some_and(|s| s.has(slot));
            ((was_changed || was_given) && is_alike(value, first) && !is_handle(value)).then(|| value.clone())
        };
        let states = document.state.iter();
        states
            .map(|s| match kept(&s.name, &s.initial) {
                Some(value) => (value, true),
                None => (s.initial.clone(), false),
            })
            .collect()
    }

    fn last_events(&mut self, functions: u32) -> VecDeque<Event> {
        let waiting: Vec<u64> = self.awaits.waiting.iter().map(|w| w.id).collect();
        for id in waiting {
            cancel_calls(&mut self.awaits, &mut self.clock, &mut self.events, id, &mut self.cancelled);
        }
        let mut events = mem::take(&mut self.events);
        events.retain_mut(|event| match event {
            Event::Call { function, .. }
            | Event::Await { function, .. }
            | Event::Cancel { function, .. }
            | Event::Failed { function, .. } => {
                *function = function.saturating_add(functions);
                true
            }
            Event::Named { .. } | Event::State { .. } | Event::Glide { .. } => true,
            Event::Scroll { .. } | Event::Focus { .. } | Event::Choose { .. } => false,
        });
        events
    }
}
