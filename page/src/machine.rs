use std::collections::HashMap;
use std::mem;
use std::rc::Rc;

use crate::vm::{self, CALL_DEPTH_LIMIT, STACK_LIMIT, STEP_LIMIT, STRING_LIMIT, TAIL_DEPTH_LIMIT, TAIL_DEPTH_UNIT};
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
}

const NULL: Src = Src::Const(0);

#[derive(Clone, Copy, Debug)]
enum Op {
    Charge { steps: u32, at: u32, slack: u32 },
    Move { dst: u16, src: Src },
    Field { dst: u16, src: Src, site: u32, at: u32 },
    Index { dst: u16, base: Src, index: Src, at: u32 },
    Not { dst: u16, src: Src },
    Neg { dst: u16, src: Src },
    Binary { op: BinaryOp, dst: u16, a: Src, b: Src, at: u32 },
    Jump { to: u32 },
    JumpIfFalse { cond: Src, to: u32 },
    ReturnIfFalse { cond: Src, src: Src },
    Call1 { f: Builtin, dst: u16, src: Src, at: u32 },
    Call { f: Builtin, first: u16, count: u8, at: u32 },
    Concat { first: u16, count: u16, at: u32 },
    MakeList { first: u16, count: u16, at: u32 },
    MakeRecord { first: u16, site: u32, at: u32 },
    Apply { first: u16, site: u32, at: u32 },
    Each { op: EachOp, first: u16, site: u32, at: u32 },
    Frame { base: u16, size: u16 },
    FrameCopy { base: u16, from: u16, count: u16, size: u16 },
    Return { src: Src },
    ReturnTake { reg: u16 },
}

struct Code {
    ops: Box<[Op]>,
    after: Box<[u32]>,
    flags: Box<[u8]>,
    registers: usize,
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
}

impl Constant {
    fn of(value: &Value) -> Constant {
        match value {
            Value::Null => Constant::Null,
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
            Constant::Null => Value::Null,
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
    Each(u16),
}

pub struct Program {
    codes: Vec<Option<Code>>,
    entries: Vec<Option<u32>>,
    constants: Vec<Constant>,
    names: Vec<Box<str>>,
    records: Vec<RecordSite>,
    calls: Vec<CallSite>,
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
            records: Vec::new(),
            calls: Vec::new(),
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
            Instr::Push(_) | Instr::Slot(_) | Instr::Local(_) | Instr::LocalField(..) | Instr::LocalIndex(..) => {
                next.depth = (d + 1) as u16
            }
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
    sym: Vec<Src>,
    bottom: u16,
    frame: Option<(u16, u16)>,
}

impl Lowering<'_, '_> {
    fn constant(&mut self, value: &Value) -> Option<Src> {
        if value.is_null() {
            return Some(NULL);
        }
        let index = u16::try_from(self.program.constants.len()).ok()?;
        self.program.constants.push(Constant::of(value));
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
        (self.program.names.len() - 1) as u32
    }

    fn pop(&mut self) -> Src {
        self.sym.pop().unwrap_or(NULL)
    }

    fn top(&self) -> u16 {
        self.bottom + self.sym.len() as u16
    }

    fn push_reg(&mut self, dst: u16) {
        self.sym.push(Src::Reg(dst));
    }

    fn materialize(&mut self, i: usize) {
        let canonical = Src::Reg(self.bottom + i as u16);
        if self.sym[i] != canonical {
            self.ops.push(Op::Move { dst: self.bottom + i as u16, src: self.sym[i] });
            self.sym[i] = canonical;
        }
    }

    fn materialize_top(&mut self, count: usize) -> u16 {
        let from = self.sym.len() - count;
        for i in from..self.sym.len() {
            self.materialize(i);
        }
        self.bottom + from as u16
    }

    fn materialize_all(&mut self) {
        for i in 0..self.sym.len() {
            self.materialize(i);
        }
    }

    fn result(&self) -> Src {
        self.sym.last().copied().unwrap_or(NULL)
    }

    fn ret(&mut self) {
        let op = match self.result() {
            Src::Reg(r) if r >= self.bottom => Op::ReturnTake { reg: r },
            src => Op::Return { src },
        };
        self.ops.push(op);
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
            Instr::Local(l) => {
                let src = self.local(*l)?;
                self.sym.push(src);
            }
            Instr::LocalField(l, name) => {
                let src = self.local(*l)?;
                let site = self.name(name);
                let dst = self.top();
                self.ops.push(Op::Field { dst, src, site, at });
                self.push_reg(dst);
            }
            Instr::LocalIndex(l, k) => {
                let base = self.local(*l)?;
                let index = self.constant(&Value::Int(i64::from(*k)))?;
                let dst = self.top();
                self.ops.push(Op::Index { dst, base, index, at });
                self.push_reg(dst);
            }
            Instr::Field(name) => {
                let src = self.pop();
                let site = self.name(name);
                let dst = self.top();
                self.ops.push(Op::Field { dst, src, site, at });
                self.push_reg(dst);
            }
            Instr::Index => {
                let index = self.pop();
                let base = self.pop();
                let dst = self.top();
                self.ops.push(Op::Index { dst, base, index, at });
                self.push_reg(dst);
            }
            Instr::Unary(op) => {
                let src = self.pop();
                let dst = self.top();
                self.ops.push(match op {
                    UnaryOp::Not => Op::Not { dst, src },
                    UnaryOp::Neg => Op::Neg { dst, src },
                });
                self.push_reg(dst);
            }
            Instr::Binary(op) => {
                let b = self.pop();
                let a = self.pop();
                let dst = self.top();
                self.ops.push(Op::Binary { op: *op, dst, a, b, at });
                self.push_reg(dst);
            }
            Instr::Call(f, argc) => {
                let n = (*argc as usize).min(self.sym.len());
                if n == 1 {
                    let src = self.pop();
                    let dst = self.top();
                    self.ops.push(Op::Call1 { f: *f, dst, src, at });
                    self.push_reg(dst);
                } else {
                    let first = self.materialize_top(n);
                    self.sym.truncate(self.sym.len() - n);
                    self.ops.push(Op::Call { f: *f, first, count: n as u8, at });
                    self.push_reg(first);
                }
            }
            Instr::Host(_, argc) => {
                let n = (*argc as usize).min(self.sym.len());
                self.sym.truncate(self.sym.len() - n);
                self.sym.push(NULL);
            }
            Instr::Concat(count) => {
                let n = (*count as usize).min(self.sym.len());
                let first = self.materialize_top(n);
                self.sym.truncate(self.sym.len() - n);
                self.ops.push(Op::Concat { first, count: n as u16, at });
                self.push_reg(first);
            }
            Instr::MakeList(count) => {
                let n = (*count as usize).min(self.sym.len());
                let first = self.materialize_top(n);
                self.sym.truncate(self.sym.len() - n);
                self.ops.push(Op::MakeList { first, count: n as u16, at });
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
                self.ops.push(Op::MakeRecord { first, site, at });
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
                self.ops.push(Op::Apply { first, site, at });
                self.push_reg(first);
            }
            Instr::Each(op, f, base) => {
                let reduce = *op == EachOp::Reduce;
                let initial = if reduce { self.pop() } else { NULL };
                let source = self.pop();
                let first = self.top();
                if reduce && initial != Src::Reg(first + 1) {
                    self.ops.push(Op::Move { dst: first + 1, src: initial });
                }
                if source != Src::Reg(first) {
                    self.ops.push(Op::Move { dst: first, src: source });
                }
                let copies: Box<[Src]> = (0..i32::from(*base)).map(|j| self.local(j)).collect::<Option<_>>()?;
                let view = u16::from(*base) + 2 + u16::from(reduce);
                let callee = self.callee(*f, Mode::Each(view));
                self.program.calls.push(CallSite { callee, count: 0, size: view, tail: false, reduce, copies });
                let site = (self.program.calls.len() - 1) as u32;
                self.ops.push(Op::Each { op: *op, first, site, at });
                self.push_reg(first);
            }
            Instr::Frame(size) => {
                let size = u16::from(*size);
                match self.frame {
                    None => {
                        let base = self.top();
                        self.ops.push(Op::Frame { base, size });
                        self.frame = Some((base, size));
                        self.bottom = base + size;
                        self.sym.clear();
                    }
                    Some((_, count)) if count >= size => {}
                    Some((from, count)) => {
                        let base = self.top();
                        self.ops.push(Op::FrameCopy { base, from, count, size });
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
                        self.ops.push(Op::Move { dst, src });
                    }
                }
            }
            Instr::Jump(_) | Instr::JumpIfFalse(_) => return None,
        }
        Some(())
    }
}

fn highest(op: &Op, program: &Program) -> usize {
    let reg = |src: &Src| if let Src::Reg(r) = src { *r as usize } else { 0 };
    match op {
        Op::Move { dst, src } | Op::Not { dst, src } | Op::Neg { dst, src } | Op::Call1 { dst, src, .. } => {
            (*dst as usize).max(reg(src))
        }
        Op::Field { dst, src, .. } => (*dst as usize).max(reg(src)),
        Op::Index { dst, base, index, .. } => (*dst as usize).max(reg(base)).max(reg(index)),
        Op::Binary { dst, a, b, .. } => (*dst as usize).max(reg(a)).max(reg(b)),
        Op::JumpIfFalse { cond, .. } => reg(cond),
        Op::ReturnIfFalse { cond, src } => reg(cond).max(reg(src)),
        Op::Call { first, count, .. } => *first as usize + *count as usize,
        Op::Concat { first, count, .. } | Op::MakeList { first, count, .. } => *first as usize + *count as usize,
        Op::MakeRecord { first, site, .. } => *first as usize + program.records[*site as usize].count as usize,
        Op::Apply { first, .. } => *first as usize,
        Op::Each { first, site, .. } => *first as usize + 1 + usize::from(program.calls[*site as usize].reduce),
        Op::Frame { base, size } => *base as usize + *size as usize,
        Op::FrameCopy { base, from, count, size } => (*base as usize + *size as usize).max((from + count) as usize),
        Op::Return { src } => reg(src),
        Op::ReturnTake { reg } => *reg as usize,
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
        Mode::Each(view) => (0, framed(view)),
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
    let mut lowering =
        Lowering { builder, program, length: n, entry, ops: Vec::new(), sym: Vec::new(), bottom: 0, frame: None };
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
        lowering.ops.push(if fast {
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
            lowering.instr(instr, p as u32)?;
        }
        match &code[end] {
            Instr::Jump(t) => {
                lowering.materialize_all();
                if *t >= 0 && (*t as usize) < n {
                    if *t as usize != end + 1 {
                        patches.push((lowering.ops.len(), *t as usize));
                        lowering.ops.push(Op::Jump { to: 0 });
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
                    lowering.ops.push(Op::JumpIfFalse { cond, to: 0 });
                } else {
                    let src = lowering.result();
                    lowering.ops.push(Op::ReturnIfFalse { cond, src });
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
        lowering.ops.push(Op::Return { src: NULL });
    }
    let registers =
        lowering.ops.iter().map(|op| highest(op, lowering.program) + 1).max().unwrap_or(0).max(initial.bottom as usize);
    let mut ops = lowering.ops;
    for (at, target) in patches {
        let to = starts[target];
        match &mut ops[at] {
            Op::Jump { to: t } | Op::JumpIfFalse { to: t, .. } => *t = to,
            _ => unreachable!(),
        }
    }
    Some(Code { ops: ops.into(), after: after.into(), flags: flags.into(), registers })
}

fn crossing(code: &Code, mut p: usize, mut steps: i64) -> Option<i64> {
    loop {
        steps += 1;
        if steps > STEP_LIMIT {
            return Some(steps);
        }
        let flags = code.flags[p];
        steps += i64::from(flags & !DYNAMIC);
        if flags & DYNAMIC != 0 || code.after[p] == 0 {
            return None;
        }
        p += 1;
    }
}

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
    fn finish(self, regs: &[Value]) -> Value {
        match self.op {
            EachOp::Map | EachOp::Filter => Value::list(self.out),
            EachOp::Sum | EachOp::MinBy | EachOp::MaxBy => self.acc,
            EachOp::SortBy => {
                let mut keyed = self.keyed;
                keyed.sort_by(|a, b| {
                    let c = vm::compare(&a.0, &b.0).unwrap_or(0);
                    if c != 0 { c.cmp(&0) } else { a.1.cmp(&b.1) }
                });
                Value::list(keyed.into_iter().map(|(_, i)| self.items[i].clone()).collect())
            }
            EachOp::Any => Value::Bool(false),
            EachOp::All => Value::Bool(true),
            EachOp::Count => Value::Int(self.hits),
            EachOp::Find => Value::Null,
            EachOp::FindIndex => Value::Int(-1),
            EachOp::Reduce => regs[self.x - 1].clone(),
            EachOp::GroupBy => vm::admitted(Value::Record(Record::from_pairs(
                self.grouped.into_iter().map(|(k, members)| (k, Value::list(members))),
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

pub struct Machine {
    registers: Vec<Value>,
    constants: Vec<Value>,
    fields: Vec<(u32, u32)>,
    shapes: Vec<Option<Rc<Shape>>>,
    callers: Vec<Caller>,
    text: String,
    stack: Vec<Value>,
}

fn ensure(regs: &mut Vec<Value>, size: usize, high: &mut usize) {
    if regs.len() < size {
        regs.resize(size, Value::Null);
    }
    *high = (*high).max(size);
}

impl Machine {
    pub fn new(program: &Program) -> Machine {
        Machine {
            registers: Vec::new(),
            constants: program.constants.iter().map(Constant::value).collect(),
            fields: vec![(0, 0); program.names.len()],
            shapes: vec![None; program.records.len()],
            callers: Vec::new(),
            text: String::new(),
            stack: Vec::new(),
        }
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
                let (value, steps) = self.run(program, *id, slots, locals);
                *work += steps;
                value
            }
            _ => vm::eval_in(&exprs[index], slots, locals, exprs, work, &mut self.stack),
        }
    }

    fn run(&mut self, program: &Program, entry: u32, slots: &[Value], locals: &[Value]) -> (Value, i64) {
        let Machine { registers: regs, constants, fields, shapes, callers, text, .. } = self;
        let mut id = entry;
        let mut code = program.code(id);
        let mut pc = 0usize;
        let mut fp = 0usize;
        let mut depth = 0usize;
        let mut steps = 0i64;
        let mut limit = i64::MAX;
        let mut high = 0usize;
        ensure(regs, code.registers, &mut high);
        macro_rules! get {
            ($src:expr) => {
                match $src {
                    Src::Reg(r) => &regs[fp + r as usize],
                    Src::Const(c) => &constants[c as usize],
                    Src::Slot(s) => slots.get(s as usize).unwrap_or(&constants[0]),
                    Src::Local(l) => locals.get(l as usize).unwrap_or(&constants[0]),
                }
            };
        }
        let value = 'run: loop {
            let returned = 'exec: loop {
                macro_rules! check {
                    ($at:expr) => {
                        if let Some(s) = resumed(code, $at, steps, limit) {
                            steps = s;
                            break 'exec Value::Null;
                        }
                    };
                }
                match code.ops[pc] {
                    Op::Charge { steps: k, at, slack } => {
                        steps += i64::from(k);
                        limit = if slack == UNCHECKED { i64::MAX } else { STEP_LIMIT + i64::from(slack) };
                        if steps > limit
                            && let Some(s) = crossing(code, at as usize, steps - i64::from(k))
                        {
                            steps = s;
                            break 'exec Value::Null;
                        }
                    }
                    Op::Move { dst, src } => {
                        let v = get!(src).clone();
                        regs[fp + dst as usize] = v;
                    }
                    Op::Field { dst, src, site, at } => {
                        let v = {
                            let base = get!(src);
                            match base {
                                Value::Record(r) => {
                                    let cache = &mut fields[site as usize];
                                    let id = r.shape().id();
                                    if id == cache.0 {
                                        r.values().get(cache.1 as usize).cloned().unwrap_or_default()
                                    } else {
                                        let i = r.shape().index_of(&program.names[site as usize]);
                                        if id != DETACHED {
                                            *cache = (id, i.map_or(MISSING, |i| i as u32));
                                        }
                                        i.map(|i| r.values()[i].clone()).unwrap_or_default()
                                    }
                                }
                                Value::String(s) => {
                                    steps += (s.len() >> 5) as i64;
                                    vm::field(base, &program.names[site as usize])
                                }
                                _ => vm::field(base, &program.names[site as usize]),
                            }
                        };
                        regs[fp + dst as usize] = v;
                        check!(at);
                    }
                    Op::Index { dst, base, index, at } => {
                        let v = {
                            let b = get!(base);
                            let i = get!(index);
                            match (b, i) {
                                (Value::List(items), Value::Int(k)) => {
                                    usize::try_from(*k).ok().and_then(|k| items.get(k)).cloned().unwrap_or_default()
                                }
                                _ => {
                                    if let Value::String(s) = b {
                                        steps += (s.len() >> 5) as i64;
                                    }
                                    vm::subscript(b, i)
                                }
                            }
                        };
                        regs[fp + dst as usize] = v;
                        check!(at);
                    }
                    Op::Not { dst, src } => {
                        let v = Value::Bool(!get!(src).is_truthy());
                        regs[fp + dst as usize] = v;
                    }
                    Op::Neg { dst, src } => {
                        let v = match get!(src) {
                            Value::Int(i) => Value::Int(0i64.wrapping_sub(*i)),
                            other => Value::Double(-other.as_double().unwrap_or(0.0)),
                        };
                        regs[fp + dst as usize] = v;
                    }
                    Op::Binary { op, dst, a, b, at } => {
                        let v = {
                            let x = get!(a);
                            let y = get!(b);
                            match (x, y) {
                                (Value::Int(p), Value::Int(q)) => integers(op, *p, *q),
                                (Value::Double(p), Value::Double(q)) => doubles(op, *p, *q),
                                _ => {
                                    steps += vm::binary_cost(op, x, y);
                                    vm::binary(op, x, y)
                                }
                            }
                        };
                        regs[fp + dst as usize] = v;
                        check!(at);
                    }
                    Op::Jump { to } => {
                        pc = to as usize;
                        continue 'exec;
                    }
                    Op::JumpIfFalse { cond, to } => {
                        if !get!(cond).is_truthy() {
                            pc = to as usize;
                            continue 'exec;
                        }
                    }
                    Op::ReturnIfFalse { cond, src } => {
                        if !get!(cond).is_truthy() {
                            break 'exec get!(src).clone();
                        }
                    }
                    Op::Call1 { f, dst, src, at } => {
                        let v = {
                            let args = std::slice::from_ref(get!(src));
                            steps += builtins::cost(f, args);
                            if steps - i64::from(code.after[at as usize]) > STEP_LIMIT {
                                Value::Null
                            } else {
                                builtins::call(f, args)
                            }
                        };
                        regs[fp + dst as usize] = v;
                        check!(at);
                    }
                    Op::Call { f, first, count, at } => {
                        let first = fp + first as usize;
                        let v = {
                            let args = &regs[first..first + count as usize];
                            steps += builtins::cost(f, args);
                            if steps - i64::from(code.after[at as usize]) > STEP_LIMIT {
                                Value::Null
                            } else {
                                builtins::call(f, args)
                            }
                        };
                        regs[first] = v;
                        check!(at);
                    }
                    Op::Concat { first, count, at } => {
                        let first = fp + first as usize;
                        text.clear();
                        let mut fits = true;
                        for v in &regs[first..first + count as usize] {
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
                                    let t = other.text();
                                    fits = text.len() + t.len() <= STRING_LIMIT;
                                    if fits {
                                        text.push_str(&t);
                                    }
                                }
                            }
                        }
                        steps += (text.len() >> 5) as i64;
                        regs[first] = if fits { Value::string(text) } else { Value::Null };
                        check!(at);
                    }
                    Op::MakeList { first, count, at } => {
                        let first = fp + first as usize;
                        let items: Vec<Value> = regs[first..first + count as usize].iter_mut().map(mem::take).collect();
                        let made = Value::list(items);
                        let nodes = vm::consumed(&made);
                        steps += (nodes >> 4) as i64;
                        regs[first] = if nodes <= limits::VALUE_NODES { made } else { Value::Null };
                        check!(at);
                    }
                    Op::MakeRecord { first, site, at } => {
                        let first = fp + first as usize;
                        let record = &program.records[site as usize];
                        let shape = shapes[site as usize]
                            .get_or_insert_with(|| {
                                Shape::of_sorted(record.keys.iter().map(|k| Rc::from(&**k)).collect())
                            })
                            .clone();
                        let values: Vec<Value> =
                            record.order.iter().map(|&o| mem::take(&mut regs[first + o as usize])).collect();
                        let made = Value::Record(Record::new(shape, values));
                        let nodes = vm::consumed(&made);
                        steps += (nodes >> 4) as i64;
                        regs[first] = if nodes <= limits::VALUE_NODES { made } else { Value::Null };
                        check!(at);
                    }
                    Op::Apply { first, site, at } => {
                        let call = &program.calls[site as usize];
                        let dst = fp + first as usize;
                        let allowed = if call.tail {
                            depth / TAIL_DEPTH_UNIT < TAIL_DEPTH_LIMIT
                        } else {
                            depth % TAIL_DEPTH_UNIT < CALL_DEPTH_LIMIT
                        };
                        if !allowed || call.callee == NONE {
                            regs[dst] = Value::Null;
                            check!(at);
                        } else {
                            let callee = program.code(call.callee);
                            ensure(regs, dst + callee.registers, &mut high);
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
                            continue 'exec;
                        }
                    }
                    Op::Each { op, first, site, at } => {
                        let call = &program.calls[site as usize];
                        let dst = fp + first as usize;
                        let source = mem::take(&mut regs[dst]);
                        let initial = if call.reduce { mem::take(&mut regs[dst + 1]) } else { Value::Null };
                        if depth % TAIL_DEPTH_UNIT >= CALL_DEPTH_LIMIT || call.callee == NONE {
                            regs[dst] = Value::Null;
                            check!(at);
                        } else {
                            let items = match source {
                                Value::List(items) => items,
                                Value::Record(r) => Rc::new(r.iter().map(|(k, v)| vm::entry(k, v)).collect()),
                                _ => Rc::new(Vec::new()),
                            };
                            let body = program.code(call.callee);
                            ensure(regs, dst + body.registers, &mut high);
                            for (j, src) in call.copies.iter().enumerate() {
                                let v = get!(*src).clone();
                                regs[dst + j] = v;
                            }
                            let x = dst + call.copies.len() + usize::from(call.reduce);
                            if call.reduce {
                                regs[x - 1] = initial;
                            }
                            regs[x] = Value::Null;
                            regs[x + 1] = Value::Null;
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
                                regs[dst] = iteration.finish(regs);
                                check!(at);
                            } else {
                                regs[x] = iteration.items[0].clone();
                                regs[x + 1] = Value::Int(0);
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
                                    each: Some(Box::new(iteration)),
                                });
                                depth += 1;
                                id = call.callee;
                                code = body;
                                fp = dst;
                                pc = 0;
                                continue 'exec;
                            }
                        }
                    }
                    Op::Frame { base, size } => {
                        for i in 0..size as usize {
                            regs[fp + base as usize + i] = locals.get(i).cloned().unwrap_or_default();
                        }
                    }
                    Op::FrameCopy { base, from, count, size } => {
                        for i in 0..size as usize {
                            let v = if i < count as usize { regs[fp + from as usize + i].clone() } else { Value::Null };
                            regs[fp + base as usize + i] = v;
                        }
                    }
                    Op::Return { src } => break 'exec get!(src).clone(),
                    Op::ReturnTake { reg } => break 'exec mem::take(&mut regs[fp + reg as usize]),
                }
                pc += 1;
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
                            EachOp::Reduce => regs[it.x - 1] = r,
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
                        regs[it.x] = it.items[i].clone();
                        regs[it.x + 1] = Value::Int(i as i64);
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
                            (Step::End, Some(it)) => it.finish(regs),
                            (Step::Done(result), _) => result,
                            _ => unreachable!(),
                        };
                        regs[caller.dst] = result;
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
        Gt => Value::Bool(x > y),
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
