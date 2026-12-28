use std::fs;
use std::path::Path;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile, next};
use loom_page::look::Theme;
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, Record, Value};

const START: f64 = 1_750_000_000.0;

fn open(source: &str) -> View {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    shown(next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document)
}

fn old_open(body: &str) -> View {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let source = format!("title \"Numbers\"\nimport api\nimport time\n{body}\n");
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    shown(compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document)
}

fn shown(document: Document) -> View {
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.set_theme(Theme::default());
    view.resize(200.0, 100.0, 1.0);
    view.update(START);
    view
}

fn set(view: &mut View, name: &str, value: Value, seconds: f64) {
    view.set(view.slot(name).unwrap(), value);
    view.update(START + seconds);
}

fn get(view: &View, name: &str) -> Value {
    view.slots()[view.slot(name).unwrap()].clone()
}

fn told(view: &mut View) -> Vec<String> {
    let events = std::iter::from_fn(|| view.next_event());
    let named = events.filter_map(|e| if let Event::Named { name, args } = e { Some((name, args)) } else { None });
    named.map(|(name, args)| format!("{name} {args:?}")).collect()
}

fn is_same(a: &Value, b: &Value) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

fn rows(view: &View) -> Vec<(u64, String)> {
    let items = view.items();
    let mut found = Vec::new();
    let mut stack = vec![items.root()];
    while let Some(at) = stack.pop() {
        stack.extend(items.children(at).iter().rev());
        if items.is_row(at) {
            found.push((items.id(at), format!("{:?}", items.key(at))));
        }
    }
    found
}

fn doubles(numbers: &[f64]) -> Value {
    Value::list(numbers.iter().map(|&n| Value::Double(n)).collect())
}

#[test]
fn a_state_takes_the_kind_of_number_it_is_set_to() {
    let mut view = open("component Page(n: number = 0) { Text(\"\\(n)\") }");
    for value in [Value::Double(3.0), Value::Int(3), Value::Double(1e15), Value::Int(1_000_000_000_000_000)] {
        set(&mut view, "n", value.clone(), 1.0);
        assert!(is_same(&get(&view, "n"), &value), "{value:?}");
    }
}

#[test]
fn a_source_goes_on_when_what_it_is_given_only_changes_its_kind_of_number() {
    let mut view = open(
        r#"extern source follow(user: number) -> int

component Page(user: number = 1) {
    state feed = 0 from follow(user)

    Text("\(feed)")
}"#,
    );
    assert!(is_same(&get(&view, "user"), &Value::Double(1.0)));
    set(&mut view, "user", Value::Int(1), 1.0);
    assert!(is_same(&get(&view, "user"), &Value::Int(1)));
    assert!(view.deliver(1, Value::Int(5)));
    set(&mut view, "user", Value::Double(1.5), 2.0);
    assert!(!view.deliver(1, Value::Int(6)));
}

#[test]
fn a_timer_goes_on_when_what_restarts_it_only_changes_its_kind_of_number() {
    for start in ["seconds", "round(seconds)"] {
        let mut view = open(&format!(
            r#"component Page(seconds: number = 1, again: number = 0) {{
    state t = 0 from time.tick(every: {start}, restart: again)

    Text("\(t)")
}}"#
        ));
        for second in 1..=5 {
            view.update(START + f64::from(second) + 0.5);
        }
        set(&mut view, "again", Value::Int(0), 5.6);
        set(&mut view, "seconds", Value::Int(1), 5.7);
        assert!(["again", "seconds"].iter().all(|name| matches!(get(&view, name), Value::Int(_))));
        view.update(START + 6.1);
        assert_eq!(get(&view, "t"), Value::Int(6), "{start}");
        set(&mut view, "again", Value::Int(1), 6.2);
        assert_eq!(get(&view, "t"), Value::Int(0), "{start}");
    }
}

#[test]
fn keyframes_play_on_when_what_restarts_them_only_changes_its_kind_of_number() {
    let mut view = open(
        "component Page(again: number = 1) {
    Rectangle().keyframes(x: [0, 9], duration: 1, restart: again)
}",
    );
    let started = |view: &View| view.animations().tracks(view.items().root()).first().unwrap().start;
    assert_eq!(started(&view), START);
    set(&mut view, "again", Value::Int(1), 0.5);
    assert!(is_same(&get(&view, "again"), &Value::Int(1)));
    assert_eq!(started(&view), START);
    set(&mut view, "again", Value::Int(2), 0.6);
    assert_eq!(started(&view), START + 0.6);
}

#[test]
fn a_control_that_is_given_the_same_number_runs_nothing() {
    let mut view = open(
        r#"component Page {
    event changed(n: int)
    state n = 0

    Segments($n) {
        Option(0) { Text("a") }
        Option(1) { Text("b") }
        Option(2) { Text("c") }
    }.onChange { emit changed(n) }
}"#,
    );
    let id = view.drawing().unwrap().entries()[0].id;
    set(&mut view, "n", Value::Double(1.0), 1.0);
    view.changed(id, Value::Int(1), true).unwrap();
    assert!(is_same(&get(&view, "n"), &Value::Int(1)));
    assert_eq!(told(&mut view), [""; 0]);
    view.changed(id, Value::Int(2), true).unwrap();
    assert_eq!(told(&mut view), ["changed [Int(2)]"]);
}

#[test]
fn a_scroll_that_is_where_its_state_says_runs_nothing() {
    let mut view = old_open(
        "state at = 0\nScrollView(offset: $at) { Rect().frame(height: 500) }.id(\"s\").onChange { emit(\"at\", at) }",
    );
    assert_eq!(told(&mut view), [""; 0]);
    let id = view.drawing().unwrap().entries()[0].id;
    view.scrolled(id, 20.0, 20.0);
    view.update(START + 1.0);
    assert_eq!(told(&mut view).len(), 1);
    for value in [Value::Int(20), Value::Double(20.0)] {
        set(&mut view, "at", value, 2.0);
        assert_eq!(told(&mut view), [""; 0]);
    }
}

#[test]
fn a_row_stays_when_its_key_only_changes_its_kind_of_number() {
    for views in [
        "VStack { for n in list key n { Text(\"\\(n)\") } }",
        "ScrollView { for n in list key n { Text(\"\\(n)\") } }",
        "List { for n in list key n { Text(\"\\(n)\") } }",
    ] {
        assert_rows_stay(|| open(&format!("component Page(list: [number] = [1, 2, 3]) {{ {views} }}")), views);
    }
}

#[test]
fn a_row_whose_key_is_a_list_stays_when_a_number_in_it_only_changes_its_kind() {
    let views = "VStack { for n in list key [n, [n]] { Text(\"\\(n)\") } }";
    assert_rows_stay(|| old_open(&format!("state list = [1, 2, 3]\n{views}")), views);
}

fn assert_rows_stay(open: impl Fn() -> View, page: &str) {
    let mut view = open();
    let ids = |view: &View| rows(view).into_iter().map(|r| r.0).collect::<Vec<_>>();
    let first = ids(&view);
    assert_eq!(first.len(), 3, "{page}");
    let ints = Value::list([1, 2, 3].map(Value::Int).to_vec());
    for (given, kind) in [(ints.clone(), "Int"), (doubles(&[1.0, 2.0, 3.0]), "Double"), (ints, "Int")] {
        set(&mut view, "list", given, 1.0);
        assert_eq!(ids(&view), first, "{page}");
        assert!(rows(&view).iter().all(|r| r.1.contains(kind)), "{page}: {:?}", rows(&view));
    }
    let mixed = vec![Value::Int(3), Value::Double(4.0), Value::Int(1), Value::Double(2.0)];
    set(&mut view, "list", Value::list(mixed), 2.0);
    let now = ids(&view);
    assert_eq!([now[2], now[3], now[0]], first[..], "{page}");
    assert!(!first.contains(&now[1]), "{page}");
}

#[test]
fn a_row_of_records_stays_when_a_number_in_it_only_changes_its_kind() {
    let mut view = old_open("state list = []\nVStack { for row in list key row { Text(row.name) } }");
    let record = |n: Value| Value::Record(Record::from_pairs([("n".into(), n), ("name".into(), Value::string("a"))]));
    let ids = [Value::Int(1), Value::Double(1.0), Value::Double(1.5)].map(|n| {
        set(&mut view, "list", Value::list(vec![record(n)]), 1.0);
        rows(&view)[0].0
    });
    assert_eq!(ids[0], ids[1]);
    assert_ne!(ids[1], ids[2]);
}

#[test]
fn two_rows_whose_keys_are_the_same_number_have_the_same_key() {
    let keyed = |second: Value| {
        let mut view =
            open("component Page(list: [number] = [1, 1, 2]) { VStack { for n in list key n { Text(\"\\(n)\") } } }");
        set(&mut view, "list", Value::list(vec![Value::Int(1), second.clone(), Value::Int(2)]), 1.0);
        let first = rows(&view);
        set(&mut view, "list", Value::list(vec![Value::Int(2), second, Value::Int(1)]), 2.0);
        let place = |row: &(u64, String)| first.iter().position(|f| f.0 == row.0);
        rows(&view).iter().map(place).collect::<Vec<_>>()
    };
    assert_eq!(keyed(Value::Double(1.0)), keyed(Value::Int(1)));
}

const LOADS: &str = "on loadMore(id) { emit(\"more\") }\n";

#[test]
fn a_page_asks_once_for_more_with_a_token_that_only_changes_its_kind_of_number() {
    let list = "ScrollView { VStack { Text(\"a\") } }.loadMore(id: \"list\", token: turn)";
    let mut view = old_open(&format!("state turn = 1\n{LOADS}{list}"));
    assert_eq!(told(&mut view).len(), 1);
    for (turn, asks) in [(Value::Double(1.0), 0), (Value::Int(1), 0), (Value::Int(2), 1)] {
        set(&mut view, "turn", turn.clone(), 1.0);
        assert_eq!(told(&mut view).len(), asks, "{turn:?}");
    }
}

#[test]
fn a_new_last_row_asks_for_more_and_one_whose_key_only_changes_its_kind_of_number_doesnt() {
    let record = |name: &str, n: Value| Value::Record(Record::from_pairs([(name.into(), n)]));
    let list = |values: &[Value]| Value::list(values.to_vec());
    let one = || list(&[Value::Int(1)]);
    let keys = [
        (record("post", Value::Int(1)), 1),
        (record("post", Value::Double(1.0)), 0),
        (record("ad", Value::Int(1)), 1),
        (list(&[Value::Int(1), list(&[Value::Int(2)])]), 1),
        (list(&[one(), Value::Int(2)]), 1),
        (list(&[list(&[Value::Double(1.0)]), Value::Double(2.0)]), 0),
        (list(&[]), 1),
        (list(&[list(&[])]), 1),
    ];
    let row = "Text(\"a\").loadMore(id: \"row\")";
    let mut view =
        old_open(&format!("state rows = []\n{LOADS}ScrollView {{ VStack {{ for r in rows key r {{ {row} }} }} }}"));
    for (key, asks) in keys {
        set(&mut view, "rows", list(std::slice::from_ref(&key)), 1.0);
        assert_eq!(told(&mut view).len(), asks, "{key:?}");
    }
}

#[test]
fn a_scrolled_list_keeps_its_place_when_its_numbers_only_change_their_kind() {
    let numbers = |doubles: bool, all: &[i64]| {
        let number = |&n: &i64| if doubles { Value::Double(n as f64) } else { Value::Int(n) };
        Value::list(all.iter().map(number).collect())
    };
    let old: Vec<i64> = (1..=30).collect();
    let new: Vec<i64> = [99, 98].into_iter().chain(old.clone()).collect();
    let [with_ints, with_doubles] = [false, true].map(|doubles| {
        let mut view = open(
            r#"component Page(next: [number] = []) {
    state list: [number] = []
    public func go() { withAnimation(.easeOut(1)) { list = next } }

    List {
        for n in list key n { Text("r").frame(height: 20 + n % 5 * 15) }
    }
}"#,
        );
        set(&mut view, "list", numbers(false, &old), 1.0);
        let id = view.drawing().unwrap().entries()[0].id;
        view.scrolled(id, 410.0, 410.0);
        view.update(START + 2.0);
        let mut seen = Vec::new();
        for list in [&old, &new] {
            set(&mut view, "next", numbers(doubles, list), 3.0);
            view.send("go", &[]);
            view.update(START + 4.0);
            let entries = view.drawing().unwrap().entries();
            let runs: usize = entries.iter().map(|e| view.animations().runs(e.item).len()).sum();
            let (items, layout) = (view.items(), view.layout().unwrap());
            let place = |e: &loom_page::drawing::Entry| (items.id(e.item), layout.frame(e.item));
            seen.push((runs, layout.position(entries[0].item), entries.iter().map(place).collect::<Vec<_>>()));
        }
        seen
    });
    assert_eq!(with_ints[0].0, 0);
    assert_eq!(with_doubles, with_ints);
}
