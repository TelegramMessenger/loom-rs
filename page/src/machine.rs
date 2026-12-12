use std::mem;
use std::rc::Rc;

use crate::vm::{self, STACK_LIMIT, STEP_LIMIT, STRING_LIMIT};
use crate::{BinaryOp, Builtin, Expr, Instr, Record, Shape, UnaryOp, Value, builtins, limits};

const DETACHED: u32 = u32::MAX;
const MISSING: u32 = u32::MAX;
const UNCHECKED: u32 = u32::MAX;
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
    Frame { base: u16, size: u16 },
    Return { src: Src },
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

pub struct Program {
    codes: Vec<Option<Code>>,
    constants: Vec<Constant>,
    names: Vec<Box<str>>,
    records: Vec<RecordSite>,
    registers: usize,
}

impl Program {
    pub fn prepare(exprs: &[Expr]) -> Program {
        let mut program = Program {
            codes: Vec::new(),
            constants: vec![Constant::Null],
            names: Vec::new(),
            records: Vec::new(),
            registers: 0,
        };
        for expr in exprs {
            let code = lower(&expr.code, &mut program);
            if let Some(code) = &code {
                program.registers = program.registers.max(code.registers);
            }
            program.codes.push(code);
        }
        program
    }

    pub fn is_prepared(&self, index: usize) -> bool {
        matches!(self.codes.get(index), Some(Some(_)))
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
        | Instr::Binary(Add | Eq | Ne | Lt | Le | Gt | Ge) => DYNAMIC,
        _ => 0,
    }
}

fn states(code: &[Instr]) -> Option<Vec<Option<State>>> {
    let n = code.len();
    let mut states: Vec<Option<State>> = vec![None; n];
    if n == 0 {
        return Some(states);
    }
    states[0] = Some(State { depth: 0, bottom: 0, frame: None });
    for pc in 0..n {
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
            Instr::Call(_, argc) | Instr::Host(_, argc) => next.depth = take(*argc as usize),
            Instr::Concat(count) | Instr::MakeList(count) => next.depth = take(*count as usize),
            Instr::MakeRecord(keys) => next.depth = take(keys.len()),
            Instr::Frame(size) => {
                if state.frame.is_some() {
                    return None;
                }
                let base = state.bottom + state.depth;
                next.frame = Some((base, u16::from(*size)));
                next.bottom = base + u16::from(*size);
                next.depth = 0;
            }
            Instr::Store(index) => {
                if let Some((_, size)) = state.frame
                    && u16::from(*index) >= size
                {
                    return None;
                }
                next.depth = d.saturating_sub(1) as u16;
            }
            Instr::Apply(..) | Instr::Each(..) => return None,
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
        match &code[pc] {
            Instr::Jump(t) | Instr::JumpIfFalse(t) => {
                if *t >= 0 && (*t as usize) <= pc {
                    return None;
                }
                if *t >= 0 && (*t as usize) < n && !reach(*t as usize) {
                    return None;
                }
            }
            _ => {}
        }
        if !matches!(code[pc], Instr::Jump(_)) && pc + 1 < n && !reach(pc + 1) {
            return None;
        }
    }
    Some(states)
}

struct Lowering<'a> {
    program: &'a mut Program,
    ops: Vec<Op>,
    sym: Vec<Src>,
    bottom: u16,
    frame: Option<(u16, u16)>,
}

impl Lowering<'_> {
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
            Instr::Frame(size) => {
                let base = self.top();
                self.ops.push(Op::Frame { base, size: u16::from(*size) });
                self.frame = Some((base, u16::from(*size)));
                self.bottom = base + u16::from(*size);
                self.sym.clear();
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
            Instr::Jump(_) | Instr::JumpIfFalse(_) | Instr::Apply(..) | Instr::Each(..) => return None,
        }
        Some(())
    }
}

fn lower(code: &[Instr], program: &mut Program) -> Option<Code> {
    let n = code.len();
    let states = states(code)?;
    let fast = vm::is_fast(code);
    let mut leader = vec![false; n + 1];
    if n > 0 {
        leader[0] = true;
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
    let mut lowering = Lowering { program, ops: Vec::new(), sym: Vec::new(), bottom: 0, frame: None };
    let mut starts = vec![u32::MAX; n];
    let mut patches: Vec<(usize, usize)> = Vec::new();
    let mut pc = 0;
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
                    let src = lowering.result();
                    lowering.ops.push(Op::Return { src });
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
                    let src = lowering.result();
                    lowering.ops.push(Op::Return { src });
                }
            }
            _ => {
                if end + 1 == n {
                    let src = lowering.result();
                    lowering.ops.push(Op::Return { src });
                } else {
                    lowering.materialize_all();
                }
            }
        }
        pc = end + 1;
    }
    if n == 0 {
        lowering.ops.push(Op::Return { src: NULL });
    }
    let registers = lowering.ops.iter().map(|op| highest(op, &lowering.program.records)).max().unwrap_or(0) + 1;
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

fn highest(op: &Op, records: &[RecordSite]) -> usize {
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
        Op::MakeRecord { first, site, .. } => *first as usize + records[*site as usize].count as usize,
        Op::Frame { base, size } => *base as usize + *size as usize,
        Op::Return { src } => reg(src),
        Op::Charge { .. } | Op::Jump { .. } => 0,
    }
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

pub struct Machine {
    registers: Vec<Value>,
    constants: Vec<Value>,
    fields: Vec<(u32, u32)>,
    shapes: Vec<Option<Rc<Shape>>>,
    text: String,
    stack: Vec<Value>,
}

impl Machine {
    pub fn new(program: &Program) -> Machine {
        Machine {
            registers: vec![Value::Null; program.registers],
            constants: program.constants.iter().map(Constant::value).collect(),
            fields: vec![(0, 0); program.names.len()],
            shapes: vec![None; program.records.len()],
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
        match program.codes.get(index) {
            Some(Some(code)) => {
                let (value, steps) = self.run(program, code, slots, locals);
                *work += steps;
                value
            }
            _ => vm::eval_in(&exprs[index], slots, locals, exprs, work, &mut self.stack),
        }
    }

    fn run(&mut self, program: &Program, code: &Code, slots: &[Value], locals: &[Value]) -> (Value, i64) {
        let Machine { registers: regs, constants, fields, shapes, text, .. } = self;
        let ops = &code.ops;
        let mut pc = 0usize;
        let mut steps = 0i64;
        let mut limit = i64::MAX;
        macro_rules! get {
            ($src:expr) => {
                match $src {
                    Src::Reg(r) => &regs[r as usize],
                    Src::Const(c) => &constants[c as usize],
                    Src::Slot(s) => slots.get(s as usize).unwrap_or(&constants[0]),
                    Src::Local(l) => locals.get(l as usize).unwrap_or(&constants[0]),
                }
            };
        }
        macro_rules! check {
            ($at:expr) => {
                if steps > limit {
                    let at = $at as usize;
                    if code.after[at] != 0
                        && let Some(s) = crossing(code, at + 1, steps - i64::from(code.after[at]))
                    {
                        steps = s;
                        break Value::Null;
                    }
                }
            };
        }
        let value = loop {
            match ops[pc] {
                Op::Charge { steps: k, at, slack } => {
                    steps += i64::from(k);
                    limit = if slack == UNCHECKED { i64::MAX } else { STEP_LIMIT + i64::from(slack) };
                    if steps > limit
                        && let Some(s) = crossing(code, at as usize, steps - i64::from(k))
                    {
                        steps = s;
                        break Value::Null;
                    }
                }
                Op::Move { dst, src } => {
                    let v = get!(src).clone();
                    regs[dst as usize] = v;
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
                    regs[dst as usize] = v;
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
                    regs[dst as usize] = v;
                    check!(at);
                }
                Op::Not { dst, src } => {
                    let v = Value::Bool(!get!(src).is_truthy());
                    regs[dst as usize] = v;
                }
                Op::Neg { dst, src } => {
                    let v = match get!(src) {
                        Value::Int(i) => Value::Int(0i64.wrapping_sub(*i)),
                        other => Value::Double(-other.as_double().unwrap_or(0.0)),
                    };
                    regs[dst as usize] = v;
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
                    regs[dst as usize] = v;
                    check!(at);
                }
                Op::Jump { to } => {
                    pc = to as usize;
                    continue;
                }
                Op::JumpIfFalse { cond, to } => {
                    if !get!(cond).is_truthy() {
                        pc = to as usize;
                        continue;
                    }
                }
                Op::ReturnIfFalse { cond, src } => {
                    if !get!(cond).is_truthy() {
                        break get!(src).clone();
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
                    regs[dst as usize] = v;
                    check!(at);
                }
                Op::Call { f, first, count, at } => {
                    let first = first as usize;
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
                    let first = first as usize;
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
                    let first = first as usize;
                    let items: Vec<Value> = regs[first..first + count as usize].iter_mut().map(mem::take).collect();
                    let made = Value::list(items);
                    let nodes = vm::consumed(&made);
                    steps += (nodes >> 4) as i64;
                    regs[first] = if nodes <= limits::VALUE_NODES { made } else { Value::Null };
                    check!(at);
                }
                Op::MakeRecord { first, site, at } => {
                    let first = first as usize;
                    let record = &program.records[site as usize];
                    let shape = shapes[site as usize]
                        .get_or_insert_with(|| Shape::of_sorted(record.keys.iter().map(|k| Rc::from(&**k)).collect()))
                        .clone();
                    let values: Vec<Value> =
                        record.order.iter().map(|&o| mem::take(&mut regs[first + o as usize])).collect();
                    let made = Value::Record(Record::new(shape, values));
                    let nodes = vm::consumed(&made);
                    steps += (nodes >> 4) as i64;
                    regs[first] = if nodes <= limits::VALUE_NODES { made } else { Value::Null };
                    check!(at);
                }
                Op::Frame { base, size } => {
                    for i in 0..size as usize {
                        regs[base as usize + i] = locals.get(i).cloned().unwrap_or_default();
                    }
                }
                Op::Return { src } => {
                    break match src {
                        Src::Reg(r) => mem::take(&mut regs[r as usize]),
                        other => get!(other).clone(),
                    };
                }
            }
            pc += 1;
        };
        for r in &mut regs[..code.registers] {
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
