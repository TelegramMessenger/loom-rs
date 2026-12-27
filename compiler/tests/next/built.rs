use loom_compiler::next::parser::parse;
use loom_compiler::next::place::Place;
use loom_compiler::next::print::print;
use loom_compiler::next::syntax::*;

const NOWHERE: Place = Place { file: 0, start: 0, end: 0 };

fn name(text: &str) -> Name {
    Name { text: text.into(), place: NOWHERE }
}

fn expr(kind: ExprKind) -> Expr {
    Expr { kind, place: NOWHERE }
}

fn ty(kind: TypeKind) -> TypeName {
    TypeName { kind, place: NOWHERE }
}

fn named(text: &str) -> TypeName {
    ty(TypeKind::Named { library: None, name: name(text) })
}

fn written(ty: Option<TypeName>, value: Expr) -> String {
    let constant = Constant { name: name("a"), ty, value, place: NOWHERE };
    let file = File { declarations: vec![Declaration::Constant(constant)], ..File::default() };
    let written = print(&file);
    let (again, mistakes) = parse(&written, 0);
    assert!(mistakes.is_empty(), "{written}{mistakes:?}");
    assert_eq!(print(&again), written);
    written.trim_end().trim_start_matches("let a").to_owned()
}

#[test]
fn numbers_no_text_gives_are_written_so_that_they_can_be_read() {
    let abs = |kind| expr(ExprKind::Member { of: Box::new(expr(kind)), name: name("abs"), optional: false });
    let negated = |kind| expr(ExprKind::Unary(UnaryOp::Neg, Box::new(expr(kind))));
    assert_eq!(written(None, abs(ExprKind::Int(-5))), " = (-5).abs");
    assert_eq!(written(None, abs(ExprKind::Number(-1.5))), " = (-1.5).abs");
    assert_eq!(written(None, abs(ExprKind::Percent(-50.0))), " = (-50%).abs");
    assert_eq!(written(None, expr(ExprKind::Pixels(-2.0))), " = -2px");
    assert_eq!(written(None, negated(ExprKind::Int(-5))), " = --5");
    assert_eq!(written(None, expr(ExprKind::Int(i64::MIN))), " = -9223372036854775807 - 1");
    let largest = written(None, expr(ExprKind::Number(f64::INFINITY)));
    assert_eq!(largest.trim_start_matches(" = ").parse(), Ok(f64::MAX));
}

#[test]
fn a_function_type_that_may_be_nil_has_brackets() {
    let function = ty(TypeKind::Function(vec![named("A")], Box::new(named("B"))));
    let maybe = ty(TypeKind::Optional(Box::new(function)));
    let nil = || expr(ExprKind::Nil);
    assert_eq!(written(Some(maybe.clone()), nil()), ": (A => B)? = nil");
    let list = ty(TypeKind::List(Box::new(maybe.clone())));
    assert_eq!(written(Some(list), nil()), ": [(A => B)?] = nil");
    let taking = ty(TypeKind::Function(vec![maybe], Box::new(named("C"))));
    assert_eq!(written(Some(taking), nil()), ": (A => B)? => C = nil");
}

#[test]
fn a_comment_has_the_line_ends_of_the_page() {
    let (file, mistakes) = parse("/* a\r\n b */\r\nlet a = 1 // c\r\n", 0);
    assert!(mistakes.is_empty());
    assert_eq!(print(&file), "/* a\n b */\nlet a = 1 // c\n");
}

#[test]
fn await_takes_one_timeout() {
    let (_, mistakes) = parse("func a() { await(timeout: 1, timeout: 2) g() }", 0);
    assert_eq!(mistakes.len(), 1);
    assert_eq!(mistakes[0].message, "`await` takes one `timeout`");
}

#[test]
fn a_number_does_not_run_into_letters() {
    for wrong in ["1e5", "0xff", "1.5e3", "2pxs", "3_000k"] {
        let text = format!("component A {{\n    let a = {wrong}\n    Text(\"a\")\n}}\n");
        let (_, mistakes) = parse(&text, 0);
        let messages: Vec<&str> = mistakes.iter().map(|m| m.message.as_str()).collect();
        let wanted = format!("`{wrong}` isn't a number. Numbers have no exponent, and aren't hexadecimal");
        assert_eq!(messages, [wanted.as_str()]);
    }
}
