use std::collections::{HashMap, HashSet};

use super::super::checked::LocalId;

#[derive(Default)]
pub struct Names<'a> {
    all: HashMap<&'a str, Vec<(LocalId, usize)>>,
    order: Vec<&'a str>,
    base: usize,
    depth: usize,
    pub functions: HashMap<&'a str, usize>,
    pub behind: HashSet<&'a str>,
}

#[derive(Clone, Copy)]
pub struct Mark {
    names: usize,
    depth: usize,
}

impl<'a> Names<'a> {
    pub fn first(&mut self, name: &'a str, id: LocalId) {
        self.all.entry(name).or_default().push((id, 0));
        self.order.push(name);
        self.base = self.order.len();
    }

    pub fn open(&mut self) -> Mark {
        self.depth += 1;
        Mark { names: self.order.len(), depth: self.depth - 1 }
    }

    pub fn close(&mut self, mark: Mark) {
        for name in self.order.drain(mark.names..) {
            if let Some(known) = self.all.get_mut(name) {
                known.pop();
            }
        }
        self.depth = mark.depth;
    }

    pub fn back_to_first(&mut self) {
        self.close(Mark { names: self.base, depth: 0 });
    }

    pub fn add(&mut self, name: &'a str, id: LocalId) -> Option<LocalId> {
        let depth = self.depth;
        let known = self.all.entry(name).or_default();
        let first = known.last().filter(|(_, at)| *at == depth && depth > 0).map(|(id, _)| *id);
        known.push((id, depth));
        self.order.push(name);
        first
    }

    pub fn get(&self, name: &str) -> Option<LocalId> {
        self.all.get(name).and_then(|known| known.last()).map(|(id, _)| *id)
    }

    pub fn nearest(&self) -> Vec<LocalId> {
        let mut seen = HashSet::new();
        self.order.iter().rev().filter(|name| seen.insert(**name)).filter_map(|name| self.get(name)).collect()
    }

    pub fn known(&self) -> impl Iterator<Item = &'a str> {
        self.all.iter().filter(|(_, known)| !known.is_empty()).map(|(name, _)| *name)
    }
}
