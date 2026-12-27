use loom_compiler::next::syntax::{Declaration, File, Parameter, TypeKind, TypeName};
use loom_page::{Record, Value};

const DEPTH: usize = 6;

pub struct Given<'f> {
    pub files: Vec<&'f File>,
    pub round: i64,
}

impl Given<'_> {
    pub fn value(&self, parameter: &Parameter) -> Option<Value> {
        self.made(&parameter.ty, &parameter.name.text, 0)
    }

    fn made(&self, ty: &TypeName, name: &str, depth: usize) -> Option<Value> {
        let n = self.round;
        match &ty.kind {
            _ if depth > DEPTH => None,
            TypeKind::Optional(inside) if n % 2 == 0 => self.made(inside, name, depth + 1).map(|_| Value::Null),
            TypeKind::Optional(inside) => self.made(inside, name, depth + 1),
            TypeKind::List(inside) => {
                let rows = (0..n + 2)
                    .map(|at| Given { files: self.files.clone(), round: n + at }.made(inside, name, depth + 1));
                rows.collect::<Option<Vec<_>>>().map(Value::list)
            }
            TypeKind::Dictionary(_) | TypeKind::Function(..) | TypeKind::Named { library: Some(_), .. } => None,
            TypeKind::Named { name: named, .. } => match named.text.as_str() {
                "bool" => Some(Value::Bool(n % 2 == 1)),
                "int" => Some(Value::Int(n)),
                "number" | "length" => Some(Value::Double(n as f64 + 0.5)),
                "string" => Some(Value::string(&format!("{name} {n}"))),
                "color" => Some(Value::string("#8800ff")),
                "image" => Some(Value::string("star")),
                "Span" => {
                    Some(Value::Record(Record::from_pairs([("text".into(), Value::string(&format!("{name} {n}")))])))
                }
                named => self.record(named, depth).or_else(|| self.case(named)),
            },
        }
    }

    fn declared(&self) -> impl Iterator<Item = &Declaration> {
        self.files.iter().flat_map(|file| &file.declarations)
    }

    fn case(&self, named: &str) -> Option<Value> {
        self.declared().find_map(|declaration| match declaration {
            Declaration::Enum(it) if it.name.text == named && it.cases.iter().all(|case| case.holds.is_none()) => {
                let case = it.cases.get(self.round as usize % it.cases.len().max(1))?;
                Some(Value::string(&case.name.text))
            }
            _ => None,
        })
    }

    fn record(&self, named: &str, depth: usize) -> Option<Value> {
        let record = self.declared().find_map(|declaration| match declaration {
            Declaration::Record(record) if record.name.text == named => Some(record),
            _ => None,
        })?;
        let fields = record.fields.iter().map(|field| {
            let value = self.made(&field.ty, &field.name.text, depth + 1)?;
            Some((field.name.text.as_str().into(), value))
        });
        Some(Value::Record(Record::from_pairs(fields.collect::<Option<Vec<_>>>()?)))
    }
}
