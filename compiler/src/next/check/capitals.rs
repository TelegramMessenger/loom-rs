use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use super::super::checked::{CodeKind, Local, LocalKind};
use super::super::mistake::Mistake;
use super::super::parser::is_reserved;
use super::super::place::Place;
use super::super::syntax::{Declaration, Member, Name};
use super::super::table;
use super::Checker;
use super::world::{Meaning, NAMESPACES, Parameter, TypeShape, quoted};

pub fn small(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let capitals = letters.iter().take_while(|c| !c.is_lowercase()).count();
    let is_plural = letters.get(capitals) == Some(&'s') && letters.get(capitals + 1).is_none_or(|c| c.is_uppercase());
    let is_word_after = capitals < letters.len() && capitals > 1 && !is_plural;
    let ends = if is_word_after { capitals - 1 } else { capitals };
    letters.iter().enumerate().flat_map(|(i, c)| if i < ends { c.to_lowercase().collect() } else { vec![*c] }).collect()
}

fn is_capital(name: &str) -> bool {
    name.starts_with(char::is_uppercase)
}

fn among<'n>(what: &str, all: impl Iterator<Item = &'n Name> + Clone) -> Vec<Mistake> {
    if !all.clone().any(|one| is_capital(&one.text)) {
        return Vec::new();
    }
    let mut taken: HashSet<String> = all.clone().map(|one| one.text.clone()).collect();
    let mut found = Vec::new();
    for one in all {
        found.extend(warning(what, &one.text, one.place, |better| taken.contains(better)));
        if is_capital(&one.text) {
            taken.insert(small(&one.text));
        }
    }
    found
}

fn names_of<'n>(all: &'n [Parameter]) -> impl Iterator<Item = &'n Name> + Clone {
    all.iter().map(|one| one.name)
}

fn kind_told(kind: CodeKind) -> String {
    let word = match kind {
        CodeKind::Function | CodeKind::Async => "function",
        other => other.word(),
    };
    with_article(word)
}

pub fn with_article(word: &str) -> String {
    let is_an =
        word.trim_start_matches('`').starts_with(['a', 'e', 'i', 'o', 'A', 'E', 'I', 'O']) || word == "`HStack`";
    format!("{} {word}", if is_an { "an" } else { "a" })
}

const ADVICE: &str = " starts with a small letter";
const TAKEN: &str = " is taken";

pub fn warning(what: &str, name: &str, place: Place, is_taken: impl Fn(&str) -> bool) -> Option<Mistake> {
    let better = small(name);
    if !is_capital(name) || better == name {
        return None;
    }
    let help = if is_reserved(&better) || is_taken(&better) {
        format!("Choose another name that starts small, since {}{TAKEN}", quoted(&better))
    } else {
        format!("Write {}", quoted(&better))
    };
    Some(Mistake::warning(place, format!("The name of {what}{ADVICE}")).help(help))
}

pub fn told_once<'m>(one: &'m str, other: &'m str) -> Option<&'m str> {
    if one == other {
        return Some(one);
    }
    let what = |message: &'m str| message.split_once(ADVICE).map(|(what, _)| what);
    let is_same = what(one).is_some() && what(one) == what(other);
    is_same.then_some(if other.ends_with(TAKEN) { other } else { one })
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Block {
    declaration: Option<u32>,
    function: Option<u32>,
}

impl Block {
    fn meets(self, other: Block) -> bool {
        let is_one = |a: Option<u32>, b: Option<u32>| a.is_none() || b.is_none() || a == b;
        is_one(self.declaration, other.declaration) && is_one(self.function, other.function)
    }
}

struct Known {
    is_small: bool,
    place: Place,
    block: Block,
}

#[derive(Default)]
struct Taken<'a> {
    names: HashMap<String, Vec<Known>>,
    called: HashSet<&'a str>,
    called_on_a_value: HashSet<&'a str>,
}

struct Names<'c, 'a> {
    checker: &'c Checker<'a>,
    files: OnceCell<Vec<Taken<'a>>>,
}

impl Checker<'_> {
    pub fn told_capitals(&mut self) {
        let world = self.world;
        let names = Names { checker: self, files: OnceCell::new() };
        let mut found = Vec::new();
        let is_written = |local: &&Local| is_capital(&local.name) && self.files.written(local.place) == local.name;
        for local in self.locals.iter().filter(is_written) {
            let what = match local.kind {
                LocalKind::Parameter | LocalKind::Binding => "a parameter",
                LocalKind::State => "a state",
                LocalKind::Let => "a `let`",
                LocalKind::Var => "a `var`",
                LocalKind::Item | LocalKind::Index | LocalKind::Given => "a value",
            };
            let place = local.place;
            found.extend(warning(what, &local.name, place, |better| {
                names.is_taken(place.file, better, place) || names.is_called(place.file, better)
            }));
        }
        for one in &world.constants {
            let name = &one.name;
            found.extend(warning("a `let`", &name.text, name.place, |better| {
                self.seen_from(name)
                    .any(|file| names.is_taken(file, better, name.place) || names.is_called(file, better))
            }));
        }
        for one in &world.environments {
            let name = &one.tree.name;
            found.extend(warning("a value of the environment", &name.text, name.place, |better| {
                table::environment(better).is_some()
                    || world.environments.iter().any(|one| one.tree.name.text == better)
            }));
        }
        for one in &world.functions {
            let name = &one.tree.name;
            found.extend(warning("a function", &name.text, name.place, |better| {
                table::function(better).is_some()
                    || self.seen_from(name).any(|file| names.is_taken(file, better, name.place))
            }));
        }
        for component in &world.components {
            for (name, _) in &component.events {
                found.extend(warning("an event", &name.text, name.place, |better| {
                    names.is_taken(name.place.file, better, name.place)
                }));
            }
            for member in &component.tree.members {
                let Member::Event(event) = member else { continue };
                found.extend(among("a parameter", event.parameters.iter().map(|one| &one.name)));
            }
        }
        for one in &world.types {
            let TypeShape::Record(fields) = &one.shape else { continue };
            found.extend(among("a field", names_of(fields)));
        }
        let mut libraries: HashMap<&str, HashSet<String>> = HashMap::new();
        let externs = || world.externs.iter().filter(|one| !one.kind.is_view());
        let has_capital = externs().any(|one| is_capital(&one.name.text));
        for (library, one) in externs().filter(|_| has_capital).filter_map(|one| Some((one.library?, one))) {
            libraries.entry(library).or_default().insert(one.name.text.clone());
        }
        for one in externs() {
            let name = one.name;
            found.extend(warning(&kind_told(one.kind), &name.text, name.place, |better| match one.library {
                Some(library) => libraries[library].contains(better),
                None => {
                    let is_in_table = table::function(better).is_some() || table::modifier(better).is_some();
                    is_in_table || self.seen_from(name).any(|file| names.is_taken(file, better, name.place))
                }
            }));
            if let Some(library) = one.library.filter(|_| is_capital(&name.text)) {
                libraries.entry(library).or_default().insert(small(&name.text));
            }
            found.extend(among("a parameter", names_of(&one.parameters)));
        }
        for (file, scope) in (0..).zip(&world.scopes) {
            for (name, declared) in scope.seen.iter().filter(|(_, declared)| declared.place.file == file) {
                let what = match declared.meaning {
                    Meaning::File(_) => "an import",
                    Meaning::Library(_) => "a library",
                    _ => continue,
                };
                let place = declared.place;
                found.extend(warning(what, name, place, |better| {
                    names.is_taken(file, better, place)
                        || names.is_called(file, better)
                        || names.is_called_on_a_value(file, better)
                }));
            }
        }
        let refused = self.mistakes.iter().filter(|one| one.is_error());
        let mut seen: HashSet<_> = refused.map(|one| (one.place.file, one.place.start)).collect();
        self.mistakes.extend(found.into_iter().filter(|one| seen.insert((one.place.file, one.place.start))));
    }

    fn seen_from<'n>(&'n self, name: &'n Name) -> impl Iterator<Item = u32> + 'n {
        let sees = move |file: u32| {
            let seen = self.world.scopes[file as usize].seen.get(name.text.as_str());
            file == name.place.file || seen.is_some_and(|declared| declared.place == name.place)
        };
        (0..self.world.scopes.len() as u32).filter(move |file| sees(*file))
    }

    fn block_of(&self, place: Place) -> Block {
        let holds = |name: &Name, whole: Place| name.place.start < place.start && place.start < whole.end;
        let declarations = self.files.get(place.file).map_or(&[][..], |file| &file.tree.declarations);
        let after = declarations.partition_point(|one| one.place().start <= place.start);
        match declarations[..after].last() {
            Some(Declaration::Function(one)) if holds(&one.name, one.place) => {
                Block { declaration: Some(one.place.start), function: None }
            }
            Some(Declaration::Component(one)) if holds(&one.name, one.place) => {
                let after = one.members.partition_point(|member| member.place().start <= place.start);
                let function = match one.members[..after].last() {
                    Some(Member::Function(one)) if holds(&one.name, one.place) => Some(one.place.start),
                    _ => None,
                };
                Block { declaration: Some(one.place.start), function }
            }
            _ => Block::default(),
        }
    }
}

impl<'a> Names<'_, 'a> {
    fn of(&self, file: u32) -> &Taken<'a> {
        &self.files.get_or_init(|| self.all())[file as usize]
    }

    fn all(&self) -> Vec<Taken<'a>> {
        let world = self.checker.world;
        let mut files: Vec<Taken> = world.scopes.iter().map(|_| Taken::default()).collect();
        let mut add = |file: u32, name: &str, place: Place, block: Block| {
            let is_small = !is_capital(name);
            let known = Known { is_small, place, block };
            let name = if is_small { name.to_owned() } else { small(name) };
            files[file as usize].names.entry(name).or_default().push(known);
        };
        for (file, scope) in (0..).zip(&world.scopes) {
            for (name, declared) in &scope.seen {
                let is_name = match declared.meaning {
                    Meaning::Constant(_) | Meaning::Function(_) | Meaning::Library(_) | Meaning::File(_) => true,
                    Meaning::Extern(id) => !world.externs[id].kind.is_view(),
                    Meaning::Type(_) | Meaning::Component(_) | Meaning::Refused => false,
                };
                if is_name {
                    add(file, name, declared.place, Block::default());
                }
            }
        }
        let mut inside = |name: &str, place: Place| add(place.file, name, place, self.checker.block_of(place));
        self.checker.locals.iter().for_each(|local| inside(&local.name, local.place));
        for component in &world.components {
            component.events.iter().for_each(|(name, _)| inside(&name.text, name.place));
            let functions = component.functions.iter().map(|id| &world.functions[*id].tree.name);
            functions.for_each(|name| inside(&name.text, name.place));
        }
        for (file, taken) in (0..).zip(&mut files) {
            self.add_calls(file, taken);
        }
        files
    }

    fn add_calls(&self, file: u32, taken: &mut Taken<'a>) {
        let files = self.checker.files;
        let text = files.get(file).map_or("", |file| &file.text);
        let is_part = |c: char| c.is_alphanumeric() || c == '_';
        let last_word = |text: &'a str| &text[text.trim_end_matches(is_part).len()..];
        for (at, _) in text.match_indices('(') {
            let before = text[..at].trim_end_matches([' ', '\t']);
            let name = last_word(before);
            match before[..before.len() - name.len()].trim_end().strip_suffix('.') {
                None => taken.called.insert(name),
                Some(before) => {
                    let of = self.checker.world.meaning(file, last_word(before.trim_end()));
                    let is_path = matches!(of, Some(Meaning::File(_) | Meaning::Library(_)));
                    !is_path && taken.called_on_a_value.insert(name)
                }
            };
        }
    }

    fn is_called(&self, file: u32, better: &str) -> bool {
        table::function(better).is_some() && self.of(file).called.contains(better)
    }

    fn is_called_on_a_value(&self, file: u32, better: &str) -> bool {
        table::function(better).is_some() && self.of(file).called_on_a_value.contains(better)
    }

    fn is_taken(&self, file: u32, better: &str, place: Place) -> bool {
        let is_known = NAMESPACES.contains(&better) || self.checker.world.meaning(file, better).is_some();
        is_known || {
            let block = if file == place.file { self.checker.block_of(place) } else { Block::default() };
            let order = |place: Place| (self.checker.files.id(place.file), place.start);
            let takes = |one: &Known| (one.is_small || order(one.place) < order(place)) && one.block.meets(block);
            self.of(file).names.get(better).is_some_and(|all| all.iter().any(takes))
        }
    }
}
