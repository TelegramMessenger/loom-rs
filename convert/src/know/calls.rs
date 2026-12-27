use std::collections::HashMap;

use loom_compiler::libraries::FunctionKind;
use loom_compiler::next::syntax::Name;

use super::ty::Ty;
use super::{DeclaredShape, Know, Owner, SlotKind, Use, matched_names};
use crate::old::tree::{Argument, Expr, ExprKind, Function};

pub const BUILT_IN: &[(&str, &str)] = &[
    ("len", "count"),
    ("string", "str"),
    ("tr", "l10n"),
    ("sorted", "sort"),
    ("reversed", "reverse"),
    ("where", "filterEq"),
    ("length", "utf16"),
    ("colour", "color"),
    ("hsla", "hsl"),
    ("substr", "substring"),
];

pub fn is_together(name: &str, given: &[&Expr]) -> bool {
    name == "all" && given.iter().all(|e| matches!(e.kind, ExprKind::Call { .. }))
}

pub fn plain_name(name: &str) -> &str {
    BUILT_IN.iter().find(|(alias, _)| *alias == name).map_or(name, |(_, name)| name)
}

const UNKNOWN: Ty = Ty::Unknown;

impl<'a> Know<'a> {
    pub fn called(&self, path: &[Name]) -> Option<(usize, &'a Function)> {
        let file = self.scope.file;
        self.called_from(file, path)
    }

    pub fn called_from(&self, file: usize, path: &[Name]) -> Option<(usize, &'a Function)> {
        match path {
            [name] => self.project().function(file, &name.text),
            [alias, name] => self.project().function(self.project().alias(file, &alias.text)?, &name.text),
            _ => None,
        }
    }

    pub fn constructed(&self, file: usize, path: &[Name]) -> Option<(usize, &'a str)> {
        let (id, case) = match path {
            [ty, case] => (self.type_id(file, &ty.text)?, case),
            [alias, ty, case] => (self.type_id(self.project().alias(file, &alias.text)?, &ty.text)?, case),
            _ => return None,
        };
        let DeclaredShape::Enum(cases) = &self.declared[id].shape else { return None };
        cases.iter().any(|(name, _)| *name == case.text).then_some(())?;
        self.case_of(id, &case.text).map(|case| (id, case))
    }

    pub(super) fn call(&mut self, e: &'a Expr, path: &'a [Name], arguments: &'a [Argument], want: &Ty) -> Ty {
        if let Some((id, case)) = self.constructed(self.scope.file, path) {
            let DeclaredShape::Enum(cases) = &self.declared[id].shape else { return UNKNOWN };
            let holds = cases.iter().find(|(name, _)| name == case).and_then(|(_, ty)| ty.clone()).unwrap_or_default();
            for argument in arguments {
                if let Some(e) = argument.expr() {
                    self.expr(e, &holds);
                }
            }
            return Ty::Declared(id);
        }
        if let Some((file, function)) = self.called(path) {
            self.uses.remove(&std::ptr::from_ref(e));
            return self.function_call(file, function, arguments, want);
        }
        if let Some((file, function)) = self.project().converted_from(self.scope.file, path) {
            return self.converted_result(file, function, arguments);
        }
        let name = path.iter().map(|name| name.text.as_str()).collect::<Vec<_>>().join(".");
        let given: Vec<&'a Expr> = arguments.iter().filter_map(Argument::expr).collect();
        self.built_in(&name, &given, want)
    }

    pub(super) fn method(
        &mut self,
        _: &'a Expr,
        of: &'a Expr,
        name: &'a Name,
        arguments: &'a [Argument],
        want: &Ty,
    ) -> Ty {
        let given: Vec<&'a Expr> = std::iter::once(of).chain(arguments.iter().filter_map(Argument::expr)).collect();
        if let Some((file, function)) = self.called(std::slice::from_ref(name)) {
            for (parameter, e) in function.parameters.iter().zip(&given) {
                self.function_argument(file, function, &parameter.name, parameter.ty.as_ref(), e);
            }
            return self.result(function);
        }
        self.built_in(&name.text, &given, want)
    }

    fn function_argument(
        &mut self,
        file: usize,
        function: &'a Function,
        name: &'a Name,
        ty: Option<&'a crate::old::tree::TypeName>,
        e: &'a Expr,
    ) -> Ty {
        let declared = ty.map(|ty| self.named(file, ty, &function.generics));
        let was = std::mem::replace(&mut self.scope.file, file);
        let slot = self.declare(name, SlotKind::Parameter, declared);
        self.scope.file = was;
        let want = self.slot_want(slot).plain().clone();
        let given = self.expr(e, &want);
        self.gets(slot, &given);
        given
    }

    fn function_call(&mut self, file: usize, function: &'a Function, arguments: &'a [Argument], want: &Ty) -> Ty {
        let asked = self.asked.entry(std::ptr::from_ref(function)).or_default();
        *asked = asked.wanted_too(want);
        self.reach().calls.insert(Owner::Function(file, function.name.text.clone()));
        let mut generic = HashMap::new();
        for (parameter, argument) in function.parameters.iter().zip(matched_names(&function.parameters, arguments)) {
            let Some(e) = argument.and_then(Argument::expr) else { continue };
            let given = self.function_argument(file, function, &parameter.name, parameter.ty.as_ref(), e);
            if let Some(ty) = &parameter.ty {
                bind(&self.named(file, ty, &function.generics), &given, &mut generic);
            }
        }
        filled(&self.result(function), &generic)
    }

    fn each(&mut self, function: &'a Expr, item: &Ty, want: &Ty) -> Ty {
        match &function.kind {
            ExprKind::Lambda(names, body) => {
                let ty = self.lambda(names, body, &[item.clone(), Ty::Int], want);
                self.types.insert(std::ptr::from_ref(function), Ty::Function);
                ty
            }
            ExprKind::Text(field) => {
                self.types.insert(std::ptr::from_ref(function), Ty::Written);
                let ty = self.field(item, field);
                self.see_field(item, field, &ty, &Ty::Text);
                ty
            }
            _ => {
                self.expr(function, &UNKNOWN);
                let ExprKind::Name(name) = &function.kind else { return UNKNOWN };
                let found = self.project().function(self.scope.file, name);
                let Some((_, function)) = found else {
                    let found = self.project().converted_function(self.scope.file, name);
                    return found.map_or(UNKNOWN, |(file, function)| self.result_of(file, function, &HashMap::new()));
                };
                if let Some(first) = function.parameters.first() {
                    let slot = self.declare(&first.name, SlotKind::Parameter, None);
                    self.gets(slot, item);
                }
                self.result(function)
            }
        }
    }

    fn built_in(&mut self, name: &str, given: &[&'a Expr], want: &Ty) -> Ty {
        let is_each = given.get(1).is_some_and(|e| matches!(e.kind, ExprKind::Lambda(..) | ExprKind::Text(_)));
        let name = plain_name(name);
        let all = |know: &mut Self, wants: &[Ty]| -> Vec<Ty> {
            given.iter().enumerate().map(|(i, e)| know.expr(e, wants.get(i).unwrap_or(&UNKNOWN))).collect()
        };
        match name {
            "map" | "filter" | "sortBy" | "any" | "all" | "find" | "findIndex" | "minBy" | "maxBy" | "groupBy"
            | "sum" | "count" | "first"
                if given.len() > 1
                    && !is_together(name, given)
                    && (is_each || !matches!(name, "sum" | "count" | "first")) =>
            {
                let list = self.expr(given[0], &UNKNOWN);
                let item = if list.is_numeric() { Ty::Int } else { list.element() };
                let wanted = match name {
                    "filter" | "any" | "all" | "find" | "findIndex" | "count" | "first" => Ty::Bool,
                    "map" => want.element(),
                    "groupBy" => Ty::Text,
                    _ => UNKNOWN,
                };
                let made = self.each(given[1], &item, &wanted);
                if item.plain() == &Ty::Text {
                    self.see_other(given[0]);
                }
                if let ExprKind::Lambda(names, _) = &given[1].kind
                    && let Some(first) = names.first()
                {
                    let wanted = self.wants_of(first);
                    if wanted != UNKNOWN {
                        self.want(given[0], &Ty::list(wanted));
                    }
                }
                match name {
                    "map" => Ty::list(made),
                    "filter" | "sortBy" => Ty::list(item),
                    "any" | "all" => Ty::Bool,
                    "findIndex" | "count" => Ty::Int,
                    "find" | "first" | "minBy" | "maxBy" => Ty::optional(item),
                    "sum" => made.plain().clone(),
                    _ => Ty::map(Ty::list(item)),
                }
            }
            "all" if is_together(name, given) => {
                let answers = all(self, &vec![want.element(); given.len()]);
                Ty::list(answers.iter().fold(UNKNOWN, |ty, one| ty.joined(one)))
            }
            "reduce" if given.len() == 3 => {
                let list = self.expr(given[0], &UNKNOWN);
                let first = self.expr(given[1], want);
                if let ExprKind::Lambda(names, body) = &given[2].kind {
                    let ty = self.lambda(names, body, &[first.clone(), list.element(), Ty::Int], want);
                    self.types.insert(std::ptr::from_ref(given[2]), Ty::Function);
                    return first.joined(&ty);
                }
                first
            }
            "first" | "last" => Ty::optional(all(self, &[])[0].element()),
            "count" | "utf16" | "indexOf" => {
                all(self, &[]);
                Ty::Int
            }
            "round" | "floor" | "ceil" => {
                let ty = self.numeric_all(given);
                if ty == Ty::Px { Ty::Px } else { Ty::Int }
            }
            "abs" | "min" | "max" | "clamp" => {
                if let [list] = given
                    && let Ty::List(of) = self.expr(list, &UNKNOWN).plain()
                {
                    return Ty::optional((**of).clone());
                }
                self.numeric_all(given)
            }
            "sin" | "cos" | "tan" | "atan2" | "sqrt" | "pow" => {
                self.numeric_all(given);
                Ty::Number
            }
            "random" => {
                all(self, &[]);
                if given.len() > 1 { Ty::Int } else { Ty::Number }
            }
            "sort" | "reverse" | "slice" | "unique" | "filterEq" | "removeAt" => {
                let wants = [want.clone(), Ty::Int, if name == "filterEq" { UNKNOWN } else { Ty::Int }];
                all(self, &wants)[0].clone()
            }
            "chunk" => Ty::list(all(self, &[UNKNOWN, Ty::Int])[0].clone()),
            "zip" => {
                let ty = all(self, &[]);
                Ty::list(ty.first().cloned().unwrap_or_default().joined(ty.get(1).unwrap_or(&UNKNOWN)))
            }
            "range" => {
                all(self, &[Ty::Int, Ty::Int]);
                Ty::list(Ty::Int)
            }
            "sum" => {
                let list = self.expr(given[0], &UNKNOWN);
                match given.get(1) {
                    Some(field) => self.each(field, &list.element(), &UNKNOWN).plain().clone(),
                    None => list.element(),
                }
            }
            "split" => {
                all(self, &[Ty::Text, Ty::Text]);
                Ty::list(Ty::Text)
            }
            "keys" => {
                all(self, &[Ty::map(UNKNOWN)]);
                Ty::list(Ty::Text)
            }
            "contains" => {
                let item = given.get(1).map(|e| self.ty(e)).unwrap_or_default();
                let known = self.ty(given[0]);
                let wanted = match (known.plain(), &item) {
                    (Ty::Unknown, Ty::Text | Ty::Written) => UNKNOWN,
                    (Ty::Unknown | Ty::List(_), ty) => Ty::list(ty.plain().clone()),
                    _ => UNKNOWN,
                };
                let of = self.expr(given[0], &wanted);
                if let Some(e) = given.get(1) {
                    self.expr(e, &if matches!(of.plain(), Ty::List(_)) { of.element() } else { UNKNOWN });
                }
                Ty::Bool
            }
            "isEmpty" | "startsWith" | "endsWith" | "regexMatches" => {
                let text = if name == "isEmpty" { UNKNOWN } else { Ty::Text };
                all(self, &[text.clone(), text]);
                Ty::Bool
            }
            "str" | "upper" | "lower" | "fixed" | "join" | "l10n" | "plural" | "trim" | "hex" | "compact"
            | "substring" | "padStart" | "padEnd" | "replace" | "format" | "sha256" | "uuid" | "base64"
            | "base64Decode" | "l10nPlural" => {
                let text = match name {
                    "upper" | "lower" | "trim" | "substring" | "padStart" | "padEnd" | "replace" | "l10n" => Ty::Text,
                    _ => UNKNOWN,
                };
                all(self, &[text]);
                Ty::Text
            }
            "jsonEncode" | "dateFormat" | "regexExtract" => {
                all(self, &[]);
                Ty::optional(Ty::Text)
            }
            "regexFindAll" => {
                all(self, &[]);
                Ty::list(Ty::Text)
            }
            "parseInt" => {
                all(self, &[Ty::Text]);
                Ty::optional(Ty::Int)
            }
            "parseDouble" => {
                all(self, &[Ty::Text]);
                Ty::optional(Ty::Number)
            }
            "cubicBezier" => {
                self.numeric_all(given);
                Ty::BuiltIn("Timing")
            }
            "color" => {
                all(self, &[Ty::Color]);
                Ty::Color
            }
            "hsl" => {
                self.numeric_all(given);
                Ty::Color
            }
            "mergeRecord" => {
                let ty = all(self, &[]);
                ty.first().cloned().unwrap_or_default().joined(ty.get(1).unwrap_or(&UNKNOWN))
            }
            "jsonDecode" => {
                let ty = given.get(1).and_then(|e| e.name()).and_then(|name| self.type_id(self.scope.file, name));
                all(self, &[]);
                ty.map_or(UNKNOWN, |id| Ty::optional(Ty::Declared(id)))
            }
            "dateParse" => {
                all(self, &[]);
                Ty::optional(Ty::Date)
            }
            "match" if given.len() >= 3 => self.matched_case(given, want),
            "withAnimation" => UNKNOWN,
            _ => self.library_call(name, given),
        }
    }

    fn numeric_all(&mut self, given: &[&'a Expr]) -> Ty {
        let all = given.iter().fold(UNKNOWN, |all, e| all.joined(self.numeric(e).plain()));
        if all == UNKNOWN { Ty::Number } else { all }
    }

    fn matched_case(&mut self, given: &[&'a Expr], want: &Ty) -> Ty {
        self.expr(given[0], &UNKNOWN);
        let mut all = UNKNOWN;
        let mut rest = given[1..].iter().peekable();
        while let Some(case) = rest.next() {
            if rest.peek().is_none() {
                all = all.joined(&self.expr(case, want));
                break;
            }
            self.expr(case, &UNKNOWN);
            let Some(made) = rest.next() else { break };
            let ty = match &made.kind {
                ExprKind::Lambda(names, body) => {
                    let holds = self.case_holds(case);
                    self.lambda(names, body, &[holds], want)
                }
                _ => self.expr(made, want),
            };
            all = all.joined(&ty);
        }
        all
    }

    fn case_holds(&self, case: &Expr) -> Ty {
        let (Ty::Declared(id), ExprKind::Field { name, .. }) = (self.ty(case), &case.kind) else { return UNKNOWN };
        let DeclaredShape::Enum(cases) = &self.declared[id].shape else { return UNKNOWN };
        cases.iter().find(|(known, _)| *known == name.text).and_then(|(_, ty)| ty.clone()).unwrap_or_default()
    }

    fn library_call(&mut self, name: &str, given: &[&'a Expr]) -> Ty {
        let wants: &[Ty] = match name {
            "format.date" | "format.relativeDate" | "time.dateParts" => &[Ty::Date, UNKNOWN],
            "format.number" | "format.percent" | "format.duration" | "time.sleep" | "time.tick" => &[Ty::Number],
            "format.currency" | "format.fileSize" => &[Ty::Int, Ty::Text],
            "text.digits" | "text.number" | "text.withoutEmoji" | "ui.focus" | "scroll.to" | "scroll.toOffset"
            | "scroll.toRow" => &[Ty::Text],
            _ => &[],
        };
        for (i, e) in given.iter().enumerate() {
            let known = self.ty(e);
            let want = match wants.get(i) {
                Some(Ty::Number) if known != UNKNOWN => &UNKNOWN,
                Some(want) => want,
                None => &UNKNOWN,
            };
            self.expr(e, want);
        }
        if name == "scroll.toRow" {
            self.scrolls_to_rows.insert(self.scope.file);
        }
        let library = self.project().libraries.function(name);
        if library.is_some_and(|function| function.kind == FunctionKind::Action) {
            self.reach().acts = true;
        }
        match name {
            "time.now" => Ty::Date,
            "time.tick" => Ty::Int,
            "time.frame" => Ty::Number,
            "time.dateParts" => Ty::BuiltIn("DateParts"),
            "motion.reduced" => Ty::Bool,
            "text.number" => Ty::optional(Ty::Int),
            _ if name.starts_with("format.") || name.starts_with("text.") => Ty::Text,
            _ => UNKNOWN,
        }
    }

    pub fn is_shadowed(&self, e: &Expr) -> bool {
        matches!(self.used(e), Some(Use::Slot(_)))
    }
}

pub(super) fn bind(pattern: &Ty, given: &Ty, found: &mut HashMap<String, Ty>) {
    match (pattern, given) {
        (_, Ty::Unknown | Ty::Nil) => {}
        (Ty::Generic(name), ty) => {
            let ty = found.get(name).map_or(ty.clone(), |known| known.joined(ty));
            found.insert(name.clone(), ty);
        }
        (Ty::List(a), Ty::List(b)) | (Ty::Map(a), Ty::Map(b)) | (Ty::Optional(a), Ty::Optional(b)) => bind(a, b, found),
        (Ty::Optional(a), b) => bind(a, b, found),
        _ => {}
    }
}

pub(super) fn filled(ty: &Ty, found: &HashMap<String, Ty>) -> Ty {
    match ty {
        Ty::Generic(name) => found.get(name).cloned().unwrap_or_default(),
        Ty::List(of) => Ty::list(filled(of, found)),
        Ty::Map(of) => Ty::map(filled(of, found)),
        Ty::Optional(of) => Ty::optional(filled(of, found)),
        ty => ty.clone(),
    }
}
