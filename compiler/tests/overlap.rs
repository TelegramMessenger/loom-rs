use std::fs;
use std::path::Path;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::next::{self, Options};
use loom_page::host::NoHost;
use loom_page::look::Theme;
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, Overlap, PropKey, PropValue, Record, Value, file};

const START: f64 = 1_750_000_000.0;

fn page(top: &str, body: &str) -> String {
    format!(
        "type Row {{ id: int }}
        extern library api {{ async func fetch(id: int) -> int  source wanted() -> int }}
        component Page(rows: [Row] = []) {{
            state log: [string] = []
            {top}
            {body}
        }}"
    )
}

fn written(source: &str) -> Document {
    let options = Options { component: Some("Page"), ..Options::default() };
    next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

fn compiled(body: &str) -> Document {
    written(&page("", body))
}

fn latest(body: &str) -> Document {
    assert!(body.contains("exclusive: true"), "{body}");
    let document = compiled(&body.replace("exclusive: true", "latest: true"));
    assert!(document.actions.iter().any(|a| a.overlap == Overlap::Latest));
    assert!(document.actions.iter().all(|a| a.overlap != Overlap::Exclusive));
    document
}

fn old_compiled(body: &str) -> Document {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let source = format!("title \"Overlap\"\nimport api\nimport time\nstate rows = []\nstate log = []\n{body}\n");
    let options = loom_compiler::Options {
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

fn old_latest(body: &str) -> Document {
    let mut document = old_compiled(body);
    for action in document.actions.iter_mut().filter(|a| a.overlap == Overlap::Exclusive) {
        action.overlap = Overlap::Latest;
    }
    document
}

fn open(document: Document) -> View {
    let document = file::read(&file::write(&document)).unwrap();
    let mut view = View::drawn(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost), Theme::default());
    view.resize(300.0, 200.0, 1.0);
    view.update(START);
    view
}

fn log(view: &View) -> String {
    let log = view.slots()[view.slot("log").unwrap()].as_list().unwrap();
    log.iter().map(Value::text).collect::<Vec<_>>().join(" ")
}

fn row(id: i64) -> Value {
    let mut r = Record::empty();
    r.set("id", Value::Int(id));
    Value::Record(r)
}

fn show(view: &mut View, now: f64, ids: impl IntoIterator<Item = i64>) {
    let slot = view.slot("rows").unwrap();
    view.give(slot, Value::list(ids.into_iter().map(row).collect()));
    view.update(now);
}

#[derive(Debug, PartialEq)]
enum Heard {
    Asks(u64),
    Ends(u64),
    Fails,
}
use Heard::{Asks, Ends};

fn heard(view: &mut View) -> Vec<Heard> {
    let mut out = Vec::new();
    while let Some(event) = view.next_event() {
        match event {
            Event::Await { call, .. } => out.push(Asks(call)),
            Event::Cancel { call, .. } => out.push(Ends(call)),
            Event::Failed { .. } => out.push(Heard::Fails),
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

const TEXT: &str = r#"Text("row \(r.id)").frame(height: 50).id("r\(r.id)")
    .onTap(exclusive: true) { let v = await api.fetch(r.id); log.append("\(v)") }"#;
const BUTTON: &str = r#"Button("row").onTap(exclusive: true) { let v = await api.fetch(r.id); log.append("\(v)") }
    .frame(height: 50).id("r\(r.id)")"#;

fn lists() -> impl Iterator<Item = String> {
    [TEXT, BUTTON].into_iter().flat_map(|row| {
        [
            format!("VStack {{ for r in rows key r.id {{ {row} }} }}"),
            format!("ScrollView {{ List {{ for r in rows key r.id {{ {row} }} }} }}"),
        ]
    })
}

const NESTED: &str = r#"ScrollView { List { for r in rows key r.id { List {
    for n in range(3) key n { Text("x").frame(height: 50).id("r\(r.id)-\(n)")
        .onTap(exclusive: true) { let v = await api.fetch(n) } } } } } }"#;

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
    let mut view = open(compiled(&format!("VStack {{ for r in rows key r.id {{ {TEXT} }} }}")));
    show(&mut view, START + 1.0, [5, 5, 6]);
    assert_eq!(press_nth(&mut view, 0), [Asks(1)]);
    assert_eq!(press_nth(&mut view, 1), [Asks(2)]);
    assert_eq!(press_nth(&mut view, 1), []);
    assert_eq!(press_nth(&mut view, 0), []);
}

#[test]
fn a_view_that_an_if_takes_out_and_puts_back_still_waits() {
    let body = r#"VStack {
        if on { Text("x").id("a").onTap(exclusive: true) { let v = await api.fetch(1) } }
        Text("y").id("b").onTap(exclusive: true) { let v = await api.fetch(2) }
    }"#;
    let mut view = open(written(&page("state on = true public func turn() { on = !on }", body)));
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
    let mut view = open(old_compiled(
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
fn an_exclusive_handler_hears_no_change_while_it_waits() {
    let top = "state wanted = 0 from api.wanted()
        exclusive on change(of: wanted) { let v = await api.fetch(wanted) }";
    let mut view = open(written(&page(top, "Text(\"x\")")));
    for (wanted, expected) in [(1, vec![Asks(1)]), (2, vec![])] {
        assert!(view.deliver(1, Value::Int(wanted)));
        assert_eq!(heard(&mut view), expected);
    }
    assert!(view.answer(1, Ok(Value::Null)));
    assert_eq!(heard(&mut view), []);
    assert!(view.deliver(1, Value::Int(3)));
    assert_eq!(heard(&mut view), [Asks(2)]);
}

#[test]
fn a_drop_that_waits_holds_up_only_other_drops() {
    for exclusive in ["", "(exclusive: true)"] {
        let body = format!(
            "VStack {{ for r in rows key r.id {{ {TEXT} }}\
             .onMove{exclusive} {{ e =>
                let v = await api.fetch(1)
                let from = rows.findIndex(r => r.id == e.key)
                rows.move(from: from, before: e.before == nil ? rows.count() : rows.findIndex(r => r.id == e.before))
            }} }}"
        );
        let mut view = open(written(&page("", &body).replace("rows: [Row] = []", "$rows: [Row]")));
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

const LOAD: &str = r#"state wanted = 0 from api.wanted()
    latest on change(of: wanted) {
        log.append("start \(wanted)")
        try {
            let v = await api.fetch(wanted)
            log.append("done \(v)")
        } catch e {
            log.append("caught")
        }
    }"#;

#[test]
fn a_new_run_ends_the_one_that_waits() {
    let mut view = open(written(&page(LOAD, "Text(\"x\")")));
    assert!(view.deliver(1, Value::Int(1)));
    assert_eq!(heard(&mut view), [Asks(1)]);
    assert!(view.deliver(1, Value::Int(2)));
    assert_eq!(heard(&mut view), [Ends(1), Asks(2)]);
    assert!(!view.answer(1, Ok(Value::string("late"))));
    assert!(!view.answer(1, Err(Value::string("late"))));
    assert!(view.answer(2, Ok(Value::Int(7))));
    assert_eq!(log(&view), "start 1 start 2 done 7", "the run that ended catches nothing");
    assert!(view.deliver(1, Value::Int(3)));
    assert_eq!(heard(&mut view), [Asks(3)], "there was nothing to end");
}

#[test]
fn runs_that_were_ended_make_room() {
    let mut view = open(written(&page(LOAD, "Text(\"x\")")));
    for n in 1..=1000 {
        assert!(view.deliver(1, Value::Int(n)));
    }
    let heard = heard(&mut view);
    assert_eq!(heard.len(), 1999);
    assert_eq!(heard.last(), Some(&Asks(1000)));
    assert!(!heard.contains(&Heard::Fails));
}

#[test]
fn a_search_waits_for_the_last_letter() {
    let search = r#"state wanted = "" from api.typed()
        latest on change(of: wanted) {
            await sleep(0.3)
            let v = await all(api.fetch(1), api.fetch(2))
            log.append(wanted)
        }"#;
    let page = page(search, "Text(\"x\")").replace("source wanted() -> int", "source typed() -> string");
    let mut view = open(written(&page));
    for (n, text) in ["c", "ca", "cat"].into_iter().enumerate() {
        assert!(view.deliver(1, Value::string(text)));
        view.update(START + 0.2 * (n as f64 + 1.0));
        assert_eq!(heard(&mut view), []);
    }
    view.update(START + 1.0);
    let asked = heard(&mut view);
    assert!(matches!(asked[..], [Asks(a), Asks(b)] if b == a + 1), "{asked:?}");
    assert!(view.deliver(1, Value::string("cats")));
    let ended = heard(&mut view);
    assert!(matches!(ended[..], [Ends(a), Ends(b)] if b == a + 1), "both calls end: {ended:?}");
    view.update(START + 2.0);
    let Asks(first) = heard(&mut view)[0] else { panic!() };
    view.answer(first, Ok(Value::Int(1)));
    view.answer(first + 1, Ok(Value::Int(1)));
    assert_eq!(log(&view), "cats");
}

#[test]
fn a_run_that_starts_a_newer_one_stops_where_it_would_wait() {
    let mut view = open(old_latest(
        "exclusive on load(n) {\n    if n > 0 {\n        emit(\"load\", n - 1)\n    }\n    log.append(n)\n\
         let v = await api.fetch(n)\n    log.append(\"after \\(n)\")\n}\nText(\"x\")",
    ));
    view.send("load", &[Value::Int(2)]);
    assert_eq!(heard(&mut view), [Asks(1)]);
    assert_eq!(log(&view), "0 1 2");
    view.answer(1, Ok(Value::Null));
    assert_eq!(log(&view), "0 1 2 after 0");
    view.send("load", &[Value::Int(0)]);
    assert_eq!(heard(&mut view), [Asks(2)]);
}

#[test]
fn an_action_that_two_views_share_waits_for_each() {
    let view = |id| {
        format!(r#"Text("x").id("{id}").onTap(exclusive: true) {{ let v = await api.fetch(1); log.append("\(v)") }}"#)
    };
    let mut document = latest(&format!("VStack {{ {}; {} }}", view("a"), view("b")));
    let mut first = None;
    for prop in document.nodes.iter_mut().flat_map(|n| &mut n.props).filter(|p| p.key == PropKey::OnTap) {
        if let PropValue::Action(action) = &mut prop.value {
            *action = *first.get_or_insert(*action);
        }
    }
    let mut view = open(document);
    assert_eq!(press(&mut view, "a"), [Asks(1)]);
    assert_eq!(press(&mut view, "b"), [Asks(2)]);
    assert_eq!(press(&mut view, "a"), [Ends(1), Asks(3)]);
}

#[test]
fn each_row_ends_its_own_run_wherever_it_is() {
    for body in lists() {
        let mut view = open(latest(&body));
        show(&mut view, START + 1.0, 0..4);
        assert_eq!(press(&mut view, "r2"), [Asks(1)]);
        assert_eq!(press(&mut view, "r1"), [Asks(2)]);
        show(&mut view, START + 2.0, [0, 1, 3]);
        view.update(START + 3.0);
        show(&mut view, START + 4.0, [0, 1, 3, 7]);
        assert_eq!(press(&mut view, "r7"), [Asks(3)], "a new row ends no other's");
        show(&mut view, START + 5.0, [2, 0, 1, 3, 7]);
        assert_eq!(press(&mut view, "r2"), [Ends(1), Asks(4)], "a row that is back ends its own");
        assert!(view.answer(2, Ok(Value::Int(1))));
        assert_eq!(press(&mut view, "r1"), [Asks(5)]);
    }
}

#[test]
fn a_row_scrolled_away_and_back_ends_its_own_run() {
    let mut view = open(latest(&lists().nth(1).unwrap()));
    let mut now = START + 1.0;
    show(&mut view, now, 0..1000);
    assert_eq!(press(&mut view, "r1"), [Asks(1)]);
    scroll(&mut view, &mut now, (1..=8).map(|i| i * 1000));
    for (call, id) in (2..).zip([159, 160, 161]) {
        assert_eq!(press(&mut view, &format!("r{id}")), [Asks(call)]);
    }
    scroll(&mut view, &mut now, (0..8).rev().map(|i| i * 1000));
    assert_eq!(press(&mut view, "r1"), [Ends(1), Asks(5)]);
}

#[test]
fn a_list_in_a_row_of_a_list_ends_the_run_of_its_own_row() {
    let mut view = open(latest(NESTED));
    let mut now = START + 1.0;
    show(&mut view, now, 0..300);
    assert_eq!(press(&mut view, "r0-1"), [Asks(1)]);
    assert_eq!(press(&mut view, "r1-1"), [Asks(2)], "the same row of another list");
    scroll(&mut view, &mut now, (1..=8).map(|i| i * 1000));
    assert_eq!(press(&mut view, "r54-1"), [Asks(3)]);
    scroll(&mut view, &mut now, (0..8).rev().map(|i| i * 1000));
    assert_eq!(press(&mut view, "r1-1"), [Ends(2), Asks(4)]);
    assert_eq!(press(&mut view, "r0-2"), [Asks(5)]);
    show(&mut view, now + 1.0, [1, 0]);
    assert_eq!(press(&mut view, "r0-1"), [Ends(1), Asks(6)]);
}

#[test]
fn a_row_known_by_its_position_ends_the_run_that_started_there() {
    for body in [
        "VStack { for r, i in rows key i { ROW } }",
        "ScrollView { List(spacing: 0) { for r, i in rows key i { ROW } } }",
    ] {
        let mut view = open(latest(&body.replace("ROW", TEXT)));
        show(&mut view, START + 1.0, [10, 11]);
        assert_eq!(press(&mut view, "r10"), [Asks(1)]);
        assert_eq!(press(&mut view, "r11"), [Asks(2)]);
        show(&mut view, START + 2.0, [9, 10, 11]);
        assert_eq!(press(&mut view, "r11"), [Asks(3)], "nothing was pressed in the third place");
        assert_eq!(press(&mut view, "r10"), [Ends(2), Asks(4)], "it is where r11 was");
        assert_eq!(press(&mut view, "r9"), [Ends(1), Asks(5)], "it is where r10 was");
    }
}

#[test]
fn rows_with_the_same_key_end_only_their_own_runs() {
    let mut view = open(latest(&format!("VStack {{ for r in rows key r.id {{ {TEXT} }} }}")));
    show(&mut view, START + 1.0, [5, 5, 6]);
    assert_eq!(press_nth(&mut view, 0), [Asks(1)]);
    assert_eq!(press_nth(&mut view, 1), [Asks(2)]);
    assert_eq!(press_nth(&mut view, 1), [Ends(2), Asks(3)]);
    assert_eq!(press_nth(&mut view, 0), [Ends(1), Asks(4)]);
}
