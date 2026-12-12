use std::collections::HashMap;

use crate::{ActionOp, Document, TimerKind, TimerTarget};

pub(crate) const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Discard,
    Bind,
    Local(u32),
    State(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ins {
    Set { slot: u32, expr: u32 },
    Append { slot: u32, expr: u32 },
    Remove { slot: u32, index: u32 },
    Toggle { slot: u32 },
    SetField { slot: u32, index: u32, field: u32, expr: u32 },
    SetIndex { slot: u32, index: u32, expr: u32 },
    SetLocal { local: u32, expr: u32 },
    Bind { expr: u32 },
    If { cond: u32, otherwise: u32 },
    Animate { duration: u32 },
    Open,
    Close,
    Goto { to: u32 },
    Emit { name: u32, handler: u32, args: u32, count: u32 },
    Host { function: u32, args: u32, count: u32 },
    Jump { action: u32 },
    Timer { kind: TimerKind, key: u32, delay: u32, target: Target, end: u32 },
    CancelTimer { expr: u32 },
    Await,
    End,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub parameters: u32,
    pub action: u32,
}

pub struct Handlers {
    pub(crate) code: Box<[Ins]>,
    pub(crate) actions: Box<[u32]>,
    pub(crate) entries: Box<[Entry]>,
    pub(crate) names: Box<[Box<str>]>,
    pub(crate) args: Box<[u32]>,
    by_name: HashMap<Box<str>, u32>,
}

struct Builder<'a> {
    document: &'a Document,
    handlers: &'a HashMap<Box<str>, u32>,
    code: Vec<Ins>,
    names: Vec<Box<str>>,
    known: HashMap<Box<str>, u32>,
    args: Vec<u32>,
}

fn index(i: i32) -> u32 {
    u32::try_from(i).unwrap_or(NONE)
}

impl Builder<'_> {
    fn name(&mut self, name: &str) -> u32 {
        if let Some(&i) = self.known.get(name) {
            return i;
        }
        let i = self.names.len() as u32;
        self.names.push(name.into());
        self.known.insert(name.into(), i);
        i
    }

    fn arguments(&mut self, args: &[i32]) -> (u32, u32) {
        let start = self.args.len() as u32;
        self.args.extend(args.iter().map(|&a| index(a)));
        (start, args.len() as u32)
    }

    fn here(&self) -> u32 {
        self.code.len() as u32
    }

    fn block(&mut self, ops: &[ActionOp]) {
        self.code.push(Ins::Open);
        self.ops(ops);
        self.code.push(Ins::Close);
    }

    fn ops(&mut self, ops: &[ActionOp]) {
        for op in ops {
            let ins = match op {
                ActionOp::Set { slot, expr } => Ins::Set { slot: index(*slot), expr: index(*expr) },
                ActionOp::Append { slot, expr } => Ins::Append { slot: index(*slot), expr: index(*expr) },
                ActionOp::Remove { slot, index: i } => Ins::Remove { slot: index(*slot), index: index(*i) },
                ActionOp::Toggle { slot } => Ins::Toggle { slot: index(*slot) },
                ActionOp::SetField { slot, index: i, field, expr } => {
                    Ins::SetField { slot: index(*slot), index: index(*i), field: self.name(field), expr: index(*expr) }
                }
                ActionOp::SetIndex { slot, index: i, expr } => {
                    Ins::SetIndex { slot: index(*slot), index: index(*i), expr: index(*expr) }
                }
                ActionOp::SetLocal { index: i, expr } => Ins::SetLocal { local: index(*i), expr: index(*expr) },
                ActionOp::Bind { expr } => Ins::Bind { expr: index(*expr) },
                ActionOp::Emit { name, args } => {
                    let handler = self.handlers.get(&**name).copied().unwrap_or(NONE);
                    let name = self.name(name);
                    let (args, count) = self.arguments(args);
                    Ins::Emit { name, handler, args, count }
                }
                ActionOp::Host { function, args } => {
                    let (args, count) = self.arguments(args);
                    Ins::Host { function: index(*function), args, count }
                }
                ActionOp::Jump { action } => Ins::Jump { action: index(*action) },
                ActionOp::Timer { kind, key, delay, target, ops } => {
                    let target = match *target {
                        TimerTarget::Discard => Target::Discard,
                        TimerTarget::Bind => Target::Bind,
                        TimerTarget::Local(l) => Target::Local(index(l)),
                        TimerTarget::State(s) => Target::State(index(s)),
                    };
                    let key = key.map_or(NONE, index);
                    let at = self.here();
                    self.code.push(Ins::Timer { kind: *kind, key, delay: index(*delay), target, end: NONE });
                    self.block(ops);
                    self.code.push(Ins::End);
                    let end = self.here();
                    self.code[at as usize] = Ins::Timer { kind: *kind, key, delay: index(*delay), target, end };
                    continue;
                }
                ActionOp::CancelTimer { expr } => Ins::CancelTimer { expr: index(*expr) },
                ActionOp::AwaitHost { .. } | ActionOp::AwaitGroup { .. } => Ins::Await,
                ActionOp::Animate { duration, ops } => {
                    self.code.push(Ins::Animate { duration: index(*duration) });
                    self.block(ops);
                    continue;
                }
                ActionOp::IfElse { cond, then, otherwise } => {
                    let at = self.here();
                    self.code.push(Ins::If { cond: index(*cond), otherwise: NONE });
                    self.block(then);
                    let skip = self.here();
                    self.code.push(Ins::Goto { to: NONE });
                    let other = self.here();
                    self.code[at as usize] = Ins::If { cond: index(*cond), otherwise: other };
                    self.block(otherwise);
                    let end = self.here();
                    self.code[skip as usize] = Ins::Goto { to: end };
                    continue;
                }
            };
            self.code.push(ins);
        }
    }
}

impl Handlers {
    pub fn prepare(document: &Document) -> Handlers {
        let mut by_name = HashMap::new();
        for (i, h) in document.handlers.iter().enumerate() {
            by_name.entry(Box::from(&*h.name)).or_insert(i as u32);
        }
        let mut builder = Builder {
            document,
            handlers: &by_name,
            code: Vec::new(),
            names: Vec::new(),
            known: HashMap::new(),
            args: Vec::new(),
        };
        let mut actions = Vec::with_capacity(document.actions.len());
        for action in &builder.document.actions {
            actions.push(builder.here());
            builder.ops(&action.ops);
            builder.code.push(Ins::End);
        }
        let entries = document
            .handlers
            .iter()
            .map(|h| Entry { parameters: h.parameters as u32, action: index(h.action) })
            .collect();
        Handlers {
            code: builder.code.into(),
            actions: actions.into(),
            entries,
            names: builder.names.into(),
            args: builder.args.into(),
            by_name,
        }
    }

    pub fn handler(&self, name: &str) -> Option<u32> {
        self.by_name.get(name).copied()
    }
}
