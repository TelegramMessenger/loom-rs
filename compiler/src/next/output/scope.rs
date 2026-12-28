use std::collections::HashMap;
use std::rc::Rc;

use loom_page::{BinaryOp, Instr, UnaryOp, Value};

use super::checked::{Expr, LocalId, Target, Use};
use super::follows::Follows;

#[derive(Clone)]
pub(super) struct Scope<'a> {
    names: Option<Rc<Name<'a>>>,
    whole: Option<Rc<Name<'a>>>,
    late: Option<Rc<Vec<LocalId>>>,
    touched: Option<Rc<Touch>>,
    fresh: Option<Rc<HashMap<LocalId, Fresh>>>,
    kept: Option<Rc<Vec<Kept>>>,
    gone: Option<Rc<HashMap<LocalId, Vec<Gone>>>>,
    read_later: Option<Rc<(usize, Vec<LocalId>)>>,
    pub inside: Option<Rc<Inside<'a>>>,
    around: Option<Rc<Scope<'a>>>,
    is_afresh: bool,
    pub follows: Follows,
    pub is_in_loop: bool,
    pub count: i32,
    pub row: Option<Rc<Row<'a>>>,
}

pub(super) struct Row<'a> {
    pub key: Option<&'a Expr>,
    pub item: LocalId,
    pub scope: Scope<'a>,
}

#[derive(Clone, Copy)]
pub(super) struct Kept {
    pub component: usize,
    pub local: LocalId,
    pub at: i32,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Gone {
    BelowZero(i32),
    Nil(i32),
    Not(i32),
}

impl Gone {
    pub fn none_of(all: &[Gone]) -> Vec<Instr> {
        let mut code = Vec::new();
        for (n, one) in all.iter().enumerate() {
            match *one {
                Gone::BelowZero(at) => {
                    code.extend([Instr::Local(at), Instr::Push(Value::Int(0)), Instr::Binary(BinaryOp::Ge)]);
                }
                Gone::Nil(at) => {
                    code.extend([Instr::Local(at), Instr::Push(Value::Null), Instr::Binary(BinaryOp::Eq)]);
                    code.push(Instr::Unary(UnaryOp::Not));
                }
                Gone::Not(at) => code.push(Instr::Local(at)),
            }
            if n > 0 {
                code.push(Instr::Binary(BinaryOp::And));
            }
        }
        code
    }
}

struct Name<'a> {
    local: LocalId,
    bound: Bound<'a>,
    next: Option<Rc<Name<'a>>>,
}

#[derive(Clone, Copy, Default)]
struct Fresh {
    touches: usize,
    written_out: usize,
}

struct Touch {
    state: i32,
    count: usize,
    before: Option<Rc<Touch>>,
}

pub(super) struct Inside<'a> {
    pub number: usize,
    pub used: &'a Use,
    pub user: Scope<'a>,
}

#[derive(Clone)]
pub(super) enum Bound<'a> {
    State(i32),
    Local(i32),
    Held(i32, &'a Expr, Scope<'a>),
    Follows(i32, &'a Expr, Scope<'a>),
    Lost,
    Fixed(Value),
    Given(&'a Expr, Scope<'a>),
    Payload(Rc<Bound<'a>>),
    Part(&'a Target, Scope<'a>, Option<i32>),
    Event(Part),
}

#[derive(Clone)]
pub(super) enum Part {
    Code(Vec<Instr>),
    Missing,
    Parts(Vec<(&'static str, Part)>),
}

impl<'a> Inside<'a> {
    fn with(&self, user: Scope<'a>) -> Inside<'a> {
        Inside { user, ..*self }
    }
}

impl<'a> Bound<'a> {
    pub fn with(self, value: &'a Expr, scope: &Scope<'a>) -> Bound<'a> {
        match self {
            Bound::Local(at) => Bound::Held(at, value, scope.clone()),
            bound => bound,
        }
    }
}

impl Scope<'_> {
    pub fn component(&self) -> usize {
        self.inside.as_ref().map_or(0, |inside| inside.number)
    }

    pub fn is_in_component_of(&self, other: &Scope) -> bool {
        let around = std::iter::successors(Some(self), |scope| scope.inside.as_ref().map(|inside| &inside.user));
        around.map(Scope::component).any(|component| component == other.component())
    }
}

fn is_same<T>(a: Option<&Rc<T>>, b: Option<&Rc<T>>) -> bool {
    a.map(Rc::as_ptr) == b.map(Rc::as_ptr)
}

impl Drop for Name<'_> {
    fn drop(&mut self) {
        self.bound = Bound::State(0);
        let mut next = self.next.take();
        while let Some(mut name) = next.and_then(Rc::into_inner) {
            name.bound = Bound::State(0);
            next = name.next.take();
        }
    }
}

impl Drop for Touch {
    fn drop(&mut self) {
        let mut before = self.before.take();
        while let Some(mut touch) = before.and_then(Rc::into_inner) {
            before = touch.before.take();
        }
    }
}

impl<'a> Bound<'a> {
    fn out_of_rows(self) -> Bound<'a> {
        match self {
            Bound::Held(_, e, scope) | Bound::Follows(_, e, scope) | Bound::Given(e, scope) => {
                Bound::Given(e, scope.out_of_rows())
            }
            Bound::Local(_) | Bound::Event(_) => Bound::Lost,
            Bound::Payload(of) => Bound::Payload(Rc::new(Bound::out_of_rows((*of).clone()))),
            Bound::Part(target, scope, _) => Bound::Part(target, scope.out_of_rows(), None),
            Bound::State(_) | Bound::Fixed(_) | Bound::Lost => self,
        }
    }

    fn afresh(self) -> Bound<'a> {
        match self {
            Bound::Held(_, e, scope) | Bound::Follows(_, e, scope) | Bound::Given(e, scope) => {
                Bound::Given(e, scope.afresh())
            }
            Bound::Payload(of) => Bound::Payload(Rc::new(Bound::afresh((*of).clone()))),
            Bound::Part(target, scope, _) => Bound::Part(target, scope.afresh(), None),
            _ => self,
        }
    }
}

impl<'a> Scope<'a> {
    pub fn empty() -> Scope<'a> {
        Scope {
            names: None,
            whole: None,
            late: None,
            touched: None,
            fresh: None,
            kept: None,
            gone: None,
            read_later: None,
            inside: None,
            around: None,
            is_afresh: false,
            follows: Follows::Lets,
            is_in_loop: false,
            count: 0,
            row: None,
        }
    }

    pub fn within(inside: Inside<'a>, count: i32) -> Scope<'a> {
        let row = inside.user.row.clone();
        Scope { inside: Some(Rc::new(inside)), count, row, ..Scope::empty() }
    }

    pub fn rows(&self) -> impl Iterator<Item = Rc<Row<'a>>> {
        std::iter::successors(self.row.clone(), |row| row.scope.row.clone())
    }

    pub fn at(&self, count: i32) -> Scope<'a> {
        Scope { count, ..self.clone() }
    }

    pub fn following(&self, follows: Follows) -> Scope<'a> {
        Scope { follows, ..self.clone() }
    }

    pub fn is_beside(&self, other: &Scope<'a>) -> bool {
        self.component() == other.component()
    }

    pub fn component_s(&self) -> Scope<'a> {
        let around = self.around.as_ref().map(|around| Rc::new(around.component_s()));
        Scope { names: self.whole.clone(), around, ..self.clone() }
    }

    pub fn is_component_s(&mut self) {
        self.whole = self.names.clone();
    }

    pub fn bind(&mut self, local: LocalId, bound: Bound<'a>) {
        self.names = Some(Rc::new(Name { local, bound, next: self.names.take() }));
    }

    pub fn push(&mut self, local: LocalId) -> i32 {
        let index = self.count;
        self.bind(local, Bound::Local(index));
        self.count += 1;
        index
    }

    pub fn bind_everywhere(&mut self, local: LocalId, bound: Bound<'a>) {
        self.whole = Some(Rc::new(Name { local, bound: bound.clone(), next: self.whole.take() }));
        self.bind(local, bound);
    }

    pub fn bind_again(&mut self, local: LocalId, bound: Bound<'a>) {
        if self.component_s().bound(local).is_some() {
            self.bind_everywhere(local, bound);
        } else {
            self.bind(local, bound);
        }
    }

    pub fn bind_late(&mut self, local: LocalId, bound: Bound<'a>) {
        Rc::make_mut(self.late.get_or_insert_default()).push(local);
        self.bind_everywhere(local, bound);
    }

    pub fn is_late(&self, local: LocalId) -> bool {
        self.late.as_ref().is_some_and(|late| late.contains(&local))
    }

    pub fn touch(&mut self, state: i32) {
        let count = self.touches() + 1;
        self.touched = Some(Rc::new(Touch { state, count, before: self.touched.take() }));
    }

    pub fn is_touched(&self) -> bool {
        self.touched.is_some()
    }

    pub fn touched_as(&mut self, other: &Scope<'a>) {
        self.touched = other.touched.clone();
        self.kept = other.kept.clone();
        self.fresh = None;
    }

    pub fn keep(&mut self, one: Kept) {
        Rc::make_mut(self.kept.get_or_insert_default()).push(one);
    }

    pub fn kept(&self) -> &[Kept] {
        self.kept.as_ref().map_or(&[], |kept| kept)
    }

    pub fn reads_later(&mut self, names: Vec<LocalId>) {
        self.read_later = (!names.is_empty()).then(|| Rc::new((self.component(), names)));
    }

    pub fn read_later(&self) -> &[LocalId] {
        match self.read_later.as_deref() {
            Some((component, names)) if *component == self.component() => names,
            _ => &[],
        }
    }

    pub fn gone(&self, local: LocalId) -> &[Gone] {
        self.gone.as_ref().and_then(|gone| gone.get(&local)).map_or(&[], |gone| gone)
    }

    pub fn is_gone_if(&mut self, local: LocalId, gone: Vec<Gone>) {
        if !gone.is_empty() || self.gone.is_some() {
            Rc::make_mut(self.gone.get_or_insert_default()).insert(local, gone);
        }
    }

    fn touches(&self) -> usize {
        self.touched.as_ref().map_or(0, |last| last.count)
    }

    pub fn refreshed(&mut self, local: LocalId, written_out: usize) {
        let fresh = Fresh { touches: self.touches(), written_out };
        Rc::make_mut(self.fresh.get_or_insert_default()).insert(local, fresh);
    }

    fn fresh(&self, local: LocalId) -> Fresh {
        self.fresh.as_ref().and_then(|fresh| fresh.get(&local)).copied().unwrap_or_default()
    }

    pub fn written_out(&self, local: LocalId) -> usize {
        self.fresh(local).written_out
    }

    pub fn touched_since_fresh(&self, local: LocalId) -> impl Iterator<Item = i32> {
        let since = self.fresh(local).touches;
        let touches = std::iter::successors(self.touched.as_deref(), |touch| touch.before.as_deref());
        touches.take_while(move |touch| touch.count > since).map(|touch| touch.state)
    }

    pub fn is_same(&self, other: &Scope<'a>) -> bool {
        is_same(self.names.as_ref(), other.names.as_ref())
            && is_same(self.inside.as_ref(), other.inside.as_ref())
            && is_same(self.around.as_ref(), other.around.as_ref())
    }

    pub fn out_of_rows(&self) -> Scope<'a> {
        let inside = self.inside.as_ref().map(|inside| Rc::new(inside.with(inside.user.out_of_rows())));
        Scope { inside, around: Some(Rc::new(self.clone())), ..Scope::empty() }
    }

    pub fn afresh(&self) -> Scope<'a> {
        let inside = self.inside.as_ref().map(|inside| Rc::new(inside.with(inside.user.afresh())));
        let around = Some(Rc::new(self.clone()));
        Scope { inside, around, is_afresh: true, count: self.count, row: self.row.clone(), ..Scope::empty() }
    }

    fn name(&self, local: LocalId) -> Option<&Name<'a>> {
        let mut names = self.names.as_deref();
        while let Some(name) = names {
            if name.local == local {
                return Some(name);
            }
            names = name.next.as_deref();
        }
        None
    }

    pub fn place_of(&self, local: LocalId) -> Option<usize> {
        match self.name(local) {
            Some(name) => Some(std::ptr::from_ref(name).addr()),
            None => self.around.as_ref()?.place_of(local),
        }
    }

    pub fn bound(&self, local: LocalId) -> Option<Bound<'a>> {
        match self.name(local) {
            Some(name) => Some(name.bound.clone()),
            None => {
                let bound = self.around.as_ref()?.bound(local)?;
                Some(if self.is_afresh { bound.afresh() } else { bound.out_of_rows() })
            }
        }
    }
}
