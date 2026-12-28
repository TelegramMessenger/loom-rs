use std::rc::Rc;

use crate::limits::VALUE_DEPTH;
use crate::{Record, Value, double_text};

pub const TYPES: &str = "environmentTypes";
pub const OPTIONAL: &str = "optional";
pub const LIST: &str = "list";
pub const DICTIONARY: &str = "dictionary";
pub const RECORD: &str = "record";
pub const ENUM: &str = "enum";

const DEEPEST: usize = 2 * VALUE_DEPTH + 2;

pub(crate) struct Declared<'a> {
    types: &'a [Value],
    of: &'a Value,
}

pub(crate) struct Misfit {
    pub path: String,
    pub given: String,
    pub wanted: String,
}

impl Misfit {
    fn within(mut self, step: impl FnOnce() -> String) -> Misfit {
        self.path.insert_str(0, &step());
        self
    }
}

fn wrong(given: impl Into<String>, wanted: impl Into<String>) -> Option<Misfit> {
    Some(Misfit { path: String::new(), given: given.into(), wanted: wanted.into() })
}

pub(crate) fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "none",
        Value::Bool(_) => "a bool",
        Value::Int(_) | Value::Double(_) => "a number",
        Value::String(_) => "a string",
        Value::List(_) | Value::LongList(_) => "a list",
        Value::Record(_) => "a record",
    }
}

pub fn listed(names: Vec<(Rc<str>, Value)>, types: Vec<Value>) -> Value {
    Value::list(vec![Value::Record(Record::from_pairs(names)), Value::list(types)])
}

impl<'a> Declared<'a> {
    pub fn find(meta: &'a Record, name: &str) -> Option<Declared<'a>> {
        let [names, types] = meta.get(TYPES)?.as_list()? else { return None };
        Some(Declared { types: types.as_list()?, of: names.as_record()?.get(name)? })
    }

    pub fn misfit(&self, value: &Value) -> Option<Misfit> {
        self.compared(self.of, value, DEEPEST)
    }

    fn compared(&self, of: &Value, value: &Value, left: usize) -> Option<Misfit> {
        let left = left.checked_sub(1)?;
        let Value::Int(at) = of else { return None };
        match self.types.get(usize::try_from(*at).ok()?)? {
            Value::String(plain) => is_not_plain(plain, value),
            Value::List(parts) => {
                let [tag, member] = &parts[..] else { return None };
                self.is_not_made_of(tag.as_str()?, member, value, left)
            }
            _ => None,
        }
    }

    fn is_not_made_of(&self, tag: &str, member: &Value, value: &Value, left: usize) -> Option<Misfit> {
        match (tag, value) {
            (OPTIONAL, Value::Null) | (LIST, Value::LongList(_)) => None,
            (OPTIONAL, _) => self.compared(member, value, left),
            (LIST, Value::List(items)) => items
                .iter()
                .enumerate()
                .find_map(|(at, item)| Some(self.compared(member, item, left)?.within(|| format!("[{at}]")))),
            (DICTIONARY, Value::Record(record)) => record
                .iter()
                .find_map(|(key, item)| Some(self.compared(member, item, left)?.within(|| format!("[\"{key}\"]")))),
            (RECORD, Value::Record(record)) => member.as_record()?.iter().find_map(|(name, ty)| {
                let field = record.get(name).unwrap_or(&Value::Null);
                Some(self.compared(ty, field, left)?.within(|| format!(".{name}")))
            }),
            (ENUM, _) => self.is_no_case(member.as_record()?, value, left),
            (LIST, _) => wrong(kind(value), "a list"),
            (DICTIONARY | RECORD, _) => wrong(kind(value), "a record"),
            _ => None,
        }
    }

    fn is_no_case(&self, of: &Record, value: &Value, left: usize) -> Option<Misfit> {
        let (name, cases) = (of.get("name")?.as_str()?, of.get("cases")?.as_record()?);
        let wanted = || format!("a case of `{name}`");
        match value {
            Value::String(case) => match cases.get(case) {
                Some(Value::Null) => None,
                Some(_) => wrong(format!("`{case}` without its value"), wanted()),
                None => wrong(format!("`{case}`"), wanted()),
            },
            Value::Record(record) => {
                let case = record.get("$case").and_then(Value::as_str);
                let is_of_it = record.get("$enum").and_then(Value::as_str) == Some(name);
                let Some(case) = case.filter(|_| is_of_it) else { return wrong("a record", wanted()) };
                match cases.get(case) {
                    Some(Value::Null) => wrong(format!("`{case}` with a value"), wanted()),
                    Some(ty) => {
                        let held = record.get("$payload").unwrap_or(&Value::Null);
                        Some(self.compared(ty, held, left)?.within(|| format!(".{case}")))
                    }
                    None => wrong(format!("`{case}`"), wanted()),
                }
            }
            _ => wrong(kind(value), wanted()),
        }
    }
}

fn is_not_plain(plain: &str, value: &Value) -> Option<Misfit> {
    let wanted = match (plain, value) {
        ("bool", Value::Bool(_))
        | ("int", Value::Int(_))
        | ("number", Value::Int(_) | Value::Double(_))
        | ("string", Value::String(_))
        | ("record", Value::Record(_))
        | ("paint", Value::String(_) | Value::Record(_))
        | ("curve", Value::Int(_) | Value::Double(_) | Value::Record(_))
        | ("digits", Value::String(_) | Value::Bool(_)) => return None,
        ("int", Value::Double(n)) if n.fract() == 0.0 => return None,
        ("int", Value::Double(n)) => return wrong(double_text(*n), "a whole number"),
        ("bool", _) => "a bool",
        ("int", _) => "a whole number",
        ("number", _) => "a number",
        ("string", _) => "a string",
        ("record", _) => "a record",
        ("paint", _) => "a color or a gradient",
        ("curve", _) => "a curve",
        ("digits", _) => "a kind of digits",
        _ => return None,
    };
    wrong(kind(value), wanted)
}
