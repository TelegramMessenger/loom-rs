use std::collections::{HashMap, HashSet};

use super::super::checked::{Expr, Let};
use super::super::mistake::Mistake;
use super::super::syntax::{Member, Name};
use super::Checker;
use super::first::Read;
use super::world::quoted;

enum Walked {
    Open,
    Done,
}

impl<'a> Checker<'a> {
    pub fn lets_in_order(&mut self, id: usize, lets: Vec<(usize, Let)>) -> Vec<Let> {
        let numbers: HashMap<u32, usize> = lets.iter().enumerate().map(|(i, (_, one))| (one.local.0, i)).collect();
        let needs = lets.iter().map(|(_, one)| {
            self.needed(&one.value, |read| match read {
                Read::Local(local) => numbers.get(&local.0).copied(),
                _ => None,
            })
        });
        let needs = needs.collect::<Vec<_>>();
        let members = &self.world.components[id].tree.members;
        let names = lets.iter().map(|(member, _)| match &members[*member] {
            Member::Let(one) => &one.name,
            _ => &self.world.components[id].tree.name,
        });
        let names = names.collect::<Vec<_>>();
        let order = self.in_need(&names, &needs);
        let mut lets: Vec<Option<Let>> = lets.into_iter().map(|(_, one)| Some(one)).collect();
        order.into_iter().filter_map(|i| lets[i].take()).collect()
    }

    pub fn constants_in_circles(&mut self) {
        let needs = self.constants.iter().map(|constant| match constant {
            Some(value) => self.needed(value, |read| match read {
                Read::Constant(id) => Some(id),
                _ => None,
            }),
            None => Vec::new(),
        });
        let needs = needs.collect::<Vec<_>>();
        let names: Vec<&Name> = self.world.constants.iter().map(|constant| &constant.name).collect();
        self.in_need(&names, &needs);
    }

    fn needed(&self, value: &Expr, id: impl Fn(Read) -> Option<usize>) -> Vec<usize> {
        let mut seen = HashSet::new();
        self.reads(value).into_iter().filter_map(|(read, _)| id(read)).filter(|id| seen.insert(*id)).collect()
    }

    fn in_need(&mut self, names: &[&Name], needs: &[Vec<usize>]) -> Vec<usize> {
        let mut walked: Vec<Option<Walked>> = names.iter().map(|_| None).collect();
        let mut order = Vec::with_capacity(names.len());
        for start in 0..names.len() {
            if walked[start].is_some() {
                continue;
            }
            walked[start] = Some(Walked::Open);
            let mut open = vec![(start, 0)];
            while let Some((id, next)) = open.last_mut() {
                let id = *id;
                let Some(need) = needs[id].get(*next).copied() else {
                    walked[id] = Some(Walked::Done);
                    order.push(id);
                    open.pop();
                    continue;
                };
                *next += 1;
                match walked[need] {
                    None => {
                        walked[need] = Some(Walked::Open);
                        open.push((need, 0));
                    }
                    Some(Walked::Open) => self.told_circle(names[id], names[need]),
                    Some(Walked::Done) => {}
                }
            }
        }
        order
    }

    pub fn told_circle(&mut self, name: &Name, other: &Name) {
        let shown = quoted(&name.text);
        let mistake = if name.place == other.place {
            Mistake::error(name.place, format!("{shown} would be worked out from itself"))
        } else {
            let message = format!("{shown} and {} would be worked out from each other", quoted(&other.text));
            Mistake::error(name.place, message).note(other.place, "The other one is here")
        };
        self.fail(mistake);
    }
}
