use super::{Published, View};
use crate::Value;
use crate::drawing::Drawing;
use crate::items::Cx;
use crate::layout::Layout;
use crate::look::Theme;

impl View {
    pub fn size_changed(&mut self, id: u64) {
        self.sized.push(id);
    }

    pub fn locale(&mut self) {
        self.machine.host().locale();
        if let Some(speech) = &mut self.speech {
            speech.forget_words();
        }
        self.call_again();
    }

    pub fn call_again(&mut self) {
        self.relabel = true;
        self.still = true;
    }

    pub fn set_theme(&mut self, theme: Theme) {
        if let Some(slot) = self.direction_slot
            && (theme.right_to_left || matches!(self.slots[slot], Value::Bool(true)))
        {
            if self.items.built() {
                self.set(slot, Value::Bool(theme.right_to_left));
            } else {
                self.slots[slot] = Value::Bool(theme.right_to_left);
            }
        }
        self.pointing.set_gestures(
            theme.hold_time,
            theme.drag_distance,
            theme.hover_keeps_press,
            theme.hover_includes_parents,
        );
        let reduced = theme.less_motion;
        let halves_up = theme.halves_up;
        let was = self.drawing.as_ref().is_some_and(|d| d.1.less_motion);
        match &mut self.drawing {
            Some(drawing) => {
                drawing.1 = theme;
                self.retheme = true;
                self.still = true;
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
                self.still = true;
                self.retheme = true;
            }
        }
        if let Some(drawing) = &mut self.drawing
            && drawing.2.resize(width, height, scale)
        {
            self.relayout = true;
            self.still = true;
            self.published.iter_mut().for_each(Published::settle);
        }
    }
}
