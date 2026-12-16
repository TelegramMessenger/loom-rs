use std::collections::BTreeMap;

use loom_page::{Document, PropKey, PropValue, Record, Value, json};

use crate::syntax::{FileAst, Location, LoomType, TypeShape};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contract {
    pub title: String,
    pub states: Vec<State>,
    pub types: Vec<Type>,
    pub events: Vec<Event>,
    pub handlers: Vec<Handler>,
    pub strings: Vec<Text>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub line: u32,
    pub column: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub name: String,
    pub ty: LoomType,
    pub changed_by_page: bool,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    pub name: String,
    pub shape: Shape,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Record(Vec<(String, LoomType)>),
    Cases(Vec<(String, Option<LoomType>)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: String,
    pub arguments: Vec<LoomType>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Handler {
    pub name: String,
    pub parameters: Vec<String>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub key: String,
    pub arguments: usize,
    pub place: Place,
}

#[derive(Default)]
pub(crate) struct Notes {
    pub user: Option<Location>,
    pub events: Vec<(String, Vec<LoomType>, Location)>,
    pub strings: Vec<(String, usize, Location)>,
}

impl Notes {
    pub fn in_page(&self, loc: Location) -> Location {
        if loc.offset < crate::codegen::PRELUDE_BASE { loc } else { self.user.unwrap_or(loc) }
    }
}

impl From<Location> for Place {
    fn from(l: Location) -> Place {
        if l.offset < crate::codegen::PRELUDE_BASE {
            Place { line: l.line, column: l.column }
        } else {
            Place::default()
        }
    }
}

impl Contract {
    pub(crate) fn new(
        file: &FileAst,
        document: &Document,
        notes: Notes,
        type_of: impl Fn(&str) -> LoomType,
    ) -> Contract {
        let mut changed = crate::codegen::written_slots(&document.actions);
        for node in &document.nodes {
            changed.extend(node.props.iter().filter_map(|p| match (p.key, &p.value) {
                (_, PropValue::Binding(slot)) => Some(*slot),
                (PropKey::ScrollBinding | PropKey::GeometryBinding, PropValue::Constant(Value::Int(slot))) => {
                    Some(*slot as i32)
                }
                _ => None,
            }));
        }
        changed.extend(document.sources.iter().map(|s| s.slot));
        let states = file.state.iter().enumerate().filter(|(_, s)| !file.constant_names.contains(&s.0));
        let shape = |t: &crate::syntax::TypeDeclaration| match &t.shape {
            TypeShape::Record(fields) => Shape::Record(fields.iter().map(|(n, t)| (n.clone(), t.clone())).collect()),
            TypeShape::Enumeration(_) => {
                Shape::Cases(t.ordered_cases.iter().map(|c| (c.clone(), t.payloads.get(c).cloned())).collect())
            }
        };
        let mut events: Vec<Event> = Vec::new();
        for (name, arguments, loc) in notes.events {
            match events.iter_mut().find(|e| e.name == name && e.arguments.len() == arguments.len()) {
                Some(event) => {
                    for (known, found) in event.arguments.iter_mut().zip(arguments) {
                        *known = merged(known, found);
                    }
                }
                None => events.push(Event { name, arguments, place: loc.into() }),
            }
        }
        let mut strings: BTreeMap<(String, usize), Place> = BTreeMap::new();
        for (key, arguments, loc) in notes.strings {
            let place = strings.entry((key, arguments)).or_insert(loc.into());
            if *place == Place::default() {
                *place = loc.into();
            }
        }
        Contract {
            title: file.title.clone(),
            states: states
                .map(|(slot, (name, _, loc))| State {
                    name: name.clone(),
                    ty: type_of(name),
                    changed_by_page: changed.contains(&(slot as i32)),
                    place: (*loc).into(),
                })
                .collect(),
            types: file
                .types
                .iter()
                .map(|(name, t)| Type { name: name.clone(), shape: shape(t), place: t.loc.into() })
                .collect(),
            events,
            handlers: file
                .handlers
                .iter()
                .map(|h| Handler { name: h.name.clone(), parameters: h.params.clone(), place: h.loc.into() })
                .collect(),
            strings: strings.into_iter().map(|((key, arguments), place)| Text { key, arguments, place }).collect(),
        }
    }

    pub fn json(&self, page: &str) -> String {
        let text = |s: &str| Value::string(s);
        let placed = |mut fields: Vec<(&str, Value)>, place: Place| {
            fields.push(("line", Value::Int(i64::from(place.line))));
            fields.push(("column", Value::Int(i64::from(place.column))));
            record(fields)
        };
        let states = self.states.iter().map(|s| {
            let fields =
                vec![("name", text(&s.name)), ("type", ty(&s.ty)), ("changedByPage", Value::Bool(s.changed_by_page))];
            placed(fields, s.place)
        });
        let types = self.types.iter().map(|t| {
            let members = match &t.shape {
                Shape::Record(fields) => {
                    let field = |(name, t): &(String, LoomType)| record(vec![("name", text(name)), ("type", ty(t))]);
                    ("fields", Value::list(fields.iter().map(field).collect()))
                }
                Shape::Cases(cases) => {
                    let case = |(name, payload): &(String, Option<LoomType>)| match payload {
                        Some(t) => record(vec![("name", text(name)), ("type", ty(t))]),
                        None => record(vec![("name", text(name))]),
                    };
                    ("cases", Value::list(cases.iter().map(case).collect()))
                }
            };
            placed(vec![("name", text(&t.name)), members], t.place)
        });
        let events = self.events.iter().map(|e| {
            let arguments = Value::list(e.arguments.iter().map(ty).collect());
            placed(vec![("name", text(&e.name)), ("arguments", arguments)], e.place)
        });
        let handlers = self.handlers.iter().map(|h| {
            let parameters = Value::list(h.parameters.iter().map(|p| text(p)).collect());
            placed(vec![("name", text(&h.name)), ("parameters", parameters)], h.place)
        });
        let strings = self
            .strings
            .iter()
            .map(|s| placed(vec![("key", text(&s.key)), ("arguments", Value::Int(s.arguments as i64))], s.place));
        let sections = [
            ("states", states.collect::<Vec<_>>()),
            ("types", types.collect()),
            ("events", events.collect()),
            ("handlers", handlers.collect()),
            ("strings", strings.collect()),
        ];
        let mut out = String::from("{\n");
        out += &format!(
            "  \"version\": 1,\n  \"page\": {},\n  \"title\": {}",
            written(&text(page)),
            written(&text(&self.title))
        );
        for (name, rows) in sections {
            let rows: Vec<String> = rows.iter().map(|r| format!("\n    {}", written(r))).collect();
            let end = if rows.is_empty() { "" } else { "\n  " };
            out += &format!(",\n  \"{name}\": [{}{end}]", rows.join(","));
        }
        out + "\n}\n"
    }
}

fn merged(known: &LoomType, found: LoomType) -> LoomType {
    let number = |t: &LoomType| matches!(t, LoomType::Named(n) if matches!(n.as_str(), "int" | "double" | "number"));
    match (known, found) {
        (a, b) if *a == b => b,
        (LoomType::Unknown, _) | (_, LoomType::Unknown) => LoomType::Unknown,
        (a, b) if number(a) && number(&b) => LoomType::Named("double".into()),
        (LoomType::Null, b) => LoomType::Optional(Box::new(b)),
        (a, LoomType::Null) => LoomType::Optional(Box::new(a.unwrapped().clone())),
        (LoomType::Optional(a), b) if **a == b => known.clone(),
        (a, LoomType::Optional(b)) if *a == *b => LoomType::Optional(b),
        _ => LoomType::Unknown,
    }
}

fn record(fields: Vec<(&str, Value)>) -> Value {
    let mut out = Record::empty();
    for (name, value) in fields {
        out.set(name, value);
    }
    Value::Record(out)
}

fn ty(t: &LoomType) -> Value {
    match t {
        LoomType::Named(name) => Value::string(name),
        LoomType::List(element) => record(vec![("list", ty(element))]),
        LoomType::Optional(wrapped) => record(vec![("optional", ty(wrapped))]),
        LoomType::Dictionary(_, value) => record(vec![("dictionary", ty(value))]),
        LoomType::Null | LoomType::Unknown => Value::string("unknown"),
    }
}

fn written(value: &Value) -> String {
    json::encode(value).unwrap_or_default()
}
