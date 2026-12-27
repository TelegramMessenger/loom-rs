use std::collections::BTreeSet;

use loom_compiler::next::keys::Press;
use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{
    Block, BlockBody, CodeKind, Component, Constant, Declaration, Enum, EnumCase, Event, Expr, ExprKind, Field,
    Function, FunctionBody, Handler, Hears, Import, Member, Modifier, Name, Overlap, Parameter, Record, State,
    Statement, TypeName, View,
};
use loom_compiler::next::table::{self, ShapeKind};

use super::keyed::{self, Facts};
use super::make::{self, labelled, made, plain};
use super::modifiers::is_cancel;
use super::names::Holder;
use super::types::{capital, own_view};
use super::usual::Usual;
use super::{Draft, Writer, free_name};
use crate::know::ty::Ty;
use crate::know::{DeclaredShape, Owner};
use crate::old::tree::{self, Body, ExprKind as Old, Item, Shape, Word};
use crate::report::Level;

const SETTING: &str = "a setting of the page";
pub const COLORED: &str = "a text that is a color now";
const SECONDS: &str = "seconds";
const KEYS: &str = "a key that the page hears";
const OWN: &str = "a state that may come from the app";

#[derive(Default)]
struct Head {
    parameters: Vec<Parameter>,
    members: Vec<Member>,
    outer: Vec<Modifier>,
    own: Vec<String>,
    given: Vec<String>,
    bound: Vec<String>,
    settings: Vec<String>,
}

impl<'a> Writer<'a> {
    pub fn page(&mut self) -> Draft {
        let project = self.project;
        let source = &project.sources[self.file];
        let items = &source.tree.items;
        let mut draft = Draft::default();
        for path in &source.missing {
            let (reason, what) = match path.strip_prefix("loom:") {
                Some(name) => ("a module that goes", format!("the module loom:{name} left the language")),
                None => ("an import that isn't there", format!("the file {path} wasn't given to the converter")),
            };
            self.note(1, Level::Ask, reason, &what);
        }
        let views: Vec<&'a tree::View> = items
            .iter()
            .filter_map(|item| match item {
                Item::View(view) => Some(view),
                _ => None,
            })
            .collect();
        let has_state = items.iter().any(|item| match item {
            Item::State(state) => self.is_lifted(state),
            Item::Handler(_) => true,
            _ => false,
        });
        let is_page = !views.is_empty() || (has_state && !source.is_shared);
        let mut head = Head::default();
        for item in items {
            self.here = place_of(item);
            self.ask_types(item);
            self.item(item, is_page, &mut head, &mut draft);
        }
        if !head.settings.is_empty() {
            let what = format!("a page has no settings now, so the app sets these: {}", head.settings.join(", "));
            self.note(1, Level::Ask, SETTING, &what);
        }
        if is_page {
            self.here = Place::default();
            let component = self.page_component(head, &views);
            draft.declarations.push(Declaration::Component(component));
        }
        self.here = Place::default();
        let moved: Vec<Declaration> = self.moved_here().collect();
        draft.declarations.splice(0..0, moved);
        let records = self.new_records(&draft);
        draft.declarations.splice(0..0, records);
        draft
    }

    fn ask_types(&mut self, item: &Item) {
        let mut names: Vec<&tree::TypeName> = Vec::new();
        let mut generics: &[Name] = &[];
        match item {
            Item::State(state) => names.extend(&state.ty),
            Item::Component(component) => names.extend(component.parameters.iter().filter_map(|p| p.ty.as_ref())),
            Item::Function(function) => {
                generics = &function.generics;
                names.extend(function.parameters.iter().filter_map(|p| p.ty.as_ref()).chain(&function.result));
            }
            Item::Type(ty) => match &ty.shape {
                Shape::Record(fields) => names.extend(fields.iter().map(|(_, ty)| ty)),
                Shape::Enum(cases) => names.extend(cases.iter().filter_map(|(_, ty)| ty.as_ref())),
            },
            _ => {}
        }
        while let Some(name) = names.pop() {
            match &name.kind {
                tree::TypeKind::List(of) | tree::TypeKind::Optional(of) => names.push(of),
                tree::TypeKind::Dictionary(key, of) => names.extend([&**key, of]),
                tree::TypeKind::Named { name: text, .. } => {
                    if self.know.named(self.file, name, generics) == Ty::Unknown {
                        let what = format!(
                            "no type is called {}: if its file is converted, it may be Span or have another name now",
                            text.text
                        );
                        self.ask(name.place, "a type that nothing declares", &what);
                    }
                }
            }
        }
    }

    fn item(&mut self, item: &'a Item, is_page: bool, head: &mut Head, draft: &mut Draft) {
        match item {
            Item::Library(_) | Item::View(_) => {}
            Item::Import { path, alias, place } => {
                let import = Import { alias: alias.clone(), path: path.text.clone(), place: *place };
                if !path.text.starts_with("loom:") {
                    draft.imports.push(import);
                }
            }
            Item::Title { text, place } => {
                let name = self.page_name();
                if capital(&text.text) != name {
                    let what = format!("the title \"{}\" is left out: the page is called {name}", text.text);
                    self.tell(*place, Level::Info, "a title", &what);
                }
            }
            Item::Meta { name, value, place } => self.setting(name, value, *place, head),
            Item::Type(ty)
                if self.know.type_id(self.file, &ty.name.text).is_some_and(|id| self.know.spans.contains(&id)) =>
            {
                self.span_record(ty);
            }
            Item::Type(ty) => draft.declarations.extend(self.declared_here(ty)),
            Item::State(state) => self.state(state, is_page, head, draft),
            Item::Handler(handler) => self.handled(handler, head),
            Item::Function(function) => {
                let owner = Owner::Function(self.file, function.name.text.clone());
                let reads = self.know.reached(&owner).reads;
                let has_state = reads.iter().any(|at| self.whole.lifted.contains(at));
                let is_free = self.whole.outside.contains(&owner)
                    || (!self.know.is_action(&owner) && !has_state && !self.acts(function));
                let is_member = is_page && !is_free;
                let function = self.function(function, owner);
                if is_member {
                    head.members.push(Member::Function(function));
                } else {
                    draft.declarations.push(Declaration::Function(function));
                }
            }
            Item::Component(component) => {
                let component = self.component(component);
                draft.declarations.push(Declaration::Component(component));
            }
            Item::Shader { name, place, .. } => {
                let what = format!("the shader {} has no new form", name.text);
                self.ask(*place, "a shader", &what);
            }
            Item::Asset { kind, name, place, .. } => {
                let what = format!("{} {} has no new form: the app gives its {}s", kind.text, name.text, kind.text);
                self.ask(*place, "an asset that a page declares", &what);
            }
        }
    }

    fn acts(&self, function: &tree::Function) -> bool {
        matches!(function.body, Body::Actions(_)) && matches!(self.know.result(function), Ty::Unknown)
    }

    fn page_name(&self) -> String {
        let source = &self.project.sources[self.file];
        let file = source.name.rsplit('/').next().unwrap_or(&source.name);
        let base = capital(file.strip_suffix(".loom").unwrap_or(file));
        let base = if base.is_empty() { "Page".into() } else { base };
        let is_taken = table::view(&base).is_some()
            || table::shape(&base).is_some()
            || self.project.component(self.file, &base).is_some()
            || self.project.converted_component(self.file, &base).is_some()
            || self.whole.homes.is_name_of(self.know, self.file, &base)
            || self.whole.records.all.iter().any(|record| record.name == base);
        if is_taken { format!("{base}Page") } else { base }
    }

    fn setting(&mut self, name: &'a Name, value: &'a tree::Expr, place: Place, head: &mut Head) {
        if name.text == "structuralAnimation" {
            if matches!(value.kind, Old::Number(n, _) if n <= 0.0) || matches!(value.kind, Old::Bool(false) | Old::Nil)
            {
                return;
            }
            let seconds = self.number(value);
            let arguments = vec![plain(make::choice("easeOut", vec![plain(seconds)]))];
            let name = make::name("contentAnimation");
            head.outer.push(Modifier { name, arguments, block: None, place });
            return;
        }
        if name.text == "background" {
            let what = "meta background has no new form: give the outermost view .background, or let the app set it";
            self.ask(place, SETTING, what);
            return;
        }
        head.settings.push(name.text.clone());
    }

    fn span_record(&mut self, ty: &'a tree::Type) {
        let Shape::Record(fields) = &ty.shape else { return };
        let Some(ShapeKind::Record(known)) = table::shape("Span").map(|shape| &shape.kind) else { return };
        let is_there = |name: &str| known.iter().any(|field| field.name == name);
        let (mut new, mut gone) = (Vec::new(), Vec::new());
        for (name, _) in fields {
            let now = match name.text.as_str() {
                "mono" | "rounded" => "design",
                name => super::types::span_field(name),
            };
            match is_there(now) {
                true if now == name.text => {}
                true => new.push(format!("{} is {now}", name.text)),
                false => gone.push(name.text.clone()),
            }
        }
        let name = &ty.name.text;
        let changes = if new.is_empty() { String::new() } else { format!(", where {}", new.join(", ")) };
        self.look(ty.place, "a record for a text's spans", &format!("`{name}` is the language's Span now{changes}"));
        if !gone.is_empty() {
            let what = format!("`{name}` is the language's Span now, and that has no {}", gone.join(", "));
            self.ask(ty.place, "a record for a text's spans", &what);
        }
    }

    fn declared_here(&mut self, ty: &'a tree::Type) -> Option<Declaration> {
        let name = &ty.name.text;
        let id = self.know.own_type(self.file, name)?;
        let homes = &self.whole.homes;
        if !homes.is_written(self.know, id) || homes.file(id) != self.file {
            let seen = homes.seen(self.know, self.file, id)?;
            let (new, home) = (homes.own_name(seen), &self.project.sources[homes.file(seen)].name);
            let what = if new == name { String::new() } else { format!(", as {new}") };
            let what =
                format!("{name} is declared in {home}{what}, which uses it too: its C# class is that file's now");
            self.look(ty.place, "a type that another file uses", &what);
            self.ask_changed(ty, seen);
            return None;
        }
        Some(self.declared(id, ty))
    }

    fn moved_here(&mut self) -> impl Iterator<Item = Declaration> + use<'a, '_> {
        let moved: Vec<usize> = self.whole.homes.moved_to(self.file).collect();
        moved.into_iter().filter_map(|id| {
            let declared = &self.know.declared[id];
            let ty = self.project.sources[declared.file].tree.items.iter().find_map(|item| match item {
                Item::Type(ty) if ty.name.text == declared.name => Some(ty),
                _ => None,
            })?;
            Some(self.declared(id, ty))
        })
    }

    fn declared(&mut self, id: usize, ty: &'a tree::Type) -> Declaration {
        let new = self.whole.homes.own_name(id).to_owned();
        if new != ty.name.text {
            let whose = if table::shape(&ty.name.text).is_some() { "the language" } else { "what this file sees" };
            let from = &self.project.sources[self.know.declared[id].file].name;
            let what = format!("{whose} has a {0} already, so the {0} of {from} is {new}", ty.name.text);
            self.look(self.own_place(ty.name.place), "a type with a new name", &what);
        }
        let type_name = Name { text: new, place: ty.name.place };
        let shape = Some(&self.know.declared[id].shape);
        self.ask_colors(id, ty);
        match (&ty.shape, shape) {
            (Shape::Record(fields), Some(DeclaredShape::Record(types))) => {
                let made = fields.iter().zip(types).map(|((name, written), (_, ty))| {
                    let place = written.place;
                    self.known_type(ty, self.own_place(place), &name.text);
                    let ty = self.placed_type(ty, place);
                    Field { name: name.clone(), ty, default: None, place: name.place.to(place) }
                });
                let fields = made.collect();
                Declaration::Record(Record { name: type_name, fields, place: ty.place })
            }
            (Shape::Enum(cases), Some(DeclaredShape::Enum(types))) => {
                let cases = cases.iter().zip(types).map(|((name, written), (_, ty))| {
                    let place = written.as_ref().map_or(name.place, |written| name.place.to(written.place));
                    let holds = ty.as_ref().map(|ty| self.type_name(ty));
                    EnumCase { name: name.clone(), holds, place }
                });
                Declaration::Enum(Enum { name: type_name, cases: cases.collect(), place: ty.place })
            }
            _ => Declaration::Record(Record { name: type_name, fields: Vec::new(), place: ty.place }),
        }
    }

    fn ask_changed(&mut self, ty: &tree::Type, seen: usize) {
        let (Shape::Record(written), DeclaredShape::Record(fields)) = (&ty.shape, &self.know.declared[seen].shape)
        else {
            return;
        };
        let changed = written.iter().zip(fields).filter(|((_, was), (_, now))| {
            let was = self.know.named(self.file, was, &[]);
            was.plain() != now.plain() && crate::know::colors::meant(&was, now).is_some()
        });
        let named: Vec<String> = changed.map(|(_, (name, now))| format!("`{name}`, {}", what_it_is(now))).collect();
        self.ask_for(ty, &named);
    }

    fn ask_colors(&mut self, id: usize, ty: &tree::Type) {
        let Some(DeclaredShape::Record(fields)) = self.know.declared.get(id).map(|declared| &declared.shape) else {
            return;
        };
        let changed = |(name, _): &&(String, Ty)| self.know.colored.contains(&(id, name.clone()));
        let named = fields.iter().filter(changed).map(|(name, ty)| format!("`{name}`, {}", what_it_is(ty)));
        let named: Vec<String> = named.collect();
        self.ask_for(ty, &named);
    }

    fn ask_for(&mut self, ty: &tree::Type, named: &[String]) {
        if !named.is_empty() {
            let (name, named) = (&ty.name.text, named.join("; "));
            let what =
                format!("{name} held texts or numbers for these, so have the app give what they are now: {named}");
            self.ask(self.own_place(ty.name.place), COLORED, &what);
        }
    }

    fn own_place(&self, place: Place) -> Place {
        if place.file as usize == self.file { place } else { Place::default() }
    }

    fn known_type(&mut self, ty: &Ty, place: Place, name: &str) {
        if !self.is_told(ty) {
            let what = format!("nothing says what `{name}` holds: write its type");
            self.ask(place, "a type that nothing says", &what);
        }
    }

    fn new_records(&mut self, draft: &Draft) -> Vec<Declaration> {
        let mine: Vec<_> =
            self.whole.records.all.iter().filter(|r| r.file == self.file && r.declared.is_none()).cloned().collect();
        let mut text =
            format!("{:?}{:?}", draft.declarations, self.code.values().map(|c| &c.parameters).collect::<Vec<_>>());
        for code in self.code.values() {
            let types = code.parameters.iter().map(|(_, ty)| ty).chain([&code.result]);
            for ty in types {
                text += &format!("{:?}", self.type_name(ty));
            }
        }
        let mut out: Vec<Declaration> = Vec::new();
        let mut left = mine;
        loop {
            let is_used = |name: &str| text.contains(&format!("\"{name}\""));
            let Some(at) = left.iter().position(|record| is_used(&record.name)) else { break };
            let record = left.remove(at);
            self.note_defaults(&record);
            let fields = record.fields.iter().map(|field| {
                let ty = record.kind(field);
                let place = self.unsaid.get(&field.name).copied().unwrap_or_default();
                self.known_type(&ty, place, &format!("{}.{}", record.name, field.name));
                let default = if field.is_always || record.is_open {
                    None
                } else {
                    self.empty(&ty).filter(|_| !ty.is_optional())
                };
                let ty = self.type_name(&ty);
                Field { name: make::name(&field.name), ty, default, place: Place::default() }
            });
            let fields: Vec<Field> = fields.collect();
            let made = Record { name: make::name(&record.name), fields, place: Place::default() };
            text += &format!("{made:?}");
            out.push(Declaration::Record(made));
        }
        out
    }

    fn note_defaults(&mut self, record: &super::types::Record) {
        let has_default = |field: &&crate::know::ty::Field| {
            let ty = record.kind(field);
            !field.is_always && !record.is_open && !ty.is_optional() && self.empty(&ty).is_some()
        };
        let names: Vec<_> = record.fields.iter().filter(has_default).map(|field| format!("`{}`", field.name)).collect();
        if names.is_empty() {
            return;
        }
        let place = record.fields.iter().find_map(|field| self.unsaid.get(&field.name)).copied().unwrap_or_default();
        let what = format!(
            "some rows of {} lack {}: it was nil there, and is empty or false now",
            record.name,
            names.join(", ")
        );
        self.look(place, "a field that some rows lack", &what);
    }

    fn state(&mut self, state: &'a tree::State, is_page: bool, head: &mut Head, draft: &mut Draft) {
        let Some(at) = self.know.slot_at(&state.name) else { return };
        let is_the_apps = state.word != Word::Let
            && state.source.is_none()
            && self.project.is_apps(self.file, &state.name.text) != Some(false);
        let is_plain = matches!(self.know.slots[at].ty.plain(), Ty::Color | Ty::List(_) | Ty::BuiltIn(_));
        let is_new = is_the_apps && (state.ty.is_none() || !is_plain);
        if let Some(now) = color_now(&self.know.slots[at].ty).filter(|_| self.know.slots[at].is_colored || is_new) {
            let what = format!("`{}` is {now} now: have the app give one", state.name.text);
            self.ask(state.place, COLORED, &what);
        }
        let owner = Owner::State(self.file, state.name.text.clone());
        self.owner = Owner::Page(self.file);
        let slot = &self.know.slots[at];
        let (ty, is_changed) = (slot.ty.clone(), slot.is_changed || slot.is_bound);
        let name = Name { text: self.renamed(&state.name.text), place: state.name.place };
        let place = state.place;
        if state.word == Word::Let && ty.plain() == &Ty::BuiltIn("Timing") {
            let (seconds, result) = self.timed();
            let value = self.timing(&state.first, Some(&make::named(SECONDS)));
            draft.declarations.push(Declaration::Function(Function {
                public: false,
                waits: false,
                name,
                generics: Vec::new(),
                parameters: vec![seconds],
                result: Some(result),
                body: FunctionBody::Value(value),
                place,
            }));
            return;
        }
        let first = self.value(&state.first, &ty);
        if state.word == Word::Let && state.source.is_none() {
            let written = self.needed_type(&ty, &state.first, state.ty.as_ref(), &state.name.text);
            let constant = Constant { name, ty: written, value: first, place };
            if self.whole.lifted.contains(&at) && is_page {
                head.members.push(Member::Let(constant));
            } else {
                draft.declarations.push(Declaration::Constant(constant));
            }
            return;
        }
        if !is_page {
            let what = format!("the state `{}` is in a file that isn't a page: move it into the page", name.text);
            self.ask(place, "a state outside a page", &what);
        }
        let reads = self.know.reached(&owner).reads;
        let is_worked_out = reads.iter().any(|read| *read != at && self.whole.lifted.contains(read));
        if let Some(from) = &state.source {
            let was = std::mem::replace(&mut self.called_as, CodeKind::Source);
            let source = self.value(from, &ty);
            self.called_as = was;
            if matches!(source.kind, ExprKind::Member { .. }) {
                head.members.push(Member::Let(Constant { name, ty: None, value: source, place }));
                return;
            }
            if state.is_clock() {
                let first = make::call(make::dotted("time.now"), Vec::new());
                let state = State { kept: false, name, ty: None, once: false, first, source: Some(source), place };
                head.members.push(Member::State(state));
                return;
            }
            let written = self.needed_type(&ty, &state.first, state.ty.as_ref(), &state.name.text);
            let state = State { kept: false, name, ty: written, once: false, first, source: Some(source), place };
            head.members.push(Member::State(state));
            return;
        }
        let is_given = self.project.is_apps(self.file, &state.name.text);
        if !is_changed && !is_worked_out {
            let place = state.name.place;
            if is_given == Some(false) {
                let what = format!(
                    "nothing changes `{0}`, and the app's code has no such name, so it is a let: \
                                    if the app sets it, make it a parameter",
                    name.text
                );
                self.ask(place, "a state that nobody sets", &what);
                let written = self.needed_type(&ty, &state.first, state.ty.as_ref(), &state.name.text);
                head.members.push(Member::Let(Constant { name, ty: written, value: first, place: state.place }));
                return;
            }
            if is_given == Some(true) {
                head.given.push(name.text.clone());
            }
            let written = match &state.ty {
                Some(was) => self.placed_type(&ty, was.place),
                None => self.told_type(&ty, place, &name.text),
            };
            let parameter = Parameter { binding: false, name, ty: written, default: Some(first), place: state.place };
            head.parameters.push(parameter);
            return;
        }
        let is_measured = is_changed && ty.plain() == &Ty::BuiltIn("Frame");
        if is_measured && is_given == Some(true) {
            let what = format!(
                "`{}` is filled by a .geometry, so it is the page's own state: make it a $parameter if the app reads it",
                name.text
            );
            self.look(place, "a state that a view's place fills", &what);
        }
        if is_changed && !is_worked_out && !is_measured && is_given == Some(true) {
            let written = match &state.ty {
                Some(was) => self.placed_type(&ty, was.place),
                None => self.told_type(&ty, state.name.place, &name.text),
            };
            head.bound.push(format!("`{}`", name.text));
            head.parameters.push(Parameter { binding: true, name, ty: written, default: None, place });
            return;
        }
        if is_given.is_none() && is_changed {
            head.own.push(name.text.clone());
        }
        if !is_changed {
            let what = format!("`{}` is worked out once, as before: write `let` if it should follow", name.text);
            self.look(place, "a state that starts from another", &what);
        }
        let written = self.needed_type(&ty, &state.first, state.ty.as_ref(), &state.name.text);
        head.members.push(Member::State(State {
            kept: false,
            name,
            ty: written,
            once: is_worked_out,
            first,
            source: None,
            place,
        }));
    }

    fn timed(&self) -> (Parameter, TypeName) {
        let (name, ty) = (make::name(SECONDS), self.type_name(&Ty::Number));
        let seconds = Parameter { binding: false, name, ty, default: None, place: Place::default() };
        (seconds, self.type_name(&Ty::BuiltIn("curve")))
    }

    fn parameters(&mut self, parameters: &'a [tree::Parameter], owner: &Owner) -> Vec<Parameter> {
        let mut out = Vec::new();
        for parameter in parameters {
            let mut ty = self.slot_type(&parameter.name);
            let binding = matches!(owner, Owner::Component(..)) && self.know.callers_bind(&parameter.name);
            let is_nil = parameter.default.as_ref().is_some_and(|e| matches!(e.kind, Old::Nil));
            let is_blank = ty == Ty::Image && parameter.default.as_ref().is_some_and(|e| e.text() == Some(""));
            if (is_nil || is_blank) && !ty.is_optional() {
                ty = Ty::optional(ty);
            }
            let default = match &parameter.default {
                Some(_) if binding => {
                    let what = format!(
                        "`{}` is a $parameter now and has no default: every call gives it",
                        parameter.name.text
                    );
                    self.look(parameter.place, "a parameter that a component changes", &what);
                    None
                }
                Some(_) if is_blank => Some(made(ExprKind::Nil)),
                Some(e) => Some(self.value(e, &ty)),
                None => None,
            };
            let name = Name { text: self.renamed(&parameter.name.text), place: parameter.name.place };
            let written = match &parameter.ty {
                Some(was) if self.is_told(&ty) => self.placed_type(&ty, was.place),
                _ => self.told_type(&ty, parameter.name.place, &name.text),
            };
            out.push(Parameter { binding, name, ty: written, default, place: parameter.place });
        }
        out
    }

    fn returned(&mut self, value: &tree::Expr, result: &Ty) -> Expr {
        match result {
            Ty::Color => self.or_usual(value, result, Usual::Blank),
            _ => self.value(value, result),
        }
    }

    fn function(&mut self, function: &'a tree::Function, owner: Owner) -> Function {
        self.owner = owner.clone();
        let mut parameters = self.parameters(&function.parameters, &owner);
        parameters.extend(self.state_parameters(&owner, &function.parameters, function.place));
        let result = self.know.result(function);
        let was = std::mem::replace(&mut self.returns, result.clone());
        let timed = (result.plain() == &Ty::BuiltIn("Timing")).then(|| self.timed());
        let body = match &function.body {
            Body::Value(value) if timed.is_some() => {
                FunctionBody::Value(self.timing(value, Some(&make::named(SECONDS))))
            }
            Body::Value(value) => FunctionBody::Value(self.returned(value, &result)),
            Body::Block { lets, value } => {
                let mut body: Vec<Statement> = lets.iter().map(|local| Statement::Let(self.constant(local))).collect();
                let place = value.place;
                body.push(Statement::Return { value: Some(self.returned(value, &result)), place });
                FunctionBody::Actions(body)
            }
            Body::Actions(body) => FunctionBody::Actions(self.statements(body)),
        };
        self.returns = was;
        self.owner = Owner::Page(self.file);
        let gives = !matches!(function.body, Body::Actions(_)) || result != Ty::Unknown;
        let result = match &function.result {
            Some(was) => Some(self.placed_type(&result, was.place)),
            None if timed.is_some() => timed.map(|(seconds, result)| {
                parameters.push(seconds);
                result
            }),
            None if gives => Some(self.told_type(&result, function.name.place, &function.name.text)),
            None => None,
        };
        Function {
            public: false,
            waits: function.waits || matches!(&body, FunctionBody::Actions(body) if keyed::waits(body)),
            name: Name { text: self.function_name(&function.name.text), place: function.name.place },
            generics: function.generics.clone(),
            parameters,
            result,
            body,
            place: function.place,
        }
    }

    fn component(&mut self, component: &'a tree::Component) -> Component {
        let owner = Owner::Component(self.file, component.name.text.clone());
        self.owner = owner.clone();
        let mut parameters = self.parameters(&component.parameters, &owner);
        parameters.extend(self.state_parameters(&owner, &component.parameters, component.place));
        let mut members = Vec::new();
        let reach = self.know.reaches.get(&owner).cloned().unwrap_or_default();
        let called = reach.calls.iter().filter_map(|call| match call {
            Owner::Function(file, name) if self.know.is_action(call) => {
                self.project.function(*file, name).map(|(_, function)| (name.clone(), function))
            }
            _ => None,
        });
        let called: Vec<_> = called.collect();
        for (name, function) in &called {
            let given: Vec<_> =
                function.parameters.iter().map(|p| (p.name.text.clone(), self.slot_type(&p.name))).collect();
            let needed = given.len();
            members.push(self.event(&self.know.sent_name(name), given, needed, component.place));
        }
        for name in &reach.sends {
            if called.iter().any(|(known, _)| known == name) {
                let what =
                    format!("{} sends `{name}` and calls the function `{name}`: rename one", component.name.text);
                self.ask(component.place, "an event and a function with one name", &what);
                continue;
            }
            let given = self.event_parameters(name);
            let needed = self.needed(name);
            members.push(self.event(&self.know.sent_name(name), given, needed, component.place));
        }
        let mut views: Vec<View> = component
            .views
            .iter()
            .flat_map(|view| self.views_in(Holder::Unknown, std::slice::from_ref(view)))
            .collect();
        let first = views.iter().position(|view| !matches!(view, View::Let(_))).unwrap_or(views.len());
        members.extend(views.drain(..first).filter_map(|view| match view {
            View::Let(constant) => Some(Member::Let(constant)),
            _ => None,
        }));
        self.owner = Owner::Page(self.file);
        let new = own_view(&component.name.text);
        if new != component.name.text {
            let what = format!("the language has a {} of its own, so this one is {new}", component.name.text);
            self.look(component.name.place, "a component with a new name", &what);
        }
        let name = Name { text: new, place: component.name.place };
        Component { name, parameters, members, views, place: component.place }
    }

    fn needed(&self, name: &str) -> usize {
        self.know.least.get(&(self.file, name.to_owned())).copied().unwrap_or_default()
    }

    pub fn event_parameters(&self, name: &str) -> Vec<(String, Ty)> {
        let given = self.know.events.get(&(self.file, name.to_owned())).cloned().unwrap_or_default();
        let names = self.handler(name).map(|handler| &handler.names[..]).unwrap_or_default();
        let named = given.into_iter().enumerate().map(|(i, (label, ty))| {
            let label = names.get(i).map_or(label, |name| name.text.clone());
            (label, ty)
        });
        named.collect()
    }

    fn event(&mut self, name: &str, given: Vec<(String, Ty)>, needed: usize, place: Place) -> Member {
        let mut used = BTreeSet::new();
        let mut parameters = Vec::new();
        let is_link = name == "link";
        for (i, (label, ty)) in given.into_iter().enumerate() {
            let label = if is_link && i == 0 { "url".into() } else { free_name(&label, &mut used) };
            let ty = if i >= needed { Ty::optional(ty) } else { ty };
            let ty = self.told_type(&ty, place, &format!("{name}({label})"));
            let name = make::name(&label);
            parameters.push(Parameter { binding: false, name, ty, default: None, place: Place::default() });
        }
        Member::Event(Event { name: make::name(name), parameters, place: Place::default() })
    }

    fn own_events(&mut self) -> Vec<Member> {
        let mut names = BTreeSet::new();
        for (owner, reach) in &self.know.reaches {
            let is_own = match owner {
                Owner::Page(file) => *file == self.file,
                Owner::Handler(file, _) | Owner::Function(file, _) => *file == self.file,
                _ => false,
            };
            if is_own {
                names.extend(reach.sends.iter().cloned());
            }
        }
        let names = names.into_iter().filter(|name| self.handler(name).is_none());
        let names: Vec<String> = names.collect();
        names
            .into_iter()
            .map(|name| {
                let given = self.event_parameters(&name);
                let needed = self.needed(&name);
                let new = self.event_name(&name, Place::default());
                self.event(&new, given, needed, Place::default())
            })
            .collect()
    }

    fn page_component(&mut self, mut head: Head, views: &[&'a tree::View]) -> Component {
        let source = &self.project.sources[self.file];
        let mut members = self.own_events();
        head.members.sort_by_key(|member| !matches!(member, Member::State(_) | Member::Let(_)));
        members.append(&mut head.members);
        if let [one, more @ ..] = &head.own[..] {
            let what = if more.is_empty() {
                format!("`{one}` is the page's own now: if the app sets it, make it ${one}")
            } else {
                format!(
                    "these are the page's own now, and any that the app sets has to be a $parameter: {}",
                    head.own.join(", ")
                )
            };
            self.note(1, Level::Check, OWN, &what);
        }
        if !head.given.is_empty() {
            let names = head.given.join(", ");
            let what = format!("the app's code has these names, so they are parameters with their old values: {names}");
            self.note(1, Level::Check, OWN, &what);
        }
        if !head.bound.is_empty() {
            let what = format!(
                "the app's code has these names and the page changes them, so each is a $parameter, and the app gives \
                 its first value: {}",
                head.bound.join(", ")
            );
            self.note(1, Level::Check, OWN, &what);
        }
        self.owner = Owner::Page(self.file);
        let is_many = views.len() > 1 || matches!(views, [tree::View::For(_)]);
        let holder = if is_many { Holder::Stack("VStack", Some(make::dot("center"))) } else { Holder::Unknown };
        let mut made: Vec<View> =
            views.iter().flat_map(|view| self.views_in(holder.clone(), std::slice::from_ref(*view))).collect();
        if is_many {
            made = vec![self.stack(made, Vec::new(), Place::default())];
        }
        if !head.outer.is_empty() {
            match &mut made[..] {
                [view] => {
                    if !hold(view, &head.outer) {
                        let what =
                            "the outermost view is an `if` with several views: put the keys and the animation there";
                        self.ask(Place::default(), KEYS, what);
                    }
                }
                _ => {
                    let stack = self.stack(std::mem::take(&mut made), head.outer, Place::default());
                    made = vec![stack];
                }
            }
        }
        let start = source.tree.items.iter().find_map(|item| match item {
            Item::Title { place, .. } => Some(place.start),
            _ => None,
        });
        let first = head.parameters.iter().map(|p| p.place).chain(members.iter().map(Member::place));
        let first = first.chain(made.iter().map(View::place)).filter(|place| !place.is_nowhere());
        let start = start.or_else(|| first.map(|place| place.start + 1).min()).unwrap_or_default();
        let place = Place { file: self.file as u32, start, end: source.text.len() as u32 + 2 };
        let name = make::name(&self.page_name());
        Component { name, parameters: head.parameters, members, views: made, place }
    }

    fn handled(&mut self, handler: &'a tree::Handler, head: &mut Head) {
        self.owner = Owner::Handler(self.file, handler.name.text.clone());
        let name = handler.name.text.as_str();
        match name {
            "key" => self.keys(handler, head),
            "change" => self.source_changes(handler, head),
            _ => {
                let what = match name {
                    "keyUp" => Some("nothing hears a key that goes up any more"),
                    "fieldKey" => Some("put .onKey(\"Escape\") { … } on the field that it is for"),
                    "settle" => Some("nothing says that springs came to rest: use a timer, or .onChange"),
                    _ => None,
                };
                if let Some(what) = what {
                    self.ask(handler.place, "a handler without a new form", &format!("on {name}: {what}"));
                }
                let is_public = what.is_none() && !matches!(name, "loadMore" | "link") && self.is_apps(handler);
                self.handler_function(handler, is_public, head);
                if name == "link" {
                    let url = handler.names.iter().take(1).map(|_| make::named("url"));
                    let call = make::function(&self.handler_name(name), url.collect());
                    let names = handler.names.iter().take(1).map(|_| make::name("url")).collect();
                    let body = BlockBody::Actions(vec![Statement::Do(call)]);
                    let block = Block { names, body, place: Place::default() };
                    head.outer.push(Modifier {
                        name: make::name("onLink"),
                        arguments: Vec::new(),
                        block: Some(block),
                        place: Place::default(),
                    });
                }
            }
        }
        self.owner = Owner::Page(self.file);
    }

    fn is_apps(&mut self, handler: &tree::Handler) -> bool {
        let name = &handler.name.text;
        let is_sent = self.know.reaches.iter().any(|(owner, reach)| {
            let is_near = match owner {
                Owner::Page(file) | Owner::Component(file, _) | Owner::Function(file, _) | Owner::Handler(file, _) => {
                    let is_shared = self.project.sources[*file].is_shared;
                    *file == self.file
                        || is_shared
                        || self.project.sources[self.file].imports.iter().any(|(_, at)| at == file)
                }
                _ => false,
            };
            is_near && reach.sends.contains(name)
        });
        let is_named = self.project.is_apps(self.file, name) == Some(true);
        if is_sent && is_named {
            let what = format!(
                "the page sends `{name}` to itself, and the app's code has that name too: \
                                if the app calls it, add a public func that calls this one"
            );
            self.look(handler.place, "a handler that the app may call", &what);
        }
        !is_sent
    }

    fn handler_parameters(&mut self, handler: &'a tree::Handler) -> Vec<Parameter> {
        let made = handler.names.iter().map(|name| {
            let ty = self.slot_type(name);
            let text = self.renamed(&name.text);
            let ty = self.told_type(&ty, name.place, &text);
            Parameter { binding: false, name: Name { text, place: name.place }, ty, default: None, place: name.place }
        });
        made.collect()
    }

    fn handler_function(&mut self, handler: &'a tree::Handler, is_public: bool, head: &mut Head) {
        let parameters = self.handler_parameters(handler);
        let body = self.statements(&handler.body);
        let new = self.handler_name(&handler.name.text);
        let is_apps = is_public && self.project.is_apps(self.file, &handler.name.text) != Some(false);
        for name in handler.names.iter().filter(|_| is_apps) {
            let Some(now) = color_now(&self.slot_type(name)) else { continue };
            let was_color = self.know.slot_at(name).is_some_and(|at| self.know.was_color(at));
            if !was_color {
                let what =
                    format!("the app calls `{new}` with {now} for `{}` now, and gave a text or numbers", name.text);
                self.ask(name.place, COLORED, &what);
            }
        }
        if is_public && new != handler.name.text {
            let what = format!("the app calls `{new}` now, since the page has another `{}`", handler.name.text);
            self.look(handler.place, "a handler with a new name", &what);
        }
        let owner = Owner::Handler(self.file, handler.name.text.clone());
        if self.know.reaches.get(&owner).is_some_and(|reach| reach.sends.contains(&handler.name.text)) {
            let what = format!(
                "`{0}` sends \"{0}\", which runs it again, and a func can't call itself: write the steps out, and \
                 give the event for the app another name",
                handler.name.text
            );
            self.ask(handler.place, crate::verify::SENDS_ITSELF, &what);
        }
        if handler.is_exclusive {
            let what = if is_public {
                "a func that the app calls isn't exclusive: keep a state that says it is running"
            } else {
                "a func isn't exclusive: write exclusive: true at the blocks that call it, as in .onTap(exclusive: true)"
            };
            self.ask(handler.place, "an exclusive handler", what);
        }
        head.members.push(Member::Function(Function {
            public: is_public,
            waits: keyed::waits(&body),
            name: Name { text: new, place: handler.name.place },
            generics: Vec::new(),
            parameters,
            result: None,
            body: FunctionBody::Actions(body),
            place: handler.place,
        }));
    }

    fn source_changes(&mut self, handler: &'a tree::Handler, head: &mut Head) {
        let sources: Vec<&Name> = self.project.sources[self.file]
            .tree
            .items
            .iter()
            .filter_map(|item| match item {
                Item::State(state) if state.source.is_some() => Some(&state.name),
                _ => None,
            })
            .collect();
        let (body, overlap) = self.heard_body(handler);
        let name = handler.names.first().map(|name| name.text.clone()).unwrap_or_default();
        let mut has_any = false;
        for source in sources {
            let facts = Facts { name: &name, is: &source.text, held: None };
            let body = keyed::given(&body, &facts);
            if body.is_empty() {
                continue;
            }
            let of = make::named(&self.renamed(&source.text));
            let hears = Hears::Change { of, names: None };
            let place = if has_any { Place::default() } else { handler.place };
            has_any = true;
            head.members.push(Member::On(Handler { overlap, hears, body, place }));
        }
        if !has_any {
            let what = "no state of this page has a source that `on change` could hear: left out";
            self.ask(handler.place, "a handler without a new form", what);
        }
    }

    fn heard_body(&mut self, handler: &'a tree::Handler) -> (Vec<Statement>, Overlap) {
        let is_latest = handler.body.first().is_some_and(is_cancel);
        self.is_latest = is_latest;
        self.is_keyed = true;
        let body = self.statements(&handler.body);
        self.is_latest = false;
        self.is_keyed = false;
        let overlap = match (handler.is_exclusive, is_latest) {
            (true, _) => Overlap::Exclusive,
            (_, true) => Overlap::Latest,
            _ => Overlap::Together,
        };
        (body, overlap)
    }

    fn keys(&mut self, handler: &'a tree::Handler, head: &mut Head) {
        let (body, overlap) = self.heard_body(handler);
        let text = |at: usize| handler.names.get(at).map(|name| name.text.clone()).unwrap_or_default();
        let (name, held) = (text(0), text(1));
        let keys = keyed::compared(&body, &name);
        let unknown = [String::new()];
        let rest = keyed::given(&body, &Facts { name: &name, is: "\u{0}", held: Some((&held, &unknown)) });
        let is_rest_empty = rest.is_empty() || keyed::is_pass(&rest);
        if keys.is_empty() || (!is_rest_empty && keyed::uses(&body, &name) && !is_only_compared(&rest)) {
            let what = "say which keys it hears: .onKey(\"Escape\") { … } on the page's outermost view";
            self.ask(handler.place, KEYS, what);
            self.is_keyed = false;
            self.handler_function(handler, false, head);
            return;
        }
        let modifiers = keyed::held_in(&body, &held);
        let mut place = handler.place;
        for key in &keys {
            let given = |all: &[String]| keyed::given(&body, &Facts { name: &name, is: key, held: Some((&held, all)) });
            let plain_body = given(&[]);
            let mut presses = vec![(Vec::new(), plain_body.clone())];
            for one in &modifiers {
                let all = vec![one.clone()];
                let body = given(&all);
                if body != plain_body {
                    presses.push((all, body));
                }
            }
            for (all, body) in presses {
                if body.is_empty() || keyed::is_pass(&body) {
                    continue;
                }
                let (when, body) = keyed::taken(body);
                let body = if keyed::passes(&body) {
                    let what = "it passes the key on in the middle: say in when: whether the key is taken";
                    self.ask(handler.place, KEYS, what);
                    keyed::without_passes(body)
                } else {
                    body
                };
                let Some(written) = press(key, &all) else {
                    let what = format!("there is no key \"{key}\"");
                    self.ask(handler.place, KEYS, &what);
                    continue;
                };
                let mut arguments = vec![plain(make::text(&written))];
                arguments.extend(when.map(|when| labelled("when", when)));
                match overlap {
                    Overlap::Exclusive => arguments.push(labelled("exclusive", make::yes(true))),
                    Overlap::Latest => arguments.push(labelled("latest", make::yes(true))),
                    Overlap::Together => {}
                }
                let block = Block { names: Vec::new(), body: BlockBody::Actions(body), place: Place::default() };
                head.outer.push(Modifier { name: make::name("onKey"), arguments, block: Some(block), place });
                place = Place::default();
            }
        }
        if !is_rest_empty {
            let what = "it took every other key too, and these go on to the app now";
            self.look(handler.place, KEYS, what);
        }
    }
}

fn is_only_compared(rest: &[Statement]) -> bool {
    let mut rest = rest.to_vec();
    let mut is_free = true;
    keyed::each_in(&mut rest, &mut |e: &mut Expr| is_free &= keyed::text_of(e) != Some("\u{0}"));
    is_free
}

fn press(key: &str, held: &[String]) -> Option<String> {
    let known = loom_compiler::next::keys::KEYS.iter().find(|(_, engine)| *engine == key).map(|(name, _)| *name);
    let upper = key.to_uppercase();
    let key = known.unwrap_or(if key.chars().count() == 1 { &upper } else { key });
    let mut text = String::new();
    for name in held {
        text += match name.as_str() {
            "cmd" | "command" | "ctrl" | "control" => "Mod+",
            "alt" | "option" => "Alt+",
            "shift" => "Shift+",
            _ => return None,
        };
    }
    text += key;
    Press::read(&text).ok().map(|press| press.written())
}

fn hold(view: &mut View, modifiers: &[Modifier]) -> bool {
    match view {
        View::Call(call) => {
            call.modifiers.extend(modifiers.iter().cloned());
            true
        }
        View::If(it) => {
            let hold_all = |views: &mut Vec<View>| match &mut views[..] {
                [] => true,
                [view] => hold(view, modifiers),
                _ => false,
            };
            let first = hold_all(&mut it.then);
            it.otherwise.as_mut().map(|other| hold_all(&mut other.body)).unwrap_or(true) && first
        }
        _ => false,
    }
}

pub fn color_now(ty: &Ty) -> Option<String> {
    match ty.plain() {
        Ty::Color | Ty::BuiltIn("Point") => Some(what_it_is(ty).into()),
        Ty::List(of) if *of.plain() == Ty::Color => Some(what_it_is(ty).into()),
        Ty::Map(of) if *of.plain() == Ty::Color => Some("a dictionary of colors".into()),
        Ty::List(of) => color_now(of).map(|now| format!("a list, and each of it is {now}")),
        Ty::Map(of) => color_now(of).map(|now| format!("a dictionary, and each of it is {now}")),
        Ty::Shape(fields) => {
            let held = fields.iter().filter_map(|field| Some((&field.name, color_now(&field.ty)?)));
            let held: Vec<String> = held.map(|(name, now)| format!("`{name}` is {now}")).collect();
            (!held.is_empty()).then(|| format!("a record in which {}", held.join(", ")))
        }
        _ => None,
    }
}

fn what_it_is(ty: &Ty) -> &'static str {
    match ty {
        Ty::Optional(of) if **of == Ty::Color => "a color, or nil",
        Ty::List(_) | Ty::Optional(_) => "a list of colors",
        Ty::Color => "a color",
        _ => "a Point",
    }
}

fn place_of(item: &Item) -> Place {
    match item {
        Item::Library(name) => name.place,
        Item::Import { place, .. }
        | Item::Title { place, .. }
        | Item::Meta { place, .. }
        | Item::Shader { place, .. }
        | Item::Asset { place, .. } => *place,
        Item::Type(ty) => ty.place,
        Item::State(state) => state.place,
        Item::Handler(handler) => handler.place,
        Item::Function(function) => function.place,
        Item::Component(component) => component.place,
        Item::View(view) => view.place(),
    }
}
