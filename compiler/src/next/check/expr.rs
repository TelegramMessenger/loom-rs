use super::super::checked::*;
use super::super::mistake::Mistake;
use super::super::place::Place;
use super::super::show::sign;
use super::super::syntax::{self as tree, Name, Piece};
use super::super::table::{self, Form, Part};
use super::ask::{Role, Spot};
use super::call::{Arg, Stands};
use super::close::closest;
use super::convert::{branches, fitted, is_blank, is_settled, is_zero, join, joined};
use super::modifier::is_side;
use super::tell::{ONLY_THE_LANGUAGE, has_or, listed};
use super::world::{Meaning, NAMESPACES, TypeShape, quoted};
use super::{Acts, Checker, Item};

pub fn wrong(place: Place) -> Expr {
    Expr { kind: ExprKind::Nil, ty: Type::Wrong, place }
}

fn made(kind: ExprKind, ty: Type, place: Place) -> Expr {
    Expr { kind, ty, place }
}

pub fn is_open(e: &tree::Expr) -> bool {
    match &e.kind {
        tree::ExprKind::Dot(_) | tree::ExprKind::Lambda { .. } | tree::ExprKind::Nil => true,
        tree::ExprKind::Call { of, .. } => matches!(of.kind, tree::ExprKind::Dot(_)),
        tree::ExprKind::List(all) => all.is_empty() || all.iter().any(is_open),
        tree::ExprKind::Dictionary(all) => all.is_empty() || all.iter().any(|(_, value)| is_open(value)),
        tree::ExprKind::Choose { then, otherwise, .. } => is_open(then) || is_open(otherwise),
        tree::ExprKind::Switch(switch) => bodies(switch).any(is_open),
        tree::ExprKind::Binary(BinaryOp::Coalesce | BinaryOp::Add, a, b) => is_open(a) && is_open(b),
        _ => false,
    }
}

fn gives_type(beside: &Type) -> bool {
    *beside == Type::Wrong || !is_blank(beside)
}

pub fn needs_type(e: &tree::Expr) -> bool {
    match &e.kind {
        tree::ExprKind::List(all) => all.iter().all(needs_type),
        tree::ExprKind::Dictionary(all) => all.iter().all(|(_, value)| needs_type(value)),
        tree::ExprKind::Choose { then, otherwise, .. } => needs_type(then) && needs_type(otherwise),
        tree::ExprKind::Switch(switch) => bodies(switch).all(needs_type),
        _ => is_open(e),
    }
}

fn plain_first<T>(all: &[T], is_late: impl Fn(&T) -> bool) -> Vec<usize> {
    let (late, first): (Vec<usize>, Vec<usize>) = (0..all.len()).partition(|i| is_late(&all[*i]));
    first.into_iter().chain(late).collect()
}

pub fn bodies(switch: &tree::Switch<tree::Expr>) -> impl Iterator<Item = &tree::Expr> {
    switch.cases.iter().map(|case| &case.body).chain(switch.otherwise.iter().map(|otherwise| &otherwise.body))
}

impl<'a> Checker<'a> {
    pub fn goes(&mut self, e: &'a tree::Expr, wanted: &Type, takes: &str) -> Expr {
        let value = self.expr(e, Some(wanted));
        self.takes(value, wanted, takes)
    }

    pub fn takes(&mut self, mut value: Expr, wanted: &Type, takes: &str) -> Expr {
        if !fitted(&mut value, wanted) {
            self.mismatch(takes, &value, std::slice::from_ref(wanted));
            value.ty = Type::Wrong;
        }
        value
    }

    pub fn expr(&mut self, e: &'a tree::Expr, wanted: Option<&Type>) -> Expr {
        let place = e.place;
        if self.ask.is_some() {
            self.asked_value(e, wanted);
        }
        match &e.kind {
            tree::ExprKind::Text(pieces) => self.text(pieces, place),
            tree::ExprKind::List(all) => self.list(all, wanted, place),
            tree::ExprKind::Dictionary(all) => self.dictionary(all, wanted, place),
            tree::ExprKind::Copy { of, changes } => self.copy(of, changes, place),
            tree::ExprKind::Name(name) => self.name(name, wanted, place),
            tree::ExprKind::Dot(name) => self.dot(name, None, wanted, place),
            tree::ExprKind::Member { of, name, optional } => self.member(of, name, *optional, place),
            tree::ExprKind::Index { of, at } => self.index(of, at, place),
            tree::ExprKind::Call { of, arguments } => self.call(of, arguments, wanted, Stands::InAnExpression, place),
            tree::ExprKind::Unary(op, of) => self.unary(*op, of, wanted, place),
            tree::ExprKind::Binary(op, a, b) => self.binary(*op, a, b, wanted, place),
            tree::ExprKind::Choose { condition, then, otherwise } => {
                self.choose(condition, then, otherwise, wanted, place)
            }
            tree::ExprKind::Switch(switch) => self.switch_value(switch, wanted, place),
            tree::ExprKind::Lambda { names, body } => self.lambda(names, body, wanted, place),
            _ => self.plain(e, place),
        }
    }

    fn plain(&mut self, e: &tree::Expr, place: Place) -> Expr {
        let (kind, ty) = match &e.kind {
            tree::ExprKind::Nil => (ExprKind::Nil, Type::Nil),
            tree::ExprKind::Bool(on) => (ExprKind::Bool(*on), Type::Bool),
            tree::ExprKind::Int(n) => (ExprKind::Int(*n), Type::Int),
            tree::ExprKind::Number(n) => (ExprKind::Number(*n), Type::Number),
            tree::ExprKind::Percent(n) => (ExprKind::Percent(*n), Type::Percent),
            tree::ExprKind::Pixels(n) => (ExprKind::Pixels(*n), Type::Px),
            tree::ExprKind::Color(color) => (ExprKind::Color(*color), Type::Color),
            tree::ExprKind::Raw(text) => (ExprKind::Text(text.clone()), Type::String),
            tree::ExprKind::Await { call, .. } if self.acts == Acts::No => {
                let help = format!(
                    "Set a `state` in an action, such as `.onTap {{ answer = await {} }}`",
                    self.written(call.place)
                );
                self.error(place, "Only an action can wait", help);
                return wrong(place);
            }
            tree::ExprKind::Await { call, .. } => {
                let help = format!("Write `let answer = await {}` first, and use `answer`", self.written(call.place));
                self.error(place, "An `await` stands alone, or right after `=`", help);
                return wrong(place);
            }
            _ => {
                self.error(place, "A timer stands alone, or right after `=`", "Write it in a block after `.on…`");
                return wrong(place);
            }
        };
        made(kind, ty, place)
    }

    fn text(&mut self, pieces: &'a [Piece], place: Place) -> Expr {
        if let [] | [Piece::Text(_)] = pieces {
            let text = if let [Piece::Text(text)] = pieces { text.clone() } else { String::new() };
            return made(ExprKind::Text(text), Type::String, place);
        }
        let mut all = Vec::with_capacity(pieces.len());
        for piece in pieces {
            all.push(match piece {
                Piece::Text(text) => made(ExprKind::Text(text.clone()), Type::String, place),
                Piece::Value(value) => self.piece(value),
            });
        }
        made(ExprKind::Join(all), Type::String, place)
    }

    fn piece(&mut self, e: &'a tree::Expr) -> Expr {
        let value = self.expr(e, Some(&Type::String));
        let is_told = matches!(value.ty, Type::String | Type::Int | Type::Number | Type::Bool | Type::Wrong);
        if !is_told {
            let help = match &value.ty {
                Type::Optional(of) if **of == Type::String => {
                    format!("Write `\\({} ?? \"\")`, or take it with `if let`", self.written(e.place))
                }
                Type::Optional(_) => "Take it with `if let` first".to_owned(),
                Type::Date => format!("Write `\\(format.date({}))`", self.written(e.place)),
                _ => "Put a text, a number or a bool into it".to_owned(),
            };
            let message = format!("A text can't hold {}", self.told_type(&value.ty));
            self.error(value.place, message, help);
        }
        value
    }

    fn list(&mut self, items: &'a [tree::Expr], wanted: Option<&Type>, place: Place) -> Expr {
        let of = match wanted.map(Type::unwrapped) {
            Some(Type::List(of)) => Some(&**of),
            _ => None,
        };
        let mut beside = None;
        let mut all: Vec<Expr> = items.iter().map(|item| wrong(item.place)).collect();
        for i in plain_first(items, needs_type) {
            all[i] = self.expr(&items[i], of.or(beside.as_ref()));
            beside = beside.or_else(|| Some(all[i].ty.clone()).filter(gives_type));
        }
        let ty = self.one_type(all.iter_mut().collect(), of, "The list");
        made(ExprKind::List(all), Type::list(ty), place)
    }

    fn one_type(&mut self, mut all: Vec<&mut Expr>, of: Option<&Type>, what: &str) -> Type {
        if let Some(of) = of.filter(|of| is_settled(of)) {
            let is_right = all.iter().all(|one| one.ty.fits(of) || one.ty.widened(of).is_some());
            if !is_right && all.iter_mut().all(|one| fitted(one, of)) {
                return of.clone();
            }
        }
        match joined(&mut all) {
            Ok(ty) => ty,
            Err(i) => {
                let before = all[..i].iter().find(|one| !is_zero(one)).map_or(Type::Wrong, |one| one.ty.clone());
                let message = format!("{what} holds {} before this, and here is {}", self.told_type(&before), {
                    self.told_type(&all[i].ty)
                });
                self.error(all[i].place, message, "All of them have one type");
                Type::Wrong
            }
        }
    }

    fn dictionary(&mut self, items: &'a [(tree::Expr, tree::Expr)], wanted: Option<&Type>, place: Place) -> Expr {
        let of = match wanted.map(Type::unwrapped) {
            Some(Type::Dictionary(of)) => Some(&**of),
            _ => None,
        };
        let mut beside = None;
        let mut all: Vec<(Expr, Expr)> =
            items.iter().map(|(key, value)| (wrong(key.place), wrong(value.place))).collect();
        for i in plain_first(items, |(_, value)| needs_type(value)) {
            let (key, value) = &items[i];
            let key = self.goes(key, &Type::String, "A key of a dictionary is");
            all[i] = (key, self.expr(value, of.or(beside.as_ref())));
            beside = beside.or_else(|| Some(all[i].1.ty.clone()).filter(gives_type));
        }
        let ty = self.one_type(all.iter_mut().map(|(_, value)| value).collect(), of, "The dictionary");
        made(ExprKind::Dictionary(all), Type::dictionary(ty), place)
    }

    fn copy(&mut self, of: &'a tree::Expr, changes: &'a [(Name, tree::Expr)], place: Place) -> Expr {
        let of = self.expr(of, None);
        let ty = of.ty.clone();
        if !self.has_fields(&ty) {
            let help = "Only a value of a type with fields can be copied like this";
            self.error(of.place, format!("`{{ ...x }}` copies fields, and this is {}", self.told_type(&ty)), help);
            return wrong(place);
        }
        let mut all: Vec<(String, Expr)> = Vec::with_capacity(changes.len());
        for (i, (name, value)) in changes.iter().enumerate() {
            if self.is_asked(name.place) {
                self.spot(Spot::Fields(ty.clone()));
            }
            if let Some((first, _)) = changes[..i].iter().find(|(first, _)| first.text == name.text) {
                let twice = Mistake::error(name.place, format!("{} is set twice", quoted(&name.text)));
                self.fail(twice.help("Leave one out").note(first.place, "It is set here first"));
            }
            let field = self.field_of(&ty, name, place).unwrap_or(Type::Wrong);
            let takes = format!("{} takes", quoted(&name.text));
            all.push((name.text.clone(), self.goes(value, &field, &takes)));
        }
        made(ExprKind::Copy { of: Box::new(of), changes: all }, ty, place)
    }

    fn has_fields(&self, ty: &Type) -> bool {
        match ty {
            Type::Wrong => true,
            Type::Declared(id) => !self.is_enum(*id),
            Type::BuiltIn(name) => table::shape(name).is_some_and(|shape| !shape.fields().is_empty()),
            _ => false,
        }
    }

    pub fn read(&mut self, id: LocalId, place: Place) -> Expr {
        if let Some(item) = self.pending.get(&id).copied() {
            self.need(item);
            return wrong(place);
        }
        made(ExprKind::Local(id), self.of_local(id).ty.clone(), place)
    }

    fn name(&mut self, name: &'a str, wanted: Option<&Type>, place: Place) -> Expr {
        let count = match (self.names.functions.get(name), self.world.meaning(self.file, name)) {
            (Some(id), _) => Some(self.world.functions[*id].parameters.len()),
            (None, Some(Meaning::Function(id))) => Some(self.world.functions[id].parameters.len()),
            (None, Some(Meaning::Extern(id))) => Some(self.world.externs[id].parameters.len()),
            _ => None,
        };
        if let (Some(Type::Function(from, _)), Some(count), None) = (wanted, count, self.names.get(name)) {
            let names = ["x", "y", "z"][..count.min(from.len()).clamp(1, 3)].join(", ");
            let taken = if names.len() == 1 { names.clone() } else { format!("({names})") };
            let help = format!("Write `{taken} => {name}({names})`");
            self.error(place, format!("{} is a function with a name", quoted(name)), help);
            return wrong(place);
        }
        if let Some(id) = self.names.get(name) {
            return self.read(id, place);
        }
        if self.names.functions.contains_key(name) {
            return self.is_a_function(name, name, place);
        }
        if self.names.behind.contains(name) {
            return wrong(place);
        }
        match self.world.meaning(self.file, name) {
            Some(meaning) => self.meant(meaning, name, place),
            None => {
                if NAMESPACES.contains(&name) {
                    self.error(place, format!("{} is no value", quoted(name)), format!("Write `{name}.…`"));
                } else if table::function(name).is_some() {
                    return self.is_a_function(name, name, place);
                } else {
                    let near = self.near_value(name);
                    self.unknown(place, Part::Name, name, near);
                }
                wrong(place)
            }
        }
    }

    fn is_a_function(&mut self, name: &str, written: &str, place: Place) -> Expr {
        self.error(place, format!("{} is a function", quoted(name)), format!("Write `{written}()`"));
        wrong(place)
    }

    pub fn meant(&mut self, meaning: Meaning, name: &str, place: Place) -> Expr {
        let what = match meaning {
            Meaning::Constant(id) => {
                return match &self.constants[id] {
                    Some(value) => made(ExprKind::Constant(ConstantId(id as u32)), value.ty.clone(), place),
                    None => {
                        self.need(Item::Constant(id));
                        wrong(place)
                    }
                };
            }
            Meaning::Function(_) | Meaning::Extern(_) => {
                return self.is_a_function(name, self.written(place), place);
            }
            Meaning::Refused => return wrong(place),
            Meaning::Type(id) if self.world.types[id].is_refused => return wrong(place),
            Meaning::Type(_) => "a type",
            Meaning::Component(_) => "a component",
            Meaning::Library(_) => "a library of the app's",
            Meaning::File(_) => "a file",
        };
        let help = match meaning {
            Meaning::Type(id) => match &self.world.types[id].shape {
                TypeShape::Record(_) => format!("Write `{name}(…)`"),
                TypeShape::Enum(_) => format!("Write one of its cases, or `{name}.allCases`"),
            },
            Meaning::Component(_) => "It stands where views stand".to_owned(),
            _ => format!("Write what you need of it: `{name}.…`"),
        };
        self.error(place, format!("{} is {what}, and no value", quoted(name)), help);
        wrong(place)
    }

    pub fn is_local(&self, name: &str) -> bool {
        self.names.get(name).is_some()
    }

    pub fn path(&self, e: &tree::Expr) -> Option<Path> {
        match &e.kind {
            tree::ExprKind::Name(name) if self.is_local(name) => None,
            tree::ExprKind::Name(name) if self.names.behind.contains(name.as_str()) => {
                Some(Path::Meant(Meaning::Refused))
            }
            tree::ExprKind::Name(name) => match self.world.meaning(self.file, name) {
                Some(meaning) => Some(Path::Meant(meaning)),
                None => NAMESPACES.iter().find(|space| *space == name).map(|space| Path::Space(space)),
            },
            tree::ExprKind::Member { of, name, optional: false } => match self.path(of)? {
                Path::Meant(Meaning::File(file)) => self.world.inside(file, &name.text).map(Path::Meant),
                Path::Meant(Meaning::Refused) => Some(Path::Meant(Meaning::Refused)),
                _ => None,
            },
            _ => None,
        }
    }

    fn member(&mut self, of: &'a tree::Expr, name: &'a Name, optional: bool, place: Place) -> Expr {
        if self.asked_member(of, name, Role::Value) {
            return wrong(place);
        }
        match self.path(of) {
            Some(Path::Space("env")) => return self.environment(name, place),
            Some(Path::Space(space)) => {
                let path = format!("{space}.{}", name.text);
                if table::function(&path).is_some() {
                    return self.is_a_function(&path, &path, place);
                }
                return self.no_member(space, &path, name);
            }
            Some(Path::Meant(Meaning::File(file))) => {
                return match self.world.inside(file, &name.text) {
                    Some(meaning) => self.meant(meaning, &name.text, place),
                    None => self.not_in_file(file, of, name),
                };
            }
            Some(Path::Meant(Meaning::Library(library))) => {
                let path = format!("{}.{}", self.written(of.place), name.text);
                if self.world.libraries[library].contains_key(name.text.as_str()) {
                    return self.is_a_function(&path, &path, place);
                }
                return self.not_in_library(library, of, name);
            }
            Some(Path::Meant(Meaning::Type(id))) => return self.of_type(id, name, place),
            Some(Path::Meant(Meaning::Refused)) => return wrong(place),
            _ => {}
        }
        let of = self.expr(of, None);
        self.field(of, name, optional, place)
    }

    pub fn not_in_file(&mut self, file: u32, of: &tree::Expr, name: &Name) -> Expr {
        let known = self.world.scopes[file as usize].own.keys().copied();
        let near = closest(&name.text, known);
        let from = self.written(of.place);
        let path = format!("{from}.{}", name.text);
        let mut mistake = Mistake::error(name.place, format!("There is no {}", quoted(&path)));
        if let Some(near) = near {
            mistake = mistake.help(format!("Write `{from}.{near}`"));
        }
        self.stranger(&path, mistake);
        wrong(name.place)
    }

    pub fn not_in_library(&mut self, library: usize, of: &tree::Expr, name: &Name) -> Expr {
        let mut known: Vec<&str> = self.world.libraries[library].keys().copied().collect();
        known.sort_unstable();
        let from = self.written(of.place);
        let path = format!("{from}.{}", name.text);
        let help = match closest(&name.text, known.iter().copied()) {
            Some(near) => format!("Write `{from}.{near}`"),
            None => has_or(&format!("{from} has"), known, &format!("Declare it in `extern library {from} {{ … }}`")),
        };
        self.stranger(&path, Mistake::error(name.place, format!("There is no {}", quoted(&path))).help(help));
        wrong(name.place)
    }

    pub fn no_member(&mut self, space: &str, path: &str, name: &Name) -> Expr {
        let functions = table::FUNCTIONS.iter().map(|entry| entry.name);
        let known = functions.filter(|known| known.strip_prefix(space).is_some_and(|rest| rest.starts_with('.')));
        let mut mistake = Mistake::error(name.place, format!("There is no {}", quoted(path)));
        if let Some(near) = closest(path, known.clone()) {
            mistake = mistake.help(format!("Write `{near}`"));
        } else {
            mistake = mistake.help(has_or("There is", known, "It has no functions"));
        }
        self.stranger(path, mistake);
        wrong(name.place)
    }

    fn environment(&mut self, name: &Name, place: Place) -> Expr {
        let path = format!("env.{}", name.text);
        if let Some(value) = table::environment(&name.text) {
            let read = ExprKind::Environment(EnvironmentName::Own(value.name));
            return made(read, Type::read(value.ty).unwrap_or(Type::Wrong), place);
        }
        if let Some(id) = self.world.scopes[self.file as usize].environment.get(name.text.as_str()) {
            let read = ExprKind::Environment(EnvironmentName::Declared(EnvironmentId(*id as u32)));
            return made(read, self.world.environments[*id].ty.clone(), place);
        }
        let mut mistake = Mistake::error(name.place, format!("There is no {}", quoted(&path)));
        let elsewhere = self.world.environments.iter().find(|one| one.tree.name.text == name.text);
        if let Some(one) = elsewhere {
            let declared = one.tree.name.place;
            let file = quoted(&self.files.name(declared.file));
            mistake = mistake.help(format!("Import {file}, which declares it")).note(declared, "It is declared here");
        } else {
            let known = self.world.environment_names(self.file).into_iter();
            let known = known.chain(table::ENVIRONMENT.iter().map(|value| value.name));
            mistake = mistake.help(match closest(&name.text, known) {
                Some(near) => format!("Write `env.{near}`"),
                None => format!("Declare it at the top of the file: `environment {}: number = 0`", name.text),
            });
        }
        self.stranger(&path, mistake);
        wrong(place)
    }

    fn of_type(&mut self, id: usize, name: &Name, place: Place) -> Expr {
        let item = &self.world.types[id];
        if item.is_refused {
            return wrong(place);
        }
        let of = item.name.text.as_str();
        let TypeShape::Enum(cases) = &item.shape else {
            let message = format!("{} is a type, and `{}` is read from a value of it", quoted(of), name.text);
            self.error(place, message, format!("Write `x.{}`, where `x` is the value", name.text));
            return wrong(place);
        };
        if name.text != "allCases" {
            let is_case = cases.iter().any(|(case, _)| *case == name.text);
            let near = closest(&name.text, cases.iter().map(|(case, _)| *case).chain(["allCases"]));
            if is_case {
                let help = format!("Write `.{}`", name.text);
                self.error(place, format!("A case of {} is written with its dot alone", quoted(of)), help);
                return Expr { ty: Type::Declared(TypeId(id as u32)), ..wrong(place) };
            } else {
                let names = cases.iter().map(|(case, _)| *case);
                let help = match near {
                    Some("allCases") => format!("Write `{of}.allCases`"),
                    Some(near) => format!("Write `.{near}`"),
                    None => format!("It has {}", listed(names)),
                };
                self.error(name.place, format!("{of} has no `{}`", name.text), help);
            }
            return wrong(place);
        }
        if let Some((case, _)) = cases.iter().find(|(_, holds)| holds.is_some()) {
            let message = format!("{of} has no `allCases`, since `{case}` holds a value");
            self.error(place, message, "Write the list of the cases that you need");
            return wrong(place);
        }
        made(ExprKind::Cases, Type::list(self.world.declared(id)), place)
    }

    fn field(&mut self, of: Expr, name: &Name, optional: bool, place: Place) -> Expr {
        if of.ty == Type::Wrong {
            return wrong(place);
        }
        let source = self.written(of.place).trim();
        let is_optional = matches!(of.ty, Type::Optional(_));
        if is_optional != optional {
            let (message, help) = if is_optional {
                let taken = if source.chars().all(char::is_alphanumeric) { "" } else { "x = " };
                (
                    format!("{} may be `nil`", quoted(source)),
                    format!("Write `{source}?.{}`, or take it with `if let {taken}{source}`", name.text),
                )
            } else {
                (format!("{} is never `nil`", quoted(source)), format!("Write `{source}.{}`", name.text))
            };
            self.error(place, message, help);
            return wrong(place);
        }
        let Some(ty) = self.field_of(of.ty.unwrapped(), name, of.place) else { return wrong(place) };
        let ty = if optional { Type::optional(ty) } else { ty };
        made(ExprKind::Field { of: Box::new(of), name: name.text.clone(), optional }, ty, place)
    }

    pub fn field_of(&mut self, ty: &Type, name: &Name, of: Place) -> Option<Type> {
        let mut known: Vec<&str> = Vec::new();
        match ty {
            Type::Wrong => return None,
            Type::Declared(id) => {
                if let TypeShape::Record(fields) = &self.world.types[id.0 as usize].shape {
                    if let Some(field) = fields.iter().find(|field| field.name.text == name.text) {
                        return Some(field.ty.clone());
                    }
                    known = fields.iter().map(|field| field.name.text.as_str()).collect();
                }
            }
            Type::BuiltIn(shape) | Type::BuiltInOf(shape, _) => {
                if let Some(ty) = ty.field(&name.text) {
                    return Some(ty);
                }
                let fields = table::shape(shape).map_or(&[][..], |shape| shape.fields());
                known = fields.iter().map(|field| field.name).collect();
            }
            _ => {}
        }
        let source = self.written(of).trim();
        let told = match ty {
            Type::Declared(_) => self.world.written(ty),
            _ => capital(&self.told_type(ty)),
        };
        if matches!(ty, Type::BuiltInOf("Move", _)) {
            let help = "`e.key` is the row, and `e.before` the one it now stands before, or `nil` at the end";
            self.error(name.place, "A moved row is told by its key", help);
        } else if self.is_function(&name.text) {
            let help = format!("Write `{source}.{}()`", name.text);
            self.error(name.place, format!("{} is a function", quoted(&name.text)), help);
        } else if matches!(ty, Type::Declared(id) if self.is_enum(*id)) {
            let help = "Take what a case holds with `switch`";
            self.error(name.place, format!("{told} is an enum, and has no `{}`", name.text), help);
        } else if let (Type::Declared(_), true) = (ty, known.is_empty()) {
            self.error(name.place, format!("{told} has no `{}`", name.text), "It has no fields");
        } else if known.is_empty() {
            self.fail(Mistake::error(name.place, format!("{told} has no `{}`", name.text)));
        } else {
            let near = closest(&name.text, known.iter().copied());
            let help = format!("It has {}", near.map_or_else(|| listed(known), quoted));
            self.error(name.place, format!("{told} has no `{}`", name.text), help);
        }
        None
    }

    fn is_function(&self, name: &str) -> bool {
        let is_own = matches!(self.world.meaning(self.file, name), Some(Meaning::Function(_)));
        is_own || self.names.functions.contains_key(name) || table::function(name).is_some()
    }

    fn index(&mut self, of: &'a tree::Expr, at: &'a tree::Expr, place: Place) -> Expr {
        let of = self.expr(of, None);
        let (index, ty) = match &of.ty {
            Type::List(item) => (Type::Int, (**item).clone()),
            Type::Dictionary(item) => (Type::String, Type::optional((**item).clone())),
            other => {
                let other = other.clone();
                self.expr(at, None);
                self.no_items(&of, &other);
                return wrong(place);
            }
        };
        let is_list = index == Type::Int;
        let at = self.goes(at, &index, if is_list { "The number of an item is" } else { "The key of a value is" });
        let (of, at) = (Box::new(of), Box::new(at));
        made(if is_list { ExprKind::Index { of, at } } else { ExprKind::Key { of, at } }, ty, place)
    }

    pub fn no_items(&mut self, of: &Expr, ty: &Type) {
        let source = self.written(of.place).trim();
        match ty {
            Type::Wrong => {}
            Type::Optional(inner) if matches!(**inner, Type::List(_) | Type::Dictionary(_)) => {
                let help = format!("Take it with `if let`, or write `({source} ?? […])[…]`");
                self.error(of.place, format!("{} may be `nil`", quoted(source)), help);
            }
            ty => {
                let message = format!("{} has no items to take one from", capital(&self.told_type(ty)));
                self.error(of.place, message, "Only a list and a dictionary have them");
            }
        }
    }

    fn unary(&mut self, op: UnaryOp, of: &'a tree::Expr, wanted: Option<&Type>, place: Place) -> Expr {
        let of = match op {
            UnaryOp::Not => self.goes(of, &Type::Bool, "`!` takes"),
            UnaryOp::Neg => self.expr(of, wanted),
        };
        if op == UnaryOp::Neg && !of.ty.is_numeric() && !matches!(of.ty, Type::Percent | Type::Wrong) {
            self.mismatch("`-` takes", &of, &[Type::Number]);
            return wrong(place);
        }
        let ty = of.ty.clone();
        made(ExprKind::Unary(op, Box::new(of)), ty, place)
    }

    fn binary(
        &mut self,
        op: BinaryOp,
        a: &'a tree::Expr,
        b: &'a tree::Expr,
        wanted: Option<&Type>,
        place: Place,
    ) -> Expr {
        if op != BinaryOp::Coalesce {
            self.sides = None;
        }
        let (is_a_open, is_b_open) = (is_open(a), is_open(b));
        let is_same = matches!(
            op,
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod | BinaryOp::Coalesce
        );
        let wanted = wanted.filter(|_| is_same);
        let (a, b) = if op == BinaryOp::Coalesce {
            let a = self.expr(a, wanted);
            let beside = a.ty.unwrapped().clone();
            let b = self.expr(b, Some(&beside).filter(|ty| gives_type(ty)).or(wanted));
            (a, b)
        } else if is_a_open && !is_b_open {
            let b = self.expr(b, None);
            let a = self.expr(a, Some(&b.ty));
            (a, b)
        } else if is_b_open {
            let a = self.expr(a, wanted);
            let b = self.expr(b, Some(&a.ty).filter(|ty| gives_type(ty)).or(wanted));
            (a, b)
        } else {
            let a = self.expr(a, None);
            let is_compared = matches!(op, BinaryOp::Eq | BinaryOp::Ne) && self.is_asked(b.place);
            let b = self.expr(b, is_compared.then_some(&a.ty));
            (a, b)
        };
        self.operated(op, a, b, place)
    }

    pub fn operated(&mut self, op: BinaryOp, mut a: Expr, mut b: Expr, place: Place) -> Expr {
        balance(op, &mut a, &mut b);
        let ty = Type::operated(op, &a.ty, &b.ty);
        let is_empty = |e: &Expr| is_blank(&e.ty) && matches!(e.kind, ExprKind::List(_) | ExprKind::Dictionary(_));
        let Some(ty) = ty.filter(|_| !(is_empty(&a) && is_empty(&b))) else {
            self.no_operation(op, &a, &b, place);
            return wrong(place);
        };
        made(ExprKind::Binary(op, Box::new(a), Box::new(b)), ty, place)
    }

    fn no_operation(&mut self, op: BinaryOp, a: &Expr, b: &Expr, place: Place) {
        let sign = sign(op);
        let (one, other) = (self.told_type(&a.ty), self.told_type(&b.ty));
        let source = |e: &Expr| self.written(e.place).trim();
        let is_text = |e: &Expr| e.ty == Type::String;
        let (message, help) = match op {
            BinaryOp::And | BinaryOp::Or => {
                let odd = if a.ty == Type::Bool { b } else { a };
                return self.mismatch(&format!("`{sign}` takes"), odd, &[Type::Bool]);
            }
            BinaryOp::Coalesce if !matches!(a.ty, Type::Optional(_)) => {
                let message = match a.ty {
                    Type::Nil => "`nil ?? …` is always what stands after it".to_owned(),
                    _ => format!("{} is never `nil`", quoted(source(a))),
                };
                (message, format!("Leave out `?? {}`", source(b)))
            }
            BinaryOp::Coalesce => {
                let one = self.told_type(a.ty.unwrapped());
                let message = format!("{} is {one} if it isn't `nil`, and here is {other}", quoted(source(a)));
                return self.error(b.place, message, "Both sides of `??` have one type");
            }
            BinaryOp::Eq | BinaryOp::Ne if a.ty == Type::Nil || b.ty == Type::Nil => {
                let value = if a.ty == Type::Nil { b } else { a };
                (format!("{} is never `nil`", quoted(source(value))), "Leave out the comparison".to_owned())
            }
            BinaryOp::Add if is_text(a) != is_text(b) => {
                let value = if is_text(a) { b } else { a };
                let inner = if source(value).contains('"') { "…" } else { source(value) };
                (format!("`+` takes two of one kind, not {one} and {other}"), format!("Write `\"\\({inner})\"`"))
            }
            _ if [a, b].iter().any(|e| matches!(e.ty, Type::Optional(_))) => {
                let odd = if matches!(a.ty, Type::Optional(_)) { a } else { b };
                (
                    format!("{} may be `nil`, and `{sign}` takes a value", quoted(source(odd))),
                    format!("Write `({} ?? …)`, or take it with `if let`", source(odd)),
                )
            }
            BinaryOp::Eq | BinaryOp::Ne => {
                (format!("{} and {other} are never the same", capital(&one)), "Compare two of one type".to_owned())
            }
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => (
                format!("`{sign}` can't compare {one} with {other}"),
                "It takes two numbers, two texts or two dates".to_owned(),
            ),
            _ => (format!("`{sign}` can't take {one} and {other}"), self.help_with_sign(op, a, b)),
        };
        self.error(place, message, help);
    }

    fn help_with_sign(&self, op: BinaryOp, a: &Expr, b: &Expr) -> String {
        let is_length =
            |e: &Expr| matches!(e.ty, Type::Px | Type::PxPart | Type::Percent | Type::Length | Type::Extent);
        match op {
            _ if is_length(a) != is_length(b) => "A length in `px` adds up with other lengths in `px` only".to_owned(),
            BinaryOp::Add => "It takes two numbers, two texts or two lists of one type".to_owned(),
            _ => "It takes two numbers".to_owned(),
        }
    }

    fn choose(
        &mut self,
        condition: &'a tree::Expr,
        then: &'a tree::Expr,
        otherwise: &'a tree::Expr,
        wanted: Option<&Type>,
        place: Place,
    ) -> Expr {
        let sides = self.sides.take();
        let condition = self.goes(condition, &Type::Bool, "The condition before `?` is");
        self.sides = sides;
        let (mut then, mut otherwise) = if wanted.is_none() && needs_type(then) && !needs_type(otherwise) {
            let otherwise = self.expr(otherwise, None);
            self.sides = sides;
            (self.expr(then, Some(&otherwise.ty)), otherwise)
        } else {
            let then = self.expr(then, wanted);
            let beside = Some(&then.ty).filter(|ty| gives_type(ty));
            self.sides = sides;
            let otherwise = self.expr(otherwise, wanted.or(beside));
            (then, otherwise)
        };
        let ty = match join(&mut then, &mut otherwise) {
            Some(ty) => ty,
            None => {
                let fits = |ty: &&Type| is_settled(ty) && !matches!(ty, Type::Wrong);
                match wanted.filter(fits) {
                    Some(wanted) if fitted(&mut then, wanted) && fitted(&mut otherwise, wanted) => wanted.clone(),
                    _ => {
                        let (one, other) = (self.told_type(&then.ty), self.told_type(&otherwise.ty));
                        let message = format!("Before the `:` is {one}, and after it {other}");
                        self.error(otherwise.place, message, "Both sides have one type");
                        return wrong(place);
                    }
                }
            }
        };
        let (condition, then, otherwise) = (Box::new(condition), Box::new(then), Box::new(otherwise));
        made(ExprKind::Choose { condition, then, otherwise }, ty, place)
    }

    fn switch_value(&mut self, switch: &'a tree::Switch<tree::Expr>, wanted: Option<&Type>, place: Place) -> Expr {
        let mut beside = None;
        let mut switch = self.switch_in_order(switch, needs_type, |checker, body| {
            let made = checker.expr(body, wanted.or(beside.as_ref()));
            if beside.is_none() && !is_blank(&made.ty) {
                beside = Some(made.ty.clone());
            }
            made
        });
        let all: Vec<&mut Expr> =
            switch.cases.iter_mut().map(|case| &mut case.body).chain(&mut switch.otherwise).collect();
        if all.is_empty() {
            self.error(place, "This `switch` has no case, so it gives nothing", "Write what each case gives");
            return wrong(place);
        }
        let ty = self.one_type(all, wanted, "The `switch`");
        made(ExprKind::Switch(Box::new(switch)), ty, place)
    }

    pub fn case_of(&self, ty: &Type, name: &str) -> Option<Option<Type>> {
        let Type::Declared(id) = ty else { return None };
        let TypeShape::Enum(cases) = &self.world.types[id.0 as usize].shape else { return None };
        cases.iter().find(|(case, _)| *case == name).map(|(_, holds)| holds.clone())
    }

    pub fn switch<B, C>(&mut self, switch: &'a tree::Switch<B>, body: impl FnMut(&mut Self, &'a B) -> C) -> Switch<C> {
        self.switch_in_order(switch, |_| false, body)
    }

    fn switch_in_order<B, C>(
        &mut self,
        switch: &'a tree::Switch<B>,
        is_late: impl Fn(&B) -> bool,
        mut body: impl FnMut(&mut Self, &'a B) -> C,
    ) -> Switch<C> {
        let value = self.expr(&switch.value, None);
        let patterns: Vec<&'a [tree::Pattern]> = switch.cases.iter().map(|case| case.patterns.as_slice()).collect();
        self.told_cases(&value, &patterns, switch.otherwise.is_some());
        let mut cases: Vec<Option<Case<C>>> = switch.cases.iter().map(|_| None).collect();
        let mut otherwise = None;
        for late in [false, true] {
            for (i, case) in switch.cases.iter().enumerate().filter(|(_, case)| is_late(&case.body) == late) {
                let mark = self.names.open();
                let patterns = self.patterns(&value.ty, &case.patterns);
                cases[i] = Some(Case { patterns, body: body(self, &case.body) });
                self.names.close(mark);
            }
            if let Some(rest) = switch.otherwise.as_ref().filter(|rest| is_late(&rest.body) == late) {
                let mark = self.names.open();
                otherwise = Some(body(self, &rest.body));
                self.names.close(mark);
            }
        }
        Switch { value, cases: cases.into_iter().flatten().collect(), otherwise, place: switch.place }
    }

    fn told_cases(&mut self, value: &Expr, patterns: &[&[tree::Pattern]], has_rest: bool) {
        if patterns.iter().copied().flatten().any(|pattern| self.is_asked(pattern.case.place)) {
            self.spot(Spot::Cases(value.ty.clone()));
        }
        let known = match &value.ty {
            Type::Wrong => return,
            Type::Declared(id) => match &self.world.types[id.0 as usize].shape {
                TypeShape::Enum(cases) => Some(cases.iter().map(|(name, _)| *name).collect::<Vec<_>>()),
                TypeShape::Record(_) => None,
            },
            _ => None,
        };
        let Some(known) = known else { return self.no_cases(value) };
        let of = self.world.written(&value.ty);
        let mut seen: Vec<&Name> = Vec::new();
        let mut is_known = true;
        for tree::Pattern { case: name, .. } in patterns.iter().copied().flatten() {
            if let Some(first) = seen.iter().find(|first| first.text == name.text) {
                let twice = Mistake::error(name.place, format!("`.{}` is there twice", name.text));
                self.fail(twice.help("Leave one out").note(first.place, "It is here first"));
            }
            seen.push(name);
            if !known.contains(&name.text.as_str()) {
                is_known = false;
                let near = closest(&name.text, known.iter().copied());
                let help = near.map_or_else(|| listed(known.iter().copied()), quoted);
                let message = format!("{of} has no case {}", quoted(&name.text));
                self.error(name.place, message, format!("It has {help}"));
            }
        }
        let is_seen = |name: &&str| seen.iter().any(|seen| seen.text == *name);
        let missing: Vec<&str> = known.into_iter().filter(|name| !is_seen(name)).collect();
        if is_known && !has_rest && !missing.is_empty() {
            let verb = if missing.len() == 1 { "is" } else { "are" };
            let help = format!("Write `case .{}: …`, or `else: …` for the rest", missing[0]);
            self.error(value.place, format!("{} {verb} missing in this `switch`", listed(missing)), help);
        }
    }

    fn no_cases(&mut self, value: &Expr) {
        let (message, help) = match value.ty.unwrapped() {
            Type::Declared(id) if self.is_enum(*id) => {
                let source = self.written(value.place);
                let help = "Take it with `if let` first".to_owned();
                (format!("{} may be `nil`, and `switch` needs one of its cases", quoted(source)), help)
            }
            ty => {
                let help = "Write `if … { … } else if … { … }`".to_owned();
                (format!("`switch` goes through the cases of an enum, and this is {}", self.told_type(ty)), help)
            }
        };
        self.error(value.place, message, help);
    }

    fn patterns(&mut self, of: &Type, all: &'a [tree::Pattern]) -> Vec<Pattern> {
        let first = all.iter().find_map(|pattern| pattern.holds.as_ref());
        if let (Some(first), true) = (first, all.len() > 1) {
            let help = "Give it a `case` of its own, or leave out the name";
            self.error(first.place, "Several cases together can't name what one of them holds", help);
        }
        let mut patterns = Vec::with_capacity(all.len());
        for (i, tree::Pattern { case, holds }) in all.iter().enumerate() {
            let before = || all[..i].iter().filter_map(|pattern| pattern.holds.as_ref());
            let is_new = |holds: &&Name| !before().any(|name| name.text == holds.text);
            let holds = holds.as_ref().filter(|holds| all.len() == 1 || is_new(holds)).map(|holds| {
                let ty = match self.case_of(of, &case.text) {
                    Some(None) if all.len() == 1 => {
                        let help = format!("Write `case .{}:`", case.text);
                        self.error(holds.place, format!("`.{}` holds nothing", case.text), help);
                        Type::Wrong
                    }
                    Some(Some(ty)) if all.len() == 1 => ty,
                    _ => Type::Wrong,
                };
                self.declared(holds, ty, LocalKind::Let)
            });
            patterns.push(Pattern { case: case.text.clone(), holds });
        }
        patterns
    }

    fn is_enum(&self, id: TypeId) -> bool {
        matches!(self.world.types[id.0 as usize].shape, TypeShape::Enum(_))
    }

    fn lambda(&mut self, names: &'a [Name], body: &'a tree::Expr, wanted: Option<&Type>, place: Place) -> Expr {
        let nothing = (Vec::new(), Type::Wrong);
        let (offered, result) = match wanted.map(Type::unwrapped) {
            Some(Type::Function(offered, result)) => (offered.clone(), (**result).clone()),
            Some(Type::Generic(_) | Type::Wrong) => nothing,
            Some(other) => {
                let message = format!("This is a function, and here goes {}", self.told_type(other));
                self.error(place, message, "Write the value itself, without `=>`");
                nothing
            }
            None => {
                let help = "Write a `func`, or its type, such as `let f: int => bool = …`";
                self.error(place, "Nothing says what this function takes", help);
                nothing
            }
        };
        if names.len() > offered.len() && !offered.is_empty() {
            let message = format!("This function gets {}, and names {}", counted(offered.len()), names.len());
            self.error(names[offered.len()].place, message, "Leave out the last name");
        }
        let hint = Some(&result).filter(|ty| is_settled(ty));
        let mut given = Vec::with_capacity(names.len());
        self.inside(|checker| {
            let mut ids = Vec::with_capacity(names.len());
            for (i, name) in names.iter().enumerate() {
                let ty = offered.get(i).cloned().unwrap_or(Type::Wrong);
                given.push(ty.clone());
                ids.push(checker.declared(name, ty, LocalKind::Parameter));
            }
            let acts = checker.acts;
            if acts == Acts::Yes {
                checker.acts = Acts::OutsideTheFunction;
            }
            let mut body = checker.expr(body, hint);
            checker.acts = acts;
            if let Some(result) = hint {
                body = checker.takes(body, result, "This function has to give");
            }
            let ty = Type::Function(given, Box::new(body.ty.clone()));
            made(ExprKind::Lambda { names: ids, body: Box::new(body) }, ty, place)
        })
    }

    pub fn dot(
        &mut self,
        name: &'a str,
        arguments: Option<&'a [tree::Argument]>,
        wanted: Option<&Type>,
        place: Place,
    ) -> Expr {
        let Some(wanted) = wanted.map(Type::unwrapped).filter(|ty| !matches!(ty, Type::Generic(_) | Type::Nil)) else {
            let message = format!("Nothing says of which type `.{name}` is");
            let of = self.enum_with(name).unwrap_or("color");
            self.error(place, message, format!("Write the type, such as `let a: {of} = .{name}`"));
            return wrong(place);
        };
        match wanted {
            Type::Wrong => wrong(place),
            Type::Declared(id) if self.is_enum(*id) => self.case(*id, name, arguments, place),
            Type::Color | Type::Paint | Type::Curve | Type::BuiltIn(_) => self.choice(wanted, name, arguments, place),
            other => {
                let message = format!("Here goes {}, and `.{name}` is a name of something else", self.told_type(other));
                self.fail(Mistake::error(place, message));
                wrong(place)
            }
        }
    }

    pub fn enum_with(&self, name: &str) -> Option<&'a str> {
        let world = self.world;
        let mut found = world.types.iter().filter(|item| item.name.place.file == self.file).filter(|item| {
            matches!(&item.shape, TypeShape::Enum(cases) if cases.iter().any(|(case, holds)| *case == name && holds.is_none()))
        });
        found.next().filter(|_| found.next().is_none()).map(|item| item.name.text.as_str())
    }

    fn case(&mut self, id: TypeId, name: &str, arguments: Option<&'a [tree::Argument]>, place: Place) -> Expr {
        let ty = Type::Declared(id);
        let of = self.world.written(&ty);
        let Some(holds) = self.case_of(&ty, name) else {
            let known = self.choices(&ty);
            let help = closest(name, known.iter().copied()).map_or_else(|| listed(known), |near| format!("`.{near}`"));
            self.error(place, format!("{of} has no case {}", quoted(name)), format!("It has {help}"));
            return wrong(place);
        };
        let holds = match (holds, arguments) {
            (None, None) => None,
            (None, Some(_)) => {
                self.error(place, format!("`.{name}` holds nothing"), format!("Write `.{name}`"));
                None
            }
            (Some(ty), None) => {
                let message = format!("`.{name}` holds {}", self.told_type(&ty));
                self.error(place, message, format!("Write `.{name}(…)`"));
                return wrong(place);
            }
            (Some(ty), Some(arguments)) => match arguments {
                [tree::Argument { label: None, value: tree::ArgumentValue::Value(value) }] => {
                    Some(Box::new(self.goes(value, &ty, &format!("`.{name}` takes"))))
                }
                _ => {
                    let message = format!("`.{name}` takes one value, {}", self.told_type(&ty));
                    self.error(place, message, format!("Write `.{name}(…)`, without a label"));
                    return wrong(place);
                }
            },
        };
        made(ExprKind::Case { name: name.to_owned(), holds }, ty, place)
    }

    pub fn has_choice(&self, ty: &Type, name: &str) -> bool {
        let app = |kind| self.world.has_app_name(self.file, kind, name);
        let shape = |of: &str| table::shape(of).is_some_and(|shape| shape.choice(name).is_some());
        match ty.unwrapped() {
            Type::Generic(_) | Type::Wrong => true,
            Type::Declared(_) => self.case_of(ty.unwrapped(), name).is_some(),
            Type::Color => app(AppName::Color) || shape("color"),
            Type::Paint => app(AppName::Color) || shape("color") || shape("paint"),
            Type::Curve => shape("curve"),
            Type::BuiltIn(of) => AppName::named(of).map_or_else(|| shape(of), app),
            _ => false,
        }
    }

    fn choice(&mut self, ty: &Type, name: &str, arguments: Option<&'a [tree::Argument]>, place: Place) -> Expr {
        let app = match ty {
            Type::Color | Type::Paint => Some(AppName::Color),
            Type::BuiltIn(of) => AppName::named(of),
            _ => None,
        };
        if let Some(kind) = app.filter(|kind| self.world.has_app_name(self.file, *kind, name)) {
            if arguments.is_some() {
                let message = format!("`.{name}` is a name, and takes nothing");
                self.error(place, message, format!("Write `.{name}`"));
            }
            let ty = Type::named(kind.word()).unwrap_or(Type::Wrong);
            return made(ExprKind::App { kind, name: name.to_owned() }, ty, place);
        }
        let shapes: &[&'static str] = match ty {
            Type::Color => &["color"],
            Type::Paint => &["color", "paint"],
            Type::Curve => &["curve"],
            Type::BuiltIn(of) => &[*of],
            _ => &[],
        };
        let found = shapes.iter().find_map(|of| Some((*of, table::shape(of)?.choice(name)?)));
        let Some((of, choice)) = found else {
            self.no_choice(ty, name, app, place);
            return wrong(place);
        };
        let shown = format!("`.{name}`");
        let form = Form { on: &[], arguments: choice.arguments, block: None, result: "", at_once: false };
        let args = arguments.unwrap_or_default().iter().map(Arg::of).collect();
        let Some(given) = self.make(&shown, &form, args, place) else { return wrong(place) };
        let ty = Type::named(of).unwrap_or(Type::Wrong);
        if ty == Type::Curve {
            self.not_too_slow(&given, place);
        }
        made(ExprKind::Make { choice: Some(choice.name), given }, ty, place)
    }

    fn not_too_slow(&mut self, given: &[Given], whole: Place) {
        for given in given.iter().filter(|given| matches!(given.name, "seconds" | "duration")) {
            let Value::Expr(value) = &given.value else { continue };
            let too_slow = branches(value).into_iter().find_map(|one| match one.kind {
                ExprKind::Number(seconds) if seconds > 10.0 => Some((seconds, one.place)),
                _ => None,
            });
            if let Some((seconds, place)) = too_slow {
                let before = self.written(Place { end: place.start, ..whole });
                let after = self.written(Place { start: place.end, ..whole });
                let help =
                    format!("Times are in seconds: `{}{}{}`", before.trim_start(), seconds / 1000.0, after.trim_end());
                self.error(place, format!("This would take {seconds} seconds"), help);
            }
        }
    }

    fn no_choice(&mut self, ty: &Type, name: &str, app: Option<AppName>, place: Place) {
        let sides = self.sides;
        let known: Vec<&str> = self.choices(ty).into_iter().filter(|name| is_side(sides, ty, name)).collect();
        let near = closest(name, known.iter().copied());
        let what = app.map_or_else(|| self.world.written(ty), |kind| kind.word().to_owned());
        let help = match (near, app) {
            (Some(near), _) => format!("Write `.{near}`"),
            (None, Some(kind)) => {
                format!("Write `extern {} {name}`, if the app has it", kind.word())
            }
            (None, None) => {
                let shape = table::shape(&what).filter(|shape| !shape.fields().is_empty());
                let made = shape.map(|shape| format!("Write `{}(…)`", shape.name));
                has_or("There is", known, made.as_deref().unwrap_or(ONLY_THE_LANGUAGE))
            }
        };
        let mistake = Mistake::error(place, format!("There is no {what} `.{name}`")).help(help);
        self.stranger(&format!("{what} .{name}"), mistake);
    }
}

pub enum Path {
    Meant(Meaning),
    Space(&'static str),
}

pub fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}

pub fn counted(count: usize) -> String {
    match count {
        0 => "nothing".to_owned(),
        1 => "one value".to_owned(),
        count => format!("{count} values"),
    }
}

fn holds_length(ty: &Type) -> bool {
    matches!(ty.unwrapped(), Type::Px | Type::Percent | Type::Length | Type::Extent)
}

fn balance(op: BinaryOp, a: &mut Expr, b: &mut Expr) {
    use BinaryOp::*;
    let is_compared = matches!(op, Eq | Ne | Lt | Le | Gt | Ge);
    if matches!(op, Add | Sub | Mod) || is_compared {
        if is_zero(a) && !is_zero(b) && !is_blank(&b.ty) {
            fitted(a, &b.ty.of_zero());
        } else if is_zero(b) && !is_blank(&a.ty) {
            fitted(b, &a.ty.of_zero());
        }
    }
    let is_plain = |ty: &Type| matches!(ty, Type::Int | Type::Number);
    match op {
        Div if is_plain(&a.ty) && is_plain(&b.ty) => {
            fitted(a, &Type::Number);
            fitted(b, &Type::Number);
        }
        Mul if a.ty == Type::Percent && b.ty == Type::Int => drop(fitted(b, &Type::Number)),
        Mul if a.ty == Type::Int && b.ty == Type::Percent => drop(fitted(a, &Type::Number)),
        Coalesce => {
            let of = a.ty.unwrapped().clone();
            if matches!(a.ty, Type::Optional(_)) && holds_length(&of) | holds_length(&b.ty) {
                let mut alike = b.clone();
                if fitted(&mut alike, &a.ty) {
                    *b = alike;
                    return;
                }
                if let Some(both) = of.joined(b.ty.unwrapped()).filter(holds_length) {
                    fitted(a, &Type::optional(both.clone()));
                    fitted(b, &Type::optional(both));
                    return;
                }
            }
            if Type::operated(op, &a.ty, &b.ty).is_some() && !is_blank(&b.ty) || !matches!(a.ty, Type::Optional(_)) {
                return;
            }
            if !fitted(b, &a.ty) && of.widened(&b.ty).is_some() {
                let wanted = Type::optional(b.ty.unwrapped().clone());
                fitted(a, &wanted);
            }
        }
        _ if a.ty == b.ty => {}
        _ if (is_plain(a.ty.unwrapped()) && is_plain(b.ty.unwrapped())) || matches!(a.ty, Type::List(_)) => {
            let (one, other) = (a.ty.clone(), b.ty.clone());
            if one.widened(&other).is_some() || is_blank(&one) {
                fitted(a, &other);
            } else if other.widened(&one).is_some() || is_blank(&other) {
                fitted(b, &one);
            } else if one.unwrapped() == &Type::Int && other == Type::Number {
                fitted(a, &Type::optional(Type::Number));
            } else if other.unwrapped() == &Type::Int && one == Type::Number {
                fitted(b, &Type::optional(Type::Number));
            }
        }
        _ => {}
    }
}
