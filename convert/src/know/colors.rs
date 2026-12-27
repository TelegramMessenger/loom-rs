use super::ty::Ty;
use super::{DeclaredShape, Know, ROUNDS};
use crate::old::tree::{Expr, ExprKind};
use loom_compiler::next::syntax::BinaryOp;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    fits: Option<Ty>,
    is_blank: bool,
    is_other: bool,
}

impl Seen {
    fn add(&mut self, ty: &Ty, want: &Ty) {
        match meant(ty, want) {
            Some(meant) => self.fits = Some(meant),
            None if *want == Ty::optional(Ty::Unknown) => {}
            None if *want == Ty::Unknown && matches!(ty.plain(), Ty::List(_)) => {}
            None => self.is_other = true,
        }
    }

    fn join(&mut self, other: &Seen) {
        self.fits = other.fits.clone().or(self.fits.take());
        self.is_blank |= other.is_blank;
        self.is_other |= other.is_other;
    }

    fn ty(&self, was: &Ty) -> Option<Ty> {
        let meant = self.fits.clone().filter(|_| !self.is_other)?;
        Some(if was.is_optional() || self.is_blank { Ty::optional(meant) } else { meant })
    }
}

pub fn could_mean(ty: &Ty) -> bool {
    match ty.plain() {
        Ty::Text => true,
        Ty::List(of) => matches!(**of, Ty::Text | Ty::Int | Ty::Number),
        _ => false,
    }
}

pub fn meant(ty: &Ty, want: &Ty) -> Option<Ty> {
    match (ty.plain(), want.plain()) {
        (Ty::Text, Ty::Color) => Some(Ty::Color),
        (Ty::List(of), Ty::List(want)) if **of == Ty::Text && want.plain() == &Ty::Color => Some(Ty::list(Ty::Color)),
        (Ty::List(of), Ty::BuiltIn("Point")) if of.is_numeric() => Some(Ty::BuiltIn("Point")),
        _ => None,
    }
}

impl<'a> Know<'a> {
    pub(super) fn find_colors(&mut self) -> bool {
        self.is_coloring = true;
        for slot in &mut self.slots {
            slot.is_other = false;
        }
        for _ in 0..ROUNDS {
            let before: Vec<_> = self.slots.iter().map(|slot| (slot.asks.clone(), slot.is_other)).collect();
            self.walk();
            for slot in &mut self.slots {
                slot.is_other = slot.seen.is_other;
            }
            self.settle();
            if self.slots.iter().map(|slot| (slot.asks.clone(), slot.is_other)).eq(before) {
                break;
            }
        }
        self.is_coloring = false;
        self.color()
    }

    fn color(&mut self) -> bool {
        let mut has_changed = false;
        for id in 0..self.declared.len() {
            if self.spans.contains(&self.twins[id]) || self.is_converted(self.declared[id].file) {
                continue;
            }
            let twin = self.twins[id];
            let DeclaredShape::Record(fields) = &mut self.declared[id].shape else { continue };
            for (name, ty) in fields {
                let key = (twin, name.clone());
                if let Some(meant) = self.fields_seen.get(&key).and_then(|seen| seen.ty(ty)) {
                    let gets_nil = self.gets_nil.contains(&key) && meant == Ty::Color;
                    *ty = if gets_nil { Ty::optional(meant) } else { meant };
                    self.colored.insert((id, name.clone()));
                    has_changed = true;
                }
            }
        }
        for at in 0..self.slots.len() {
            let slot = &self.slots[at];
            let is_told = slot.declared.as_ref().is_some_and(could_mean) && !self.is_converted(slot.file);
            let Some(meant) = slot.seen.ty(&slot.ty).filter(|_| is_told) else { continue };
            let slot = &mut self.slots[at];
            let meant = if slot.gets_nil && meant == Ty::Color { Ty::optional(meant) } else { meant };
            slot.declared = Some(meant.clone());
            slot.ty = meant;
            slot.is_colored = true;
            has_changed = true;
        }
        has_changed
    }

    pub fn is_also_text(&self, e: &Expr) -> bool {
        matches!(self.used(e), Some(super::Use::Slot(at)) if self.slots[*at].seen.is_other)
    }

    pub fn was_color(&self, slot: usize) -> bool {
        self.slots[slot].was.as_ref().is_some_and(|ty| !could_mean(ty))
    }

    pub fn was_nil(&self, e: &Expr) -> bool {
        let Some(super::Use::Slot(at)) = self.used(e) else { return false };
        let slot = &self.slots[*at];
        matches!(e.kind, ExprKind::Name(_))
            && !slot.ty.is_optional()
            && (slot.gets.is_optional() || slot.gets == Ty::Nil)
    }

    pub fn could_be_nil(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Name(_) => match self.used(e) {
                Some(super::Use::Slot(at)) => {
                    let slot = &self.slots[*at];
                    slot.was.as_ref().map_or(slot.gets.is_optional() || slot.gets == Ty::Nil, Ty::is_optional)
                }
                _ => true,
            },
            ExprKind::Field { of, name, .. } => {
                let ty = self.ty(of);
                let is_field = |id: &usize| self.nil_fields.contains(&(*id, name.text.clone()));
                ty.is_optional() || !matches!(ty.plain(), Ty::Declared(id) if !is_field(id))
            }
            _ => true,
        }
    }

    pub(super) fn is_converted(&self, file: usize) -> bool {
        self.project().sources[file].converted.is_some()
    }

    pub(super) fn slot_want(&self, at: usize) -> Ty {
        let slot = &self.slots[at];
        let meant = if self.is_coloring && !slot.is_other { meant(&slot.ty, &slot.asks) } else { None };
        meant.unwrap_or_else(|| slot.ty.clone())
    }

    pub(super) fn see_slot(&mut self, at: usize, want: &Ty) {
        if self.is_coloring && could_mean(&self.slots[at].ty) {
            let ty = self.slots[at].ty.clone();
            let is_blank = std::mem::take(&mut self.is_by_blank);
            self.slots[at].seen.look(&ty, want, is_blank);
        }
    }

    pub(super) fn see_field(&mut self, base: &Ty, name: &str, ty: &Ty, want: &Ty) {
        let Ty::Declared(id) = base.plain() else { return };
        if self.is_coloring && could_mean(ty) {
            let is_blank = std::mem::take(&mut self.is_by_blank);
            self.fields_seen.entry((*id, name.into())).or_default().look(ty, want, is_blank);
        }
    }

    pub(super) fn see_rows(&mut self, list: &Expr, item: usize) {
        let mut seen = self.slots[item].seen.clone();
        seen.is_other |= seen.is_blank;
        seen.fits = seen.fits.map(Ty::list);
        self.see(list, &seen);
    }

    pub(super) fn see_other(&mut self, e: &Expr) {
        self.see(e, &Seen { is_other: true, ..Seen::default() });
    }

    fn see(&mut self, e: &Expr, seen: &Seen) {
        if !self.is_coloring || *seen == Seen::default() {
            return;
        }
        match &e.kind {
            ExprKind::Name(name) => {
                if let Some(super::Use::Slot(at)) = self.lookup(name)
                    && could_mean(&self.slots[at].ty)
                {
                    self.slots[at].seen.join(seen);
                }
            }
            ExprKind::Field { of, name, .. } => {
                if let Ty::Declared(id) = self.ty(of).plain() {
                    self.fields_seen.entry((*id, name.text.clone())).or_default().join(seen);
                }
            }
            ExprKind::Choose(_, a, b) | ExprKind::Binary(BinaryOp::Coalesce | BinaryOp::Or, a, b) => {
                self.see(a, seen);
                self.see(b, seen);
            }
            _ => {}
        }
    }
}

impl Seen {
    fn look(&mut self, ty: &Ty, want: &Ty, is_blank: bool) {
        if is_blank {
            self.is_blank = true;
        } else {
            self.add(ty, want);
        }
    }
}
