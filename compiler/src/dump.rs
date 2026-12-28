use std::fmt::Debug;
use std::fmt::Write;

use loom_page::{
    ActionOp, AwaitSite, Change, Component, Document, Expr, FaultCode, FirstOf, Instr, Overlap, Prop, PropValue,
    TimerTarget, Value,
};

use crate::CompileError;

fn case_name(value: impl Debug) -> String {
    let text = format!("{value:?}");
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => text,
    }
}

pub fn escape(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        let u = c as u32;
        if (0x20..0x7f).contains(&u) && c != '"' && c != '\\' {
            out.push(c);
        } else {
            let _ = write!(out, "\\u{{{u:x}}}");
        }
    }
    out.push('"');
    out
}

pub fn value(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Double(d) => format!("d{:x}", d.to_bits()),
        Value::String(s) => escape(s),
        Value::List(items) => format!("[{}]", items.iter().map(value).collect::<Vec<_>>().join(" ")),
        Value::Record(r) => {
            let fields: Vec<String> = r.iter().map(|(k, v)| format!("{}: {}", escape(k), value(v))).collect();
            format!("{{{}}}", fields.join(" "))
        }
        Value::LongList(l) => format!("rows {} {} {}", l.id, l.len, l.version),
    }
}

fn waits(site: &AwaitSite) -> &'static str {
    if site.waits { " waits" } else { "" }
}

fn ints<T: ToString>(a: &[T]) -> String {
    format!("[{}]", a.iter().map(ToString::to_string).collect::<Vec<_>>().join(" "))
}

fn instr(i: &Instr) -> String {
    match i {
        Instr::Push(v) => format!("push {}", value(v)),
        Instr::Slot(s) => format!("slot {s}"),
        Instr::PageSlot(s) => format!("pageSlot {s}"),
        Instr::Local(s) => format!("local {s}"),
        Instr::Field(f) => format!("field {}", escape(f)),
        Instr::Index => "index".into(),
        Instr::Unary(op) => case_name(op),
        Instr::Binary(op) => case_name(op),
        Instr::Jump(n) => format!("jump {n}"),
        Instr::JumpIfFalse(n) => format!("jumpIfFalse {n}"),
        Instr::Call(b, n) => format!("call {} {n}", case_name(b)),
        Instr::Concat(n) => format!("concat {n}"),
        Instr::MakeList(n) => format!("makeList {n}"),
        Instr::MakeRecord(keys) => {
            format!("makeRecord [{}]", keys.iter().map(|k| escape(k)).collect::<Vec<_>>().join(" "))
        }
        Instr::Host(f, n) => format!("host {f} {n}"),
        Instr::Apply(f, n) => format!("apply {f} {n}"),
        Instr::Each(op, f, n) => format!("each {} {f} {n}", case_name(op)),
        Instr::Frame(n) => format!("frame {n}"),
        Instr::Store(n) => format!("store {n}"),
        Instr::LocalField(l, f) => format!("localField {l} {}", escape(f)),
        Instr::LocalIndex(a, b) => format!("localIndex {a} {b}"),
        Instr::Lifted(a, b) => format!("lifted {a} {b}"),
    }
}

fn target(t: &TimerTarget) -> String {
    match t {
        TimerTarget::Discard => "discard".into(),
        TimerTarget::Bind => "bind".into(),
        TimerTarget::Local(n) => format!("local {n}"),
        TimerTarget::State(n) => format!("state {n}"),
    }
}

fn ops(list: &[ActionOp]) -> String {
    format!("[{}]", list.iter().map(op).collect::<Vec<_>>().join(" "))
}

fn op(o: &ActionOp) -> String {
    match o {
        ActionOp::Set { slot, expr } => format!("(set {slot} {expr})"),
        ActionOp::Append { slot, expr } => format!("(append {slot} {expr})"),
        ActionOp::Remove { slot, index } => format!("(remove {slot} {index})"),
        ActionOp::Toggle { slot } => format!("(toggle {slot})"),
        ActionOp::Emit { name, args } => format!("(emit {} {})", escape(name), ints(args)),
        ActionOp::SetField { slot, index, field, expr } => {
            format!("(setField {slot} {index} {} {expr})", escape(field))
        }
        ActionOp::Animate { duration, curve: None, ops: inner } => format!("(animate {duration} {})", ops(inner)),
        ActionOp::Animate { duration, curve: Some(curve), ops: inner } => {
            format!("(animate {duration} curve {curve} {})", ops(inner))
        }
        ActionOp::Timer { kind, key, delay, target: t, ops: inner } => {
            let key = key.map_or("-".to_owned(), |k| k.to_string());
            format!("(timer {} {key} {delay} ({}) {})", case_name(kind), target(t), ops(inner))
        }
        ActionOp::CancelTimer { expr } => format!("(cancelTimer {expr})"),
        ActionOp::IfElse { cond, then, otherwise } => format!("(if {cond} {} {})", ops(then), ops(otherwise)),
        ActionOp::Host { function, args } => format!("(host {function} {})", ints(args)),
        ActionOp::Bind { expr } => format!("(bind {expr})"),
        ActionOp::SetLocal { index, expr } => format!("(setLocal {index} {expr})"),
        ActionOp::SetIndex { slot, index, expr } => format!("(setIndex {slot} {index} {expr})"),
        ActionOp::AwaitHost { function, args, site } => format!(
            "(awaitHost {function} {} {} {} {} {} {}{})",
            ints(args),
            site.timeout,
            site.result_local,
            site.resume,
            site.catch_local,
            site.on_error,
            waits(site)
        ),
        ActionOp::AwaitGroup { race, branches, site } => {
            let b: Vec<String> = branches.iter().map(|b| format!("({} {})", b.function, ints(&b.args))).collect();
            format!(
                "(awaitGroup {race} [{}] {} {} {} {} {}{})",
                b.join(" "),
                site.timeout,
                site.result_local,
                site.resume,
                site.catch_local,
                site.on_error,
                waits(site)
            )
        }
        ActionOp::Jump { action } => format!("(jump {action})"),
    }
}

fn prop(p: &Prop) -> String {
    let key = case_name(p.key);
    match &p.value {
        PropValue::Constant(v) => format!("{key}={}", value(v)),
        PropValue::Expr(n) => format!("{key}=expr {n}"),
        PropValue::Binding(n) => format!("{key}=binding {n}"),
        PropValue::Action(n) => format!("{key}=action {n}"),
    }
}

fn add<'a>(fields: &mut Vec<(i32, &'a str)>, field: (i32, &'a str)) -> bool {
    let is_new = !fields.contains(&field);
    if is_new {
        fields.push(field);
    }
    is_new
}

fn fields_read(exprs: &[Expr]) -> Vec<Vec<(i32, &str)>> {
    let mut fields: Vec<Vec<(i32, &str)>> = vec![Vec::new(); exprs.len()];
    let mut calls = Vec::new();
    for (i, e) in exprs.iter().enumerate() {
        for (n, instr) in e.code.iter().enumerate() {
            match (instr, e.code.get(n + 1)) {
                (Instr::Slot(slot), Some(Instr::Field(name))) => {
                    add(&mut fields[i], (*slot, name));
                }
                (Instr::Apply(f, _) | Instr::Each(_, f, _), _) if (*f as usize) < exprs.len() => {
                    calls.push((i, *f as usize));
                }
                _ => {}
            }
        }
    }
    let mut changed = true;
    while std::mem::take(&mut changed) {
        for &(i, f) in &calls {
            for field in fields[f].clone() {
                changed |= add(&mut fields[i], field);
            }
        }
    }
    fields
}

pub fn dump(d: &Document, warnings: &[CompileError]) -> String {
    let mut out = vec![format!("title {}", escape(&d.title)), format!("root {}", d.root)];
    for (i, s) in d.state.iter().enumerate() {
        out.push(format!("state[{i}] {} {}", escape(&s.name), value(&s.initial)));
    }
    for (i, (e, fields)) in d.exprs.iter().zip(fields_read(&d.exprs)).enumerate() {
        let fields: Vec<String> = fields.iter().map(|(slot, name)| format!("({slot} {})", escape(name))).collect();
        let code: Vec<String> = e.code.iter().map(instr).collect();
        out.push(format!("expr[{i}] deps={} fields=[{}] {}", ints(e.deps()), fields.join(" "), code.join("; ")));
    }
    for (i, a) in d.actions.iter().enumerate() {
        let overlap = match a.overlap {
            Overlap::Together => "",
            Overlap::Exclusive => "exclusive ",
            Overlap::Latest => "latest ",
        };
        out.push(format!("action[{i}] {overlap}{}", ops(&a.ops)));
    }
    for (i, n) in d.nodes.iter().enumerate() {
        let props: Vec<String> = n.props.iter().map(prop).collect();
        out.push(format!(
            "node[{i}] {} locals={} children={} {}",
            case_name(n.kind),
            n.locals,
            ints(&n.children),
            props.join(" ")
        ));
    }
    for (i, f) in d.functions.iter().enumerate() {
        out.push(format!("function[{i}] {}", escape(f)));
    }
    for h in &d.handlers {
        out.push(format!("handler {} {} {}", escape(&h.name), h.parameters, h.action));
    }
    for s in &d.sources {
        out.push(format!("source {} {} {}", s.slot, s.function, ints(&s.args)));
    }
    out.push(format!("meta {}", value(&Value::Record(d.meta.clone()))));
    if let Some(extra) = &d.extra {
        out.push(format!("needed {}", ints(&extra.needed)));
        out.extend(extra.first.iter().map(|f| format!("first {} {}", f.slot, f.expr)));
        let values = |c: &Change| if c.takes_values { " values" } else { "" };
        out.extend(extra.changes.iter().map(|c| format!("change {} {}{}", c.source, c.action, values(c))));
        out.extend(extra.own_names.then(|| "own names".to_string()));
        out.extend(extra.time.map(|slot| format!("time {slot}")));
        out.extend(extra.sleeps_give_nothing.then(|| "sleeps give nothing".to_string()));
        out.extend(extra.places.iter().map(|p| {
            let code = match p.code {
                FaultCode::Index { expr, at } => format!("index {expr} {at}"),
                FaultCode::Write { action, op } => format!("write {action} {op}"),
                FaultCode::Loop { action } => format!("loop {action}"),
                FaultCode::Expression { expr } => format!("expression {expr}"),
            };
            format!("place {code} {} {} {}", escape(&p.component), escape(&p.file), p.line)
        }));
        out.extend(extra.components.iter().map(component));
    }
    for w in warnings {
        out.push(format!("warning {}:{} {}", w.line, w.column, w.message));
    }
    out.join("\n")
}

fn component(c: &Component) -> String {
    let given: Vec<String> = c.given.iter().map(|name| escape(name)).collect();
    let own = c.values.iter().map(|one| {
        let first = match &one.first {
            FirstOf::Constant(first) => value(first),
            FirstOf::Expr(expr) => format!("expr {expr}"),
        };
        format!("{}{} = {first}", escape(&one.name), if one.follows { " follows" } else { "" })
    });
    let own: Vec<String> = own.collect();
    format!("component {} root={} [{}] [{}]", escape(&c.name), c.root, given.join(" "), own.join("; "))
}

pub fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:x}")
}
