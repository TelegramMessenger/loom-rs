use super::super::checked::*;
use super::super::mistake::Mistake;
use super::super::place::Place;
use super::super::syntax::{self as tree, Name};
use super::super::table;
use super::super::types::Ties;
use super::Checker;
use super::call::{Arg, Candidate, Takes};
use super::view::Root;
use super::world::quoted;

const MODIFIER: &str = "environment";

impl<'a> Checker<'a> {
    pub fn surroundings(
        &mut self,
        call: &'a tree::ViewCall,
        roots: &[Root],
        others: &mut Vec<&'a tree::Modifier>,
    ) -> Vec<Modifier> {
        let all: Vec<&'a tree::Modifier> = others.extract_if(.., |one| one.name.text == MODIFIER).collect();
        self.asked_modifier(roots, &all);
        if let [first, second, ..] = all.as_slice() {
            let twice = Mistake::error(second.name.place, "`.environment` stands here twice");
            let twice = twice.help("Write one, with all the values: `.environment(a: 1, b: 2)`");
            self.fail(twice.note(first.name.place, "The first is here"));
        }
        let is_component = table::view(&call.name.text).is_none() || call.library.is_some();
        let is_read = is_component || call.block.is_some();
        all.into_iter().filter_map(|modifier| self.surrounding(&call.name, modifier, is_read)).collect()
    }

    fn surrounding(&mut self, view: &Name, modifier: &'a tree::Modifier, is_read: bool) -> Option<Modifier> {
        let place = modifier.name.place;
        if let Some(block) = &modifier.block {
            let help = "Write `.environment(…)`, and the views in the block of the view";
            self.error(block.place, "`.environment` takes no block", help);
            self.asked_inside(&modifier.arguments, Some(block));
            return None;
        }
        let args = Arg::all(&modifier.arguments);
        let mut is_known = true;
        for label in args.iter().filter_map(|arg| arg.label) {
            is_known &= self.is_set_here(label);
        }
        if !is_known && self.ask.is_none() {
            return None;
        }
        let scope = &self.world.scopes[self.file as usize];
        let mut ids: Vec<usize> = scope.environment.values().copied().collect();
        ids.sort_unstable();
        if ids.is_empty() && !args.is_empty() && self.ask.is_none() {
            let help = "Declare one at the top of the file: `environment gap: number = 4`";
            self.error(place, "`.environment` sets values that a file declares, and here is none", help);
            return None;
        }
        let takes = ids.iter().map(|id| {
            let one = &self.world.environments[*id];
            Takes::named(&one.tree.name, one.ty.clone())
        });
        let candidate = Candidate { form: 0, takes: takes.collect() };
        let matched = self.matched("`.environment`", vec![candidate], &args, Ties::default(), place)?;
        if args.is_empty() {
            let help = "Write the name of a value, and what it is inside: `.environment(gap: 4)`";
            self.error(place, "`.environment` changes nothing", help);
            return None;
        }
        if !is_read {
            let message = format!("{} holds no views, so nothing reads this", quoted(&view.text));
            self.error(place, message, "Put it on the view around what reads it");
            return None;
        }
        self.changes_environment = true;
        let values = matched.given.into_iter().filter_map(|(at, value)| match value {
            Value::Expr(value) => Some((EnvironmentName::Declared(EnvironmentId(ids[at] as u32)), value)),
            Value::Binding(_) => None,
        });
        Some(Modifier::Environment { values: values.collect(), place: modifier.place })
    }

    fn is_set_here(&mut self, name: &Name) -> bool {
        if self.world.scopes[self.file as usize].environment.contains_key(name.text.as_str()) {
            return true;
        }
        let Some(own) = table::environment(&name.text) else {
            self.no_environment(name, true);
            return false;
        };
        let help = match own.name {
            "enabled" => "Write `.disabled(…)`",
            "rightToLeft" => "Write `.direction(…)`",
            _ => "Declare a value of your own at the top of the file, and set that one",
        };
        self.error(name.place, format!("A page can't set `env.{}`", own.name), help);
        false
    }

    pub fn no_environment(&mut self, name: &Name, is_set: bool) {
        let path = format!("env.{}", name.text);
        let mut mistake = Mistake::error(name.place, format!("There is no {}", quoted(&path)));
        if let Some(one) = self.world.environments.iter().find(|one| one.tree.name.text == name.text) {
            let declared: Place = one.tree.name.place;
            let file = quoted(&self.files.name(declared.file));
            mistake = mistake.help(format!("Import {file}, which declares it")).note(declared, "It is declared here");
        } else {
            let own = table::ENVIRONMENT.iter().map(|value| value.name).filter(|_| !is_set);
            let known = self.world.environment_names(self.file).into_iter().chain(own);
            mistake = mistake.help(match super::closest(&name.text, known) {
                Some(near) if is_set => format!("Write `{near}:`"),
                Some(near) => format!("Write `env.{near}`"),
                None => format!("Declare it at the top of the file: `environment {}: number = 0`", name.text),
            });
        }
        self.stranger(&path, mistake);
    }
}
