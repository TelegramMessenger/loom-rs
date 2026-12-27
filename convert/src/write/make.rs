use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{Argument, ArgumentValue, Expr, ExprKind, Name, Piece, UnaryOp};

pub fn expr(kind: ExprKind, place: Place) -> Expr {
    Expr { kind, place }
}

pub fn made(kind: ExprKind) -> Expr {
    Expr { kind, place: Place::default() }
}

pub fn name(text: &str) -> Name {
    Name { text: text.into(), place: Place::default() }
}

pub fn named(text: &str) -> Expr {
    made(ExprKind::Name(text.into()))
}

pub fn dot(text: &str) -> Expr {
    made(ExprKind::Dot(text.into()))
}

pub fn text(text: &str) -> Expr {
    let pieces = if text.is_empty() { Vec::new() } else { vec![Piece::Text(text.into())] };
    made(ExprKind::Text(pieces))
}

pub fn int(n: i64) -> Expr {
    made(ExprKind::Int(n))
}

pub fn yes(value: bool) -> Expr {
    made(ExprKind::Bool(value))
}

pub fn number(n: f64) -> Expr {
    if n < 0.0 {
        return made(ExprKind::Unary(UnaryOp::Neg, Box::new(number(-n))));
    }
    let n = (n * 1e6).round() / 1e6;
    if n.fract() == 0.0 && n < 1e15 { int(n as i64) } else { made(ExprKind::Number(n)) }
}

pub fn plain(value: Expr) -> Argument {
    Argument { label: None, value: ArgumentValue::Value(value) }
}

pub fn labelled(label: &str, value: Expr) -> Argument {
    Argument { label: Some(name(label)), value: ArgumentValue::Value(value) }
}

pub fn call(of: Expr, arguments: Vec<Argument>) -> Expr {
    made(ExprKind::Call { of: Box::new(of), arguments })
}

pub fn function(path: &str, arguments: Vec<Expr>) -> Expr {
    call(dotted(path), arguments.into_iter().map(plain).collect())
}

pub fn dotted(path: &str) -> Expr {
    let mut parts = path.split('.');
    let first = named(parts.next().unwrap_or_default());
    parts.fold(first, member)
}

pub fn member(of: Expr, field: &str) -> Expr {
    made(ExprKind::Member { of: Box::new(of), name: name(field), optional: false })
}

pub fn method(of: Expr, field: &str, arguments: Vec<Expr>) -> Expr {
    call(member(of, field), arguments.into_iter().map(plain).collect())
}

pub fn choice(case: &str, arguments: Vec<Argument>) -> Expr {
    call(dot(case), arguments)
}

pub fn not(of: Expr) -> Expr {
    match of.kind {
        ExprKind::Unary(UnaryOp::Not, inner) => *inner,
        ExprKind::Bool(value) => yes(!value),
        kind => made(ExprKind::Unary(UnaryOp::Not, Box::new(Expr { kind, place: of.place }))),
    }
}
