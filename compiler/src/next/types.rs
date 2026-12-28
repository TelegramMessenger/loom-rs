use loom_page::BinaryOp;

use super::table;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TypeId(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub enum Type {
    String,
    Bool,
    Int,
    Number,
    Px,
    Percent,
    Length,
    Extent,
    PxPart,
    Date,
    Color,
    Paint,
    Curve,
    List(Box<Type>),
    Dictionary(Box<Type>),
    Optional(Box<Type>),
    Function(Vec<Type>, Box<Type>),
    BuiltIn(&'static str),
    BuiltInOf(&'static str, Box<Type>),
    Declared(TypeId),
    Generic(String),
    Nil,
    Wrong,
}

pub const PLAIN: [(&str, Type); 10] = [
    ("string", Type::String),
    ("bool", Type::Bool),
    ("int", Type::Int),
    ("number", Type::Number),
    ("px", Type::Px),
    ("length", Type::Length),
    ("date", Type::Date),
    ("color", Type::Color),
    ("paint", Type::Paint),
    ("curve", Type::Curve),
];

const PX_PART: &str = "pxPart";
const PERCENT: &str = "percent";
const EXTENT: &str = "extent";
const NUMERIC: &str = "numeric";
const ORDERED: &str = "ordered";

impl Type {
    pub fn list(of: Type) -> Type {
        Type::List(Box::new(of))
    }

    pub fn dictionary(of: Type) -> Type {
        Type::Dictionary(Box::new(of))
    }

    pub fn optional(of: Type) -> Type {
        match of {
            Type::Optional(_) | Type::Nil | Type::Wrong => of,
            of => Type::Optional(Box::new(of)),
        }
    }

    pub fn named(name: &str) -> Option<Type> {
        PLAIN
            .into_iter()
            .find(|(plain, _)| *plain == name)
            .map(|(_, ty)| ty)
            .or_else(|| table::shape(name).filter(|shape| shape.of.is_none()).map(|shape| Type::BuiltIn(shape.name)))
    }

    pub fn field(&self, name: &str) -> Option<Type> {
        let (shape, of) = match self {
            Type::BuiltIn(shape) => (table::shape(shape)?, None),
            Type::BuiltInOf(shape, of) => (table::shape(shape)?, Some(&**of)),
            _ => return None,
        };
        let field = shape.fields().iter().find(|field| field.name == name)?;
        let [ty] = &*field.accepts() else { return None };
        let ties = shape.of.zip(of).map(|(letter, of)| (letter.to_owned(), of.clone()));
        Ties(ties.into_iter().collect()).filled(ty)
    }

    pub fn unwrapped(&self) -> &Type {
        match self {
            Type::Optional(of) => of,
            other => other,
        }
    }

    pub fn is_numeric(&self) -> bool {
        matches!(self, Type::Int | Type::Number | Type::Px | Type::PxPart)
    }

    pub fn is_ordered(&self) -> bool {
        self.is_numeric() || matches!(self, Type::String | Type::Date)
    }

    fn is_length(&self) -> bool {
        matches!(self, Type::Int | Type::Number | Type::Px | Type::Length)
    }

    fn is_extent(&self) -> bool {
        self.is_length() || matches!(self, Type::Percent | Type::Extent)
    }

    fn is_in_pixels(&self) -> bool {
        matches!(self, Type::Px | Type::PxPart)
    }

    pub fn fits(&self, wanted: &Type) -> bool {
        match (self, wanted) {
            (Type::Wrong, _) | (_, Type::Wrong) => true,
            (Type::Color, Type::Paint) | (Type::Px, Type::PxPart) | (Type::Nil, Type::Optional(_)) => true,
            (Type::Number | Type::Px, Type::Length) => true,
            (Type::Number | Type::Px | Type::Length | Type::Percent, Type::Extent) => true,
            (Type::Optional(of), Type::Optional(wanted)) => of.fits(wanted),
            (of, Type::Optional(wanted)) => of.fits(wanted),
            (Type::List(of), Type::List(wanted)) | (Type::Dictionary(of), Type::Dictionary(wanted)) => of.fits(wanted),
            (Type::Function(given, gives), Type::Function(offered, wanted)) => {
                given.len() <= offered.len()
                    && offered.iter().zip(given).all(|(offered, given)| offered.fits(given))
                    && gives.fits(wanted)
            }
            (ty, wanted) => ty == wanted,
        }
    }

    pub fn widened(&self, wanted: &Type) -> Option<Type> {
        match (self, wanted) {
            (Type::Int, Type::Number | Type::Length | Type::Extent) => Some(Type::Number),
            (Type::Optional(of), Type::Optional(wanted)) => of.widened(wanted).map(Type::optional),
            (of, Type::Optional(wanted)) => of.widened(wanted),
            (Type::List(of), Type::List(wanted)) => of.widened(wanted).map(Type::list),
            (Type::Dictionary(of), Type::Dictionary(wanted)) => of.widened(wanted).map(Type::dictionary),
            _ => None,
        }
    }

    pub fn joined(&self, other: &Type) -> Option<Type> {
        match (self, other) {
            (one, other) if one == other => Some(one.clone()),
            (Type::Wrong, ty) | (ty, Type::Wrong) => Some(ty.clone()),
            (Type::Int, Type::Number) | (Type::Number, Type::Int) => Some(Type::Number),
            (Type::Color, Type::Paint) | (Type::Paint, Type::Color) => Some(Type::Paint),
            (Type::Px, Type::PxPart) | (Type::PxPart, Type::Px) => Some(Type::PxPart),
            (Type::Nil, ty) | (ty, Type::Nil) => Some(Type::optional(ty.clone())),
            (Type::Optional(one), Type::Optional(other)) => one.joined(other).map(Type::optional),
            (Type::Optional(of), ty) | (ty, Type::Optional(of)) => of.joined(ty).map(Type::optional),
            (Type::List(one), Type::List(other)) => one.joined(other).map(Type::list),
            (Type::Dictionary(one), Type::Dictionary(other)) => one.joined(other).map(Type::dictionary),
            (one, other) if one.is_length() && other.is_length() => Some(Type::Length),
            (one, other) if one.is_extent() && other.is_extent() => Some(Type::Extent),
            _ => None,
        }
    }

    pub fn together(all: &[Type]) -> Option<Type> {
        let mut answers = all.iter().filter(|ty| **ty != Type::Nil).map(Type::unwrapped);
        let Some(first) = answers.next() else { return Some(Type::Nil) };
        let may_be_nil = all.iter().any(|ty| matches!(ty, Type::Nil | Type::Optional(_)));
        let given = if may_be_nil { Type::optional(first.clone()) } else { first.clone() };
        answers.all(|ty| ty == first).then_some(given)
    }

    pub fn of_zero(&self) -> Type {
        match self.unwrapped() {
            Type::Px | Type::PxPart => Type::Px,
            Type::Percent => Type::Percent,
            Type::Number | Type::Length | Type::Extent => Type::Number,
            _ => Type::Int,
        }
    }

    pub fn operated(op: BinaryOp, a: &Type, b: &Type) -> Option<Type> {
        use BinaryOp::*;
        if matches!(a, Type::Wrong) || matches!(b, Type::Wrong) {
            return Some(Type::Wrong);
        }
        let are_pixels = a.is_in_pixels() && b.is_in_pixels();
        match op {
            Add | Sub if are_pixels => Some(if a == b { a.clone() } else { Type::PxPart }),
            Add if a == b && matches!(a, Type::String | Type::List(_) | Type::BuiltIn("Transition")) => Some(a.clone()),
            Add | Sub | Mul | Mod if a == b && matches!(a, Type::Int | Type::Number) => Some(a.clone()),
            Mul => match (a, b) {
                (Type::Px, Type::Int) | (Type::Int, Type::Px) => Some(Type::Px),
                (Type::Px | Type::PxPart, Type::Int | Type::Number) => Some(Type::PxPart),
                (Type::Int | Type::Number, Type::Px | Type::PxPart) => Some(Type::PxPart),
                (Type::Number, Type::Percent) | (Type::Percent, Type::Number) => Some(Type::Percent),
                _ => None,
            },
            Div => match (a, b) {
                (Type::Number, Type::Number) => Some(Type::Number),
                (Type::Px | Type::PxPart, Type::Int | Type::Number) => Some(Type::PxPart),
                _ => are_pixels.then_some(Type::Number),
            },
            Eq | Ne => {
                let is_mixed = [a, b].into_iter().any(|ty| matches!(ty, Type::Length | Type::Extent));
                (!is_mixed && (are_pixels || a.fits(b) || b.fits(a))).then_some(Type::Bool)
            }
            Lt | Le | Gt | Ge => (a.is_ordered() && (are_pixels || a == b)).then_some(Type::Bool),
            And | Or => (a == b && *a == Type::Bool).then_some(Type::Bool),
            Coalesce => match a {
                Type::Optional(of) if of.fits(b) => Some(b.clone()),
                Type::Optional(of) if b.fits(of) => Some((**of).clone()),
                Type::Optional(_) if b.fits(a) => Some(a.clone()),
                Type::Optional(of) if ![&**of, b.unwrapped()].contains(&&Type::Int) => {
                    of.joined(b).filter(|ty| matches!(ty.unwrapped(), Type::Length | Type::Extent))
                }
                _ => None,
            },
            _ => None,
        }
    }

    pub fn written(&self, declared: &dyn Fn(TypeId) -> String) -> String {
        match self {
            Type::List(of) => format!("[{}]", of.written(declared)),
            Type::Dictionary(of) => format!("[string: {}]", of.written(declared)),
            Type::Optional(of) if matches!(**of, Type::Function(..)) => format!("({})?", of.written(declared)),
            Type::Optional(of) => format!("{}?", of.written(declared)),
            Type::Function(from, to) => {
                let given: Vec<String> = from.iter().map(|ty| ty.written(declared)).collect();
                let is_plain = matches!(from.as_slice(), [one] if !matches!(one, Type::Function(..)));
                let given = if is_plain { given.concat() } else { format!("({})", given.join(", ")) };
                format!("{given} => {}", to.written(declared))
            }
            Type::BuiltIn(name) => (*name).to_owned(),
            Type::BuiltInOf(name, of) => format!("{name}<{}>", of.written(declared)),
            Type::Declared(id) => declared(*id),
            Type::Generic(name) => name.clone(),
            Type::Nil => "nil".to_owned(),
            Type::Wrong => "?".to_owned(),
            Type::PxPart => PX_PART.to_owned(),
            Type::Percent => PERCENT.to_owned(),
            Type::Extent => EXTENT.to_owned(),
            plain => {
                let known = PLAIN.iter().find(|(_, ty)| ty == plain);
                known.map(|(name, _)| (*name).to_owned()).unwrap_or_default()
            }
        }
    }

    pub fn alternatives(text: &str) -> Option<Vec<Type>> {
        text.split(" | ").map(Type::read).collect()
    }

    pub fn read(text: &str) -> Option<Type> {
        let mut reader = Reader { rest: text };
        let ty = reader.ty()?;
        reader.rest.is_empty().then_some(ty)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Ties(Vec<(String, Type)>);

impl Ties {
    pub fn fits(&mut self, ty: &Type, wanted: &Type) -> bool {
        match (ty, wanted) {
            (Type::Wrong, _) | (_, Type::Wrong) | (Type::Nil, Type::Optional(_)) => true,
            (ty, Type::Generic(name)) => self.tie(name, ty),
            (Type::Optional(of), Type::Optional(wanted)) => self.fits(of, wanted),
            (of, Type::Optional(wanted)) => self.fits(of, wanted),
            (Type::List(of), Type::List(wanted)) | (Type::Dictionary(of), Type::Dictionary(wanted)) => {
                self.fits(of, wanted)
            }
            (Type::Function(given, gives), Type::Function(offered, wanted)) => {
                given.len() <= offered.len()
                    && offered.iter().zip(given).all(|(offered, given)| match self.filled(offered) {
                        Some(offered) => offered.fits(given),
                        None => self.fits(given, offered),
                    })
                    && self.fits(gives, wanted)
            }
            (ty, wanted) => ty.fits(wanted) || ty.widened(wanted).is_some(),
        }
    }

    fn tie(&mut self, name: &str, ty: &Type) -> bool {
        let is_allowed = |ty: &Type| match name {
            NUMERIC => ty.is_numeric(),
            ORDERED => ty.is_ordered(),
            _ => true,
        };
        let Some((_, known)) = self.0.iter_mut().find(|(known, _)| known == name) else {
            self.0.push((name.to_owned(), ty.clone()));
            return is_allowed(ty);
        };
        let joined = known.joined(ty).filter(is_allowed);
        joined.is_some_and(|joined| {
            *known = joined;
            true
        })
    }

    pub fn filled(&self, ty: &Type) -> Option<Type> {
        Some(match ty {
            Type::Generic(name) => self.0.iter().find(|(known, _)| known == name)?.1.clone(),
            Type::List(of) => Type::list(self.filled(of)?),
            Type::Dictionary(of) => Type::dictionary(self.filled(of)?),
            Type::Optional(of) => Type::optional(self.filled(of)?),
            Type::BuiltInOf(name, of) => Type::BuiltInOf(name, Box::new(self.filled(of)?)),
            Type::Function(from, to) => {
                let from = from.iter().map(|ty| self.filled(ty)).collect::<Option<_>>()?;
                Type::Function(from, Box::new(self.filled(to)?))
            }
            plain => plain.clone(),
        })
    }
}

struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    fn eat(&mut self, text: &str) -> bool {
        let Some(rest) = self.rest.strip_prefix(text) else { return false };
        self.rest = rest;
        true
    }

    fn ty(&mut self) -> Option<Type> {
        let first = self.simple()?;
        if self.eat(" => ") {
            return Some(Type::Function(first, Box::new(self.ty()?)));
        }
        let [one] = <[Type; 1]>::try_from(first).ok()?;
        Some(one)
    }

    fn simple(&mut self) -> Option<Vec<Type>> {
        if self.eat("(") {
            let mut given = vec![self.ty()?];
            while self.eat(", ") {
                given.push(self.ty()?);
            }
            if !self.eat(")") {
                return None;
            }
            if given.len() == 1 && self.eat("?") {
                return given.pop().map(|ty| vec![Type::optional(ty)]);
            }
            return Some(given);
        }
        let mut ty = if self.eat("[") {
            let dictionary = self.eat("string: ");
            let of = Box::new(self.ty()?);
            if !self.eat("]") {
                return None;
            }
            if dictionary { Type::Dictionary(of) } else { Type::List(of) }
        } else {
            let end = self.rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(self.rest.len());
            let (name, rest) = self.rest.split_at(end);
            self.rest = rest;
            match name {
                "T" | "R" | NUMERIC | ORDERED => Type::Generic(name.to_owned()),
                PX_PART => Type::PxPart,
                PERCENT => Type::Percent,
                EXTENT => Type::Extent,
                name => match table::shape(name).filter(|shape| shape.of.is_some()) {
                    Some(shape) => {
                        let of = self.eat("<").then(|| self.ty()).flatten()?;
                        self.eat(">").then(|| Type::BuiltInOf(shape.name, Box::new(of)))?
                    }
                    None => Type::named(name)?,
                },
            }
        };
        if self.eat("?") {
            ty = Type::optional(ty);
        }
        Some(vec![ty])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_is_written_as_it_is_read() {
        for text in [
            "int",
            "[string]?",
            "[string: [Point]]",
            "T => R",
            "(T, int) => bool",
            "T => [R]?",
            "Drag",
            "(T => R)?",
            "T => R?",
            "(T => R) => R",
            "Move<T>",
            "[Move<int>?]",
        ] {
            assert_eq!(Type::read(text).unwrap().written(&|_| String::new()), text);
        }
        assert_ne!(ty("(T => R)?"), ty("T => R?"));
        for text in ["", "[int", "nothing", "(T, int)", "int int", "Move", "Move<", "Move<int", "Drag<int>"] {
            assert_eq!(Type::read(text), None, "{text}");
        }
    }

    fn ty(text: &str) -> Type {
        Type::read(text).unwrap()
    }

    #[test]
    fn a_field_of_what_was_dragged_has_the_type_of_its_key() {
        let moved = ty("Move<string>");
        assert_eq!(moved.field("key"), Some(Type::String));
        assert_eq!(moved.field("before"), Some(ty("string?")));
        assert_eq!((moved.field("to"), ty("Drag").field("dx")), (None, Some(Type::Number)));
        assert_eq!(ty("Drag").field("speed"), None);
        assert_eq!(Type::named("Move"), None);
    }

    #[test]
    fn an_empty_list_takes_the_type_of_the_others() {
        let tied = |empty: Type| {
            let mut ties = Ties::default();
            assert!(ties.fits(&Type::list(empty), &ty("[T]")) && ties.fits(&Type::Int, &ty("T")));
            ties.filled(&ty("[T]")).unwrap()
        };
        assert_eq!(tied(Type::Wrong), ty("[int]"));
        assert_eq!(tied(Type::Nil), ty("[int?]"));
    }

    #[test]
    fn a_written_zero_goes_after_the_others() {
        let larger = |others: &[&str]| {
            let (mut ties, wanted) = (Ties::default(), ty("numeric"));
            assert!(others.iter().all(|other| ties.fits(&ty(other), &wanted)));
            let zero = ties.filled(&wanted).unwrap().of_zero();
            assert!(ties.fits(&zero, &wanted));
            ties.filled(&wanted).unwrap()
        };
        assert_eq!(larger(&["px"]), Type::Px);
        assert_eq!(larger(&["pxPart"]), Type::PxPart);
        assert_eq!(larger(&["int", "number"]), Type::Number);
        let mut in_turn = Ties::default();
        assert!(in_turn.fits(&Type::Int, &ty("numeric")) && !in_turn.fits(&Type::Px, &ty("numeric")));
    }

    #[test]
    fn a_value_goes_where_its_type_fits() {
        let fits = |from: &str, wanted: &str| ty(from).fits(&ty(wanted));
        assert!(fits("color", "paint") && !fits("paint", "color"));
        assert!(fits("px", "pxPart") && !fits("pxPart", "px"));
        assert!(fits("int", "int?") && !fits("int?", "int") && !fits("int", "number"));
        assert!(fits("[color]", "[paint?]") && !fits("[int]", "[T]") && fits("[T]", "[T]"));
        assert!(fits("int => bool", "(int, int) => bool") && !fits("(int, int) => bool", "int => bool"));
    }

    #[test]
    fn a_length_is_points_or_pixels_and_an_extent_may_be_a_percentage() {
        for text in ["number", "px", "length"] {
            assert!(ty(text).fits(&Type::Length) && ty(text).fits(&Type::Extent), "{text}");
        }
        assert!(Type::Percent.fits(&Type::Extent) && !Type::Extent.fits(&Type::Length));
        assert!(!Type::Percent.fits(&Type::Length) && !Type::Length.fits(&Type::Percent));
        assert!(!Type::PxPart.fits(&Type::Length) && !Type::Length.fits(&Type::Number));
        assert_eq!(Type::alternatives("length | Edge").unwrap(), [Type::Length, ty("Edge")]);
        assert_eq!(Type::named("length"), Some(Type::Length));
        assert_eq!(["percent", "extent", "pxPart"].map(Type::named), [None, None, None]);
    }

    #[test]
    fn a_written_zero_is_any_length() {
        for (beside, zero) in [
            ("px", "px"),
            ("pxPart", "px"),
            ("px?", "px"),
            ("percent", "percent"),
            ("number", "number"),
            ("length", "number"),
            ("extent", "number"),
            ("int", "int"),
            ("string", "int"),
        ] {
            assert_eq!(ty(beside).of_zero(), ty(zero), "0 beside {beside}");
        }
    }

    #[test]
    fn whole_numbers_widen_where_they_stand() {
        let widened = |from: &str, wanted: &str| ty(from).widened(&ty(wanted)).map(|ty| ty.written(&|_| String::new()));
        for (from, wanted, to) in [
            ("int", "number", "number"),
            ("int", "length?", "number"),
            ("int", "extent", "number"),
            ("int?", "number?", "number?"),
            ("[int]", "[number]", "[number]"),
            ("[string: [int]]", "[string: [number]]", "[string: [number]]"),
        ] {
            assert_eq!(widened(from, wanted).as_deref(), Some(to), "{from} to {wanted}");
        }
        for (from, wanted) in [("int", "int"), ("int?", "number"), ("string", "number"), ("number", "int")] {
            assert_eq!(widened(from, wanted), None, "{from} to {wanted}");
        }
    }

    #[test]
    fn two_branches_have_one_type() {
        let joined = |a: &str, b: &str| {
            let (one, other) = (ty(a).joined(&ty(b)), ty(b).joined(&ty(a)));
            assert_eq!(one, other, "{a} and {b}");
            one.map(|ty| ty.written(&|_| String::new()))
        };
        for (a, b, both) in [
            ("px", "pxPart", "pxPart"),
            ("px", "int", "length"),
            ("percent", "number", "extent"),
            ("percent", "int", "extent"),
            ("px", "percent", "extent"),
            ("length", "extent", "extent"),
            ("int", "number", "number"),
            ("[px]", "[int]", "[length]"),
            ("color", "paint?", "paint?"),
            ("int?", "number?", "number?"),
        ] {
            assert_eq!(joined(a, b).as_deref(), Some(both), "{a} and {b}");
        }
        assert_eq!(Type::Nil.joined(&Type::Int), Some(ty("int?")));
        for (a, b) in [("string", "int"), ("pxPart", "number"), ("[int]", "int"), ("Edge", "Axis")] {
            assert_eq!(joined(a, b), None, "{a} and {b}");
        }
    }

    #[test]
    fn what_is_waited_for_together_has_one_type() {
        let together = |all: &[&str]| {
            let all: Vec<Type> = all.iter().map(|one| if *one == "nil" { Type::Nil } else { ty(one) }).collect();
            Type::together(&all).map(|ty| ty.written(&|_| String::new()))
        };
        for (all, one) in [
            (vec!["int", "int"], "int"),
            (vec!["int", "nil"], "int?"),
            (vec!["nil", "int", "int?"], "int?"),
            (vec!["nil", "nil"], "nil"),
        ] {
            assert_eq!(together(&all).as_deref(), Some(one), "{all:?}");
        }
        assert_eq!(together(&["int", "number"]), None);
        assert_eq!(together(&["nil", "int", "string"]), None);
    }

    #[test]
    fn an_operator_says_what_it_gives() {
        use BinaryOp::*;
        let gives = |op, a: &str, b: &str| {
            Type::operated(op, &ty(a), &ty(b)).map_or("-".to_owned(), |ty| ty.written(&|_| String::new()))
        };
        for (op, a, b, result) in [
            (Add, "int", "int", "int"),
            (Add, "int", "number", "-"),
            (Add, "[int]", "[int]", "[int]"),
            (Add, "Transition", "Transition", "Transition"),
            (Sub, "Transition", "Transition", "-"),
            (Add, "Edge", "Edge", "-"),
            (Sub, "string", "string", "-"),
            (Div, "int", "int", "-"),
            (Div, "number", "number", "number"),
            (Add, "px", "px", "px"),
            (Add, "px", "number", "-"),
            (Mul, "px", "int", "px"),
            (Mul, "number", "px", "pxPart"),
            (Div, "px", "int", "pxPart"),
            (Div, "px", "px", "number"),
            (Mul, "number", "percent", "percent"),
            (Lt, "px", "pxPart", "bool"),
            (Lt, "px", "number", "-"),
            (Lt, "date", "date", "bool"),
            (Lt, "bool", "bool", "-"),
            (Eq, "int?", "int", "bool"),
            (Eq, "int", "string", "-"),
            (Eq, "px", "length", "-"),
            (Eq, "percent", "extent", "-"),
            (And, "bool", "string", "-"),
            (Coalesce, "string?", "string", "string"),
            (Coalesce, "string?", "string?", "string?"),
            (Coalesce, "string", "string", "-"),
            (Coalesce, "length?", "percent", "extent"),
            (Coalesce, "length?", "percent?", "extent?"),
            (Coalesce, "percent?", "length", "extent"),
            (Coalesce, "extent?", "percent", "extent"),
            (Coalesce, "length?", "int", "-"),
            (Coalesce, "px?", "percent", "extent"),
            (Coalesce, "px?", "number", "length"),
            (Coalesce, "number?", "px?", "length?"),
            (Coalesce, "percent?", "number", "extent"),
            (Coalesce, "percent?", "int", "-"),
            (Coalesce, "int?", "px", "-"),
            (Coalesce, "pxPart?", "number", "-"),
            (Coalesce, "px?", "string", "-"),
        ] {
            assert_eq!(gives(op, a, b), result, "{a} {op:?} {b}");
        }
    }

    #[test]
    fn one_letter_stands_for_one_type() {
        let call = |given: &[&str], wanted: &[&str], result: &str| {
            let mut ties = Ties::default();
            let fits = given.iter().zip(wanted).all(|(given, wanted)| ties.fits(&ty(given), &ty(wanted)));
            fits.then(|| ties.filled(&ty(result)).unwrap().written(&|_| String::new()))
        };
        let map = ["[T]", "(T, int) => R"];
        assert_eq!(call(&["[int]", "int => string"], &map, "[R]").as_deref(), Some("[string]"));
        assert_eq!(call(&["[int]", "string => string"], &map, "[R]"), None);
        assert_eq!(call(&["[int]", "[number]"], &["[T]", "[T]"], "[[T]]").as_deref(), Some("[[number]]"));
        assert_eq!(call(&["[int]", "[string]"], &["[T]", "[T]"], "[[T]]"), None);
        assert_eq!(call(&["px", "px"], &["numeric", "numeric"], "numeric").as_deref(), Some("px"));
        assert_eq!(call(&["px", "number"], &["numeric", "numeric"], "numeric"), None);
        assert_eq!(call(&["string"], &["numeric"], "numeric"), None);
        assert_eq!(call(&["[bool]"], &["[ordered]"], "[ordered]"), None);
        assert_eq!(Ties::default().filled(&ty("[T]")), None);
    }
}
