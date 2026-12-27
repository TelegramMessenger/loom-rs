use std::collections::BTreeSet;

use loom_compiler::next::syntax::{
    Argument, ArgumentValue, BinaryOp, Condition, Else, Expr, ExprKind, If, Piece, Statement, Step, UnaryOp,
};

use super::make;

pub struct Facts<'a> {
    pub name: &'a str,
    pub is: &'a str,
    pub held: Option<(&'a str, &'a [String])>,
}

pub fn text_of(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Text(pieces) => match &pieces[..] {
            [] => Some(""),
            [Piece::Text(text)] => Some(text),
            _ => None,
        },
        _ => None,
    }
}

fn is_named(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Name(known) if known == name)
}

fn contained(e: &Expr) -> Option<(&Expr, &str)> {
    let ExprKind::Call { of, arguments } = &e.kind else { return None };
    let ExprKind::Member { of, name, .. } = &of.kind else { return None };
    let [Argument { value: ArgumentValue::Value(value), .. }] = &arguments[..] else { return None };
    (name.text == "contains").then_some(())?;
    Some((of, text_of(value)?))
}

pub fn compared(body: &[Statement], name: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut body = body.to_vec();
    each_in(&mut body, &mut |e| {
        if let ExprKind::Binary(BinaryOp::Eq | BinaryOp::Ne, a, b) = &e.kind {
            for (one, other) in [(a, b), (b, a)] {
                if is_named(one, name) {
                    found.extend(text_of(other).map(str::to_owned));
                }
            }
        }
    });
    found
}

pub fn held_in(body: &[Statement], name: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut body = body.to_vec();
    each_in(&mut body, &mut |e| {
        if let Some((of, key)) = contained(e)
            && is_named(of, name)
        {
            found.insert(key.to_owned());
        }
    });
    found
}

pub fn uses(body: &[Statement], name: &str) -> bool {
    let mut is_used = false;
    let mut body = body.to_vec();
    each_in(&mut body, &mut |e| is_used |= is_named(e, name));
    is_used
}

pub fn given(body: &[Statement], facts: &Facts) -> Vec<Statement> {
    let mut body = body.to_vec();
    each_in(&mut body, &mut |e| settle(e, facts));
    simple(body)
}

fn settle(e: &mut Expr, facts: &Facts) {
    if let Some((name, held)) = facts.held
        && let Some((of, key)) = contained(e)
        && is_named(of, name)
    {
        e.kind = ExprKind::Bool(held.iter().any(|one| one == key));
        return;
    }
    let is_true = |e: &Expr| matches!(e.kind, ExprKind::Bool(true));
    let is_false = |e: &Expr| matches!(e.kind, ExprKind::Bool(false));
    let kind = match &e.kind {
        ExprKind::Name(name) if name == facts.name => make::text(facts.is).kind,
        ExprKind::Binary(op @ (BinaryOp::Eq | BinaryOp::Ne), a, b) => match (text_of(a), text_of(b)) {
            (Some(a), Some(b)) => ExprKind::Bool((a == b) == (*op == BinaryOp::Eq)),
            _ => return,
        },
        ExprKind::Binary(BinaryOp::And, a, b) => match () {
            () if is_false(a) || is_false(b) => ExprKind::Bool(false),
            () if is_true(a) => b.kind.clone(),
            () if is_true(b) => a.kind.clone(),
            () => return,
        },
        ExprKind::Binary(BinaryOp::Or, a, b) => match () {
            () if is_true(a) || is_true(b) => ExprKind::Bool(true),
            () if is_false(a) => b.kind.clone(),
            () if is_false(b) => a.kind.clone(),
            () => return,
        },
        ExprKind::Unary(UnaryOp::Not, a) => match a.kind {
            ExprKind::Bool(value) => ExprKind::Bool(!value),
            _ => return,
        },
        ExprKind::Choose { condition, then, otherwise } => match condition.kind {
            ExprKind::Bool(true) => then.kind.clone(),
            ExprKind::Bool(false) => otherwise.kind.clone(),
            _ => return,
        },
        _ => return,
    };
    e.kind = kind;
}

fn simple(body: Vec<Statement>) -> Vec<Statement> {
    let mut out = Vec::new();
    for statement in body {
        match statement {
            Statement::If(it) => out.extend(branch(it)),
            Statement::Animate { curve, body, place } => {
                let body = simple(body);
                if !body.is_empty() {
                    out.push(Statement::Animate { curve, body, place });
                }
            }
            other => out.push(other),
        }
        if matches!(out.last(), Some(Statement::Return { .. })) {
            break;
        }
    }
    if matches!(out.last(), Some(Statement::Return { value: None, .. })) {
        out.pop();
    }
    out
}

fn branch(it: If<Statement>) -> Vec<Statement> {
    let otherwise = it.otherwise.map(|other| Else { body: simple(other.body), place: other.place });
    let is = |condition: &Condition, value: bool| matches!(condition, Condition::Is(Expr { kind: ExprKind::Bool(b), .. }) if *b == value);
    if it.conditions.iter().any(|condition| is(condition, false)) {
        return otherwise.map(|other| other.body).unwrap_or_default();
    }
    let conditions: Vec<Condition> = it.conditions.into_iter().filter(|condition| !is(condition, true)).collect();
    let then = simple(it.then);
    if conditions.is_empty() {
        return then;
    }
    let otherwise = otherwise.filter(|other| !other.body.is_empty());
    if then.is_empty() && otherwise.is_none() {
        return Vec::new();
    }
    vec![Statement::If(If { conditions, then, otherwise, place: it.place })]
}

pub fn is_pass(body: &[Statement]) -> bool {
    matches!(body, [Statement::Do(e)] if e.kind == make::function("ui.pass", Vec::new()).kind)
}

pub fn passes(body: &[Statement]) -> bool {
    let mut found = false;
    let mut body = body.to_vec();
    let pass = make::function("ui.pass", Vec::new()).kind;
    each_in(&mut body, &mut |e| found |= e.kind == pass);
    found
}

pub fn without_passes(body: Vec<Statement>) -> Vec<Statement> {
    let kept =
        body.into_iter().filter(|statement| !is_pass(std::slice::from_ref(statement))).map(
            |statement| match statement {
                Statement::If(it) => {
                    let otherwise =
                        it.otherwise.map(|other| Else { body: without_passes(other.body), place: other.place });
                    let otherwise = otherwise.filter(|other| !other.body.is_empty());
                    Statement::If(If { then: without_passes(it.then), otherwise, ..it })
                }
                other => other,
            },
        );
    kept.collect()
}

pub fn taken(body: Vec<Statement>) -> (Option<Expr>, Vec<Statement>) {
    let [Statement::If(it)] = &body[..] else { return (None, body) };
    let mut last = Some(it);
    let mut when: Vec<Expr> = Vec::new();
    while let Some(one) = last {
        let all = one.conditions.iter().map(|condition| match condition {
            Condition::Is(e) => Some(e.clone()),
            Condition::Has { .. } => None,
        });
        let Some(all) = all.collect::<Option<Vec<Expr>>>() else { return (None, body) };
        let joined = all.into_iter().reduce(|a, b| both(BinaryOp::And, a, b));
        when.extend(joined);
        last = match one.otherwise.as_ref().map(|other| &other.body[..]) {
            None => None,
            Some(other) if is_pass(other) => None,
            Some([Statement::If(next)]) => Some(next),
            Some(_) => return (None, body),
        };
    }
    let is_one = when.len() == 1;
    let when = when.into_iter().reduce(|a, b| both(BinaryOp::Or, a, b));
    let body = without_passes(body);
    match (is_one, body) {
        (true, mut body) => match body.pop() {
            Some(Statement::If(it)) => (when, it.then),
            other => (when, other.into_iter().collect()),
        },
        (false, body) => (when, body),
    }
}

fn both(op: BinaryOp, a: Expr, b: Expr) -> Expr {
    make::made(ExprKind::Binary(op, Box::new(a), Box::new(b)))
}

pub fn waits(body: &[Statement]) -> bool {
    let is_await = |e: &Expr| matches!(e.kind, ExprKind::Await { .. });
    body.iter().any(|statement| match statement {
        Statement::Let(one) | Statement::Var(one) => is_await(&one.value),
        Statement::Change { value, .. } => is_await(value),
        Statement::Do(e) => is_await(e),
        Statement::Animate { body, .. } => waits(body),
        Statement::If(it) => waits(&it.then) || it.otherwise.as_ref().is_some_and(|other| waits(&other.body)),
        Statement::For(it) => waits(&it.body),
        Statement::Try { body, catch, .. } => waits(body) || waits(&catch.body),
        Statement::Emit { .. } | Statement::Switch(_) | Statement::Return { .. } => false,
    })
}

pub fn each_in(body: &mut [Statement], f: &mut impl FnMut(&mut Expr)) {
    for statement in body {
        match statement {
            Statement::Let(one) | Statement::Var(one) => each(&mut one.value, f),
            Statement::Change { target, value, .. } => {
                for step in &mut target.steps {
                    if let Step::At(at) = step {
                        each(at, f);
                    }
                }
                each(value, f);
            }
            Statement::Do(e) => each(e, f),
            Statement::Emit { arguments, .. } => each_argument(arguments, f),
            Statement::Animate { curve, body, .. } => {
                each(curve, f);
                each_in(body, f);
            }
            Statement::If(it) => {
                for condition in &mut it.conditions {
                    match condition {
                        Condition::Is(e) => each(e, f),
                        Condition::Has { value, .. } => value.iter_mut().for_each(|e| each(e, f)),
                    }
                }
                each_in(&mut it.then, f);
                if let Some(other) = &mut it.otherwise {
                    each_in(&mut other.body, f);
                }
            }
            Statement::For(it) => {
                each(&mut it.list, f);
                each_in(&mut it.body, f);
            }
            Statement::Switch(it) => {
                each(&mut it.value, f);
                it.cases.iter_mut().for_each(|case| each_in(&mut case.body, f));
                if let Some(other) = &mut it.otherwise {
                    each_in(&mut other.body, f);
                }
            }
            Statement::Try { body, catch, .. } => {
                each_in(body, f);
                each_in(&mut catch.body, f);
            }
            Statement::Return { value, .. } => value.iter_mut().for_each(|e| each(e, f)),
        }
    }
}

fn each_argument(arguments: &mut [Argument], f: &mut impl FnMut(&mut Expr)) {
    for argument in arguments {
        match &mut argument.value {
            ArgumentValue::Value(e) => each(e, f),
            ArgumentValue::Binding(target) => {
                for step in &mut target.steps {
                    if let Step::At(at) = step {
                        each(at, f);
                    }
                }
            }
        }
    }
}

pub fn each(e: &mut Expr, f: &mut impl FnMut(&mut Expr)) {
    match &mut e.kind {
        ExprKind::Text(pieces) => {
            for piece in pieces {
                if let Piece::Value(e) = piece {
                    each(e, f);
                }
            }
        }
        ExprKind::List(items) => items.iter_mut().for_each(|e| each(e, f)),
        ExprKind::Dictionary(items) => {
            for (key, value) in items {
                each(key, f);
                each(value, f);
            }
        }
        ExprKind::Copy { of, changes } => {
            each(of, f);
            changes.iter_mut().for_each(|(_, e)| each(e, f));
        }
        ExprKind::Member { of, .. } | ExprKind::Unary(_, of) => each(of, f),
        ExprKind::Index { of, at } => {
            each(of, f);
            each(at, f);
        }
        ExprKind::Call { of, arguments } => {
            each(of, f);
            each_argument(arguments, f);
        }
        ExprKind::Binary(_, a, b) => {
            each(a, f);
            each(b, f);
        }
        ExprKind::Choose { condition, then, otherwise } => {
            each(condition, f);
            each(then, f);
            each(otherwise, f);
        }
        ExprKind::Switch(it) => {
            each(&mut it.value, f);
            it.cases.iter_mut().for_each(|case| each(&mut case.body, f));
            if let Some(other) = &mut it.otherwise {
                each(&mut other.body, f);
            }
        }
        ExprKind::Lambda { body, .. } => each(body, f),
        ExprKind::Await { timeout, call } => {
            timeout.iter_mut().for_each(|e| each(e, f));
            each(call, f);
        }
        ExprKind::Timer { seconds, body, .. } => {
            each(seconds, f);
            each_in(body, f);
        }
        ExprKind::Nil
        | ExprKind::Bool(_)
        | ExprKind::Int(_)
        | ExprKind::Number(_)
        | ExprKind::Percent(_)
        | ExprKind::Pixels(_)
        | ExprKind::Color(_)
        | ExprKind::Raw(_)
        | ExprKind::Name(_)
        | ExprKind::Dot(_) => {}
    }
    f(e);
}
