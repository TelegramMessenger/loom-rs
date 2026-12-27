use std::cell::RefCell;
use std::collections::HashMap;

use loom_page::{
    ActionOp, AwaitSite, Document, Expr, Extra, Instr, Node, NodeKind, Overlap, PropKey, PropValue, TimerTarget, Value,
};

use super::shown::function;

pub fn value_of(value: &Value) -> String {
    let all = |values: &mut dyn Iterator<Item = String>| values.collect::<Vec<_>>().join(", ");
    match value {
        Value::Record(record) => {
            format!("Record({})", all(&mut record.iter().map(|(name, value)| format!("{name}: {}", value_of(value)))))
        }
        Value::List(list) => format!("List([{}])", all(&mut list.iter().map(value_of))),
        value => format!("{value:?}"),
    }
}

pub fn told(document: &Document) -> String {
    let mut told = Told {
        document,
        text: String::new(),
        open: Vec::new(),
        applied: RefCell::default(),
        known: HashMap::new(),
        actions: Vec::new(),
        highest_jump: usize::MAX,
    };
    told.page();
    for (n, action) in told.actions.iter().enumerate() {
        told.text.push_str(&format!("action {n}\n{action}"));
    }
    told.text
}

pub fn sizes(document: &Document) -> [(&'static str, usize); 5] {
    let code = document.exprs.iter().map(|e| e.code.len()).sum();
    [
        ("nodes", document.nodes.len()),
        ("exprs", document.exprs.len()),
        ("code", code),
        ("actions", document.actions.len()),
        ("states", document.state.len()),
    ]
}

struct Told<'a> {
    document: &'a Document,
    text: String,
    open: Vec<i32>,
    applied: RefCell<Vec<i32>>,
    known: HashMap<i32, usize>,
    actions: Vec<String>,
    highest_jump: usize,
}

fn event(name: &str) -> &str {
    name.strip_prefix('#').map_or(name, |name| name.trim_end_matches(|c: char| c.is_ascii_digit()))
}

impl Told<'_> {
    fn line(&mut self, depth: usize, line: &str) {
        self.text.push_str(&"  ".repeat(depth));
        self.text.push_str(line);
        self.text.push('\n');
    }

    fn page(&mut self) {
        let document = self.document;
        for slot in &document.state {
            self.line(0, &format!("state {} = {}", slot.name, value_of(&slot.initial)));
        }
        if let Some(extra) = &document.extra {
            self.extra(extra);
        }
        for source in &document.sources {
            let args = self.exprs(&source.args);
            let function = function(&document.functions[source.function as usize]);
            self.line(0, &format!("source {} from {function}({args})", source.slot));
        }
        for handler in &document.handlers {
            self.line(0, &format!("on {} {}", event(&handler.name), handler.parameters));
            self.action(handler.action, 1);
        }
        self.node(document.root, 0);
    }

    fn expr(&self, index: i32) -> String {
        if index < 0 { "none".into() } else { self.code(&self.document.exprs[index as usize]) }
    }

    fn extra(&mut self, extra: &Extra) {
        let name = |slot: i32| &self.document.state[slot as usize].name;
        let mut lines: Vec<String> = extra.needed.iter().map(|slot| format!("needs {}", name(*slot))).collect();
        lines.extend(
            extra.first.iter().map(|first| format!("{} begins as {}", name(first.slot), self.expr(first.expr))),
        );
        lines.extend(extra.time.map(|slot| format!("{} is the time", name(slot))));
        lines.iter().for_each(|line| self.line(0, line));
        for change in &extra.changes {
            self.line(0, &format!("on change of source {} {}", change.source, change.takes_values));
            self.action(change.action, 1);
        }
    }

    fn applied(&self, body: i32) -> String {
        if let Some(at) = self.applied.borrow().iter().rev().position(|open| *open == body) {
            return format!("itself {at}");
        }
        self.applied.borrow_mut().push(body);
        let told = self.expr(body);
        self.applied.borrow_mut().pop();
        told
    }

    fn exprs(&self, list: &[i32]) -> String {
        list.iter().map(|&expr| self.expr(expr)).collect::<Vec<_>>().join(", ")
    }

    fn code(&self, expr: &Expr) -> String {
        let mut out: Vec<String> = Vec::new();
        for instr in expr.code.iter() {
            let told = match instr {
                Instr::Apply(body, count) => format!("Apply{count}({})", self.applied(*body)),
                Instr::Each(op, body, base) => format!("Each{op:?}{base}({})", self.expr(*body)),
                Instr::Host(name, count) => {
                    format!("Host{count}({})", function(&self.document.functions[*name as usize]))
                }
                Instr::Index if out.last().is_some_and(|last| last.starts_with("Push(String(")) => {
                    let name = out.pop().unwrap();
                    format!("Field({})", &name["Push(String(".len()..name.len() - 2])
                }
                Instr::Push(value) => format!("Push({})", value_of(value)),
                other => format!("{other:?}"),
            };
            out.push(told);
        }
        out.join(" ")
    }

    fn node(&mut self, index: i32, depth: usize) {
        let node: &Node = &self.document.nodes[index as usize];
        let locals = if matches!(node.kind, NodeKind::Bind | NodeKind::ForEach) { node.locals } else { 0 };
        self.line(depth, &format!("{:?} {locals}", node.kind));
        let mut props: Vec<_> = node.props.iter().collect();
        props.sort_by_key(|prop| format!("{:?}", prop.key));
        for prop in props {
            let has = |key: PropKey| node.props.iter().any(|prop| prop.key == key);
            if prop.key == PropKey::Padding && !has(PropKey::PaddingH) && !has(PropKey::PaddingV) {
                let all = match &prop.value {
                    PropValue::Expr(expr) => self.expr(*expr),
                    PropValue::Constant(all) => value_of(all),
                    other => panic!("{other:?} as a padding"),
                };
                self.line(depth + 2, &format!("PaddingH {all}"));
                self.line(depth + 2, &format!("PaddingV {all}"));
                continue;
            }
            let value = match &prop.value {
                PropValue::Constant(value) => value_of(value),
                PropValue::Expr(expr) => self.expr(*expr),
                PropValue::Binding(slot) => format!("${slot}"),
                PropValue::Action(action) => {
                    self.line(depth + 2, &format!("{:?}", prop.key));
                    self.action(*action, depth + 3);
                    continue;
                }
            };
            self.line(depth + 2, &format!("{:?} {value}", prop.key));
        }
        for &child in &node.children {
            self.node(child, depth + 1);
        }
    }

    fn action(&mut self, index: i32, depth: usize) {
        if index < 0 {
            return self.line(depth, "none");
        }
        if let Some(up) = self.open.iter().rev().position(|&open| open == index) {
            self.highest_jump = self.highest_jump.min(self.open.len() - 1 - up);
            return self.line(depth, &format!("again {up}"));
        }
        let known = self.known.get(&index).copied();
        let number = known.unwrap_or_else(|| self.new_action(index));
        self.line(depth, &format!("action {number}"));
    }

    fn new_action(&mut self, index: i32) -> usize {
        self.open.push(index);
        let text = std::mem::take(&mut self.text);
        let highest_jump = std::mem::replace(&mut self.highest_jump, usize::MAX);
        let action = &self.document.actions[index as usize];
        if action.overlap == Overlap::Exclusive {
            self.line(1, "exclusive");
        }
        self.ops(&action.ops, 1);
        let action = std::mem::replace(&mut self.text, text);
        self.open.pop();
        let jumps_out = self.highest_jump < self.open.len();
        self.highest_jump = if jumps_out { highest_jump.min(self.highest_jump) } else { highest_jump };
        let same = self.actions.iter().position(|other| !jumps_out && *other == action);
        let number = same.unwrap_or(self.actions.len());
        if same.is_none() {
            self.actions.push(action);
        }
        self.known.insert(index, number);
        number
    }

    fn site(&mut self, site: &AwaitSite, depth: usize) {
        let timeout = self.expr(site.timeout);
        self.line(depth, &format!("timeout {timeout} waits {} result {}", site.waits, site.result_local));
        self.line(depth, "then");
        self.action(site.resume, depth + 1);
        self.line(depth, &format!("catch {}", site.catch_local));
        self.action(site.on_error, depth + 1);
    }

    fn ops(&mut self, ops: &[ActionOp], depth: usize) {
        for op in ops {
            self.op(op, depth);
        }
    }

    fn op(&mut self, op: &ActionOp, depth: usize) {
        let name = |index: i32| function(&self.document.functions[index as usize]).to_owned();
        let line = match op {
            ActionOp::Set { slot, expr } => format!("set {slot} {}", self.expr(*expr)),
            ActionOp::Append { slot, expr } => format!("append {slot} {}", self.expr(*expr)),
            ActionOp::Remove { slot, index } => format!("remove {slot} {}", self.expr(*index)),
            ActionOp::Toggle { slot } => format!("toggle {slot}"),
            ActionOp::SetField { slot, index, field, expr } => {
                format!("set {slot} [{}].{field} {}", self.expr(*index), self.expr(*expr))
            }
            ActionOp::SetIndex { slot, index, expr } => {
                format!("set {slot} [{}] {}", self.expr(*index), self.expr(*expr))
            }
            ActionOp::Bind { expr } => format!("bind {}", self.expr(*expr)),
            ActionOp::SetLocal { index, expr } => format!("local {index} {}", self.expr(*expr)),
            ActionOp::Emit { name, args } => format!("emit {}({})", event(name), self.exprs(args)),
            ActionOp::Host { function, args } => format!("call {}({})", name(*function), self.exprs(args)),
            ActionOp::CancelTimer { expr } => format!("cancel {}", self.expr(*expr)),
            ActionOp::Animate { ops, curve: Some(curve), .. } => {
                self.line(depth, &format!("animate along {}", self.expr(*curve)));
                return self.ops(ops, depth + 1);
            }
            ActionOp::Animate { duration, ops, curve: None } => {
                self.line(depth, &format!("animate {duration}"));
                return self.ops(ops, depth + 1);
            }
            ActionOp::Timer { kind, key, delay, target, ops } => {
                let target = match target {
                    TimerTarget::Discard => String::new(),
                    target => format!(" into {target:?}"),
                };
                let key = key.map(|key| self.expr(key)).unwrap_or_default();
                self.line(depth, &format!("{kind:?} {key} {}{target}", self.expr(*delay)));
                return self.ops(ops, depth + 1);
            }
            ActionOp::IfElse { cond, then, otherwise } => {
                self.line(depth, &format!("if {}", self.expr(*cond)));
                self.ops(then, depth + 1);
                self.line(depth, "else");
                return self.ops(otherwise, depth + 1);
            }
            ActionOp::AwaitHost { function, args, site } => {
                self.line(depth, &format!("await {}({})", name(*function), self.exprs(args)));
                return self.site(site, depth + 1);
            }
            ActionOp::AwaitGroup { race, branches, site } => {
                self.line(depth, if *race { "await race" } else { "await all" });
                for branch in branches {
                    self.line(depth + 1, &format!("{}({})", name(branch.function), self.exprs(&branch.args)));
                }
                return self.site(site, depth + 1);
            }
            ActionOp::Jump { action } => return self.action(*action, depth),
        };
        self.line(depth, &line);
    }
}

pub fn difference(what: &str, new: &str, old: &str) -> Option<String> {
    if new == old {
        return None;
    }
    let at = new.lines().zip(old.lines()).take_while(|(a, b)| a == b).count();
    let around = |text: &str| {
        text.lines().skip(at.saturating_sub(4)).take(12).map(|line| format!("    {line}\n")).collect::<String>()
    };
    Some(format!("{what} differs at line {}\n  new:\n{}  old:\n{}", at + 1, around(new), around(old)))
}
