#[derive(Clone, Debug, Default, PartialEq)]
pub enum Ty {
    #[default]
    Unknown,
    Nil,
    Bool,
    Int,
    Number,
    Px,
    Percent,
    Numeric,
    Date,
    Written,
    Text,
    Color,
    Image,
    Font,
    Timer,
    List(Box<Ty>),
    Map(Box<Ty>),
    Optional(Box<Ty>),
    Shape(Vec<Field>),
    Declared(usize),
    BuiltIn(&'static str),
    Generic(String),
    Function,
    Mixed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: Ty,
    pub is_always: bool,
}

const DEPTH: usize = 12;

impl Ty {
    pub fn list(of: Ty) -> Ty {
        Ty::List(Box::new(of))
    }

    pub fn map(of: Ty) -> Ty {
        Ty::Map(Box::new(of))
    }

    pub fn optional(of: Ty) -> Ty {
        match of {
            Ty::Optional(_) | Ty::Nil => of,
            of => Ty::Optional(Box::new(of)),
        }
    }

    pub fn shape(name: &str, ty: Ty) -> Ty {
        Ty::Shape(vec![Field { name: name.into(), ty, is_always: false }])
    }

    pub fn plain(&self) -> &Ty {
        match self {
            Ty::Optional(of) => of,
            other => other,
        }
    }

    pub fn is_optional(&self) -> bool {
        matches!(self, Ty::Optional(_) | Ty::Nil)
    }

    pub fn is_numeric(&self) -> bool {
        matches!(self, Ty::Int | Ty::Number | Ty::Numeric | Ty::Px | Ty::Percent)
    }

    pub fn may_be_nil(&self) -> bool {
        self.is_optional() || *self == Ty::Nil
    }

    pub fn is_unlike_nil(&self) -> bool {
        self.is_numeric() || *self == Ty::Color
    }

    pub fn is_named_by_app(&self) -> bool {
        matches!(self, Ty::Color | Ty::Image | Ty::Font)
    }

    pub fn is_word(&self) -> bool {
        self.is_named_by_app() || matches!(self, Ty::BuiltIn(_) | Ty::Declared(_))
    }

    pub fn is_known(&self) -> bool {
        match self {
            Ty::Unknown | Ty::Mixed | Ty::Nil | Ty::Written => false,
            Ty::List(of) | Ty::Map(of) | Ty::Optional(of) => of.is_known(),
            _ => true,
        }
    }

    pub fn element(&self) -> Ty {
        match self.plain() {
            Ty::List(of) | Ty::Map(of) => (**of).clone(),
            Ty::Text | Ty::Written => Ty::Text,
            Ty::Shape(fields) => fields.iter().fold(Ty::Unknown, |all, field| all.joined(&field.ty)),
            _ => Ty::Unknown,
        }
    }

    pub fn joined(&self, other: &Ty) -> Ty {
        self.join(other, 0)
    }

    fn join(&self, other: &Ty, depth: usize) -> Ty {
        use Ty::*;
        if depth > DEPTH {
            return Unknown;
        }
        let deeper = |a: &Ty, b: &Ty| a.join(b, depth + 1);
        match (self, other) {
            (a, b) if a == b => a.clone(),
            (Unknown, ty) | (ty, Unknown) => ty.clone(),
            (Nil, ty) | (ty, Nil) => Ty::optional(ty.clone()),
            (Optional(a), Optional(b)) => Ty::optional(deeper(a, b)),
            (Optional(a), b) | (b, Optional(a)) => Ty::optional(deeper(a, b)),
            (Int, Number) | (Number, Int) => Number,
            (Numeric, ty @ (Int | Number | Px | Percent)) | (ty @ (Int | Number | Px | Percent), Numeric) => ty.clone(),
            (Px, Int | Number) | (Int | Number, Px) => Px,
            (Written, Text) | (Text, Written) => Text,
            (Written, ty @ (Color | Image | Font)) | (ty @ (Color | Image | Font), Written) => ty.clone(),
            (Text, Color | Image | Font) | (Color | Image | Font, Text) => Text,
            (Written, ty @ (Declared(_) | BuiltIn(_))) | (ty @ (Declared(_) | BuiltIn(_)), Written) => ty.clone(),
            (List(a), List(b)) => Ty::list(deeper(a, b)),
            (Map(a), Map(b)) => Ty::map(deeper(a, b)),
            (Map(a), Shape(_)) => Ty::map(deeper(a, &other.element())),
            (Shape(_), Map(b)) => Ty::map(deeper(&self.element(), b)),
            (Shape(a), Shape(b)) => Shape(both(a, b, depth)),
            (Shape(_), ty @ (Declared(_) | BuiltIn(_))) | (ty @ (Declared(_) | BuiltIn(_)), Shape(_)) => ty.clone(),
            _ => Mixed,
        }
    }

    pub fn refined(&self, by: &Ty) -> Ty {
        self.refine(by, 0)
    }

    fn refine(&self, by: &Ty, depth: usize) -> Ty {
        use Ty::*;
        if depth > DEPTH {
            return self.clone();
        }
        match (self, by) {
            (Unknown, by) => by.clone(),
            (ty, Unknown | Mixed) => ty.clone(),
            (Written, Color | Image | Font | Text | Declared(_) | BuiltIn(_)) => by.clone(),
            (Numeric, Int | Number | Px) => by.clone(),
            (Nil, by) => Ty::optional(by.clone()),
            (Text | Shape(_) | List(_), BuiltIn("curve" | "Timing")) => by.clone(),
            (Shape(_) | Declared(_) | Mixed, BuiltIn("Span")) => by.clone(),
            (Optional(a), by) => Ty::optional(a.refine(by.plain(), depth + 1)),
            (a, Optional(by)) => Ty::optional(a.refine(by, depth + 1)),
            (List(a), List(b)) => Ty::list(a.refine(b, depth + 1)),
            (Map(a), Map(b)) => Ty::map(a.refine(b, depth + 1)),
            (Shape(_), Map(b)) => Ty::map(self.element().refine(b, depth + 1)),
            (Shape(a), Shape(b)) => {
                let mut all = a.clone();
                for field in b {
                    match all.iter_mut().find(|known| known.name == field.name) {
                        Some(known) => known.ty = known.ty.refine(&field.ty, depth + 1),
                        None => all.push(field.clone()),
                    }
                }
                Shape(all)
            }
            (Shape(_), Declared(_) | BuiltIn(_)) => by.clone(),
            (ty, _) => ty.clone(),
        }
    }

    pub fn wanted_too(&self, other: &Ty) -> Ty {
        use Ty::*;
        match (self, other) {
            (Unknown | Numeric, ty) | (ty, Unknown | Numeric) => ty.clone(),
            (Bool, ty) | (ty, Bool) => ty.clone(),
            (Shape(a), Shape(b)) => {
                let mut all = a.clone();
                for field in b {
                    match all.iter_mut().find(|known| known.name == field.name) {
                        Some(known) => known.ty = known.ty.wanted_too(&field.ty),
                        None => all.push(field.clone()),
                    }
                }
                Shape(all)
            }
            (List(a), List(b)) => Ty::list(a.wanted_too(b)),
            (Map(a), Map(b)) => Ty::map(a.wanted_too(b)),
            (Optional(a), Optional(b)) => Ty::optional(a.wanted_too(b)),
            (Optional(a), b) | (b, Optional(a)) => Ty::optional(a.wanted_too(b)),
            (Map(_), Shape(_)) => self.clone(),
            (Shape(_), Map(_)) => other.clone(),
            (Declared(_) | BuiltIn(_), _) => self.clone(),
            (_, Declared(_) | BuiltIn(_)) => other.clone(),
            (Color | Image | Font, _) => self.clone(),
            (_, Color | Image | Font) => other.clone(),
            (Number, Int) | (Int, Number) => Int,
            (a, _) => a.clone(),
        }
    }
}

fn both(a: &[Field], b: &[Field], depth: usize) -> Vec<Field> {
    let find = |all: &[Field], name: &str| all.iter().find(|field| field.name == name).cloned();
    let mut all: Vec<Field> = a
        .iter()
        .map(|field| match find(b, &field.name) {
            Some(other) => Field {
                name: field.name.clone(),
                ty: field.ty.join(&other.ty, depth + 1),
                is_always: field.is_always && other.is_always,
            },
            None => Field { is_always: false, ..field.clone() },
        })
        .collect();
    let new = b.iter().filter(|field| find(a, &field.name).is_none());
    all.extend(new.map(|field| Field { is_always: false, ..field.clone() }));
    all
}
