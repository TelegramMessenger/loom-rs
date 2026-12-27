use loom_page::{BinaryOp, EachOp, Instr, Prop, PropKey, Value};

use super::actions::append;
use super::checked::{BuiltIn, Condition, Expr, Modifier, Type, Value as Written, View};
use super::expressions::record;
use super::looks::Fields;
use super::made::given;
use super::modifiers::{Set, laid};
use super::scope::{Bound, Scope};
use super::views::Layer;
use super::{Result, Writer, later};

const MADE: [(&str, &str); 8] = [
    ("size", "size"),
    ("italic", "italic"),
    ("color", "foreground"),
    ("underline", "underline"),
    ("strike", "strikethrough"),
    ("link", "link"),
    ("spoiler", "spoiler"),
    ("image", "image"),
];

fn push(value: impl Into<Value>) -> Vec<Instr> {
    vec![Instr::Push(value.into())]
}

impl<'a> Writer<'a> {
    pub(super) fn spans(&mut self, view: &'a BuiltIn, scope: &Scope<'a>, props: &mut Vec<Prop>) -> Result<()> {
        let code = match (given(&view.given, "spans"), &view.block) {
            (Some(spans), _) => self.made_spans(spans, scope)?,
            (None, Some(block)) => self.span_list(&block.views, scope)?,
            (None, None) => vec![Instr::MakeList(0)],
        };
        props.push(Prop::new(PropKey::Spans, self.settled(code)));
        Ok(())
    }

    fn made_spans(&mut self, spans: &'a Expr, scope: &Scope<'a>) -> Result<Vec<Instr>> {
        let mut code = self.code(spans, scope)?;
        let base = scope.count;
        let field = |name: &str| vec![Instr::Local(base), Instr::Field(name.into())];
        let mut fields: Fields = vec![("text", field("text"))];
        for (name, from) in MADE {
            fields.push((name, field(from)));
        }
        let weight = self.one_of(field("bold"), push("bold"), field("weight"))?;
        fields.push(("weight", weight));
        for (name, design) in [("mono", "monospaced"), ("rounded", "rounded")] {
            let mut is = field("design");
            is.extend([Instr::Push(Value::string(design)), Instr::Binary(BinaryOp::Eq)]);
            fields.push((name, is));
        }
        let span = self.gathered_code(fields);
        let span = self.intern(span);
        code.push(Instr::Each(EachOp::Map, span, base as u8));
        Ok(code)
    }

    fn span_list(&mut self, views: &'a [View], scope: &Scope<'a>) -> Result<Vec<Instr>> {
        let mut all = Vec::new();
        let mut scope = scope.clone();
        for view in views {
            let more = match view {
                View::BuiltIn(span) if span.name == "Span" => {
                    let mut code = self.span(span, &scope)?;
                    code.push(Instr::MakeList(1));
                    code
                }
                View::Let(one) => {
                    scope.bind(one.local, Bound::Given(&one.value, scope.clone()));
                    continue;
                }
                View::For { each, .. } => {
                    let base = scope.count;
                    let mut inside = scope.at(base + EachOp::Map.frame() as i32);
                    inside.bind(each.item, Bound::Local(base));
                    if let Some(index) = each.index {
                        inside.bind(index, Bound::Local(base + 1));
                    }
                    let [View::BuiltIn(span)] = &each.body[..] else {
                        return Err(later(each.place, "A for with more than one span in it"));
                    };
                    let span = self.span(span, &inside)?;
                    let span = self.kept(span);
                    let mut code = self.code(&each.list, &scope)?;
                    code.push(Instr::Each(EachOp::Map, span, base as u8));
                    code
                }
                View::If(branch) => {
                    let mut tests = Vec::new();
                    for condition in &branch.conditions {
                        let Condition::Is(is) = condition else {
                            return Err(later(branch.place, "Spans behind an if let"));
                        };
                        tests.push(self.code(is, &scope)?);
                    }
                    let test = self.all(tests)?;
                    let then = self.span_list(&branch.then, &scope)?;
                    let otherwise = self.span_list(&branch.otherwise, &scope)?;
                    self.one_of(test, then, otherwise)?
                }
                _ => return Err(later(self.at, "This among spans")),
            };
            let is_first = all.is_empty();
            append(&mut all, more);
            if !is_first {
                all.push(Instr::Binary(BinaryOp::Add));
            }
        }
        if all.is_empty() {
            all.push(Instr::MakeList(0));
        }
        Ok(all)
    }

    fn span(&mut self, span: &'a BuiltIn, scope: &Scope<'a>) -> Result<Vec<Instr>> {
        let mut fields: Fields = match (given(&span.given, "text"), given(&span.given, "image")) {
            _ if span.name != "Span" => return Err(later(span.place, "This among spans")),
            (Some(text), _) => vec![("text", self.code(text, scope)?)],
            (None, Some(image)) => vec![("text", push("")), ("image", self.code(image, scope)?)],
            (None, None) => return Err(later(span.place, "This among spans")),
        };
        if let Some(Modifier::Extern { place, .. }) =
            span.modifiers.iter().find(|modifier| matches!(modifier, Modifier::Extern { .. }))
        {
            return Err(later(*place, "A modifier of the app on a span"));
        }
        let layer = Layer { modifiers: &span.modifiers, scope: scope.clone() };
        for set in laid(std::slice::from_ref(&layer), scope)? {
            self.span_modifier(&set, &mut fields)?;
        }
        let names: Vec<&str> = fields.iter().map(|field| field.0).collect();
        let mut code = Vec::new();
        for (_, field) in &fields {
            append(&mut code, field.clone());
        }
        code.push(record(&names));
        Ok(code)
    }

    fn span_modifier(&mut self, set: &Set<'a>, fields: &mut Fields) -> Result<()> {
        let mut put = |name: &'static str, code: Vec<Instr>| {
            fields.retain(|field| field.0 != name);
            fields.push((name, code));
        };
        let on = || push(Value::Bool(true));
        match set.name {
            "bold" => put("weight", push("bold")),
            "italic" => put("italic", on()),
            "underline" => put("underline", on()),
            "strikethrough" => put("strike", on()),
            "spoiler" => put("spoiler", on()),
            "link" => put("link", self.given_code(set, "target")?.unwrap_or_default()),
            "foreground" => {
                let Some((Written::Expr(paint), scope)) = set.get("paint") else { return Ok(()) };
                if set.given.len() > 1 || !self.is_color(paint, scope) {
                    return Err(later(set.place, "This foreground of a span"));
                }
                put("color", self.code(paint, scope)?);
            }
            "font" => {
                for (name, value, scope) in &set.given {
                    let Written::Expr(value) = value else { continue };
                    let field = match *name {
                        "size" => "size",
                        "weight" => "weight",
                        "italic" => "italic",
                        "design" => match self.constant(value, scope)?.as_ref().and_then(Value::as_str) {
                            Some("monospaced") => {
                                put("mono", on());
                                continue;
                            }
                            Some("rounded") => {
                                put("rounded", on());
                                continue;
                            }
                            _ => return Err(later(value.place, "This design in a span")),
                        },
                        _ => return Err(later(value.place, &format!(".font({name}:) of a span"))),
                    };
                    put(field, self.code(value, scope)?);
                }
            }
            name => return Err(later(set.place, &format!(".{name} of a span"))),
        }
        Ok(())
    }

    pub(super) fn is_span(ty: &Type) -> bool {
        *ty.unwrapped() == Type::BuiltIn("Span")
    }
}
