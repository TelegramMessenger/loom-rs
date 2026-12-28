use std::rc::Rc;

use crate::{BinaryOp, Builtin, EachOp, UnaryOp, Value};

pub const CALL_DEPTH_LIMIT: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Instr {
    Push(Value),
    Slot(i32),
    Local(i32),
    Field(Rc<str>),
    Index,
    Unary(UnaryOp),
    Binary(BinaryOp),
    Jump(i32),
    JumpIfFalse(i32),
    Call(Builtin, u8),
    Concat(u16),
    MakeList(u16),
    MakeRecord(Rc<[Rc<str>]>),
    Host(i32, u8),
    Apply(i32, u8),
    Each(EachOp, i32, u8),
    Frame(u8),
    Store(u8),
    LocalField(i32, Rc<str>),
    LocalIndex(i32, i32),
    Lifted(i32, i32),
    PageSlot(i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Deps {
    One(usize),
    Several(Box<[usize]>),
}

impl Deps {
    fn of(code: &[Instr]) -> Deps {
        let mut slots = code.iter().filter_map(|i| if let Instr::Slot(s) = i { Some(*s as usize) } else { None });
        let Some(first) = slots.next() else { return Deps::Several(Box::default()) };
        let mut all = Vec::new();
        for slot in slots.filter(|&slot| slot != first) {
            insert(&mut all, slot);
        }
        if all.is_empty() {
            return Deps::One(first);
        }
        insert(&mut all, first);
        Deps::Several(all.into())
    }
}

impl From<Vec<usize>> for Deps {
    fn from(all: Vec<usize>) -> Deps {
        if let [one] = all[..] { Deps::One(one) } else { Deps::Several(all.into()) }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expr {
    pub code: Vec<Instr>,
    deps: Deps,
    uses_locals: bool,
    calls: bool,
    reads_page: bool,
}

fn insert(set: &mut Vec<usize>, slot: usize) {
    if let Err(at) = set.binary_search(&slot) {
        set.insert(at, slot);
    }
}

fn union(set: &mut Vec<usize>, other: &[usize]) {
    for &slot in other {
        insert(set, slot);
    }
}

impl Expr {
    pub fn new(code: Vec<Instr>) -> Expr {
        let mut uses_locals = false;
        let mut calls = false;
        let mut reads_page = false;
        for i in &code {
            match i {
                Instr::Local(_) | Instr::LocalField(..) | Instr::LocalIndex(..) | Instr::Lifted(..) => {
                    uses_locals = true
                }
                Instr::Apply(..) | Instr::Each(..) => calls = true,
                Instr::PageSlot(_) => reads_page = true,
                _ => {}
            }
        }
        Expr { deps: Deps::of(&code), code, uses_locals, calls, reads_page }
    }

    pub(crate) fn is_flat(&self) -> bool {
        !self.uses_locals && !self.calls && !self.reads_page
    }

    pub fn deps(&self) -> &[usize] {
        match &self.deps {
            Deps::One(slot) => std::slice::from_ref(slot),
            Deps::Several(slots) => slots,
        }
    }

    pub fn uses_locals(&self) -> bool {
        self.uses_locals
    }

    pub fn reads_page(&self) -> bool {
        self.reads_page
    }

    pub fn reads_lifted(&self) -> bool {
        self.code.iter().any(|i| matches!(i, Instr::Lifted(..)))
    }

    pub fn reads(&self, local: usize) -> bool {
        let local = local as i32;
        self.calls
            || self.code.iter().any(|i| match i {
                Instr::Local(l) | Instr::LocalField(l, _) => *l == local,
                Instr::LocalIndex(a, b) => *a == local || *b == local,
                Instr::Lifted(index, _) => local <= *index,
                _ => false,
            })
    }

    pub fn lowest_local(&self) -> usize {
        let mut low = usize::MAX;
        for i in &self.code {
            if let Instr::Local(l) | Instr::LocalField(l, _) | Instr::LocalIndex(l, _) = i {
                low = low.min(*l as usize);
            }
            if let Instr::Lifted(..) = i {
                low = 0;
            }
        }
        low
    }

    fn callees(&self) -> Vec<(usize, Option<usize>)> {
        let mut out = Vec::new();
        for i in &self.code {
            match i {
                Instr::Apply(f, _) => out.push((*f as usize, None)),
                Instr::Each(_, f, base) => out.push((*f as usize, Some(*base as usize))),
                _ => {}
            }
        }
        out
    }

    pub fn link(exprs: &mut [Expr]) {
        let callers: Vec<usize> = (0..exprs.len()).filter(|&i| exprs[i].calls).collect();
        if callers.is_empty() {
            return;
        }
        let count = exprs.len();
        let edges: Vec<Vec<(usize, Option<usize>)>> =
            callers.iter().map(|&i| exprs[i].callees().into_iter().filter(|(f, _)| *f < count).collect()).collect();
        let mut low: Vec<Option<usize>> = vec![None; count];
        let lowest =
            |exprs: &[Expr], low: &[Option<usize>], i: usize| low[i].unwrap_or_else(|| exprs[i].lowest_local());
        for _ in 0..=CALL_DEPTH_LIMIT {
            let mut changed = false;
            for (n, &i) in callers.iter().enumerate() {
                let mut deps = exprs[i].deps().to_vec();
                let mut l = lowest(exprs, &low, i);
                let reads_page = exprs[i].reads_page || edges[n].iter().any(|&(f, _)| exprs[f].reads_page);
                for &(f, base) in &edges[n] {
                    union(&mut deps, exprs[f].deps());
                    let callee = lowest(exprs, &low, f);
                    if let Some(base) = base
                        && callee < base
                    {
                        l = l.min(callee);
                    }
                }
                if deps != exprs[i].deps() || l != lowest(exprs, &low, i) || reads_page != exprs[i].reads_page {
                    exprs[i].deps = deps.into();
                    exprs[i].reads_page = reads_page;
                    low[i] = Some(l);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        for &i in &callers {
            if lowest(exprs, &low, i) != usize::MAX {
                exprs[i].uses_locals = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_expression_knows_each_slot_that_it_reads_once_and_in_order() {
        let deps = |slots: &[i32]| Expr::new(slots.iter().map(|&s| Instr::Slot(s)).collect()).deps().to_vec();
        assert_eq!(deps(&[]), []);
        assert_eq!(deps(&[3, 3]), [3]);
        assert_eq!(deps(&[3, 1, 3, 2, 1]), [1, 2, 3]);
    }

    #[test]
    fn a_call_reads_what_it_calls() {
        let mut exprs = [
            Expr::new(vec![Instr::Slot(4)]),
            Expr::new(vec![Instr::Apply(0, 0)]),
            Expr::new(vec![Instr::Slot(1), Instr::Apply(1, 0)]),
        ];
        Expr::link(&mut exprs);
        assert_eq!((exprs[1].deps(), exprs[2].deps()), (&[4][..], &[1, 4][..]));
        assert_eq!(exprs[1].deps, Deps::One(4));
    }
}
