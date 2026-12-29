use super::{Published, View};
use crate::Value;
use crate::drawing::Drawing;
use crate::items::Cx;
use crate::layout::Layout;
use crate::look::Theme;
use crate::motion::Plays;

impl View {
    pub fn hide(&mut self) {
        if let Some(drawing) = &mut self.drawing {
            drawing.2.move_at_once();
        }
    }

    pub fn size_changed(&mut self, id: u64) {
        self.sized.push(id);
    }

    pub fn locale(&mut self) {
        self.machine.host().locale();
        if let Some(speech) = &mut self.speech {
            speech.forget_words();
        }
        self.replace_words();
    }

    pub(super) fn replace_words(&mut self) {
        self.remeasure = true;
        self.relabel = true;
        self.asks_again |= self.items.is_failing();
        self.plays = Plays::Nothing;
    }

    pub fn call_again(&mut self) {
        self.relabel = true;
        self.asks_again |= self.items.is_failing();
        self.plays = self.plays.max(Plays::OwnCurves);
    }

    pub fn surround(&mut self, theme: Theme) {
        let Some(old) = self.drawing.as_ref().map(|d| &d.1) else { return self.set_theme(theme) };
        self.reword |= old.wording() != theme.wording();
        self.renew |= old.assets() != theme.assets();
        if !old.looks_like(&theme) {
            self.plays = self.plays.max(Plays::OwnCurves);
            self.recolors = true;
            return self.wear(theme);
        }
        self.take_in(&theme);
        if let Some(drawing) = &mut self.drawing {
            drawing.1 = theme;
        }
    }

    fn take_in(&mut self, theme: &Theme) {
        for (slot, value) in theme.read_by(&self.document) {
            if self.items.built() {
                self.set(slot, value);
            } else {
                self.slots[slot] = value;
            }
        }
        if self.drawing.as_ref().map_or("", |d| d.1.language()) != theme.language() {
            self.machine.host().speak(theme.language());
            if let Some(speech) = &mut self.speech {
                speech.forget_words();
            }
        }
        self.pointing.set_gestures(
            theme.hold_time,
            theme.drag_distance,
            theme.hover_keeps_press,
            theme.hover_includes_parents,
        );
    }

    pub fn set_theme(&mut self, theme: Theme) {
        if self.drawing.is_some() {
            self.plays = Plays::Nothing;
        }
        self.wear(theme);
    }

    fn wear(&mut self, theme: Theme) {
        self.take_in(&theme);
        let reduced = theme.less_motion;
        let halves_up = theme.halves_up;
        let was = self.drawing.as_ref().is_some_and(|d| d.1.less_motion);
        match &mut self.drawing {
            Some(drawing) => {
                drawing.1 = theme;
                self.retheme = true;
            }
            None => {
                let mut layout = Layout::new();
                let mut drawing = Drawing::over(self.logic.moves_rows, self.logic.has_split_rows);
                if let Some((width, height, scale)) = self.size {
                    layout.resize(width, height, scale);
                    drawing.rescale(scale);
                }
                self.drawing = Some(Box::new((drawing, theme, layout)));
                self.items.defer();
                if self.items.built_eagerly() {
                    let View { logic, document, slots, machine, work, items, .. } = self;
                    let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
                    items.build(&mut cx);
                }
            }
        }
        if self.halves_up != halves_up {
            self.halves_up = halves_up;
            if let Some((width, height, scale)) = self.size {
                self.resize(width, height, scale);
            }
        }
        if was != reduced && self.clock.started {
            for source in 0..self.document.sources.len() {
                if self.reduces(source) {
                    self.deliver_to(source, Value::Bool(reduced));
                }
            }
        }
    }

    pub fn resize(&mut self, width: f64, height: f64, scale: f64) {
        self.size = Some((width, height, scale));
        let halves_up = self.halves_up;
        if let Some(slot) = self.scale_slot {
            let scale = if scale > 0.0 && scale.is_finite() { scale } else { 1.0 };
            let built = self.items.built();
            let values = std::iter::once((slot, scale)).chain(
                self.length_slots.iter().map(|&(slot, points)| (slot, crate::layout::whole(points, scale, halves_up))),
            );
            for (slot, value) in values.collect::<Vec<_>>() {
                if built {
                    self.set(slot, Value::Double(value));
                } else {
                    self.slots[slot] = Value::Double(value);
                }
            }
            if !built && self.has_begun() {
                self.build_items_now();
            }
        }
        if let Some(drawing) = &mut self.drawing {
            drawing.0.round_halves(halves_up);
            self.retheme |= drawing.0.rescale(scale);
            if drawing.2.round_halves(halves_up) {
                self.relayout = true;
                self.plays = Plays::Nothing;
                self.retheme = true;
            }
        }
        if let Some(drawing) = &mut self.drawing
            && drawing.2.resize(width, height, scale)
        {
            self.lay_out_at_once();
        }
    }

    pub fn set_largest(&mut self, width: f64, height: f64) -> bool {
        let changed = self.drawing.as_mut().is_some_and(|drawing| drawing.2.set_largest(width, height));
        if changed {
            self.lay_out_at_once();
        }
        changed
    }

    fn lay_out_at_once(&mut self) {
        self.relayout = true;
        self.plays = Plays::Nothing;
        self.published.iter_mut().for_each(Published::settle);
    }
}
