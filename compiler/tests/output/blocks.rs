use loom_compiler::next::checked::{Value as Value_, *};
use loom_page::Value;

use crate::build::*;
use crate::names::{Counting, button, counting, saves, sender, times};
use crate::shown::Shown;
use crate::{new, refused};

fn waits(ask: ExternId, into: Option<LocalId>) -> Statement {
    let what = Awaited::Extern { function: ask, given: vec![] };
    Statement::Await { what, timeout: None, into: into.map(target), place: NOWHERE }
}

fn names(c: &mut Counting, kind: LocalKind, name: &str, value: Expr) -> (LocalId, Statement) {
    let local = local(&mut c.page, kind, name, Type::Int);
    (local, Statement::Let(Let { local, value }))
}

fn after(seconds: i64, body: Vec<Statement>) -> Statement {
    Statement::Timer { kind: TimerKind::After, seconds: int(seconds), body, into: None, place: NOWHERE }
}

fn function(c: &mut Counting, of: Option<u32>, body: FunctionBody) -> FunctionId {
    let name = format!("f{}", c.page.functions.len());
    let of = of.map(ComponentId);
    let result = Type::Int;
    c.page.functions.push(Function {
        name,
        of,
        is_public: false,
        waits: false,
        parameters: vec![],
        result,
        body,
        place: NOWHERE,
    });
    FunctionId(c.page.functions.len() as u32 - 1)
}

fn gives(c: &mut Counting, of: Option<u32>, result: Expr) -> FunctionId {
    function(c, of, FunctionBody::Value { lets: vec![], result })
}

fn calls(id: FunctionId) -> Expr {
    call(Type::Int, Called::Function(id), vec![])
}

fn plus(a: Expr, b: Expr) -> Expr {
    binary(Type::Int, BinaryOp::Add, a, b)
}

fn text_of(value: Expr) -> View {
    View::BuiltIn(view("Text", vec![given("text", join(vec![value]))]))
}

fn did(mut c: Counting, body: Vec<Statement>) -> String {
    c.main.views.push(button("Go", body));
    let mut page = c.opened(vec![]);
    page.click("Go");
    page.did()
}

#[test]
fn a_let_keeps_what_a_var_was() {
    let mut c = counting();
    let (a, a_is) = names(&mut c, LocalKind::Var, "a", int(1));
    let (b, b_is) = names(&mut c, LocalKind::Var, "b", int(2));
    let was = read(&c.page, a);
    let (kept, kept_is) = names(&mut c, LocalKind::Let, "kept", was);
    let swap = vec![a_is, b_is, kept_is, set(a, read(&c.page, b)), set(b, read(&c.page, kept))];
    let (a, b) = (saves(c.save, read(&c.page, a)), saves(c.save, read(&c.page, b)));
    assert_eq!(did(c, [swap, vec![a, b]].concat()), "save[Int(2)]\nsave[Int(1)]\n");
}

#[test]
fn a_name_of_an_if_let_keeps_what_a_var_was() {
    let mut c = counting();
    let (a, a_is) = names(&mut c, LocalKind::Var, "a", int(1));
    let kept = local(&mut c.page, LocalKind::Let, "kept", Type::Int);
    let inside = vec![set(a, int(9)), saves(c.save, read(&c.page, kept))];
    let branch = Statement::If(when_has(kept, read(&c.page, a), inside));
    assert_eq!(did(c, vec![a_is, branch]), "save[Int(1)]\n");
}

#[test]
fn a_let_after_an_if_let_has_its_own_value() {
    let mut c = counting();
    let result = plus(times(&c.page, c.count, 100), int(1));
    let f = gives(&mut c, Some(0), result);
    let x = local(&mut c.page, LocalKind::Let, "x", Type::Int);
    let branch = Statement::If(when_has(x, calls(f), vec![saves(c.save, read(&c.page, x))]));
    let sevenfold = times(&c.page, c.count, 7);
    let (y, y_is) = names(&mut c, LocalKind::Let, "y", sevenfold);
    let last = saves(c.save, read(&c.page, y));
    assert_eq!(did(c, vec![branch, y_is, set(LocalId(0), int(5)), last]), "save[Int(101)]\nsave[Int(7)]\n");
}

#[test]
fn a_timer_goes_on_after_an_answer_and_after_a_loop() {
    let mut c = counting();
    let got = local(&mut c.page, LocalKind::Let, "got", Type::Int);
    let item = local(&mut c.page, LocalKind::Item, "item", Type::Int);
    let each = For {
        item,
        index: None,
        list: expr(Type::list(Type::Int), ExprKind::List(vec![int(1), int(2)])),
        key: None,
        body: vec![saves(c.save, read(&c.page, item))],
        place: NOWHERE,
    };
    let first = after(1, vec![waits(c.ask, Some(got)), saves(c.save, read(&c.page, got))]);
    let second = after(2, vec![Statement::For(each), saves(c.save, int(99))]);
    c.main.views.push(button("Go", vec![first, second]));
    let mut page = c.opened(vec![]);
    page.click("Go");
    page.wait(1.5);
    page.answer(Ok(Value::Int(8)));
    assert_eq!(page.did(), "await ask[]\nsave[Int(8)]\n");
    page.wait(1.0);
    assert_eq!(page.did(), "save[Int(1)]\nsave[Int(2)]\nsave[Int(99)]\n");
}

fn asks_first(c: &mut Counting) -> (Component, Component, EventId) {
    let (sender, picked) = sender(c, &["Pick"]);
    let done = event(&mut c.page, "done", &[]);
    let mut middle = component("Middle", &[]);
    middle.events.push(done);
    middle.sends.push(done);
    let body = vec![waits(c.ask, None), emit(done, vec![])];
    let heard = vec![heard(picked, action(vec![], body))];
    let id = Some(Value_::Expr(int(8)));
    middle.views.push(View::Component(Use { heard, ..used(ComponentId(1), vec![id]) }));
    (sender, middle, done)
}

#[test]
fn two_uses_of_a_component_are_heard_apart() {
    let mut c = counting();
    let (sender, middle, done) = asks_first(&mut c);
    for n in 1..=2 {
        let heard = vec![heard(done, action(vec![], vec![saves(c.save, int(n))]))];
        c.main.views.push(View::Component(Use { heard, ..used(ComponentId(2), vec![]) }));
    }
    let document = {
        c.page.components.extend([c.main, sender, middle]);
        new(&c.page)
    };
    let mut page = Shown::open(document, &[]);
    let places: Vec<_> = page.places_of("Pick").collect();
    for (n, (x, y)) in (1..=2).zip(places) {
        page.click_at(x, y);
        page.answer(Ok(Value::Null));
        assert_eq!(page.did(), format!("await ask[]\nsave[Int({n})]\n"));
    }
}

#[test]
fn an_exclusive_block_for_an_event_in_a_row_is_refused() {
    let mut c = counting();
    let (sender, picked) = sender(&mut c, &["Pick"]);
    let item = local(&mut c.page, LocalKind::Item, "item", Type::Int);
    let waiting = Action { overlap: Overlap::Exclusive, ..action(vec![], vec![waits(c.ask, None)]) };
    let id = Some(Value_::Expr(read(&c.page, item)));
    let row = Use { heard: vec![heard(picked, waiting)], ..used(ComponentId(1), vec![id]) };
    let list = expr(Type::list(Type::Int), ExprKind::List(vec![int(1), int(2)]));
    let each = For { item, index: None, list, key: None, body: vec![View::Component(row)], place: NOWHERE };
    c.main.views.push(View::For { each, on_move: None });
    c.page.components.extend([c.main, sender]);
    assert_eq!(refused(&c.page), "A block in a row that runs one at a time can't be compiled");
}

#[test]
fn a_function_reads_a_let_s_new_value_whatever_its_size() {
    for size in 0..5 {
        let mut c = counting();
        let doubled = c.doubled();
        let result = (0..size).fold(read(&c.page, doubled), |sum, _| plus(sum, read(&c.page, doubled)));
        let f = gives(&mut c, Some(0), result);
        let asks = function(&mut c, Some(0), FunctionBody::Actions(vec![]));
        let shown = saves(c.save, calls(f));
        c.page.functions[asks.0 as usize].body = FunctionBody::Actions(vec![waits(c.ask, None), shown.clone()]);
        let waited = Statement::Await {
            what: Awaited::Function { function: asks, given: vec![] },
            timeout: None,
            into: None,
            place: NOWHERE,
        };
        let body = vec![set(c.count, int(50)), shown, waited];
        c.main.views.push(button("Go", body));
        let mut page = c.opened(vec![]);
        page.click("Go");
        page.answer(Ok(Value::Null));
        let saved = format!("save[Int({})]\n", 100 * (size + 1));
        assert_eq!(page.did(), format!("{saved}await ask[]\n{saved}"));
    }
}

#[test]
fn a_function_reads_a_parameter_as_it_is_now() {
    let mut c = counting();
    let n = local(&mut c.page, LocalKind::Parameter, "n", Type::Int);
    let on = local(&mut c.page, LocalKind::Binding, "on", Type::Int);
    let result = (0..5).fold(read(&c.page, n), |sum, _| plus(sum, read(&c.page, n)));
    let f = gives(&mut c, Some(1), result);
    let mut inner = component("Inner", &[n, on]);
    inner.views.push(button("Go", vec![set(on, int(50)), saves(c.save, calls(f))]));
    let given = vec![Some(Value_::Expr(read(&c.page, c.count))), Some(Value_::Binding(target(c.count)))];
    c.main.views.push(View::Component(used(ComponentId(1), given)));
    let mut page = c.opened(vec![inner]);
    page.click("Go");
    assert_eq!(page.did(), "save[Int(300)]\n");
}

#[test]
fn a_component_s_let_calls_a_function_of_the_component() {
    let mut c = counting();
    let n = local(&mut c.page, LocalKind::Parameter, "n", Type::Int);
    let result = times(&c.page, n, 3);
    let f = gives(&mut c, Some(1), result);
    let mut inner = component("Inner", &[n]);
    let (named, _) = names(&mut c, LocalKind::Let, "named", int(0));
    inner.lets.push(Let { local: named, value: calls(f) });
    inner.views = vec![text_of(read(&c.page, named)), text_of(read(&c.page, named))];
    let count = Some(Value_::Expr(plus(read(&c.page, c.count), int(1))));
    c.main.views.push(View::Component(used(ComponentId(1), vec![count])));
    c.opened(vec![inner]).place_of("6");
}

#[test]
fn a_value_that_the_app_gives_is_asked_for_once() {
    let mut c = counting();
    let now = external(&mut c.page, CodeKind::Function, "now", &[("n", Type::Int)], Some(Type::Int));
    let picked = event(&mut c.page, "picked", &[("id", Type::Int)]);
    let got = local(&mut c.page, LocalKind::Given, "got", Type::Int);
    let mut sender = component("Sender", &[]);
    sender.events.push(picked);
    sender.sends.push(picked);
    sender.views.push(button("Pick", vec![emit(picked, vec![call(Type::Int, Called::Extern(now), vec![int(4)])])]));
    let body = vec![waits(c.ask, None), saves(c.save, read(&c.page, got)), saves(c.save, read(&c.page, got))];
    let heard = vec![heard(picked, action(vec![got], body))];
    c.main.views.push(View::Component(Use { heard, ..used(ComponentId(1), vec![]) }));
    let mut page = c.opened(vec![sender]);
    page.click("Pick");
    let asked = page.calls();
    page.answer(Ok(Value::Null));
    assert_eq!(page.did(), "await ask[]\nsave[Int(4)]\nsave[Int(4)]\n");
    assert_eq!((asked, page.calls()), (1, 1));
}

#[test]
fn a_change_of_an_item_that_is_not_there_does_nothing() {
    for (at, expected) in [(1, "3, 9"), (2, "3, 4"), (-1, "3, 4")] {
        let mut c = counting();
        let list = local(&mut c.page, LocalKind::Var, "list", Type::list(Type::Int));
        let is = Let { local: list, value: expr(Type::list(Type::Int), ExprKind::List(vec![int(3), int(4)])) };
        let into = Target { local: list, steps: vec![Step::Index(int(at))] };
        let change = Statement::Change { target: into, how: Change::Set(int(9)), place: NOWHERE };
        let joined =
            call(Type::String, Called::BuiltIn { name: "join", form: 0 }, vec![read(&c.page, list), text(", ")]);
        let last = saves(c.save, joined);
        assert_eq!(did(c, vec![Statement::Let(is), change, last]), format!("save[String({expected:?})]\n"));
    }
}

#[test]
fn a_timeout_on_a_function_of_the_page_is_refused() {
    let mut c = counting();
    let asks = vec![waits(c.ask, None)];
    let f = function(&mut c, None, FunctionBody::Actions(asks));
    let what = Awaited::Function { function: f, given: vec![] };
    let waits = Statement::Await { what, timeout: Some(int(2)), into: None, place: NOWHERE };
    c.main.views.push(button("Go", vec![waits]));
    c.page.components.push(c.main);
    assert_eq!(refused(&c.page), "A timeout on a function of the page can't be compiled");
}

fn chain(c: &mut Counting, length: usize, next: impl Fn(Expr) -> Expr) -> LocalId {
    let mut last = c.count;
    for n in 0..length {
        let value = next(read(&c.page, last));
        last = local(&mut c.page, LocalKind::Let, &format!("l{n}"), Type::Int);
        c.main.lets.push(Let { local: last, value });
    }
    last
}

#[test]
fn a_long_chain_of_lets_stays_small() {
    for (length, reads_twice) in [(40, true), (300, false)] {
        let mut c = counting();
        let last = chain(&mut c, length, |of| match reads_twice {
            true => binary(Type::Int, BinaryOp::Sub, plus(of.clone(), int(1)), times_two(of)),
            false => plus(of, int(1)),
        });
        let body = vec![saves(c.save, read(&c.page, last))];
        let f = function(&mut c, Some(0), FunctionBody::Actions(body));
        c.page.functions[f.0 as usize].is_public = true;
        c.main.views.push(text_of(read(&c.page, last)));
        c.page.components.push(c.main);
        let document = new(&c.page);
        let longest = document.exprs.iter().map(|e| e.code.len()).max().unwrap();
        assert!(longest < 1000, "{longest}");
        let mut page = Shown::open(document, &[]);
        assert!(page.view.send("f0", &[]));
        page.update();
        let shown = if reads_twice { 1 } else { 301 };
        assert_eq!(page.did(), format!("save[Int({shown})]\n"));
    }
}

fn times_two(of: Expr) -> Expr {
    binary(Type::Int, BinaryOp::Mul, of, int(2))
}

#[test]
fn names_that_an_if_has_to_work_out_write_its_else_once() {
    let mut c = counting();
    let title = external(&mut c.page, CodeKind::Function, "title", &[("n", Type::Int)], Some(Type::Int));
    let mut body = vec![saves(c.save, int(0))];
    for n in 0..12 {
        let conditions = (0..2).map(|k| {
            let local = local(&mut c.page, LocalKind::Let, &format!("a{n}{k}"), Type::Int);
            let nothing = call(Type::Int, Called::Extern(title), vec![nil()]);
            Condition::Has(Let { local, value: if k == 0 { nothing } else { plus(calls_app(title, n), int(1)) } })
        });
        let conditions = conditions.collect();
        let then = vec![saves(c.save, int(n))];
        body = vec![Statement::If(If { conditions, then, otherwise: body, place: NOWHERE })];
    }
    c.main.views.push(button("Go", body));
    c.page.components.push(c.main);
    let document = new(&c.page);
    assert!(document.exprs.len() < 100, "{}", document.exprs.len());
    let mut page = Shown::open(document, &[]);
    page.click("Go");
    assert_eq!(page.did(), "save[Int(0)]\n");
}

fn calls_app(id: ExternId, n: i64) -> Expr {
    call(Type::Int, Called::Extern(id), vec![int(n)])
}

#[test]
fn functions_that_call_the_next_one_twice_are_refused_soon() {
    let mut c = counting();
    let mut last = vec![saves(c.save, int(0))];
    for _ in 0..25 {
        let f = function(&mut c, None, FunctionBody::Actions(last));
        last = vec![Statement::Call(call(Type::Nil, Called::Function(f), vec![])); 2];
    }
    c.main.views.push(button("Go", last));
    c.page.components.push(c.main);
    assert_eq!(refused(&c.page), "This is too much for one place. Split it.");
}

#[test]
fn a_tap_on_a_field_is_refused() {
    let mut c = counting();
    let field = view("TextField", vec![given("placeholder", text("Name"))]);
    c.main.views.push(View::BuiltIn(field.with(on("onTap", vec![saves(c.save, int(1))]))));
    c.page.components.push(c.main);
    assert_eq!(refused(&c.page), ".onTap on a field can't be compiled");
}
