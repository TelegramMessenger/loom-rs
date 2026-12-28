use std::collections::{HashMap, HashSet};
use std::mem;
use std::rc::Rc;

use crate::{
    Action, ActionOp, AwaitBranch, AwaitSite, BinaryOp, Builtin, Change, Component, ComponentValue, Document, EachOp,
    Expr, Extra, FaultCode, FaultPlace, FirstOf, FirstValue, Handler, Instr, Node, NodeKind, Overlap, Prop, PropKey,
    PropValue, Record, Shape, Source, StateSlot, TimerKind, TimerTarget, UnaryOp, Value, document::ENGINE_NAMES,
    limits,
};

mod reach;

pub const MAGIC: &[u8; 4] = b"LMPG";
pub const VERSION: u16 = 7;
const PLACED_VERSION: u16 = 6;
const EXTENDED_VERSION: u16 = 5;
const WIDE_VERSION: u16 = 4;
const NARROW_VERSION: u16 = 3;
pub const VALUE_TAG_BITS: u32 = 2;
pub const ENCODABLE_KEYS: usize = 1 << (16 - VALUE_TAG_BITS);

pub const MAX_BYTES: usize = 16 << 20;
const MAX_NODES: usize = 200_000;
const MAX_EXPRS: usize = 200_000;
const MAX_STRINGS: usize = 200_000;
const MAX_SHAPES: usize = 16_384;
const MAX_DEPTH: usize = 128;
const MAX_STATE: usize = 4096;
const MAX_FUNCTIONS: usize = 1024;
const MAX_CODE: usize = 4096;
const MAX_OPS: usize = 1024;
const MAX_ACTION_DEPTH: usize = 16;
const MAX_HANDLERS: usize = 256;
const MAX_SOURCES: usize = 64;
const MAX_CHANGES: usize = 256;
const MAX_PLACES: usize = 1 << 16;
const MAX_COMPONENTS: usize = 4096;
const MAX_FILE_NAME: usize = 4096;
const MAX_META: usize = 64;
const MAX_PROPS: usize = 64;

const UNARY: [UnaryOp; 2] = [UnaryOp::Not, UnaryOp::Neg];
const BINARY: [BinaryOp; 14] = [
    BinaryOp::Add,
    BinaryOp::Sub,
    BinaryOp::Mul,
    BinaryOp::Div,
    BinaryOp::Mod,
    BinaryOp::Eq,
    BinaryOp::Ne,
    BinaryOp::Lt,
    BinaryOp::Le,
    BinaryOp::Gt,
    BinaryOp::Ge,
    BinaryOp::And,
    BinaryOp::Or,
    BinaryOp::Coalesce,
];
const EACH: [EachOp; 13] = [
    EachOp::Map,
    EachOp::Filter,
    EachOp::Sum,
    EachOp::SortBy,
    EachOp::Any,
    EachOp::All,
    EachOp::Count,
    EachOp::Find,
    EachOp::FindIndex,
    EachOp::MinBy,
    EachOp::MaxBy,
    EachOp::Reduce,
    EachOp::GroupBy,
];
const TIMERS: [TimerKind; 4] = [TimerKind::After, TimerKind::Every, TimerKind::Debounce, TimerKind::Throttle];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError {
    pub message: String,
    pub offset: usize,
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at byte {}", self.message, self.offset)
    }
}

type Result<T> = std::result::Result<T, LoadError>;

#[derive(Default)]
struct Writer {
    body: Vec<u8>,
    strings: Vec<Rc<str>>,
    string_index: HashMap<Rc<str>, usize>,
    shapes: Vec<Vec<usize>>,
    shape_index: HashMap<Vec<usize>, usize>,
    wide: bool,
    extended: bool,
    placed: bool,
    has_components: bool,
}

impl Writer {
    fn prop_key(&mut self, key: PropKey) -> u8 {
        let raw = key as u16;
        let high = (raw >> 8) as u8;
        self.wide |= high != 0;
        self.body.push(raw as u8);
        high << VALUE_TAG_BITS
    }

    fn uint(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.body.push((v as u8) | 0x80);
            v >>= 7;
        }
        self.body.push(v as u8);
    }

    fn sint(&mut self, v: i64) {
        self.uint(((v << 1) ^ (v >> 63)) as u64);
    }

    fn index(&mut self, v: i32) {
        self.uint(v as u32 as u64);
    }

    fn string(&mut self, s: &Rc<str>) {
        let next = self.strings.len();
        let index = *self.string_index.entry(s.clone()).or_insert(next);
        if index == next {
            self.strings.push(s.clone());
        }
        self.uint(index as u64);
    }

    fn value(&mut self, v: &Value) {
        match v {
            Value::Null | Value::LongList(_) => self.body.push(0),
            Value::Bool(false) => self.body.push(1),
            Value::Bool(true) => self.body.push(2),
            Value::Int(i) => {
                self.body.push(3);
                self.sint(*i);
            }
            Value::Double(d) => {
                self.body.push(4);
                self.body.extend_from_slice(&d.to_bits().to_le_bytes());
            }
            Value::String(s) => {
                self.body.push(5);
                self.string(s);
            }
            Value::List(items) => {
                self.body.push(6);
                self.uint(items.len() as u64);
                for item in items.iter() {
                    self.value(item);
                }
            }
            Value::Record(r) if r.is_empty() => {
                self.body.push(7);
                self.uint(0);
            }
            Value::Record(r) => {
                let keys: Vec<usize> = r
                    .shape()
                    .keys()
                    .iter()
                    .map(|k| {
                        let next = self.strings.len();
                        let index = *self.string_index.entry(k.clone()).or_insert(next);
                        if index == next {
                            self.strings.push(k.clone());
                        }
                        index
                    })
                    .collect();
                let next = self.shapes.len();
                let shape = *self.shape_index.entry(keys.clone()).or_insert(next);
                if shape == next {
                    self.shapes.push(keys);
                }
                self.body.push(8);
                self.uint(shape as u64);
                for item in r.values() {
                    self.value(item);
                }
            }
        }
    }

    fn instr(&mut self, i: &Instr) {
        match i {
            Instr::Push(v) => {
                self.body.push(0);
                self.value(v);
            }
            Instr::Slot(s) => {
                self.body.push(1);
                self.index(*s);
            }
            Instr::Local(l) => {
                self.body.push(2);
                self.index(*l);
            }
            Instr::Field(f) => {
                self.body.push(3);
                self.string(f);
            }
            Instr::Index => self.body.push(4),
            Instr::Unary(op) => self.body.extend([5, *op as u8]),
            Instr::Binary(op) => self.body.extend([6, *op as u8]),
            Instr::Jump(t) => {
                self.body.push(7);
                self.index(*t);
            }
            Instr::JumpIfFalse(t) => {
                self.body.push(8);
                self.index(*t);
            }
            Instr::Call(f, argc) => self.body.extend([9, *f as u8, *argc]),
            Instr::Concat(n) => {
                self.body.push(10);
                self.uint(u64::from(*n));
            }
            Instr::MakeList(n) => {
                self.body.push(11);
                self.uint(u64::from(*n));
            }
            Instr::MakeRecord(keys) => {
                self.body.push(12);
                self.uint(keys.len() as u64);
                for k in keys.iter() {
                    self.string(k);
                }
            }
            Instr::Host(f, argc) => {
                self.body.push(13);
                self.index(*f);
                self.body.push(*argc);
            }
            Instr::Apply(f, argc) => {
                self.body.push(14);
                self.index(*f);
                self.body.push(*argc);
            }
            Instr::Each(op, f, base) => {
                self.body.extend([15, *op as u8]);
                self.index(*f);
                self.body.push(*base);
            }
            Instr::Frame(n) => self.body.extend([16, *n]),
            Instr::Store(n) => self.body.extend([17, *n]),
            Instr::LocalField(l, f) => {
                self.body.push(18);
                self.index(*l);
                self.string(f);
            }
            Instr::LocalIndex(l, k) => {
                self.body.push(19);
                self.index(*l);
                self.index(*k);
            }
            Instr::Lifted(l, node) => {
                self.body.push(20);
                self.index(*l);
                self.index(*node);
            }
            Instr::PageSlot(s) => {
                self.body.push(21);
                self.index(*s);
            }
        }
    }

    fn optional(&mut self, v: i32) {
        self.uint((i64::from(v) + 1) as u64);
    }

    fn args(&mut self, args: &[i32]) {
        self.uint(args.len() as u64);
        for a in args {
            self.index(*a);
        }
    }

    fn site(&mut self, site: &AwaitSite) {
        self.optional(site.timeout);
        self.uint(u64::from(site.waits));
        self.optional(site.result_local);
        self.optional(site.resume);
        self.optional(site.catch_local);
        self.optional(site.on_error);
    }

    fn ops(&mut self, ops: &[ActionOp]) {
        self.uint(ops.len() as u64);
        for op in ops {
            match op {
                ActionOp::Set { slot, expr } => {
                    self.body.push(0);
                    self.index(*slot);
                    self.index(*expr);
                }
                ActionOp::Append { slot, expr } => {
                    self.body.push(1);
                    self.index(*slot);
                    self.index(*expr);
                }
                ActionOp::Remove { slot, index } => {
                    self.body.push(2);
                    self.index(*slot);
                    self.index(*index);
                }
                ActionOp::Toggle { slot } => {
                    self.body.push(3);
                    self.index(*slot);
                }
                ActionOp::Emit { name, args } => {
                    self.body.push(4);
                    self.string(name);
                    self.args(args);
                }
                ActionOp::SetField { slot, index, field, expr } => {
                    self.body.push(5);
                    self.index(*slot);
                    self.index(*index);
                    self.string(field);
                    self.index(*expr);
                }
                ActionOp::Animate { duration, curve, ops } => {
                    self.extended |= curve.is_some();
                    self.body.push(if curve.is_some() { 17 } else { 6 });
                    self.index(*duration);
                    if let Some(curve) = curve {
                        self.index(*curve);
                    }
                    self.ops(ops);
                }
                ActionOp::IfElse { cond, then, otherwise } => {
                    self.body.push(7);
                    self.index(*cond);
                    self.ops(then);
                    self.ops(otherwise);
                }
                ActionOp::Host { function, args } => {
                    self.body.push(8);
                    self.index(*function);
                    self.args(args);
                }
                ActionOp::Bind { expr } => {
                    self.body.push(9);
                    self.index(*expr);
                }
                ActionOp::SetLocal { index, expr } => {
                    self.body.push(10);
                    self.index(*index);
                    self.index(*expr);
                }
                ActionOp::SetIndex { slot, index, expr } => {
                    self.body.push(11);
                    self.index(*slot);
                    self.index(*index);
                    self.index(*expr);
                }
                ActionOp::Timer { kind, key, delay, target, ops } => {
                    self.body.extend([12, *kind as u8]);
                    self.index(*delay);
                    self.optional(key.unwrap_or(-1));
                    match target {
                        TimerTarget::Discard => self.body.push(0),
                        TimerTarget::Bind => self.body.push(1),
                        TimerTarget::Local(l) => {
                            self.body.push(2);
                            self.index(*l);
                        }
                        TimerTarget::State(s) => {
                            self.body.push(3);
                            self.index(*s);
                        }
                    }
                    self.ops(ops);
                }
                ActionOp::CancelTimer { expr } => {
                    self.body.push(13);
                    self.index(*expr);
                }
                ActionOp::AwaitHost { function, args, site } => {
                    self.body.push(14);
                    self.index(*function);
                    self.args(args);
                    self.site(site);
                }
                ActionOp::Jump { action } => {
                    self.body.push(15);
                    self.index(*action);
                }
                ActionOp::AwaitGroup { race, branches, site } => {
                    self.body.extend([16, u8::from(*race)]);
                    self.uint(branches.len() as u64);
                    for b in branches {
                        self.index(b.function);
                        self.args(&b.args);
                    }
                    self.site(site);
                }
            }
        }
    }

    fn component(&mut self, component: &Component) {
        self.string(&component.name);
        self.index(component.root);
        self.uint(component.given.len() as u64);
        for name in &component.given {
            self.string(name);
        }
        self.uint(component.values.len() as u64);
        for one in &component.values {
            self.string(&one.name);
            match &one.first {
                FirstOf::Constant(value) => {
                    self.body.push(0);
                    self.value(value);
                }
                FirstOf::Expr(expr) => {
                    self.body.push(if one.follows { 2 } else { 1 });
                    self.index(*expr);
                }
            }
        }
    }

    fn document(&mut self, d: &Document) {
        self.string(&d.title);
        self.uint(d.state.len() as u64);
        for s in &d.state {
            self.string(&s.name);
            self.value(&s.initial);
        }
        self.uint(d.functions.len() as u64);
        for f in &d.functions {
            self.string(f);
        }
        self.uint(d.exprs.len() as u64);
        for e in &d.exprs {
            self.uint(e.code.len() as u64);
            for i in &e.code {
                self.instr(i);
            }
        }
        self.uint(d.actions.len() as u64);
        for a in &d.actions {
            self.extended |= a.overlap == Overlap::Latest;
            self.body.push(a.overlap as u8);
            self.ops(&a.ops);
        }
        self.uint(d.nodes.len() as u64);
        for n in &d.nodes {
            self.body.extend([n.kind as u8, n.locals]);
            self.uint(n.props.len() as u64);
            for p in &n.props {
                let high = self.prop_key(p.key);
                match &p.value {
                    PropValue::Constant(v) => {
                        self.body.push(high);
                        self.value(v);
                    }
                    PropValue::Expr(i) => {
                        self.body.push(high | 1);
                        self.index(*i);
                    }
                    PropValue::Binding(i) => {
                        self.body.push(high | 2);
                        self.index(*i);
                    }
                    PropValue::Action(i) => {
                        self.body.push(high | 3);
                        self.index(*i);
                    }
                }
            }
            self.args(&n.children);
        }
        self.index(d.root);
        self.uint(d.handlers.len() as u64);
        for h in &d.handlers {
            self.string(&h.name);
            self.uint(h.parameters as u64);
            self.index(h.action);
        }
        self.uint(d.sources.len() as u64);
        for s in &d.sources {
            self.index(s.slot);
            self.index(s.function);
            self.args(&s.args);
        }
        self.value(&Value::Record(d.meta.clone()));
        let none = Extra::default();
        let extra = d.extra.as_deref().unwrap_or(&none);
        self.extended |= *extra != none;
        if self.extended {
            self.args(&extra.needed);
            self.uint(extra.first.len() as u64);
            for f in &extra.first {
                self.index(f.slot);
                self.index(f.expr);
            }
            self.uint(extra.changes.len() as u64);
            for c in &extra.changes {
                self.index(c.source);
                self.index(c.action);
                self.body.push(u8::from(c.takes_values));
            }
            self.body.push(u8::from(extra.own_names));
            self.optional(extra.time.unwrap_or(-1));
            self.body.push(u8::from(extra.sleeps_give_nothing));
        }
        self.has_components = !extra.components.is_empty();
        self.placed = self.has_components || !extra.places.is_empty();
        if self.placed {
            self.uint(extra.places.len() as u64);
            for p in extra.places.iter() {
                let (kind, index, at) = match p.code {
                    FaultCode::Index { expr, at } => (0, expr, Some(at)),
                    FaultCode::Write { action, op } => (1, action, Some(op)),
                    FaultCode::Loop { action } => (2, action, None),
                    FaultCode::Expression { expr } => (3, expr, None),
                };
                self.body.push(kind);
                self.index(index);
                if let Some(at) = at {
                    self.uint(u64::from(at));
                }
                self.string(&p.component);
                self.string(&p.file);
                self.uint(u64::from(p.line));
            }
        }
        if self.has_components {
            self.uint(extra.components.len() as u64);
            for component in &extra.components {
                self.component(component);
            }
        }
    }
}

pub fn write(document: &Document) -> Vec<u8> {
    let mut w = Writer::default();
    w.document(document);
    let body = std::mem::take(&mut w.body);
    w.body.extend_from_slice(MAGIC);
    let version = match (w.placed, w.extended, w.wide) {
        _ if w.has_components => VERSION,
        (true, ..) => PLACED_VERSION,
        (_, true, _) => EXTENDED_VERSION,
        (.., true) => WIDE_VERSION,
        _ => NARROW_VERSION,
    };
    w.body.extend_from_slice(&version.to_le_bytes());
    w.uint(w.strings.len() as u64);
    for s in std::mem::take(&mut w.strings) {
        w.uint(s.len() as u64);
        w.body.extend_from_slice(s.as_bytes());
    }
    w.uint(w.shapes.len() as u64);
    for keys in std::mem::take(&mut w.shapes) {
        w.uint(keys.len() as u64);
        for k in keys {
            w.uint(k as u64);
        }
    }
    w.body.extend_from_slice(&body);
    w.body
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
    strings: Vec<Rc<str>>,
    shapes: Vec<Rc<Shape>>,
    remaining_values: usize,
    remaining_instructions: usize,
    depth: usize,
    version: u16,
}

struct Counts {
    state: usize,
    page_state: usize,
    functions: usize,
    exprs: usize,
    actions: usize,
    sources: usize,
}

impl<'a> Reader<'a> {
    fn fail<T>(&self, message: impl Into<String>) -> Result<T> {
        Err(LoadError { message: message.into(), offset: self.pos })
    }

    fn u8(&mut self) -> Result<u8> {
        let Some(&b) = self.bytes.get(self.pos) else { return self.fail("unexpected end") };
        self.pos += 1;
        Ok(b)
    }

    fn varint(&mut self) -> Result<u64> {
        let mut result = 0u64;
        let mut shift = 0;
        loop {
            let b = self.u8()?;
            if shift == 63 && b > 1 {
                return self.fail("varint overflow");
            }
            result |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(result);
            }
            shift += 7;
            if shift > 63 {
                return self.fail("varint too long");
            }
        }
    }

    fn uint(&mut self, max: usize) -> Result<usize> {
        let v = self.varint()?;
        if v > max as u64 {
            return self.fail(format!("{v} is over the limit of {max}"));
        }
        Ok(v as usize)
    }

    fn sint(&mut self) -> Result<i64> {
        let v = self.varint()?;
        Ok(((v >> 1) as i64) ^ -((v & 1) as i64))
    }

    fn index(&mut self, below: usize) -> Result<i32> {
        let v = self.varint()?;
        if v >= below as u64 {
            return self.fail(format!("index {v} is out of range {below}"));
        }
        Ok(v as i32)
    }

    fn optional(&mut self, below: usize) -> Result<i32> {
        Ok(self.uint(below)? as i32 - 1)
    }

    fn string(&mut self) -> Result<Rc<str>> {
        let i = self.varint()?;
        match self.strings.get(i as usize) {
            Some(s) if i < self.strings.len() as u64 => Ok(s.clone()),
            _ => self.fail(format!("string {i} doesn't exist")),
        }
    }

    fn count(&mut self, max: usize) -> Result<usize> {
        let n = self.uint(max)?;
        if n > self.bytes.len() - self.pos {
            return self.fail("count past the end");
        }
        Ok(n)
    }

    fn charge(&mut self, n: usize) -> Result<()> {
        if n > self.remaining_instructions {
            return self.fail("too many instructions");
        }
        self.remaining_instructions -= n;
        Ok(())
    }

    fn tables(&mut self) -> Result<()> {
        let count = self.count(MAX_STRINGS)?;
        self.strings.reserve(count);
        for _ in 0..count {
            let len = self.uint(limits::STRING_BYTES)?;
            if len > self.bytes.len() - self.pos {
                return self.fail("string past the end");
            }
            let Ok(text) = std::str::from_utf8(&self.bytes[self.pos..self.pos + len]) else {
                return self.fail("bad UTF-8");
            };
            self.strings.push(Rc::from(text));
            self.pos += len;
        }
        let count = self.count(MAX_SHAPES)?;
        let mut keys_left = MAX_STRINGS;
        for _ in 0..count {
            let n = self.count(limits::COLLECTION_ITEMS)?;
            if n == 0 || n > keys_left {
                return self.fail("bad shape");
            }
            keys_left -= n;
            let mut keys: Vec<Rc<str>> = Vec::with_capacity(n);
            for _ in 0..n {
                let k = self.string()?;
                if keys.last().is_some_and(|last| *last >= k) {
                    return self.fail("shape keys aren't sorted");
                }
                keys.push(k);
            }
            self.shapes.push(Shape::of_sorted(keys));
        }
        Ok(())
    }

    fn value(&mut self) -> Result<Value> {
        if self.remaining_values == 0 {
            return self.fail("too many constant values");
        }
        self.remaining_values -= 1;
        if self.depth >= MAX_DEPTH {
            return self.fail("value too deep");
        }
        self.depth += 1;
        let v = self.value_inner();
        self.depth -= 1;
        v
    }

    fn value_inner(&mut self) -> Result<Value> {
        Ok(match self.u8()? {
            0 => Value::Null,
            1 => Value::Bool(false),
            2 => Value::Bool(true),
            3 => Value::Int(self.sint()?),
            4 => {
                let Some(bytes) = self.bytes.get(self.pos..self.pos + 8) else { return self.fail("unexpected end") };
                let bits = u64::from_le_bytes(bytes.try_into().unwrap_or_default());
                self.pos += 8;
                Value::Double(f64::from_bits(bits))
            }
            5 => Value::String(self.string()?),
            6 => {
                let n = self.count(limits::COLLECTION_ITEMS)?;
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.value()?);
                }
                Value::list(items)
            }
            7 => {
                if self.uint(0)? != 0 {
                    return self.fail("bad record");
                }
                Value::Record(Record::empty())
            }
            8 => {
                let i = self.varint()?;
                let Some(shape) = self.shapes.get(i as usize).filter(|_| i < self.shapes.len() as u64).cloned() else {
                    return self.fail(format!("shape {i} doesn't exist"));
                };
                let mut values = Vec::with_capacity(shape.len());
                for _ in 0..shape.len() {
                    values.push(self.value()?);
                }
                Value::Record(Record::new(shape, values))
            }
            _ => return self.fail("bad value tag"),
        })
    }

    fn instr(&mut self, c: &Counts) -> Result<Instr> {
        Ok(match self.u8()? {
            0 => Instr::Push(self.value()?),
            1 => Instr::Slot(self.index(c.state)?),
            2 => Instr::Local(self.uint(limits::ACTION_LOCALS)? as i32),
            3 => Instr::Field(self.string()?),
            4 => Instr::Index,
            5 => match UNARY.get(usize::from(self.u8()?)) {
                Some(op) => Instr::Unary(*op),
                None => return self.fail("bad unary operator"),
            },
            6 => match BINARY.get(usize::from(self.u8()?)) {
                Some(op) => Instr::Binary(*op),
                None => return self.fail("bad binary operator"),
            },
            7 => Instr::Jump(self.uint(MAX_CODE)? as i32),
            8 => Instr::JumpIfFalse(self.uint(MAX_CODE)? as i32),
            9 => {
                let Some(f) = Builtin::ALL.get(usize::from(self.u8()?)) else { return self.fail("bad built-in") };
                Instr::Call(*f, self.u8()?)
            }
            10 => Instr::Concat(self.uint(MAX_CODE)? as u16),
            11 => Instr::MakeList(self.uint(MAX_CODE)? as u16),
            12 => {
                let n = self.count(256)?;
                let mut keys = Vec::with_capacity(n);
                for _ in 0..n {
                    keys.push(self.string()?);
                }
                Instr::MakeRecord(keys.into())
            }
            13 => {
                let f = self.index(c.functions)?;
                let argc = self.u8()?;
                if argc > 16 {
                    return self.fail("too many arguments");
                }
                Instr::Host(f, argc)
            }
            14 => {
                let f = self.index(c.exprs)?;
                let argc = self.u8()?;
                if argc > 64 {
                    return self.fail("too many arguments");
                }
                Instr::Apply(f, argc)
            }
            15 => {
                let Some(op) = EACH.get(usize::from(self.u8()?)).copied() else { return self.fail("bad each") };
                Instr::Each(op, self.index(c.exprs)?, self.u8()?)
            }
            16 => {
                let n = self.u8()?;
                if n > 64 {
                    return self.fail("frame too large");
                }
                Instr::Frame(n)
            }
            17 => {
                let n = self.u8()?;
                if n >= 64 {
                    return self.fail("bad store");
                }
                Instr::Store(n)
            }
            18 => Instr::LocalField(self.uint(limits::ACTION_LOCALS)? as i32, self.string()?),
            19 => Instr::LocalIndex(self.uint(limits::ACTION_LOCALS)? as i32, self.uint(i32::MAX as usize)? as i32),
            20 => Instr::Lifted(self.uint(limits::ACTION_LOCALS)? as i32, self.uint(i32::MAX as usize)? as i32),
            21 if self.version >= VERSION => Instr::PageSlot(self.index(c.page_state)?),
            _ => return self.fail("bad instruction"),
        })
    }

    fn args(&mut self, max: usize, below: usize) -> Result<Vec<i32>> {
        let n = self.count(max)?;
        (0..n).map(|_| self.index(below)).collect()
    }

    fn site(&mut self, c: &Counts) -> Result<AwaitSite> {
        Ok(AwaitSite {
            timeout: self.optional(c.exprs)?,
            waits: self.uint(2)? == 1,
            result_local: self.optional(limits::ACTION_LOCALS)?,
            resume: self.optional(c.actions)?,
            catch_local: self.optional(limits::ACTION_LOCALS)?,
            on_error: self.optional(c.actions)?,
        })
    }

    fn ops(&mut self, c: &Counts, depth: usize) -> Result<Vec<ActionOp>> {
        if depth >= MAX_ACTION_DEPTH {
            return self.fail("actions too deep");
        }
        let n = self.count(MAX_OPS)?;
        self.charge(n)?;
        let mut ops = Vec::with_capacity(n);
        for _ in 0..n {
            ops.push(match self.u8()? {
                0 => ActionOp::Set { slot: self.index(c.state)?, expr: self.index(c.exprs)? },
                1 => ActionOp::Append { slot: self.index(c.state)?, expr: self.index(c.exprs)? },
                2 => ActionOp::Remove { slot: self.index(c.state)?, index: self.index(c.exprs)? },
                3 => ActionOp::Toggle { slot: self.index(c.state)? },
                4 => ActionOp::Emit { name: self.string()?, args: self.args(64, c.exprs)? },
                5 => ActionOp::SetField {
                    slot: self.index(c.state)?,
                    index: self.index(c.exprs)?,
                    field: self.string()?,
                    expr: self.index(c.exprs)?,
                },
                6 => {
                    ActionOp::Animate { duration: self.uint(60_000)? as i32, curve: None, ops: self.ops(c, depth + 1)? }
                }
                7 => ActionOp::IfElse {
                    cond: self.index(c.exprs)?,
                    then: self.ops(c, depth + 1)?,
                    otherwise: self.ops(c, depth + 1)?,
                },
                8 => ActionOp::Host { function: self.index(c.functions)?, args: self.args(16, c.exprs)? },
                9 => ActionOp::Bind { expr: self.index(c.exprs)? },
                10 => {
                    ActionOp::SetLocal { index: self.uint(limits::ACTION_LOCALS)? as i32, expr: self.index(c.exprs)? }
                }
                11 => ActionOp::SetIndex {
                    slot: self.index(c.state)?,
                    index: self.index(c.exprs)?,
                    expr: self.index(c.exprs)?,
                },
                12 => {
                    let Some(kind) = TIMERS.get(usize::from(self.u8()?)).copied() else {
                        return self.fail("bad timer kind");
                    };
                    let delay = self.index(c.exprs)?;
                    let key = self.optional(c.exprs)?;
                    if (key >= 0) != matches!(kind, TimerKind::Debounce | TimerKind::Throttle) {
                        return self.fail("bad timer key");
                    }
                    let target = match self.u8()? {
                        0 => TimerTarget::Discard,
                        1 => TimerTarget::Bind,
                        2 => TimerTarget::Local(self.uint(limits::ACTION_LOCALS)? as i32),
                        3 => TimerTarget::State(self.index(c.state)?),
                        _ => return self.fail("bad timer target"),
                    };
                    let ops = self.ops(c, depth + 1)?;
                    ActionOp::Timer { kind, key: (key >= 0).then_some(key), delay, target, ops }
                }
                13 => ActionOp::CancelTimer { expr: self.index(c.exprs)? },
                14 => ActionOp::AwaitHost {
                    function: self.index(c.functions)?,
                    args: self.args(16, c.exprs)?,
                    site: self.site(c)?,
                },
                15 => ActionOp::Jump { action: self.index(c.actions)? },
                16 => {
                    let mode = self.u8()?;
                    let count = self.count(8)?;
                    if mode > 1 || count < 2 {
                        return self.fail("bad await group");
                    }
                    let mut branches = Vec::with_capacity(count);
                    for _ in 0..count {
                        branches
                            .push(AwaitBranch { function: self.index(c.functions)?, args: self.args(16, c.exprs)? });
                    }
                    ActionOp::AwaitGroup { race: mode == 1, branches, site: self.site(c)? }
                }
                17 if self.version >= EXTENDED_VERSION => ActionOp::Animate {
                    duration: self.uint(60_000)? as i32,
                    curve: Some(self.index(c.exprs)?),
                    ops: self.ops(c, depth + 1)?,
                },
                _ => return self.fail("bad action op"),
            });
        }
        Ok(ops)
    }

    fn document(&mut self) -> Result<Document> {
        self.tables()?;
        let title = self.string()?;
        let state_count = self.count(MAX_STATE)?;
        let mut state = Vec::with_capacity(state_count);
        for _ in 0..state_count {
            state.push(StateSlot { name: self.string()?, initial: self.value()? });
        }
        let function_count = self.count(MAX_FUNCTIONS)?;
        let mut functions = Vec::with_capacity(function_count);
        for _ in 0..function_count {
            let name = self.string()?;
            if !valid_name(&name, 128, true) {
                return self.fail("bad function name");
            }
            functions.push(name);
        }
        let expr_count = self.count(MAX_EXPRS)?;
        let mut c = Counts {
            state: if self.version < VERSION { state_count } else { MAX_STATE },
            page_state: state_count,
            functions: function_count,
            exprs: expr_count,
            actions: 0,
            sources: 0,
        };
        let mut exprs = Vec::with_capacity(expr_count);
        for _ in 0..expr_count {
            let n = self.count(MAX_CODE)?;
            self.charge(n)?;
            let mut code = Vec::with_capacity(n);
            for _ in 0..n {
                code.push(self.instr(&c)?);
            }
            for (pc, i) in code.iter().enumerate() {
                if let Instr::Jump(t) | Instr::JumpIfFalse(t) = i
                    && (*t as usize <= pc || *t as usize > code.len())
                {
                    return self.fail("bad jump target");
                }
            }
            exprs.push(Expr::new(code));
        }
        Expr::link(&mut exprs);
        c.actions = self.count(MAX_EXPRS)?;
        let mut actions = Vec::with_capacity(c.actions);
        for _ in 0..c.actions {
            let overlap = match self.u8()? {
                0 => Overlap::Together,
                1 => Overlap::Exclusive,
                2 if self.version >= EXTENDED_VERSION => Overlap::Latest,
                _ => return self.fail("bad action"),
            };
            actions.push(Action { ops: self.ops(&c, 0)?, overlap });
        }
        let node_count = self.count(MAX_NODES)?;
        if node_count == 0 {
            return self.fail("no nodes");
        }
        let mut nodes = Vec::with_capacity(node_count);
        for _ in 0..node_count {
            let Some(kind) = NodeKind::ALL.get(usize::from(self.u8()?)).copied() else {
                return self.fail("bad node kind");
            };
            if kind == NodeKind::Component && self.version < VERSION {
                return self.fail("a component in an older file");
            }
            let locals = self.u8()?;
            let n = self.count(MAX_PROPS)?;
            let mut props = Vec::with_capacity(n);
            for _ in 0..n {
                let low = self.u8()?;
                let tag = self.u8()?;
                let high = tag >> VALUE_TAG_BITS;
                if high != 0 && self.version < WIDE_VERSION {
                    return self.fail("bad property");
                }
                let Some(key) = PropKey::ALL.get(usize::from(high) << 8 | usize::from(low)).copied() else {
                    return self.fail("bad property");
                };
                let value = match tag & ((1 << VALUE_TAG_BITS) - 1) {
                    0 => PropValue::Constant(self.value()?),
                    1 => PropValue::Expr(self.index(c.exprs)?),
                    2 => PropValue::Binding(self.index(c.state)?),
                    3 => PropValue::Action(self.index(c.actions)?),
                    _ => return self.fail("bad property value"),
                };
                props.push(Prop { key, value });
            }
            let children = self.args(node_count, node_count)?;
            nodes.push(Node { kind, props, children, locals });
        }
        let root = self.index(node_count)?;
        let handler_count = self.count(MAX_HANDLERS)?;
        let mut handlers = Vec::with_capacity(handler_count);
        for _ in 0..handler_count {
            let name = self.string()?;
            if !valid_name(&name, 64, false) && !ENGINE_NAMES.contains(&&*name) {
                return self.fail("bad handler name");
            }
            handlers.push(Handler { name, parameters: self.uint(16)?, action: self.index(c.actions)? });
        }
        let source_count = self.count(MAX_SOURCES)?;
        c.sources = source_count;
        let mut sources = Vec::with_capacity(source_count);
        for _ in 0..source_count {
            sources.push(Source {
                slot: self.index(c.page_state)?,
                function: self.index(c.functions)?,
                args: self.args(16, c.exprs)?,
            });
        }
        let meta = match self.value()? {
            Value::Record(m) if m.len() <= MAX_META => m,
            _ => return self.fail("bad meta"),
        };
        let extra = if self.version < EXTENDED_VERSION { None } else { self.extra(&c, &exprs, &actions, nodes.len())? };
        let has_own_names = extra.as_ref().is_some_and(|e| e.own_names);
        if !has_own_names && handlers.iter().any(|h| h.name.starts_with('.')) {
            return self.fail("bad handler name");
        }
        if self.pos != self.bytes.len() {
            return self.fail("trailing bytes");
        }
        let components = extra.as_ref().map_or(&[][..], |e| &e.components);
        validate_trees(&nodes, components, root)?;
        let document = Document {
            title,
            state,
            exprs,
            actions,
            nodes,
            root,
            functions,
            handlers,
            sources: sources.into(),
            meta,
            extra,
        };
        if self.version >= VERSION {
            reach::check(&document)?;
        }
        Ok(document)
    }

    fn component(&mut self, c: &Counts, nodes: usize) -> Result<Component> {
        let (name, root) = (self.string()?, self.index(nodes)?);
        let count = self.count(MAX_PROPS)?;
        let given = (0..count).map(|_| self.string()).collect::<Result<Vec<_>>>()?;
        let count = self.count(MAX_STATE - given.len())?;
        let mut values = Vec::with_capacity(count);
        for _ in 0..count {
            let name = self.string()?;
            let (first, follows) = match self.u8()? {
                0 => (FirstOf::Constant(self.value()?), false),
                kind @ 1..=2 => (FirstOf::Expr(self.index(c.exprs)?), kind == 2),
                _ => return self.fail("bad value of a component"),
            };
            values.push(ComponentValue { name, first, follows });
        }
        Ok(Component { name, given, values, root })
    }

    fn places(&mut self, exprs: &[Expr], actions: &[Action]) -> Result<Rc<[FaultPlace]>> {
        let count = self.count(MAX_PLACES)?;
        let mut written: Vec<Option<Vec<bool>>> = vec![None; actions.len()];
        let mut places = Vec::with_capacity(count);
        let mut seen = HashSet::with_capacity(count);
        for _ in 0..count {
            let code = match self.u8()? {
                0 => {
                    let (expr, at) = (self.index(exprs.len())?, self.uint(u32::MAX as usize)?);
                    let can_fail = matches!(
                        exprs[expr as usize].code.get(at),
                        Some(
                            Instr::Index | Instr::LocalIndex(..) | Instr::Host(..) | Instr::Apply(..) | Instr::Each(..)
                        )
                    );
                    if !can_fail {
                        return self.fail("a place with no index or call");
                    }
                    FaultCode::Index { expr, at: at as u32 }
                }
                1 => {
                    let (action, op) = (self.index(actions.len())?, self.uint(u32::MAX as usize)?);
                    let ops = &actions[action as usize].ops;
                    if written[action as usize].get_or_insert_with(|| writes(ops)).get(op) != Some(&true) {
                        return self.fail("a place with no write");
                    }
                    FaultCode::Write { action, op: op as u32 }
                }
                2 => FaultCode::Loop { action: self.index(actions.len())? },
                3 => FaultCode::Expression { expr: self.index(exprs.len())? },
                _ => return self.fail("bad place"),
            };
            let (component, file) = (self.string()?, self.string()?);
            if file.len() > MAX_FILE_NAME {
                return self.fail("a place in a file with too long a name");
            }
            let line = self.uint(u32::MAX as usize)? as u32;
            if line == 0 {
                return self.fail("a place with no line");
            }
            if !seen.insert(code) {
                return self.fail("two places for one mistake");
            }
            places.push(FaultPlace { code, component, file, line });
        }
        Ok(places.into())
    }

    fn extra(&mut self, c: &Counts, exprs: &[Expr], actions: &[Action], nodes: usize) -> Result<Option<Box<Extra>>> {
        let needed = self.args(MAX_STATE, c.page_state)?;
        let first_count = self.count(MAX_STATE)?;
        let mut first = Vec::with_capacity(first_count);
        for _ in 0..first_count {
            let value = FirstValue { slot: self.index(c.page_state)?, expr: self.index(c.exprs)? };
            if needed.contains(&value.slot) {
                return self.fail("a state the page needs has a first value");
            }
            first.push(value);
        }
        let change_count = self.count(MAX_CHANGES)?;
        let mut changes = Vec::with_capacity(change_count);
        for _ in 0..change_count {
            let (source, action) = (self.index(c.sources)?, self.index(c.actions)?);
            let takes_values = self.flag("bad change")?;
            changes.push(Change { source, action, takes_values });
        }
        let own_names = self.flag("bad names")?;
        let time = Some(self.optional(c.page_state)?).filter(|&slot| slot >= 0);
        if time.is_some_and(|slot| needed.contains(&slot) || first.iter().any(|f| f.slot == slot)) {
            return self.fail("the state with the time has another value");
        }
        let sleeps_give_nothing = self.flag("bad sleeps")?;
        let places = if self.version < PLACED_VERSION { Rc::default() } else { self.places(exprs, actions)? };
        let mut components = Vec::new();
        if self.version >= VERSION {
            let count = self.count(MAX_COMPONENTS)?;
            components.reserve(count);
            for _ in 0..count {
                components.push(self.component(c, nodes)?);
            }
        }
        let extra = Extra {
            needed: needed.into(),
            first: first.into(),
            changes,
            own_names,
            time,
            sleeps_give_nothing,
            places,
            components: components.into(),
        };
        Ok((extra != Extra::default()).then(|| Box::new(extra)))
    }

    fn flag(&mut self, otherwise: &str) -> Result<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => self.fail(otherwise),
        }
    }
}

fn valid_name(name: &str, limit: usize, dot: bool) -> bool {
    let allowed = |c: char| c.is_alphanumeric() || c == '_' || (dot && c == '.');
    let count = name.chars().count();
    count > 0 && count <= limit && (!dot || name.contains('.')) && name.chars().all(allowed)
}

fn validate_trees(nodes: &[Node], components: &[Component], root: i32) -> Result<()> {
    let mut seen = vec![false; nodes.len()];
    let mut stack = Vec::new();
    for root in components.iter().map(|component| component.root).chain([root]) {
        if mem::replace(&mut seen[root as usize], true) {
            return Err(LoadError { message: "two trees with one root".into(), offset: root as usize });
        }
        stack.push((root as usize, 0));
    }
    while let Some((n, depth)) = stack.pop() {
        for &c in &nodes[n].children {
            let c = c as usize;
            if seen[c] {
                return Err(LoadError { message: "the nodes aren't a tree".into(), offset: c });
            }
            if depth + 1 > MAX_DEPTH {
                return Err(LoadError { message: "the tree is too deep".into(), offset: c });
            }
            seen[c] = true;
            stack.push((c, depth + 1));
        }
    }
    Ok(())
}

fn writes(ops: &[ActionOp]) -> Vec<bool> {
    fn add(ops: &[ActionOp], out: &mut Vec<bool>) {
        for op in ops {
            out.push(matches!(op, ActionOp::SetIndex { .. } | ActionOp::SetField { .. }));
            match op {
                ActionOp::Animate { ops, .. } | ActionOp::Timer { ops, .. } => add(ops, out),
                ActionOp::IfElse { then, otherwise, .. } => {
                    add(then, out);
                    add(otherwise, out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    add(ops, &mut out);
    out
}

pub fn read(bytes: &[u8]) -> Result<Document> {
    if bytes.len() > MAX_BYTES {
        return Err(LoadError { message: "too large".into(), offset: 0 });
    }
    if bytes.len() < 6 || &bytes[..4] != MAGIC {
        return Err(LoadError { message: "not a compiled page".into(), offset: 0 });
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if !(NARROW_VERSION..=VERSION).contains(&version) {
        return Err(LoadError { message: format!("version {version} isn't supported"), offset: 4 });
    }
    let mut reader = Reader {
        bytes,
        pos: 6,
        strings: Vec::new(),
        shapes: Vec::new(),
        remaining_values: limits::VALUE_NODES,
        remaining_instructions: limits::VALUE_NODES,
        depth: 0,
        version,
    };
    reader.document()
}
