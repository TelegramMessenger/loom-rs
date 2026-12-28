use std::collections::HashSet;

use super::super::checked::*;
use super::super::mistake::Mistake;
use super::super::place::Place;
use super::Checker;
use super::call::SCROLL_TO_ROW;
use super::close::closest;
use super::convert::{branches, is_settled};
use super::walk::{Id, Walk};
use super::world::{TypeShape, quoted};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Type(u32),
    Constant(u32),
    Environment(u32),
    Function(u32),
    Component(u32),
    Extern(u32),
    Event(u32),
}

#[derive(Clone)]
struct Parts {
    types: Vec<Declared>,
    constants: Vec<Option<Constant>>,
    environments: Vec<Environment>,
    changes_environment: bool,
    functions: Vec<Option<Function>>,
    components: Vec<Option<Component>>,
    externs: Vec<Extern>,
    events: Vec<Event>,
    locals: Vec<Local>,
}

#[derive(Clone)]
pub struct Reached {
    opened: usize,
    parts: Parts,
    all: HashSet<Part>,
}

#[derive(Default)]
struct Seen {
    without_type: Vec<Place>,
    ids: HashSet<String>,
    has_made_ids: bool,
    asked: Vec<(String, Place)>,
    keys: HashSet<Key>,
    rows: Vec<(Key, Place)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Text,
    Number,
}

impl Key {
    fn of(ty: &Type) -> Key {
        if matches!(ty.unwrapped(), Type::Int | Type::Number) { Key::Number } else { Key::Text }
    }
}

impl Seen {
    fn expr(&mut self, e: &Expr) {
        if !is_settled(&e.ty) && e.ty != Type::Nil {
            self.without_type.push(e.place);
        }
        if let ExprKind::Call { what: Called::BuiltIn { name: "scroll.to" | "ui.focus", .. }, given } = &e.kind
            && let Some(Some(id)) = given.first()
        {
            let written = branches(id).into_iter().filter_map(|one| match &one.kind {
                ExprKind::Text(id) => Some((id.clone(), one.place)),
                _ => None,
            });
            self.asked.extend(written);
        }
        if let ExprKind::Call { what: Called::BuiltIn { name: "scroll.to", form: SCROLL_TO_ROW }, given } = &e.kind
            && let Some(Some(row)) = given.get(1)
        {
            self.rows.push((Key::of(&row.ty), row.place));
        }
    }

    fn id(&mut self, id: &Expr) {
        for one in branches(id) {
            match &one.kind {
                ExprKind::Text(id) => drop(self.ids.insert(id.clone())),
                _ => self.has_made_ids = true,
            }
        }
    }
}

struct Numbers {
    types: Vec<Option<u32>>,
    constants: Vec<Option<u32>>,
    environments: Vec<Option<u32>>,
    functions: Vec<Option<u32>>,
    components: Vec<Option<u32>>,
    externs: Vec<Option<u32>>,
    events: Vec<Option<u32>>,
    locals: Vec<Option<u32>>,
}

impl Checker<'_> {
    pub fn reached(&mut self, opened: usize) -> Option<Reached> {
        if self.has_error() {
            return None;
        }
        let parts = self.parts();
        let mut open = vec![Part::Component(opened as u32)];
        for id in self.world.components[opened].functions.iter() {
            if self.world.functions[*id].tree.public {
                open.push(Part::Function(*id as u32));
            }
        }
        let mut reached = Reached { opened, parts, all: HashSet::new() };
        let mut seen = Seen::default();
        reached.visit(open, &mut seen)?;
        if let Some(place) = seen.without_type.iter().copied().min_by_key(|place| (place.file, place.start)) {
            self.no_type(place);
            return None;
        }
        self.told_rows(&mut seen);
        self.told_ids(seen);
        if self.has_error() {
            return None;
        }
        Some(reached)
    }

    fn told_rows(&mut self, seen: &mut Seen) {
        if seen.keys.is_empty() {
            return;
        }
        seen.rows.sort_by_key(|(_, place)| (place.file, place.start));
        for (key, place) in seen.rows.iter().filter(|(key, _)| !seen.keys.contains(key)) {
            let of = match key {
                Key::Text => "a text",
                Key::Number => "a number",
            };
            let help = "`row:` takes what stands after `key` in the `for` of the rows";
            let mistake = Mistake::error(*place, format!("No row has {of} as its key")).help(help);
            self.stranger(&format!("row with {of}"), mistake);
        }
    }

    fn told_ids(&mut self, seen: Seen) {
        let Seen { ids, has_made_ids: false, mut asked, .. } = seen else { return };
        asked.sort_by_key(|(_, place)| (place.file, place.start));
        for (id, place) in asked.into_iter().filter(|(id, _)| !ids.contains(id)) {
            let help = match closest(&id, ids.iter().map(String::as_str)) {
                Some(near) => format!("Write `{near:?}`"),
                None => format!("Give it to the view: `.id({})`", self.written(place).trim()),
            };
            let mistake = Mistake::error(place, format!("No view has the id {}", quoted(&id))).help(help);
            self.stranger(&format!("id {id}"), mistake);
        }
    }

    fn parts(&mut self) -> Parts {
        let world = self.world;
        let nil = || Expr { kind: ExprKind::Nil, ty: Type::Nil, place: Place::default() };
        let types = world.types.iter().zip(&mut self.defaults).map(|(item, defaults)| {
            let shape = match &item.shape {
                TypeShape::Record(fields) => Shape::Record(
                    fields
                        .iter()
                        .zip(defaults)
                        .map(|(field, default)| {
                            let is_optional = matches!(field.ty, Type::Optional(_));
                            let default = default.take().or(is_optional.then(nil));
                            Field { name: field.name.text.clone(), ty: field.ty.clone(), default }
                        })
                        .collect(),
                ),
                TypeShape::Enum(cases) => {
                    let cases = cases.iter();
                    Shape::Enum(
                        cases
                            .map(|(name, holds)| EnumCase { name: (*name).to_owned(), holds: holds.clone() })
                            .collect(),
                    )
                }
            };
            Declared { name: item.name.text.clone(), shape, place: item.place }
        });
        let types = types.collect();
        let constants = world.constants.iter().zip(&mut self.constants).map(|(one, value)| {
            let value = value.take()?;
            Some(Constant { name: one.name.text.clone(), value, place: one.place })
        });
        let constants = constants.collect();
        let environments = world.environments.iter().zip(std::mem::take(&mut self.environments));
        let environments = environments.map(|(one, default)| Environment {
            name: one.tree.name.text.clone(),
            ty: one.ty.clone(),
            default,
            place: one.tree.place,
        });
        let environments = environments.collect();
        let mut externs = Vec::with_capacity(world.externs.len());
        for entry in &world.externs {
            let mut parameters = Vec::with_capacity(entry.parameters.len());
            for (parameter, default) in
                entry.parameters.iter().zip(std::mem::take(&mut self.extern_defaults[externs.len()]))
            {
                parameters.push(ExternParameter {
                    name: parameter.name.text.clone(),
                    ty: parameter.ty.clone(),
                    default,
                });
            }
            externs.push(Extern {
                kind: entry.kind,
                library: entry.library.map(str::to_owned),
                file: self.files.name(entry.place.file),
                name: entry.name.text.clone(),
                parameters,
                result: entry.result.clone(),
                place: entry.place,
                is_used: true,
            });
        }
        Parts {
            types,
            constants,
            environments,
            changes_environment: self.changes_environment,
            functions: self.functions.iter_mut().map(|function| function.take().map(|function| *function)).collect(),
            components: self.finished.iter_mut().map(|one| one.take().map(|one| one.component)).collect(),
            externs,
            events: world.events.clone(),
            locals: std::mem::take(&mut self.locals),
        }
    }
}

impl Reached {
    fn visit(&mut self, mut open: Vec<Part>, seen: &mut Seen) -> Option<()> {
        let mut known = HashSet::new();
        while let Some(part) = open.pop() {
            if self.all.insert(part) {
                self.parts.visit(part, &mut open, &mut known, seen)?;
            }
        }
        Some(())
    }

    fn extern_parts(&self) -> impl Iterator<Item = Part> + use<> {
        (0..self.parts.externs.len() as u32).map(Part::Extern)
    }

    pub fn has_unused_externs(&self) -> bool {
        self.extern_parts().any(|part| !self.all.contains(&part))
    }

    pub fn with_unused_externs(mut self) -> Option<Reached> {
        for (one, part) in self.parts.externs.iter_mut().zip(0..) {
            one.is_used = self.all.contains(&Part::Extern(part));
        }
        self.visit(self.extern_parts().collect(), &mut Seen::default())?;
        Some(self)
    }

    pub fn page(self) -> Page {
        self.parts.page(self.opened, &self.all)
    }
}

impl Parts {
    fn visit(&mut self, part: Part, open: &mut Vec<Part>, known: &mut HashSet<LocalId>, seen: &mut Seen) -> Option<()> {
        let mut found = Vec::new();
        let mut see = |id: Id| match id {
            Id::Type(id) => open.push(Part::Type(id.0)),
            Id::Constant(id) => open.push(Part::Constant(id.0)),
            Id::Function(id) => open.push(Part::Function(id.0)),
            Id::Component(id) => open.push(Part::Component(id.0)),
            Id::Extern(id) => open.push(Part::Extern(id.0)),
            Id::Event(id) => open.push(Part::Event(id.0)),
            Id::Local(id) | Id::Named(id) => {
                if known.insert(*id) {
                    found.push(*id);
                }
            }
            Id::Inside(e) => seen.expr(e),
            Id::OfView(id) => seen.id(id),
            Id::RowsOf(item, key) => {
                let ty = key.map_or(&self.locals[item.0 as usize].ty, |key| &key.ty);
                seen.keys.insert(Key::of(ty));
            }
            Id::Environment(EnvironmentName::Declared(id)) | Id::Sets(EnvironmentName::Declared(id)) => {
                open.push(Part::Environment(id.0));
            }
            Id::Environment(EnvironmentName::Own(_)) | Id::Sets(EnvironmentName::Own(_)) => {}
            Id::Awaited(_) | Id::AppText(_) | Id::Outside => {}
        };
        let mut walk = Walk(&mut see);
        match part {
            Part::Type(id) => walk.declared(&mut self.types[id as usize]),
            Part::Constant(id) => walk.expr(&mut self.constants[id as usize].as_mut()?.value),
            Part::Environment(id) => walk.environment(&mut self.environments[id as usize]),
            Part::Function(id) => walk.function(self.functions[id as usize].as_mut()?),
            Part::Component(id) => walk.component(self.components[id as usize].as_mut()?),
            Part::Extern(id) => walk.external(&mut self.externs[id as usize]),
            Part::Event(id) => walk.event(&mut self.events[id as usize]),
        }
        let types = found.into_iter().map(|id| self.locals[id.0 as usize].ty.clone());
        for mut ty in types.collect::<Vec<_>>() {
            Walk(&mut |id| {
                if let Id::Type(id) = id {
                    open.push(Part::Type(id.0));
                }
            })
            .ty(&mut ty);
        }
        Some(())
    }

    fn page(mut self, opened: usize, reached: &HashSet<Part>) -> Page {
        let numbered = |count: usize, part: fn(u32) -> Part| {
            let mut next = 0;
            let ids = (0..count as u32).map(|id| {
                reached.contains(&part(id)).then(|| {
                    next += 1;
                    next - 1
                })
            });
            ids.collect::<Vec<Option<u32>>>()
        };
        let mut order = vec![opened];
        order.extend(
            (0..self.components.len()).filter(|id| *id != opened && reached.contains(&Part::Component(*id as u32))),
        );
        let mut components = vec![None; self.components.len()];
        for (number, id) in order.iter().enumerate() {
            components[*id] = Some(number as u32);
        }
        let mut events = vec![None; self.events.len()];
        let mut in_order = Vec::new();
        for id in &order {
            for event in
                self.components[*id].iter().flat_map(|component| component.events.iter().chain(&component.sends))
            {
                let number = &mut events[event.0 as usize];
                if number.is_none() {
                    *number = Some(in_order.len() as u32);
                    in_order.push(event.0 as usize);
                }
            }
        }
        let mut numbers = Numbers {
            types: numbered(self.types.len(), Part::Type),
            constants: numbered(self.constants.len(), Part::Constant),
            environments: numbered(self.environments.len(), Part::Environment),
            functions: numbered(self.functions.len(), Part::Function),
            components,
            externs: numbered(self.externs.len(), Part::Extern),
            events,
            locals: vec![None; self.locals.len()],
        };
        let mut texts: Vec<AppText> = Vec::new();
        let mut locals: Vec<Local> = Vec::new();
        let old = std::mem::take(&mut self.locals);
        let mut change = |id: Id| numbers.change(id, &old, &mut locals, &mut texts);
        let mut walk = Walk(&mut change);
        let mut types = kept(self.types.into_iter().map(Some), |id| reached.contains(&Part::Type(id)));
        types.iter_mut().for_each(|one| walk.declared(one));
        let mut constants = kept(self.constants, |id| reached.contains(&Part::Constant(id)));
        constants.iter_mut().for_each(|one| walk.expr(&mut one.value));
        let environments = self.environments.into_iter().map(Some);
        let mut environments = kept(environments, |id| reached.contains(&Part::Environment(id)));
        environments.iter_mut().for_each(|one| walk.environment(one));
        let mut externs = kept(self.externs.into_iter().map(Some), |id| reached.contains(&Part::Extern(id)));
        externs.iter_mut().for_each(|one| walk.external(one));
        let owners: Vec<Option<usize>> = {
            let functions = self.functions.iter().enumerate();
            let functions = functions.filter(|(id, _)| reached.contains(&Part::Function(*id as u32)));
            functions.map(|(_, one)| one.as_ref().and_then(|one| one.of).map(|of| of.0 as usize)).collect()
        };
        let mut functions = kept(self.functions, |id| reached.contains(&Part::Function(id)));
        for (function, _) in functions.iter_mut().zip(&owners).filter(|(_, of)| of.is_none()) {
            walk.function(function);
        }
        let mut components = Vec::with_capacity(order.len());
        for id in order {
            components.extend(self.components[id].take().map(|mut component| {
                walk.component(&mut component);
                component
            }));
            for (function, _) in functions.iter_mut().zip(&owners).filter(|(_, of)| **of == Some(id)) {
                walk.function(function);
            }
        }
        let mut events: Vec<Event> = in_order.into_iter().map(|id| self.events[id].clone()).collect();
        events.iter_mut().for_each(|one| walk.event(one));
        for local in &mut locals {
            Walk(&mut |id| {
                if let Id::Type(id) = id {
                    id.0 = numbers.types[id.0 as usize].unwrap_or(id.0);
                }
            })
            .ty(&mut local.ty);
        }
        Page {
            opened: ComponentId(0),
            types,
            constants,
            environments,
            changes_environment: self.changes_environment,
            functions,
            components,
            externs,
            events,
            texts,
            locals,
        }
    }
}

fn kept<T>(all: impl IntoIterator<Item = Option<T>>, is_kept: impl Fn(u32) -> bool) -> Vec<T> {
    all.into_iter().enumerate().filter(|(id, _)| is_kept(*id as u32)).filter_map(|(_, one)| one).collect()
}

impl Numbers {
    fn change(&mut self, id: Id, old: &[Local], locals: &mut Vec<Local>, texts: &mut Vec<AppText>) {
        let renumber = |id: &mut u32, all: &[Option<u32>]| *id = all[*id as usize].unwrap_or(*id);
        match id {
            Id::Type(id) => renumber(&mut id.0, &self.types),
            Id::Constant(id) => renumber(&mut id.0, &self.constants),
            Id::Function(id) => renumber(&mut id.0, &self.functions),
            Id::Component(id) => renumber(&mut id.0, &self.components),
            Id::Extern(id) => renumber(&mut id.0, &self.externs),
            Id::Event(id) => renumber(&mut id.0, &self.events),
            Id::Local(id) | Id::Named(id) => {
                let number = self.locals[id.0 as usize].get_or_insert_with(|| {
                    locals.push(old[id.0 as usize].clone());
                    locals.len() as u32 - 1
                });
                id.0 = *number;
            }
            Id::AppText(e) => texts.extend(app_text(e).filter(|text| {
                !texts.iter().any(|known| {
                    (&known.key, known.values, known.is_plural) == (&text.key, text.values, text.is_plural)
                })
            })),
            Id::Environment(EnvironmentName::Declared(id)) | Id::Sets(EnvironmentName::Declared(id)) => {
                renumber(&mut id.0, &self.environments);
            }
            Id::Environment(EnvironmentName::Own(_))
            | Id::Sets(EnvironmentName::Own(_))
            | Id::Awaited(_)
            | Id::Inside(_)
            | Id::OfView(_)
            | Id::RowsOf(..)
            | Id::Outside => {}
        }
    }
}

fn app_text(e: &Expr) -> Option<AppText> {
    let ExprKind::Call { given, .. } = &e.kind else { return None };
    let Some(Expr { kind: ExprKind::Text(key), .. }) = given.first()?.as_ref() else { return None };
    let is_plural = given.get(1).is_some_and(Option::is_some);
    let values = given.iter().skip(2).flatten().count();
    Some(AppText { key: key.clone(), values, is_plural, place: e.place })
}
