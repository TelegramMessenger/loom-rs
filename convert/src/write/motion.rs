use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{Argument, ArgumentValue, BinaryOp, Expr, ExprKind};
use loom_page::Value;
use loom_page::curve::{Curve, Shape};

use super::Writer;
use super::exprs::choose;
use super::make::{self, made};
use crate::know::ty::Ty;
use crate::know::{SlotKind, Use};
use crate::old::tree::{self, ExprKind as Old, Word};

const SPRINGS: &[(&str, f64, f64)] = &[
    ("spring", 0.5, 0.0),
    ("smooth", 0.5, 0.0),
    ("bouncy", 0.5, 0.3),
    ("snappy", 0.3, 0.15),
    ("interactive", 0.15, 0.0),
];
const LONGEST: f64 = 10.0;
const SOFT: (f64, f64, f64) = (3.0, 1000.0, 500.0);
const BOUNCE: (f64, f64, f64) = (5.0, 900.0, 88.0);

fn literal(e: &Expr) -> Option<f64> {
    match e.kind {
        ExprKind::Int(n) => Some(n as f64),
        ExprKind::Number(n) => Some(n),
        _ => None,
    }
}

fn spring(duration: f64, bounce: f64) -> Expr {
    let round = |n: f64| (n * 1000.0).round() / 1000.0;
    let mut arguments = vec![make::labelled("duration", make::number(round(duration)))];
    if round(bounce) != 0.0 {
        arguments.push(make::labelled("bounce", make::number(round(bounce))));
    }
    make::choice("spring", arguments)
}

fn physical((mass, stiffness, damping): (f64, f64, f64)) -> Expr {
    let period = 2.0 * std::f64::consts::PI / (stiffness / mass).sqrt();
    spring(period, 1.0 - damping / (2.0 * (stiffness * mass).sqrt()))
}

impl Writer<'_> {
    pub fn curve_text(&mut self, text: &str, seconds: Option<&Expr>) -> Option<Expr> {
        if let Some((_, duration, bounce)) = SPRINGS.iter().find(|(name, ..)| *name == text) {
            let Some(seconds) = seconds else { return Some(spring(*duration, *bounce)) };
            let whole = Curve::named(text).map_or(1.0, |curve| curve.duration);
            let stretched = match literal(seconds) {
                Some(seconds) => return Some(spring(duration * seconds / whole, *bounce)),
                None => ((duration / whole) * 1000.0).round() / 1000.0,
            };
            let seconds =
                made(ExprKind::Binary(BinaryOp::Mul, Box::new(seconds.clone()), Box::new(make::number(stretched))));
            let bounce = (*bounce != 0.0).then(|| make::labelled("bounce", make::number(*bounce)));
            let arguments = std::iter::once(make::labelled("duration", seconds)).chain(bounce);
            return Some(make::choice("spring", arguments.collect()));
        }
        let seconds = || make::plain(seconds.cloned().unwrap_or_else(|| make::number(0.25)));
        let plain = match text {
            "linear" | "easeIn" | "easeOut" | "easeInOut" => text,
            "default" | "ease" => "ease",
            _ => {
                let Shape::Bezier(a, b, c, d) = loom_page::curve::timing(&Value::string(text))? else { return None };
                let mut arguments: Vec<Argument> = [a, b, c, d].map(|n| make::plain(make::number(n))).into();
                arguments.push(seconds());
                return Some(make::choice("bezier", arguments));
            }
        };
        Some(make::choice(plain, vec![seconds()]))
    }

    pub fn timing(&mut self, e: &tree::Expr, seconds: Option<&Expr>) -> Expr {
        let place = e.place;
        match &e.kind {
            Old::Text(text) => {
                if let Some(curve) = self.curve_text(text, seconds) {
                    return Expr { place, ..curve };
                }
            }
            Old::Case(name, None) => {
                if let Some(curve) = self.curve_text(&name.text, seconds) {
                    return Expr { place, ..curve };
                }
            }
            Old::Choose(condition, a, b) => {
                let condition = self.truth(condition);
                let (a, b) = (self.timing(a, seconds), self.timing(b, seconds));
                return choose(condition, a, b, place);
            }
            Old::List(items) if items.len() == 4 => {
                let mut arguments: Vec<Argument> = items.iter().map(|e| make::plain(self.number(e))).collect();
                arguments.push(make::plain(seconds.cloned().unwrap_or_else(|| make::number(0.25))));
                return Expr { place, ..make::choice("bezier", arguments) };
            }
            Old::Call { path, arguments } if path.len() == 1 && path[0].text.starts_with("cubic") => {
                let mut arguments = self.plain_arguments(arguments);
                arguments.push(make::plain(seconds.cloned().unwrap_or_else(|| make::number(0.25))));
                return Expr { place, ..make::choice("bezier", arguments) };
            }
            Old::Call { path, arguments }
                if self
                    .know
                    .called_from(self.file, path)
                    .is_some_and(|(_, function)| self.know.result(function).plain() == &Ty::BuiltIn("Timing")) =>
            {
                let mut call = self.call(e, path, arguments, &Ty::Unknown);
                if let ExprKind::Call { arguments, .. } = &mut call.kind {
                    let seconds = seconds.cloned().unwrap_or_else(|| make::number(0.25));
                    let label = if arguments.is_empty() { None } else { Some(make::name("seconds")) };
                    arguments.push(Argument { label, value: ArgumentValue::Value(seconds) });
                }
                return call;
            }
            Old::Name(name) if self.is_timing(e) => {
                let seconds = seconds.cloned().unwrap_or_else(|| make::number(0.25));
                return Expr { place, ..make::function(name, vec![seconds]) };
            }
            _ => {}
        }
        let what = "a curve that the page works out: write it as .easeOut(seconds) or .bezier(…, seconds)";
        self.ask(place, "a curve that is worked out", what);
        self.natural(e)
    }

    fn is_timing(&self, e: &tree::Expr) -> bool {
        let Some(Use::Slot(at)) = self.know.used(e) else { return false };
        let slot = &self.know.slots[*at];
        slot.kind == SlotKind::State(Word::Let) && slot.ty.plain() == &Ty::BuiltIn("Timing")
    }

    pub fn curve(&mut self, e: &tree::Expr) -> Option<Expr> {
        let place = e.place;
        let kind = match &e.kind {
            Old::Bool(false) | Old::Nil => return None,
            Old::Number(n, _) if *n <= 0.0 => return None,
            Old::Bool(true) => return self.curve_text("default", None),
            Old::Text(text) => match text.parse::<f64>() {
                Ok(n) if n > 0.0 => return Some(make::choice("ease", vec![make::plain(make::number(n))])),
                _ => return self.curve_text(text, None).or_else(|| Some(self.timing(e, None))),
            },
            Old::Case(_, Some(arguments)) => {
                let Old::Case(name, _) = &e.kind else { return None };
                return Some(Expr { place, ..make::choice(&name.text, self.plain_arguments(arguments)) });
            }
            Old::Case(_, None) | Old::List(_) => return Some(self.timing(e, None)),
            Old::Record(entries) => {
                let given: Vec<(&str, &tree::Expr)> = entries
                    .iter()
                    .filter_map(|entry| match entry {
                        tree::Entry::Field { name, value } => Some((name.text.as_str(), value)),
                        tree::Entry::Spread(_) => None,
                    })
                    .collect();
                return self.curve_of(&given, place);
            }
            Old::Choose(condition, a, b) => {
                let (first, second) = (self.curve(a), self.curve(b));
                let still = || make::choice("linear", vec![make::plain(make::int(0))]);
                let condition = self.truth(condition);
                let (first, second) = (first.unwrap_or_else(still), second.unwrap_or_else(still));
                return Some(choose(condition, first, second, place));
            }
            _ => self.ty(e),
        };
        Some(match kind.plain() {
            Ty::BuiltIn("curve") => self.natural(e),
            Ty::BuiltIn("Timing") => self.timing(e, None),
            Ty::Int | Ty::Number | Ty::Unknown => {
                let seconds = self.number(e);
                Expr { place, ..make::choice("ease", vec![make::plain(seconds)]) }
            }
            _ => self.timing(e, None),
        })
    }

    pub fn curve_of(&mut self, given: &[(&str, &tree::Expr)], place: Place) -> Option<Expr> {
        let find = |name: &str| given.iter().find(|(label, _)| *label == name).map(|(_, e)| *e);
        let base = if let Some(response) = find("spring").or_else(|| find("response")) {
            let mut arguments = vec![make::labelled("duration", self.number(response))];
            if let Some(bounce) = find("bounce") {
                arguments.push(make::labelled("bounce", self.number(bounce)));
            }
            make::choice("spring", arguments)
        } else if let Some(stiffness) = find("stiffness") {
            let mut number = |name: &str, or: f64| find(name).map_or(Some(or), |e| literal(&self.number(e)));
            let (mass, damping) = (number("mass", 1.0), number("damping", -1.0));
            match (literal(&self.number(stiffness)), mass, damping) {
                (Some(stiffness), Some(mass), Some(damping)) => {
                    let critical = 2.0 * (stiffness * mass).sqrt();
                    let damping = if damping < 0.0 { critical } else { damping };
                    let mut time = |name: &str| find(name).and_then(|e| literal(&self.number(e)));
                    match (time("springDuration"), time("duration")) {
                        (Some(length), Some(seconds)) if length > 0.0 => {
                            let faster = length / seconds;
                            physical((mass, stiffness * faster * faster, damping * faster))
                        }
                        _ => physical((mass, stiffness, damping)),
                    }
                }
                _ => {
                    let what = "a spring of numbers the page works out: write .spring(duration:, bounce:)";
                    self.ask(place, "a curve that is worked out", what);
                    spring(0.5, 0.0)
                }
            }
        } else {
            let seconds = find("duration").map(|e| self.number(e));
            if seconds.as_ref().and_then(literal).is_some_and(|n| n <= 0.0) {
                return None;
            }
            let seconds = seconds.map(|e| if literal(&e).is_some_and(|n| n > LONGEST) { make::int(10) } else { e });
            match find("curve") {
                Some(curve) => {
                    let ty = self.ty(curve);
                    if ty.plain() == &Ty::BuiltIn("curve") {
                        self.natural(curve)
                    } else {
                        self.timing(curve, seconds.as_ref())
                    }
                }
                None => self.curve_text("default", seconds.as_ref())?,
            }
        };
        let base = Expr { place, ..base };
        match find("delay") {
            Some(delay) if literal(&self.number(delay)) != Some(0.0) => {
                let delay = self.number(delay);
                Some(make::method(base, "delay", vec![delay]))
            }
            _ => Some(base),
        }
    }

    pub fn transition(&mut self, e: &tree::Expr, owner: Option<&Expr>) -> Option<Vec<Argument>> {
        let place = e.place;
        match &e.kind {
            Old::Text(text) => Some(self.moves(text, owner, place)),
            Old::Case(name, None) => Some(self.moves(&name.text, owner, place)),
            Old::Choose(condition, a, b) => {
                let (first, second) = (self.transition(a, owner)?, self.transition(b, owner)?);
                let condition = self.truth(condition);
                self.either(condition, first, second, place)
            }
            Old::Binary(BinaryOp::Add, ..) | Old::Joined(_) => {
                let what = "a transition made from a text: write it as .slide(edge, by:) + .fade";
                self.ask(place, "a transition made from a text", what);
                None
            }
            _ => {
                let what = "a transition that comes from a value: write it here, one for each case";
                self.ask(place, "a transition made from a text", what);
                None
            }
        }
    }

    fn either(&mut self, condition: Expr, a: Vec<Argument>, b: Vec<Argument>, place: Place) -> Option<Vec<Argument>> {
        use loom_compiler::next::syntax::ArgumentValue::Value as Given;
        let find = |all: &[Argument], label: Option<&str>, position: usize| {
            let mut found = all.iter().filter(|a| a.label.as_ref().map(|l| l.text.as_str()) == label);
            match found.nth(position)?.value.clone() {
                Given(e) => Some(e),
                _ => None,
            }
        };
        let mut out = Vec::new();
        for (label, position, or) in [(None, 0, "none"), (Some("out"), 0, "fade"), (None, 1, "ease")] {
            let (first, second) = (find(&a, label, position), find(&b, label, position));
            if first.is_none() && second.is_none() {
                continue;
            }
            let other = |e: Option<Expr>, given: &Option<Expr>| {
                e.unwrap_or_else(|| if position == 1 { given.clone().expect("one is given") } else { make::dot(or) })
            };
            let (left, right) = (other(first.clone(), &second), other(second.clone(), &first));
            let is_same = left == right;
            let value = if is_same { left } else { choose(condition.clone(), left, right, place) };
            out.push(match label {
                Some(label) => make::labelled(label, value),
                None => make::plain(value),
            });
        }
        Some(out)
    }

    fn moves(&mut self, text: &str, owner: Option<&Expr>, place: Place) -> Vec<Argument> {
        let (first, last) = match text.split_once('|') {
            Some((a, b)) => (a, Some(b)),
            None => (text, None),
        };
        if first == "none" && last.is_none() {
            return vec![make::plain(make::dot("none"))];
        }
        if last.is_none() {
            let what = "it left with a fade as long as the change that took it away, and takes a time of its own now";
            self.look(place, "a transition that says only how it comes", what);
        }
        let (into, curve) = self.side(first, owner, false, place);
        let mut out = vec![make::plain(into.clone())];
        let mut curve = curve;
        match last {
            Some(last) => {
                let (leaves, other) = self.side(last, owner, true, place);
                if let (Some(a), Some(b)) = (&curve, &other)
                    && a != b
                    && first != "none"
                    && last != "none"
                {
                    let what = "it came and went with two curves, and has one now";
                    self.look(place, "a transition with two curves", what);
                }
                if first == "none" {
                    curve = other;
                }
                if leaves != into {
                    out.push(make::labelled("out", leaves));
                }
            }
            None if into.kind != make::dot("fade").kind => out.push(make::labelled("out", make::dot("fade"))),
            None => {}
        }
        out.extend(curve.map(make::plain));
        out
    }

    fn side(&mut self, text: &str, owner: Option<&Expr>, is_exit: bool, place: Place) -> (Expr, Option<Expr>) {
        let (kind, extra) = text.split_once('+').unwrap_or((text, ""));
        let mut parts = kind.splitn(3, '/');
        let kind = parts.next().unwrap_or_default();
        let seconds = parts.next().and_then(|n| n.parse::<f64>().ok());
        let curve = parts.next();
        let (name, amount) = match kind.split_once('@') {
            Some((name, amount)) => (name, amount.parse::<f64>().ok()),
            None => (kind, None),
        };
        let given = make::number;
        let mut moves = match seconds {
            Some(_) if curve == Some("spring") => Some(physical(SOFT)),
            Some(seconds) => {
                let name = curve.filter(|name| loom_page::curve::Shape::named(name).is_some());
                self.curve_text(name.unwrap_or("easeInOut"), Some(&given(seconds)))
            }
            None => owner.cloned().or_else(|| self.curve_text("easeInOut", Some(&given(0.2)))),
        };
        let fade = make::dot("fade");
        let both = |a: Expr, b: Expr| made(ExprKind::Binary(BinaryOp::Add, Box::new(a), Box::new(b)));
        let slide = |edge: &str, by: Option<f64>| {
            let mut arguments = vec![make::plain(make::dot(edge))];
            arguments.extend(by.map(|by| make::labelled("by", given(by))));
            make::choice("slide", arguments)
        };
        let scale = |from: f64| make::choice("scale", vec![make::labelled("from", given(from))]);
        let (base, fades) = name.strip_suffix("Fade").map_or((name, false), |base| (base, true));
        let edge = match base {
            "slideRight" => Some("trailing"),
            "slideLeft" => Some("leading"),
            "slideBottom" => Some("bottom"),
            "slideTop" => Some("top"),
            _ => None,
        };
        let shown = if let Some(edge) = edge {
            let move_ = slide(edge, amount);
            if fades { both(move_, fade) } else { move_ }
        } else {
            match name {
                "none" => return (make::dot("none"), None),
                "fade" | "opacity" => {
                    if seconds.is_none() && owner.is_none() {
                        moves = self.curve_text("linear", Some(&given(0.2)));
                    }
                    fade
                }
                "softGrow" | "softGrowHold" | "nativeSoftGrow" | "softShrink" | "nativeSoftShrink" => {
                    moves = Some(physical(SOFT));
                    both(scale(amount.unwrap_or(0.1)), fade)
                }
                "grow" | "shrink" => both(scale(amount.unwrap_or(0.2)), fade),
                "springGrow" | "springShrink" => {
                    moves = Some(physical(BOUNCE));
                    both(scale(amount.unwrap_or(0.2)), fade)
                }
                "scale" | "pop" if !is_exit => {
                    moves = Some(physical((1.0, 100.0, 14.0)));
                    both(scale(0.6), fade)
                }
                "bounce" if !is_exit => {
                    moves = Some(physical(BOUNCE));
                    both(scale(amount.unwrap_or(0.1)), fade)
                }
                "slideLeading" if !is_exit => {
                    moves = self.curve_text("easeOut", Some(&given(0.2)));
                    both(slide("leading", None), fade)
                }
                "slide" if !is_exit => {
                    moves = self.curve_text("easeOut", Some(&given(0.25)));
                    both(slide("bottom", Some(12.0)), fade)
                }
                _ => fade,
            }
        };
        let drift = extra.split('+').find_map(|part| part.strip_prefix('x')?.parse::<f64>().ok()).unwrap_or(0.0);
        if is_exit && drift != 0.0 {
            let edge = if drift > 0.0 { "trailing" } else { "leading" };
            return (both(shown, slide(edge, Some(drift.abs()))), moves);
        }
        let is_soft =
            ["soft", "nativeSoft", "spring", "pop", "scale", "bounce"].iter().any(|word| name.starts_with(word));
        if is_soft {
            let what = "the fade and the size had two curves, and have one now";
            self.look(place, "a transition with two curves", what);
        }
        (shown, moves)
    }
}
