use std::collections::HashSet;
use std::rc::Rc;

use super::super::checked::*;
use super::super::mistake::Mistake;
use super::super::place::Place;
use super::super::syntax::{self as tree, ArgumentValue, Member, Name};
use super::super::table::{self, Argument, Binding, Default, Entry, Form, Kind, Part, guessed};
use super::super::types::Ties;
use super::ask::{contains, dots_of};
use super::close::closest;
use super::convert::{fitted, is_settled, is_zero};
use super::expr::{Path, bodies, is_open, needs_type, wrong};
use super::statement::{ONLY_LETS, gives_a_value, made_an_action};
use super::tell::{ONLY_THE_LANGUAGE, has_or, listed};
use super::walk::{Id, Walk};
use super::world::{Meaning, Parameter as Taken, TypeShape, quoted};
use super::{Acts, Checker, Item, blank};

pub const SCROLL_TO_ROW: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    InAnExpression,
    Alone,
    AfterFrom,
    AfterAwait,
}

#[derive(Clone, Copy)]
pub struct Arg<'a> {
    pub label: Option<&'a Name>,
    pub value: Offered<'a>,
}

#[derive(Clone, Copy)]
pub enum Offered<'a> {
    Value(&'a tree::Expr),
    Binding(&'a tree::Target),
}

impl Offered<'_> {
    fn place(&self) -> Place {
        match self {
            Offered::Value(value) => value.place,
            Offered::Binding(target) => target.place,
        }
    }
}

impl<'a> Arg<'a> {
    pub fn of(argument: &'a tree::Argument) -> Arg<'a> {
        let value = match &argument.value {
            ArgumentValue::Value(value) => Offered::Value(value),
            ArgumentValue::Binding(target) => Offered::Binding(target),
        };
        Arg { label: argument.label.as_ref(), value }
    }

    pub fn all(arguments: &'a [tree::Argument]) -> Vec<Arg<'a>> {
        arguments.iter().map(Arg::of).collect()
    }

    fn receiver(of: &'a tree::Expr) -> Arg<'a> {
        Arg { label: None, value: Offered::Value(of) }
    }

    pub fn place(&self) -> Place {
        let value = self.value.place();
        self.label.map_or(value, |label| label.place.to(value))
    }
}

pub struct Takes<'f> {
    pub name: &'f str,
    pub types: Rc<[Type]>,
    pub labelled: bool,
    pub by_name: bool,
    pub place: Option<Place>,
    needed: bool,
    binding: Binding,
    pub many: bool,
    may_miss: bool,
}

impl<'f> Takes<'f> {
    pub fn of(argument: &'static Argument) -> Takes<'static> {
        Takes {
            name: argument.name,
            types: argument.accepts(),
            labelled: argument.labelled,
            by_name: false,
            place: None,
            needed: argument.default == Default::Needed,
            binding: argument.binding,
            many: argument.many,
            may_miss: true,
        }
    }

    pub fn all(form: &Form) -> Vec<Takes<'static>> {
        form.arguments.iter().map(Takes::of).collect()
    }

    pub fn value(name: &'f str, ty: Type, needed: bool) -> Takes<'f> {
        let binding = Binding::Never;
        let needed = needed && ty != Type::Wrong;
        Takes {
            name,
            types: Rc::new([ty]),
            labelled: false,
            by_name: false,
            place: None,
            needed,
            binding,
            many: false,
            may_miss: true,
        }
    }

    pub fn named(name: &'f Name, ty: Type) -> Takes<'f> {
        Takes { place: Some(name.place), ..Takes::value(&name.text, ty, false).labelled() }
    }

    pub fn state(name: &'static str, first: &'static Argument) -> Takes<'static> {
        Takes { name, labelled: true, needed: false, ..Takes::of(first) }
    }

    pub fn labelled(self) -> Takes<'f> {
        Takes { labelled: true, ..self }
    }

    pub fn parameters(all: &'f [Taken]) -> Vec<Takes<'f>> {
        let of = |parameter: &'f Taken| {
            let binding = if parameter.binding { Binding::Always } else { Binding::Never };
            let is_optional = parameter.default.is_some();
            let may_miss = matches!(parameter.ty, Type::Optional(_));
            Takes {
                binding,
                may_miss,
                by_name: true,
                place: Some(parameter.name.place),
                ..Takes::value(&parameter.name.text, parameter.ty.clone(), !is_optional)
            }
        };
        all.iter().map(of).collect()
    }
}

pub struct Candidate<'f> {
    pub form: usize,
    pub takes: Vec<Takes<'f>>,
}

pub struct Matched {
    pub form: usize,
    pub ties: Ties,
    pub given: Vec<(usize, Value)>,
}

enum Shape {
    Fits(Vec<usize>),
    Odd { fitting: usize, why: Odd },
}

enum Callee {
    Local(LocalId),
    Meant(Meaning),
    BuiltIn(&'static Entry),
    Shape(&'static table::Shape),
    Wrong,
    Unknown,
}

enum Odd {
    NoLabel(usize),
    Twice(usize, usize),
    TooMany(usize),
    Missing(usize),
}

fn shaped(takes: &[Takes], args: &[Arg]) -> Shape {
    let mut at: Vec<Option<usize>> = vec![None; args.len()];
    let mut taken: Vec<Option<usize>> = vec![None; takes.len()];
    let mut fitting = 0;
    let odd = |fitting, why| Shape::Odd { fitting, why };
    for (i, arg) in args.iter().enumerate() {
        let Some(label) = arg.label else { continue };
        let named = takes.iter().position(|takes| takes.name == label.text);
        let Some(place) = named else { return odd(fitting, Odd::NoLabel(i)) };
        if let Some(first) = taken[place].filter(|_| !takes[place].many) {
            return odd(fitting, Odd::Twice(first, i));
        }
        taken[place] = Some(i);
        at[i] = Some(place);
        fitting += 1;
    }
    for (i, at) in at.iter_mut().enumerate().filter(|(_, at)| at.is_none()) {
        let free = (0..takes.len()).find(|place| !takes[*place].labelled && taken[*place].is_none());
        let many = || (0..takes.len()).find(|place| !takes[*place].labelled && takes[*place].many);
        let Some(place) = free.or_else(many) else { return odd(fitting, Odd::TooMany(i)) };
        taken[place] = Some(i);
        *at = Some(place);
        fitting += 1;
    }
    if let Some(missing) = (0..takes.len()).find(|place| takes[*place].needed && taken[*place].is_none()) {
        return odd(fitting, Odd::Missing(missing));
    }
    Shape::Fits(at.into_iter().flatten().collect())
}

fn partly(ties: &Ties, ty: &Type) -> Type {
    match ty {
        Type::Generic(_) => ties.filled(ty).unwrap_or(Type::Wrong),
        Type::List(of) => Type::list(partly(ties, of)),
        Type::Dictionary(of) => Type::dictionary(partly(ties, of)),
        Type::Optional(of) => Type::optional(partly(ties, of)),
        Type::BuiltInOf(name, of) => Type::BuiltInOf(name, Box::new(partly(ties, of))),
        Type::Function(from, to) => {
            Type::Function(from.iter().map(|ty| partly(ties, ty)).collect(), Box::new(partly(ties, to)))
        }
        plain => plain.clone(),
    }
}

pub fn chosen(ties: &mut Ties, ty: &Type, types: &[Type]) -> Option<Type> {
    let exact = types.iter().find(|wanted| ty.fits(wanted));
    exact.into_iter().chain(types).find_map(|wanted| {
        let mut next = ties.clone();
        next.fits(ty, wanted).then(|| {
            *ties = next;
            wanted.clone()
        })
    })
}

struct Typed {
    ties: Ties,
    wanted: Vec<Option<Type>>,
    odd: Option<usize>,
}

fn is_late(value: &Value) -> bool {
    matches!(value, Value::Expr(e) if is_zero(e))
}

fn typed(takes: &[Takes], at: &[usize], values: &[Option<Box<(Value, Type)>>], mut ties: Ties) -> Typed {
    let mut wanted = vec![None; at.len()];
    let mut odd = None;
    for late in [false, true] {
        for (i, place) in at.iter().enumerate() {
            let Some((value, ty)) = values[i].as_deref().filter(|(value, _)| is_late(value) == late) else { continue };
            let types = &takes[*place].types;
            let found = if late { zero(&mut ties, types) } else { chosen(&mut ties, ty, types) };
            let found = found.or_else(|| match value {
                Value::Expr(e) => {
                    let mut plain = types.iter().filter(|ty| ties.filled(ty).is_some());
                    plain.find(|ty| fitted(&mut e.clone(), &partly(&ties, ty))).cloned()
                }
                Value::Binding(_) => None,
            });
            if found.is_none() && odd.is_none_or(|first| i < first) {
                odd = Some(i);
            }
            wanted[i] = found;
        }
    }
    Typed { ties, wanted, odd }
}

fn zero(ties: &mut Ties, types: &[Type]) -> Option<Type> {
    let of = |ties: &Ties, wanted: &Type| ties.filled(wanted).unwrap_or(Type::Int).of_zero();
    types.iter().find_map(|wanted| {
        let mut next = ties.clone();
        next.fits(&of(ties, wanted), wanted).then(|| {
            *ties = next;
            wanted.clone()
        })
    })
}

type Values = Vec<Option<Box<(Value, Type)>>>;

struct Fitting<'f> {
    all: Vec<(Candidate<'f>, Vec<usize>)>,
    values: Values,
    ties: Ties,
}

impl Fitting<'_> {
    fn typed(&self, (candidate, at): &(Candidate, Vec<usize>)) -> Typed {
        typed(&candidate.takes, at, &self.values, self.ties.clone())
    }

    fn starts_with_zero(&self, lambda: usize) -> bool {
        let (candidate, at) = &self.all[0];
        let [Type::Function(_, result)] = &*candidate.takes[at[lambda]].types else { return false };
        let is_zero = |i: usize| self.values[i].as_deref().is_some_and(|(value, _)| is_late(value));
        matches!(**result, Type::Generic(_))
            && (0..at.len()).any(|i| *candidate.takes[at[i]].types == [(**result).clone()] && is_zero(i))
    }

    fn first_wanted(&self, i: usize) -> Option<Type> {
        let (candidate, at) = self.all.first()?;
        let first = &candidate.takes[at[i]].types;
        let is_one = first.len() == 1 && self.all.iter().all(|(one, at)| one.takes[at[i]].types == *first);
        first.first().filter(|_| is_one).map(|ty| partly(&self.ties, ty)).filter(|ty| *ty != Type::Wrong)
    }
}

fn fitting<'f>(
    candidates: Vec<Candidate<'f>>,
    args: &[Arg],
    ties: Ties,
) -> Result<Fitting<'f>, Option<(Odd, Candidate<'f>)>> {
    let mut all = Vec::new();
    let mut odd: Option<(usize, Odd, Candidate)> = None;
    for candidate in candidates {
        match shaped(&candidate.takes, args) {
            Shape::Fits(at) => all.push((candidate, at)),
            Shape::Odd { fitting, why } => {
                if odd.as_ref().is_none_or(|(best, ..)| fitting > *best) {
                    odd = Some((fitting, why, candidate));
                }
            }
        }
    }
    if all.is_empty() {
        return Err(odd.map(|(_, why, candidate)| (why, candidate)));
    }
    Ok(Fitting { all, values: Vec::with_capacity(args.len()), ties })
}

fn forms_of(entry: &'static Entry, is_at_once: bool) -> Vec<Candidate<'static>> {
    let is_right = |form: &Form| form.at_once == is_at_once;
    let forms = entry.forms.iter().enumerate().filter(|(_, form)| is_right(form));
    forms.map(|(form, of)| Candidate { form, takes: Takes::all(of) }).collect()
}

impl<'a> Checker<'a> {
    pub fn matched<'f>(
        &mut self,
        shown: &str,
        candidates: Vec<Candidate<'f>>,
        args: &[Arg<'a>],
        ties: Ties,
        place: Place,
    ) -> Option<Matched> {
        let matched = self.matched_or_told(shown, candidates, args, ties, place);
        if matched.is_none() && self.needs.is_empty() && !self.has_error() {
            self.no_type(place);
        }
        matched
    }

    pub fn no_type(&mut self, place: Place) {
        let help = "Give what goes in a `let` with its type first, such as `let list: [string] = []`";
        self.error(place, "Nothing says which type this has", help);
    }

    fn matched_or_told<'f>(
        &mut self,
        shown: &str,
        candidates: Vec<Candidate<'f>>,
        args: &[Arg<'a>],
        ties: Ties,
        place: Place,
    ) -> Option<Matched> {
        if self.ask.is_some() {
            self.asked_argument(&candidates, args, &ties);
        }
        let mut fitting = self.fitting_or_told(shown, candidates, args, ties, place)?;
        for (i, arg) in args.iter().enumerate() {
            let value = match arg.value {
                Offered::Binding(target) => Some(self.bound(target)?),
                Offered::Value(e) if is_open(e) => None,
                Offered::Value(e) => Some(self.typed_value(e, fitting.first_wanted(i))),
            };
            fitting.values.push(value);
        }
        self.narrow(&mut fitting, args);
        for is_lambda in [false, true] {
            for (i, arg) in args.iter().enumerate() {
                if let Some((e, wanted)) = self.second_look(&fitting, i, arg, is_lambda) {
                    let before = self.mistakes.len();
                    fitting.values[i] = Some(self.typed_value(e, wanted));
                    if is_lambda && fitting.starts_with_zero(i) {
                        self.told_start(before);
                    }
                }
            }
        }
        self.best(shown, *fitting, args)
    }

    fn fitting_or_told<'f>(
        &mut self,
        shown: &str,
        candidates: Vec<Candidate<'f>>,
        args: &[Arg<'a>],
        ties: Ties,
        place: Place,
    ) -> Option<Box<Fitting<'f>>> {
        match fitting(candidates, args, ties) {
            Ok(fitting) => Some(Box::new(fitting)),
            Err(odd) => {
                self.look_at(args);
                if let Some((why, candidate)) = odd {
                    self.odd_shape(shown, why, &candidate.takes, args, place);
                }
                None
            }
        }
    }

    fn told_start(&mut self, before: usize) {
        if let Some(last) = self.mistakes.get_mut(before..).and_then(|new| new.last_mut())
            && last.message == "This function has to give an int, not a number"
        {
            last.help = Some("Start with `0.0`, since `0` is an int".to_owned());
        }
    }

    fn bound(&mut self, target: &'a tree::Target) -> Option<Box<(Value, Type)>> {
        let (target, ty) = self.target(target)?;
        Some(Box::new((Value::Binding(target), ty)))
    }

    fn typed_value(&mut self, e: &'a tree::Expr, wanted: Option<Type>) -> Box<(Value, Type)> {
        let value = self.expr(e, wanted.as_ref());
        let ty = value.ty.clone();
        Box::new((Value::Expr(value), ty))
    }

    fn narrow(&self, fitting: &mut Fitting, args: &[Arg]) {
        let is_right = |one: &(Candidate, Vec<usize>)| {
            fitting.typed(one).odd.is_none()
                && args.iter().zip(&one.1).zip(&fitting.values).all(|((arg, place), value)| match arg.value {
                    Offered::Value(e) if value.is_none() => {
                        one.0.takes[*place].types.iter().any(|ty| self.could_be(e, ty))
                    }
                    _ => true,
                })
        };
        let right: Vec<bool> = fitting.all.iter().map(is_right).collect();
        if right.contains(&true) {
            let mut right = right.into_iter();
            fitting.all.retain(|_| right.next().unwrap_or(false));
            return;
        }
        let furthest = |one| fitting.typed(one).odd.unwrap_or(usize::MAX);
        let furthest: Vec<usize> = fitting.all.iter().map(furthest).collect();
        let best = furthest.iter().max().and_then(|best| furthest.iter().position(|one| one == best));
        fitting.all = vec![fitting.all.swap_remove(best.unwrap_or(0))];
    }

    fn second_look(
        &self,
        fitting: &Fitting,
        i: usize,
        arg: &Arg<'a>,
        is_lambda: bool,
    ) -> Option<(&'a tree::Expr, Option<Type>)> {
        let Offered::Value(e) = arg.value else { return None };
        let is_next = fitting.values[i].is_none() && matches!(e.kind, tree::ExprKind::Lambda { .. }) == is_lambda;
        is_next.then(|| (e, self.second_wanted(fitting, i, e)))
    }

    fn second_wanted(&self, fitting: &Fitting, i: usize, e: &tree::Expr) -> Option<Type> {
        let first = &fitting.all[0];
        let known = fitting.typed(first).ties;
        let types = &first.0.takes[first.1[i]].types;
        let mut could_be = types.iter().filter(|ty| self.could_be(e, ty));
        let wanted = could_be.next();
        let is_open_choice = could_be.next().is_some() && types.iter().all(|ty| matches!(ty, Type::BuiltIn(_)));
        if is_open_choice && !needs_type(e) {
            return None;
        }
        let likeliest = || types.iter().rev().max_by_key(|ty| (self.likeness(e, ty), self.choices(ty).len()));
        let wanted = wanted.or_else(likeliest);
        let mut wanted = wanted.map_or(Type::Wrong, |ty| match ty {
            Type::Generic(_) => known.filled(ty).unwrap_or_else(|| ty.clone()),
            _ => partly(&known, ty),
        });
        if let Type::Function(_, result) = &mut wanted
            && !fitting.all.iter().all(|(other, at)| other.takes[at[i]].types == *types)
        {
            **result = Type::Wrong;
        }
        Some(wanted)
    }

    fn best(&mut self, shown: &str, mut fitting: Fitting, args: &[Arg]) -> Option<Matched> {
        let tried: Vec<Typed> = fitting.all.iter().map(|one| fitting.typed(one)).collect();
        let index = tried.iter().position(|typed| typed.odd.is_none()).unwrap_or(0);
        let typed = tried.into_iter().nth(index)?;
        let (candidate, at) = fitting.all.swap_remove(index);
        let mut given = Vec::with_capacity(args.len());
        let mut is_whole = true;
        for (i, (value, wanted)) in fitting.values.into_iter().zip(typed.wanted).enumerate() {
            let (value, ty) = *value?;
            let takes = &candidate.takes[at[i]];
            let wanted = wanted.map(|wanted| partly(&typed.ties, &wanted));
            match self.given(shown, takes, value, &ty, wanted, &typed.ties, &args[i]) {
                Some(value) => given.push((at[i], value)),
                None => is_whole = false,
            }
        }
        given.sort_by_key(|(place, _)| *place);
        is_whole.then_some(Matched { form: candidate.form, ties: typed.ties, given })
    }

    #[allow(clippy::too_many_arguments)]
    fn given(
        &mut self,
        shown: &str,
        takes: &Takes,
        value: Value,
        ty: &Type,
        wanted: Option<Type>,
        ties: &Ties,
        arg: &Arg,
    ) -> Option<Value> {
        let place = arg.place();
        let what = if takes.labelled { quoted(takes.name) } else { shown.to_owned() };
        let told = |ty: &Type| ties.filled(ty).unwrap_or_else(|| ty.clone());
        let types = || takes.types.iter().map(told).collect::<Vec<_>>();
        match value {
            Value::Binding(target) => {
                let whole = arg.value.place();
                let name = self.written(whole).trim_start_matches('$');
                let start = whole.end - name.len() as u32;
                let may_be_nil = wanted.as_ref().is_some_and(|wanted| match *ty == *wanted {
                    true => !takes.may_miss,
                    false => *wanted == Type::optional(ty.clone()),
                });
                let is_missing = may_be_nil && matches!(target.steps.last(), Some(Step::Key(_)));
                if takes.binding == Binding::Never {
                    let message = format!("{what} takes a value, and not `${name}`");
                    self.error(place, message, format!("Write `{name}`, without the `$`"));
                    return None;
                }
                if *ty == Type::Wrong {
                    return None;
                }
                match wanted {
                    _ if is_missing => {
                        self.told_missing(Place { start, ..whole });
                        None
                    }
                    Some(wanted) if *ty == wanted || wanted == Type::Wrong => Some(Value::Binding(target)),
                    _ => {
                        let message = format!("{what} changes {}, and `${name}` is {}", self.told_types(&types()), {
                            self.told_type(ty)
                        });
                        self.fail(Mistake::error(place, message));
                        None
                    }
                }
            }
            Value::Expr(mut e) => {
                if takes.binding == Binding::Always {
                    let source = self.written(e.place).trim();
                    let help = format!("Write `${source}`, with a state that it can change");
                    self.error(e.place, format!("{what} takes a `$`, since it changes the value"), help);
                    return None;
                }
                let is_right = wanted.is_some_and(|wanted| fitted(&mut e, &wanted));
                if !is_right {
                    self.mismatch_in(shown, takes, &e, &types());
                    return None;
                }
                if !is_settled(&e.ty) && e.ty != Type::Nil {
                    if e.ty != Type::Wrong
                        && let Some(empty) = blank(&e)
                    {
                        let help = "Write a `let` with its type first, such as `let list: [string] = []`";
                        self.error(e.place, format!("`{empty}` doesn't say here which type it has"), help);
                    }
                    return None;
                }
                Some(Value::Expr(e))
            }
        }
    }

    fn mismatch_in(&mut self, shown: &str, takes: &Takes, e: &Expr, types: &[Type]) {
        let label = if takes.labelled || shown.is_empty() { quoted(takes.name) } else { shown.to_owned() };
        self.mismatch(&format!("{label} takes"), e, types);
    }

    pub fn look_at(&mut self, args: &[Arg<'a>]) -> bool {
        let mut is_first_wrong = false;
        for (i, arg) in args.iter().enumerate() {
            let is_wrong = match arg.value {
                Offered::Value(e) if !is_open(e) => self.expr(e, None).ty == Type::Wrong,
                Offered::Binding(target) => self.target(target).is_none(),
                _ => false,
            };
            is_first_wrong |= i == 0 && is_wrong;
        }
        is_first_wrong
    }

    fn could_be(&self, e: &tree::Expr, ty: &Type) -> bool {
        let wanted = ty.unwrapped();
        if matches!(wanted, Type::Generic(_) | Type::Wrong) {
            return true;
        }
        match &e.kind {
            tree::ExprKind::Dot(name) => self.has_choice(wanted, name),
            tree::ExprKind::Call { of, .. } => match &of.kind {
                tree::ExprKind::Dot(name) => self.has_choice(wanted, name),
                _ => true,
            },
            tree::ExprKind::Lambda { names, .. } => {
                matches!(wanted, Type::Function(from, _) if names.len() <= from.len())
            }
            tree::ExprKind::Nil => matches!(ty, Type::Optional(_)),
            tree::ExprKind::List(all) => match wanted {
                Type::List(of) => all.iter().all(|e| !is_open(e) || self.could_be(e, of)),
                _ => false,
            },
            tree::ExprKind::Dictionary(all) => match wanted {
                Type::Dictionary(of) => all.iter().all(|(_, e)| !is_open(e) || self.could_be(e, of)),
                _ => false,
            },
            tree::ExprKind::Choose { then, otherwise, .. } => {
                [then, otherwise].into_iter().all(|e| !is_open(e) || self.could_be(e, ty))
            }
            tree::ExprKind::Switch(switch) => bodies(switch).all(|e| !is_open(e) || self.could_be(e, ty)),
            _ => true,
        }
    }

    fn likeness(&self, e: &tree::Expr, ty: &Type) -> (usize, usize) {
        let dots = dots_of(e);
        let near = |name: &str| closest(name, self.choices(ty)).is_some();
        let fit = dots.iter().filter(|(name, _)| self.has_choice(ty, name)).count();
        (fit, dots.iter().filter(|(name, _)| near(name)).count())
    }

    pub fn is_likelier(&self, arg: &Arg, ty: &Type, other: &Type) -> bool {
        matches!(arg.value, Offered::Value(e) if self.likeness(e, ty) > self.likeness(e, other))
    }

    pub fn may_be(&self, arg: &Arg, ty: &Type) -> bool {
        matches!(arg.value, Offered::Value(e) if self.could_be(e, ty))
    }

    fn odd_shape(&mut self, shown: &str, why: Odd, takes: &[Takes], args: &[Arg<'a>], place: Place) {
        match why {
            Odd::NoLabel(i) => self.no_label(shown, takes, args, i),
            Odd::Twice(first, i) => {
                let label = args[i].label.map_or("", |label| &label.text);
                let twice = Mistake::error(args[i].place(), format!("`{label}:` is given twice"));
                self.fail(twice.help("Leave one out").note(args[first].place(), "It is given here first"));
            }
            Odd::TooMany(i) => {
                let free: Vec<&str> = takes.iter().filter(|takes| takes.labelled).map(|takes| takes.name).collect();
                let source = match args[i].value {
                    Offered::Value(e) => self.written(e.place).trim(),
                    Offered::Binding(target) => self.written(target.place).trim(),
                };
                let before = args[..i].iter().map(|arg| arg.value).collect::<Vec<_>>();
                let is_binding = matches!(args[i].value, Offered::Binding(_));
                let is_first = is_binding && takes.first().is_some_and(|takes| takes.binding != Binding::Never);
                let takes_binding =
                    |name: &str| takes.iter().any(|one| one.name == name && one.binding != Binding::Never);
                let is_odd = is_binding && !free.iter().any(|name| takes_binding(name));
                let is_odd = is_odd && !is_first;
                let fits = matches!(args[i].value, Offered::Binding(target) if self.could_go(target, takes));
                if is_odd && !fits {
                    let message = format!("{shown} takes no `{source}`");
                    return self.error(args[i].place(), message, "Leave it out");
                }
                let source = if is_odd { source.trim_start_matches('$') } else { source };
                let (message, help) = if let ([Offered::Value(value)], true) = (before.as_slice(), is_first) {
                    let is_text = matches!(value.kind, tree::ExprKind::Text(_) | tree::ExprKind::Raw(_));
                    let label = takes.iter().find(|one| one.labelled && is_text && one.types.contains(&Type::String));
                    let value = self.written(value.place).trim();
                    let help = match label {
                        Some(Takes { name, .. }) => {
                            format!("Write `{}({source}, {name}: {value})`", shown.trim_matches('`'))
                        }
                        None => "Put it first".to_owned(),
                    };
                    (format!("{shown} takes `{source}` first"), help)
                } else if let Some(first) = free.first() {
                    let help = if free.len() == 1 && source.len() < 40 {
                        format!("Write `{first}: {source}`")
                    } else {
                        format!("There is {}", listed(free.iter().copied()))
                    };
                    (format!("{shown} takes this value with its label"), help)
                } else if takes.is_empty() {
                    (format!("{shown} takes nothing"), "Leave it out".to_owned())
                } else {
                    let count = takes.len();
                    let values = if count == 1 { "one value".to_owned() } else { format!("{count} values") };
                    (format!("{shown} takes {values}, and this is one more"), "Leave it out".to_owned())
                };
                self.error(args[i].place(), message, help);
            }
            Odd::Missing(missing) => {
                let takes = &takes[missing];
                let name = if takes.labelled { format!("`{}:`", takes.name) } else { quoted(takes.name) };
                let help = if shown == "`.animation`" && takes.name == "for" {
                    "Write what moves: `.color` or `.all`".to_owned()
                } else if takes.binding == Binding::Always {
                    "Give it a state with its `$`, such as `$name`".to_owned()
                } else {
                    format!("It is {}", self.told_types(&takes.types))
                };
                self.error(place, format!("{shown} needs {name}"), help);
            }
        }
    }

    fn could_go(&self, target: &tree::Target, takes: &[Takes]) -> bool {
        let Some(local) = self.names.get(&target.name.text).filter(|_| target.steps.is_empty()) else { return false };
        let ty = &self.of_local(local).ty;
        takes.iter().any(|takes| takes.labelled && takes.types.iter().any(|wanted| ty.fits(wanted)))
    }

    fn no_label(&mut self, shown: &str, takes: &[Takes], args: &[Arg<'a>], i: usize) {
        let Some(label) = args[i].label else { return };
        let source = match args[i].value {
            Offered::Value(e) => self.written(e.place).trim(),
            Offered::Binding(target) => self.written(target.place).trim(),
        };
        let plain = shown.trim_matches('`');
        let guess = guessed(Part::Label, &label.text);
        let one = |name: &str| takes.iter().find(|takes| takes.name == name.trim_end_matches(':'));
        let is_value = matches!(args[i].value, Offered::Value(_));
        let instead = |name: &str| {
            let label = name.trim_end_matches(':');
            match one(name) {
                Some(takes) if is_value && !takes.types.iter().any(|ty| self.may_be(&args[i], ty)) => {
                    format!("Write `{label}:`, which takes {}", self.told_types(&takes.types))
                }
                _ => format!("Write `{label}: {source}`"),
            }
        };
        let known = || takes.iter().map(|takes| takes.name);
        let help = if plain == ".animation" && label.text == "value" {
            "`for:` says what moves, such as `for: .color`, and not what caused it".to_owned()
        } else if guess.is_some_and(|guess| guess.starts_with('$'))
            && takes.first().is_some_and(|takes| takes.binding != Binding::Never)
        {
            let sign = if source.starts_with('$') { "" } else { "$" };
            format!("Write `{plain}({sign}{source})`")
        } else if let Some(guess) = guess.filter(|guess| one(guess).is_some()) {
            instead(guess)
        } else if let Some(near) = closest(&label.text, known()) {
            instead(near)
        } else if known().next().is_none() {
            "It takes nothing".to_owned()
        } else {
            let labels: Vec<String> = known().map(|name| format!("{name}:")).collect();
            format!("It has {}", listed(labels.iter().map(String::as_str)))
        };
        self.error(label.place, format!("{shown} has no `{}:`", label.text), help);
    }

    pub fn call(
        &mut self,
        of: &'a tree::Expr,
        arguments: &'a [tree::Argument],
        wanted: Option<&Type>,
        stands: Stands,
        place: Place,
    ) -> Expr {
        self.sides = None;
        match &of.kind {
            tree::ExprKind::Dot(name) => self.dot(name, Some(arguments), wanted, place),
            tree::ExprKind::Name(name) => {
                let name_place = of.place;
                self.asked_function(name_place, stands.into());
                self.named(name, name_place, Arg::all(arguments), stands, place)
            }
            tree::ExprKind::Member { of, name, .. } if self.asked_member(of, name, stands.into()) => wrong(place),
            tree::ExprKind::Member { of, name, optional } => match self.path(of) {
                Some(path) => self.in_path(path, of, name, Arg::all(arguments), stands, place),
                None if *optional => self.no_optional_call(of, place),
                None => {
                    if self.told_hidden_function(of, &name.text, stands) {
                        self.look_at(&Arg::all(arguments));
                        return wrong(place);
                    }
                    let args = std::iter::once(Arg::receiver(of)).chain(arguments.iter().map(Arg::of)).collect();
                    self.named(&name.text, name.place, args, stands, place)
                }
            },
            _ => {
                let callee = self.expr(of, None);
                if callee.ty != Type::Wrong {
                    let help = "Give it a name with `let` first";
                    self.error(of.place, "Only a function with a name can be called", help);
                }
                wrong(place)
            }
        }
    }

    fn no_optional_call(&mut self, of: &tree::Expr, place: Place) -> Expr {
        let help = format!("Take {} with `if let` first", quoted(self.written(of.place).trim()));
        self.error(place, "Only a field can stand after `?.`", help);
        wrong(place)
    }

    pub fn named(
        &mut self,
        name: &'a str,
        name_place: Place,
        args: Vec<Arg<'a>>,
        stands: Stands,
        place: Place,
    ) -> Expr {
        match self.callee(name) {
            Callee::Local(id) => self.call_local(id, name, args, place),
            Callee::Meant(Meaning::Function(id)) => self.call_function(id, args, stands, place),
            Callee::Meant(meaning) => self.call_meant(meaning, name, name_place, args, stands, place),
            Callee::BuiltIn(entry) => self.call_built_in(entry, args, stands, place),
            Callee::Shape(shape) => self.call_shape(shape, args, place),
            Callee::Wrong => {
                self.look_at(&args);
                wrong(place)
            }
            Callee::Unknown => {
                let is_first_wrong = self.look_at(&args);
                let is_after = args.first().is_some_and(|first| first.place().start < name_place.start);
                if !(is_after && is_first_wrong) {
                    self.no_function(name, name_place);
                }
                wrong(place)
            }
        }
    }

    fn callee(&mut self, name: &str) -> Callee {
        if let Some(id) = self.names.get(name).filter(|id| !self.is_beside_a_function(*id, name)) {
            if let Some(item) = self.pending.get(&id).copied() {
                self.need(item);
            }
            match self.of_local(id).ty {
                Type::Function(..) => return Callee::Local(id),
                Type::Wrong => return Callee::Wrong,
                _ => {}
            }
        }
        if let Some(function) = self.names.functions.get(name).copied() {
            return Callee::Meant(Meaning::Function(function));
        }
        if self.names.behind.contains(name) {
            return Callee::Wrong;
        }
        let built_in = table::function(name);
        let meaning = self.world.meaning(self.file, name);
        let is_value = matches!(meaning, Some(Meaning::Constant(_)));
        if let Some(meaning) = meaning.filter(|_| !(is_value && built_in.is_some())) {
            return Callee::Meant(meaning);
        }
        let shape = || table::shape(name).map(Callee::Shape);
        built_in.map(Callee::BuiltIn).or_else(shape).unwrap_or(Callee::Unknown)
    }

    fn is_beside_a_function(&self, id: LocalId, name: &str) -> bool {
        let Some(Item::Member(component, member)) = self.pending.get(&id).copied() else { return false };
        if let Member::Let(one) = &self.world.components[component].tree.members[member]
            && self.may_be_function(component, &one.value)
        {
            return false;
        }
        let meaning = self.world.meaning(self.file, name);
        self.names.functions.contains_key(name)
            || table::function(name).is_some()
            || matches!(meaning, Some(Meaning::Function(_) | Meaning::Extern(_)))
    }

    fn may_be_function(&self, component: usize, value: &tree::Expr) -> bool {
        let members = &self.world.components[component].tree.members;
        let mut seen = HashSet::new();
        let mut open = vec![value];
        while let Some(e) = open.pop() {
            match &e.kind {
                tree::ExprKind::Lambda { .. } => return true,
                tree::ExprKind::Name(name) if seen.insert(name) => {
                    let known = members.iter().enumerate().find_map(|(i, member)| match member {
                        Member::Let(one) if one.name.text == *name => Some((i, one)),
                        _ => None,
                    });
                    match known {
                        Some((_, one)) if one.ty.is_none() => open.push(&one.value),
                        Some((i, _)) => {
                            let ty = self.members[component].of[i].map(|id| &self.of_local(id).ty);
                            if ty.is_some_and(holds_function) {
                                return true;
                            }
                        }
                        None => {}
                    }
                }
                tree::ExprKind::Choose { then: a, otherwise: b, .. }
                | tree::ExprKind::Binary(BinaryOp::Coalesce, a, b) => open.extend([&**a, &**b]),
                tree::ExprKind::Switch(switch) => open.extend(bodies(switch)),
                tree::ExprKind::Index { of, .. } => open.push(of),
                tree::ExprKind::List(all) => open.extend(all),
                tree::ExprKind::Call { of, arguments } => {
                    if let tree::ExprKind::Member { of, .. } = &of.kind {
                        open.push(of);
                    }
                    open.extend(arguments.iter().filter_map(|argument| match &argument.value {
                        ArgumentValue::Value(e) if !matches!(e.kind, tree::ExprKind::Lambda { .. }) => Some(e),
                        _ => None,
                    }));
                }
                _ => {}
            }
        }
        false
    }

    fn hidden_function(&self, of: &tree::Expr, name: &str, stands: Stands) -> Option<(String, Place)> {
        let tree::ExprKind::Name(space) = &of.kind else { return None };
        let meaning = self.world.meaning(self.file, space);
        let place = match (self.names.get(space), meaning) {
            (Some(local), _) => self.of_local(local).place,
            (None, Some(Meaning::Constant(id))) => self.world.constants[id].name.place,
            _ => return None,
        };
        let is_in_library = match meaning {
            Some(Meaning::Library(library)) => self.world.libraries[library].contains_key(name),
            _ => false,
        };
        let path = format!("{space}.{name}");
        let is_hidden = is_in_library || table::function(&path).is_some();
        let is_another = self.names.functions.contains_key(name)
            || table::function(name).is_some()
            || self.world.meaning(self.file, name).is_some();
        (is_hidden && (stands == Stands::AfterFrom || !is_another)).then_some((path, place))
    }

    fn told_hidden_function(&mut self, of: &tree::Expr, name: &str, stands: Stands) -> bool {
        let Some((path, declared)) = self.hidden_function(of, name, stands) else { return false };
        let space = quoted(self.written(of.place).trim());
        let message = format!("This {space} hides `{path}`");
        let mistake = Mistake::error(of.place, message).help("Give it another name");
        self.stranger(&format!("{space} hides"), mistake.note(declared, "It is declared here"));
        true
    }

    fn no_function(&mut self, name: &str, name_place: Place) {
        let (message, help) = match name {
            "once" => {
                let message = "`once` stands only around the first value of a state";
                (message, "Write `state name = once(…)`".to_owned())
            }
            "all" | "race" => ("This waits for answers", format!("Write `await {name}(…)`")),
            _ if self.names.get(name).is_some() => {
                let ty = self.names.get(name).map_or(Type::Wrong, |id| self.of_local(id).ty.clone());
                let message = format!("{} is no function, but {}", quoted(name), self.told_type(&ty));
                self.fail(Mistake::error(name_place, message));
                return;
            }
            _ => {
                let near = self.near_function(name);
                self.unknown(name_place, Part::Name, name, near);
                return;
            }
        };
        self.error(name_place, message, help);
    }

    fn in_path(
        &mut self,
        path: Path,
        of: &'a tree::Expr,
        name: &'a Name,
        args: Vec<Arg<'a>>,
        stands: Stands,
        place: Place,
    ) -> Expr {
        match path {
            Path::Space(space) => {
                let path = format!("{space}.{}", name.text);
                if let Some(entry) = table::function(&path) {
                    return self.call_built_in(entry, args, stands, place);
                }
                self.look_at(&args);
                self.no_member(space, &path, name)
            }
            Path::Meant(Meaning::File(file)) => match self.world.inside(file, &name.text) {
                Some(meaning) => self.call_meant(meaning, &name.text, name.place, args, stands, place),
                None => {
                    self.look_at(&args);
                    self.not_in_file(file, of, name)
                }
            },
            Path::Meant(Meaning::Library(library)) => {
                match self.world.libraries[library].get(name.text.as_str()).copied() {
                    Some(meaning) => self.call_meant(meaning, &name.text, name.place, args, stands, place),
                    None => {
                        self.look_at(&args);
                        self.not_in_library(library, of, name)
                    }
                }
            }
            Path::Meant(Meaning::Refused) => wrong(place),
            Path::Meant(Meaning::Constant(_)) => {
                if self.told_hidden_function(of, &name.text, stands) {
                    self.look_at(&args);
                    return wrong(place);
                }
                let args = std::iter::once(Arg::receiver(of)).chain(args).collect();
                self.named(&name.text, name.place, args, stands, place)
            }
            Path::Meant(meaning) => {
                self.look_at(&args);
                let source = self.written(of.place).trim();
                self.meant(meaning, source, of.place);
                wrong(place)
            }
        }
    }

    fn call_meant(
        &mut self,
        meaning: Meaning,
        name: &'a str,
        name_place: Place,
        args: Vec<Arg<'a>>,
        stands: Stands,
        place: Place,
    ) -> Expr {
        match meaning {
            Meaning::Function(id) => self.call_function(id, args, stands, place),
            Meaning::Extern(id) => self.call_extern(id, args, stands, place),
            Meaning::Type(id) if matches!(self.world.types[id].shape, TypeShape::Record(_)) => {
                self.record(id, args, place)
            }
            _ => {
                self.look_at(&args);
                self.not_called(meaning, name, name_place, place)
            }
        }
    }

    fn not_called(&mut self, meaning: Meaning, name: &'a str, name_place: Place, place: Place) -> Expr {
        match meaning {
            Meaning::Refused => wrong(place),
            Meaning::Constant(id) => {
                let value = self.meant(meaning, name, name_place);
                if value.ty != Type::Wrong {
                    let name = &self.world.constants[id].name.text;
                    let message = format!("{} is no function, but {}", quoted(name), self.told_type(&value.ty));
                    self.fail(Mistake::error(name_place, message));
                }
                wrong(place)
            }
            _ => self.meant(meaning, name, name_place),
        }
    }

    fn call_local(&mut self, id: LocalId, name: &'a str, args: Vec<Arg<'a>>, place: Place) -> Expr {
        let Type::Function(from, to) = self.of_local(id).ty.clone() else { return wrong(place) };
        let takes = from.iter().map(|ty| Takes::value("", ty.clone(), true)).collect();
        let shown = quoted(name);
        let count = from.len();
        if args.len() != count || args.iter().any(|arg| arg.label.is_some()) {
            self.look_at(&args);
            let message = format!("{shown} takes {}, without a label", super::expr::counted(count));
            self.fail(Mistake::error(place, message));
            return wrong(place);
        }
        let Some(matched) = self.matched(&shown, vec![Candidate { form: 0, takes }], &args, Ties::default(), place)
        else {
            return Expr { ty: Type::Wrong, ..wrong(place) };
        };
        let given = self.by_place(matched.given, count);
        Expr { kind: ExprKind::Call { what: Called::Local(id), given }, ty: *to, place }
    }

    pub fn by_place(&mut self, given: Vec<(usize, Value)>, count: usize) -> Vec<Option<Expr>> {
        let mut all: Vec<Option<Expr>> = (0..count).map(|_| None).collect();
        for (place, value) in given {
            if let Value::Expr(e) = value {
                all[place] = Some(e);
            }
        }
        all
    }

    pub fn call_function(&mut self, id: usize, args: Vec<Arg<'a>>, stands: Stands, place: Place) -> Expr {
        let item = &self.world.functions[id];
        let name = &item.tree.name.text;
        let shown = quoted(name);
        let result = self.result_of(id);
        let candidate = Candidate { form: 0, takes: Takes::parameters(&item.parameters) };
        let written = self.written_call(name, &args, place);
        let matched = self.matched(&shown, vec![candidate], &args, Ties::default(), place);
        self.made_call(id, matched, &result, stands, (place, &written))
    }

    fn written_call(&self, name: &str, args: &[Arg<'a>], place: Place) -> String {
        let written = self.written(place);
        let is_receiver = |arg: &Arg| {
            let before = self.written(Place { end: arg.place().start, ..place });
            before.chars().all(|c| c == '(' || c.is_whitespace())
        };
        match args {
            [first] if is_receiver(first) => format!("{name}({})", self.written(first.place()).trim()),
            [first, ..] if is_receiver(first) => format!("{name}({}, …)", self.written(first.place()).trim()),
            _ => format!("{}(…)", written.split('(').next().unwrap_or(name).trim()),
        }
    }

    fn made_call(
        &mut self,
        id: usize,
        matched: Option<Matched>,
        result: &Type,
        stands: Stands,
        (place, written): (Place, &str),
    ) -> Expr {
        let item = &self.world.functions[id];
        let name = &item.tree.name.text;
        let shown = quoted(name);
        let is_used = item.is_value || item.is_answered() && self.acts == Acts::Yes;
        if item.needs_await() && matches!(stands, Stands::Alone | Stands::InAnExpression) {
            let help = self.way_to_wait(written, stands);
            self.error(place, format!("{shown} gives its answer later"), help);
            return wrong(place);
        }
        if !item.is_value
            && item.is_answered()
            && stands == Stands::InAnExpression
            && self.acts == Acts::OutsideTheFunction
        {
            let message = format!("A function with `=>` can't call {shown}, which is an action");
            self.error(place, message, "Write a `for` that calls it");
        } else if !is_used && stands == Stands::InAnExpression {
            let mistake = Mistake::error(place, format!("{shown} is an action, and no value"));
            let gives = item.result.is_some() || gives_a_value(&item.tree.body);
            let mistake = if !gives {
                mistake.help("Write it on a line of its own")
            } else if item.is_answered() && self.acts == Acts::InItsCaller {
                mistake.help("Call it in the action, and hand its value to this function")
            } else {
                match made_an_action(item.tree, |place| self.written(place)) {
                    Some((at, help)) => mistake.help(help).note(at, "This makes it an action"),
                    None => mistake.help(ONLY_LETS),
                }
            };
            self.fail(mistake);
            return wrong(place);
        }
        let Some(matched) = matched else { return wrong(place) };
        let ty = self.given_back(result, &matched.ties, item.is_value, place);
        let given = self.by_place(matched.given, item.parameters.len());
        Expr { kind: ExprKind::Call { what: Called::Function(FunctionId(id as u32)), given }, ty, place }
    }

    pub fn given_back(&mut self, result: &Type, ties: &Ties, is_value: bool, place: Place) -> Type {
        if !is_value || *result == Type::Wrong {
            return ties.filled(result).unwrap_or_else(|| result.clone());
        }
        let ty = partly(ties, result);
        if !is_settled(&ty) {
            let message = "Nothing says which type this gives";
            self.error(place, message, "Write a `let` with the type of what goes in first");
            return Type::Wrong;
        }
        ty
    }

    fn call_extern(&mut self, id: usize, args: Vec<Arg<'a>>, stands: Stands, place: Place) -> Expr {
        let entry = &self.world.externs[id];
        let path = extern_path(entry.library, &entry.name.text);
        let shown = quoted(&path);
        let candidate = Candidate { form: 0, takes: Takes::parameters(&entry.parameters) };
        let written = self.written_call(&entry.name.text, &args, place);
        let matched = self.matched(&shown, vec![candidate], &args, Ties::default(), place);
        self.made_extern_call(id, matched, stands, (place, &written))
    }

    fn made_extern_call(
        &mut self,
        id: usize,
        matched: Option<Matched>,
        stands: Stands,
        (place, written): (Place, &str),
    ) -> Expr {
        let entry = &self.world.externs[id];
        let is_right = match stands {
            Stands::InAnExpression => entry.kind == CodeKind::Function,
            Stands::Alone => matches!(entry.kind, CodeKind::Action | CodeKind::Function),
            Stands::AfterFrom => entry.kind == CodeKind::Source,
            Stands::AfterAwait => entry.kind == CodeKind::Async,
        };
        if !is_right {
            let path = extern_path(entry.library, &entry.name.text);
            let (message, help) = self.misplaced(&path, written, entry.kind, stands);
            self.error(place, message, help);
            return wrong(place);
        }
        let Some(matched) = matched else { return wrong(place) };
        let given = self.by_place(matched.given, entry.parameters.len());
        let ty = entry.result.clone().unwrap_or(Type::Nil);
        Expr { kind: ExprKind::Call { what: Called::Extern(ExternId(id as u32)), given }, ty, place }
    }

    fn way_to_wait(&self, written: &str, stands: Stands) -> String {
        match (stands, self.acts) {
            (Stands::Alone, _) => format!("Write `await {written}`"),
            (_, Acts::Yes) => format!("Write `let answer = await {written}` first"),
            (_, Acts::OutsideTheFunction) => format!("Write a `for`, with `let answer = await {written}` in it"),
            (_, Acts::InItsCaller) => {
                format!("Write `let answer = await {written}` in the block of an `async func`, and use `answer`")
            }
            (_, Acts::No) => format!("Write `let answer = await {written}` in an action, and use `answer`"),
        }
    }

    fn misplaced(&self, path: &str, written: &str, kind: CodeKind, stands: Stands) -> (String, String) {
        let shown = quoted(path);
        match (kind, stands) {
            (CodeKind::Async, _) => (format!("{shown} gives its answer later"), self.way_to_wait(written, stands)),
            (CodeKind::Source, _) => {
                let help = format!("Write `state name = … from {written}`, and use `name`");
                (format!("{shown} is a source, and stands after `from`"), help)
            }
            (CodeKind::Action, _) => {
                (format!("{shown} is an action, and no value"), "Write it on a line of its own".to_owned())
            }
            (CodeKind::Modifier, _) => {
                (format!("{shown} is a modifier"), format!("Write it after a view: `.{path}(…)`"))
            }
            (_, Stands::AfterFrom) => {
                (format!("{shown} is no source"), "Write `let` for a value that is worked out".to_owned())
            }
            _ => (format!("{shown} can't stand here"), "It isn't a value".to_owned()),
        }
    }

    pub fn call_built_in(&mut self, entry: &'static Entry, args: Vec<Arg<'a>>, stands: Stands, place: Place) -> Expr {
        let shown = quoted(entry.name);
        self.asked_text(entry.name, &args);
        let is_at_once = stands != Stands::AfterFrom && args.is_empty() && entry.forms.iter().any(|form| form.at_once);
        let is_right = match stands {
            _ if is_at_once => self.runs_once,
            Stands::InAnExpression => entry.kind == Kind::Function,
            Stands::Alone => matches!(entry.kind, Kind::Action | Kind::Function),
            Stands::AfterFrom => entry.kind == Kind::Source,
            Stands::AfterAwait => entry.kind == Kind::Async,
        };
        if !is_right {
            self.look_at(&args);
            if is_at_once {
                let help = "Write `state now = time.now() from time.now(every: 60)` and read `now` here";
                self.error(place, format!("`{}()` is asked only once, so this would never change", entry.name), help);
                return wrong(place);
            }
            return self.misplaced_built_in(entry, stands, place);
        }
        let before = self.mistakes.len();
        let matched = self.matched(&shown, forms_of(entry, is_at_once), &args, Ties::default(), place);
        if entry.name == "scroll.to" {
            self.told_row(before, &args, matched.as_ref());
        }
        match matched {
            Some(matched) => self.made_built_in_call(entry, matched, place),
            None => wrong(place),
        }
    }

    fn told_row(&mut self, before: usize, args: &[Arg], matched: Option<&Matched>) {
        let row = args.iter().find(|arg| arg.label.is_some_and(|label| label.text == "row"));
        let Some(place) = row.map(|arg| arg.value.place()) else { return };
        let of_row = matched.filter(|matched| matched.form == SCROLL_TO_ROW);
        if let Some((_, Value::Expr(row))) = of_row.and_then(|matched| matched.given.iter().find(|(at, _)| *at == 1))
            && self.mistakes.len() == before
            && !self.is_key(row.ty.unwrapped())
        {
            let message = format!("A key is a text, a number or a case of an enum, not {}", self.told_type(&row.ty));
            self.error(place, message, "Write what stands after `key` in the `for` of the rows");
        }
        for at in before..self.mistakes.len() {
            let mistake = &self.mistakes[at];
            let starts = ["Nothing says of which type", "A case of"];
            if !contains(place, mistake.place) || !starts.iter().any(|start| mistake.message.starts_with(start)) {
                continue;
            }
            let (of, name) = self.written(mistake.place).split_once('.').unwrap_or_default();
            let of = if of.is_empty() { self.enum_with(name) } else { Some(of) };
            let help = match of {
                Some(of) => {
                    format!("Give it a name with its type first, `let there: {of} = .{name}`, and write `row: there`")
                }
                None => "Give it a name with its type first, in a `let`, and write that name here".to_owned(),
            };
            self.mistakes[at].help = Some(help);
        }
    }

    fn misplaced_built_in(&mut self, entry: &Entry, stands: Stands, place: Place) -> Expr {
        let kind = match entry.kind {
            Kind::Async => CodeKind::Async,
            Kind::Source => CodeKind::Source,
            Kind::Action => CodeKind::Action,
            _ => CodeKind::Function,
        };
        let (message, help) = self.misplaced(entry.name, &format!("{}(…)", entry.name), kind, stands);
        self.error(place, message, help);
        wrong(place)
    }

    fn made_built_in_call(&mut self, entry: &'static Entry, matched: Matched, place: Place) -> Expr {
        let form = &entry.forms[matched.form];
        let mut given: Vec<Option<Expr>> = Vec::with_capacity(form.arguments.len());
        for (at, value) in matched.given {
            given.resize_with(given.len().max(at), || None);
            if let Value::Expr(e) = value {
                given.push(Some(e));
            }
        }
        let ty = match table::types(form.result).first() {
            Some(result) => self.given_back(result, &matched.ties, true, place),
            None => Type::Nil,
        };
        if entry.name == "l10n" {
            self.app_text(given.first().and_then(Option::as_ref));
        }
        let what = Called::BuiltIn { name: entry.name, form: matched.form };
        Expr { kind: ExprKind::Call { what, given }, ty, place }
    }

    fn app_text(&mut self, key: Option<&Expr>) {
        let Some(Expr { kind: ExprKind::Text(key), place, .. }) = key else { return };
        if self.world.has_app_name(self.file, AppName::String, key) {
            return;
        }
        let known = self.world.app_names(self.file, AppName::String);
        if known.is_empty() {
            return;
        }
        let help = match closest(key, known) {
            Some(near) => format!("Write `\"{near}\"`"),
            None => format!("Write `extern string {key}`, if the app has it"),
        };
        self.stranger(
            &format!("string {key}"),
            Mistake::error(*place, format!("There is no string `{key}`")).help(help),
        );
    }

    fn call_shape(&mut self, shape: &'static table::Shape, args: Vec<Arg<'a>>, place: Place) -> Expr {
        let shown = quoted(shape.name);
        let fields = shape.fields();
        let ty = Type::named(shape.name);
        let (Some(ty), false) = (ty, fields.is_empty()) else {
            self.look_at(&args);
            let known = shape.choices().iter().map(|choice| choice.name);
            let help = has_or("Write one of its names with a dot:", known, ONLY_THE_LANGUAGE);
            self.error(place, format!("{shown} can't be made like this"), help);
            return wrong(place);
        };
        let form = Form { on: &[], arguments: fields, block: None, result: "", at_once: false };
        match self.make(&shown, &form, args, place) {
            Some(given) => Expr { kind: ExprKind::Make { choice: None, given }, ty, place },
            None => wrong(place),
        }
    }

    pub fn make(&mut self, shown: &str, form: &Form, args: Vec<Arg<'a>>, place: Place) -> Option<Vec<Given>> {
        let takes = Takes::all(form);
        let matched = self.matched(shown, vec![Candidate { form: 0, takes }], &args, Ties::default(), place)?;
        Some(with_their_names(form, matched.given))
    }

    fn record(&mut self, id: usize, args: Vec<Arg<'a>>, place: Place) -> Expr {
        let item = &self.world.types[id];
        if item.is_refused {
            self.look_at(&args);
            return wrong(place);
        }
        let TypeShape::Record(fields) = &item.shape else { return wrong(place) };
        let shown = quoted(&item.name.text);
        let mut takes = Takes::parameters(fields);
        for (takes, field) in takes.iter_mut().zip(fields) {
            takes.needed &= !matches!(field.ty, Type::Optional(_));
        }
        let candidate = Candidate { form: 0, takes };
        let Some(matched) = self.matched(&shown, vec![candidate], &args, Ties::default(), place) else {
            return Expr { ty: self.world.declared(id), ..wrong(place) };
        };
        self.made_record(id, matched, place)
    }

    fn made_record(&mut self, id: usize, matched: Matched, place: Place) -> Expr {
        let item = &self.world.types[id];
        let TypeShape::Record(fields) = &item.shape else { return wrong(place) };
        let given = self.by_place(matched.given, fields.len());
        let mut values = Vec::with_capacity(fields.len());
        let mut is_whole = true;
        for (i, value) in given.into_iter().enumerate() {
            values.push(match (value, &self.defaults[id][i], fields[i].default) {
                (Some(value), _, _) => value,
                (None, Some(default), _) => {
                    let mut value = default.clone();
                    self.fresh(&mut value);
                    value
                }
                (None, None, None) => Expr { kind: ExprKind::Nil, ty: Type::Nil, place: item.place },
                (None, None, Some(_)) => {
                    self.need(Item::Default(id, i));
                    is_whole = false;
                    wrong(place)
                }
            });
        }
        let ty = self.world.declared(id);
        if !is_whole {
            return Expr { ty, ..wrong(place) };
        }
        Expr { kind: ExprKind::Record(values), ty, place }
    }

    pub fn fresh(&mut self, value: &mut Expr) {
        let mut ids: Vec<(LocalId, LocalId)> = Vec::new();
        let locals = &mut self.locals;
        Walk(&mut |id| match id {
            Id::Named(id) => {
                let new = LocalId(locals.len() as u32);
                locals.push(locals[id.0 as usize].clone());
                ids.push((*id, new));
                *id = new;
            }
            Id::Local(id) => {
                if let Some((_, new)) = ids.iter().find(|(old, _)| *old == *id) {
                    *id = *new;
                }
            }
            _ => {}
        })
        .expr(value);
    }
}

pub fn extern_path(library: Option<&str>, name: &str) -> String {
    library.map_or_else(|| name.to_owned(), |library| format!("{library}.{name}"))
}

fn holds_function(ty: &Type) -> bool {
    match ty {
        Type::Function(..) => true,
        Type::Optional(of) | Type::List(of) => holds_function(of),
        _ => false,
    }
}

pub fn with_their_names(form: &Form, given: Vec<(usize, Value)>) -> Vec<Given> {
    given.into_iter().map(|(at, value)| Given { name: form.arguments[at].name, value }).collect()
}
