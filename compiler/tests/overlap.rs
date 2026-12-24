use std::fs;
use std::path::Path;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_page::host::NoHost;
use loom_page::look::Theme;
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, PropKey, PropValue, Record, Value};

const START: f64 = 1_750_000_000.0;

fn compiled(body: &str) -> Document {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let source = format!("title \"Overlap\"\nimport api\nimport time\nstate rows = []\nstate log = []\n{body}\n");
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

fn open(document: Document) -> View {
    let mut view = View::drawn(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost), Theme::default());
    view.resize(300.0, 200.0, 1.0);
    view.update(START);
    view
}

fn row(id: i64) -> Value {
    let mut r = Record::empty();
    r.set("id", Value::Int(id));
    Value::Record(r)
}

fn show(view: &mut View, now: f64, ids: impl IntoIterator<Item = i64>) {
    let slot = view.slot("rows").unwrap();
    view.set(slot, Value::list(ids.into_iter().map(row).collect()));
    view.update(now);
}

#[derive(Debug, PartialEq)]
enum Heard {
    Asks(u64),
    Ends(u64),
}
use Heard::{Asks, Ends};

fn heard(view: &mut View) -> Vec<Heard> {
    let mut out = Vec::new();
    while let Some(event) = view.next_event() {
        match event {
            Event::Await { call, .. } => out.push(Asks(call)),
            Event::Cancel { call, .. } => out.push(Ends(call)),
            _ => {}
        }
    }
    out
}

fn press(view: &mut View, id: &str) -> Vec<Heard> {
    assert!(view.tap(id), "{id}");
    heard(view)
}

fn press_nth(view: &mut View, n: usize) -> Vec<Heard> {
    let mut stack = vec![view.items().root()];
    let mut found = Vec::new();
    while let Some(item) = stack.pop() {
        if let Some(PropValue::Action(action)) =
            view.document().nodes[view.items().node(item) as usize].prop(PropKey::OnTap)
        {
            found.push((item, *action as u32));
        }
        stack.extend(view.items().children(item).iter().rev());
    }
    let (item, action) = found[n];
    let scope = view.items().scope(item).to_vec();
    view.perform(action, item, &scope, &[]);
    heard(view)
}

fn scroll(view: &mut View, now: &mut f64, to: impl IntoIterator<Item = i32>) {
    let mut stack = vec![view.items().root()];
    let mut list = 0;
    while let Some(item) = stack.pop() {
        if view.document().nodes[view.items().node(item) as usize].kind.is_scroll() {
            list = view.items().id(item);
        }
        stack.extend(view.items().children(item));
    }
    for at in to {
        *now += 1.0;
        view.scrolled(list, f64::from(at), f64::from(at));
        view.update(*now);
    }
}

const TEXT: &str = "Text(\"row \\(r.id)\").frame(height: 50).id(\"r\\(r.id)\")\
    .onTap(exclusive: true) { let v = await api.fetch(r.id); log.append(v) }";
const BUTTON: &str = "Button(\"row\", exclusive: true) { let v = await api.fetch(r.id); log.append(v) }\
    .frame(height: 50).id(\"r\\(r.id)\")";

fn lists() -> impl Iterator<Item = String> {
    [TEXT, BUTTON].into_iter().flat_map(|row| {
        [
            format!("VStack {{ for r in rows key r.id {{ {row} }} }}"),
            format!("ScrollView {{ List(spacing: 0) {{ for r in rows key r.id {{ {row} }} }} }}"),
        ]
    })
}

const NESTED: &str = "ScrollView { List(spacing: 0) { for r in rows key r.id { List(spacing: 0) {\
    for n in range(3) key n { Text(\"x\").frame(height: 50).id(\"r\\(r.id)-\\(n)\")\
    .onTap(exclusive: true) { let v = await api.fetch(n) } } } } } }";

#[test]
fn a_press_on_another_row_is_heard_while_one_waits() {
    for body in lists() {
        let mut view = open(compiled(&body));
        show(&mut view, START + 1.0, 0..4);
        assert_eq!(press(&mut view, "r2"), [Asks(1)], "{body}");
        assert_eq!(press(&mut view, "r2"), [], "{body}");
        show(&mut view, START + 2.0, [0, 1, 3]);
        view.update(START + 3.0);
        show(&mut view, START + 4.0, [0, 1, 3, 7, 8, 9]);
        for (call, id) in (2..).zip(["r7", "r8", "r9", "r1", "r3"]) {
            assert_eq!(press(&mut view, id), [Asks(call)], "{id} of {body}");
        }
    }
}

#[test]
fn a_row_that_is_taken_out_and_put_back_still_waits() {
    for body in lists() {
        let mut view = open(compiled(&body));
        show(&mut view, START + 1.0, 0..4);
        assert_eq!(press(&mut view, "r2"), [Asks(1)]);
        show(&mut view, START + 2.0, [0, 1, 3]);
        view.update(START + 3.0);
        show(&mut view, START + 4.0, [7, 2, 0, 1, 3]);
        assert_eq!(press(&mut view, "r2"), [], "{body}");
        assert!(view.answer(1, Ok(Value::Int(1))));
        assert_eq!(press(&mut view, "r2"), [Asks(2)], "its wait is over: {body}");
    }
}

#[test]
fn a_row_scrolled_away_and_back_still_waits() {
    let mut view = open(compiled(&lists().nth(1).unwrap()));
    let mut now = START + 1.0;
    show(&mut view, now, 0..1000);
    assert_eq!(press(&mut view, "r1"), [Asks(1)]);
    scroll(&mut view, &mut now, (1..=8).map(|i| i * 1000));
    for (call, id) in (2..).zip([159, 160, 161]) {
        assert_eq!(press(&mut view, &format!("r{id}")), [Asks(call)], "another row took its place");
    }
    scroll(&mut view, &mut now, (0..8).rev().map(|i| i * 1000));
    assert_eq!(press(&mut view, "r1"), []);
    assert_eq!(press(&mut view, "r2"), [Asks(5)]);
}

#[test]
fn a_list_in_a_row_of_a_list_waits_for_each_of_its_rows() {
    let mut view = open(compiled(NESTED));
    let mut now = START + 1.0;
    show(&mut view, now, 0..300);
    assert_eq!(press(&mut view, "r0-1"), [Asks(1)]);
    assert_eq!(press(&mut view, "r1-1"), [Asks(2)], "the same row of another list");
    scroll(&mut view, &mut now, (1..=8).map(|i| i * 1000));
    assert_eq!(press(&mut view, "r54-1"), [Asks(3)]);
    scroll(&mut view, &mut now, (0..8).rev().map(|i| i * 1000));
    for id in ["r0-1", "r1-1"] {
        assert_eq!(press(&mut view, id), [], "{id}");
    }
    assert_eq!(press(&mut view, "r0-2"), [Asks(4)]);
    show(&mut view, now + 1.0, [1, 0]);
    assert_eq!(press(&mut view, "r0-1"), []);
}

#[test]
fn a_row_known_by_its_position_waits_there() {
    let row = "Text(\"x\").id(\"r\\(r.id)\").onTap(exclusive: true) { let v = await api.fetch(r.id) }";
    let mut view = open(compiled(&format!("VStack {{ for r, i in rows key i {{ {row} }} }}")));
    show(&mut view, START + 1.0, [10, 11]);
    assert_eq!(press(&mut view, "r11"), [Asks(1)]);
    show(&mut view, START + 2.0, [9, 10, 11]);
    assert_eq!(press(&mut view, "r10"), [], "it is where r11 was");
    assert_eq!(press(&mut view, "r11"), [Asks(2)]);
}

#[test]
fn rows_with_the_same_key_are_told_apart() {
    let mut view = open(compiled(&format!("VStack {{ for r in rows {{ {TEXT} }} }}")));
    show(&mut view, START + 1.0, [5, 5, 6]);
    assert_eq!(press_nth(&mut view, 0), [Asks(1)]);
    assert_eq!(press_nth(&mut view, 1), [Asks(2)]);
    assert_eq!(press_nth(&mut view, 1), []);
    assert_eq!(press_nth(&mut view, 0), []);
}

#[test]
fn a_view_that_an_if_takes_out_and_puts_back_still_waits() {
    let mut view = open(compiled(
        "state on = true\non turn() { on = !on }\nVStack { if on { Text(\"x\").id(\"a\")\
         .onTap(exclusive: true) { let v = await api.fetch(1) } }; Text(\"y\").id(\"b\")\
         .onTap(exclusive: true) { let v = await api.fetch(2) } }",
    ));
    assert_eq!(press(&mut view, "a"), [Asks(1)]);
    for now in [1.0, 2.0] {
        view.send("turn", &[]);
        view.update(START + now);
    }
    assert_eq!(press(&mut view, "a"), []);
    assert_eq!(press(&mut view, "b"), [Asks(2)]);
}

#[test]
fn an_exclusive_handler_runs_once_whoever_calls_it() {
    let mut view = open(compiled(
        "exclusive on load(id) { let v = await api.fetch(id) }\n\
         VStack { Text(\"x\").id(\"a\").onTap { emit(\"load\", 1) }; Text(\"y\").id(\"b\").onTap { emit(\"load\", 2) } }",
    ));
    assert_eq!(press(&mut view, "a"), [Asks(1)]);
    assert_eq!(press(&mut view, "b"), []);
    view.send("load", &[Value::Int(3)]);
    assert_eq!(heard(&mut view), []);
    assert!(view.answer(1, Ok(Value::Null)));
    assert_eq!(press(&mut view, "b"), [Asks(2)]);
}

#[test]
fn a_drop_that_waits_holds_up_only_other_drops() {
    for exclusive in ["", "(exclusive: true)"] {
        let mut view = open(compiled(&format!(
            "VStack {{ for r in rows key r.id {{ {TEXT} }}\
             .onMove{exclusive} {{ let v = await api.fetch(from); rows.move(from: from, to: to) }} }}"
        )));
        show(&mut view, START + 1.0, 0..4);
        assert_eq!(press(&mut view, "r3"), [Asks(1)]);
        for (now, call) in [(2.0, 2), (4.0, 4)] {
            assert_eq!(view.move_row("r3", 0), Ok(()));
            view.update(START + now);
            assert_eq!(heard(&mut view), [Asks(call)]);
            assert_eq!(view.move_row("r1", 0), Err("a move is still landing"));
            assert_eq!(press(&mut view, "r3"), []);
            assert_eq!(press(&mut view, &format!("r{}", call / 4)), [Asks(call + 1)]);
            assert!(view.answer(call, Ok(Value::Null)));
            view.update(START + now + 1.0);
            show(&mut view, START + now + 1.5, 0..4);
        }
    }
}
