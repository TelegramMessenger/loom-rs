use super::super::checked::{AppName, Expr, ExprKind, Type, TypeId};
use super::super::mistake::Mistake;
use super::super::place::Place;
use super::super::table::{self, Part, guessed};
use super::Checker;
use super::close::closest;
use super::convert::percentage_for_a_length;
use super::world::{Meaning, TypeShape, holds_percentage, quoted};

pub const ONLY_THE_LANGUAGE: &str = "Only the language makes one";
const MOST_LISTED: usize = 12;

pub fn listed<'n>(names: impl IntoIterator<Item = &'n str>) -> String {
    joined(names.into_iter().map(quoted).collect(), "and")
}

pub fn has_or<'n>(has: &str, names: impl IntoIterator<Item = &'n str>, nothing: &str) -> String {
    let all = listed(names);
    if all.is_empty() { nothing.to_owned() } else { format!("{has} {all}") }
}

pub fn joined(mut names: Vec<String>, word: &str) -> String {
    let more = names.len().saturating_sub(MOST_LISTED);
    if more > 0 {
        names.truncate(MOST_LISTED);
        names.push(format!("{more} more"));
    }
    match names.pop() {
        None => String::new(),
        Some(last) if names.is_empty() => last,
        Some(last) => format!("{} {word} {last}", names.join(", ")),
    }
}

pub fn instead_of_nil(ty: &Type) -> &'static str {
    match ty {
        Type::String => "\"\"",
        Type::Bool => "false",
        Type::List(_) => "[]",
        ty if ty.is_numeric() => "0",
        _ => "…",
    }
}

impl Checker<'_> {
    pub fn told_types(&self, types: &[Type]) -> String {
        let mut told: Vec<String> = Vec::new();
        for ty in types {
            let ty = self.told_type(ty);
            if !told.contains(&ty) {
                told.push(ty);
            }
        }
        joined(told, "or")
    }

    pub fn mismatch(&mut self, takes: &str, e: &Expr, wanted: &[Type]) {
        let source = self.written(e.place).trim();
        self.mismatch_as(takes, e, wanted, source, |help| help);
    }

    pub fn mismatch_as(
        &mut self,
        takes: &str,
        e: &Expr,
        wanted: &[Type],
        source: &str,
        told: impl FnOnce(String) -> String,
    ) {
        if e.ty == Type::Wrong || wanted.contains(&Type::Wrong) {
            return;
        }
        if let Some(part) = percentage_for_a_length(e, wanted) {
            let message = format!("A percentage of what? {takes} points or `px`");
            return self.fail(Mistake::error(part.place, message));
        }
        if e.ty == Type::Extent && wanted.contains(&Type::Percent) {
            let message = format!("{takes} points or a percentage, and this may be either");
            return self.error(e.place, message, "Write both sides in points, or both as a percentage");
        }
        if holds_percentage(&e.ty) && self.told_type(&e.ty) == self.told_types(wanted) {
            let message = format!("{takes} {}, and this may be `nil`", self.told_types(wanted));
            let help = self.help_with(e, wanted, source).map(told);
            let mistake = Mistake::error(e.place, message);
            return self.fail(match help {
                Some(help) => mistake.help(help),
                None => mistake,
            });
        }
        let found = match &e.ty {
            Type::Optional(_) => format!("{}, which may be `nil`", self.told_type(&e.ty)),
            ty => self.told_type(ty),
        };
        let message = format!("{takes} {}, not {found}", self.told_types(wanted));
        let mut mistake = Mistake::error(e.place, message);
        if let Some(help) = self.help_with(e, wanted, source) {
            mistake = mistake.help(told(help));
        }
        if let ([Type::Declared(one)], Type::Declared(other)) = (wanted, &e.ty)
            && self.world.name_of(*one) == self.world.name_of(*other)
        {
            let place = |id: &TypeId| self.world.types[id.0 as usize].name.place;
            mistake = mistake.note(place(one), "It takes this one").note(place(other), "And here is this one");
        }
        self.fail(mistake);
    }

    fn help_with(&self, e: &Expr, wanted: &[Type], source: &str) -> Option<String> {
        let first = wanted.first()?;
        let is_short = !source.is_empty() && source.len() <= 60 && !source.contains('\n');
        let source = if is_short { source } else { "x" };
        let operand = |text: &str| {
            let is_one = text.chars().all(|c| c.is_alphanumeric() || "_.()[]\"".contains(c));
            if is_one { text.to_owned() } else { format!("({text})") }
        };
        let wants = |ty: &Type| wanted.iter().any(|wanted| wanted.unwrapped() == ty);
        Some(match &e.ty {
            Type::Optional(of) if wanted.iter().any(|wanted| of.fits(wanted) || of.widened(wanted).is_some()) => {
                let instead = instead_of_nil(of);
                format!("Write `{} ?? {instead}`, or take it with `if let`", operand(source))
            }
            Type::Nil if holds_percentage(first) => return None,
            Type::Nil => format!("Only a type with a `?` may be `nil`, such as `{}?`", self.world.written(first)),
            Type::Number | Type::PxPart
                if wants(&Type::Int)
                    || wants(&Type::Px)
                    || e.ty == Type::PxPart && (wants(&Type::Length) || wants(&Type::Extent)) =>
            {
                format!("Write `round({source})`, `floor({source})` or `ceil({source})`")
            }
            Type::Int | Type::Number if wants(&Type::String) => match &e.kind {
                ExprKind::Int(_) | ExprKind::Number(_) => format!("Write `\"{source}\"`"),
                _ if source.contains('"') => format!("Write `\"\\(x)\"`, with `let x = {source}`"),
                _ => format!("Write `\"\\({source})\"`"),
            },
            Type::String if wants(&Type::Int) => format!("`int({source})` gives one, or `nil` when the text isn't one"),
            Type::String if wants(&Type::Number) => {
                format!("`number({source})` gives one, or `nil` when the text isn't one")
            }
            Type::String if wants(&Type::Color) || wants(&Type::Paint) => {
                "A color is `#ff8800`, or a name of the app's such as `.accent`, without quotes".to_owned()
            }
            Type::String if wanted.iter().any(|ty| matches!(ty.unwrapped(), Type::BuiltIn(_) | Type::Declared(_))) => {
                let ExprKind::Text(text) = &e.kind else { return None };
                let near =
                    closest(text, self.choices(first)).or_else(|| self.choices(first).into_iter().find(|c| c == text));
                format!("Write `.{}`, without quotes", near?)
            }
            _ => return None,
        })
    }

    pub fn choices(&self, ty: &Type) -> Vec<&str> {
        let shape = |name: &str| {
            let choices = table::shape(name).map_or(&[][..], |shape| shape.choices()).iter();
            choices.map(|choice| choice.name)
        };
        let app = |kind| self.world.app_names(self.file, kind);
        match ty.unwrapped() {
            Type::Declared(id) => match &self.world.types[id.0 as usize].shape {
                TypeShape::Enum(cases) => cases.iter().map(|(name, _)| *name).collect(),
                TypeShape::Record(_) => Vec::new(),
            },
            Type::Color => app(AppName::Color).into_iter().chain(shape("color")).collect(),
            Type::Paint => {
                let made = shape("color").chain(shape("paint"));
                app(AppName::Color).into_iter().chain(made).collect()
            }
            Type::Curve => shape("curve").collect(),
            Type::BuiltIn(name) => match AppName::named(name) {
                Some(kind) => app(kind),
                None => shape(name).collect(),
            },
            _ => Vec::new(),
        }
    }

    pub fn unknown(&mut self, place: Place, part: Part, name: &str, near: Option<String>) {
        let sign = if part == Part::Modifier { "." } else { "" };
        let mut mistake = Mistake::error(place, format!("There is no `{sign}{name}`"));
        if let Some(better) = guessed(part, name).map(str::to_owned).or(near.map(|near| format!("{sign}{near}"))) {
            mistake = mistake.help(format!("Write `{better}`"));
        }
        self.stranger(&format!("{sign}{name}"), mistake);
    }

    pub fn near_value(&self, name: &str) -> Option<String> {
        let world = self.world.names_of(self.file, |meaning| {
            !matches!(meaning, Meaning::Type(_) | Meaning::Component(_) | Meaning::Refused)
        });
        let known = self.names.known().chain(world).chain(["true", "false", "nil", "env"]);
        closest(name, known).map(str::to_owned)
    }

    pub fn near_function(&self, name: &str) -> Option<String> {
        let world = self.world.names_of(self.file, |meaning| {
            matches!(meaning, Meaning::Function(_) | Meaning::Extern(_) | Meaning::Type(_))
        });
        let built_in = table::FUNCTIONS.iter().map(|entry| entry.name);
        let known = self.names.functions.keys().copied().chain(world).chain(built_in);
        closest(name, known).map(str::to_owned)
    }
}
