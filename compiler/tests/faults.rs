use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::next;
use loom_page::drawing::{Look, Text};
use loom_page::faults::{Failure, Fault, FaultKind, Stops};
use loom_page::host::{Format, Host, NoHost};
use loom_page::layout::TextSize;
use loom_page::machine::{Machine, Program};
use loom_page::view::{Logic, View};
use loom_page::{ActionOp, Document, Extra, FaultCode, FaultPlace, Instr, LongList, Value, file, vm};

const ONE_ROW: &str = r#"component Page(rows: [int] = [1], i: int = 0) {
    Text("\(rows[i])")
}"#;

type Told = Rc<RefCell<Vec<String>>>;

struct App(Told);

impl Host for App {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, _: &[Value]) -> Value {
        Value::Null
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, text: &Text, max_width: f64) -> TextSize {
        NoHost.measure_text(text, max_width)
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }

    fn fault(&mut self, fault: &Fault) {
        let Fault { kind, stops, component, file, line, details } = fault;
        assert_eq!(*stops, Stops::Action);
        let kind = if *kind == FaultKind::Index { "index" } else { "steps" };
        self.0.borrow_mut().push(format!("{kind} {component} {file}:{line} {details}"));
    }

    fn fault_place(&mut self, expr: usize, at: usize) -> Option<u32> {
        Some((expr * 1000 + at) as u32)
    }

    fn failed(&mut self, place: u32, failure: Failure) -> bool {
        self.0.borrow_mut().push(format!("{place} {failure:?}"));
        false
    }
}

fn compiled(source: &str) -> Document {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

fn reads(document: &Document) -> Vec<FaultCode> {
    let is_index = |i: &Instr| matches!(i, Instr::Index | Instr::LocalIndex(..));
    let of_expr = |(e, expr): (usize, &loom_page::Expr)| -> Vec<FaultCode> {
        let code = expr.code.iter().enumerate();
        code.filter(|(_, i)| is_index(i)).map(|(at, _)| FaultCode::Index { expr: e as i32, at: at as u32 }).collect()
    };
    document.exprs.iter().enumerate().flat_map(of_expr).collect()
}

fn writes(document: &Document) -> Vec<FaultCode> {
    fn add(ops: &[ActionOp], action: i32, op: &mut u32, out: &mut Vec<FaultCode>) {
        for each in ops {
            if matches!(each, ActionOp::SetIndex { .. } | ActionOp::SetField { .. }) {
                out.push(FaultCode::Write { action, op: *op });
            }
            *op += 1;
            match each {
                ActionOp::Animate { ops, .. } | ActionOp::Timer { ops, .. } => add(ops, action, op, out),
                ActionOp::IfElse { then, otherwise, .. } => {
                    add(then, action, op, out);
                    add(otherwise, action, op, out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (i, action) in document.actions.iter().enumerate() {
        add(&action.ops, i as i32, &mut 0, &mut out);
    }
    out
}

fn placed(mut document: Document, codes: Vec<FaultCode>, line: impl Fn(usize) -> u32) -> Document {
    let place = |(i, code)| FaultPlace { code, component: "Row".into(), file: "a.loom".into(), line: line(i) };
    let extra: &mut Extra = document.extra.get_or_insert_default();
    extra.places = codes.into_iter().enumerate().map(place).collect();
    file::read(&file::write(&document)).unwrap()
}

fn open(document: Document) -> (View, Told) {
    let told = Told::default();
    let logic = Arc::new(Logic::prepare(&document));
    let mut view = View::with_host(logic, document, Box::new(App(told.clone())));
    view.update(1.0);
    (view, told)
}

fn reading(source: &str) -> (View, Told) {
    let document = compiled(source);
    let codes = reads(&document);
    assert!(!codes.is_empty(), "{source}");
    open(placed(document, codes, |i| i as u32 + 1))
}

fn set(view: &mut View, name: &str, value: Value) {
    let slot = view.slot(name).unwrap();
    view.set(slot, value);
    view.update(2.0);
}

fn take(told: &Told) -> Vec<String> {
    told.borrow_mut().split_off(0)
}

fn of_the_app(len: u64) -> Value {
    Value::LongList(Rc::new(LongList { id: 1, len, version: 0 }))
}

fn numbers(n: i64) -> Value {
    Value::list((0..n).map(Value::Int).collect())
}

#[test]
fn an_index_outside_its_list_is_told_once_in_each_view() {
    let source = r#"component Page(rows: [int] = [1, 2, 3], i: int = 0) {
    Text("\(rows[i])")
}"#;
    let (mut view, told) = reading(source);
    assert!(take(&told).is_empty());
    set(&mut view, "i", Value::Int(2));
    assert!(take(&told).is_empty());
    set(&mut view, "i", Value::Int(3));
    assert_eq!(take(&told), ["index Row a.loom:1 index 3, 3 items"]);
    for i in [-1, 8, 1, 3] {
        set(&mut view, "i", Value::Int(i));
    }
    assert!(take(&told).is_empty());

    let document = view.document().clone();
    let logic = Arc::new(Logic::prepare(&document));
    view.reload(logic, document, Box::new(App(told.clone())));
    view.update(3.0);
    assert_eq!(take(&told), ["index Row a.loom:1 index 3, 3 items"]);
}

#[test]
fn what_is_outside_is_named() {
    for (i, rows, details) in [
        (Value::Int(-1), numbers(1), "index -1, 1 item"),
        (Value::Int(0), numbers(0), "index 0, 0 items"),
        (Value::Null, numbers(2), "index nil, 2 items"),
        (Value::Double(2.5), numbers(2), "index 2.5, 2 items"),
        (Value::string(&"private ".repeat(100_000)), numbers(2), "index a text, 2 items"),
        (numbers(3), numbers(2), "index a list, 2 items"),
        (Value::Bool(true), numbers(0), "index a bool, 0 items"),
    ] {
        let (mut view, told) = reading(ONE_ROW);
        let slot = view.slot("i").unwrap();
        view.set(slot, i);
        set(&mut view, "rows", rows);
        assert_eq!(take(&told), [format!("index Row a.loom:1 {details}")]);
    }
}

#[test]
fn only_a_list_has_an_outside() {
    let (mut view, told) = reading(ONE_ROW);
    for rows in [Value::Null, Value::string("abc"), Value::Int(3), Value::list(vec![Value::Null; 10]), of_the_app(3)] {
        let slot = view.slot("i").unwrap();
        view.set(slot, Value::Int(9));
        set(&mut view, "rows", rows);
    }
    assert!(take(&told).is_empty());
}

#[test]
fn a_page_without_places_tells_nothing() {
    let source = r#"component Page {
    state rows = [1]
    public func write() { rows[7] = 1 }

    Text("\(rows[4])")
}"#;
    let document = compiled(source);
    assert_eq!((reads(&document).len(), writes(&document).len()), (1, 1));
    let (mut view, told) = open(placed(document, Vec::new(), |_| 0));
    view.send("write", &[]);
    assert!(take(&told).is_empty());
}

#[test]
fn mistakes_of_one_kind_on_one_line_are_told_once() {
    let source = r#"component Page(rows: [int] = [1], i: int = 0) {
    VStack {
        Text("\(rows[i])")
        Text("\(rows[i + 1])")
    }
}"#;
    let document = compiled(source);
    let codes = reads(&document);
    assert_eq!(codes.len(), 2);
    let (_, told) = open(placed(document.clone(), codes.clone(), |_| 7));
    assert_eq!(take(&told).len(), 1);
    let (mut view, told) = open(placed(document, codes, |i| i as u32 + 7));
    assert_eq!(take(&told), ["index Row a.loom:8 index 1, 1 item"]);
    set(&mut view, "i", Value::Int(1));
    assert_eq!(take(&told), ["index Row a.loom:7 index 1, 1 item"]);
}

#[test]
fn an_index_in_a_function_and_in_a_closure_is_found() {
    let source = r#"component Page(rows: [int] = [1, 2]) {
    func item(list: [int], i: int) -> int { return i > 100 ? 0 : list[i] }

    VStack {
        Text("\(item(rows, 5))")
        Text([0, 1, 2].map(i => "\(rows[i])").join())
    }
}"#;
    let (_, told) = reading(source);
    let mut told = take(&told);
    told.sort();
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(
        told.iter().any(|t| t.ends_with("index 5, 2 items")) && told.iter().any(|t| t.ends_with("index 2, 2 items"))
    );
}

#[test]
fn both_ways_to_run_an_expression_tell_the_same() {
    let source = r#"component Page(rows: [int] = [1, 2], i: int = 5) {
    func item(list: [int], i: int) -> int { return i > 100 ? 0 : list[i] }
    func deep(n: int) -> int { return n == 0 ? 0 : [1].map(x => deep(n - 1)).sum() }

    VStack {
        Text("\(deep(100))")
        Text("\(rows[i])")
        Text("\(item(rows, i) + 1)")
        Text([0, 1, 2, 3].map(i => "\(rows[i])").join())
        Text("\(rows[0])")
        Text("\([7].at(i) ?? rows[9])")
    }
}"#;
    let document = compiled(source);
    let slots: Vec<Value> = document.state.iter().map(|s| s.initial.clone()).collect();
    let program = Program::prepare(&document.exprs);
    let mut machine = Machine::new(&program);
    let machine_told = Told::default();
    machine.set_host(Box::new(App(machine_told.clone())));
    let mut count = 0;
    for (i, expr) in document.exprs.iter().enumerate() {
        assert!(program.is_prepared(i));
        machine.eval(&program, &document.exprs, i, &slots, &[], &mut 0);
        let told = Told::default();
        let mut host = App(told.clone());
        vm::eval_allowing(expr, &slots, &[], &document.exprs, &mut 0, &mut Vec::new(), vm::STEP_LIMIT, &mut host);
        let told = take(&told);
        count += told.len();
        assert_eq!(take(&machine_told), told);
    }
    assert!(count >= 7, "{count}");
}

#[test]
fn a_write_outside_a_list_is_told_and_changes_nothing() {
    let source = r#"type Person { name: string }

component Page {
    state rows = [1, 2]
    state people = [Person(name: "a")]
    state byName = ["a": 1]

    public func write(i: int, deep: bool) {
        if deep {
            rows[0] = 5
        } else {
            rows[1] = 6
            rows[i] = 9
        }
    }
    public func rename(i: int) { people[i].name = "b" }
    public func put(k: string) { byName[k] = 2 }

    Text("x")
}"#;
    let document = compiled(source);
    let codes = writes(&document);
    assert_eq!(codes.len(), 5);
    let (mut view, told) = open(placed(document, codes, |i| i as u32 + 1));
    let slot = |view: &View, name: &str| view.slots()[view.slot(name).unwrap()].clone();
    view.send("write", &[Value::Int(1), Value::Bool(true)]);
    view.send("write", &[Value::Int(1), Value::Bool(false)]);
    view.send("rename", &[Value::Int(0)]);
    view.send("put", &[Value::string("z")]);
    assert!(take(&told).is_empty());
    let (rows, people) = (slot(&view, "rows"), slot(&view, "people"));
    assert_eq!(rows, Value::list(vec![Value::Int(5), Value::Int(9)]));
    view.send("write", &[Value::Int(2), Value::Bool(false)]);
    assert_eq!(take(&told), ["index Row a.loom:3 index 2, 2 items"]);
    view.send("rename", &[Value::Int(-4)]);
    assert_eq!(take(&told), ["index Row a.loom:4 index -4, 1 item"]);
    assert_eq!((slot(&view, "rows"), slot(&view, "people")), (Value::list(vec![Value::Int(5), Value::Int(6)]), people));
}

fn looping() -> Document {
    let mut document = compiled(
        r#"component Page {
    state n = 0
    public func outer() { n = 1 }
    public func inner() { n = 2 }
    public func done() { n = 3 }

    Text("x")
}"#,
    );
    let [outer, inner, done] = ["outer", "inner", "done"]
        .map(|name| document.handlers.iter().find(|h| &*h.name == name).unwrap().action as usize);
    let jump = |action: usize| ActionOp::Jump { action: action as i32 };
    document.actions[outer].ops.push(jump(inner));
    document.actions[inner].ops.push(jump(done));
    document.actions[done].ops.push(jump(done));
    document
}

#[test]
fn an_action_that_runs_out_of_steps_names_the_loop_that_last_went_round() {
    let document = looping();
    let action = |name: &str| document.handlers.iter().find(|h| &*h.name == name).unwrap().action;
    let [outer, inner, done] = ["outer", "inner", "done"].map(action);
    for (codes, line) in [
        (vec![outer, inner, done], Some(3)),
        (vec![outer, inner], Some(2)),
        (vec![inner], Some(1)),
        (vec![outer], None),
    ] {
        let codes = codes.into_iter().map(|action| FaultCode::Loop { action }).collect();
        let (mut view, told) = open(placed(document.clone(), codes, |i| i as u32 + 1));
        view.send("outer", &[]);
        view.send("outer", &[]);
        let expected: Vec<String> = line.map(|l| format!("steps Row a.loom:{l} 100000 steps")).into_iter().collect();
        assert_eq!(take(&told), expected);
        assert_eq!(view.slots()[view.slot("n").unwrap()], Value::Int(3));
    }
}

#[test]
fn a_loop_and_an_index_on_one_line_are_both_told() {
    let mut document = looping();
    let done = document.handlers.iter().find(|h| &*h.name == "done").unwrap().action;
    let index = document.exprs.len() as i32;
    document.exprs.push(loom_page::Expr::new(vec![Instr::Push(numbers(2)), Instr::Push(Value::Int(2)), Instr::Index]));
    document.actions[done as usize].ops.insert(0, ActionOp::Set { slot: 0, expr: index });
    let codes = vec![FaultCode::Loop { action: done }, FaultCode::Index { expr: index, at: 2 }];
    let (mut view, told) = open(placed(document, codes, |_| 4));
    view.send("done", &[]);
    assert_eq!(take(&told), ["index Row a.loom:4 index 2, 2 items", "steps Row a.loom:4 100000 steps"]);
}

#[test]
fn a_page_that_looks_before_it_reads_is_never_told_of() {
    let source = r#"component Row(rows: [int], i: int) {
    Text("\(rows[i])")
}

component Page(i: int = 3) {
    state rows = [1, 2, 3, 4]

    VStack {
        if i < rows.count() {
            Text("\(rows[i])").opacity(rows[i])
            Row(rows: rows, i: i)
        }
        for k in range(rows.count()) {
            Text("\(rows[k])")
            Row(rows: rows, i: k)
        }
        List {
            for k in range(rows.count()) {
                Row(rows: rows, i: k)
            }
        }
        if rows.count() > 0 {
            Text("\(rows[rows.count() - 1])").transition(.fade).id("\(rows[0])")
        }
        Text("\(i < rows.count() ? rows[i] : 0)").onTap { rows = [] }
    }
}"#;
    for drawn in [false, true] {
        let document = compiled(source);
        let codes = reads(&document);
        assert!(codes.len() > 5, "{}", codes.len());
        let document = placed(document, codes, |i| i as u32 + 1);
        let told = Told::default();
        let logic = Arc::new(Logic::prepare(&document));
        let host = Box::new(App(told.clone()));
        let mut view = if drawn {
            View::drawn(logic, document, host, loom_page::look::Theme::default())
        } else {
            View::with_host(logic, document, host)
        };
        view.resize(300.0, 400.0, 1.0);
        view.update(1.0);
        for (n, i) in [(2, 3), (6, 5), (0, 0), (0, 5), (3, 2), (1, 2), (9, 8), (4, 8), (0, 0), (5, 1)] {
            let slot = view.slot("i").unwrap();
            view.set(slot, Value::Int(i));
            set(&mut view, "rows", numbers(n));
            assert_eq!(take(&told), [""; 0], "{n} rows and index {i}, drawn {drawn}");
        }
    }
}
