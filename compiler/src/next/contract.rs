use loom_page::{Record, Value, json, vm};

use super::checked::{BinaryOp, CodeKind, Component, Expr, ExprKind, Given, LocalKind, Page, Shape, Type, UnaryOp};
use super::files::Files;
use super::place::Place;
use super::table::{self, Argument, ShapeKind};

pub const VERSION: i64 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Contract {
    pub component: String,
    pub parameters: Vec<Parameter>,
    pub events: Vec<Message>,
    pub handlers: Vec<Message>,
    pub types: Vec<Declared>,
    pub functions: Vec<Function>,
    pub texts: Vec<Text>,
    pub files: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub name: String,
    pub ty: Told,
    pub binding: bool,
    pub needed: bool,
    pub default: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub at: At,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Declared {
    pub name: String,
    pub members: Members,
    pub at: Option<At>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Members {
    Fields(Vec<Parameter>),
    Cases(Vec<(String, Option<Told>)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub kind: CodeKind,
    pub library: Option<String>,
    pub name: String,
    pub app_name: String,
    pub parameters: Vec<Parameter>,
    pub result: Option<Told>,
    pub is_used: bool,
    pub at: At,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub key: String,
    pub values: usize,
    pub is_plural: bool,
    pub at: At,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    Name(String),
    Declared { name: String, file: String },
    List(Box<Told>),
    Dictionary(Box<Told>),
    Optional(Box<Told>),
    Any(Vec<Told>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct At {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

impl Contract {
    pub fn of(page: &Page, files: &Files) -> Contract {
        let told = |ty: &Type| Told::of(page, files, ty);
        let at = |place: Place| {
            let (line, column) = files.line_and_column(place);
            At { file: files.id(place.file).to_owned(), line, column }
        };
        let named = |name: &str, ty: &Type, default: Option<&Expr>| Parameter {
            name: name.to_owned(),
            ty: told(ty),
            binding: false,
            needed: default.is_none(),
            default: default.and_then(|default| constant(page, default)),
        };
        let opened: &Component = page.component(page.opened);
        let parameters = opened.parameters.iter().map(|p| {
            let local = page.local(p.local);
            let binding = local.kind == LocalKind::Binding;
            Parameter { binding, ..named(&local.name, &local.ty, p.default.as_ref()) }
        });
        let events = opened.sends.iter().map(|id| page.event(*id)).map(|event| Message {
            name: event.name.clone(),
            parameters: event.parameters.iter().map(|(name, ty)| named(name, ty, None)).collect(),
            at: at(event.place),
        });
        let called = page.functions.iter().filter(|function| function.is_public && function.of == Some(page.opened));
        let handlers = called.clone().map(|function| {
            let parameters = function.parameters.iter().map(|p| {
                let local = page.local(p.local);
                named(&local.name, &local.ty, p.default.as_ref())
            });
            Message { name: function.name.clone(), parameters: parameters.collect(), at: at(function.place) }
        });
        let types = page.types.iter().map(|declared| Declared {
            name: declared.name.clone(),
            members: match &declared.shape {
                Shape::Record(fields) => {
                    Members::Fields(fields.iter().map(|f| named(&f.name, &f.ty, f.default.as_ref())).collect())
                }
                Shape::Enum(cases) => {
                    Members::Cases(cases.iter().map(|c| (c.name.clone(), c.holds.as_ref().map(told))).collect())
                }
            },
            at: Some(at(declared.place)),
        });
        let functions = page.externs.iter().map(|external| Function {
            kind: external.kind,
            library: external.library.clone(),
            name: external.name.clone(),
            app_name: external.app_name(),
            parameters: external.parameters.iter().map(|p| named(&p.name, &p.ty, p.default.as_ref())).collect(),
            result: external.result.as_ref().map(told),
            is_used: external.is_used,
            at: at(external.place),
        });
        let texts = page.texts.iter().map(|text| Text {
            key: text.key.clone(),
            values: text.values,
            is_plural: text.is_plural,
            at: at(text.place),
        });
        let mut built_in = Vec::new();
        let mut see = |ty: &Type| names_in(ty, &mut built_in);
        opened.parameters.iter().for_each(|p| see(&page.local(p.local).ty));
        opened.sends.iter().flat_map(|id| &page.event(*id).parameters).for_each(|(_, ty)| see(ty));
        called.flat_map(|function| &function.parameters).for_each(|p| see(&page.local(p.local).ty));
        for declared in &page.types {
            match &declared.shape {
                Shape::Record(fields) => fields.iter().for_each(|field| see(&field.ty)),
                Shape::Enum(cases) => cases.iter().filter_map(|case| case.holds.as_ref()).for_each(&mut see),
            }
        }
        for external in &page.externs {
            external.parameters.iter().map(|p| &p.ty).chain(&external.result).for_each(&mut see);
        }
        let types = types.chain(built_in_types(built_in));
        Contract {
            component: opened.name.clone(),
            parameters: parameters.collect(),
            events: events.collect(),
            handlers: handlers.collect(),
            types: types.collect(),
            functions: functions.collect(),
            texts: texts.collect(),
            files: files.all.iter().map(|file| file.id.clone()).collect(),
        }
    }

    pub fn json(&self) -> String {
        let types = self.types.iter().map(|declared| {
            let members = match &declared.members {
                Members::Fields(fields) => ("fields", Value::list(fields.iter().map(Parameter::json).collect())),
                Members::Cases(cases) => {
                    let case = |(name, holds): &(String, Option<Told>)| {
                        let mut fields = vec![("name", Value::string(name))];
                        fields.extend(holds.as_ref().map(|ty| ("type", ty.json())));
                        record(fields)
                    };
                    ("cases", Value::list(cases.iter().map(case).collect()))
                }
            };
            let fields = vec![("name", Value::string(&declared.name)), members];
            declared.at.as_ref().map_or_else(|| record(fields.clone()), |at| at.json(fields.clone()))
        });
        let functions = self.functions.iter().map(|function| {
            let parameters = function.parameters.iter().map(Parameter::json).collect();
            let mut fields = vec![
                ("kind", Value::string(function.kind.word().trim_end_matches(" func"))),
                ("name", Value::string(&function.name)),
                ("path", Value::string(&function.app_name)),
                ("parameters", Value::list(parameters)),
            ];
            fields.extend(function.library.as_ref().map(|library| ("library", Value::string(library))));
            fields.extend(function.result.as_ref().map(|ty| ("result", ty.json())));
            fields.extend((!function.is_used).then_some(("used", Value::Bool(false))));
            function.at.json(fields)
        });
        let texts = self.texts.iter().map(|text| {
            let mut fields = vec![("key", Value::string(&text.key)), ("values", Value::Int(text.values as i64))];
            fields.extend(text.is_plural.then_some(("plural", Value::Bool(true))));
            text.at.json(fields)
        });
        let sections = [
            ("parameters", self.parameters.iter().map(Parameter::json).collect::<Vec<_>>()),
            ("events", self.events.iter().map(Message::json).collect()),
            ("handlers", self.handlers.iter().map(Message::json).collect()),
            ("types", types.collect()),
            ("functions", functions.collect()),
            ("texts", texts.collect()),
            ("files", self.files.iter().map(|file| Value::string(file)).collect()),
        ];
        let mut out =
            format!("{{\n  \"version\": {VERSION},\n  \"component\": {}", written(&Value::string(&self.component)));
        for (name, rows) in sections {
            let rows: Vec<String> = rows.iter().map(|row| format!("\n    {}", written(row))).collect();
            let end = if rows.is_empty() { "" } else { "\n  " };
            out += &format!(",\n  \"{name}\": [{}{end}]", rows.join(","));
        }
        out + "\n}\n"
    }
}

impl Told {
    fn of(page: &Page, files: &Files, ty: &Type) -> Told {
        let told = |ty: &Type| Box::new(Told::of(page, files, ty));
        match ty {
            Type::Declared(id) => {
                let declared = page.declared(*id);
                Told::Declared { name: declared.name.clone(), file: files.id(declared.place.file).to_owned() }
            }
            Type::List(of) => Told::List(told(of)),
            Type::Dictionary(of) => Told::Dictionary(told(of)),
            Type::Optional(of) => Told::Optional(told(of)),
            other => Told::Name(page.written(other)),
        }
    }

    fn built_in(ty: &Type) -> Told {
        match ty {
            Type::List(of) => Told::List(Box::new(Told::built_in(of))),
            Type::Dictionary(of) => Told::Dictionary(Box::new(Told::built_in(of))),
            Type::Optional(of) => Told::Optional(Box::new(Told::built_in(of))),
            other => Told::Name(other.written(&|_| String::new())),
        }
    }

    fn json(&self) -> Value {
        match self {
            Told::Name(name) => Value::string(name),
            Told::Declared { name, file } => {
                record(vec![("declared", Value::string(name)), ("file", Value::string(file))])
            }
            Told::List(of) => record(vec![("list", of.json())]),
            Told::Dictionary(of) => record(vec![("dictionary", of.json())]),
            Told::Optional(of) => record(vec![("optional", of.json())]),
            Told::Any(all) => record(vec![("any", Value::list(all.iter().map(Told::json).collect()))]),
        }
    }
}

impl Message {
    fn json(&self) -> Value {
        let parameters = self.parameters.iter().map(Parameter::json).collect();
        self.at.json(vec![("name", Value::string(&self.name)), ("parameters", Value::list(parameters))])
    }
}

impl Parameter {
    fn json(&self) -> Value {
        let mut fields = vec![("name", Value::string(&self.name)), ("type", self.ty.json())];
        if self.binding {
            fields.push(("binding", Value::Bool(true)));
        }
        if !self.needed {
            fields.push(("needed", Value::Bool(false)));
        }
        fields.extend(self.default.clone().map(|default| ("default", default)));
        record(fields)
    }
}

impl At {
    fn json(&self, mut fields: Vec<(&str, Value)>) -> Value {
        fields.push(("file", Value::string(&self.file)));
        fields.push(("line", Value::Int(self.line.into())));
        fields.push(("column", Value::Int(self.column.into())));
        record(fields)
    }
}

fn names_in(ty: &Type, found: &mut Vec<&'static str>) {
    match ty {
        Type::BuiltIn(name) if !found.contains(name) => found.push(name),
        Type::List(of) | Type::Dictionary(of) | Type::Optional(of) => names_in(of, found),
        _ => {}
    }
}

fn built_in_types(mut names: Vec<&'static str>) -> Vec<Declared> {
    let mut all = Vec::new();
    let mut next = 0;
    while let Some(name) = names.get(next).copied() {
        next += 1;
        let members = match table::shape(name).map(|shape| &shape.kind) {
            Some(ShapeKind::Record(fields)) => {
                let fields = fields.iter();
                fields.clone().for_each(|field| field.accepts().iter().for_each(|ty| names_in(ty, &mut names)));
                Members::Fields(fields.map(built_in_field).collect())
            }
            Some(ShapeKind::Choice(choices)) if choices.iter().all(|choice| choice.arguments.is_empty()) => {
                let choices = choices.iter();
                Members::Cases(choices.map(|choice| (choice.name.to_owned(), None)).collect())
            }
            _ => continue,
        };
        all.push(Declared { name: name.to_owned(), members, at: None });
    }
    all
}

fn built_in_field(field: &Argument) -> Parameter {
    let accepts = field.accepts();
    let is_optional = accepts.iter().any(|ty| matches!(ty, Type::Optional(_)));
    let mut told: Vec<Told> = accepts.iter().map(Told::built_in).collect();
    let ty = if told.len() == 1 { told.remove(0) } else { Told::Any(told) };
    let default = match field.default {
        table::Default::Value(text) => built_in_default(text),
        _ => is_optional.then_some(Value::Null),
    };
    Parameter {
        name: field.name.to_owned(),
        ty,
        binding: false,
        needed: field.default == table::Default::Needed,
        default,
    }
}

fn built_in_default(text: &str) -> Option<Value> {
    match text.strip_prefix('.') {
        Some(name) if name.chars().all(char::is_alphabetic) => Some(record(vec![("case", Value::string(name))])),
        _ => json::parse(text),
    }
}

fn constant(page: &Page, e: &Expr) -> Option<Value> {
    Some(match &e.kind {
        ExprKind::Nil => Value::Null,
        ExprKind::Bool(b) => Value::Bool(*b),
        ExprKind::Int(n) => Value::Int(*n),
        ExprKind::Number(n) => Value::Double(*n),
        ExprKind::Percent(n) => Value::string(&format!("{n}%")),
        ExprKind::Pixels(n) => Value::string(&format!("{n}px")),
        ExprKind::Color(color) => Value::string(&format!("#{color:08x}")),
        ExprKind::App { name, .. } => record(vec![("app", Value::string(name))]),
        ExprKind::Text(text) => Value::string(text),
        ExprKind::Unary(UnaryOp::Neg, of) => match constant(page, of)? {
            Value::Int(n) => Value::Int(n.wrapping_neg()),
            Value::Double(n) => Value::Double(-n),
            Value::String(n) => Value::string(&n.strip_prefix('-').map_or(format!("-{n}"), str::to_owned)),
            _ => return None,
        },
        ExprKind::Binary(op @ (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div), a, b) => {
            let (a, b) = (constant(page, a)?, constant(page, b)?);
            let is_text = matches!((&a, &b), (Value::String(_), _) | (_, Value::String(_)));
            let made = if is_text && e.ty != Type::String { Value::Null } else { vm::binary(*op, &a, &b) };
            (made != Value::Null).then_some(made)?
        }
        ExprKind::Widen(of) => constant(page, of)?,
        ExprKind::List(items) => Value::list(items.iter().map(|item| constant(page, item)).collect::<Option<_>>()?),
        ExprKind::Dictionary(items) => {
            let mut fields = Record::empty();
            for (key, value) in items {
                let Value::String(key) = constant(page, key)? else { return None };
                fields.set(&key, constant(page, value)?);
            }
            Value::Record(fields)
        }
        ExprKind::Record(values) => {
            let Type::Declared(id) = e.ty else { return None };
            let Shape::Record(fields) = &page.declared(id).shape else { return None };
            let names = fields.iter().map(|field| field.name.as_str());
            record(names.zip(values).map(|(name, value)| Some((name, constant(page, value)?))).collect::<Option<_>>()?)
        }
        ExprKind::Copy { of, changes } => {
            let Value::Record(mut fields) = constant(page, of)? else { return None };
            for (name, value) in changes {
                fields.set(name, constant(page, value)?);
            }
            Value::Record(fields)
        }
        ExprKind::Field { of, name, optional } => match constant(page, of)? {
            Value::Record(fields) => fields.get(name)?.clone(),
            Value::Null if *optional => Value::Null,
            _ => return None,
        },
        ExprKind::Make { choice, given } => {
            let value = |given: &Given| match &given.value {
                super::checked::Value::Expr(e) => Some((given.name, constant(page, e)?)),
                super::checked::Value::Binding(_) => None,
            };
            let fields: Vec<_> = given.iter().map(value).collect::<Option<_>>()?;
            match choice {
                Some(choice) if fields.is_empty() => record(vec![("case", Value::string(choice))]),
                Some(choice) => record(vec![("case", Value::string(choice)), ("holds", record(fields))]),
                None => record(fields),
            }
        }
        ExprKind::Case { name, holds } => {
            let mut fields = vec![("case", Value::string(name))];
            if let Some(holds) = holds {
                fields.push(("holds", constant(page, holds)?));
            }
            record(fields)
        }
        ExprKind::Constant(id) => constant(page, &page.constant(*id).value)?,
        _ => return None,
    })
}

fn record(fields: Vec<(&str, Value)>) -> Value {
    let mut out = Record::empty();
    for (name, value) in fields {
        out.set(name, value);
    }
    Value::Record(out)
}

fn written(value: &Value) -> String {
    json::encode(value).unwrap_or_default()
}
