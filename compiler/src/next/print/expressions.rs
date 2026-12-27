use super::super::parser::{operator, timer_word};
use super::super::place::Place;
use super::super::syntax::*;
use super::doc::{Doc, group, text};
use super::{Printer, names, noted_above, under};

const LOOSEST: u8 = 0;
const UNARY: u8 = 8;
const POSTFIX: u8 = 9;

fn strength(e: &Expr) -> u8 {
    match &e.kind {
        ExprKind::Choose { .. } | ExprKind::Lambda { .. } | ExprKind::Timer { .. } => LOOSEST,
        ExprKind::Binary(op, ..) => operator(*op).1,
        ExprKind::Unary(..) | ExprKind::Await { .. } => UNARY,
        ExprKind::Int(i64::MIN) => operator(BinaryOp::Sub).1,
        ExprKind::Int(n) if *n < 0 => UNARY,
        ExprKind::Number(n) | ExprKind::Percent(n) | ExprKind::Pixels(n) if n.is_sign_negative() => UNARY,
        _ => POSTFIX,
    }
}

fn is_group(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::List(_) | ExprKind::Dictionary(_) | ExprKind::Copy { .. } | ExprKind::Switch(_) => true,
        ExprKind::Lambda { body, .. } => is_group(body),
        _ => false,
    }
}

impl<'a> Printer<'a> {
    pub(super) fn expr(&mut self, e: &'a Expr) -> Doc {
        match &e.kind {
            ExprKind::Text(pieces) => self.pieces(pieces),
            ExprKind::List(items) => {
                self.list(["[", "]"], "", items, |item| item.place, inside(e.place), Printer::expr)
            }
            ExprKind::Dictionary(pairs) => self.dictionary(pairs, e.place),
            ExprKind::Copy { of, changes } => self.copy(of, changes, e.place),
            ExprKind::Member { of, .. } | ExprKind::Index { of, .. } | ExprKind::Call { of, .. } => {
                let gap = (of.place.end, e.place.end);
                let of = self.within(of, POSTFIX);
                self.link(of, &e.kind, gap)
            }
            ExprKind::Unary(op, of) => {
                let of = self.within(of, UNARY);
                after(if *op == UnaryOp::Not { "!" } else { "-" }, of)
            }
            ExprKind::Binary(op, a, b) => self.binary(*op, a, b),
            ExprKind::Choose { condition, then, otherwise } => self.choice(condition, then, otherwise),
            ExprKind::Switch(switch) => self.cases(switch, |printer, value, of| {
                let around = printer.comments.between(of.start, value.place.start);
                let value = printer.expr(value);
                Doc::Nest(under(around, " ", "", value))
            }),
            ExprKind::Lambda { names, body } => {
                let body = self.expr(body);
                after(lambda_head(names), body)
            }
            ExprKind::Await { timeout, call } => {
                let timeout = timeout.as_ref().map(|seconds| self.expr(seconds));
                let call = self.within(call, UNARY);
                awaited(timeout, call)
            }
            ExprKind::Timer { kind, seconds, body } => {
                let seconds = self.expr(seconds);
                let body = self.statements(body, e.place).short_block("");
                timed(*kind, seconds, body)
            }
            plain => text(plain_text(plain)),
        }
    }

    fn pieces(&mut self, pieces: &'a [Piece]) -> Doc {
        let mut all = vec![text("\"")];
        for piece in pieces {
            match piece {
                Piece::Text(plain) => all.push(text(escaped(plain))),
                Piece::Value(value) => {
                    all.push(text("\\("));
                    all.push(self.expr(value));
                    all.push(text(")"));
                }
            }
        }
        all.push(text("\""));
        Doc::All(all)
    }

    fn dictionary(&mut self, pairs: &'a [(Expr, Expr)], place: Place) -> Doc {
        if pairs.is_empty() {
            return text("[:]");
        }
        let of = |(key, value): &(Expr, Expr)| key.place.to(value.place);
        self.list(["[", "]"], "", pairs, of, inside(place), |printer, (key, value)| {
            Doc::All(vec![printer.expr(key), text(": "), printer.expr(value)])
        })
    }

    fn copy(&mut self, of: &'a Expr, changes: &'a [(Name, Expr)], place: Place) -> Doc {
        let first = (None, of);
        let all: Vec<(Option<&'a Name>, &'a Expr)> =
            std::iter::once(first).chain(changes.iter().map(|(name, value)| (Some(name), value))).collect();
        let part = |(name, value): &(Option<&Name>, &Expr)| name.map_or(value.place, |name| name.place.to(value.place));
        self.list(["{", "}"], " ", &all, part, inside(place), |printer, (name, value)| {
            let Some(name) = name else {
                let around = printer.comments.between(place.start + 1, value.place.start);
                return noted_above(around, after("...", printer.expr(value)), "");
            };
            after(format!("{}: ", name.text), printer.expr(value))
        })
    }

    fn link(&mut self, of: Doc, link: &'a ExprKind, gap: (u32, u32)) -> Doc {
        let link = match link {
            ExprKind::Member { name, optional, .. } => {
                text(format!("{}{}", if *optional { "?." } else { "." }, name.text))
            }
            ExprKind::Index { at, .. } => Doc::All(vec![text("["), self.expr(at), text("]")]),
            ExprKind::Call { arguments, .. } => self.arguments(arguments, gap),
            _ => text(""),
        };
        Doc::All(vec![of, link])
    }

    fn binary(&mut self, op: BinaryOp, a: &'a Expr, b: &'a Expr) -> Doc {
        let (sign, strength) = operator(op);
        let around = self.comments.between(a.place.end, b.place.start);
        let weakest = if op == BinaryOp::Coalesce { operator(BinaryOp::Add).1 } else { strength };
        let is_chain = matches!(a.kind, ExprKind::Binary(BinaryOp::Coalesce, ..));
        let a = self.within(a, if is_chain { strength } else { weakest });
        let b = self.within(b, weakest.max(strength + 1));
        group(vec![a, Doc::Nest(under(around, " ", &format!("{sign} "), b))])
    }

    fn choice(&mut self, condition: &'a Expr, then: &'a Expr, otherwise: &'a Expr) -> Doc {
        let above_then = self.comments.between(condition.place.end, then.place.start);
        let above_otherwise = self.comments.between(then.place.end, otherwise.place.start);
        let condition = self.within(condition, LOOSEST + 1);
        let then = under(above_then, " ", "? ", self.expr(then));
        let otherwise = under(above_otherwise, " ", ": ", self.expr(otherwise));
        group(vec![condition, Doc::Nest(then), Doc::Nest(otherwise)])
    }

    pub(super) fn part(&mut self, e: &'a Expr, is_alone: bool) -> Doc {
        self.within(e, if is_alone { LOOSEST } else { operator(BinaryOp::And).1 })
    }

    pub(super) fn value_of_let(&mut self, e: &'a Expr) -> Doc {
        let is_coalesce = matches!(e.kind, ExprKind::Binary(BinaryOp::Coalesce, ..));
        self.within(e, if is_coalesce { LOOSEST } else { operator(BinaryOp::Eq).1 })
    }

    fn within(&mut self, e: &'a Expr, weakest: u8) -> Doc {
        let is_postfix_of_percent = weakest == POSTFIX && matches!(e.kind, ExprKind::Percent(_));
        let doc = self.expr(e);
        if strength(e) >= weakest && !is_postfix_of_percent {
            return doc;
        }
        group(vec![text("("), doc, text(")")])
    }

    pub(super) fn arguments(&mut self, arguments: &'a [Argument], gap: (u32, u32)) -> Doc {
        if let [one @ Argument { value: ArgumentValue::Value(value), .. }] = arguments {
            let place = one.place();
            let is_beside = |comment: &Comment| match comment.stands {
                Stands::After => comment.place.start < place.start || comment.beside.end == place.end,
                Stands::Above | Stands::Before => {
                    comment.beside.start == place.start || comment.place.start > place.end
                }
            };
            if is_group(value) && !self.comments.has(gap.0..gap.1, is_beside) {
                return Doc::All(vec![text("("), self.argument(one), text(")")]);
            }
        }
        self.list(["(", ")"], "", arguments, Argument::place, gap, Printer::argument)
    }

    fn argument(&mut self, argument: &'a Argument) -> Doc {
        let label = argument.label.as_ref().map(|label| format!("{}: ", label.text)).unwrap_or_default();
        let value = match &argument.value {
            ArgumentValue::Value(value) => self.expr(value),
            ArgumentValue::Binding(target) => Doc::All(vec![text("$"), self.target(target)]),
        };
        after(label, value)
    }

    pub(super) fn target(&mut self, target: &'a Target) -> Doc {
        let mut all = vec![text(&target.name.text)];
        for step in &target.steps {
            match step {
                Step::Field(name) => all.push(text(format!(".{}", name.text))),
                Step::At(at) => all.extend([text("["), self.expr(at), text("]")]),
            }
        }
        Doc::All(all)
    }
}

fn inside(place: Place) -> (u32, u32) {
    (place.start, place.end)
}

fn after(head: impl Into<String>, doc: Doc) -> Doc {
    Doc::All(vec![text(head), doc])
}

fn lambda_head(all: &[Name]) -> String {
    let written = names(all);
    if all.len() == 1 { format!("{written} => ") } else { format!("({written}) => ") }
}

fn awaited(timeout: Option<Doc>, call: Doc) -> Doc {
    match timeout {
        Some(seconds) => Doc::All(vec![text("await(timeout: "), seconds, text(") "), call]),
        None => after("await ", call),
    }
}

fn timed(kind: TimerKind, seconds: Doc, body: Doc) -> Doc {
    Doc::All(vec![text(format!("{}(", timer_word(kind))), seconds, text(") "), body])
}

fn plain_text(kind: &ExprKind) -> String {
    match kind {
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::Int(i64::MIN) => format!("{} - 1", i64::MIN + 1),
        ExprKind::Int(n) => n.to_string(),
        ExprKind::Number(n) => {
            let written = n.clamp(f64::MIN, f64::MAX).to_string();
            if written.contains('.') { written } else { format!("{written}.0") }
        }
        ExprKind::Percent(n) => format!("{n}%"),
        ExprKind::Pixels(n) => format!("{n}px"),
        ExprKind::Color(color) => color_text(*color),
        ExprKind::Raw(raw) => raw_text(raw),
        ExprKind::Name(name) => name.clone(),
        ExprKind::Dot(name) => format!(".{name}"),
        _ => "nil".to_owned(),
    }
}

pub fn quoted(text: &str) -> String {
    format!("\"{}\"", escaped(text))
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' => out += "\\n",
            '\t' => out += "\\t",
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            c if c.is_control() => out += &format!("\\u{{{:X}}}", c as u32),
            c => out.push(c),
        }
    }
    out
}

fn raw_text(raw: &str) -> String {
    if raw.contains("\"\"\"") || raw.ends_with('"') || raw.contains('\r') {
        return quoted(raw);
    }
    let start = if raw.contains('\n') { "\n" } else { "" };
    format!("\"\"\"{start}{raw}\"\"\"")
}

fn color_text(color: u32) -> String {
    if color & 0xff != 0xff {
        return format!("#{color:08x}");
    }
    let rgb = color >> 8;
    let is_short = [rgb >> 16, rgb >> 8, rgb].iter().all(|part| (part & 0xff).is_multiple_of(17));
    if is_short {
        return format!("#{:x}{:x}{:x}", rgb >> 20, (rgb >> 12) & 15, (rgb >> 4) & 15);
    }
    format!("#{rgb:06x}")
}
