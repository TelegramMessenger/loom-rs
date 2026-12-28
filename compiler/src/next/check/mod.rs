mod ask;
mod call;
mod capitals;
mod close;
mod convert;
mod expr;
mod first;
mod look;
mod modifier;
mod names;
mod order;
mod page;
mod path;
mod statement;
mod surroundings;
mod tell;
mod view;
pub(super) mod walk;
mod world;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::checked::{
    self, Component, ComponentId, Expr, ExprKind, Function, FunctionBody, Local, LocalId, LocalKind, Page, Statement,
    Type,
};
use super::contract::Contract;
use super::files::Files;
use super::mistake::Mistake;
use super::place::Place;
use super::refused;
use super::syntax::{self as tree, Member, Name};
use super::table;
use ask::Asked;
pub use ask::{Answer, Item as Offer, What, ask};
pub use capitals::told_once;
use close::closest;
pub use look::look;
use names::Names;
use page::Reached;
use view::{Holder, Root, Sent};
use walk::{Id, Walk};
use world::{Meaning, TypeShape, World, quoted, twice};

pub fn check(files: &Files, component: Option<&str>, mistakes: &mut Vec<Mistake>) -> Option<Page> {
    reached(files, component, mistakes).map(Reached::page)
}

pub(super) fn check_with_contract(
    files: &Files,
    component: Option<&str>,
    mistakes: &mut Vec<Mistake>,
) -> Option<(Page, Contract)> {
    let reached = reached(files, component, mistakes)?;
    if reached.has_unused_externs() {
        let contract = Contract::of(&reached.clone().with_unused_externs()?.page(), files);
        return Some((reached.page(), contract));
    }
    let page = reached.page();
    let contract = Contract::of(&page, files);
    Some((page, contract))
}

fn reached(files: &Files, component: Option<&str>, mistakes: &mut Vec<Mistake>) -> Option<Reached> {
    let mut found = Vec::new();
    let world = World::of(files, &mut found);
    let opened = opened(files, &world, component, &mut found);
    let mut checker = Checker::new(files, &world, found, opened);
    checker.everything();
    checker.told_capitals();
    let reached = opened.and_then(|opened| checker.reached(opened));
    mistakes.extend(checker.told());
    reached.filter(|_| !mistakes.iter().any(Mistake::is_error))
}

fn opened(files: &Files, world: &World, component: Option<&str>, mistakes: &mut Vec<Mistake>) -> Option<usize> {
    let declarations = files.all.first().map_or(&[][..], |file| &file.tree.declarations);
    let names: Vec<&Name> = declarations
        .iter()
        .filter_map(|declaration| match declaration {
            tree::Declaration::Component(component) => Some(&component.name),
            _ => None,
        })
        .collect();
    let id = |name: &str| match world.inside(0, name) {
        Some(Meaning::Component(id)) => Some(id),
        _ => None,
    };
    let mistake = match (component, names.as_slice()) {
        (_, []) => Mistake::error(Place::default(), "This file has no component, so it can't be a page")
            .help("Write `component Name { … }`"),
        (None, [one]) => return id(&one.text),
        (Some(name), _) => {
            let found = names.iter().find(|one| one.text == name).and_then(|one| id(&one.text));
            if found.is_some() {
                return found;
            }
            let message = format!("The build shows {}, and this file has no such component", quoted(name));
            Mistake::error(Place::default(), message).help(format!("It has {}", tell::listed(names_of(&names))))
        }
        (None, several) => {
            if let Some(like) = named_like(files.id(0), names_of(several)) {
                return id(like);
            }
            let count = several.len();
            let all = names_of(several).collect::<Vec<_>>().join(", ");
            let message =
                format!("This file has {count} components, and the build doesn't say which one is the page: {all}");
            Mistake::error(several[0].place, message)
                .help("Name one of them like the file, or give a name with `--component`")
        }
    };
    mistakes.push(mistake);
    None
}

fn named_like<'n>(path: &str, names: impl Iterator<Item = &'n str> + Clone) -> Option<&'n str> {
    let file = path.rsplit(['/', '\\']).next()?;
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let plain =
        |name: &str| -> String { name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() };
    let mut alike = names.clone().filter(|name| plain(name) == plain(stem));
    let first = alike.next();
    names.clone().find(|name| *name == stem).or_else(|| first.filter(|_| alike.next().is_none()))
}

const LARGEST_DEFAULT: usize = 512;
const DEEPEST_DEFAULT: usize = 32;

fn is_too_large(default: &Expr) -> bool {
    let (mut count, mut depth, mut deepest) = (0, 0, 0);
    Walk(&mut |id| match id {
        Id::Inside(_) => {
            count += 1;
            depth += 1;
            deepest = deepest.max(depth);
        }
        Id::Outside => depth -= 1,
        _ => {}
    })
    .expr(&mut default.clone());
    count > LARGEST_DEFAULT || deepest > DEEPEST_DEFAULT
}

fn names_of<'n>(names: &'n [&'n Name]) -> impl Iterator<Item = &'n str> + Clone {
    names.iter().map(|name| name.text.as_str())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Item {
    Constant(usize),
    Function(usize),
    Default(usize, usize),
    Member(usize, usize),
}

enum Made {
    Value(Expr),
    Function(Box<Function>),
}

#[derive(Default)]
struct Members {
    parameters: Vec<LocalId>,
    of: Vec<Option<LocalId>>,
    values: Vec<Option<Expr>>,
}

struct Finished {
    component: Component,
    roots: Option<Vec<Root>>,
    has_content: bool,
    is_in_circle: bool,
}

struct HeardWith {
    modifier: Rc<str>,
    is_taken: bool,
}

struct Checker<'a> {
    files: &'a Files,
    world: &'a World<'a>,
    opened: Option<usize>,
    mistakes: Vec<Mistake>,
    strangers: Vec<(u32, String, Mistake)>,
    unsent: Vec<Mistake>,
    locals: Vec<Local>,
    pending: HashMap<LocalId, Item>,
    needs: Vec<Item>,
    tried: HashSet<Item>,
    constants: Vec<Option<Expr>>,
    functions: Vec<Option<Box<Function>>>,
    defaults: Vec<Vec<Option<Expr>>>,
    members: Vec<Members>,
    environments: Vec<Expr>,
    changes_environment: bool,
    extern_defaults: Vec<Vec<Option<Expr>>>,
    finished: Vec<Option<Finished>>,
    names: Names<'a>,
    file: u32,
    component: Option<usize>,
    generics: &'a [Name],
    result: Option<Type>,
    runs_once: bool,
    acts: Acts,
    is_asked_in_action: bool,
    slots: Vec<checked::Slot>,
    has_content: bool,
    sent: HashSet<(usize, u32)>,
    sends: Vec<Sent>,
    heard_with: Vec<HeardWith>,
    lets_in_actions: HashSet<LocalId>,
    chosen: Option<Type>,
    holder: Option<Holder>,
    reached: HashSet<usize>,
    circles: HashSet<(u32, u32)>,
    ask: Option<Box<Asked>>,
    sides: Option<modifier::Sides>,
    never_waiting: Vec<(usize, Place)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Acts {
    No,
    InItsCaller,
    Yes,
    OutsideTheFunction,
}

impl HeardWith {
    fn of(event: &str) -> HeardWith {
        let modifier = table::modifier_of(event);
        HeardWith { is_taken: table::modifier(&modifier).is_some(), modifier: modifier.into() }
    }
}

impl<'a> Checker<'a> {
    fn new(files: &'a Files, world: &'a World<'a>, mistakes: Vec<Mistake>, opened: Option<usize>) -> Checker<'a> {
        let fields = |shape: &TypeShape| if let TypeShape::Record(fields) = shape { fields.len() } else { 0 };
        Checker {
            files,
            world,
            opened,
            mistakes,
            strangers: Vec::new(),
            unsent: Vec::new(),
            locals: Vec::new(),
            pending: HashMap::new(),
            needs: Vec::new(),
            tried: HashSet::new(),
            constants: world.constants.iter().map(|_| None).collect(),
            functions: world.functions.iter().map(|_| None).collect(),
            defaults: world.types.iter().map(|item| (0..fields(&item.shape)).map(|_| None).collect()).collect(),
            members: Vec::new(),
            environments: Vec::new(),
            changes_environment: false,
            extern_defaults: Vec::new(),
            finished: world.components.iter().map(|_| None).collect(),
            names: Names::default(),
            file: u32::MAX,
            component: None,
            generics: &[],
            result: None,
            runs_once: false,
            acts: Acts::No,
            is_asked_in_action: false,
            slots: Vec::new(),
            has_content: false,
            sent: HashSet::new(),
            sends: Vec::new(),
            lets_in_actions: HashSet::new(),
            heard_with: world.events.iter().map(|event| HeardWith::of(&event.name)).collect(),
            chosen: None,
            holder: None,
            reached: HashSet::new(),
            circles: HashSet::new(),
            ask: None,
            sides: None,
            never_waiting: Vec::new(),
        }
    }

    fn told(self) -> Vec<Mistake> {
        let mut all = self.mistakes;
        let says_never_waits = |one: &Mistake, places: &[(usize, Place)]| {
            one.message.ends_with(" never waits") && places.iter().any(|(_, place)| *place == one.place)
        };
        let is_wrong = |id: usize| {
            let whole = self.world.functions[id].tree.place;
            let is_inside =
                |one: &Mistake| one.place.file == whole.file && (whole.start..whole.end).contains(&one.place.start);
            all.iter().any(|one| one.is_error() && is_inside(one) && !says_never_waits(one, &self.never_waiting))
        };
        let hasty: Vec<_> = self.never_waiting.iter().filter(|(id, _)| is_wrong(*id)).copied().collect();
        all.retain(|one| !says_never_waits(one, &hasty));
        let is_whole = self.strangers.is_empty() && !all.iter().any(Mistake::is_error);
        all.extend(self.unsent.into_iter().filter(|_| is_whole));
        let mut seen = HashSet::new();
        all.extend(
            self.strangers.into_iter().filter(|(file, name, _)| seen.insert((*file, name.clone()))).map(|s| s.2),
        );
        all.sort_by_key(|mistake| (mistake.place.file, mistake.place.start));
        all
    }

    fn fail(&mut self, mistake: Mistake) {
        self.mistakes.push(mistake);
    }

    fn error(&mut self, place: Place, message: impl Into<String>, help: impl Into<String>) {
        self.fail(Mistake::error(place, message).help(help));
    }

    fn stranger(&mut self, name: &str, mistake: Mistake) {
        self.strangers.push((mistake.place.file, name.to_owned(), mistake));
    }

    fn refuse(&mut self, place: Place, word: &str) {
        self.mistakes.push(refused::word(place, word));
    }

    fn has_error(&self) -> bool {
        !self.strangers.is_empty() || self.mistakes.iter().any(Mistake::is_error)
    }

    fn mark(&self) -> (usize, usize) {
        (self.mistakes.len(), self.strangers.len())
    }

    fn back_to(&mut self, (mistakes, strangers): (usize, usize)) {
        self.mistakes.truncate(mistakes);
        self.strangers.truncate(strangers);
    }

    fn told_type(&self, ty: &Type) -> String {
        fn is_vague(ty: &Type) -> bool {
            match ty {
                Type::Wrong | Type::Nil | Type::Generic(_) => true,
                Type::List(of) | Type::Dictionary(of) | Type::Optional(of) => is_vague(of),
                Type::Function(from, to) => from.iter().chain([to.as_ref()]).any(is_vague),
                _ => false,
            }
        }
        match ty {
            Type::Generic(name) if name == "numeric" => "a number".to_owned(),
            Type::Generic(name) if name == "ordered" => "something that can be sorted".to_owned(),
            Type::List(of) if matches!(&**of, Type::Generic(name) if name == "numeric") => {
                "a list of numbers".to_owned()
            }
            Type::List(of) if matches!(&**of, Type::Generic(name) if name == "ordered") => {
                "a list that can be sorted".to_owned()
            }
            Type::List(of) if is_vague(of) => "a list".to_owned(),
            Type::Dictionary(of) if is_vague(of) => "a dictionary".to_owned(),
            Type::Function(..) if is_vague(ty) => "a function".to_owned(),
            _ => self.world.told(ty),
        }
    }

    fn written(&self, place: Place) -> &'a str {
        self.files.written(place)
    }

    fn local(&mut self, name: &Name, ty: Type, kind: LocalKind) -> LocalId {
        self.locals.push(Local { name: name.text.clone(), ty, kind, place: name.place });
        LocalId(self.locals.len() as u32 - 1)
    }

    fn same_again(&mut self, id: LocalId) -> LocalId {
        self.locals.push(self.of_local(id).clone());
        LocalId(self.locals.len() as u32 - 1)
    }

    fn of_local(&self, id: LocalId) -> &Local {
        &self.locals[id.0 as usize]
    }

    fn declare(&mut self, name: &'a Name, id: LocalId) {
        self.told_hidden_file(name);
        if let Some(first) = self.names.add(&name.text, id) {
            let place = self.of_local(first).place;
            self.fail(twice(name, place));
        }
    }

    fn told_hidden_file(&mut self, name: &Name) {
        let known = self.world.scopes[name.place.file as usize].seen.get(name.text.as_str());
        if let Some(first) = known.filter(|known| matches!(known.meaning, Meaning::File(_))) {
            self.fail(twice(name, first.place));
        }
    }

    fn declared(&mut self, name: &'a Name, ty: Type, kind: LocalKind) -> LocalId {
        let id = self.local(name, ty, kind);
        self.declare(name, id);
        id
    }

    fn inside<T>(&mut self, check: impl FnOnce(&mut Self) -> T) -> T {
        let mark = self.names.open();
        let result = check(self);
        self.names.close(mark);
        result
    }

    fn stand(&mut self, file: u32, component: Option<usize>) {
        self.generics = &[];
        self.result = None;
        self.runs_once = false;
        self.acts = Acts::No;
        if (self.file, self.component) == (file, component) {
            return self.names.back_to_first();
        }
        (self.file, self.component) = (file, component);
        self.names = Names::default();
        let Some(id) = component else { return };
        let item = &self.world.components[id];
        let members = &self.members[id];
        let parameters = item.parameters.iter().map(|parameter| parameter.name).zip(&members.parameters);
        let named = item.tree.members.iter().zip(&members.of).filter_map(|(member, id)| match (member, id) {
            (Member::State(tree::State { name, .. }) | Member::Let(tree::Constant { name, .. }), Some(id)) => {
                Some((name, id))
            }
            (Member::Driven(driven), Some(id)) => Some((&driven.name, id)),
            _ => None,
        });
        for (name, id) in parameters.chain(named) {
            self.names.first(&name.text, *id);
        }
        for function in &item.functions {
            self.names.functions.insert(&self.world.functions[*function].tree.name.text, *function);
        }
        for member in &item.tree.members {
            if let Member::Extern(of) = member {
                self.names.behind.extend(code_behind(of));
            }
        }
    }

    fn everything(&mut self) {
        for id in 0..self.world.components.len() {
            let members = self.members_of(id);
            self.members.push(members);
        }
        for id in 0..self.world.types.len() {
            (0..self.defaults[id].len()).for_each(|field| self.solve(Item::Default(id, field)));
        }
        (0..self.world.constants.len()).for_each(|id| self.solve(Item::Constant(id)));
        for id in (0..self.world.functions.len()).filter(|id| self.world.functions[*id].is_solved_first()) {
            self.solve(Item::Function(id));
        }
        for id in 0..self.world.components.len() {
            (0..self.members[id].of.len()).for_each(|member| self.solve(Item::Member(id, member)));
        }
        for item in &self.world.environments {
            let name = &item.tree.name;
            self.stand(name.place.file, None);
            let default = self.goes(&item.tree.value, &item.ty, &format!("`env.{}` takes", name.text));
            self.stands_alone(name, &default);
            self.environments.push(default);
        }
        for entry in &self.world.externs {
            self.stand(entry.name.place.file, None);
            let defaults = self.parameter_defaults(&entry.parameters);
            self.extern_defaults.push(defaults);
        }
        for id in (0..self.world.functions.len()).filter(|id| !self.world.functions[*id].is_solved_first()) {
            self.solve(Item::Function(id));
        }
        self.taken_events();
        for id in self.in_order() {
            let finished = self.component(id);
            self.finished[id] = Some(finished);
        }
        self.first_values();
        self.constants_in_circles();
    }

    fn members_of(&mut self, id: usize) -> Members {
        let item = &self.world.components[id];
        self.file = item.tree.name.place.file;
        let mut members = Members::default();
        let mut places: HashMap<&str, Place> = HashMap::new();
        for parameter in &item.parameters {
            places.insert(&parameter.name.text, parameter.name.place);
            self.told_hidden_file(parameter.name);
            let kind = if parameter.binding { LocalKind::Binding } else { LocalKind::Parameter };
            members.parameters.push(self.local(parameter.name, parameter.ty.clone(), kind));
        }
        for (i, member) in item.tree.members.iter().enumerate() {
            let (name, ty, kind) = match member {
                Member::State(state) => {
                    if state.kept {
                        self.refuse(state.name.place, "kept");
                    }
                    (&state.name, state.ty.as_ref(), LocalKind::State)
                }
                Member::Let(one) => (&one.name, one.ty.as_ref(), LocalKind::Let),
                Member::Driven(driven) => {
                    self.refuse(driven.name.place, "driven");
                    (&driven.name, None, LocalKind::Let)
                }
                Member::Extern(of) => {
                    self.refuse(of.place(), "code behind");
                    members.of.push(None);
                    continue;
                }
                Member::Function(function) => {
                    self.told_hidden_file(&function.name);
                    if let Some(first) = places.insert(&function.name.text, function.name.place) {
                        self.fail(twice(&function.name, first));
                    }
                    members.of.push(None);
                    continue;
                }
                Member::Event(_) | Member::On(_) => {
                    members.of.push(None);
                    continue;
                }
            };
            self.told_hidden_file(name);
            if let Some(first) = places.insert(&name.text, name.place) {
                self.fail(twice(name, first));
            }
            let ty = ty.map(|ty| self.type_name(ty, kind == LocalKind::Let));
            let is_pending = ty.is_none() && !matches!(member, Member::Driven(_));
            let local = self.local(name, ty.unwrap_or(Type::Wrong), kind);
            if is_pending {
                self.pending.insert(local, Item::Member(id, i));
            }
            members.of.push(Some(local));
        }
        members.values = members.of.iter().map(|_| None).collect();
        self.file = u32::MAX;
        members
    }

    fn type_name(&mut self, ty: &'a tree::TypeName, can_be_function: bool) -> Type {
        let found = self.world.ty(ty, self.generics, &mut self.mistakes);
        let is_function = |ty: &Type| matches!(ty.unwrapped(), Type::Function(..));
        if is_function(&found) && !can_be_function {
            self.error(ty.place, "A `let` of a file holds no function", "Write `func name(…) = …`");
            return Type::Wrong;
        }
        found
    }

    fn is_known(&self, item: Item) -> bool {
        match item {
            Item::Constant(id) => self.constants[id].is_some(),
            Item::Function(id) => self.functions[id].is_some(),
            Item::Default(id, field) => self.defaults[id][field].is_some(),
            Item::Member(id, member) => self.members[id].values[member].is_some(),
        }
    }

    fn solve(&mut self, first: Item) {
        let mut open = vec![first];
        while let Some(item) = open.last().copied() {
            if self.is_known(item) {
                open.pop();
                continue;
            }
            let mark = self.mark();
            let locals = self.locals.len();
            self.needs.clear();
            let made = self.attempt(item);
            let Some(made) = made else {
                open.pop();
                continue;
            };
            self.tried.insert(item);
            let mut needs = std::mem::take(&mut self.needs);
            needs.retain(|need| !self.is_known(*need));
            let circle = needs.iter().find(|need| self.tried.contains(need)).copied();
            if needs.is_empty() || circle.is_some() {
                if let Some(circle) = circle {
                    self.circle(item, circle);
                }
                self.store(item, made);
                self.tried.remove(&item);
                open.pop();
            } else {
                self.back_to(mark);
                self.locals.truncate(locals);
                open.extend(needs);
            }
        }
    }

    fn attempt(&mut self, item: Item) -> Option<Made> {
        Some(match item {
            Item::Constant(id) => {
                let constant = self.world.constants[id];
                self.stand(constant.name.place.file, None);
                let ty = constant.ty.as_ref().map(|ty| self.type_name(ty, false));
                let value = self.first_of(&constant.name, "let", ty.as_ref(), &constant.value);
                Made::Value(match ty {
                    Some(ty) => convert::as_told(value, &ty),
                    None => value,
                })
            }
            Item::Function(id) => Made::Function(Box::new(self.function(id))),
            Item::Default(id, field) => {
                let TypeShape::Record(fields) = &self.world.types[id].shape else { return None };
                let field = &fields[field];
                let default = field.default?;
                self.stand(field.name.place.file, None);
                let takes = format!("{} takes", quoted(&field.name.text));
                Made::Value(self.goes(default, &field.ty, &takes))
            }
            Item::Member(id, member) => {
                let local = self.members[id].of[member]?;
                let component = self.world.components[id].tree;
                let (word, name, first) = match &component.members[member] {
                    Member::State(state) => ("state", &state.name, &state.first),
                    Member::Let(one) => ("let", &one.name, &one.value),
                    _ => return None,
                };
                self.stand(component.name.place.file, Some(id));
                self.runs_once = word == "state";
                let is_pending = self.pending.contains_key(&local);
                let ty = (!is_pending).then(|| self.of_local(local).ty.clone());
                Made::Value(self.first_of(name, word, ty.as_ref(), first))
            }
        })
    }

    fn store(&mut self, item: Item, made: Made) {
        match (item, made) {
            (Item::Constant(id), Made::Value(value)) => self.constants[id] = Some(value),
            (Item::Function(id), Made::Function(function)) => self.functions[id] = Some(function),
            (Item::Default(id, field), Made::Value(value)) => {
                let value = if is_too_large(&value) {
                    let message = "This default holds too much, since each place that leaves it out gets a copy";
                    self.error(value.place, message, "Put it into a `let` of the file, and write its name here");
                    Expr { ty: Type::Wrong, kind: ExprKind::Nil, place: value.place }
                } else {
                    value
                };
                self.defaults[id][field] = Some(value);
            }
            (Item::Member(id, member), Made::Value(value)) => {
                if let Some(local) = self.members[id].of[member]
                    && self.pending.remove(&local).is_some()
                {
                    self.locals[local.0 as usize].ty = value.ty.clone();
                }
                self.members[id].values[member] = Some(value);
            }
            _ => {}
        }
    }

    fn name_of(&self, item: Item) -> &'a Name {
        match item {
            Item::Constant(id) => &self.world.constants[id].name,
            Item::Function(id) => &self.world.functions[id].tree.name,
            Item::Default(id, _) => self.world.types[id].name,
            Item::Member(id, member) => match &self.world.components[id].tree.members[member] {
                Member::State(state) => &state.name,
                Member::Let(one) => &one.name,
                _ => &self.world.components[id].tree.name,
            },
        }
    }

    fn circle(&mut self, item: Item, needed: Item) {
        let (name, other) = (self.name_of(item), self.name_of(needed));
        let Item::Function(id) = item else { return self.told_circle(name, other) };
        let word = self.world.functions[id].word();
        let message = format!("What {} gives can't be told, since it calls itself", quoted(&name.text));
        self.fail(Mistake::error(name.place, message).help(format!("Write it: `{word} {}(…) -> int`", name.text)));
    }

    fn first_of(&mut self, name: &'a Name, word: &str, ty: Option<&Type>, value: &'a tree::Expr) -> Expr {
        match ty {
            Some(Type::Wrong) => Expr { ty: Type::Wrong, ..self.expr(value, Some(&Type::Wrong)) },
            Some(ty) => self.goes(value, ty, &format!("{} takes", quoted(&name.text))),
            None if matches!(value.kind, tree::ExprKind::Lambda { .. }) => {
                let message = format!("{} doesn't say what it takes", quoted(&name.text));
                self.error(name.place, message, format!("Write `func {}(…) = …`", name.text));
                expr::wrong(value.place)
            }
            None => {
                let value = self.expr(value, None);
                self.with_type(name, word, value)
            }
        }
    }

    fn with_type(&mut self, name: &Name, word: &str, value: Expr) -> Expr {
        let place = value.place;
        let (what, example) = match (&value.kind, &value.ty) {
            (_, ty) if !convert::is_blank(ty) || *ty == Type::Wrong => return value,
            _ => match blank(&value) {
                Some("nil") => ("`nil`", format!("{word} {}: string? = nil", name.text)),
                Some("[:]") => ("`[:]`", format!("{word} {}: [string: int] = [:]", name.text)),
                Some(_) => ("`[]`", format!("{word} {}: [string] = []", name.text)),
                None => return Expr { ty: Type::Wrong, ..value },
            },
        };
        let message = format!("{what} doesn't say which type {} has", quoted(&name.text));
        self.error(place, message, format!("Write the type, such as `{example}`"));
        Expr { ty: Type::Wrong, ..value }
    }

    fn need(&mut self, item: Item) {
        if !self.needs.contains(&item) {
            self.needs.push(item);
        }
    }

    fn result_of(&mut self, id: usize) -> Type {
        let item = &self.world.functions[id];
        match (&item.result, &self.functions[id]) {
            (Some(ty), _) => ty.clone(),
            (None, Some(function)) => function.result.clone(),
            (None, None) if !item.is_solved_first() => Type::Nil,
            _ => {
                self.need(Item::Function(id));
                Type::Wrong
            }
        }
    }

    fn function(&mut self, id: usize) -> Function {
        let item = &self.world.functions[id];
        let function = item.tree;
        self.stand(function.name.place.file, item.of);
        self.generics = &function.generics;
        if function.public {
            self.public(id);
        }
        let defaults = self.parameter_defaults(&item.parameters);
        let mark = self.names.open();
        let mut parameters = Vec::with_capacity(item.parameters.len());
        for (parameter, default) in item.parameters.iter().zip(defaults) {
            let kind = if parameter.binding { LocalKind::Binding } else { LocalKind::Parameter };
            let local = self.local(parameter.name, parameter.ty.clone(), kind);
            self.told_hidden_file(parameter.name);
            self.names.add(&parameter.name.text, local);
            parameters.push(checked::Parameter { local, default });
        }
        self.acts = Acts::InItsCaller;
        if item.needs_await() && !function.waits {
            let name = &function.name;
            let message = format!("{} waits, so it gives its answer later", quoted(&name.text));
            self.error(name.place, message, format!("Write `async func {}`", name.text));
        }
        let (body, result) = match &function.body {
            tree::FunctionBody::Value(value) => {
                let result = self.first_result(id, value);
                let ty = item.result.clone().unwrap_or_else(|| result.ty.clone());
                let body = if function.waits {
                    let place = value.place;
                    FunctionBody::Actions(vec![Statement::Return { value: Some(result), place }])
                } else {
                    FunctionBody::Value { lets: Vec::new(), result }
                };
                (body, ty)
            }
            tree::FunctionBody::Actions(statements) if item.is_value => {
                let mut lets = Vec::new();
                let mut result = expr::wrong(function.place);
                for statement in statements {
                    match statement {
                        tree::Statement::Let(one) => lets.push(self.one_let(one)),
                        tree::Statement::Return { value: Some(value), .. } => result = self.first_result(id, value),
                        _ => {}
                    }
                }
                let ty = item.result.clone().unwrap_or_else(|| result.ty.clone());
                (FunctionBody::Value { lets, result }, ty)
            }
            tree::FunctionBody::Actions(statements) => {
                let result = item.result.clone().unwrap_or(Type::Nil);
                self.result = Some(result.clone());
                let body = self.statements(statements);
                if result != Type::Nil && !statement::always_returns(&body) {
                    let message = format!("{} can end without giving anything", quoted(&function.name.text));
                    let help = format!("End it with `return`, and {}", self.told_type(&result));
                    self.error(function.name.place, message, help);
                }
                (FunctionBody::Actions(body), result)
            }
        };
        self.names.close(mark);
        Function {
            name: function.name.text.clone(),
            of: item.of.map(|id| ComponentId(id as u32)),
            is_public: function.public && item.of == self.opened,
            waits: item.waits,
            parameters,
            result,
            body,
            place: function.place,
        }
    }

    fn first_result(&mut self, id: usize, value: &'a tree::Expr) -> Expr {
        let item = &self.world.functions[id];
        let name = &item.tree.name;
        match &item.result {
            Some(ty) => self.goes(value, ty, &format!("{} gives", quoted(&name.text))),
            None => {
                let value = self.expr(value, None);
                if blank(&value).is_some() && convert::is_blank(&value.ty) {
                    let message = format!("What {} gives has no type", quoted(&name.text));
                    self.error(
                        value.place,
                        message,
                        format!("Write it: `{} {}(…) -> [string]`", item.word(), name.text),
                    );
                    return Expr { ty: Type::Wrong, ..value };
                }
                value
            }
        }
    }

    fn public(&mut self, id: usize) {
        let item = &self.world.functions[id];
        let function = item.tree;
        if item.is_solved_first() || function.result.is_some() {
            let help = match &function.result {
                Some(ty) => format!("Send an event, or leave out `-> {}`", self.written(ty.place)),
                None => "Send an event".to_owned(),
            };
            let place = function.result.as_ref().map_or(function.name.place, |ty| ty.place);
            self.error(place, "A `public func` gives nothing back to the app", help);
        }
        for parameter in &item.parameters {
            if parameter.binding || !is_of_app(&parameter.ty) {
                let sign = if parameter.binding { "$" } else { "" };
                let message = format!("The app can't give `{sign}{}`", parameter.name.text);
                self.error(parameter.name.place, message, "Take a value, and send an event with the new one");
            }
        }
    }

    fn parameter_defaults(&mut self, parameters: &'a [world::Parameter<'a>]) -> Vec<Option<Expr>> {
        let mut defaults = Vec::with_capacity(parameters.len());
        for parameter in parameters {
            let takes = format!("{} takes", quoted(&parameter.name.text));
            defaults.push(parameter.default.map(|default| self.goes(default, &parameter.ty, &takes)));
        }
        defaults
    }
}

fn code_behind(of: &tree::Extern) -> impl Iterator<Item = &str> {
    let library = if let tree::Extern::Library { name, .. } = of { Some(name.text.as_str()) } else { None };
    let items = of.items().iter().flat_map(|item| match item {
        tree::ExternItem::Code { name, .. } => std::slice::from_ref(name),
        tree::ExternItem::Names { names, .. } => names.as_slice(),
    });
    items.map(|name| name.text.as_str()).chain(library)
}

fn blank(e: &Expr) -> Option<&'static str> {
    match &e.kind {
        ExprKind::Nil if e.ty == Type::Nil => Some("nil"),
        ExprKind::List(all) if all.is_empty() => Some("[]"),
        ExprKind::Dictionary(all) if all.is_empty() => Some("[:]"),
        ExprKind::List(all) => all.iter().find_map(blank),
        ExprKind::Dictionary(all) => all.iter().find_map(|(_, value)| blank(value)),
        ExprKind::Choose { then, otherwise, .. } => blank(then).or_else(|| blank(otherwise)),
        ExprKind::Binary(_, a, b) => blank(a).or_else(|| blank(b)),
        ExprKind::Switch(switch) => switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise).find_map(blank),
        _ => None,
    }
}

fn is_of_app(ty: &Type) -> bool {
    match ty {
        Type::Generic(_) | Type::Function(..) => false,
        Type::List(of) | Type::Dictionary(of) | Type::Optional(of) => is_of_app(of),
        _ => true,
    }
}
