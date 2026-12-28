use std::collections::HashMap;
use std::rc::Rc;

use loom_page::declared::{DICTIONARY, ENUM, LIST, OPTIONAL, RECORD, TYPES, listed};
use loom_page::{Record, Value};

use super::checked::{Page, Shape, Type, TypeId};
use crate::next::table::{self, ShapeKind};

const ANY: &str = "any";

#[derive(Default)]
pub(super) struct Types {
    names: Vec<(Rc<str>, Value)>,
    types: Vec<Value>,
    known: HashMap<TypeId, i64>,
}

fn tagged(tag: &str, member: Value) -> Value {
    Value::list(vec![Value::string(tag), member])
}

impl Types {
    pub fn add(&mut self, page: &Page, name: &str, ty: &Type) {
        let at = self.number(page, ty);
        self.names.push((name.into(), at));
    }

    pub fn told(self) -> Option<(Rc<str>, Value)> {
        (!self.names.is_empty()).then(|| (TYPES.into(), listed(self.names, self.types)))
    }

    fn number(&mut self, page: &Page, ty: &Type) -> Value {
        if let Type::Declared(id) = ty {
            return Value::Int(self.declared(page, *id));
        }
        let made = match ty {
            Type::Optional(of) => tagged(OPTIONAL, self.number(page, of)),
            Type::List(of) => tagged(LIST, self.number(page, of)),
            Type::Dictionary(of) => tagged(DICTIONARY, self.number(page, of)),
            _ => Value::string(plain(ty).unwrap_or(ANY)),
        };
        let known = self.types.iter().position(|known| *known == made);
        Value::Int(known.unwrap_or_else(|| {
            self.types.push(made);
            self.types.len() - 1
        }) as i64)
    }

    fn declared(&mut self, page: &Page, id: TypeId) -> i64 {
        if let Some(&known) = self.known.get(&id) {
            return known;
        }
        let at = self.types.len();
        self.types.push(Value::Null);
        self.known.insert(id, at as i64);
        let declared = page.declared(id);
        self.types[at] = match &declared.shape {
            Shape::Record(fields) => {
                let fields = fields.iter().map(|field| (Rc::from(&*field.name), self.number(page, &field.ty)));
                tagged(RECORD, Value::Record(Record::from_pairs(fields.collect::<Vec<_>>())))
            }
            Shape::Enum(cases) => {
                let cases = cases.iter().map(|case| {
                    let held = case.holds.as_ref().map_or(Value::Null, |held| self.number(page, held));
                    (Rc::from(&*case.name), held)
                });
                let cases = Value::Record(Record::from_pairs(cases.collect::<Vec<_>>()));
                let name = Value::string(&declared.name);
                tagged(ENUM, Value::Record(Record::from_pairs([("name".into(), name), ("cases".into(), cases)])))
            }
        };
        at as i64
    }
}

fn plain(ty: &Type) -> Option<&'static str> {
    Some(match ty {
        Type::Declared(_) | Type::Optional(_) | Type::List(_) | Type::Dictionary(_) => return None,
        Type::String | Type::Color => "string",
        Type::Bool => "bool",
        Type::Int => "int",
        Type::Number | Type::Px | Type::Length | Type::Date => "number",
        Type::Paint => "paint",
        Type::Curve => "curve",
        Type::BuiltIn("Digits") => "digits",
        Type::BuiltIn("TextTransition") => "string",
        Type::BuiltIn("image" | "font" | "material") => "string",
        Type::BuiltIn(name) => match table::shape(name).map(|shape| &shape.kind) {
            Some(ShapeKind::Record(_)) => "record",
            Some(ShapeKind::Choice(choices)) if choices.iter().all(|choice| choice.arguments.is_empty()) => "string",
            _ => ANY,
        },
        _ => ANY,
    })
}
