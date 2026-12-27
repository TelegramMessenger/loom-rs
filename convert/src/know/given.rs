use std::collections::{BTreeSet, HashMap};

use loom_compiler::next::syntax::{self as new, Name, TypeKind, TypeName};
use loom_compiler::next::table;

use super::calls::{bind, filled};
use super::ty::Ty;
use super::{Declared, DeclaredShape, Know, Owner, SlotKind, Use, matched_by};
use crate::old::tree::{Argument, Item, Shape, ViewCall};
use crate::write::{is_a_views, message_name, name_before, picked};

impl<'a> Know<'a> {
    pub(super) fn declare_converted(&mut self) {
        let project = self.project();
        let first = self.declared.len();
        let each = || {
            let trees =
                project.sources.iter().enumerate().filter_map(|(at, source)| Some((at, source.converted.as_ref()?)));
            trees.flat_map(|(at, tree)| tree.declarations.iter().map(move |declaration| (at, declaration)))
        };
        for (file, declaration) in each() {
            let (name, shape) = match declaration {
                new::Declaration::Record(record) => (&record.name, DeclaredShape::Record(Vec::new())),
                new::Declaration::Enum(it) => (&it.name, DeclaredShape::Enum(Vec::new())),
                _ => continue,
            };
            self.declared.push(Declared { name: name.text.clone(), file, shape });
        }
        let mut shapes = Vec::new();
        for (file, declaration) in each() {
            shapes.push(match declaration {
                new::Declaration::Record(record) => DeclaredShape::Record(
                    record.fields.iter().map(|f| (f.name.text.clone(), self.written(file, &f.ty, &[]))).collect(),
                ),
                new::Declaration::Enum(it) => DeclaredShape::Enum(
                    it.cases
                        .iter()
                        .map(|case| (case.name.text.clone(), case.holds.as_ref().map(|ty| self.written(file, ty, &[]))))
                        .collect(),
                ),
                _ => continue,
            });
        }
        for (declared, shape) in self.declared[first..].iter_mut().zip(shapes) {
            declared.shape = shape;
        }
    }

    pub fn written(&self, file: usize, name: &TypeName, generics: &[Name]) -> Ty {
        let one = |of: &TypeName| self.written(file, of, generics);
        match &name.kind {
            TypeKind::List(of) => Ty::list(one(of)),
            TypeKind::Dictionary(of) => Ty::map(one(of)),
            TypeKind::Optional(of) => Ty::optional(one(of)),
            TypeKind::Function(..) => Ty::Function,
            TypeKind::Named { library: Some(alias), name } => {
                let at = self.project().alias(file, &alias.text);
                at.and_then(|at| self.exact_type(at, &name.text)).map_or(Ty::Unknown, Ty::Declared)
            }
            TypeKind::Named { library: None, name } => match name.text.as_str() {
                text if generics.iter().any(|g| g.text == text) => Ty::Generic(text.into()),
                "string" => Ty::Text,
                "int" => Ty::Int,
                "number" => Ty::Number,
                "bool" => Ty::Bool,
                "date" => Ty::Date,
                "px" => Ty::Px,
                "color" => Ty::Color,
                "image" => Ty::Image,
                "font" => Ty::Font,
                "Timer" => Ty::Timer,
                "curve" => Ty::BuiltIn("curve"),
                text => match self.exact_type(file, text) {
                    Some(id) => Ty::Declared(id),
                    None => table::shape(text).map_or(Ty::Unknown, |shape| Ty::BuiltIn(shape.name)),
                },
            },
        }
    }

    pub(super) fn converted_view(&mut self, file: usize, component: &'a new::Component, call: &'a ViewCall) {
        let owner = Owner::Component(file, component.name.text.clone());
        self.reach().calls.insert(owner.clone());
        for (at, event) in self.events_under(owner) {
            let given: Vec<(String, Ty)> =
                event.parameters.iter().map(|p| (p.name.text.clone(), self.written(at, &p.ty, &[]))).collect();
            let known = self.old_names(&event.name.text).next().unwrap_or_else(|| event.name.text.clone());
            self.sent(self.scope.file, &known, given);
        }
        let names = component.parameters.iter().map(|parameter| &*parameter.name.text);
        for (parameter, argument) in component.parameters.iter().zip(matched_by(names, &call.arguments)) {
            let Some(e) = argument.and_then(Argument::expr) else {
                self.needs_state(parameter);
                continue;
            };
            let want = self.written(file, &parameter.ty, &[]);
            self.expr(e, want.plain());
            if parameter.binding {
                self.changes(e);
            }
        }
    }

    fn needs_state(&mut self, parameter: &new::Parameter) {
        if parameter.default.is_some() {
            return;
        }
        if let Some(Use::Slot(at)) = self.lookup(&parameter.name.text) {
            let want = self.written(self.scope.file, &parameter.ty, &[]);
            self.wants(at, &want);
            self.slots[at].is_used = true;
            if parameter.binding {
                self.mark_changed(at);
            }
            if matches!(self.slots[at].kind, SlotKind::State(_)) {
                *self.reach().handed.entry(at).or_default() |= parameter.binding;
            }
        }
    }

    fn events_under(&self, owner: Owner) -> Vec<(usize, &'a new::Event)> {
        let project = self.project();
        let under = self.reached(&owner).calls;
        let events = under.into_iter().chain([owner]).filter_map(|owner| match owner {
            Owner::Component(file, name) => Some((file, name)),
            _ => None,
        });
        let events = events.flat_map(|(file, name)| {
            let declarations = project.sources[file].converted.iter().flat_map(|tree| &tree.declarations);
            let component = declarations.filter_map(move |declaration| match declaration {
                new::Declaration::Component(component) if component.name.text == name => Some(component),
                _ => None,
            });
            component.flat_map(|component| &component.members).filter_map(move |member| match member {
                new::Member::Event(event) => Some((file, event)),
                _ => None,
            })
        });
        events.collect()
    }

    pub(super) fn find_taken(&mut self) {
        let sources = self.project().sources.iter();
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for item in sources.flat_map(|source| &source.tree.items) {
            match item {
                Item::Handler(handler) => taken.insert(handler.name.text.clone()),
                Item::Function(function) => taken.insert(function.name.text.clone()),
                Item::State(state) => taken.insert(state.name.text.clone()),
                Item::Component(component) => {
                    taken.extend(component.parameters.iter().map(|parameter| parameter.name.text.clone()));
                    continue;
                }
                _ => continue,
            };
        }
        let sends = self
            .reaches
            .iter()
            .filter(|(owner, _)| owner.file().is_some_and(|file| self.project().sources[file].converted.is_none()));
        taken.extend(sends.flat_map(|(_, reach)| reach.sends.iter().map(|name| message_name(name))));
        self.taken = taken;
    }

    pub fn picked_name(&self, name: &str) -> String {
        picked(&message_name(name)).find(|name| !self.taken.contains(name)).expect("one is free")
    }

    pub fn sent_name(&self, name: &str) -> String {
        let new = message_name(name);
        if is_a_views(&new) { self.picked_name(name) } else { new }
    }

    pub fn is_converted_event(&self, component: &Owner, name: &str) -> bool {
        self.events_under(component.clone()).iter().any(|(_, event)| event.name.text == name)
    }

    pub fn names_heard(&self, component: &Owner, name: &str) -> BTreeSet<String> {
        let declared = self.events_under(component.clone()).into_iter().map(|(_, event)| &event.name.text);
        let mut names: BTreeSet<String> = declared.filter(|event| is_named(name, event)).cloned().collect();
        let sources = &self.project().sources;
        let under = self.reached(component).calls.into_iter().chain([component.clone()]);
        let is_old = |owner: &Owner| owner.file().is_some_and(|file| sources[file].converted.is_none());
        let is_sent = under.filter(is_old).any(|owner| {
            matches!(&owner, Owner::Function(_, called) if called == name)
                || self.reaches.get(&owner).is_some_and(|reach| reach.sends.contains(name))
        });
        if is_sent {
            names.insert(self.sent_name(name));
        }
        names
    }

    pub(super) fn old_names(&self, event: &str) -> impl Iterator<Item = String> {
        let items = self.project().sources.iter().flat_map(|source| &source.tree.items);
        items.filter_map(move |item| match item {
            Item::Handler(handler) => {
                let name = &handler.name.text;
                is_named(name, event).then(|| name.clone())
            }
            _ => None,
        })
    }

    pub(super) fn converted_result(
        &mut self,
        file: usize,
        function: &'a new::Function,
        arguments: &'a [Argument],
    ) -> Ty {
        let mut generic = HashMap::new();
        let names = function.parameters.iter().map(|parameter| &*parameter.name.text);
        for (parameter, argument) in function.parameters.iter().zip(matched_by(names, arguments)) {
            let Some(e) = argument.and_then(Argument::expr) else {
                self.needs_state(parameter);
                continue;
            };
            let want = self.written(file, &parameter.ty, &function.generics);
            let given = self.expr(e, &filled(&want, &HashMap::new()));
            bind(&want, &given, &mut generic);
        }
        self.result_of(file, function, &generic)
    }

    pub(super) fn result_of(&self, file: usize, function: &new::Function, generic: &HashMap<String, Ty>) -> Ty {
        let result = function.result.as_ref().map(|ty| self.written(file, ty, &function.generics));
        filled(&result.unwrap_or_default(), generic)
    }

    pub(super) fn case_of(&self, id: usize, case: &str) -> Option<&'a str> {
        let project = self.project();
        let Declared { name, file, .. } = &self.declared[id];
        let source = &project.sources[*file];
        let old = source.tree.items.iter().find_map(|item| match item {
            Item::Type(ty) if ty.name.text == *name => match &ty.shape {
                Shape::Enum(cases) => cases.iter().map(|(name, _)| &*name.text).find(|name| *name == case),
                Shape::Record(_) => None,
            },
            _ => None,
        });
        old.or_else(|| {
            source.converted.iter().flat_map(|tree| &tree.declarations).find_map(|declaration| match declaration {
                new::Declaration::Enum(it) if it.name.text == *name => {
                    it.cases.iter().map(|known| &*known.name.text).find(|name| *name == case)
                }
                _ => None,
            })
        })
    }
}

fn is_named(old: &str, event: &str) -> bool {
    let name = message_name(old);
    name == event || name_before(event) == Some(&name)
}
