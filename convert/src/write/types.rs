use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{Expr, Name, TypeKind, TypeName};
use loom_compiler::next::table;

use super::homes::{Homes, free, has_component, shares_names};
use super::make;
use crate::know::ty::{Field, Ty};
use crate::know::{DeclaredShape, Know, SlotKind};

#[derive(Clone, Debug)]
pub struct Record {
    pub name: String,
    pub file: usize,
    pub fields: Vec<Field>,
    pub declared: Option<usize>,
    pub is_open: bool,
}

impl Record {
    pub fn kind(&self, field: &Field) -> Ty {
        let is_plain = matches!(field.ty.plain(), Ty::Bool | Ty::Text | Ty::Written | Ty::List(_));
        if field.is_always || self.is_open || is_plain { field.ty.clone() } else { Ty::optional(field.ty.clone()) }
    }
}

#[derive(Default)]
pub struct Records {
    pub all: Vec<Record>,
    joined: Vec<Vec<Field>>,
}

pub const UNKNOWN: &str = "unknown";

impl Records {
    pub fn new(know: &Know, homes: &Homes, order: &[usize]) -> Records {
        let mut records = Records::default();
        for (id, declared) in know.declared.iter().enumerate() {
            let DeclaredShape::Record(fields) = &declared.shape else { continue };
            if !homes.is_written(know, id) {
                continue;
            }
            let fields = fields
                .iter()
                .map(|(name, ty)| Field { name: name.clone(), ty: ty.clone(), is_always: !ty.is_optional() })
                .collect();
            let (name, file) = (homes.own_name(id).to_owned(), homes.file(id));
            records.all.push(Record { name, file, fields, declared: Some(id), is_open: false });
        }
        let rank = |kind: SlotKind| match kind {
            SlotKind::State(_) => 0,
            SlotKind::Parameter => 1,
            _ => 2,
        };
        let mut slots: Vec<_> = know.slots.iter().collect();
        let turn = |file: usize| order.iter().position(|at| *at == file);
        slots.sort_by_key(|slot| (turn(slot.file), rank(slot.kind)));
        for slot in &slots {
            joined(&slot.ty, &mut records.joined);
        }
        for slot in slots {
            records.add(know, homes, slot.file, &slot.ty, &slot.name);
        }
        let events = know.events.iter().flat_map(|((file, _), given)| given.iter().map(|(name, ty)| (*file, name, ty)));
        for (file, name, ty) in events {
            records.add(know, homes, file, ty, name);
        }
        for record in &mut records.all {
            record.is_open = record.declared.is_none() && record.fields.iter().all(|field| !field.is_always);
        }
        records
    }

    fn add(&mut self, know: &Know, homes: &Homes, file: usize, ty: &Ty, hint: &str) {
        match ty {
            Ty::List(of) => self.add(know, homes, file, of, &single(hint)),
            Ty::Map(of) => self.add(know, homes, file, of, &single(hint)),
            Ty::Optional(of) => self.add(know, homes, file, of, hint),
            Ty::Shape(fields) if !fields.is_empty() => {
                for field in fields {
                    self.add(know, homes, file, &field.ty, &field.name);
                }
                if let Some(at) = self.fitting(know, file, fields) {
                    let known = &mut self.all[at];
                    if known.declared.is_none() {
                        known.fields = merged(&known.fields, fields);
                    }
                    return;
                }
                let name = self.free(know, homes, file, hint);
                self.all.push(Record { name, file, fields: fields.clone(), declared: None, is_open: false });
            }
            _ => {}
        }
    }

    fn fitting(&self, know: &Know, file: usize, fields: &[Field]) -> Option<usize> {
        let names = |fields: &[Field]| fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        let wanted = names(fields);
        let fits = |record: &(usize, &Record)| {
            let known = names(&record.1.fields);
            (wanted.iter().all(|name| known.contains(name))
                || (record.1.declared.is_none() && known.iter().all(|name| wanted.contains(name))))
                && (record.1.declared.is_some() || self.are_together(&record.1.fields, fields))
                && fields.iter().all(|f| {
                    let other = record.1.fields.iter().find(|known| known.name == f.name);
                    other.is_none_or(|known| known.ty.joined(&f.ty) != Ty::Mixed)
                })
        };
        let all = self.all.iter().enumerate().filter(|(_, record)| shares_names(know, file, record.file));
        all.filter(fits).min_by_key(|(_, record)| record.fields.len().abs_diff(fields.len())).map(|(at, _)| at)
    }

    fn are_together(&self, a: &[Field], b: &[Field]) -> bool {
        let is_made = |fields: &[Field]| fields.iter().any(|field| field.is_always);
        let has = |fields: &[Field], name: &str| fields.iter().any(|field| field.name == name);
        let lacks = |from: &[Field], other: &[Field]| {
            from.iter().filter(|f| f.is_always && !has(other, &f.name)).map(|f| f.name.clone()).collect::<Vec<_>>()
        };
        let mut missing = lacks(a, b);
        missing.extend(lacks(b, a));
        if missing.is_empty() || !is_made(a) || !is_made(b) {
            return true;
        }
        self.joined.iter().any(|all| {
            a.iter().chain(b).all(|field| has(all, &field.name))
                && missing.iter().all(|name| all.iter().any(|field| field.name == *name && !field.is_always))
        })
    }

    pub fn named(&self, know: &Know, file: usize, fields: &[Field]) -> Option<&Record> {
        self.fitting(know, file, fields).map(|at| &self.all[at])
    }

    fn free(&self, know: &Know, homes: &Homes, file: usize, hint: &str) -> String {
        let project = know.project();
        let is_near = |at: usize| shares_names(know, file, at) || shares_names(know, at, file);
        free(&capital(hint), |name| {
            table::view(name).is_some()
                || table::shape(name).is_some()
                || self.all.iter().any(|record| record.name == name && is_near(record.file))
                || homes.is_name_of(know, file, name)
                || (0..project.sources.len()).any(|at| is_near(at) && has_component(project, at, name))
        })
    }
}

fn joined(ty: &Ty, all: &mut Vec<Vec<Field>>) {
    match ty {
        Ty::List(of) | Ty::Map(of) | Ty::Optional(of) => joined(of, all),
        Ty::Shape(fields) => {
            if fields.iter().any(|field| field.is_always) && fields.iter().any(|field| !field.is_always) {
                all.push(fields.clone());
            }
            fields.iter().for_each(|field| joined(&field.ty, all));
        }
        _ => {}
    }
}

fn merged(a: &[Field], b: &[Field]) -> Vec<Field> {
    let (a, b) = (Ty::Shape(a.to_vec()), Ty::Shape(b.to_vec()));
    let Ty::Shape(joined) = a.refined(&b) else { return Vec::new() };
    let find = |ty: &Ty, name: &str| match ty {
        Ty::Shape(fields) => fields.iter().find(|field| field.name == name).map(|field| field.is_always),
        _ => None,
    };
    let is_made = |ty: &Ty| matches!(ty, Ty::Shape(fields) if fields.iter().any(|field| field.is_always));
    joined
        .into_iter()
        .map(|field| {
            let is_always = match (find(&a, &field.name), find(&b, &field.name)) {
                (Some(one), Some(other)) => one || other,
                (Some(one), None) => one && !is_made(&b),
                (None, Some(other)) => other && !is_made(&a),
                (None, None) => false,
            };
            Field { is_always, ..field }
        })
        .collect()
}

pub fn capital(name: &str) -> String {
    let mut out = String::new();
    let mut is_start = true;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            is_start = true;
        } else if is_start {
            out.extend(c.to_uppercase());
            is_start = false;
        } else {
            out.push(c);
        }
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) { format!("N{out}") } else { out }
}

pub fn single(name: &str) -> String {
    for (many, one) in [("ies", "y"), ("sses", "ss"), ("xes", "x"), ("ches", "ch"), ("shes", "sh")] {
        if let Some(stem) = name.strip_suffix(many) {
            return format!("{stem}{one}");
        }
    }
    match name.strip_suffix('s') {
        Some(stem) if !stem.ends_with('s') && !stem.is_empty() => stem.into(),
        _ => format!("{name}Item"),
    }
}

impl super::Writer<'_> {
    pub fn type_name(&self, ty: &Ty) -> TypeName {
        self.placed_type(ty, Place::default())
    }

    pub fn placed_type(&self, ty: &Ty, place: Place) -> TypeName {
        let kind = match ty {
            Ty::List(of) => TypeKind::List(Box::new(self.type_name(of))),
            Ty::Map(of) => TypeKind::Dictionary(Box::new(self.type_name(of))),
            Ty::Optional(of) => TypeKind::Optional(Box::new(self.type_name(of))),
            Ty::Declared(id) if self.know.spans.contains(id) => {
                TypeKind::Named { library: None, name: make::name("Span") }
            }
            Ty::Declared(id) => {
                let homes = &self.whole.homes;
                let seen = homes.seen(self.know, self.file, *id).unwrap_or(*id);
                let library = self.alias_of(homes.file(seen)).map(|alias| make::name(&alias));
                TypeKind::Named { library, name: make::name(homes.own_name(seen)) }
            }
            Ty::Shape(_) if self.is_span(ty) => TypeKind::Named { library: None, name: make::name("Span") },
            Ty::Shape(fields) => {
                let found =
                    self.whole.records.named(self.know, self.file, fields).map_or(UNKNOWN, |record| &record.name);
                TypeKind::Named { library: None, name: make::name(found) }
            }
            other => TypeKind::Named { library: None, name: make::name(word(other)) },
        };
        TypeName { kind, place }
    }

    pub fn field_s_name(&mut self, ty: &Ty, name: &Name) -> Name {
        if *ty.plain() == Ty::BuiltIn("Frame") && matches!(name.text.as_str(), "x" | "y") {
            let what = format!(
                "`{0}` was how far a ScrollView is scrolled, and nil on another view; it is the place in the window \
                 now: read ScrollView($offset), or leave it out",
                name.text
            );
            self.ask(name.place, "the x or y of a geometry", &what);
        }
        Name { text: field_s_name(ty, &name.text).into(), place: name.place }
    }

    pub fn is_told(&self, ty: &Ty) -> bool {
        match ty {
            Ty::List(of) | Ty::Map(of) | Ty::Optional(of) => self.is_told(of),
            Ty::Shape(fields) => self.whole.records.named(self.know, self.file, fields).is_some(),
            other => word(other) != UNKNOWN || matches!(other, Ty::Declared(_)),
        }
    }

    pub fn is_span(&self, ty: &Ty) -> bool {
        match ty.plain() {
            Ty::BuiltIn(name) => *name == "Span",
            Ty::Declared(id) => self.know.spans.contains(id),
            Ty::Shape(fields) => {
                let found = self.whole.records.named(self.know, self.file, fields).and_then(|record| record.declared);
                found.is_some_and(|id| self.know.spans.contains(&id))
            }
            _ => false,
        }
    }

    pub fn type_base(&self, id: usize) -> Expr {
        match self.type_name(&Ty::Declared(id)).kind {
            TypeKind::Named { library: Some(alias), name } => make::member(make::named(&alias.text), &name.text),
            TypeKind::Named { library: None, name } => make::named(&name.text),
            _ => make::named(UNKNOWN),
        }
    }

    fn alias_of(&self, file: usize) -> Option<String> {
        let found = self.project.sources[self.file].imports.iter().find(|(_, at)| *at == file);
        found.and_then(|(alias, _)| alias.clone())
    }
}

pub fn own_type(name: &str) -> String {
    let words = ["bool", "int", "number", "string", "px", "date", "color", "image", "font", "paint", "curve"];
    if table::shape(name).is_some() || words.contains(&name) { format!("{name}Data") } else { name.into() }
}

pub fn own_view(name: &str) -> String {
    if table::view(name).is_some() { format!("{name}View") } else { name.into() }
}

pub fn field_s_name<'n>(ty: &Ty, name: &'n str) -> &'n str {
    match (ty.plain(), name) {
        (Ty::BuiltIn("DateParts"), "tzOffset") => "offset",
        (Ty::BuiltIn("Frame"), "rootX") => "x",
        (Ty::BuiltIn("Frame"), "rootY") => "y",
        _ => name,
    }
}

pub fn span_field(name: &str) -> &str {
    match name {
        "color" => "foreground",
        "strike" => "strikethrough",
        name => name,
    }
}

fn word(ty: &Ty) -> &str {
    match ty {
        Ty::Bool => "bool",
        Ty::Int => "int",
        Ty::Number | Ty::Percent => "number",
        Ty::Px => "px",
        Ty::Date => "date",
        Ty::Text | Ty::Written => "string",
        Ty::Color => "color",
        Ty::Image => "image",
        Ty::Font => "font",
        Ty::Timer => "Timer",
        Ty::BuiltIn(name) => name,
        Ty::Generic(name) => name,
        _ => UNKNOWN,
    }
}
