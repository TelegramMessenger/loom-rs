use std::collections::HashSet;

use super::super::checked::*;
use super::super::mistake::Mistake;
use super::super::place::Place;
use super::super::syntax::{self as tree, Member, Name};
use super::walk::{Id, Walk};
use super::world::quoted;
use super::{Checker, Item};

const NEVER_FIRST: EnvironmentName = EnvironmentName::Own("reducedMotion");

pub enum Read {
    Local(LocalId),
    Constant(usize),
    Environment(EnvironmentName),
}

type Reads = Vec<(Read, Option<usize>)>;

impl<'a> Checker<'a> {
    pub fn first_values(&mut self) {
        for id in 0..self.world.components.len() {
            for (member, one) in self.world.components[id].tree.members.iter().enumerate() {
                if let Member::State(state) = one {
                    self.first_value(id, member, state);
                }
            }
        }
    }

    fn first_value(&mut self, id: usize, member: usize, state: &'a tree::State) {
        let Some(own) = self.members[id].of[member] else { return };
        let Some(finished) = &self.finished[id] else { return };
        let Some(made) = finished.component.states.iter().find(|state| state.local == own) else { return };
        let reads = self.reads(&made.first);
        let never_first = self.environment_in(&reads, |name| name == NEVER_FIRST, &mut HashSet::new()).is_some();
        let place = state.first.place;
        let shown = quoted(&state.name.text);
        for (read, function) in reads {
            let local = match read {
                Read::Environment(name) => {
                    if !state.once {
                        let name = self.environment_told(name);
                        self.not_once(state, &name, function, never_first, place);
                        return;
                    }
                    continue;
                }
                Read::Constant(constant) => {
                    if !state.once && self.follows_the_environment(constant) {
                        let name = self.world.constants[constant].name.text.clone();
                        self.not_once(state, &name, function, never_first, place);
                        return;
                    }
                    continue;
                }
                Read::Local(local) => local,
            };
            let Some((position, name)) = self.standing(id, local) else { continue };
            let by = |checker: &Self| {
                function.map(|function| format!("`{}()`", checker.world.functions[function].tree.name.text))
            };
            let Some(position) = position else {
                if !state.once {
                    self.not_once(state, &name, function, never_first, place);
                    return;
                }
                continue;
            };
            let first = match &self.world.components[id].tree.members[position] {
                Member::State(read) if read.source.is_some() => {
                    let message = match by(self) {
                        Some(by) => format!(
                            "{by} reads {0}, and {0} has only its first value here, and not yet the one from its source",
                            quoted(&name)
                        ),
                        None => {
                            format!(
                                "{} has only its first value here, and not yet the one from its source",
                                quoted(&name)
                            )
                        }
                    };
                    Some((message, format!("Set {shown} in `on change(of: {name})`")))
                }
                Member::State(_) if position < member => None,
                Member::State(_) => {
                    let subject = by(self).map_or_else(String::new, |by| format!("{by} reads {}, and ", quoted(&name)));
                    let message = if position == member {
                        format!("{subject}{shown} has no value yet when it gets its first one")
                    } else {
                        format!("{subject}{} has no value yet when {shown} gets its first one", quoted(&name))
                    };
                    let help = if position == member {
                        "Start it with a value that stands on its own".to_owned()
                    } else {
                        format!("Put {} above {shown}", quoted(&name))
                    };
                    Some((message, help))
                }
                _ => {
                    let subject = by(self).map_or_else(String::new, |by| format!("{by} reads {}, and ", quoted(&name)));
                    let message = format!("{subject}{} is worked out after the first values", quoted(&name));
                    Some((message, format!("Write in {shown} what {} is made of", quoted(&name))))
                }
            };
            if let Some((message, help)) = first {
                self.error(place, message, help);
                return;
            }
            if !state.once {
                self.not_once(state, &name, function, never_first, place);
                return;
            }
        }
    }

    fn environment_in(
        &self,
        reads: &Reads,
        is_wanted: fn(EnvironmentName) -> bool,
        seen: &mut HashSet<usize>,
    ) -> Option<EnvironmentName> {
        reads.iter().find_map(|(read, _)| match read {
            Read::Environment(name) => Some(*name).filter(|name| is_wanted(*name)),
            Read::Constant(id) if seen.insert(*id) => {
                self.environment_in(&self.reads(self.constants[*id].as_ref()?), is_wanted, seen)
            }
            Read::Constant(_) | Read::Local(_) => None,
        })
    }

    fn follows_the_environment(&self, constant: usize) -> bool {
        let Some(value) = &self.constants[constant] else { return false };
        self.environment_in(&self.reads(value), |_| true, &mut HashSet::from([constant])).is_some()
    }

    fn environment_told(&self, name: EnvironmentName) -> String {
        match name {
            EnvironmentName::Own(name) => format!("env.{name}"),
            EnvironmentName::Declared(id) => format!("env.{}", self.world.environments[id.0 as usize].tree.name.text),
        }
    }

    pub fn stands_alone(&mut self, name: &Name, default: &Expr) {
        if let Some(read) = self.known_later(default) {
            let message = format!("The default of `env.{}` can't use {}", name.text, quoted(&read));
            let help = "It is worked out before the page opens. Write a value that stands on its own";
            self.error(default.place, message, help);
        }
    }

    fn known_later(&self, value: &Expr) -> Option<String> {
        let (mut seen, mut open) = (HashSet::new(), Vec::new());
        let mut found = self.read_later(&mut |walk| walk.expr(&mut value.clone()), &mut open);
        while let (None, Some(item)) = (&found, open.pop()) {
            if !seen.insert(item) {
                continue;
            }
            found = match item {
                Item::Function(id) => self.functions[id].as_ref().and_then(|function| {
                    self.read_later(&mut |walk| walk.function(&mut (**function).clone()), &mut open)
                }),
                Item::Constant(id) => self.constants[id]
                    .as_ref()
                    .and_then(|value| self.read_later(&mut |walk| walk.expr(&mut value.clone()), &mut open)),
                Item::Default(..) | Item::Member(..) => None,
            };
        }
        found
    }

    fn read_later(&self, walk: &mut dyn FnMut(&mut Walk), open: &mut Vec<Item>) -> Option<String> {
        let mut found = None;
        walk(&mut Walk(&mut |id| match id {
            Id::Environment(name) => found = Some(self.environment_told(*name)),
            Id::Extern(id) => {
                let one = &self.world.externs[id.0 as usize];
                let library = one.library.map(|library| format!("{library}.")).unwrap_or_default();
                found = Some(format!("{library}{}()", one.name.text));
            }
            Id::AppText(_) => found = Some("l10n()".to_owned()),
            Id::Function(id) => open.push(Item::Function(id.0 as usize)),
            Id::Constant(id) => open.push(Item::Constant(id.0 as usize)),
            _ => {}
        }));
        found
    }

    fn not_once(&mut self, state: &tree::State, name: &str, function: Option<usize>, never_first: bool, place: Place) {
        let shown = quoted(&state.name.text);
        let source = self.written(place).trim();
        let is_short = source.len() <= 40 && !source.contains('\n');
        let source = if is_short { source } else { "…" };
        let help = match (never_first, state.source.is_some()) {
            (true, true) => "Start it with a value that stands on its own".to_owned(),
            (false, true) => format!("Write `once({source})`"),
            (true, false) => "Write `let` if it should follow, or read `env.reducedMotion` where you use it".to_owned(),
            (false, false) => format!("Write `let` if it should follow, or `once({source})` if it shouldn't"),
        };
        let message = match function {
            Some(function) => {
                let by = &self.world.functions[function].tree.name.text;
                format!("{shown} starts from {}, which `{by}()` reads, and doesn't change when {0} does", quoted(name))
            }
            None => format!("{shown} starts from {0}, and doesn't change when {0} does", quoted(name)),
        };
        self.fail(Mistake::error(place, message).help(help));
    }

    fn standing(&self, id: usize, local: LocalId) -> Option<(Option<usize>, String)> {
        let members = &self.members[id];
        let name = || self.of_local(local).name.clone();
        if members.parameters.contains(&local) {
            return Some((None, name()));
        }
        members.of.iter().position(|of| *of == Some(local)).map(|position| (Some(position), name()))
    }

    pub fn reads(&self, first: &Expr) -> Reads {
        let mut reads = Reads::new();
        let mut called: Vec<usize> = Vec::new();
        let mut seen = HashSet::new();
        self.read_in(&mut |walk| walk.expr(&mut first.clone()), None, &mut reads, &mut called);
        while let Some(id) = called.pop() {
            if !seen.insert(id) {
                continue;
            }
            if let Some(function) = &self.functions[id] {
                self.read_in(&mut |walk| walk.function(&mut (**function).clone()), Some(id), &mut reads, &mut called);
            }
        }
        reads
    }

    fn read_in(
        &self,
        walk: &mut dyn FnMut(&mut Walk),
        function: Option<usize>,
        reads: &mut Reads,
        called: &mut Vec<usize>,
    ) {
        walk(&mut Walk(&mut |id| match id {
            Id::Local(id) => reads.push((Read::Local(*id), function)),
            Id::Constant(id) => reads.push((Read::Constant(id.0 as usize), function)),
            Id::Environment(name) => reads.push((Read::Environment(*name), function)),
            Id::Function(id) => called.push(id.0 as usize),
            _ => {}
        }));
    }
}
