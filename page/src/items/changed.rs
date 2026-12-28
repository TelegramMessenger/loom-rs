use std::collections::BTreeMap;

use super::{Plan, Plans, Prop, slot_bit};
use crate::{Document, Expr};

pub const ENVIRONMENT: u64 = 1 << 63;
pub(super) const LATE: u64 = 1 << FIRST_LATE;
const FIRST_LATE: usize = 62;

#[derive(Clone, Default)]
pub struct Changed {
    bits: u64,
    late: Vec<u32>,
}

impl Changed {
    pub fn environment() -> Changed {
        Changed { bits: ENVIRONMENT, late: Vec::new() }
    }

    pub fn is_nothing(&self) -> bool {
        self.bits == 0
    }

    pub fn note(&mut self, slot: usize) {
        self.bits |= slot_bit(slot);
        if slot >= FIRST_LATE
            && let Err(at) = self.late.binary_search(&(slot as u32))
        {
            self.late.insert(at, slot as u32);
        }
    }

    pub fn note_environment(&mut self) {
        self.bits |= ENVIRONMENT;
    }

    pub fn add(&mut self, other: &Changed) {
        self.bits |= other.bits;
        if self.late.is_empty() {
            self.late.extend_from_slice(&other.late);
        } else if !other.late.is_empty() {
            self.late.extend_from_slice(&other.late);
            self.late.sort_unstable();
            self.late.dedup();
        }
    }

    pub(super) fn bits(&self) -> u64 {
        self.bits
    }

    pub(super) fn late(&self) -> &[u32] {
        &self.late
    }

    pub(super) fn of(bits: u64, late: Vec<u32>) -> Changed {
        Changed { bits, late }
    }

    #[inline(always)]
    fn touches(&self, mask: u64, has_late: impl FnOnce(&[u32]) -> bool) -> bool {
        let both = mask & self.bits;
        both != 0 && (both != LATE || has_late(&self.late))
    }

    #[inline(always)]
    pub(super) fn touches_expr(&self, mask: u64, exprs: &[Expr], x: u32) -> bool {
        self.touches(mask, |late| late.iter().any(|&slot| exprs[x as usize].deps().contains(&(slot as usize))))
    }

    #[inline(always)]
    pub(super) fn touches_prop(&self, document: &Document, p: Prop) -> bool {
        self.touches(p.mask, |late| match document.exprs.get(p.expr as usize) {
            Some(expr) => late.iter().any(|&slot| expr.deps().contains(&(slot as usize))),
            None => late.binary_search(&p.slot).is_ok(),
        })
    }

    pub(super) fn touches_known(&self, mask: u64, known: &[u32]) -> bool {
        self.touches(mask, |late| late.iter().any(|slot| known.binary_search(slot).is_ok()))
    }
}

impl FromIterator<u32> for Changed {
    fn from_iter<I: IntoIterator<Item = u32>>(slots: I) -> Changed {
        let mut changed = Changed::default();
        for slot in slots {
            changed.bits |= slot_bit(slot as usize);
            if slot as usize >= FIRST_LATE {
                changed.late.push(slot);
            }
        }
        changed.late.sort_unstable();
        changed.late.dedup();
        changed
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Of {
    Inside,
    Fixing,
    Heading,
}

type Sets = BTreeMap<(u32, Of), Vec<u32>>;

#[derive(Default)]
pub(super) struct Late(Option<Box<Sets>>);

impl Late {
    fn sets(&mut self) -> &mut Sets {
        self.0.get_or_insert_default()
    }

    fn of(&self, node: u32, of: Of) -> Option<&Vec<u32>> {
        self.0.as_ref()?.get(&(node, of))
    }

    pub fn add(&mut self, node: usize, of: Of, slots: impl IntoIterator<Item = usize>) {
        let mut slots = slots.into_iter().filter(|&slot| slot >= FIRST_LATE).map(|slot| slot as u32).peekable();
        if slots.peek().is_some() {
            self.sets().entry((node as u32, of)).or_default().extend(slots);
        }
    }

    pub fn gather(&mut self, document: &Document, order: &[usize], nodes: &[Plan], props: &[Prop]) {
        if nodes.iter().all(|plan| plan.below() & LATE == 0) {
            return;
        }
        for &n in order.iter().rev() {
            let key = document.exprs.get(nodes[n].key as usize).filter(|_| nodes[n].key_mask & LATE != 0);
            let mut slots: Vec<u32> = late_of(key).collect();
            for &c in &document.nodes[n].children {
                let child = &nodes[c as usize];
                for p in &props[child.first as usize..][..child.count as usize] {
                    if p.mask & LATE != 0 {
                        let expr = document.exprs.get(p.expr as usize);
                        slots.extend(late_of(expr).chain(expr.is_none().then_some(p.slot)));
                    }
                }
                slots.extend(self.of(c as u32, Of::Inside).into_iter().flatten());
            }
            if !slots.is_empty() {
                slots.sort_unstable();
                slots.dedup();
                self.sets().insert((n as u32, Of::Inside), slots);
            }
        }
    }

    pub fn sort(&mut self) {
        for slots in self.0.iter_mut().flat_map(|sets| sets.values_mut()) {
            slots.sort_unstable();
            slots.dedup();
        }
    }
}

fn late_of(expr: Option<&Expr>) -> impl Iterator<Item = u32> {
    let deps = expr.map_or(&[][..], Expr::deps);
    deps.iter().filter(|&&slot| slot >= FIRST_LATE).map(|&slot| slot as u32)
}

impl Plans {
    #[inline(always)]
    pub(super) fn is_touched_below(&self, document: &Document, node: usize, changed: &Changed) -> bool {
        let plan = &self.nodes[node];
        let both = plan.below() & changed.bits;
        both != 0
            && (both != LATE
                || self.is_touched(node, Of::Inside, plan.inner, changed)
                || self.props[plan.first as usize..][..plan.count as usize]
                    .iter()
                    .any(|&p| changed.touches_prop(document, p)))
    }

    #[inline(always)]
    pub(super) fn is_touched(&self, node: usize, of: Of, mask: u64, changed: &Changed) -> bool {
        mask == u64::MAX && !changed.is_nothing()
            || changed.touches(mask, |late| {
                let known = self.late.of(node as u32, of);
                known.is_some_and(|known| late.iter().any(|slot| known.binary_search(slot).is_ok()))
            })
    }
}
