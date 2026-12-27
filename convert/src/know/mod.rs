mod calls;
pub mod colors;
mod given;
mod reach;
mod shown;
pub mod ty;
mod walk;
pub mod wants;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use loom_compiler::next::syntax::Name;

use crate::old::tree::{self, Expr, ExprKind, Function, Item, Shape, TypeKind, TypeName, Word};
use crate::project::Project;
use crate::write::homes::shares_names;
use crate::write::types::own_type;
pub use calls::{is_together, plain_name};
use colors::Seen;
pub use reach::{Owner, Reach};
use ty::{Field, Ty};
pub use walk::argument_name;

const ROUNDS: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub enum Use {
    Slot(usize),
    Event(&'static str, String),
    Type(usize),
    File(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    State(Word),
    Parameter,
    Value,
    Local,
    Item,
    Index,
    Lambda,
    Fill,
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub name: String,
    pub file: usize,
    pub kind: SlotKind,
    pub declared: Option<Ty>,
    pub ty: Ty,
    pub is_changed: bool,
    pub is_bound: bool,
    pub is_used: bool,
    pub is_colored: bool,
    was: Option<Ty>,
    is_other: bool,
    gets_nil: bool,
    gets: Ty,
    wants: Ty,
    asks: Ty,
    seen: Seen,
}

pub struct Declared {
    pub name: String,
    pub file: usize,
    pub shape: DeclaredShape,
}

pub enum DeclaredShape {
    Record(Vec<(String, Ty)>),
    Enum(Vec<(String, Option<Ty>)>),
}

impl Declared {
    fn types(&self) -> impl Iterator<Item = &Ty> {
        const NONE: &Ty = &Ty::Nil;
        let (fields, cases) = match &self.shape {
            DeclaredShape::Record(fields) => (&fields[..], &[][..]),
            DeclaredShape::Enum(cases) => (&[][..], &cases[..]),
        };
        fields.iter().map(|(_, ty)| ty).chain(cases.iter().map(|(_, ty)| ty.as_ref().unwrap_or(NONE)))
    }

    fn has_names_of(&self, other: &Declared) -> bool {
        match (&self.shape, &other.shape) {
            (DeclaredShape::Record(one), DeclaredShape::Record(two)) => {
                one.len() == two.len() && one.iter().zip(two).all(|((a, _), (b, _))| a == b)
            }
            (DeclaredShape::Enum(one), DeclaredShape::Enum(two)) => {
                one.len() == two.len() && one.iter().zip(two).all(|((a, _), (b, _))| a == b)
            }
            _ => false,
        }
    }
}

#[derive(Default)]
pub struct Know<'a> {
    project: Option<&'a Project>,
    pub declared: Vec<Declared>,
    pub twins: Vec<usize>,
    pub colored: HashSet<(usize, String)>,
    nil_fields: HashSet<(usize, String)>,
    gets_nil: HashSet<(usize, String)>,
    fields_seen: HashMap<(usize, String), Seen>,
    is_coloring: bool,
    is_by_blank: bool,
    pub slots: Vec<Slot>,
    by_name: HashMap<*const Name, usize>,
    pub uses: HashMap<*const Expr, Use>,
    pub types: HashMap<*const Expr, Ty>,
    pub held: HashSet<*const Expr>,
    pub reaches: BTreeMap<Owner, Reach>,
    pub events: BTreeMap<(usize, String), Vec<(String, Ty)>>,
    pub least: BTreeMap<(usize, String), usize>,
    pub fills: HashMap<(usize, String, String), Vec<(String, Ty)>>,
    pub spans: HashSet<usize>,
    scrolls_to_rows: HashSet<usize>,
    taken: BTreeSet<String>,
    ids: HashMap<String, Vec<(usize, bool)>>,
    results: HashMap<*const Function, Ty>,
    asked: HashMap<*const Function, Ty>,
    targets: HashMap<*const Name, usize>,
    fill_types: HashMap<(String, String), Ty>,
    scope: walk::Scope,
}

impl<'a> Know<'a> {
    fn has_id(&mut self, file: usize, id: &str, scrolls: bool) {
        let views = self.ids.entry(id.into()).or_default();
        if !views.contains(&(file, scrolls)) {
            views.push((file, scrolls));
        }
    }

    pub fn scrolls(&self, file: usize, id: &str) -> (bool, bool) {
        let Some(views) = self.ids.get(id) else { return (false, false) };
        let has = |kind: bool| views.iter().any(|(at, it)| *it == kind && self.are_together(file, *at));
        (has(true), has(false))
    }

    pub fn is_scrolled_by_key(&self, file: usize) -> bool {
        self.scrolls_to_rows.iter().any(|at| self.are_together(file, *at))
    }

    fn are_together(&self, one: usize, other: usize) -> bool {
        let project = self.project();
        project.reached(one).contains(&other) || project.reached(other).contains(&one)
    }

    pub fn new(project: &'a Project) -> Know<'a> {
        let mut know = Know { project: Some(project), ..Know::default() };
        for (file, source) in project.sources.iter().enumerate() {
            for item in &source.tree.items {
                if let Item::Type(item) = item {
                    let shape = DeclaredShape::Record(Vec::new());
                    know.declared.push(Declared { name: item.name.text.clone(), file, shape });
                }
            }
        }
        let mut shapes = Vec::new();
        for (file, source) in project.sources.iter().enumerate() {
            for item in &source.tree.items {
                let Item::Type(item) = item else { continue };
                shapes.push(match &item.shape {
                    Shape::Record(fields) => DeclaredShape::Record(
                        fields.iter().map(|(name, ty)| (name.text.clone(), know.named(file, ty, &[]))).collect(),
                    ),
                    Shape::Enum(cases) => DeclaredShape::Enum(
                        cases
                            .iter()
                            .map(|(name, ty)| (name.text.clone(), ty.as_ref().map(|ty| know.named(file, ty, &[]))))
                            .collect(),
                    ),
                });
            }
        }
        for (id, (declared, shape)) in know.declared.iter_mut().zip(shapes).enumerate() {
            if let DeclaredShape::Record(fields) = &shape {
                let optional = fields.iter().filter(|(_, ty)| ty.is_optional());
                know.nil_fields.extend(optional.map(|(name, _)| (id, name.clone())));
            }
            declared.shape = shape;
        }
        know.declare_converted();
        know.find_twins();
        know.show_converted();
        know.walk_until_settled();
        if know.find_colors() {
            know.forget();
            know.walk_until_settled();
        }
        know.finish();
        know.walk();
        know.find_taken();
        know
    }

    fn walk_until_settled(&mut self) {
        for _ in 0..ROUNDS {
            let (events, fills) = (self.events.clone(), self.fills.clone());
            self.walk();
            if !self.settle() && events == self.events && fills == self.fills {
                break;
            }
        }
    }

    fn forget(&mut self) {
        self.events.clear();
        self.fills.clear();
        self.asked.clear();
        self.results.clear();
        for slot in self.slots.iter_mut().filter(|slot| slot.declared.is_none()) {
            slot.ty = Ty::Unknown;
        }
    }

    fn find_twins(&mut self) {
        let is_new = |id: usize| self.project().sources[self.declared[id].file].converted.is_some();
        let is_twin = |id: usize, other: usize| {
            let (one, two) = (&self.declared[id], &self.declared[other]);
            match (is_new(id), is_new(other)) {
                (false, false) => one.name == two.name && self.is_alike(id, other, 0),
                (false, true) => {
                    own_type(&one.name) == two.name
                        && shares_names(self, one.file, two.file)
                        && self.could_be(id, other, 0)
                }
                _ => false,
            }
        };
        let all = 0..self.declared.len();
        let twins = all.clone().map(|id| {
            let mut others = all.clone().filter(|other| *other != id && is_twin(id, *other)).collect::<Vec<_>>();
            others.push(id);
            others.sort_by_key(|other| (!is_new(*other), *other));
            others[0]
        });
        self.twins = twins.collect();
    }

    fn could_be(&self, old: usize, new: usize, depth: usize) -> bool {
        let (one, two) = (&self.declared[old], &self.declared[new]);
        one.has_names_of(two) && one.types().zip(two.types()).all(|(a, b)| self.could_be_type(a, b, depth))
    }

    fn could_be_type(&self, old: &Ty, new: &Ty, depth: usize) -> bool {
        match (old, new) {
            _ if old == new || *old == Ty::Unknown || colors::meant(old, new).is_some() => true,
            (Ty::List(a), Ty::List(b)) | (Ty::Map(a), Ty::Map(b)) | (Ty::Optional(a), Ty::Optional(b)) => {
                self.could_be_type(a, b, depth)
            }
            (Ty::Declared(a), Ty::Declared(b)) => depth > ROUNDS || self.could_be(*a, *b, depth + 1),
            _ => false,
        }
    }

    fn is_alike(&self, id: usize, other: usize, depth: usize) -> bool {
        let (one, two) = (&self.declared[id], &self.declared[other]);
        one.name == two.name
            && one.has_names_of(two)
            && one.types().zip(two.types()).all(|(a, b)| self.is_alike_type(a, b, depth))
    }

    fn is_alike_type(&self, a: &Ty, b: &Ty, depth: usize) -> bool {
        match (a, b) {
            (Ty::List(a), Ty::List(b)) | (Ty::Map(a), Ty::Map(b)) | (Ty::Optional(a), Ty::Optional(b)) => {
                self.is_alike_type(a, b, depth)
            }
            (Ty::Declared(a), Ty::Declared(b)) => a == b || depth > ROUNDS || self.is_alike(*a, *b, depth + 1),
            _ => a == b,
        }
    }

    pub fn project(&self) -> &'a Project {
        self.project.expect("Know::new sets it")
    }

    pub fn ty(&self, e: &Expr) -> Ty {
        self.types.get(&std::ptr::from_ref(e)).cloned().unwrap_or_default()
    }

    pub fn is_held(&self, e: &Expr) -> bool {
        self.held.contains(&std::ptr::from_ref(e))
    }

    pub fn used(&self, e: &Expr) -> Option<&Use> {
        self.uses.get(&std::ptr::from_ref(e))
    }

    pub fn slot(&self, name: &Name) -> Option<&Slot> {
        self.by_name.get(&std::ptr::from_ref(name)).map(|at| &self.slots[*at])
    }

    pub fn slot_at(&self, name: &Name) -> Option<usize> {
        self.by_name.get(&std::ptr::from_ref(name)).copied()
    }

    pub fn result(&self, function: &Function) -> Ty {
        self.results.get(&std::ptr::from_ref(function)).cloned().unwrap_or_default()
    }

    pub fn type_id(&self, file: usize, name: &str) -> Option<usize> {
        let is_old = |id: &usize| self.project().sources[self.declared[*id].file].converted.is_none();
        let new = own_type(name);
        if new == name {
            return self.exact_type(file, name);
        }
        self.exact_type(file, name).filter(is_old).or_else(|| self.exact_type(file, &new).filter(|id| !is_old(id)))
    }

    pub fn own_type(&self, file: usize, name: &str) -> Option<usize> {
        self.declared.iter().position(|ty| ty.name == name && ty.file == file)
    }

    fn exact_type(&self, file: usize, name: &str) -> Option<usize> {
        let found = self.own_type(file, name).or_else(|| {
            let source = &self.project().sources[file];
            let is_seen = |ty: &Declared| {
                self.project().sources[ty.file].is_shared
                    || source.imports.iter().any(|(alias, at)| alias.is_none() && *at == ty.file)
            };
            self.declared.iter().position(|ty| ty.name == name && is_seen(ty))
        });
        found.map(|id| self.twins.get(id).copied().unwrap_or(id))
    }

    pub fn named(&self, file: usize, name: &TypeName, generics: &[Name]) -> Ty {
        match &name.kind {
            TypeKind::List(of) => Ty::list(self.named(file, of, generics)),
            TypeKind::Dictionary(_, of) => Ty::map(self.named(file, of, generics)),
            TypeKind::Optional(of) => Ty::optional(self.named(file, of, generics)),
            TypeKind::Named { file: Some(alias), name } => {
                let at = self.project().alias(file, &alias.text);
                at.and_then(|at| self.type_id(at, &name.text)).map_or(Ty::Unknown, Ty::Declared)
            }
            TypeKind::Named { file: None, name } => match name.text.as_str() {
                text if generics.iter().any(|g| g.text == text) => Ty::Generic(text.into()),
                "string" => Ty::Text,
                "int" => Ty::Int,
                "double" | "number" => Ty::Number,
                "bool" => Ty::Bool,
                "date" => Ty::Date,
                "px" => Ty::Px,
                "fn" => Ty::Function,
                "record" => Ty::Shape(Vec::new()),
                text => self.type_id(file, text).map_or(Ty::Unknown, Ty::Declared),
            },
        }
    }

    pub fn field(&self, base: &Ty, name: &str) -> Ty {
        match base {
            Ty::Optional(of) => match self.field(of, name) {
                Ty::Unknown => Ty::Unknown,
                ty => Ty::optional(ty),
            },
            Ty::List(of) => match name {
                "count" => Ty::Int,
                "isEmpty" => Ty::Bool,
                "first" | "last" => Ty::optional((**of).clone()),
                _ => Ty::Unknown,
            },
            Ty::Text | Ty::Written => match name {
                "count" => Ty::Int,
                "isEmpty" => Ty::Bool,
                "upper" | "lower" => Ty::Text,
                _ => Ty::Unknown,
            },
            Ty::Map(of) => Ty::optional((**of).clone()),
            Ty::Shape(fields) => fields.iter().find(|f| f.name == name).map(|f| f.ty.clone()).unwrap_or_default(),
            Ty::Declared(id) => match &self.declared[*id].shape {
                DeclaredShape::Record(fields) => {
                    fields.iter().find(|f| f.0 == name).map(|f| f.1.clone()).unwrap_or_default()
                }
                DeclaredShape::Enum(_) => Ty::Unknown,
            },
            Ty::BuiltIn("Frame" | "Point" | "Size") => Ty::Number,
            Ty::BuiltIn("DateParts") => Ty::Int,
            Ty::BuiltIn("Span") => match name {
                "text" | "link" => Ty::Text,
                "weight" => Ty::BuiltIn("FontWeight"),
                "size" => Ty::Number,
                "color" => Ty::Color,
                "italic" | "mono" | "rounded" | "strike" | "underline" | "spoiler" => Ty::Bool,
                _ => Ty::Unknown,
            },
            _ => Ty::Unknown,
        }
    }

    pub fn is_enum(&self, ty: &Ty) -> bool {
        matches!(ty.plain(), Ty::Declared(id) if matches!(self.declared[*id].shape, DeclaredShape::Enum(_)))
    }

    pub fn is_record(&self, ty: &Ty) -> bool {
        match ty.plain() {
            Ty::Shape(_) => true,
            Ty::Declared(id) => matches!(self.declared[*id].shape, DeclaredShape::Record(_)),
            _ => false,
        }
    }

    pub fn callers_bind(&self, name: &Name) -> bool {
        self.slot(name).is_some_and(|slot| slot.is_bound || slot.is_changed)
    }

    fn settle(&mut self) -> bool {
        let mut has_changed = false;
        for id in 0..self.declared.len() {
            let twin = self.twins.get(id).copied().unwrap_or(id);
            if self.gets_nil.is_empty() || self.is_converted(self.declared[id].file) {
                continue;
            }
            let DeclaredShape::Record(fields) = &mut self.declared[id].shape else { continue };
            for (name, ty) in fields.iter_mut().filter(|(_, ty)| ty.is_unlike_nil()) {
                if self.gets_nil.contains(&(twin, name.clone())) {
                    *ty = Ty::optional(ty.clone());
                    has_changed = true;
                }
            }
        }
        for slot in &mut self.slots {
            slot.gets_nil = slot.gets.may_be_nil();
            let ty = slot.settled();
            has_changed |= ty != slot.ty;
            slot.ty = ty;
            slot.gets = Ty::Unknown;
            slot.asks = std::mem::take(&mut slot.wants);
        }
        has_changed
    }

    fn finish(&mut self) {
        for slot in &mut self.slots {
            slot.ty = finished(&slot.ty);
            slot.declared = Some(slot.ty.clone());
        }
        for ty in self.results.values_mut() {
            *ty = finished(ty);
        }
        for arguments in self.events.values_mut().chain(self.fills.values_mut()) {
            for (_, ty) in arguments {
                *ty = finished(ty);
            }
        }
    }
}

impl Slot {
    fn settled(&self) -> Ty {
        if let Some(declared) = &self.declared
            && *declared != Ty::Unknown
            && *declared != Ty::Shape(Vec::new())
        {
            if self.gets_nil && declared.is_unlike_nil() {
                return Ty::optional(declared.clone());
            }
            return declared.clone();
        }
        let ty = self.gets.refined(&self.wants);
        let is_state = matches!(self.kind, SlotKind::State(Word::State));
        if is_state && self.gets == Ty::Int && matches!(self.wants.plain(), Ty::List(_)) {
            return self.wants.plain().clone();
        }
        let number = || if ty.is_optional() { Ty::optional(Ty::Number) } else { Ty::Number };
        match ty.plain() {
            Ty::Image if is_state && !self.is_changed => Ty::Text,
            Ty::Image if self.kind == SlotKind::Item && self.gets == Ty::Written => Ty::Text,
            Ty::Int if self.wants.plain() == &Ty::Number && (is_state || self.kind == SlotKind::Parameter) => number(),
            Ty::Int if is_state && !self.is_changed && is_measure(&self.name) => number(),
            _ => ty,
        }
    }
}

const MEASURES: &[&str] = &["width", "height", "size", "radius", "offset", "opacity", "scale", "progress", "share"];

fn is_measure(name: &str) -> bool {
    let name = name.to_lowercase();
    MEASURES.iter().any(|measure| name.ends_with(measure))
}

pub fn finished(ty: &Ty) -> Ty {
    match ty {
        Ty::Written => Ty::Text,
        Ty::Numeric => Ty::Number,
        Ty::List(of) => Ty::list(finished(of)),
        Ty::Map(of) => Ty::map(finished(of)),
        Ty::Optional(of) => Ty::optional(finished(of)),
        Ty::Nil => Ty::Optional(Box::new(Ty::Unknown)),
        Ty::Shape(fields) => {
            Ty::Shape(fields.iter().map(|field| Field { ty: finished(&field.ty), ..field.clone() }).collect())
        }
        ty => ty.clone(),
    }
}

pub fn path(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Name(name) => Some(name.clone()),
        ExprKind::Field { of, name, .. } => Some(format!("{}.{}", path(of)?, name.text)),
        _ => None,
    }
}

pub fn matched<'c>(component: &tree::Component, arguments: &'c [tree::Argument]) -> Vec<Option<&'c tree::Argument>> {
    matched_names(&component.parameters, arguments)
}

pub fn matched_names<'c>(
    parameters: &[tree::Parameter],
    arguments: &'c [tree::Argument],
) -> Vec<Option<&'c tree::Argument>> {
    matched_by(parameters.iter().map(|parameter| &*parameter.name.text), arguments)
}

pub fn matched_by<'n, 'c>(
    names: impl Iterator<Item = &'n str>,
    arguments: &'c [tree::Argument],
) -> Vec<Option<&'c tree::Argument>> {
    let mut plain = arguments.iter().filter(|a| a.label.is_none());
    names.map(|name| arguments.iter().find(|a| a.is(name)).or_else(|| plain.next())).collect()
}
