use std::collections::HashMap;

use crate::{ActionOp, AwaitBranch, AwaitSite, Document, FaultCode, Overlap, TimerKind, TimerTarget};

pub(crate) const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    One,
    All,
    Race,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AwaitPlan {
    pub group: Group,
    pub branches: u32,
    pub count: u32,
    pub timeout: u32,
    pub waits: bool,
    pub result: u32,
    pub resume: u32,
    pub catch: u32,
    pub on_error: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Branch {
    pub function: u32,
    pub args: u32,
    pub count: u32,
}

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
    SetField { slot: u32, index: u32, field: u32, expr: u32, place: u32 },
    SetIndex { slot: u32, index: u32, expr: u32, place: u32 },
    SetLocal { local: u32, expr: u32 },
    Bind { expr: u32 },
    If { cond: u32, otherwise: u32 },
    Animate { duration: u32, curve: u32 },
    Open,
    Close,
    Goto { to: u32 },
    Emit { name: u32, handler: u32, args: u32, count: u32 },
    Host { function: u32, args: u32, count: u32 },
    Jump { action: u32 },
    Loop { action: u32, place: u32 },
    Timer { kind: TimerKind, key: u32, delay: u32, target: Target, end: u32 },
    CancelTimer { expr: u32 },
    Await { at: u32 },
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
    pub(crate) awaits: Box<[AwaitPlan]>,
    pub(crate) branches: Box<[Branch]>,
    pub(crate) overlap: Box<[Overlap]>,
    pub(crate) sleep: u32,
    pub(crate) cancel_awaits: u32,
    pub(crate) pass: u32,
    pub(crate) focus: u32,
    pub(crate) return_focus: u32,
    by_name: HashMap<Box<str>, u32>,
}

struct Builder<'a> {
    document: &'a Document,
    handlers: &'a HashMap<Box<str>, u32>,
    code: Vec<Ins>,
    names: Vec<Box<str>>,
    known: HashMap<Box<str>, u32>,
    args: Vec<u32>,
    awaits: Vec<AwaitPlan>,
    branches: Vec<Branch>,
    places: HashMap<FaultCode, u32>,
    action: i32,
    op: u32,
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

    fn wait(&mut self, group: Group, branches: &[AwaitBranch], site: &AwaitSite) -> Ins {
        let first = self.branches.len() as u32;
        for b in branches {
            let (args, count) = self.arguments(&b.args);
            self.branches.push(Branch { function: index(b.function), args, count });
        }
        let at = self.awaits.len() as u32;
        self.awaits.push(AwaitPlan {
            group,
            branches: first,
            count: branches.len() as u32,
            timeout: index(site.timeout),
            waits: site.waits,
            result: index(site.result_local),
            resume: index(site.resume),
            catch: index(site.catch_local),
            on_error: index(site.on_error),
        });
        Ins::Await { at }
    }

    fn place(&self, code: FaultCode) -> u32 {
        self.places.get(&code).copied().unwrap_or(NONE)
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
            let place = self.place(FaultCode::Write { action: self.action, op: self.op });
            self.op += 1;
            let ins = match op {
                ActionOp::Set { slot, expr } => Ins::Set { slot: index(*slot), expr: index(*expr) },
                ActionOp::Append { slot, expr } => Ins::Append { slot: index(*slot), expr: index(*expr) },
                ActionOp::Remove { slot, index: i } => Ins::Remove { slot: index(*slot), index: index(*i) },
                ActionOp::Toggle { slot } => Ins::Toggle { slot: index(*slot) },
                ActionOp::SetField { slot, index: i, field, expr } => Ins::SetField {
                    slot: index(*slot),
                    index: index(*i),
                    field: self.name(field),
                    expr: index(*expr),
                    place,
                },
                ActionOp::SetIndex { slot, index: i, expr } => {
                    Ins::SetIndex { slot: index(*slot), index: index(*i), expr: index(*expr), place }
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
                ActionOp::Jump { action } => match self.place(FaultCode::Loop { action: *action }) {
                    NONE => Ins::Jump { action: index(*action) },
                    place => Ins::Loop { action: index(*action), place },
                },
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
                ActionOp::AwaitHost { function, args, site } => {
                    self.wait(Group::One, &[AwaitBranch { function: *function, args: args.clone() }], site)
                }
                ActionOp::AwaitGroup { race, branches, site } => {
                    self.wait(if *race { Group::Race } else { Group::All }, branches, site)
                }
                ActionOp::Animate { duration, curve, ops } => {
                    self.code.push(Ins::Animate { duration: index(*duration), curve: curve.map_or(NONE, index) });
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
            awaits: Vec::new(),
            branches: Vec::new(),
            places: HashMap::new(),
            action: 0,
            op: 0,
        };
        for (i, p) in document.extra.iter().flat_map(|e| e.places.iter()).enumerate() {
            builder.places.entry(p.code).or_insert(i as u32);
        }
        let mut actions = Vec::with_capacity(document.actions.len());
        for (i, action) in builder.document.actions.iter().enumerate() {
            (builder.action, builder.op) = (i as i32, 0);
            actions.push(builder.here());
            builder.ops(&action.ops);
            builder.code.push(Ins::End);
        }
        let entries = document
            .handlers
            .iter()
            .map(|h| Entry { parameters: h.parameters as u32, action: index(h.action) })
            .collect();
        let function = |name: &str| document.functions.iter().position(|f| &**f == name).map_or(NONE, |i| i as u32);
        Handlers {
            code: builder.code.into(),
            actions: actions.into(),
            entries,
            names: builder.names.into(),
            args: builder.args.into(),
            awaits: builder.awaits.into(),
            branches: builder.branches.into(),
            overlap: document.actions.iter().map(|a| a.overlap).collect(),
            sleep: function("time.sleep"),
            cancel_awaits: function("time.cancelAwaits"),
            pass: function("ui.pass"),
            focus: function("ui.focus"),
            return_focus: function("ui.returnFocus"),
            by_name,
        }
    }

    pub fn handler(&self, name: &str) -> Option<u32> {
        self.by_name.get(name).copied()
    }
}
