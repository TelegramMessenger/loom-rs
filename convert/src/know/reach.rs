use std::collections::{BTreeMap, BTreeSet};

use super::Know;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner {
    #[default]
    Nobody,
    Page(usize),
    Component(usize, String),
    Function(usize, String),
    Handler(usize, String),
    State(usize, String),
}

impl Owner {
    pub fn file(&self) -> Option<usize> {
        match self {
            Owner::Nobody => None,
            Owner::Page(file)
            | Owner::Component(file, _)
            | Owner::Function(file, _)
            | Owner::Handler(file, _)
            | Owner::State(file, _) => Some(*file),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Reach {
    pub reads: BTreeSet<usize>,
    pub changes: BTreeSet<usize>,
    pub handed: BTreeMap<usize, bool>,
    pub calls: BTreeSet<Owner>,
    pub sends: BTreeSet<String>,
    pub acts: bool,
}

impl Know<'_> {
    pub(super) fn reach(&mut self) -> &mut Reach {
        self.reaches.entry(self.scope.owner.clone()).or_default()
    }

    pub fn reached(&self, owner: &Owner) -> Reach {
        let mut all = Reach::default();
        let mut seen = BTreeSet::new();
        let mut open = vec![owner.clone()];
        while let Some(next) = open.pop() {
            if !seen.insert(next.clone()) {
                continue;
            }
            let Some(reach) = self.reaches.get(&next) else { continue };
            all.reads.extend(&reach.reads);
            all.changes.extend(&reach.changes);
            all.reads.extend(reach.handed.keys());
            all.changes.extend(reach.handed.iter().filter(|(_, is_changed)| **is_changed).map(|(at, _)| at));
            all.sends.extend(reach.sends.iter().cloned());
            all.acts |= reach.acts;
            all.calls.extend(reach.calls.iter().cloned());
            open.extend(reach.calls.iter().filter(|call| !self.is_message(owner, call)).cloned());
        }
        all
    }

    pub fn uses_itself(&self, owner: &Owner, slot: usize) -> bool {
        let mut seen = BTreeSet::new();
        let mut open = vec![owner.clone()];
        while let Some(next) = open.pop() {
            if !seen.insert(next.clone()) {
                continue;
            }
            let Some(reach) = self.reaches.get(&next) else { continue };
            if reach.reads.contains(&slot) || reach.changes.contains(&slot) {
                return true;
            }
            open.extend(reach.calls.iter().filter(|call| !matches!(call, Owner::Component(..))).cloned());
        }
        false
    }

    fn is_message(&self, from: &Owner, call: &Owner) -> bool {
        matches!(from, Owner::Component(..)) && self.is_action(call)
    }

    pub fn is_action(&self, owner: &Owner) -> bool {
        match owner {
            Owner::Handler(..) => true,
            Owner::Function(..) => self.changes_page(owner),
            _ => false,
        }
    }

    fn changes_page(&self, owner: &Owner) -> bool {
        let mut seen = BTreeSet::new();
        let mut open = vec![owner.clone()];
        while let Some(next) = open.pop() {
            if !seen.insert(next.clone()) {
                continue;
            }
            let Some(reach) = self.reaches.get(&next) else { continue };
            if !reach.changes.is_empty() || !reach.sends.is_empty() || matches!(next, Owner::Handler(..)) {
                return true;
            }
            open.extend(reach.calls.iter().cloned());
        }
        false
    }

    pub fn messages(&self, component: &Owner) -> BTreeMap<String, Option<Owner>> {
        let reach = self.reached(component);
        let mut all: BTreeMap<String, Option<Owner>> = BTreeMap::new();
        for call in &reach.calls {
            if self.is_action(call)
                && let Owner::Function(_, name) = call
            {
                all.insert(name.clone(), Some(call.clone()));
            }
        }
        for name in &reach.sends {
            all.entry(name.clone()).or_insert(None);
        }
        all
    }
}
