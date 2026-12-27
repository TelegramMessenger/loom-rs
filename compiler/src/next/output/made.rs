use loom_page::{BinaryOp, Instr, Value};

use super::checked::{Expr, ExprKind, Given, Type, Value as Written};
use super::expressions::{number, record};
use super::looks::Fields;
use super::scope::Scope;
use super::{Result, Writer, later};
use crate::next::table::{self, Default, ShapeKind};

const SECONDS: f64 = 0.25;

pub(super) fn word<'n>(ty: &Type, name: &'n str) -> &'n str {
    let shape = match ty.unwrapped() {
        Type::BuiltIn(shape) => shape,
        Type::Color | Type::Paint => "color",
        _ => return name,
    };
    match (shape, name) {
        ("Cursor", "hand") => "pointingHand",
        ("Cursor", "text") => "iBeam",
        ("Cursor", "resizeH") => "resizeLeftRight",
        ("Cursor", "resizeV") => "resizeUpDown",
        ("color", "white") => "#ffffff",
        ("color", "black") => "#000000",
        ("ScrollPlace" | "ListEnd", "start") => "top",
        ("ScrollPlace" | "ListEnd", "end") => "bottom",
        ("Digits", "equal") => "digits",
        ("Fit", "contain") => "fit",
        ("Fit", "cover") => "fill",
        ("BorderBackground", "full") => "outer",
        ("Role", "menuButton") => "button",
        ("Role", "progress") => "progressIndicator",
        ("Role", "text") => "staticText",
        ("Role", "tabs") => "tabGroup",
        _ => name,
    }
}

pub(super) fn field_s_name<'n>(ty: &Type, name: &'n str) -> &'n str {
    match (ty.unwrapped(), name) {
        (Type::BuiltIn("DateParts"), "offset") => "tzOffset",
        (Type::BuiltIn("Frame"), "x") => "rootX",
        (Type::BuiltIn("Frame"), "y") => "rootY",
        _ => name,
    }
}

fn default_value(value: &str) -> Value {
    match value {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => match value.parse() {
            Ok(n) => number(n),
            Err(_) => Value::string(value.trim_start_matches('.').trim_matches('"')),
        },
    }
}

pub(super) fn given<'a>(given: &'a [Given], name: &str) -> Option<&'a Expr> {
    given.iter().find(|given| given.name == name).and_then(|given| match &given.value {
        Written::Expr(e) => Some(e),
        Written::Binding(_) => None,
    })
}

impl<'a> Writer<'a> {
    pub(super) fn make(
        &mut self,
        e: &'a Expr,
        choice: Option<&'static str>,
        given: &'a [Given],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        match (&e.ty, choice) {
            (Type::Curve, Some(choice)) => self.curve(choice, given, scope, code),
            (_, Some(choice @ ("linear" | "radial" | "conic"))) => self.gradient(choice, given, scope, code),
            (Type::BuiltIn("Digits"), Some("natural")) => {
                code.push(Instr::Push(Value::Bool(false)));
                Ok(())
            }
            (Type::BuiltIn("TextTransition"), Some("push")) if !given.is_empty() => {
                let mut is_up = match super::made::given(given, "edge") {
                    Some(edge) => self.code(edge, scope)?,
                    None => return Err(later(e.place, "This push")),
                };
                is_up.extend([Instr::Push(Value::string("top")), Instr::Binary(BinaryOp::Eq)]);
                let word = |word: &str| vec![Instr::Push(Value::string(word))];
                let edge = self.one_of(is_up, word("pushUp"), word("push"))?;
                super::actions::append(code, edge);
                Ok(())
            }
            (_, Some(choice)) if given.is_empty() => {
                code.push(Instr::Push(Value::string(word(&e.ty, choice))));
                Ok(())
            }
            (Type::BuiltIn(name), None) => self.made_record(e, name, given, scope, code),
            (_, Some("material")) => Err(later(e.place, "A material here")),
            _ => Err(later(e.place, &self.page.written(&e.ty))),
        }
    }

    fn made_record(
        &mut self,
        e: &'a Expr,
        name: &str,
        written: &'a [Given],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        let Some(ShapeKind::Record(arguments)) = table::shape(name).map(|shape| &shape.kind) else {
            return Err(later(e.place, name));
        };
        let refused = |name: &str| Self::is_span(&e.ty) && matches!(name, "font" | "digits");
        if let Some(refused) = written.iter().find(|given| refused(given.name)) {
            return Err(later(e.place, &format!("{} of a span", refused.name)));
        }
        let mut fields = Fields::new();
        for argument in *arguments {
            let value = match (given(written, argument.name), argument.default) {
                (Some(value), _) => self.code(value, scope)?,
                (None, Default::Value(value)) => vec![Instr::Push(default_value(value))],
                (None, _) => continue,
            };
            fields.push((field_s_name(&e.ty, argument.name), value));
        }
        let made = self.gathered_code(fields);
        super::actions::append(code, made);
        Ok(())
    }

    fn gradient(
        &mut self,
        kind: &'static str,
        written: &'a [Given],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        let mut fields: Fields = vec![("type", vec![Instr::Push(Value::string(kind))])];
        for (name, field) in [("colors", "colors"), ("stops", "stops"), ("angle", "angle"), ("start", "startAngle")] {
            if let Some(value) = given(written, name) {
                fields.push((field, self.code(value, scope)?));
            }
        }
        for (name, field) in [("from", "start"), ("to", "end"), ("center", "center")] {
            if let Some(place) = given(written, name) {
                fields.push((field, self.point(place, scope)?));
            }
        }
        let ends = |name: &str| fields.iter().any(|field| field.0 == name);
        let missing = match (ends("start"), ends("end")) {
            (true, false) => Some(("end", 1.0)),
            (false, true) => Some(("start", 0.0)),
            _ => None,
        };
        if let Some((name, y)) = missing {
            fields.push((name, vec![Instr::Push(Value::list(vec![Value::Double(0.5), number(y)]))]));
        }
        let made = self.gathered_code(fields);
        super::actions::append(code, made);
        Ok(())
    }

    fn point(&mut self, place: &'a Expr, scope: &Scope<'a>) -> Result<Vec<Instr>> {
        let (written, inside) = self.resolved(place, scope);
        let ExprKind::Make { choice: Some(name), .. } = &written.kind else {
            if *written.ty.unwrapped() == Type::BuiltIn("Point") {
                return self.code(written, &inside);
            }
            return Err(later(place.place, "A place in a gradient that is worked out"));
        };
        let part = |first: &[&str], last: &[&str]| {
            let is_in = |words: &[&str]| words.contains(name);
            number(if is_in(first) {
                0.0
            } else if is_in(last) {
                1.0
            } else {
                0.5
            })
        };
        let x = part(&["topLeading", "leading", "bottomLeading"], &["topTrailing", "trailing", "bottomTrailing"]);
        let y = part(&["topLeading", "top", "topTrailing"], &["bottomLeading", "bottom", "bottomTrailing"]);
        Ok(vec![Instr::Push(Value::list(vec![x, y]))])
    }

    fn curve(&mut self, choice: &str, written: &'a [Given], scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        let or = |this: &mut Self, name: &str, default: f64, code: &mut Vec<Instr>| match given(written, name) {
            Some(value) => this.emit(value, scope, code),
            None => {
                code.push(Instr::Push(Value::Double(default)));
                Ok(())
            }
        };
        match choice {
            "ease" => return or(self, "seconds", SECONDS, code),
            "spring" => {
                or(self, "duration", 0.5, code)?;
                or(self, "bounce", 0.0, code)?;
                code.push(record(&["response", "bounce"]));
            }
            "bezier" => {
                for name in ["x1", "y1", "x2", "y2"] {
                    or(self, name, 0.0, code)?;
                }
                code.push(Instr::MakeList(4));
                or(self, "seconds", SECONDS, code)?;
                code.push(record(&["curve", "duration"]));
            }
            named => {
                code.push(Instr::Push(Value::string(named)));
                or(self, "seconds", SECONDS, code)?;
                code.push(record(&["curve", "duration"]));
            }
        }
        Ok(())
    }
}
