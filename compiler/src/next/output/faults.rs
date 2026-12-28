use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use loom_page::drawing::{Look, Text};
use loom_page::faults::Failure;
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::{Action, ActionOp, Expr as Code, FaultCode, FaultPlace, Instr, PropValue, UnaryOp, Value, vm};

use super::checked::{Expr, ExprKind, LocalId, Page, Type};
use super::follows::{Follows, Origin, has_own_key};
use super::scope::{Bound, Scope};
use super::{Result, Writer};
use crate::next::files::Files;
use crate::next::place::Place;

const MARK: i32 = -1;
const MOST_PLACES: usize = 1 << 16;
const LONGEST_NAME: usize = 4096;
const MOST_LOOKED_AT: usize = 256;

pub(super) struct Faults {
    files: Vec<Lines>,
    spots: Vec<Spot>,
    known: HashMap<Spot, i32>,
    marks: Vec<Mark>,
    known_marks: HashMap<Mark, i32>,
    marked: BTreeMap<i32, Vec<(u32, i32)>>,
    long: BTreeMap<i32, i32>,
    sizes: BTreeMap<i32, i32>,
    loops: Vec<(i32, i32)>,
    pub are_off: bool,
}

struct Lines {
    name: Rc<str>,
    ends: Vec<u32>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Spot {
    component: Rc<str>,
    file: Rc<str>,
    line: u32,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Mark {
    instr: Instr,
    spot: i32,
    kind: Marked,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Marked {
    CanFail,
    RunsLong,
    Both,
    Size,
}

pub(super) fn is_mark(instr: &Instr) -> bool {
    matches!(instr, Instr::LocalIndex(MARK, _))
}

pub(super) fn is_marked_write(op: &ActionOp) -> bool {
    matches!(op, ActionOp::Animate { duration: ..0, .. })
}

fn root_and_folders(path: &str) -> (Vec<&str>, Vec<&str>) {
    let mut parts: Vec<&str> = path.split(['/', '\\']).collect();
    let is_server = parts.starts_with(&["", ""]) && !matches!(parts.get(2), Some(&("?" | ".")));
    let drive = parts.iter().position(|part| part.ends_with(':') && *part != "file:");
    let folders = match drive {
        Some(drive) if drive < parts.len() - 1 => drive + 1,
        _ if parts.starts_with(&["", "", "?", "UNC"]) => parts.len().min(7) - 1,
        _ if parts[0] == "file:" || parts.starts_with(&["", "", "?"]) => parts.len() - 1,
        _ if is_server => parts.len().min(5) - 1,
        _ => usize::from(parts[0].is_empty() && parts.len() > 1),
    };
    let rest = parts.split_off(folders);
    (parts, rest)
}

fn from_the_page(page: &str, id: &str) -> String {
    let ((page_s_root, mut folder), (root, file)) = (root_and_folders(page), root_and_folders(id));
    folder.pop();
    let shared = folder.iter().zip(&file[..file.len() - 1]).take_while(|(a, b)| a == b).count();
    if root != page_s_root || !root.is_empty() && shared == 0 && !folder.is_empty() {
        return file[file.len() - 1].to_owned();
    }
    "../".repeat(folder.len() - shared) + &file[shared..].join("/")
}

impl Faults {
    pub fn new(files: &Files) -> Faults {
        let page = files.id(0);
        let ends = |text: &str| text.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(n, _)| n as u32).collect();
        let lines = |file: &crate::next::files::File| Lines {
            name: from_the_page(page, &file.id).into(),
            ends: ends(&file.text),
        };
        Faults {
            files: files.all.iter().map(lines).collect(),
            spots: Vec::new(),
            known: HashMap::new(),
            marks: Vec::new(),
            known_marks: HashMap::new(),
            marked: BTreeMap::new(),
            long: BTreeMap::new(),
            sizes: BTreeMap::new(),
            loops: Vec::new(),
            are_off: false,
        }
    }

    fn spot(&mut self, page: &Page, place: Place) -> Option<i32> {
        let file = self.files.get(place.file as usize)?;
        if self.are_off || place.is_nowhere() || file.name.len() > LONGEST_NAME {
            return None;
        }
        let around = page.components.iter().map(|component| (component.place, &component.name));
        let component = around
            .filter(|(around, _)| around.file == place.file && (around.start..around.end).contains(&place.start))
            .map(|(_, name)| name.as_str().into())
            .next();
        let line = file.ends.partition_point(|&end| end < place.start) as u32 + 1;
        let spot = Spot { component: component.unwrap_or_default(), file: file.name.clone(), line };
        Some(*self.known.entry(spot).or_insert_with_key(|spot| {
            self.spots.push(spot.clone());
            self.spots.len() as i32 - 1
        }))
    }

    fn mark(&mut self, mark: Mark) -> Instr {
        let next = self.marks.len() as i32;
        let index = *self.known_marks.entry(mark).or_insert_with_key(|mark| {
            self.marks.push(mark.clone());
            next
        });
        Instr::LocalIndex(MARK, index)
    }

    pub fn beneath<'b>(&'b self, instr: &'b Instr) -> &'b Instr {
        match instr {
            Instr::LocalIndex(MARK, mark) => &self.marks[*mark as usize].instr,
            _ => instr,
        }
    }

    pub fn unmarked(&mut self, expr: i32, mut code: Vec<Instr>) -> Vec<Instr> {
        self.forget(expr);
        if let Some(Instr::LocalIndex(MARK, mark)) = code.last()
            && let Mark { spot, kind: Marked::Size, .. } = self.marks[*mark as usize]
        {
            self.sizes.insert(expr, spot);
            code.pop();
        }
        let (mut marks, mut long) = (Vec::new(), None);
        for (at, instr) in code.iter_mut().enumerate() {
            if let Instr::LocalIndex(MARK, index) = *instr {
                let mark = &self.marks[index as usize];
                marks.push((at as u32, index));
                if mark.kind != Marked::CanFail {
                    long.get_or_insert(mark.spot);
                }
                *instr = mark.instr.clone();
            }
            if let Instr::Apply(inside, _) | Instr::Each(_, inside, _) = instr
                && let Some(spot) = self.long.get(inside)
            {
                long.get_or_insert(*spot);
            }
        }
        if !marks.is_empty() {
            self.marked.insert(expr, marks);
        }
        self.long.extend(long.map(|spot| (expr, spot)));
        code
    }

    fn forget(&mut self, expr: i32) {
        self.marked.remove(&expr);
        self.long.remove(&expr);
        self.sizes.remove(&expr);
    }

    pub fn places(&self, functions: &HashSet<i32>, actions: &mut [Action]) -> Rc<[FaultPlace]> {
        let mut places = Vec::new();
        let mut add = |code: FaultCode, spot: i32| {
            let Spot { component, file, line } = self.spots[spot as usize].clone();
            places.push(FaultPlace { code, component, file, line });
        };
        for (&expr, marks) in &self.marked {
            for &(at, mark) in marks {
                let Mark { spot, kind, .. } = self.marks[mark as usize];
                if kind != Marked::RunsLong {
                    add(FaultCode::Index { expr, at }, spot);
                }
            }
        }
        let mut whole = self.long.clone();
        whole.retain(|expr, _| !functions.contains(expr));
        whole.extend(&self.sizes);
        for (expr, spot) in whole {
            add(FaultCode::Expression { expr }, spot);
        }
        for &(action, spot) in &self.loops {
            add(FaultCode::Loop { action }, spot);
        }
        for (action, one) in actions.iter_mut().enumerate() {
            unmark(&mut one.ops, &mut 0, &mut |op, spot| add(FaultCode::Write { action: action as i32, op }, spot));
        }
        places.truncate(MOST_PLACES);
        places.into()
    }
}

fn unmark(ops: &mut [ActionOp], count: &mut u32, add: &mut impl FnMut(u32, i32)) {
    for op in ops {
        if let ActionOp::Animate { duration: mark @ ..0, ops, .. } = op
            && let Some(write) = ops.pop()
        {
            add(*count, MARK - *mark);
            *op = write;
        }
        *count += 1;
        match op {
            ActionOp::Animate { ops, .. } | ActionOp::Timer { ops, .. } => unmark(ops, count, add),
            ActionOp::IfElse { then, otherwise, .. } => {
                unmark(then, count, add);
                unmark(otherwise, count, add);
            }
            _ => {}
        }
    }
}

struct Trial<'a> {
    marks: &'a [Mark],
    marked: &'a BTreeMap<i32, Vec<(u32, i32)>>,
    failed: bool,
}

impl Host for Trial<'_> {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, _: &[Value]) -> Value {
        Value::Null
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, _: &Text, _: f64) -> TextSize {
        TextSize::default()
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }

    fn fault_place(&mut self, expr: usize, at: usize) -> Option<u32> {
        let marks = self.marked.get(&(expr as i32))?;
        let mut here = marks.iter().filter(|mark| mark.0 == at as u32);
        here.any(|mark| self.marks[mark.1 as usize].kind != Marked::RunsLong).then_some(0)
    }

    fn failed(&mut self, _: u32, _: Failure) -> bool {
        self.failed = true;
        false
    }
}

impl<'a> Writer<'a> {
    pub(super) fn worked_out(&mut self, code: &[Instr]) -> Option<Value> {
        let at = self.exprs.len();
        let code = self.faults.unmarked(at as i32, code.to_vec());
        self.exprs.push(Code::new(code));
        let mut host = Trial { marks: &self.faults.marks, marked: &self.faults.marked, failed: false };
        let (mut work, mut stack) = (0, Vec::new());
        let limit = vm::STEP_LIMIT;
        let value = vm::eval_allowing(&self.exprs[at], &[], &[], &self.exprs, &mut work, &mut stack, limit, &mut host);
        let failed = host.failed;
        self.exprs.pop();
        self.faults.forget(at as i32);
        (!failed && (work <= limit || !value.is_null())).then_some(value)
    }

    pub(super) fn code_of(&self, expr: i32) -> Vec<Instr> {
        let mut code = self.exprs[expr as usize].code.clone();
        for mark in self.faults.marked.get(&expr).into_iter().flatten() {
            code[mark.0 as usize] = Instr::LocalIndex(MARK, mark.1);
        }
        code
    }

    pub(super) fn place_of_index(&self, at: &'a Expr, scope: &Scope<'a>) -> Option<Place> {
        let may_be_gone = scope.follows != Follows::Lets && self.is_from_a_row_s_index(at, scope, &mut HashSet::new());
        (!may_be_gone).then_some(at.place)
    }

    fn is_from_a_row_s_index(&self, at: &'a Expr, scope: &Scope<'a>, seen: &mut HashSet<(usize, LocalId)>) -> bool {
        self.read_in_the_end(at).into_iter().any(|local| {
            if !seen.insert((scope.component(), local)) {
                return false;
            }
            let origin = self.lets.get(&local).map(|follower| follower.origin);
            match (origin, scope.bound(local)) {
                (Some(Origin::Index(each)), _) if has_own_key(each) => true,
                (_, Some(Bound::Given(at, scope) | Bound::Held(_, at, scope) | Bound::Follows(_, at, scope))) => {
                    self.is_from_a_row_s_index(at, &scope, seen)
                }
                _ => false,
            }
        })
    }

    pub(super) fn marked(&mut self, instr: Instr, kind: Marked, place: Place) -> Instr {
        match self.faults.spot(self.page, place) {
            Some(spot) => self.faults.mark(Mark { instr, spot, kind }),
            None => instr,
        }
    }

    pub(super) fn subscript(&mut self, place: Option<Place>) -> Instr {
        match place {
            Some(place) => self.marked(Instr::Index, Marked::CanFail, place),
            None => Instr::Index,
        }
    }

    pub(super) fn inner(&mut self, instr: Instr, place: Place) -> Instr {
        if self.is_deep { self.marked(instr, Marked::CanFail, place) } else { instr }
    }

    pub(super) fn long(&mut self, instr: Instr, place: Place) -> Instr {
        self.marked(instr, if self.is_deep { Marked::Both } else { Marked::RunsLong }, place)
    }

    pub(super) fn size(&mut self, e: &'a Expr, scope: &Scope<'a>) -> Result<PropValue> {
        let mut code = self.code(e, scope)?;
        let is_sure = match self.folded(&code) {
            Some(value) => !matches!(value, Value::Double(number) if number.is_nan()),
            None => self.is_surely_a_number(e, scope, &mut { MOST_LOOKED_AT }),
        };
        let mark = (!is_sure).then(|| self.marked(Instr::Push(Value::Null), Marked::Size, e.place));
        let Some(mark) = mark.filter(is_mark) else { return Ok(self.settled(code)) };
        code.push(mark);
        Ok(PropValue::Expr(self.intern(code)))
    }

    pub(super) fn are_equal(&self, a: &PropValue, b: &PropValue) -> bool {
        match (a, b) {
            (PropValue::Expr(a), PropValue::Expr(b)) => self.is_the_same(*a, *b),
            _ => a == b,
        }
    }

    fn is_the_same(&self, a: i32, b: i32) -> bool {
        let [one, other] = [a, b].map(|expr| &self.exprs[expr as usize].code);
        let is_the_same = |(one, other): (&Instr, &Instr)| match (one, other) {
            (Instr::Each(op, a, base), Instr::Each(other, b, at)) => {
                op == other && base == at && self.is_the_same(*a, *b)
            }
            _ => one == other,
        };
        a == b || one.len() == other.len() && one.iter().zip(other).all(is_the_same)
    }

    fn is_surely_a_number(&self, e: &'a Expr, scope: &Scope<'a>, looks: &mut usize) -> bool {
        *looks = looks.saturating_sub(1);
        if *looks == 0 {
            return false;
        }
        let mut is_sure = |e: &'a Expr| self.is_surely_a_number(e, scope, looks);
        match &e.kind {
            _ if *e.ty.unwrapped() == Type::Int => true,
            ExprKind::Nil | ExprKind::Number(_) | ExprKind::Percent(_) | ExprKind::Pixels(_) => true,
            ExprKind::Constant(id) => self.constants[id.0 as usize].is_some(),
            ExprKind::Widen(of) | ExprKind::Unary(UnaryOp::Neg, of) => is_sure(of),
            ExprKind::Choose { then, otherwise, .. } => is_sure(then) && is_sure(otherwise),
            ExprKind::Switch(switch) => {
                switch.cases.iter().map(|case| &case.body).chain(switch.otherwise.as_ref()).all(is_sure)
            }
            ExprKind::Local(local) => match scope.bound(*local) {
                Some(Bound::Given(e, scope)) => self.is_surely_a_number(e, &scope, looks),
                _ => false,
            },
            _ => false,
        }
    }

    pub(super) fn write_at(&mut self, write: ActionOp, place: Option<Place>) -> ActionOp {
        match place.and_then(|place| self.faults.spot(self.page, place)) {
            Some(spot) => ActionOp::Animate { duration: MARK - spot, curve: None, ops: vec![write] },
            None => write,
        }
    }

    pub(super) fn loop_at(&mut self, action: i32, place: Place) {
        let spot = self.faults.spot(self.page, place);
        self.faults.loops.extend(spot.map(|spot| (action, spot)));
    }
}
