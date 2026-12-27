use std::collections::VecDeque;

use super::super::checked::{BinaryOp, Expr, ExprKind, Given, Type, UnaryOp, Value};
use super::super::table;

pub fn is_zero(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Int(0))
}

pub fn branches(e: &Expr) -> Vec<&Expr> {
    let mut all = Vec::new();
    let mut open = vec![e];
    while let Some(e) = open.pop() {
        match &e.kind {
            ExprKind::Choose { then, otherwise, .. } => open.extend([&**otherwise, &**then]),
            ExprKind::Binary(BinaryOp::Coalesce, a, b) => open.extend([&**b, &**a]),
            ExprKind::Widen(of) => open.push(of),
            ExprKind::Switch(switch) => {
                open.extend(&switch.otherwise);
                open.extend(switch.cases.iter().rev().map(|case| &case.body));
            }
            _ => all.push(e),
        }
    }
    all
}

pub fn percentage_for_a_length<'e>(e: &'e Expr, wanted: &[Type]) -> Option<&'e Expr> {
    let mut open: VecDeque<(&Expr, &Type)> = wanted.iter().map(|ty| (e, ty)).collect();
    while let Some((e, wanted)) = open.pop_front() {
        for one in branches(e) {
            match (&one.kind, wanted.unwrapped()) {
                (_, Type::Length) if matches!(one.ty.unwrapped(), Type::Percent | Type::Extent) => return Some(one),
                (ExprKind::List(all), Type::List(of)) => open.extend(all.iter().map(|one| (one, &**of))),
                (ExprKind::Dictionary(all), Type::Dictionary(of)) => {
                    open.extend(all.iter().map(|(_, one)| (one, &**of)));
                }
                _ => {}
            }
        }
    }
    None
}

pub fn is_blank(ty: &Type) -> bool {
    match ty {
        Type::Nil | Type::Wrong => true,
        Type::List(of) | Type::Dictionary(of) | Type::Optional(of) => is_blank(of),
        Type::Function(_, to) => is_blank(to),
        _ => false,
    }
}

pub fn is_settled(ty: &Type) -> bool {
    match ty {
        Type::Nil | Type::Wrong => false,
        Type::List(of) | Type::Dictionary(of) | Type::Optional(of) | Type::BuiltInOf(_, of) => is_settled(of),
        Type::Function(from, to) => from.iter().all(is_settled) && is_settled(to),
        _ => true,
    }
}

pub fn fitted(e: &mut Expr, wanted: &Type) -> bool {
    if e.ty.fits(wanted) {
        settle(e, wanted);
        return true;
    }
    if written(e, wanted) || plain(e, wanted) {
        return true;
    }
    if let Some(ty) = e.ty.widened(wanted) {
        widen(e, ty);
        return true;
    }
    each(e, wanted, &mut fitted)
}

fn widen(e: &mut Expr, ty: Type) {
    let place = e.place;
    let of = Box::new(std::mem::replace(e, Expr { kind: ExprKind::Nil, ty: Type::Nil, place }));
    *e = Expr { kind: ExprKind::Widen(of), ty, place };
}

fn is_written(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_) => true,
        ExprKind::Unary(UnaryOp::Neg, of) => is_written(of),
        ExprKind::List(all) => !all.is_empty() && all.iter().all(is_written),
        ExprKind::Choose { then, otherwise, .. } => is_written(then) && is_written(otherwise),
        _ => false,
    }
}

fn written(e: &mut Expr, wanted: &Type) -> bool {
    if !is_written(e) {
        return false;
    }
    match (&mut e.kind, wanted.unwrapped()) {
        (ExprKind::Int(n), Type::Number | Type::Length | Type::Extent) => {
            (e.kind, e.ty) = (ExprKind::Number(*n as f64), Type::Number);
            true
        }
        (ExprKind::Int(0), Type::Px | Type::PxPart) => {
            (e.kind, e.ty) = (ExprKind::Pixels(0.0), Type::Px);
            true
        }
        (ExprKind::Int(0), Type::Percent) => {
            (e.kind, e.ty) = (ExprKind::Percent(0.0), Type::Percent);
            true
        }
        (ExprKind::Unary(_, of), wanted) => {
            let is_right = written(of, wanted);
            if is_right {
                e.ty = of.ty.clone();
            }
            is_right
        }
        (ExprKind::List(_) | ExprKind::Choose { .. }, _) => each(e, wanted, &mut written),
        _ => false,
    }
}

fn plain(e: &mut Expr, wanted: &Type) -> bool {
    let Type::BuiltIn(name) = wanted.unwrapped() else { return false };
    let shape = table::shape(name);
    let choice = shape.and_then(|shape| shape.plain.and_then(|plain| shape.choice(plain)));
    let Some((choice, argument)) = choice.and_then(|choice| Some((choice, choice.arguments.first()?))) else {
        return false;
    };
    let place = e.place;
    if !argument.accepts().iter().any(|ty| fitted(e, ty)) {
        return false;
    }
    let value = std::mem::replace(e, Expr { kind: ExprKind::Nil, ty: Type::Nil, place });
    let given = vec![Given { name: argument.name, value: Value::Expr(value) }];
    let kind = ExprKind::Make { choice: Some(choice.name), given };
    *e = Expr { kind, ty: Type::BuiltIn(name), place };
    true
}

fn each(e: &mut Expr, wanted: &Type, fit: &mut dyn FnMut(&mut Expr, &Type) -> bool) -> bool {
    match (&mut e.kind, wanted.unwrapped()) {
        (ExprKind::List(all), Type::List(of)) => {
            if !all.iter_mut().all(|one| fit(one, of)) {
                return false;
            }
            let ty = all.iter().try_fold(Type::Wrong, |ty, one| ty.joined(&one.ty));
            e.ty = Type::list(ty.filter(is_settled).unwrap_or_else(|| (**of).clone()));
            true
        }
        (ExprKind::Dictionary(all), Type::Dictionary(of)) => {
            if !all.iter_mut().all(|(_, one)| fit(one, of)) {
                return false;
            }
            let ty = all.iter().try_fold(Type::Wrong, |ty, (_, one)| ty.joined(&one.ty));
            e.ty = Type::dictionary(ty.filter(is_settled).unwrap_or_else(|| (**of).clone()));
            true
        }
        (ExprKind::Choose { then, otherwise, .. }, _) => {
            if !(fit(then, wanted) && fit(otherwise, wanted)) {
                return false;
            }
            e.ty = then.ty.joined(&otherwise.ty).filter(is_settled).unwrap_or_else(|| wanted.clone());
            true
        }
        (ExprKind::Switch(switch), _) => {
            let bodies = || switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise);
            if !bodies().all(|body| can_be(body, wanted)) {
                return false;
            }
            let bodies = switch.cases.iter_mut().map(|case| &mut case.body).chain(&mut switch.otherwise);
            let mut ty = Some(Type::Wrong);
            for body in bodies {
                fit(body, wanted);
                ty = ty.and_then(|ty| ty.joined(&body.ty));
            }
            e.ty = ty.filter(is_settled).unwrap_or_else(|| wanted.clone());
            true
        }
        _ => false,
    }
}

fn can_be(e: &Expr, wanted: &Type) -> bool {
    e.ty.fits(wanted) || e.ty.widened(wanted).is_some() || is_zero(e) && wanted.of_zero() != Type::Int
}

fn settle(e: &mut Expr, wanted: &Type) {
    if !is_blank(&e.ty) || e.ty == Type::Wrong {
        return;
    }
    if each(e, wanted, &mut fitted) {
        return;
    }
    match (&mut e.kind, wanted) {
        (ExprKind::Lambda { body, .. }, Type::Function(_, result)) => {
            fitted(body, result);
            if let Type::Function(_, to) = &mut e.ty {
                **to = if is_settled(&body.ty) { body.ty.clone() } else { (**result).clone() };
            }
        }
        (ExprKind::Binary(_, a, b), wanted) => {
            let is_right = fitted(a, wanted) && fitted(b, wanted);
            if is_right && is_settled(wanted) {
                e.ty = wanted.unwrapped().clone();
            }
        }
        _ => {}
    }
}

pub fn join(a: &mut Expr, b: &mut Expr) -> Option<Type> {
    if is_zero(a) {
        fitted(a, &b.ty.of_zero());
    } else if is_zero(b) {
        fitted(b, &a.ty.of_zero());
    }
    let ty = a.ty.joined(&b.ty)?;
    (fitted(a, &ty) && fitted(b, &ty)).then_some(ty)
}

pub fn joined(all: &mut [&mut Expr]) -> Result<Type, usize> {
    let mut ty = Type::Wrong;
    for (i, one) in all.iter().enumerate().filter(|(_, one)| !is_zero(one)) {
        ty = ty.joined(&one.ty).ok_or(i)?;
    }
    for (i, one) in all.iter_mut().enumerate().filter(|(_, one)| is_zero(one)) {
        fitted(one, &ty.of_zero());
        ty = ty.joined(&one.ty).ok_or(i)?;
    }
    for one in all {
        fitted(one, &ty);
    }
    Ok(ty)
}

pub fn as_told(e: Expr, ty: &Type) -> Expr {
    if e.ty == *ty || !is_settled(ty) {
        return e;
    }
    let place = e.place;
    match (&e.kind, ty) {
        (ExprKind::Nil | ExprKind::List(_) | ExprKind::Dictionary(_) | ExprKind::Choose { .. }, _) => {
            Expr { ty: ty.clone(), ..e }
        }
        (_, Type::Optional(_)) if !matches!(e.ty, Type::Optional(_) | Type::Wrong) => {
            let condition = Box::new(Expr { kind: ExprKind::Bool(true), ty: Type::Bool, place });
            let otherwise = Box::new(Expr { kind: ExprKind::Nil, ty: Type::Nil, place });
            let kind = ExprKind::Choose { condition, then: Box::new(e), otherwise };
            Expr { kind, ty: ty.clone(), place }
        }
        _ => e,
    }
}
