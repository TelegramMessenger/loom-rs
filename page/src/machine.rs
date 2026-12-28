use std::cmp::Ordering;
use std::collections::HashMap;
use std::mem;
use std::rc::Rc;

use crate::faults::{Failure, Mistake};
use crate::host::{Host, NoHost};
use crate::vm::{
    self, CALL_DEPTH_LIMIT, STACK_LIMIT, STEP_LIMIT, STRING_LIMIT, Slots, TAIL_DEPTH_LIMIT, TAIL_DEPTH_UNIT,
};
use crate::{BinaryOp, Builtin, EachOp, Expr, Instr, Record, Shape, UnaryOp, Value, builtins, limits};

const DETACHED: u32 = u32::MAX;
const MISSING: u32 = u32::MAX;
const UNCHECKED: u32 = u32::MAX;
const NONE: u32 = u32::MAX;
const DYNAMIC: u8 = 0x80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Src {
    Reg(u16),
    Const(u16),
    Slot(u16),
    Local(u16),
    Field(u16, u16),
    Tree(u16),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Term {
    Load(Src),
    Binary(BinaryOp, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fast {
    Number(u8, f64),
    Field(u8, u16, u16),
    Reg(u8, u16),
    Load(u8, Src),
    Add(u8, u8, u8),
    Sub(u8, u8, u8),
    Mul(u8, u8, u8),
    Lt(u8, u8, u8),
    Le(u8, u8, u8),
    Gt(u8, u8, u8),
    Ge(u8, u8, u8),
    Eq(u8, u8, u8),
    Ne(u8, u8, u8),
    Or(u8, u8, u8),
    And(u8, u8, u8),
    Exact(BinaryOp, u8, u8, u8),
}

#[derive(Clone, Copy, Debug)]
struct Body {
    steps: u32,
    slack: u32,
    kernel: u32,
}

#[derive(Debug)]
struct Kernel {
    terms: Box<[Term]>,
    numeric: Option<Box<[Fast]>>,
    fixed: u8,
    truth: bool,
    skip: u32,
    places: Box<[u32]>,
}

impl Kernel {
    fn value(&self, numbers: &[f64; KERNEL_TERMS as usize]) -> Value {
        let last = numbers[(self.terms.len() - 1) & (KERNEL_TERMS as usize - 1)];
        if self.truth { Value::Bool(last != 0.0) } else { Value::Double(last) }
    }
}

#[derive(Clone, Copy)]
struct Node {
    op: BinaryOp,
    a: Src,
    b: Src,
    at: u32,
    terms: u8,
    high: u16,
    reg: u16,
}

const KERNEL_TERMS: u8 = 32;

const NULL: Src = Src::Const(0);

#[derive(Clone, Copy, Debug)]
enum Op {
    Charge { steps: u32, at: u32, slack: u32 },
    Move { dst: u16, src: Src },
    Field { dst: u16, src: Src, site: u32 },
    Index { dst: u16, base: Src, index: Src },
    Not { dst: u16, src: Src },
    Neg { dst: u16, src: Src },
    Binary { op: BinaryOp, dst: u16, a: Src, b: Src },
    Kernel { dst: u16, id: u32 },
    Test { dst: u16, id: u32, to: u32 },
    Add { dst: u16, a: Src, b: Src },
    Sub { dst: u16, a: Src, b: Src },
    Mul { dst: u16, a: Src, b: Src },
    Lt { dst: u16, a: Src, b: Src },
    Le { dst: u16, a: Src, b: Src },
    Gt { dst: u16, a: Src, b: Src },
    Ge { dst: u16, a: Src, b: Src },
    Eq { dst: u16, a: Src, b: Src },
    Ne { dst: u16, a: Src, b: Src },
    Jump { to: u32 },
    JumpIfFalse { cond: Src, to: u32 },
    ReturnIfFalse { cond: Src, src: Src },
    Call1 { f: Builtin, dst: u16, src: Src },
    Pixel { f: Builtin, dst: u16, a: Src, scale: Src },
    Call { f: Builtin, first: u16, count: u8 },
    Ask { f: Builtin, first: u16, count: u8 },
    Host { function: u32, first: u16, count: u8 },
    Lifted { node: u32, first: u16, count: u16 },
    Concat { first: u16, count: u16 },
    MakeList { first: u16, count: u16 },
    MakeRecord { first: u16, site: u32 },
    Apply { first: u16, site: u32 },
    Each { op: EachOp, first: u16, site: u32 },
    Frame { base: u16, size: u16 },
    FrameCopy { base: u16, from: u16, count: u16, size: u16 },
    Return { src: Src },
    ReturnTake { reg: u16 },
}

struct Code {
    ops: Box<[Op]>,
    origin: Box<[u32]>,
    kernels: Box<[Kernel]>,
    body: Option<Body>,
    after: Box<[u32]>,
    flags: Box<[u8]>,
    registers: u32,
    expr: u32,
}

#[derive(Debug)]
enum Constant {
    Null,
    Bool(bool),
    Int(i64),
    Double(f64),
    String(Box<str>),
    List(Vec<Constant>),
    Record(Vec<(Box<str>, Constant)>),
    PageSlot,
}

impl Constant {
    fn of(value: &Value) -> Constant {
        match value {
            Value::Null | Value::LongList(_) => Constant::Null,
            Value::Bool(b) => Constant::Bool(*b),
            Value::Int(i) => Constant::Int(*i),
            Value::Double(d) => Constant::Double(*d),
            Value::String(s) => Constant::String(s.as_ref().into()),
            Value::List(items) => Constant::List(items.iter().map(Constant::of).collect()),
            Value::Record(r) => Constant::Record(r.iter().map(|(k, v)| (k.as_ref().into(), Constant::of(v))).collect()),
        }
    }

    fn value(&self) -> Value {
        match self {
            Constant::Null | Constant::PageSlot => Value::Null,
            Constant::Bool(b) => Value::Bool(*b),
            Constant::Int(i) => Value::Int(*i),
            Constant::Double(d) => Value::Double(*d),
            Constant::String(s) => Value::string(s),
            Constant::List(items) => Value::list(items.iter().map(Constant::value).collect()),
            Constant::Record(pairs) => {
                Value::Record(Record::from_pairs(pairs.iter().map(|(k, v)| (Rc::from(&**k), v.value()))))
            }
        }
    }
}

struct RecordSite {
    count: u16,
    keys: Box<[Box<str>]>,
    order: Box<[u16]>,
}

struct CallSite {
    callee: u32,
    count: u16,
    size: u16,
    tail: bool,
    reduce: bool,
    copies: Box<[Src]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Mode {
    Entry,
    Apply(u8),
    Each(u16, u16),
}

pub struct Program {
    codes: Vec<Option<Code>>,
    entries: Vec<Option<u32>>,
    constants: Vec<Constant>,
    names: Vec<Box<str>>,
    places: Vec<u32>,
    records: Vec<RecordSite>,
    calls: Vec<CallSite>,
    page: Vec<(i32, u16)>,
}

struct Builder<'a> {
    exprs: &'a [Expr],
    keys: HashMap<(usize, Mode), u32>,
    queue: Vec<(u32, usize, Mode)>,
}

impl Builder<'_> {
    fn request(&mut self, program: &mut Program, expr: usize, mode: Mode) -> u32 {
        if let Some(id) = self.keys.get(&(expr, mode)) {
            return *id;
        }
        let id = program.codes.len() as u32;
        program.codes.push(None);
        self.keys.insert((expr, mode), id);
        self.queue.push((id, expr, mode));
        id
    }
}

impl Program {
    pub fn prepare(exprs: &[Expr]) -> Program {
        let mut program = Program {
            codes: Vec::new(),
            entries: Vec::new(),
            constants: vec![Constant::Null],
            names: Vec::new(),
            places: Vec::new(),
            records: Vec::new(),
            calls: Vec::new(),
            page: Vec::new(),
        };
        let mut builder = Builder { exprs, keys: HashMap::new(), queue: Vec::new() };
        let entries: Vec<u32> = (0..exprs.len()).map(|i| builder.request(&mut program, i, Mode::Entry)).collect();
        while let Some((id, expr, mode)) = builder.queue.pop() {
            let code = lower(&mut builder, &mut program, expr, mode);
            program.codes[id as usize] = code;
        }
        loop {
            let mut changed = false;
            for id in 0..program.codes.len() {
                let Some(code) = &program.codes[id] else { continue };
                let broken = code.ops.iter().any(|op| match op {
                    Op::Apply { site, .. } | Op::Each { site, .. } => {
                        let callee = program.calls[*site as usize].callee;
                        callee != NONE && program.codes[callee as usize].is_none()
                    }
                    _ => false,
                });
                if broken {
                    program.codes[id] = None;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        program.entries = entries.into_iter().map(|id| program.codes[id as usize].as_ref().map(|_| id)).collect();
        program
    }

    pub fn is_prepared(&self, index: usize) -> bool {
        matches!(self.entries.get(index), Some(Some(_)))
    }

    fn code(&self, id: u32) -> &Code {
        self.codes[id as usize].as_ref().expect("a prepared program calls only prepared code")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct State {
    depth: u16,
    bottom: u16,
    frame: Option<(u16, u16)>,
}

fn flags(instr: &Instr) -> u8 {
    use BinaryOp::*;
    match instr {
        Instr::LocalField(..) => DYNAMIC | 1,
        Instr::LocalIndex(..) => DYNAMIC | 2,
        Instr::Field(_)
        | Instr::Index
        | Instr::Call(..)
        | Instr::Concat(_)
        | Instr::MakeList(_)
        | Instr::MakeRecord(_)
        | Instr::Apply(..)
        | Instr::Each(..)
        | Instr::Binary(Add | Eq | Ne | Lt | Le | Gt | Ge) => DYNAMIC,
        _ => 0,
    }
}

fn states(code: &[Instr], start: usize, initial: State, entry: bool) -> Option<Vec<Option<State>>> {
    let n = code.len();
    let mut states: Vec<Option<State>> = vec![None; n];
    if start >= n {
        return Some(states);
    }
    states[start] = Some(initial);
    for pc in start..n {
        let Some(state) = states[pc] else { continue };
        let d = state.depth as usize;
        if d > STACK_LIMIT {
            return None;
        }
        let mut next = state;
        let take = |pops: usize| (d - pops.min(d) + 1) as u16;
        match &code[pc] {
            Instr::Push(_)
            | Instr::Slot(_)
            | Instr::Local(_)
            | Instr::LocalField(..)
            | Instr::LocalIndex(..)
            | Instr::Lifted(..)
            | Instr::PageSlot(_) => next.depth = (d + 1) as u16,
            Instr::Field(_) | Instr::Unary(_) => next.depth = take(1),
            Instr::Index | Instr::Binary(_) => next.depth = take(2),
            Instr::Jump(_) => {}
            Instr::JumpIfFalse(_) => next.depth = d.saturating_sub(1) as u16,
            Instr::Call(_, argc) | Instr::Host(_, argc) | Instr::Apply(_, argc) => next.depth = take(*argc as usize),
            Instr::Each(op, ..) => next.depth = take(if *op == EachOp::Reduce { 2 } else { 1 }),
            Instr::Concat(count) | Instr::MakeList(count) => next.depth = take(*count as usize),
            Instr::MakeRecord(keys) => next.depth = take(keys.len()),
            Instr::Frame(size) => {
                let size = u16::from(*size);
                match state.frame {
                    Some(_) if entry => return None,
                    Some((_, count)) if count >= size => {}
                    _ => {
                        let base = state.bottom + state.depth;
                        next.frame = Some((base, size));
                        next.bottom = base + size;
                        next.depth = 0;
                    }
                }
            }
            Instr::Store(index) => {
                if entry
                    && let Some((_, size)) = state.frame
                    && u16::from(*index) >= size
                {
                    return None;
                }
                next.depth = d.saturating_sub(1) as u16;
            }
        }
        let mut reach = |target: usize| -> bool {
            match states[target] {
                None => {
                    states[target] = Some(next);
                    true
                }
                Some(s) => s == next,
            }
        };
        if let Instr::Jump(t) | Instr::JumpIfFalse(t) = &code[pc] {
            if *t >= 0 && (*t as usize) <= pc {
                return None;
            }
            if *t >= 0 && (*t as usize) < n && !reach(*t as usize) {
                return None;
            }
        }
        if !matches!(code[pc], Instr::Jump(_)) && pc + 1 < n && !reach(pc + 1) {
            return None;
        }
    }
    Some(states)
}

struct Lowering<'a, 'b> {
    builder: &'a mut Builder<'b>,
    program: &'a mut Program,
    length: usize,
    entry: bool,
    ops: Vec<Op>,
    origin: Vec<u32>,
    at: u32,
    nodes: Vec<Node>,
    kernels: Vec<Kernel>,
    sym: Vec<Src>,
    bottom: u16,
    frame: Option<(u16, u16)>,
    fixed: u16,
}

impl Lowering<'_, '_> {
    fn push(&mut self, op: Op) {
        self.ops.push(op);
        self.origin.push(self.at);
    }

    fn constant(&mut self, value: &Value) -> Option<Src> {
        if value.is_null() {
            return Some(NULL);
        }
        let index = u16::try_from(self.program.constants.len()).ok()?;
        self.program.constants.push(Constant::of(value));
        Some(Src::Const(index))
    }

    fn page_slot(&mut self, slot: i32) -> Option<Src> {
        if let Some(known) = self.program.page.iter().find(|known| known.0 == slot) {
            return Some(Src::Const(known.1));
        }
        let index = u16::try_from(self.program.constants.len()).ok()?;
        self.program.constants.push(Constant::PageSlot);
        self.program.page.push((slot, index));
        Some(Src::Const(index))
    }

    fn slot(s: i32) -> Option<Src> {
        if s < 0 {
            return Some(NULL);
        }
        u16::try_from(s).ok().map(Src::Slot)
    }

    fn local(&self, l: i32) -> Option<Src> {
        if l < 0 {
            return Some(NULL);
        }
        if let Some((base, size)) = self.frame
            && l < i32::from(size)
        {
            return Some(Src::Reg(base + l as u16));
        }
        if !self.entry {
            return Some(NULL);
        }
        u16::try_from(l).ok().map(Src::Local)
    }

    fn name(&mut self, name: &str) -> u32 {
        self.program.names.push(name.into());
        self.program.places.push(self.at);
        (self.program.names.len() - 1) as u32
    }

    fn settle(&mut self) {
        for i in 0..self.sym.len() {
            if let Src::Field(..) | Src::Tree(_) = self.sym[i] {
                self.materialize(i);
            }
        }
    }

    fn pop(&mut self) -> Src {
        self.settle();
        self.sym.pop().unwrap_or(NULL)
    }

    fn operand(&mut self) -> Src {
        self.sym.pop().unwrap_or(NULL)
    }

    fn term(&self, src: Src, i: usize) -> Option<(u8, u16)> {
        let top = self.bottom + i as u16;
        match src {
            Src::Tree(n) => {
                let node = &self.nodes[n as usize];
                (node.high <= top).then_some((node.terms, node.high))
            }
            Src::Reg(r) | Src::Field(r, _) if r <= top => Some((1, r)),
            Src::Const(c) => match self.program.constants[c as usize] {
                Constant::Bool(_) | Constant::Double(_) | Constant::PageSlot => Some((1, 0)),
                Constant::Int(i) if i.unsigned_abs() <= 1 << 53 => Some((1, 0)),
                _ => None,
            },
            Src::Slot(_) | Src::Local(_) => Some((1, 0)),
            _ => None,
        }
    }

    fn grow(&mut self, op: BinaryOp, a: Src, b: Src, at: u32) -> Option<Src> {
        use BinaryOp::*;
        if !matches!(op, Add | Sub | Mul | Mod | Lt | Le | Gt | Ge | Eq | Ne | Or | And) {
            return None;
        }
        let i = self.sym.len();
        let (ta, ha) = self.term(a, i)?;
        let (tb, hb) = self.term(b, i)?;
        let terms = ta.checked_add(tb)?.checked_add(1)?;
        if terms > KERNEL_TERMS {
            return None;
        }
        let n = u16::try_from(self.nodes.len()).ok()?;
        self.nodes.push(Node { op, a, b, at, terms, high: ha.max(hb), reg: 0 });
        Some(Src::Tree(n))
    }

    fn tree(&mut self, root: u16, dst: u16, temps: u16) {
        enum Visit {
            Src(Src),
            Hoist(u16),
            Emit(u16),
        }
        let mut terms: Vec<Term> = Vec::new();
        let mut values: Vec<u8> = Vec::new();
        let names = &self.program.names;
        let same = |t: Term, term: Term| match (t, term) {
            (Term::Load(Src::Field(r, s)), Term::Load(Src::Field(q, u))) => {
                r == q && names[s as usize] == names[u as usize]
            }
            (t, term) => t == term,
        };
        let intern = |term: Term, terms: &mut Vec<Term>| match terms.iter().position(|t| same(*t, term)) {
            Some(k) => k as u8,
            None => {
                terms.push(term);
                (terms.len() - 1) as u8
            }
        };
        let mut order = Vec::new();
        let mut fields = Vec::new();
        let mut pending = vec![Visit::Src(Src::Tree(root))];
        while let Some(visit) = pending.pop() {
            match visit {
                Visit::Src(Src::Tree(n)) => {
                    let node = self.nodes[n as usize];
                    pending.push(Visit::Emit(n));
                    pending.push(Visit::Src(node.b));
                    match (node.a, node.b) {
                        (Src::Field(..), Src::Tree(_)) => pending.push(Visit::Hoist(n)),
                        (a, _) => pending.push(Visit::Src(a)),
                    }
                }
                Visit::Src(leaf) => {
                    if let Src::Field(_, site) = leaf {
                        fields.push(self.program.places[site as usize]);
                    }
                    values.push(intern(Term::Load(leaf), &mut terms));
                }
                Visit::Hoist(n) => {
                    if let Src::Field(_, site) = self.nodes[n as usize].a {
                        fields.push(self.program.places[site as usize]);
                    }
                    values.push(intern(Term::Load(self.nodes[n as usize].a), &mut terms));
                    order.push((n, true));
                }
                Visit::Emit(n) => {
                    let b = values.pop().unwrap_or(0);
                    let a = values.pop().unwrap_or(0);
                    values.push(intern(Term::Binary(self.nodes[n as usize].op, a, b), &mut terms));
                    order.push((n, false));
                }
            }
        }
        let binaries = order.iter().filter(|(_, hoist)| !hoist).count();
        if binaries > 1 {
            let id = self.kernels.len() as u32;
            self.push(Op::Kernel { dst, id });
            let numeric = self.numeric(&terms);
            let mut places: Vec<u32> = order
                .iter()
                .filter(|(_, hoist)| !hoist)
                .map(|&(n, _)| self.nodes[n as usize].at)
                .chain(fields)
                .collect();
            places.sort_unstable();
            self.kernels.push(Kernel {
                truth: numeric.as_ref().is_some_and(|(_, _, truth)| *truth),
                fixed: numeric.as_ref().map_or(0, |(_, fixed, _)| *fixed),
                numeric: numeric.map(|(fast, _, _)| fast.into()),
                terms: terms.into(),
                skip: order.len() as u32,
                places: places.into(),
            });
        }
        let at = self.at;
        let mut hoisted = Vec::new();
        for (k, &(n, hoist)) in order.iter().enumerate() {
            let reg = if n == root && !hoist { dst } else { temps + k as u16 };
            let node = self.nodes[n as usize];
            if hoist {
                if let Src::Field(r, site) = node.a {
                    self.at = self.program.places[site as usize];
                    self.push(Op::Field { dst: reg, src: Src::Reg(r), site: u32::from(site) });
                }
                hoisted.push((n, reg));
                continue;
            }
            self.nodes[n as usize].reg = reg;
            let a = match node.a {
                Src::Tree(c) => Src::Reg(self.nodes[c as usize].reg),
                Src::Field(..) if matches!(node.b, Src::Tree(_)) => {
                    Src::Reg(hoisted.iter().find(|(h, _)| *h == n).map_or(0, |(_, r)| *r))
                }
                other => other,
            };
            let b = match node.b {
                Src::Tree(c) => Src::Reg(self.nodes[c as usize].reg),
                other => other,
            };
            self.at = node.at;
            self.push(binary(node.op, reg, a, b));
        }
        self.at = at;
    }

    fn numeric(&self, terms: &[Term]) -> Option<(Vec<Fast>, u8, bool)> {
        use BinaryOp::*;
        let mut steps: Vec<(Fast, bool)> = Vec::new();
        let mut kinds: Vec<(bool, bool, bool)> = Vec::new();
        for (k, term) in terms.iter().enumerate() {
            let d = u8::try_from(k).ok().filter(|d| *d < KERNEL_TERMS)?;
            let (step, truth, int, fixed) = match *term {
                Term::Load(Src::Const(c)) => match self.program.constants[c as usize] {
                    Constant::Double(x) => (Fast::Number(d, x), false, false, true),
                    Constant::Int(i) => (Fast::Number(d, i as f64), false, true, true),
                    Constant::PageSlot => (Fast::Load(d, Src::Const(c)), false, false, true),
                    _ => return None,
                },
                Term::Load(Src::Field(r, site)) => (Fast::Field(d, r, site), false, false, r < self.fixed),
                Term::Load(Src::Reg(r)) => (Fast::Reg(d, r), false, false, r < self.fixed),
                Term::Load(src) => (Fast::Load(d, src), false, false, matches!(src, Src::Slot(_) | Src::Local(_))),
                Term::Binary(op, a, b) => {
                    let (ta, ia, fa) = kinds[a as usize];
                    let (tb, ib, fb) = kinds[b as usize];
                    let truth = match op {
                        Add | Sub | Mul if !ta && !tb => false,
                        Lt | Le | Gt | Ge | Eq | Ne if !ta && !tb => true,
                        Or | And if ta && tb => true,
                        _ => return None,
                    };
                    let step = match op {
                        Lt | Le | Gt | Ge if ia || ib => Fast::Exact(op, d, a, b),
                        Add => Fast::Add(d, a, b),
                        Sub => Fast::Sub(d, a, b),
                        Mul => Fast::Mul(d, a, b),
                        Lt => Fast::Lt(d, a, b),
                        Le => Fast::Le(d, a, b),
                        Gt => Fast::Gt(d, a, b),
                        Ge => Fast::Ge(d, a, b),
                        Eq => Fast::Eq(d, a, b),
                        Ne => Fast::Ne(d, a, b),
                        Or => Fast::Or(d, a, b),
                        _ => Fast::And(d, a, b),
                    };
                    (step, truth, !truth && ia && ib, fa && fb)
                }
            };
            kinds.push((truth, int, fixed));
            steps.push((step, fixed));
        }
        if !terms.iter().any(|t| matches!(t, Term::Binary(..))) {
            return None;
        }
        let (truth, int, _) = *kinds.last()?;
        if int {
            return None;
        }
        let mut fast: Vec<Fast> = steps.iter().filter(|(_, fixed)| *fixed).map(|(s, _)| *s).collect();
        let fixed = fast.len() as u8;
        fast.extend(steps.iter().filter(|(_, fixed)| !*fixed).map(|(s, _)| *s));
        Some((fast, fixed, truth))
    }

    fn place(&mut self, src: Src, dst: u16, temps: u16) -> Src {
        match src {
            Src::Tree(n) => {
                self.tree(n, dst, temps);
                Src::Reg(dst)
            }
            other => other,
        }
    }

    fn field(&mut self, src: Src, name: &str) {
        let site = self.name(name);
        match (src, u16::try_from(site)) {
            (Src::Reg(r), Ok(site)) => self.sym.push(Src::Field(r, site)),
            _ => {
                self.settle();
                let dst = self.top();
                self.push(Op::Field { dst, src, site });
                self.push_reg(dst);
            }
        }
    }

    fn top(&self) -> u16 {
        self.bottom + self.sym.len() as u16
    }

    fn push_reg(&mut self, dst: u16) {
        self.sym.push(Src::Reg(dst));
    }

    fn materialize(&mut self, i: usize) {
        let dst = self.bottom + i as u16;
        let canonical = Src::Reg(dst);
        match self.sym[i] {
            Src::Field(r, site) => self.push(Op::Field { dst, src: Src::Reg(r), site: u32::from(site) }),
            Src::Tree(n) => self.tree(n, dst, self.bottom + self.sym.len() as u16),
            src if src != canonical => self.push(Op::Move { dst, src }),
            _ => {}
        }
        self.sym[i] = canonical;
    }

    fn materialize_top(&mut self, count: usize) -> u16 {
        self.settle();
        let from = self.sym.len() - count;
        for i in from..self.sym.len() {
            self.materialize(i);
        }
        self.bottom + from as u16
    }

    fn materialize_all(&mut self) {
        self.settle();
        for i in 0..self.sym.len() {
            self.materialize(i);
        }
    }

    fn result(&self) -> Src {
        self.sym.last().copied().unwrap_or(NULL)
    }

    fn ret(&mut self) {
        self.settle();
        let op = match self.result() {
            Src::Reg(r) if r >= self.bottom => Op::ReturnTake { reg: r },
            src => Op::Return { src },
        };
        self.push(op);
    }

    fn callee(&mut self, f: i32, mode: Mode) -> u32 {
        if f >= 0 && (f as usize) < self.builder.exprs.len() {
            self.builder.request(self.program, f as usize, mode)
        } else {
            NONE
        }
    }

    fn instr(&mut self, instr: &Instr, at: u32) -> Option<()> {
        match instr {
            Instr::Push(v) => {
                let c = self.constant(v)?;
                self.sym.push(c);
            }
            Instr::Slot(s) => self.sym.push(Self::slot(*s)?),
            Instr::PageSlot(s) => {
                let src = self.page_slot(*s)?;
                self.sym.push(src);
            }
            Instr::Local(l) => {
                let src = self.local(*l)?;
                self.sym.push(src);
            }
            Instr::LocalField(l, name) => {
                let src = self.local(*l)?;
                self.field(src, name);
            }
            Instr::LocalIndex(l, k) => {
                self.settle();
                let base = self.local(*l)?;
                let index = self.constant(&Value::Int(i64::from(*k)))?;
                let dst = self.top();
                self.push(Op::Index { dst, base, index });
                self.push_reg(dst);
            }
            Instr::Field(name) => {
                let src = match self.operand() {
                    src @ (Src::Field(..) | Src::Tree(_)) => {
                        self.sym.push(src);
                        self.pop()
                    }
                    src => src,
                };
                self.field(src, name);
            }
            Instr::Index => {
                let index = self.pop();
                let base = self.pop();
                let dst = self.top();
                self.push(Op::Index { dst, base, index });
                self.push_reg(dst);
            }
            Instr::Unary(op) => {
                let folded = match (op, self.sym.last()) {
                    (UnaryOp::Neg, Some(&Src::Const(c))) => match self.program.constants[c as usize] {
                        Constant::Int(i) => Some(Value::Int(0i64.wrapping_sub(i))),
                        Constant::Double(d) => Some(Value::Double(-d)),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(c) = folded.and_then(|v| self.constant(&v)) {
                    self.sym.pop();
                    self.sym.push(c);
                } else {
                    let src = self.pop();
                    let dst = self.top();
                    self.push(match op {
                        UnaryOp::Not => Op::Not { dst, src },
                        UnaryOp::Neg => Op::Neg { dst, src },
                    });
                    self.push_reg(dst);
                }
            }
            Instr::Binary(op) => {
                let b = self.operand();
                let a = self.operand();
                if let Some(tree) = self.grow(*op, a, b, at) {
                    self.sym.push(tree);
                } else {
                    self.settle();
                    let dst = self.top();
                    let a = match (a, b) {
                        (Src::Field(r, site), Src::Tree(_)) => {
                            self.push(Op::Field { dst, src: Src::Reg(r), site: u32::from(site) });
                            Src::Reg(dst)
                        }
                        _ => self.place(a, dst, dst + 2),
                    };
                    let b = self.place(b, dst + 1, dst + 2);
                    self.push(binary(*op, dst, a, b));
                    self.push_reg(dst);
                }
            }
            Instr::Call(f, argc) if f.needs_environment() => {
                let n = (*argc as usize).min(self.sym.len());
                let first = self.materialize_top(n);
                self.sym.truncate(self.sym.len() - n);
                self.push(Op::Ask { f: *f, first, count: n as u8 });
                self.push_reg(first);
            }
            Instr::Call(f, argc)
                if matches!(f, Builtin::PxFloor | Builtin::PxRound | Builtin::PxCeil | Builtin::PxCount)
                    && *argc == 2
                    && self.sym.len() >= 2 =>
            {
                let scale = self.pop();
                let a = self.pop();
                let dst = self.top();
                self.push(Op::Pixel { f: *f, dst, a, scale });
                self.push_reg(dst);
            }
            Instr::Call(f, argc) => {
                let n = (*argc as usize).min(self.sym.len());
                if n == 1 {
                    let src = self.pop();
                    let dst = self.top();
                    self.push(Op::Call1 { f: *f, dst, src });
                    self.push_reg(dst);
                } else {
                    let first = self.materialize_top(n);
                    self.sym.truncate(self.sym.len() - n);
                    self.push(Op::Call { f: *f, first, count: n as u8 });
                    self.push_reg(first);
                }
            }
            Instr::Host(function, argc) if *function >= 0 => {
                let n = (*argc as usize).min(self.sym.len());
                let first = self.materialize_top(n);
                self.sym.truncate(self.sym.len() - n);
                self.push(Op::Host { function: *function as u32, first, count: n as u8 });
                self.push_reg(first);
            }
            Instr::Lifted(l, node) => {
                let count = usize::try_from(*l).ok()? + 1;
                for k in 0..=*l {
                    let src = self.local(k)?;
                    self.sym.push(src);
                }
                let first = self.materialize_top(count);
                self.sym.truncate(self.sym.len() - count);
                self.push(Op::Lifted { node: *node as u32, first, count: u16::try_from(count).ok()? });
                self.push_reg(first);
            }
            Instr::Host(_, argc) => {
                self.settle();
                let n = (*argc as usize).min(self.sym.len());
                self.sym.truncate(self.sym.len() - n);
                self.sym.push(NULL);
            }
            Instr::Concat(count) => {
                let n = (*count as usize).min(self.sym.len());
                let first = self.materialize_top(n);
                self.sym.truncate(self.sym.len() - n);
                self.push(Op::Concat { first, count: n as u16 });
                self.push_reg(first);
            }
            Instr::MakeList(count) => {
                let n = (*count as usize).min(self.sym.len());
                let first = self.materialize_top(n);
                self.sym.truncate(self.sym.len() - n);
                self.push(Op::MakeList { first, count: n as u16 });
                self.push_reg(first);
            }
            Instr::MakeRecord(keys) => {
                let n = keys.len().min(self.sym.len());
                let used = &keys[keys.len() - n..];
                let mut sorted: Vec<(&str, u16)> = used.iter().enumerate().map(|(i, k)| (&**k, i as u16)).collect();
                sorted.sort_by(|a, b| a.0.cmp(b.0));
                let mut unique: Vec<(&str, u16)> = Vec::with_capacity(sorted.len());
                for pair in sorted {
                    match unique.last_mut() {
                        Some(last) if last.0 == pair.0 => *last = pair,
                        _ => unique.push(pair),
                    }
                }
                self.program.records.push(RecordSite {
                    count: n as u16,
                    keys: unique.iter().map(|(k, _)| (*k).into()).collect(),
                    order: unique.iter().map(|(_, i)| *i).collect(),
                });
                let site = (self.program.records.len() - 1) as u32;
                let first = self.materialize_top(n);
                self.sym.truncate(self.sym.len() - n);
                self.push(Op::MakeRecord { first, site });
                self.push_reg(first);
            }
            Instr::Apply(f, argc) => {
                let n = (*argc as usize).min(self.sym.len());
                let first = self.materialize_top(n);
                self.sym.truncate(self.sym.len() - n);
                let size = match self.builder.exprs.get(*f as usize).and_then(|e| e.code.first()) {
                    Some(Instr::Frame(s)) if *f >= 0 => n.max(*s as usize),
                    _ => n,
                };
                let callee = self.callee(*f, Mode::Apply(n as u8));
                self.program.calls.push(CallSite {
                    callee,
                    count: n as u16,
                    size: size as u16,
                    tail: at as usize == self.length - 1,
                    reduce: false,
                    copies: Box::new([]),
                });
                let site = (self.program.calls.len() - 1) as u32;
                self.push(Op::Apply { first, site });
                self.push_reg(first);
            }
            Instr::Each(op, f, base) => {
                let reduce = *op == EachOp::Reduce;
                let initial = if reduce { self.pop() } else { NULL };
                let source = self.pop();
                let first = self.top();
                if reduce && initial != Src::Reg(first + 1) {
                    self.push(Op::Move { dst: first + 1, src: initial });
                }
                if source != Src::Reg(first) {
                    self.push(Op::Move { dst: first, src: source });
                }
                let copies: Box<[Src]> = (0..i32::from(*base)).map(|j| self.local(j)).collect::<Option<_>>()?;
                let view = u16::from(*base) + 2 + u16::from(reduce);
                let callee = self.callee(*f, Mode::Each(view, u16::from(*base)));
                self.program.calls.push(CallSite { callee, count: 0, size: view, tail: false, reduce, copies });
                let site = (self.program.calls.len() - 1) as u32;
                self.push(Op::Each { op: *op, first, site });
                self.push_reg(first);
            }
            Instr::Frame(size) => {
                let size = u16::from(*size);
                match self.frame {
                    None => {
                        let base = self.top();
                        self.push(Op::Frame { base, size });
                        self.frame = Some((base, size));
                        self.bottom = base + size;
                        self.sym.clear();
                    }
                    Some((_, count)) if count >= size => {}
                    Some((from, count)) => {
                        let base = self.top();
                        self.push(Op::FrameCopy { base, from, count, size });
                        self.frame = Some((base, size));
                        self.bottom = base + size;
                        self.sym.clear();
                    }
                }
            }
            Instr::Store(index) => {
                let src = self.pop();
                if let Some((base, size)) = self.frame
                    && u16::from(*index) < size
                {
                    let dst = base + u16::from(*index);
                    for i in 0..self.sym.len() {
                        if self.sym[i] == Src::Reg(dst) {
                            self.materialize(i);
                        }
                    }
                    if src != Src::Reg(dst) {
                        self.push(Op::Move { dst, src });
                    }
                }
            }
            Instr::Jump(_) | Instr::JumpIfFalse(_) => return None,
        }
        Some(())
    }
}

fn binary(op: BinaryOp, dst: u16, a: Src, b: Src) -> Op {
    match op {
        BinaryOp::Add => Op::Add { dst, a, b },
        BinaryOp::Sub => Op::Sub { dst, a, b },
        BinaryOp::Mul => Op::Mul { dst, a, b },
        BinaryOp::Lt => Op::Lt { dst, a, b },
        BinaryOp::Le => Op::Le { dst, a, b },
        BinaryOp::Gt => Op::Gt { dst, a, b },
        BinaryOp::Ge => Op::Ge { dst, a, b },
        BinaryOp::Eq => Op::Eq { dst, a, b },
        BinaryOp::Ne => Op::Ne { dst, a, b },
        _ => Op::Binary { op, dst, a, b },
    }
}

fn highest(op: &Op, program: &Program) -> usize {
    let reg = |src: &Src| match src {
        Src::Reg(r) | Src::Field(r, _) => *r as usize,
        _ => 0,
    };
    match op {
        Op::Move { dst, src } | Op::Not { dst, src } | Op::Neg { dst, src } | Op::Call1 { dst, src, .. } => {
            (*dst as usize).max(reg(src))
        }
        Op::Field { dst, src, .. } => (*dst as usize).max(reg(src)),
        Op::Index { dst, base, index, .. } => (*dst as usize).max(reg(base)).max(reg(index)),
        Op::Binary { dst, a, b, .. }
        | Op::Add { dst, a, b }
        | Op::Sub { dst, a, b }
        | Op::Mul { dst, a, b }
        | Op::Lt { dst, a, b }
        | Op::Le { dst, a, b }
        | Op::Gt { dst, a, b }
        | Op::Ge { dst, a, b }
        | Op::Eq { dst, a, b }
        | Op::Ne { dst, a, b } => (*dst as usize).max(reg(a)).max(reg(b)),
        Op::Pixel { dst, a, scale, .. } => (*dst as usize).max(reg(a)).max(reg(scale)),
        Op::JumpIfFalse { cond, .. } => reg(cond),
        Op::ReturnIfFalse { cond, src } => reg(cond).max(reg(src)),
        Op::Call { first, count, .. } | Op::Ask { first, count, .. } | Op::Host { first, count, .. } => {
            *first as usize + *count as usize
        }
        Op::Concat { first, count, .. } | Op::MakeList { first, count, .. } | Op::Lifted { first, count, .. } => {
            *first as usize + *count as usize
        }
        Op::MakeRecord { first, site, .. } => *first as usize + program.records[*site as usize].count as usize,
        Op::Apply { first, .. } => *first as usize,
        Op::Each { first, site, .. } => *first as usize + 1 + usize::from(program.calls[*site as usize].reduce),
        Op::Frame { base, size } => *base as usize + *size as usize,
        Op::FrameCopy { base, from, count, size } => (*base as usize + *size as usize).max((from + count) as usize),
        Op::Return { src } => reg(src),
        Op::ReturnTake { reg } => *reg as usize,
        Op::Kernel { dst, .. } | Op::Test { dst, .. } => *dst as usize,
        Op::Charge { .. } | Op::Jump { .. } => 0,
    }
}

fn lower(builder: &mut Builder, program: &mut Program, index: usize, mode: Mode) -> Option<Code> {
    let code = &builder.exprs[index].code;
    let n = code.len();
    let framed = |size: u16| State { depth: 0, bottom: size, frame: Some((0, size)) };
    let (start, initial) = match mode {
        Mode::Entry => (0, State { depth: 0, bottom: 0, frame: None }),
        Mode::Apply(count) => match code.first() {
            Some(Instr::Frame(s)) => (1, framed(u16::from(count).max(u16::from(*s)))),
            _ => (0, framed(u16::from(count))),
        },
        Mode::Each(view, _) => (0, framed(view)),
    };
    let entry = mode == Mode::Entry;
    let states = states(code, start, initial, entry)?;
    let fast = start == 0 && vm::is_fast(code);
    let mut leader = vec![false; n + 1];
    if start < n {
        leader[start] = true;
    }
    for (pc, instr) in code.iter().enumerate() {
        if let Instr::Jump(t) | Instr::JumpIfFalse(t) = instr {
            if *t >= 0 && (*t as usize) < n {
                leader[*t as usize] = true;
            }
            leader[pc + 1] = true;
        }
    }
    leader[n] = true;
    let flags: Vec<u8> = code.iter().map(flags).collect();
    let mut after = vec![0u32; n];
    let mut lowering = Lowering {
        builder,
        program,
        length: n,
        entry,
        ops: Vec::new(),
        origin: Vec::new(),
        at: 0,
        nodes: Vec::new(),
        kernels: Vec::new(),
        sym: Vec::new(),
        bottom: 0,
        frame: None,
        fixed: if let Mode::Each(_, base) = mode { base } else { 0 },
    };
    let mut starts = vec![u32::MAX; n];
    let mut patches: Vec<(usize, usize)> = Vec::new();
    let mut pc = start;
    while pc < n {
        let Some(state) = states[pc] else {
            pc += 1;
            continue;
        };
        let mut end = pc;
        while !leader[end + 1] {
            end += 1;
        }
        let mut total = 0u32;
        for p in (pc..=end).rev() {
            after[p] = total;
            total += 1 + u32::from(flags[p] & !DYNAMIC);
        }
        starts[pc] = lowering.ops.len() as u32;
        lowering.at = pc as u32;
        lowering.push(if fast {
            Op::Charge { steps: 1, at: pc as u32, slack: UNCHECKED }
        } else {
            Op::Charge { steps: total, at: pc as u32, slack: u32::from(flags[end] & !DYNAMIC) }
        });
        lowering.bottom = state.bottom;
        lowering.frame = state.frame;
        lowering.sym = (0..state.depth).map(|i| Src::Reg(state.bottom + i)).collect();
        let last = match &code[end] {
            Instr::Jump(_) | Instr::JumpIfFalse(_) => end,
            _ => end + 1,
        };
        for (p, instr) in code.iter().enumerate().take(last).skip(pc) {
            lowering.at = p as u32;
            lowering.instr(instr, p as u32)?;
        }
        lowering.at = end as u32;
        match &code[end] {
            Instr::Jump(t) => {
                lowering.materialize_all();
                if *t >= 0 && (*t as usize) < n {
                    if *t as usize != end + 1 {
                        patches.push((lowering.ops.len(), *t as usize));
                        lowering.push(Op::Jump { to: 0 });
                    }
                } else {
                    lowering.ret();
                }
            }
            Instr::JumpIfFalse(t) => {
                let cond = lowering.pop();
                lowering.materialize_all();
                if *t >= 0 && (*t as usize) < n {
                    patches.push((lowering.ops.len(), *t as usize));
                    lowering.push(Op::JumpIfFalse { cond, to: 0 });
                } else {
                    let src = lowering.result();
                    lowering.push(Op::ReturnIfFalse { cond, src });
                }
                if end + 1 == n {
                    lowering.ret();
                }
            }
            _ => {
                if end + 1 == n {
                    lowering.ret();
                } else {
                    lowering.materialize_all();
                }
            }
        }
        pc = end + 1;
    }
    if start >= n {
        lowering.push(Op::Return { src: NULL });
    }
    let registers =
        lowering.ops.iter().map(|op| highest(op, lowering.program) + 1).max().unwrap_or(0).max(initial.bottom as usize);
    let mut ops = lowering.ops;
    let origin = lowering.origin;
    let kernels = lowering.kernels;
    for (at, target) in patches {
        let to = starts[target];
        match &mut ops[at] {
            Op::Jump { to: t } | Op::JumpIfFalse { to: t, .. } => *t = to,
            _ => unreachable!(),
        }
    }
    for k in 1..ops.len() {
        if let (Op::Move { dst, src }, Op::ReturnTake { reg }) = (ops[k - 1], ops[k])
            && dst == reg
        {
            ops[k - 1] = Op::Return { src };
        }
    }
    for k in 0..ops.len() {
        if let Op::Kernel { dst, id } = ops[k]
            && let Some(&Op::JumpIfFalse { cond: Src::Reg(cond), to }) =
                ops.get(k + kernels[id as usize].skip as usize + 1)
            && cond == dst
        {
            ops[k] = Op::Test { dst, id, to };
        }
    }
    let body = match (ops.first(), ops.get(1), ops.last()) {
        (Some(Op::Charge { steps, slack, .. }), Some(Op::Kernel { dst, id }), Some(Op::ReturnTake { reg }))
            if reg == dst && ops.len() == kernels[*id as usize].skip as usize + 3 =>
        {
            Some(Body { steps: *steps, slack: *slack, kernel: *id })
        }
        _ => None,
    };
    Some(Code {
        ops: ops.into(),
        origin: origin.into(),
        kernels: kernels.into(),
        body,
        after: after.into(),
        flags: flags.into(),
        registers: registers as u32,
        expr: index as u32,
    })
}

fn crossing(code: &Code, p: usize, steps: i64) -> Option<i64> {
    crossing_past(code, p, steps, &[])
}

fn crossing_past(code: &Code, mut p: usize, mut steps: i64, known: &[u32]) -> Option<i64> {
    loop {
        steps += 1;
        if steps > STEP_LIMIT {
            return Some(steps);
        }
        let flags = code.flags[p];
        steps += i64::from(flags & !DYNAMIC);
        let dynamic = flags & DYNAMIC != 0 && !known.contains(&(p as u32));
        if dynamic || code.after[p] == 0 {
            return None;
        }
        p += 1;
    }
}

#[cold]
#[inline(never)]
fn computed(code: &Code, kernel: &Kernel, steps: i64) -> Option<i64> {
    let at = *kernel.places.iter().find(|&&p| code.flags[p as usize] & DYNAMIC != 0)? as usize;
    if code.after[at] == 0 {
        return None;
    }
    crossing_past(code, at + 1, steps - i64::from(code.after[at]), &kernel.places)
}

#[cold]
#[inline(never)]
fn resumed(code: &Code, at: u32, steps: i64, limit: i64) -> Option<i64> {
    if steps <= limit {
        return None;
    }
    let at = at as usize;
    if code.after[at] == 0 {
        return None;
    }
    crossing(code, at + 1, steps - i64::from(code.after[at]))
}

struct Iteration {
    op: EachOp,
    items: Rc<Vec<Value>>,
    next: usize,
    x: usize,
    body: u32,
    out: Vec<Value>,
    acc: Value,
    best: Value,
    hits: i64,
    keyed: Vec<(Value, usize)>,
    grouped: Vec<(Rc<str>, Vec<Value>)>,
}

impl Iteration {
    fn release(&mut self, nothing: &Rc<Vec<Value>>) {
        self.items = nothing.clone();
        self.out.clear();
        self.acc = Value::Null;
        self.best = Value::Null;
        self.keyed.clear();
        self.grouped.clear();
    }

    fn finish(&mut self, regs: &[Value]) -> Value {
        match self.op {
            EachOp::Map | EachOp::Filter => Value::list(mem::take(&mut self.out)),
            EachOp::Sum | EachOp::MinBy | EachOp::MaxBy => mem::take(&mut self.acc),
            EachOp::SortBy => {
                let mut keyed = mem::take(&mut self.keyed);
                keyed.sort_by(|a, b| vm::sort_order(&a.0, &b.0).then(a.1.cmp(&b.1)));
                Value::list(keyed.into_iter().map(|(_, i)| self.items[i].clone()).collect())
            }
            EachOp::Any => Value::Bool(false),
            EachOp::All => Value::Bool(true),
            EachOp::Count => Value::Int(self.hits),
            EachOp::Find => Value::Null,
            EachOp::FindIndex => Value::Int(-1),
            EachOp::Reduce => regs[self.x - 1].clone(),
            EachOp::GroupBy => vm::admitted(Value::Record(Record::from_pairs(
                mem::take(&mut self.grouped).into_iter().map(|(k, members)| (k, Value::list(members))),
            ))),
        }
    }
}

struct Caller {
    code: u32,
    pc: u32,
    fp: usize,
    depth: usize,
    limit: i64,
    after: u32,
    at: u32,
    dst: usize,
    each: Option<Box<Iteration>>,
}

enum Step {
    Done(Value),
    End,
    Fail,
    Next,
}

enum Exit {
    Return,
    Call,
    Stop,
}

struct Context<'a> {
    program: &'a Program,
    constants: &'a [Value],
    slots: &'a [Value],
    locals: &'a [Value],
}

impl<'a> Context<'a> {
    #[inline(always)]
    fn get<'b>(&self, src: Src, regs: &'b [Value]) -> &'b Value
    where
        'a: 'b,
    {
        match src {
            Src::Reg(r) => &regs[r as usize],
            Src::Const(c) => &self.constants[c as usize],
            Src::Slot(s) => self.slots.get(s as usize).unwrap_or(&self.constants[0]),
            Src::Local(l) => self.locals.get(l as usize).unwrap_or(&self.constants[0]),
            Src::Field(..) | Src::Tree(_) => unreachable!("only arithmetic reads a field operand"),
        }
    }
}

struct Caches {
    fields: Vec<(u32, u32)>,
    slots: Box<[Scalar; KERNEL_TERMS as usize]>,
    numbers: Box<[f64; KERNEL_TERMS as usize]>,
    shapes: Vec<Option<Rc<Shape>>>,
    text: String,
}

pub struct Machine {
    registers: Vec<Value>,
    constants: Vec<Value>,
    caches: Caches,
    callers: Vec<Caller>,
    #[allow(clippy::vec_box)]
    spare: Vec<Box<Iteration>>,
    nothing: Rc<Vec<Value>>,
    stack: Vec<Value>,
    allowance: i64,
    host: Box<dyn Host>,
    has_stopped: bool,
    has_refused: bool,
}

fn ensure(regs: &mut Vec<Value>, size: usize, high: &mut usize) {
    if regs.len() < size {
        regs.resize(size, Value::Null);
    }
    *high = (*high).max(size);
}

#[cold]
#[inline(never)]
fn field_slow(cx: &Context, base: &Value, site: u32, cache: &mut (u32, u32), steps: &mut i64) -> Value {
    let name = &cx.program.names[site as usize];
    match base {
        Value::Record(r) => {
            let id = r.shape().id();
            let i = r.shape().index_of(name);
            if id != DETACHED {
                *cache = (id, i.map_or(MISSING, |i| i as u32));
            }
            i.map(|i| r.values()[i].clone()).unwrap_or_default()
        }
        Value::String(s) => {
            *steps += (s.len() >> 5) as i64;
            vm::field(base, name)
        }
        _ => vm::field(base, name),
    }
}

#[inline(never)]
fn ask_app(function: u32, args: &[Value], code: &Code, pc: usize, host: &mut dyn Host) -> Option<Value> {
    let answer = host.ask(function, args);
    if answer.is_none() {
        host.blame(code.expr as usize, code.origin[pc] as usize);
    }
    answer.map(vm::admitted)
}

#[inline(never)]
fn index_slow(b: &Value, i: &Value, steps: &mut i64, code: &Code, pc: usize, host: &mut dyn Host) -> Option<Value> {
    if let Value::String(s) = b {
        *steps += (s.len() >> 5) as i64;
    }
    if let Some(items) = vm::outside(b, i)
        && let Some(place) = host.fault_place(code.expr as usize, code.origin[pc] as usize)
        && host.failed(place, Failure::Outside { index: i, items })
    {
        return None;
    }
    Some(vm::subscript(b, i))
}

#[inline(never)]
fn binary_slow(op: BinaryOp, x: &Value, y: &Value, steps: &mut i64) -> Value {
    *steps += vm::binary_cost(op, x, y);
    vm::binary(op, x, y)
}

#[inline(never)]
fn call(f: Builtin, args: &[Value], steps: &mut i64, after: u32) -> Value {
    *steps += builtins::cost(f, args);
    if *steps - i64::from(after) > STEP_LIMIT { Value::Null } else { builtins::call(f, args) }
}

#[inline(never)]
fn concat(values: &[Value], text: &mut String, steps: &mut i64) -> Value {
    text.clear();
    let mut fits = true;
    for v in values {
        if !fits {
            break;
        }
        match v {
            Value::String(s) => {
                fits = text.len() + s.len() <= STRING_LIMIT;
                if fits {
                    text.push_str(s);
                }
            }
            other => {
                let before = text.len();
                other.write_text(text);
                fits = text.len() <= STRING_LIMIT;
                if !fits {
                    text.truncate(before);
                }
            }
        }
    }
    *steps += (text.len() >> 5) as i64;
    if fits { Value::string(text) } else { Value::Null }
}

#[inline(never)]
fn make_list(values: &mut [Value], steps: &mut i64) -> Value {
    let made = Value::list(values.iter_mut().map(mem::take).collect());
    let nodes = vm::consumed(&made);
    *steps += (nodes >> 4) as i64;
    if nodes <= limits::VALUE_NODES { made } else { Value::Null }
}

#[inline(never)]
fn make_record(record: &RecordSite, shape: &mut Option<Rc<Shape>>, values: &mut [Value], steps: &mut i64) -> Value {
    let shape =
        shape.get_or_insert_with(|| Shape::of_sorted(record.keys.iter().map(|k| Rc::from(&**k)).collect())).clone();
    let values: Vec<Value> = record.order.iter().map(|&o| mem::take(&mut values[o as usize])).collect();
    let made = Value::Record(Record::new(shape, values));
    let nodes = vm::consumed(&made);
    *steps += (nodes >> 4) as i64;
    if nodes <= limits::VALUE_NODES { made } else { Value::Null }
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn exec(
    cx: &Context,
    code: &Code,
    at_pc: &mut usize,
    regs: &mut [Value],
    total: &mut i64,
    at_limit: &mut i64,
    caches: &mut Caches,
    fp: usize,
    mut each: Option<&mut Iteration>,
    out: &mut Value,
    host: &mut dyn Host,
) -> Exit {
    let ops = &*code.ops;
    let mut pc = *at_pc;
    let mut steps = *total;
    let mut limit = *at_limit;
    macro_rules! leave {
        (Exit::Return($value:expr)) => {{
            *out = $value;
            *at_pc = pc;
            *total = steps;
            *at_limit = limit;
            return Exit::Return;
        }};
        (Exit::Call) => {{
            *at_pc = pc;
            *total = steps;
            *at_limit = limit;
            return Exit::Call;
        }};
        (Exit::Stop) => {{
            *total = steps;
            return Exit::Stop;
        }};
    }
    macro_rules! give {
        ($value:expr) => {{
            let value = $value;
            match each.as_deref_mut() {
                Some(it) => match again(it, value, &mut steps) {
                    Ok(i) => match repeat(cx, code, it, i, regs, fp, &mut steps, &mut limit, caches) {
                        Ok(resume) => {
                            pc = resume;
                            continue;
                        }
                        Err(value) => leave!(Exit::Return(value)),
                    },
                    Err(value) => leave!(Exit::Return(value)),
                },
                None => leave!(Exit::Return(value)),
            }
        }};
    }
    macro_rules! check {
        () => {
            if steps > limit
                && let Some(s) = resumed(code, code.origin[pc], steps, limit)
            {
                steps = s;
                leave!(Exit::Return(Value::Null));
            }
        };
    }
    macro_rules! operand {
        ($src:expr, $tmp:ident) => {
            match $src {
                Src::Field(r, site) => {
                    let cache = caches.fields[site as usize];
                    let v = match &regs[r as usize] {
                        Value::Record(record) if record.shape().id() == cache.0 => {
                            record.values().get(cache.1 as usize).unwrap_or(&cx.constants[0])
                        }
                        base => {
                            $tmp = field_slow(cx, base, u32::from(site), &mut caches.fields[site as usize], &mut steps);
                            &$tmp
                        }
                    };
                    if steps > limit
                        && let Some(s) = resumed(code, cx.program.places[site as usize], steps, limit)
                    {
                        steps = s;
                        leave!(Exit::Return(Value::Null));
                    }
                    v
                }
                other => cx.get(other, regs),
            }
        };
    }
    macro_rules! binary {
        ($op:expr, $dst:expr, $a:expr, $b:expr, $quick:expr) => {{
            let held_a;
            let held_b;
            let v = {
                let x = operand!($a, held_a);
                let y = operand!($b, held_b);
                match $quick(x, y) {
                    Some(v) => v,
                    None => binary_slow($op, x, y, &mut steps),
                }
            };
            put(&mut regs[$dst as usize], v);
            check!();
        }};
    }
    macro_rules! arithmetic {
        ($op:expr, $dst:expr, $a:expr, $b:expr, $sym:tt, $checked:ident) => {
            binary!($op, $dst, $a, $b, |x: &Value, y: &Value| match (x, y) {
                (Value::Double(p), Value::Double(q)) => Some(Value::Double(*p $sym *q)),
                (Value::Int(p), Value::Int(q)) => p.$checked(*q).map(Value::Int),
                (Value::Double(p), Value::Int(q)) if exact($op, *p, *q) => Some(Value::Double(*p $sym *q as f64)),
                (Value::Int(p), Value::Double(q)) if exact($op, *q, *p) => Some(Value::Double(*p as f64 $sym *q)),
                _ => None,
            })
        };
    }
    macro_rules! comparison {
        ($op:expr, $dst:expr, $a:expr, $b:expr, $ints:expr, $doubles:expr) => {
            binary!($op, $dst, $a, $b, |x: &Value, y: &Value| match (x, y) {
                (Value::Double(p), Value::Double(q)) => Some(Value::Bool($doubles(*p, *q))),
                (Value::Int(p), Value::Int(q)) => Some(Value::Bool($ints(*p, *q))),
                (Value::Double(p), Value::Int(q)) if exact($op, *p, *q) => Some(Value::Bool($doubles(*p, *q as f64))),
                (Value::Int(p), Value::Double(q)) if exact($op, *q, *p) => Some(Value::Bool($doubles(*p as f64, *q))),
                _ => None,
            })
        };
    }
    loop {
        match ops[pc] {
            Op::Charge { steps: k, at, slack } => {
                steps += i64::from(k);
                limit = if slack == UNCHECKED { i64::MAX } else { STEP_LIMIT + i64::from(slack) };
                if steps > limit
                    && let Some(s) = crossing(code, at as usize, steps - i64::from(k))
                {
                    steps = s;
                    leave!(Exit::Return(Value::Null));
                }
            }
            Op::Move { dst, src } => {
                let v = cx.get(src, regs).clone();
                put(&mut regs[dst as usize], v);
            }
            Op::Field { dst, src, site } => {
                let v = {
                    let base = cx.get(src, regs);
                    let cache = &mut caches.fields[site as usize];
                    match base {
                        Value::Record(r) if r.shape().id() == cache.0 => {
                            r.values().get(cache.1 as usize).cloned().unwrap_or_default()
                        }
                        _ => field_slow(cx, base, site, cache, &mut steps),
                    }
                };
                put(&mut regs[dst as usize], v);
                if steps > limit
                    && let Some(s) = resumed(code, cx.program.places[site as usize], steps, limit)
                {
                    steps = s;
                    leave!(Exit::Return(Value::Null));
                }
            }
            Op::Index { dst, base, index } => {
                let v = {
                    let b = cx.get(base, regs);
                    let i = cx.get(index, regs);
                    match (b, i) {
                        (Value::List(items), Value::Int(k)) => {
                            match usize::try_from(*k).ok().and_then(|k| items.get(k)) {
                                Some(item) => item.clone(),
                                None => match index_slow(b, i, &mut steps, code, pc, host) {
                                    Some(v) => v,
                                    None => leave!(Exit::Stop),
                                },
                            }
                        }
                        _ => match index_slow(b, i, &mut steps, code, pc, host) {
                            Some(v) => v,
                            None => leave!(Exit::Stop),
                        },
                    }
                };
                put(&mut regs[dst as usize], v);
                check!();
            }
            Op::Not { dst, src } => {
                let v = Value::Bool(!cx.get(src, regs).is_truthy());
                put(&mut regs[dst as usize], v);
            }
            Op::Neg { dst, src } => {
                let v = match cx.get(src, regs) {
                    Value::Int(i) => Value::Int(0i64.wrapping_sub(*i)),
                    other => Value::Double(-other.as_double().unwrap_or(0.0)),
                };
                put(&mut regs[dst as usize], v);
            }
            Op::Binary { op, dst, a, b } => binary!(op, dst, a, b, |x: &Value, y: &Value| match (x, y) {
                (Value::Int(p), Value::Int(q)) => Some(integers(op, *p, *q)),
                (Value::Double(p), Value::Double(q)) => Some(doubles(op, *p, *q)),
                (Value::Double(p), Value::Int(q)) if exact(op, *p, *q) => Some(doubles(op, *p, *q as f64)),
                (Value::Int(p), Value::Double(q)) if exact(op, *q, *p) => Some(doubles(op, *p as f64, *q)),
                _ => None,
            }),
            Op::Add { dst, a, b } => arithmetic!(BinaryOp::Add, dst, a, b, +, checked_add),
            Op::Sub { dst, a, b } => arithmetic!(BinaryOp::Sub, dst, a, b, -, checked_sub),
            Op::Mul { dst, a, b } => arithmetic!(BinaryOp::Mul, dst, a, b, *, checked_mul),
            Op::Lt { dst, a, b } => comparison!(BinaryOp::Lt, dst, a, b, |p, q| p < q, |p, q| p < q),
            Op::Le { dst, a, b } => comparison!(BinaryOp::Le, dst, a, b, |p, q| p <= q, at_most),
            Op::Gt { dst, a, b } => comparison!(BinaryOp::Gt, dst, a, b, |p, q| p > q, |p, q| p > q),
            Op::Ge { dst, a, b } => comparison!(BinaryOp::Ge, dst, a, b, |p, q| p >= q, at_least),
            Op::Eq { dst, a, b } => comparison!(BinaryOp::Eq, dst, a, b, |p, q| p == q, |p, q| p == q),
            Op::Ne { dst, a, b } => comparison!(BinaryOp::Ne, dst, a, b, |p, q| p != q, |p, q| p != q),
            Op::Kernel { dst, id } => {
                let kernel = &code.kernels[id as usize];
                let none = (usize::MAX, &cx.constants[0]);
                let fast = match &kernel.numeric {
                    Some(fast) => numeric(cx, fast, regs, none, &caches.fields, &mut caches.numbers)
                        .map(|()| kernel.value(&caches.numbers)),
                    None => None,
                };
                if let Some(v) = fast.or_else(|| evaluate(cx, kernel, regs, none, &caches.fields, &mut caches.slots)) {
                    put(&mut regs[dst as usize], v);
                    if steps > limit
                        && let Some(s) = computed(code, kernel, steps)
                    {
                        steps = s;
                        leave!(Exit::Return(Value::Null));
                    }
                    pc += kernel.skip as usize + 1;
                    continue;
                }
            }
            Op::Test { id, to, .. } => {
                let kernel = &code.kernels[id as usize];
                let none = (usize::MAX, &cx.constants[0]);
                let fast = match &kernel.numeric {
                    Some(fast) => numeric(cx, fast, regs, none, &caches.fields, &mut caches.numbers)
                        .map(|()| kernel.value(&caches.numbers)),
                    None => None,
                };
                if let Some(v) = fast.or_else(|| evaluate(cx, kernel, regs, none, &caches.fields, &mut caches.slots)) {
                    if steps > limit
                        && let Some(s) = computed(code, kernel, steps)
                    {
                        steps = s;
                        leave!(Exit::Return(Value::Null));
                    }
                    pc = if v.is_truthy() { pc + kernel.skip as usize + 2 } else { to as usize };
                    continue;
                }
            }
            Op::Jump { to } => {
                pc = to as usize;
                continue;
            }
            Op::JumpIfFalse { cond, to } => {
                if !cx.get(cond, regs).is_truthy() {
                    pc = to as usize;
                    continue;
                }
            }
            Op::ReturnIfFalse { cond, src } => {
                if !cx.get(cond, regs).is_truthy() {
                    give!(cx.get(src, regs).clone());
                }
            }
            Op::Call1 { f, dst, src } => {
                let v =
                    call(f, std::slice::from_ref(cx.get(src, regs)), &mut steps, code.after[code.origin[pc] as usize]);
                put(&mut regs[dst as usize], v);
                check!();
            }
            Op::Pixel { f, dst, a, scale } => {
                let v = builtins::pixel_number(f, cx.get(a, regs), cx.get(scale, regs));
                put(&mut regs[dst as usize], v);
            }
            Op::Call { f, first, count } => {
                let first = first as usize;
                let v = call(f, &regs[first..first + count as usize], &mut steps, code.after[code.origin[pc] as usize]);
                put(&mut regs[first], v);
                check!();
            }
            Op::Ask { f, first, count } => {
                let first = first as usize;
                let args = &regs[first..first + count as usize];
                steps += builtins::cost(f, args);
                let v = if steps - i64::from(code.after[code.origin[pc] as usize]) > STEP_LIMIT {
                    Value::Null
                } else {
                    builtins::ask(host, f, args)
                };
                put(&mut regs[first], v);
                check!();
            }
            Op::Host { function, first, count } => {
                let first = first as usize;
                let Some(v) = ask_app(function, &regs[first..first + count as usize], code, pc, host) else {
                    leave!(Exit::Stop);
                };
                put(&mut regs[first], v);
            }
            Op::Lifted { node, first, count } => {
                let first = first as usize;
                let v = host.lifted(node, &regs[first..first + count as usize]);
                put(&mut regs[first], Value::Bool(v));
            }
            Op::Concat { first, count } => {
                let first = first as usize;
                let v = concat(&regs[first..first + count as usize], &mut caches.text, &mut steps);
                put(&mut regs[first], v);
                check!();
            }
            Op::MakeList { first, count } => {
                let first = first as usize;
                let v = make_list(&mut regs[first..first + count as usize], &mut steps);
                put(&mut regs[first], v);
                check!();
            }
            Op::MakeRecord { first, site } => {
                let first = first as usize;
                let v = make_record(
                    &cx.program.records[site as usize],
                    &mut caches.shapes[site as usize],
                    &mut regs[first..],
                    &mut steps,
                );
                put(&mut regs[first], v);
                check!();
            }
            Op::Apply { .. } | Op::Each { .. } => leave!(Exit::Call),
            Op::Frame { base, size } => {
                for i in 0..size as usize {
                    put(&mut regs[base as usize + i], cx.locals.get(i).cloned().unwrap_or_default());
                }
            }
            Op::FrameCopy { base, from, count, size } => {
                for i in 0..size as usize {
                    let v = if i < count as usize { regs[from as usize + i].clone() } else { Value::Null };
                    put(&mut regs[base as usize + i], v);
                }
            }
            Op::Return { src } => {
                give!(cx.get(src, regs).clone());
            }
            Op::ReturnTake { reg } => {
                give!(mem::take(&mut regs[reg as usize]));
            }
        }
        pc += 1;
    }
}

impl Machine {
    pub fn new(program: &Program) -> Machine {
        Machine {
            registers: Vec::new(),
            constants: program.constants.iter().map(Constant::value).collect(),
            caches: Caches {
                fields: vec![(0, 0); program.names.len()],
                slots: Box::new([Scalar::Bool(false); KERNEL_TERMS as usize]),
                numbers: Box::new([0.0; KERNEL_TERMS as usize]),
                shapes: vec![None; program.records.len()],
                text: String::new(),
            },
            callers: Vec::new(),
            spare: Vec::new(),
            nothing: Rc::new(Vec::new()),
            stack: Vec::new(),
            allowance: STEP_LIMIT,
            host: Box::new(NoHost),
            has_stopped: false,
            has_refused: false,
        }
    }

    #[inline]
    pub(crate) fn see_page(&mut self, program: &Program, slots: &[Value]) {
        for &(slot, at) in &program.page {
            self.constants[usize::from(at)] = slots.get(slot as usize).cloned().unwrap_or_default();
        }
    }

    pub fn set_host(&mut self, host: Box<dyn Host>) {
        self.host = host;
    }

    pub(crate) fn host(&mut self) -> &mut dyn Host {
        &mut *self.host
    }

    #[inline]
    pub(crate) fn has_stopped(&self) -> bool {
        self.has_stopped
    }

    pub(crate) fn has_refused(&self) -> bool {
        self.has_refused
    }

    pub(crate) fn note_refused(&mut self) {
        self.has_refused = true;
    }

    pub(crate) fn fail(&mut self, place: u32, failure: Failure) -> bool {
        self.has_stopped |= self.host.failed(place, failure);
        self.has_stopped
    }

    #[cold]
    pub(crate) fn take_mistake(&mut self) -> Option<Box<Mistake>> {
        self.has_stopped = false;
        self.host.mistake()
    }

    pub fn allow(&mut self, steps: i64) {
        self.allowance = steps.max(STEP_LIMIT);
    }

    pub fn eval(
        &mut self,
        program: &Program,
        exprs: &[Expr],
        index: usize,
        slots: &[Value],
        locals: &[Value],
        work: &mut i64,
    ) -> Value {
        match program.entries.get(index) {
            Some(Some(id)) => {
                let start = STEP_LIMIT - self.allowance;
                let (value, steps) = self.run(program, *id, slots, locals, start);
                *work += steps - start;
                if steps > STEP_LIMIT {
                    self.ran_too_long(index, &value);
                }
                value
            }
            _ => self.eval_unprepared(program, exprs, index, slots, locals, work),
        }
    }

    #[inline(never)]
    fn eval_unprepared(
        &mut self,
        program: &Program,
        exprs: &[Expr],
        index: usize,
        slots: &[Value],
        locals: &[Value],
        work: &mut i64,
    ) -> Value {
        let before = *work;
        let Machine { stack, allowance, host, constants, .. } = self;
        let slots = Slots { own: slots, constants, page: &program.page };
        let value = vm::eval_stopping(&exprs[index], slots, locals, exprs, work, stack, *allowance, &mut **host);
        self.has_stopped |= value.is_none();
        let value = value.unwrap_or_default();
        if *work - before > self.allowance {
            self.ran_too_long(index, &value);
        }
        value
    }

    #[cold]
    #[inline(never)]
    fn stop(&mut self, registers: usize) {
        self.registers[..registers].fill(Value::Null);
        self.has_stopped = true;
    }

    #[cold]
    #[inline(never)]
    fn ran_too_long(&mut self, expr: usize, value: &Value) {
        if value.is_null()
            && let Some(place) = self.host.expression_place(expr)
        {
            self.fail(place, Failure::TooLong { limit: self.allowance });
        }
    }

    fn run(&mut self, program: &Program, entry: u32, slots: &[Value], locals: &[Value], start: i64) -> (Value, i64) {
        let code = program.code(entry);
        let Machine { registers: regs, constants, caches, host, .. } = self;
        let size = code.registers as usize;
        if regs.len() < size {
            regs.resize(size, Value::Null);
        }
        let cx = Context { program, constants, slots, locals };
        let (mut pc, mut steps, mut limit, mut out) = (0, start, i64::MAX, Value::Null);
        match exec(&cx, code, &mut pc, regs, &mut steps, &mut limit, caches, 0, None, &mut out, &mut **host) {
            Exit::Return => {
                for r in &mut regs[..size] {
                    *r = Value::Null;
                }
                (out, steps)
            }
            Exit::Stop => {
                self.stop(size);
                (Value::Null, steps)
            }
            Exit::Call => self.drive(program, entry, slots, locals, (pc, steps, limit)),
        }
    }

    #[inline(never)]
    fn drive(
        &mut self,
        program: &Program,
        entry: u32,
        slots: &[Value],
        locals: &[Value],
        (mut pc, mut steps, mut limit): (usize, i64, i64),
    ) -> (Value, i64) {
        let Machine { registers: regs, constants, caches, callers, spare, nothing, host, has_stopped, .. } = self;
        let cx = Context { program, constants, slots, locals };
        let mut id = entry;
        let mut code = program.code(id);
        let mut fp = 0usize;
        let mut depth = 0usize;
        let mut high = 0usize;
        let mut out = Value::Null;
        ensure(regs, code.registers as usize, &mut high);
        let value = 'run: loop {
            let returned = 'exec: loop {
                macro_rules! check {
                    ($at:expr) => {
                        if steps > limit
                            && let Some(s) = resumed(code, $at, steps, limit)
                        {
                            steps = s;
                            break 'exec Value::Null;
                        }
                    };
                }
                let each = callers.last_mut().and_then(|c| c.each.as_deref_mut());
                let exit = exec(
                    &cx,
                    code,
                    &mut pc,
                    &mut regs[fp..],
                    &mut steps,
                    &mut limit,
                    caches,
                    fp,
                    each,
                    &mut out,
                    &mut **host,
                );
                match exit {
                    Exit::Return => break 'exec mem::take(&mut out),
                    Exit::Stop => {
                        *has_stopped = true;
                        break 'run Value::Null;
                    }
                    Exit::Call => {}
                }
                match code.ops[pc] {
                    Op::Apply { first, site } => {
                        let at = code.origin[pc];
                        let call = &program.calls[site as usize];
                        let dst = fp + first as usize;
                        let allowed = if call.tail {
                            depth / TAIL_DEPTH_UNIT < TAIL_DEPTH_LIMIT
                        } else {
                            depth % TAIL_DEPTH_UNIT < CALL_DEPTH_LIMIT
                        };
                        if !allowed && vm::too_deep(code.expr as usize, at as usize, call.tail, &mut **host) {
                            *has_stopped = true;
                            break 'run Value::Null;
                        }
                        if !allowed || call.callee == NONE {
                            put(&mut regs[dst], Value::Null);
                            check!(at);
                            pc += 1;
                        } else {
                            let callee = program.code(call.callee);
                            ensure(regs, dst + callee.registers as usize, &mut high);
                            for r in &mut regs[dst + call.count as usize..dst + call.size as usize] {
                                *r = Value::Null;
                            }
                            let after = code.after[at as usize];
                            steps -= i64::from(after);
                            callers.push(Caller {
                                code: id,
                                pc: pc as u32 + 1,
                                fp,
                                depth,
                                limit,
                                after,
                                at,
                                dst,
                                each: None,
                            });
                            depth += if call.tail { TAIL_DEPTH_UNIT } else { 1 };
                            id = call.callee;
                            code = callee;
                            fp = dst;
                            pc = 0;
                        }
                    }
                    Op::Each { op, first, site } => {
                        let at = code.origin[pc];
                        let call = &program.calls[site as usize];
                        let dst = fp + first as usize;
                        let source = mem::take(&mut regs[dst]);
                        let initial = if call.reduce { mem::take(&mut regs[dst + 1]) } else { Value::Null };
                        let allowed = depth % TAIL_DEPTH_UNIT < CALL_DEPTH_LIMIT;
                        if !allowed && vm::too_deep(code.expr as usize, at as usize, false, &mut **host) {
                            *has_stopped = true;
                            break 'run Value::Null;
                        }
                        if !allowed || call.callee == NONE {
                            put(&mut regs[dst], Value::Null);
                            check!(at);
                            pc += 1;
                            continue 'exec;
                        }
                        let items = match source {
                            Value::List(items) => items,
                            Value::Record(r) => Rc::new(r.iter().map(|(k, v)| vm::entry(k, v)).collect()),
                            _ => Rc::new(Vec::new()),
                        };
                        let body = program.code(call.callee);
                        ensure(regs, dst + body.registers as usize, &mut high);
                        for (j, src) in call.copies.iter().enumerate() {
                            let v = cx.get(*src, &regs[fp..]).clone();
                            put(&mut regs[dst + j], v);
                        }
                        let x = dst + call.copies.len() + usize::from(call.reduce);
                        if call.reduce {
                            put(&mut regs[x - 1], initial);
                        }
                        put(&mut regs[x], Value::Null);
                        put(&mut regs[x + 1], Value::Null);
                        let mut iteration = Iteration {
                            op,
                            items,
                            next: 0,
                            x,
                            body: call.callee,
                            out: Vec::new(),
                            acc: if op == EachOp::Sum { Value::Int(0) } else { Value::Null },
                            best: Value::Null,
                            hits: 0,
                            keyed: Vec::new(),
                            grouped: Vec::new(),
                        };
                        if iteration.items.is_empty() {
                            let v = iteration.finish(regs);
                            put(&mut regs[dst], v);
                            check!(at);
                            pc += 1;
                            continue 'exec;
                        }
                        put(&mut regs[x], iteration.items[0].clone());
                        put(&mut regs[x + 1], Value::Int(0));
                        iteration.next = 1;
                        let after = code.after[at as usize];
                        steps -= i64::from(after);
                        callers.push(Caller {
                            code: id,
                            pc: pc as u32 + 1,
                            fp,
                            depth,
                            limit,
                            after,
                            at,
                            dst,
                            each: Some(match spare.pop() {
                                Some(mut spent) => {
                                    *spent = iteration;
                                    spent
                                }
                                None => Box::new(iteration),
                            }),
                        });
                        depth += 1;
                        id = call.callee;
                        code = body;
                        fp = dst;
                        pc = 0;
                    }
                    _ => unreachable!(),
                }
            };

            let mut value = returned;
            loop {
                let Some(mut caller) = callers.pop() else { break 'run value };
                id = caller.code;
                code = program.code(id);
                pc = caller.pc as usize;
                fp = caller.fp;
                depth = caller.depth;
                limit = caller.limit;
                steps += 1 + vm::cost(&value);
                if steps > STEP_LIMIT {
                    value = Value::Null;
                    continue;
                }
                let step = match caller.each.as_deref_mut() {
                    None => Step::Done(value),
                    Some(it) => {
                        let i = it.next - 1;
                        let item = &it.items[i];
                        let r = value;
                        let mut step = Step::Next;
                        match it.op {
                            EachOp::Map => it.out.push(r),
                            EachOp::Filter => {
                                if r.is_truthy() {
                                    it.out.push(item.clone());
                                }
                            }
                            EachOp::Sum => it.acc = vm::binary(BinaryOp::Add, &it.acc, &r),
                            EachOp::SortBy => it.keyed.push((r, i)),
                            EachOp::Any => {
                                if r.is_truthy() {
                                    step = Step::Done(Value::Bool(true));
                                }
                            }
                            EachOp::All => {
                                if !r.is_truthy() {
                                    step = Step::Done(Value::Bool(false));
                                }
                            }
                            EachOp::Count => it.hits += i64::from(r.is_truthy()),
                            EachOp::Find => {
                                if r.is_truthy() {
                                    step = Step::Done(item.clone());
                                }
                            }
                            EachOp::FindIndex => {
                                if r.is_truthy() {
                                    step = Step::Done(Value::Int(i as i64));
                                }
                            }
                            EachOp::MinBy | EachOp::MaxBy => {
                                let better = it.best == Value::Null
                                    || vm::compare(&r, &it.best)
                                        .is_some_and(|c| if it.op == EachOp::MinBy { c < 0 } else { c > 0 });
                                if better {
                                    it.best = r;
                                    it.acc = item.clone();
                                }
                            }
                            EachOp::Reduce => put(&mut regs[it.x - 1], r),
                            EachOp::GroupBy => {
                                steps += vm::cost(item);
                                if steps > STEP_LIMIT || matches!(r, Value::List(_) | Value::Record(_) | Value::Null) {
                                    step = Step::Fail;
                                } else {
                                    let key: Rc<str> = r.text().into();
                                    let member = item.clone();
                                    match it.grouped.iter_mut().find(|(k, _)| *k == key) {
                                        Some((_, members)) => members.push(member),
                                        None => it.grouped.push((key, vec![member])),
                                    }
                                }
                            }
                        }
                        if matches!(step, Step::Next) && it.next >= it.items.len() {
                            step = Step::End;
                        }
                        step
                    }
                };
                match step {
                    Step::Fail => {
                        value = Value::Null;
                        continue;
                    }
                    Step::Next => {
                        let it = caller.each.as_deref_mut().expect("iterating");
                        let i = it.next;
                        put(&mut regs[it.x], it.items[i].clone());
                        put(&mut regs[it.x + 1], Value::Int(i as i64));
                        it.next += 1;
                        let body = it.body;
                        let dst = caller.dst;
                        callers.push(caller);
                        depth += 1;
                        id = body;
                        code = program.code(id);
                        fp = dst;
                        pc = 0;
                        continue 'run;
                    }
                    Step::Done(_) | Step::End => {
                        let result = match (step, caller.each.take()) {
                            (Step::Done(result), None) => result,
                            (step, Some(mut it)) => {
                                let result = match step {
                                    Step::Done(result) => result,
                                    _ => it.finish(regs),
                                };
                                it.release(nothing);
                                spare.push(it);
                                result
                            }
                            _ => unreachable!(),
                        };
                        put(&mut regs[caller.dst], result);
                        steps += i64::from(caller.after);
                        if let Some(s) = resumed(code, caller.at, steps, limit) {
                            steps = s;
                            value = Value::Null;
                            continue;
                        }
                        continue 'run;
                    }
                }
            }
        };
        callers.clear();
        for r in &mut regs[..high] {
            *r = Value::Null;
        }
        (value, steps)
    }
}

#[derive(Clone, Copy)]
enum Scalar {
    Int(i64),
    Double(f64),
    Bool(bool),
}

#[inline]
fn evaluate<'a>(
    cx: &'a Context,
    kernel: &Kernel,
    regs: &'a [Value],
    item: (usize, &'a Value),
    fields: &[(u32, u32)],
    slots: &mut [Scalar; KERNEL_TERMS as usize],
) -> Option<Value> {
    for (k, term) in kernel.terms.iter().enumerate() {
        slots[k] = match *term {
            Term::Load(src) => {
                let v = match src {
                    Src::Field(r, site) => {
                        let cache = fields[site as usize];
                        match at(regs, r, item) {
                            Value::Record(record) if record.shape().id() == cache.0 => {
                                record.values().get(cache.1 as usize)?
                            }
                            _ => return None,
                        }
                    }
                    Src::Reg(r) => at(regs, r, item),
                    other => cx.get(other, regs),
                };
                match v {
                    Value::Double(d) => Scalar::Double(*d),
                    Value::Int(i) => Scalar::Int(*i),
                    Value::Bool(b) => Scalar::Bool(*b),
                    _ => return None,
                }
            }
            Term::Binary(op, a, b) => scalar(op, slots[a as usize], slots[b as usize])?,
        };
    }
    Some(match slots[kernel.terms.len() - 1] {
        Scalar::Double(d) => Value::Double(d),
        Scalar::Int(i) => Value::Int(i),
        Scalar::Bool(b) => Value::Bool(b),
    })
}

#[inline(always)]
fn at<'a>(regs: &'a [Value], r: u16, item: (usize, &'a Value)) -> &'a Value {
    if r as usize == item.0 { item.1 } else { &regs[r as usize] }
}

#[inline(always)]
fn double(v: &Value) -> Option<f64> {
    match v {
        Value::Double(d) => Some(*d),
        _ => None,
    }
}

#[inline]
fn numeric<'a>(
    cx: &'a Context,
    fast: &[Fast],
    regs: &'a [Value],
    item: (usize, &'a Value),
    fields: &[(u32, u32)],
    n: &mut [f64; KERNEL_TERMS as usize],
) -> Option<()> {
    const M: usize = KERNEL_TERMS as usize - 1;
    let truth = |b: bool| if b { 1.0 } else { 0.0 };
    for step in fast {
        match *step {
            Fast::Number(d, x) => n[d as usize & M] = x,
            Fast::Field(d, r, site) => {
                let cache = fields[site as usize];
                let v = match at(regs, r, item) {
                    Value::Record(record) if record.shape().id() == cache.0 => record.values().get(cache.1 as usize)?,
                    _ => return None,
                };
                n[d as usize & M] = double(v)?;
            }
            Fast::Reg(d, r) => n[d as usize & M] = double(at(regs, r, item))?,
            Fast::Load(d, src) => n[d as usize & M] = double(cx.get(src, regs))?,
            Fast::Add(d, a, b) => n[d as usize & M] = n[a as usize & M] + n[b as usize & M],
            Fast::Sub(d, a, b) => n[d as usize & M] = n[a as usize & M] - n[b as usize & M],
            Fast::Mul(d, a, b) => n[d as usize & M] = n[a as usize & M] * n[b as usize & M],
            Fast::Lt(d, a, b) => n[d as usize & M] = truth(n[a as usize & M] < n[b as usize & M]),
            Fast::Le(d, a, b) => n[d as usize & M] = truth(at_most(n[a as usize & M], n[b as usize & M])),
            Fast::Gt(d, a, b) => n[d as usize & M] = truth(n[a as usize & M] > n[b as usize & M]),
            Fast::Ge(d, a, b) => n[d as usize & M] = truth(at_least(n[a as usize & M], n[b as usize & M])),
            Fast::Eq(d, a, b) => n[d as usize & M] = truth(n[a as usize & M] == n[b as usize & M]),
            Fast::Ne(d, a, b) => n[d as usize & M] = truth(n[a as usize & M] != n[b as usize & M]),
            Fast::Or(d, a, b) => n[d as usize & M] = truth(n[a as usize & M] != 0.0 || n[b as usize & M] != 0.0),
            Fast::And(d, a, b) => n[d as usize & M] = truth(n[a as usize & M] != 0.0 && n[b as usize & M] != 0.0),
            Fast::Exact(op, d, a, b) => {
                let (x, y) = (n[a as usize & M], n[b as usize & M]);
                if x.is_nan() || y.is_nan() {
                    return None;
                }
                n[d as usize & M] = truth(match op {
                    BinaryOp::Lt => x < y,
                    BinaryOp::Le => x <= y,
                    BinaryOp::Gt => x > y,
                    _ => x >= y,
                });
            }
        }
    }
    Some(())
}

#[inline(always)]
fn scalar(op: BinaryOp, x: Scalar, y: Scalar) -> Option<Scalar> {
    use BinaryOp::*;
    let (p, q) = match (x, y) {
        (Scalar::Double(p), Scalar::Double(q)) => (p, q),
        (Scalar::Int(p), Scalar::Int(q)) => {
            return match op {
                Add => p.checked_add(q).map(Scalar::Int),
                Sub => p.checked_sub(q).map(Scalar::Int),
                Mul => p.checked_mul(q).map(Scalar::Int),
                Mod => p.checked_rem(q).map(Scalar::Int),
                Lt => Some(Scalar::Bool(p < q)),
                Le => Some(Scalar::Bool(p <= q)),
                Gt => Some(Scalar::Bool(p > q)),
                Ge => Some(Scalar::Bool(p >= q)),
                Eq => Some(Scalar::Bool(p == q)),
                Ne => Some(Scalar::Bool(p != q)),
                _ => None,
            };
        }
        (Scalar::Double(p), Scalar::Int(q)) if exact(op, p, q) => (p, q as f64),
        (Scalar::Int(p), Scalar::Double(q)) if exact(op, q, p) => (p as f64, q),
        (Scalar::Bool(p), Scalar::Bool(q)) => {
            return match op {
                Or => Some(Scalar::Bool(p || q)),
                And => Some(Scalar::Bool(p && q)),
                _ => None,
            };
        }
        _ => return None,
    };
    Some(match op {
        Add => Scalar::Double(p + q),
        Sub => Scalar::Double(p - q),
        Mul => Scalar::Double(p * q),
        Mod if q != 0.0 => Scalar::Double(p % q),
        Lt => Scalar::Bool(p < q),
        Le => Scalar::Bool(at_most(p, q)),
        Gt => Scalar::Bool(p > q),
        Ge => Scalar::Bool(at_least(p, q)),
        Eq => Scalar::Bool(p == q),
        Ne => Scalar::Bool(p != q),
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn repeat(
    cx: &Context,
    code: &Code,
    it: &mut Iteration,
    mut i: usize,
    regs: &mut [Value],
    fp: usize,
    steps: &mut i64,
    limit: &mut i64,
    caches: &mut Caches,
) -> Result<usize, Value> {
    let x = it.x - fp;
    let mut fixed = None;
    loop {
        put(&mut regs[x + 1], Value::Int(i as i64));
        let resume = match code.body {
            Some(body) => {
                let next = *steps + i64::from(body.steps);
                let bound = if body.slack == UNCHECKED { i64::MAX } else { STEP_LIMIT + i64::from(body.slack) };
                if next > bound {
                    0
                } else {
                    *steps = next;
                    *limit = bound;
                    let kernel = &code.kernels[body.kernel as usize];
                    let item = (x, &it.items[i]);
                    let fast = match &kernel.numeric {
                        Some(fast) => {
                            let (prefix, rest) = fast.split_at(usize::from(kernel.fixed));
                            let ready = *fixed.get_or_insert_with(|| {
                                numeric(cx, prefix, regs, item, &caches.fields, &mut caches.numbers).is_some()
                            });
                            (ready && numeric(cx, rest, regs, item, &caches.fields, &mut caches.numbers).is_some())
                                .then(|| kernel.value(&caches.numbers))
                        }
                        None => None,
                    };
                    match fast.or_else(|| evaluate(cx, kernel, regs, item, &caches.fields, &mut caches.slots)) {
                        Some(value) => {
                            i = again(it, value, steps)?;
                            continue;
                        }
                        None => 2,
                    }
                }
            }
            None => 0,
        };
        put(&mut regs[x], it.items[i].clone());
        return Ok(resume);
    }
}

#[inline(always)]
fn again(it: &mut Iteration, value: Value, steps: &mut i64) -> Result<usize, Value> {
    let i = it.next;
    let cost = 1 + vm::cost(&value);
    if i >= it.items.len() || *steps + cost > STEP_LIMIT {
        return Err(value);
    }
    match it.op {
        EachOp::Map => it.out.push(value),
        EachOp::Filter => {
            if value.is_truthy() {
                it.out.push(it.items[i - 1].clone());
            }
        }
        EachOp::Count => it.hits += i64::from(value.is_truthy()),
        EachOp::SortBy => it.keyed.push((value, i - 1)),
        EachOp::Sum => {
            it.acc = match (&it.acc, &value) {
                (Value::Double(x), Value::Double(y)) => Value::Double(x + y),
                (acc, value) => vm::binary(BinaryOp::Add, acc, value),
            }
        }
        EachOp::Any | EachOp::Find | EachOp::FindIndex if !value.is_truthy() => {}
        EachOp::All if value.is_truthy() => {}
        _ => return Err(value),
    }
    *steps += cost;
    it.next = i + 1;
    Ok(i)
}

#[inline(always)]
fn put(slot: &mut Value, value: Value) {
    match (slot, value) {
        (Value::Double(x), Value::Double(y)) => *x = y,
        (Value::Int(x), Value::Int(y)) => *x = y,
        (Value::Bool(x), Value::Bool(y)) => *x = y,
        (slot, value) => replace(slot, value),
    }
}

#[inline(always)]
fn replace(slot: &mut Value, value: Value) {
    match mem::replace(slot, value) {
        old @ (Value::Null | Value::Bool(_) | Value::Int(_) | Value::Double(_)) => mem::forget(old),
        old => drop(old),
    }
}

#[inline(always)]
fn at_most(x: f64, y: f64) -> bool {
    x.partial_cmp(&y) != Some(Ordering::Greater)
}

#[inline(always)]
fn at_least(x: f64, y: f64) -> bool {
    x.partial_cmp(&y) != Some(Ordering::Less)
}

#[inline]
fn exact(op: BinaryOp, number: f64, integer: i64) -> bool {
    use BinaryOp::*;
    matches!(op, Add | Sub | Mul | Lt | Le | Gt | Ge | Eq | Ne) && !number.is_nan() && integer.unsigned_abs() <= 1 << 53
}

#[inline]
fn integers(op: BinaryOp, x: i64, y: i64) -> Value {
    use BinaryOp::*;
    let quick = match op {
        Add => x.checked_add(y).map(Value::Int),
        Sub => x.checked_sub(y).map(Value::Int),
        Mul => x.checked_mul(y).map(Value::Int),
        Eq => Some(Value::Bool(x == y)),
        Ne => Some(Value::Bool(x != y)),
        Lt => Some(Value::Bool(x < y)),
        Le => Some(Value::Bool(x <= y)),
        Gt => Some(Value::Bool(x > y)),
        Ge => Some(Value::Bool(x >= y)),
        _ => None,
    };
    quick.unwrap_or_else(|| vm::binary(op, &Value::Int(x), &Value::Int(y)))
}

#[inline]
fn doubles(op: BinaryOp, x: f64, y: f64) -> Value {
    use BinaryOp::*;
    match op {
        Add => Value::Double(x + y),
        Sub => Value::Double(x - y),
        Mul => Value::Double(x * y),
        Lt => Value::Bool(x < y),
        Le => Value::Bool(at_most(x, y)),
        Gt => Value::Bool(x > y),
        Ge => Value::Bool(at_least(x, y)),
        Eq => Value::Bool(x == y),
        Ne => Value::Bool(x != y),
        _ => vm::binary(op, &Value::Double(x), &Value::Double(y)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared<T: Send + Sync>() {}

    #[test]
    fn prepared_code_is_shared_and_small() {
        shared::<Program>();
        assert!(mem::size_of::<Op>() <= 16);
    }
}
