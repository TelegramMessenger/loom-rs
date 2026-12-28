use std::cell::Cell;
use std::collections::HashMap;

use super::super::checked::{Event, EventId};
use super::super::files::Files;
use super::super::mistake::Mistake;
use super::super::place::Place;
use super::super::refused;
use super::super::syntax::{self as tree, AppName, CodeKind, Declaration, ExternItem, Name, TypeKind, TypeName};
use super::super::table;
use super::super::types::{Type, TypeId};
use super::close::closest;
use super::statement::{CHANGES, awaits, binds_in, called, way_to};

const MOST_PARAMETERS: usize = 16;
const ENGINE_S_DIRECTION: &str = "rtl";
const INNER: [&str; 2] = ["numeric", "ordered"];
pub const NAMESPACES: [&str; 6] = ["scroll", "ui", "time", "format", "text", "env"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meaning {
    Type(usize),
    Constant(usize),
    Function(usize),
    Component(usize),
    Extern(usize),
    Library(usize),
    File(u32),
    Refused,
}

#[derive(Default)]
pub struct Scope<'a> {
    pub own: HashMap<&'a str, Declared>,
    order: Vec<&'a str>,
    pub seen: HashMap<&'a str, Declared>,
    pub app: HashMap<(AppName, &'a str), Place>,
    pub environment: HashMap<&'a str, usize>,
}

#[derive(Clone, Copy)]
pub struct Declared {
    pub meaning: Meaning,
    pub place: Place,
}

pub struct Parameter<'a> {
    pub name: &'a Name,
    pub ty: Type,
    pub binding: bool,
    pub default: Option<&'a tree::Expr>,
}

pub struct TypeItem<'a> {
    pub name: &'a Name,
    pub place: Place,
    pub shape: TypeShape<'a>,
    pub is_refused: bool,
}

pub struct EnvironmentItem<'a> {
    pub tree: &'a tree::Environment,
    pub ty: Type,
}

pub enum TypeShape<'a> {
    Record(Vec<Parameter<'a>>),
    Enum(Vec<(&'a str, Option<Type>)>),
}

pub struct FunctionItem<'a> {
    pub tree: &'a tree::Function,
    pub of: Option<usize>,
    pub parameters: Vec<Parameter<'a>>,
    pub result: Option<Type>,
    pub is_value: bool,
    pub waits: bool,
}

impl FunctionItem<'_> {
    pub fn is_answered(&self) -> bool {
        self.gives() && !self.waits
    }

    pub fn word(&self) -> &'static str {
        if self.tree.waits { "async func" } else { "func" }
    }

    pub fn needs_await(&self) -> bool {
        self.gives() && self.waits
    }

    pub fn is_solved_first(&self) -> bool {
        self.is_value || matches!(self.tree.body, tree::FunctionBody::Value(_))
    }

    fn gives(&self) -> bool {
        self.result.is_some() || matches!(self.tree.body, tree::FunctionBody::Value(_))
    }
}

pub struct ComponentItem<'a> {
    pub tree: &'a tree::Component,
    pub parameters: Vec<Parameter<'a>>,
    pub events: Vec<(&'a Name, EventId)>,
    pub functions: Vec<usize>,
    pub by_name: HashMap<&'a str, usize>,
}

pub struct ExternEntry<'a> {
    pub kind: CodeKind,
    pub library: Option<&'a str>,
    pub name: &'a Name,
    pub parameters: Vec<Parameter<'a>>,
    pub result: Option<Type>,
    pub place: Place,
}

#[derive(Default)]
pub struct World<'a> {
    pub scopes: Vec<Scope<'a>>,
    pub types: Vec<TypeItem<'a>>,
    pub constants: Vec<&'a tree::Constant>,
    pub functions: Vec<FunctionItem<'a>>,
    pub components: Vec<ComponentItem<'a>>,
    pub externs: Vec<ExternEntry<'a>>,
    pub libraries: Vec<HashMap<&'a str, Meaning>>,
    pub events: Vec<Event>,
    pub environments: Vec<EnvironmentItem<'a>>,
    asked: Option<Place>,
    pub asked_type: Cell<Option<Option<u32>>>,
}

pub fn holds_percentage(ty: &Type) -> bool {
    match ty {
        Type::Percent | Type::Extent => true,
        Type::Optional(of) | Type::List(of) | Type::Dictionary(of) => holds_percentage(of),
        _ => false,
    }
}

fn binds(component: &tree::Component, name: &str) -> bool {
    component.parameters.iter().any(|one| one.name.text == name)
        || component.members.iter().any(|member| match member {
            tree::Member::State(tree::State { name: own, .. })
            | tree::Member::Let(tree::Constant { name: own, .. })
            | tree::Member::Driven(tree::Driven { name: own, .. }) => own.text == name,
            _ => false,
        })
}

pub fn quoted(name: &str) -> String {
    format!("`{name}`")
}

impl<'a> World<'a> {
    pub fn of(files: &'a Files, mistakes: &mut Vec<Mistake>) -> World<'a> {
        World::asked(files, None, mistakes)
    }

    pub fn asked(files: &'a Files, asked: Option<Place>, mistakes: &mut Vec<Mistake>) -> World<'a> {
        let mut world = World { asked, ..World::default() };
        let mut names = Names { world: &mut world, mistakes };
        for file in &files.all {
            names.file(&file.tree);
        }
        for number in 0..files.all.len() {
            names.imports(files, number);
        }
        names.signatures(files);
        names.endless_types();
        world.find_waiting();
        world
    }

    fn find_waiting(&mut self) {
        let mut called_by: Vec<Vec<usize>> = vec![Vec::new(); self.functions.len()];
        let mut waiting = Vec::new();
        for (id, item) in self.functions.iter().enumerate() {
            let tree::FunctionBody::Actions(body) = &item.tree.body else {
                waiting.extend(item.tree.waits.then_some(id));
                continue;
            };
            if item.tree.waits || awaits(body) {
                waiting.push(id);
            } else {
                let is_bound =
                    |name: &str| item.tree.parameters.iter().any(|one| one.name.text == name) || binds_in(body, name);
                called(body, &mut |of| {
                    if let Some(called) = self.function_called(of, item.tree.name.place.file, item.of, is_bound) {
                        called_by[called].push(id);
                    }
                });
            }
        }
        while let Some(id) = waiting.pop() {
            if !std::mem::replace(&mut self.functions[id].waits, true) {
                waiting.append(&mut called_by[id]);
            }
        }
    }

    pub fn waits_in(&self, body: &[tree::Statement], file: u32, component: usize) -> bool {
        let mut waits = awaits(body);
        called(body, &mut |of| {
            let called = self.function_called(of, file, Some(component), |name| binds_in(body, name));
            waits |= called.is_some_and(|id| self.functions[id].waits);
        });
        waits
    }

    fn function_called(
        &self,
        of: &tree::Expr,
        file: u32,
        component: Option<usize>,
        is_bound: impl Fn(&str) -> bool,
    ) -> Option<usize> {
        let named = |name: &str| {
            let own = component.and_then(|id| self.components[id].by_name.get(name)).copied();
            own.or_else(|| if let Some(Meaning::Function(id)) = self.meaning(file, name) { Some(id) } else { None })
        };
        let (of, name) = match &of.kind {
            tree::ExprKind::Name(name) => return named(name),
            tree::ExprKind::Member { of, name, optional: false } => (of, name.text.as_str()),
            _ => return None,
        };
        let is_local = |first: &str| {
            is_bound(first)
                || component.is_some_and(|id| binds(self.components[id].tree, first))
                || matches!(self.meaning(file, first), Some(Meaning::Constant(_)))
        };
        let first = way_to(of).map(|(first, _)| first);
        if first.is_some_and(is_local) {
            return if CHANGES.contains(&name) { None } else { named(name) };
        }
        let member = match self.path_meaning(of, file) {
            Some(Meaning::File(file)) => self.inside(file, name),
            Some(Meaning::Library(library)) => self.libraries[library].get(name).copied(),
            _ => return named(name),
        };
        if let Some(Meaning::Function(id)) = member { Some(id) } else { None }
    }

    fn path_meaning(&self, e: &tree::Expr, file: u32) -> Option<Meaning> {
        match &e.kind {
            tree::ExprKind::Name(name) => self.meaning(file, name),
            tree::ExprKind::Member { of, name, optional: false } => match self.path_meaning(of, file)? {
                Meaning::File(file) => self.inside(file, &name.text),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn name_of(&self, id: TypeId) -> String {
        self.types.get(id.0 as usize).map_or_else(String::new, |item| item.name.text.clone())
    }

    pub fn written(&self, ty: &Type) -> String {
        ty.written(&|id| self.name_of(id))
    }

    pub fn told(&self, ty: &Type) -> String {
        match ty {
            Type::Wrong => "something unknown".to_owned(),
            Type::Nil => "`nil`".to_owned(),
            Type::PxPart => "a part of a pixel".to_owned(),
            Type::Percent => "a percentage".to_owned(),
            Type::Extent => "a length or a percentage".to_owned(),
            Type::Optional(of) if holds_percentage(of) => self.told(of),
            Type::List(of) if holds_percentage(of) => "a list of percentages".to_owned(),
            Type::Dictionary(of) if holds_percentage(of) => "a dictionary of percentages".to_owned(),
            Type::Int => "an int".to_owned(),
            Type::String
            | Type::Bool
            | Type::Number
            | Type::Px
            | Type::Length
            | Type::Date
            | Type::Color
            | Type::Paint
            | Type::Curve => format!("a {}", self.written(ty)),
            other => quoted(&self.written(other)),
        }
    }

    pub fn meaning(&self, file: u32, name: &str) -> Option<Meaning> {
        self.scopes[file as usize].seen.get(name).map(|declared| declared.meaning)
    }

    pub fn inside(&self, file: u32, name: &str) -> Option<Meaning> {
        self.scopes[file as usize].own.get(name).map(|declared| declared.meaning)
    }

    pub fn has_app_name(&self, file: u32, kind: AppName, name: &str) -> bool {
        self.scopes[file as usize].app.contains_key(&(kind, name))
    }

    pub fn app_names(&self, file: u32, kind: AppName) -> Vec<&'a str> {
        let known = self.scopes[file as usize].app.keys();
        let mut names: Vec<&str> = known.filter(|(of, _)| *of == kind).map(|(_, name)| *name).collect();
        names.sort_unstable();
        names
    }

    pub fn environment_names(&self, file: u32) -> Vec<&'a str> {
        let mut names: Vec<&str> = self.scopes[file as usize].environment.keys().copied().collect();
        names.sort_unstable();
        names
    }

    pub fn names_of(&self, file: u32, is_wanted: impl Fn(Meaning) -> bool) -> Vec<&'a str> {
        let seen = self.scopes[file as usize].seen.iter();
        let mut names: Vec<&str> =
            seen.filter(|(_, declared)| is_wanted(declared.meaning)).map(|(name, _)| *name).collect();
        names.sort_unstable();
        names
    }

    pub fn ty(&self, name: &'a TypeName, generics: &[Name], mistakes: &mut Vec<Mistake>) -> Type {
        let mut inner = |of: &'a TypeName| Box::new(self.ty(of, generics, mistakes));
        match &name.kind {
            TypeKind::List(of) => Type::List(inner(of)),
            TypeKind::Dictionary(of) => Type::Dictionary(inner(of)),
            TypeKind::Optional(of) => Type::optional(*inner(of)),
            TypeKind::Function(given, result) => {
                let given = given.iter().map(|ty| *inner(ty)).collect();
                Type::Function(given, inner(result))
            }
            TypeKind::Named { library, name } => self.named(library.as_ref(), name, generics, mistakes),
        }
    }

    fn asked_type_of(&self, library: Option<&Name>, name: &Name) {
        let is_asked = |name: &Name| self.asked == Some(name.place);
        if is_asked(name) {
            let of = library.and_then(|library| match self.meaning(name.place.file, &library.text) {
                Some(Meaning::File(of)) => Some(of),
                _ => None,
            });
            self.asked_type.set(Some(of));
        } else if library.is_some_and(is_asked) {
            self.asked_type.set(Some(None));
        }
    }

    fn is_declared_here(&self, name: &Name) -> bool {
        matches!(self.meaning(name.place.file, &name.text), Some(Meaning::Type(_)))
    }

    pub fn declared(&self, id: usize) -> Type {
        if self.types[id].is_refused { Type::Wrong } else { Type::Declared(TypeId(id as u32)) }
    }

    fn named(&self, library: Option<&Name>, name: &Name, generics: &[Name], mistakes: &mut Vec<Mistake>) -> Type {
        let file = name.place.file;
        if self.asked.is_some() {
            self.asked_type_of(library, name);
        }
        if library.is_none() {
            if generics.iter().any(|generic| generic.text == name.text) {
                return Type::Generic(name.text.clone());
            }
            if let (Some(ty), false) = (Type::named(&name.text), self.is_declared_here(name)) {
                return ty;
            }
        }
        let known = match library {
            Some(library) => match self.meaning(file, &library.text) {
                Some(Meaning::File(of)) => self.inside(of, &name.text),
                _ => {
                    let message = format!("No file is imported as {}", quoted(&library.text));
                    mistakes.push(Mistake::error(library.place, message));
                    return Type::Wrong;
                }
            },
            None => self.meaning(file, &name.text),
        };
        if let Some(Meaning::Type(id)) = known {
            return self.declared(id);
        }
        let mut mistake = Mistake::error(name.place, format!("There is no type {}", quoted(&name.text)));
        let mut names = self.names_of(file, |meaning| matches!(meaning, Meaning::Type(_)));
        names.extend(["string", "bool", "int", "number", "px", "date", "color", "paint", "curve", "image", "font"]);
        let guess = match name.text.as_str() {
            "String" | "str" => Some("string"),
            "Bool" | "boolean" => Some("bool"),
            "Int" | "integer" | "long" => Some("int"),
            "Double" | "double" | "float" | "Float" => Some("number"),
            text => closest(text, names),
        };
        if let Some(better) = guess {
            mistake = mistake.help(format!("Write {}", quoted(better)));
        }
        let is_same = |known: &Mistake| known.place.file == file && known.message == mistake.message;
        if !mistakes.iter().any(is_same) {
            mistakes.push(mistake);
        }
        Type::Wrong
    }
}

struct Names<'w, 'a> {
    world: &'w mut World<'a>,
    mistakes: &'w mut Vec<Mistake>,
}

impl<'a> Names<'_, 'a> {
    fn refuse(&mut self, place: Place, word: &str) {
        self.mistakes.push(refused::word(place, word));
    }

    fn add(&mut self, scope: &mut Scope<'a>, name: &'a Name, meaning: Meaning) {
        let declared = Declared { meaning, place: name.place };
        match scope.own.get(name.text.as_str()) {
            Some(first) => self.mistakes.push(twice(name, first.place)),
            None => {
                scope.own.insert(&name.text, declared);
                scope.order.push(&name.text);
            }
        }
    }

    fn is_free(&mut self, name: &Name, is_taken: bool) -> bool {
        if is_taken {
            let message = format!("{} is a name of the language", quoted(&name.text));
            self.mistakes.push(Mistake::error(name.place, message).help("Choose another name"));
        }
        !is_taken
    }

    fn has_cases(&mut self, declaration: &tree::Declaration) -> bool {
        let Declaration::Enum(tree::Enum { name, cases, place }) = declaration else { return true };
        if cases.is_empty() {
            let mistake = Mistake::error(*place, format!("{} has no cases", quoted(&name.text)));
            self.mistakes.push(mistake.help("Write their names, with commas between them"));
        }
        !cases.is_empty()
    }

    fn file(&mut self, file: &'a tree::File) {
        let mut scope = Scope::default();
        for declaration in &file.declarations {
            match declaration {
                Declaration::Record(tree::Record { name, place, .. })
                | Declaration::Enum(tree::Enum { name, place, .. }) => {
                    let is_taken = Type::named(&name.text).is_some() || table::shape(&name.text).is_some();
                    let is_refused = !self.is_free(name, is_taken) | !self.has_cases(declaration);
                    self.add(&mut scope, name, Meaning::Type(self.world.types.len()));
                    let shape = TypeShape::Enum(Vec::new());
                    self.world.types.push(TypeItem { name, place: *place, shape, is_refused });
                }
                Declaration::Constant(constant) => {
                    self.add(&mut scope, &constant.name, Meaning::Constant(self.world.constants.len()));
                    self.world.constants.push(constant);
                }
                Declaration::Function(function) => {
                    self.add(&mut scope, &function.name, Meaning::Function(self.world.functions.len()));
                    self.function(function, None);
                }
                Declaration::Component(component) => {
                    self.is_free(&component.name, table::view(&component.name.text).is_some());
                    self.add(&mut scope, &component.name, Meaning::Component(self.world.components.len()));
                    self.component(component);
                }
                Declaration::Layout(layout) => {
                    self.refuse(layout.name.place, "layout");
                    self.add(&mut scope, &layout.name, Meaning::Refused);
                }
                Declaration::Look(look) => {
                    self.refuse(look.of.place, "look");
                }
                Declaration::Environment(environment) => self.environment(&mut scope, environment),
                Declaration::Extern(of) => self.external(&mut scope, of),
                Declaration::Test(_) => {}
            }
        }
        self.world.scopes.push(scope);
    }

    fn environment(&mut self, scope: &mut Scope<'a>, environment: &'a tree::Environment) {
        let name = &environment.name;
        self.is_free(name, table::environment(&name.text).is_some() || name.text == ENGINE_S_DIRECTION);
        let mut known = self.world.environments.iter().map(|one| &one.tree.name);
        if let Some(first) = known.find(|known| known.text == name.text) {
            if first.place.file == name.place.file {
                return self.mistakes.push(twice(name, first.place));
            }
            self.mistakes.push(twice_in_the_page(first, name.place));
        }
        scope.environment.insert(&name.text, self.world.environments.len());
        self.world.environments.push(EnvironmentItem { tree: environment, ty: Type::Wrong });
    }

    fn function(&mut self, function: &'a tree::Function, of: Option<usize>) {
        self.is_free(&function.name, table::function(&function.name.text).is_some());
        let is_value = !function.waits
            && match &function.body {
                tree::FunctionBody::Value(_) => true,
                tree::FunctionBody::Actions(statements) => is_worked_out(statements),
            };
        let item = FunctionItem { tree: function, of, parameters: Vec::new(), result: None, is_value, waits: false };
        self.world.functions.push(item);
    }

    fn component(&mut self, component: &'a tree::Component) {
        let id = self.world.components.len();
        let first = self.world.functions.len();
        for member in &component.members {
            if let tree::Member::Function(function) = member {
                self.function(function, Some(id));
            }
        }
        let functions: Vec<usize> = (first..self.world.functions.len()).collect();
        let named = |id: &usize| (self.world.functions[*id].tree.name.text.as_str(), *id);
        let by_name = functions.iter().map(named).collect();
        let item = ComponentItem { tree: component, parameters: Vec::new(), events: Vec::new(), functions, by_name };
        self.world.components.push(item);
    }

    fn external(&mut self, scope: &mut Scope<'a>, of: &'a tree::Extern) {
        let library = match of {
            tree::Extern::Item(_) => None,
            tree::Extern::Library { name, .. } => {
                let is_free = self.is_free(name, NAMESPACES.contains(&name.text.as_str()));
                let library = Meaning::Library(self.world.libraries.len());
                self.add(scope, name, if is_free { library } else { Meaning::Refused });
                self.world.libraries.push(HashMap::new());
                Some(name.text.as_str())
            }
        };
        let mut places: HashMap<&str, Place> = HashMap::new();
        for item in of.items() {
            let (kind, name, place) = match item {
                ExternItem::Code { kind, name, place, .. } => (*kind, name, *place),
                ExternItem::Names { kind, names, .. } => {
                    for name in names {
                        if let Some(first) = scope.app.insert((*kind, name.text.as_str()), name.place) {
                            self.mistakes.push(twice(name, first));
                        }
                    }
                    continue;
                }
            };
            let mistake = refused::external(name.place, kind.word());
            let is_refused = mistake.is_some();
            self.mistakes.extend(mistake);
            let meaning = if is_refused { Meaning::Refused } else { Meaning::Extern(self.world.externs.len()) };
            if library.is_none() {
                self.is_free(name, table::function(&name.text).is_some() || table::modifier(&name.text).is_some());
                self.add(scope, name, meaning);
            } else if let Some(first) = places.insert(&name.text, name.place) {
                self.mistakes.push(twice(name, first));
            } else if let Some(items) = self.world.libraries.last_mut() {
                items.insert(&name.text, meaning);
            }
            if !is_refused {
                let entry = ExternEntry { kind, library, name, parameters: Vec::new(), result: None, place };
                self.world.externs.push(entry);
            }
        }
    }

    fn imports(&mut self, files: &'a Files, number: usize) {
        let file = &files.all[number];
        let mut seen = self.world.scopes[number].own.clone();
        let mut app = self.world.scopes[number].app.clone();
        let mut from: Vec<(u32, Place, Option<&str>)> = Vec::new();
        for (import, imported) in file.tree.imports.iter().zip(&file.imports) {
            match &imported.alias {
                Some(_) => {
                    let Some(name) = &import.alias else { continue };
                    let declared = Declared { meaning: Meaning::File(imported.file), place: name.place };
                    if let Some(first) = seen.insert(&name.text, declared) {
                        self.mistakes.push(twice(name, first.place));
                    }
                    from.push((imported.file, import.place, None));
                }
                None => from.push((imported.file, import.place, Some(&import.path))),
            }
        }
        from.extend(files.shared.filter(|shared| *shared as usize != number).map(|s| (s, Place::default(), Some(""))));
        let is_seen = |file: u32| file as usize == number || from.iter().any(|(of, ..)| *of == file);
        let environments = self.world.environments.iter().enumerate();
        let environments = environments.filter(|(_, one)| is_seen(one.tree.name.place.file));
        let environment = environments.map(|(id, one)| (one.tree.name.text.as_str(), id)).collect();
        for (of, place, path) in from {
            let scope = &self.world.scopes[of as usize];
            for (key, place) in &scope.app {
                app.entry(*key).or_insert(*place);
            }
            for name in scope.order.iter().filter(|_| path.is_some()) {
                let declared = scope.own[name];
                let Some(first) = seen.insert(name, declared).filter(|first| first.meaning != declared.meaning) else {
                    continue;
                };
                let message = format!("{} is declared twice in what this file sees", quoted(name));
                let is_own = first.place.file as usize == number;
                let at = if is_own || place.is_nowhere() { first.place } else { place };
                let help = if place.is_nowhere() {
                    "Choose another name: the app's shared file has this one".to_owned()
                } else {
                    let path = path.unwrap_or_default();
                    format!("Name the file: `import parts from \"{path}\"`, and write `parts.{name}`")
                };
                let mistake = Mistake::error(at, message).help(help).note(declared.place, "It is also declared here");
                self.mistakes.push(mistake);
            }
        }
        self.world.scopes[number].seen = seen;
        self.world.scopes[number].app = app;
        self.world.scopes[number].environment = environment;
    }

    fn resolved(&mut self, ty: &'a TypeName, generics: &[Name], can_be_function: bool) -> Type {
        let found = self.world.ty(ty, generics, self.mistakes);
        if !can_be_function && has_function(&found) {
            let message = "Only a function takes another function";
            self.mistakes.push(Mistake::error(ty.place, message).help("Give what it works out instead"));
            return Type::Wrong;
        }
        found
    }

    fn parameters(
        &mut self,
        all: &'a [tree::Parameter],
        generics: &[Name],
        can_be_function: bool,
    ) -> Vec<Parameter<'a>> {
        let mut parameters: Vec<Parameter> = Vec::with_capacity(all.len());
        for tree::Parameter { binding, name, ty, default, .. } in all {
            if let Some(first) = parameters.iter().find(|first| first.name.text == name.text) {
                self.mistakes.push(twice(name, first.name.place));
            }
            let ty = self.resolved(ty, generics, can_be_function);
            parameters.push(Parameter { name, ty, binding: *binding, default: default.as_ref() });
        }
        parameters
    }

    fn not_too_many(&mut self, parameters: &[Parameter], of: &Name) {
        if let Some(parameter) = parameters.get(MOST_PARAMETERS) {
            let count = parameters.len();
            let message = format!("{} takes {count} values, and {MOST_PARAMETERS} is the most", quoted(&of.text));
            let help = "Put some of them into a `type`";
            self.mistakes.push(Mistake::error(parameter.name.place, message).help(help));
        }
    }

    fn only_plain(&mut self, parameters: &[Parameter], what: &str) {
        for parameter in parameters {
            if parameter.binding {
                let message = format!("{what} can't take `${}`", parameter.name.text);
                let help = "Only a component gets one. Take the value, and give the new one back";
                self.mistakes.push(Mistake::error(parameter.name.place, message).help(help));
            }
        }
    }

    fn signatures(&mut self, files: &'a Files) {
        let mut externs = 0;
        let mut types = 0;
        for file in &files.all {
            for declaration in &file.tree.declarations {
                match declaration {
                    Declaration::Record(record) => {
                        let shape = self.record(record);
                        self.world.types[types].shape = shape;
                        types += 1;
                    }
                    Declaration::Enum(of) => {
                        let shape = self.cases(of);
                        self.world.types[types].shape = shape;
                        types += 1;
                    }
                    Declaration::Extern(of) => {
                        for item in of.items() {
                            self.code(item, &mut externs);
                        }
                    }
                    _ => {}
                }
            }
        }
        for i in 0..self.world.environments.len() {
            let tree = self.world.environments[i].tree;
            self.world.environments[i].ty = self.resolved(&tree.ty, &[], false);
        }
        for i in 0..self.world.functions.len() {
            let function = self.world.functions[i].tree;
            for generic in &function.generics {
                self.is_free(generic, Type::named(&generic.text).is_some() || INNER.contains(&generic.text.as_str()));
            }
            let parameters = self.parameters(&function.parameters, &function.generics, true);
            self.not_too_many(&parameters, &function.name);
            if !function.public {
                self.only_plain(&parameters, "A function");
            }
            let result = function.result.as_ref().map(|ty| self.resolved(ty, &function.generics, false));
            let item = &mut self.world.functions[i];
            (item.parameters, item.result) = (parameters, result);
        }
        for i in 0..self.world.components.len() {
            let component = self.world.components[i].tree;
            let parameters = self.parameters(&component.parameters, &[], false);
            let events = self.events(component);
            let item = &mut self.world.components[i];
            (item.parameters, item.events) = (parameters, events);
        }
    }

    fn record(&mut self, record: &'a tree::Record) -> TypeShape<'a> {
        let mut fields: Vec<Parameter> = Vec::with_capacity(record.fields.len());
        for tree::Field { name, ty, default, .. } in &record.fields {
            if let Some(first) = fields.iter().find(|first| first.name.text == name.text) {
                self.mistakes.push(twice(name, first.name.place));
            }
            let ty = self.resolved(ty, &[], false);
            fields.push(Parameter { name, ty, binding: false, default: default.as_ref() });
        }
        TypeShape::Record(fields)
    }

    fn cases(&mut self, of: &'a tree::Enum) -> TypeShape<'a> {
        let mut cases = Vec::with_capacity(of.cases.len());
        let mut places: HashMap<&str, Place> = HashMap::new();
        for case in &of.cases {
            if let Some(first) = places.insert(&case.name.text, case.name.place) {
                self.mistakes.push(twice(&case.name, first));
            }
            let holds = case.holds.as_ref().map(|ty| self.resolved(ty, &[], false));
            cases.push((case.name.text.as_str(), holds));
        }
        TypeShape::Enum(cases)
    }

    fn code(&mut self, item: &'a ExternItem, externs: &mut usize) {
        let ExternItem::Code { kind, name, parameters, result, .. } = item else { return };
        if refused::external(name.place, kind.word()).is_some() {
            return;
        }
        let parameters = self.parameters(parameters, &[], false);
        self.only_plain(&parameters, "The app's code");
        self.not_too_many(&parameters, name);
        let result = result.as_ref().map(|ty| self.resolved(ty, &[], false));
        let entry = &mut self.world.externs[*externs];
        (entry.parameters, entry.result) = (parameters, result);
        *externs += 1;
    }

    fn events(&mut self, component: &'a tree::Component) -> Vec<(&'a Name, EventId)> {
        let mut events: Vec<(&Name, EventId)> = Vec::new();
        for member in &component.members {
            let tree::Member::Event(event) = member else { continue };
            let modifier = table::modifier_of(&event.name.text);
            let same = events.iter().find(|(name, _)| table::modifier_of(&name.text) == modifier);
            if let Some((first, _)) = same {
                self.mistakes.push(if first.text == event.name.text {
                    twice(&event.name, first.place)
                } else {
                    let message = format!("Both would be heard with `.{modifier}`");
                    let note = format!("{} is the other one", quoted(&first.text));
                    Mistake::error(event.name.place, message).help("Rename one of them").note(first.place, note)
                });
            }
            let parameters = self.parameters(&event.parameters, &[], false);
            self.only_plain(&parameters, "An event");
            self.not_too_many(&parameters, &event.name);
            for parameter in &parameters {
                if let Some(default) = parameter.default {
                    let message = format!("{} of an event has no default", quoted(&parameter.name.text));
                    self.mistakes.push(Mistake::error(default.place, message).help("Give it with every `emit`"));
                }
            }
            let parameters = parameters.into_iter().map(|p| (p.name.text.clone(), p.ty)).collect();
            let event = Event { name: event.name.text.clone(), parameters, place: event.place };
            let id = self.event(event);
            events.push((&member_event(member).name, id));
        }
        events
    }

    fn event(&mut self, event: Event) -> EventId {
        let is_same = |other: &Event| other.name == event.name && other.parameters == event.parameters;
        let known = self.world.events.iter().position(is_same);
        let id = known.unwrap_or(self.world.events.len());
        if known.is_none() {
            self.world.events.push(event);
        }
        EventId(id as u32)
    }

    fn endless_types(&mut self) {
        let types = &self.world.types;
        let mut held_by: Vec<Vec<usize>> = vec![Vec::new(); types.len()];
        let mut holds = Vec::with_capacity(types.len());
        let mut left = Vec::with_capacity(types.len());
        for (id, one) in types.iter().enumerate() {
            let held: Vec<_> = match &one.shape {
                TypeShape::Record(fields) => fields.iter().filter_map(|field| declared(&field.ty)).collect(),
                TypeShape::Enum(cases) => {
                    let held = cases.iter().map(|(_, holds)| holds.as_ref().and_then(declared));
                    held.collect::<Option<_>>().unwrap_or_default()
                }
            };
            left.push(if matches!(one.shape, TypeShape::Enum(_)) { held.len().min(1) } else { held.len() });
            held.iter().for_each(|held| held_by[*held].push(id));
            holds.push(held);
        }
        let mut ready: Vec<usize> = (0..left.len()).filter(|id| left[*id] == 0).collect();
        while let Some(id) = ready.pop() {
            for by in &held_by[id] {
                if left[*by] > 0 {
                    left[*by] -= 1;
                    if left[*by] == 0 {
                        ready.push(*by);
                    }
                }
            }
        }
        let is_endless = |id: &usize| {
            let mut seen = vec![false; types.len()];
            let mut next = holds[*id].clone();
            while let Some(held) = next.pop() {
                if held == *id {
                    return true;
                }
                if left[held] > 0 && !std::mem::replace(&mut seen[held], true) {
                    next.extend(&holds[held]);
                }
            }
            false
        };
        if let Some(id) = (0..types.len()).filter(|id| left[*id] > 0).find(is_endless) {
            let name = types[id].name;
            let message = format!("{} would hold itself without an end", quoted(&name.text));
            let help = match &types[id].shape {
                TypeShape::Record(_) => format!("Hold a list `[{0}]`, or `{0}?`, which may be `nil`", name.text),
                TypeShape::Enum(_) => "Add a case that holds nothing".to_owned(),
            };
            self.mistakes.push(Mistake::error(name.place, message).help(help));
        }
    }
}

fn declared(ty: &Type) -> Option<usize> {
    match ty {
        Type::Declared(id) => Some(id.0 as usize),
        _ => None,
    }
}

fn member_event(member: &tree::Member) -> &tree::Event {
    match member {
        tree::Member::Event(event) => event,
        _ => unreachable!(),
    }
}

fn is_worked_out(statements: &[tree::Statement]) -> bool {
    let Some((tree::Statement::Return { value: Some(_), .. }, lets)) = statements.split_last() else { return false };
    let is_plain =
        |value: &tree::Expr| !matches!(value.kind, tree::ExprKind::Await { .. } | tree::ExprKind::Timer { .. });
    lets.iter().all(|one| matches!(one, tree::Statement::Let(one) if is_plain(&one.value)))
}

fn has_function(ty: &Type) -> bool {
    match ty {
        Type::Function(..) => true,
        Type::List(of) | Type::Dictionary(of) | Type::Optional(of) => has_function(of),
        _ => false,
    }
}

fn twice_in_the_page(name: &Name, other: Place) -> Mistake {
    let message = format!("Two files of this page declare `env.{}`, and the app gives both with one name", name.text);
    let help = "Declare it in one file, and import that file in the other";
    Mistake::error(name.place, message).help(help).note(other, "It is also declared here")
}

pub fn twice(name: &Name, first: Place) -> Mistake {
    let message = format!("{} is declared twice", quoted(&name.text));
    Mistake::error(name.place, message).help("Rename one of them").note(first, "It is declared here first")
}
