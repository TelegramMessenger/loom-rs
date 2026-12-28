use std::fs;
use std::path::Path;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile, next};
use loom_page::view::{Event, Logic, View};
use loom_page::{Change, Document, Extra, Overlap, Value, file};

const START: f64 = 1_750_000_000.0;

fn changing(body: &str) -> Document {
    let source = format!(
        "extern source follow(user: string) -> number\nextern async func fetch(n: number) -> number\n\n\
         component Page {{\n    state log = \"\"\n{body}\n    Text(\"x\")\n}}\n"
    );
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

fn old_changing(body: &str) -> Document {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let source = format!("title \"Changes\"\nimport api\nimport time\nstate log = \"\"\n{body}\nText(\"x\")\n");
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let mut document = compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    let mut changes = Vec::new();
    let handlers = std::mem::take(&mut document.handlers);
    for handler in handlers {
        let Some((name, _)) = handler.name.split_once("Changed") else {
            document.handlers.push(handler);
            continue;
        };
        let source = document.sources.iter().position(|s| &*document.state[s.slot as usize].name == name).unwrap();
        changes.push(Change { source: source as i32, action: handler.action, takes_values: handler.parameters == 2 });
    }
    document.extra = Some(Box::new(Extra { changes, ..Extra::default() }));
    document
}

fn open(document: Document) -> View {
    let document = file::read(&file::write(&document)).unwrap();
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.update(START);
    view
}

fn log(view: &mut View) -> String {
    let slot = view.slot("log").unwrap();
    let log = view.slots()[slot].text();
    view.set(slot, Value::string(""));
    log
}

const TWO: &str = r#"    state user = "a"
    state feed: number = 0 from follow(user)
    state other: number = 0 from follow("b")
"#;
const VALUES: &str = r#"    on change(of: feed) { old, new => log = "\(log)[\(old) to \(new), \(feed)]" }
"#;
const OLD_TWO: &str = "state user = \"a\"\nstate feed = 0 from api.feed(user)\nstate other = 0 from api.feed(\"b\")\n";
const OLD_VALUES: &str = "on feedChanged(old, new) { log = \"\\(log)[\\(old) to \\(new), \\(feed)]\" }\n";

#[test]
fn a_handler_gets_the_old_value_and_the_new_one() {
    let mut view = open(changing(&format!("{TWO}{VALUES}")));
    assert_eq!(log(&mut view), "");
    assert!(view.deliver(1, Value::Int(5)));
    assert_eq!(log(&mut view), "[0 to 5, 5]");
    assert!(view.deliver(1, Value::Int(5)));
    assert_eq!(log(&mut view), "", "the same value is no change");
    assert!(view.deliver(2, Value::Int(9)));
    assert_eq!(log(&mut view), "", "nor is another source's");
}

#[test]
fn the_same_number_as_another_kind_is_no_change() {
    let mut view = open(changing(&format!("{TWO}{VALUES}")));
    let values =
        [(Value::Int(0), ""), (Value::Int(3), "[0 to 3, 3]"), (Value::Double(3.0), ""), (Value::Int(4), "[3 to 4, 4]")];
    assert_same_numbers(&mut view, values);
}

#[test]
fn the_same_number_as_another_kind_is_no_change_for_change_either() {
    let mut view =
        open(old_changing(&format!("{OLD_TWO}{OLD_VALUES}on change(name) {{ log = \"\\(log)<\\(name)>\" }}")));
    let values = [
        (Value::Double(0.0), ""),
        (Value::Int(3), "[0 to 3, 3]<feed>"),
        (Value::Double(3.0), ""),
        (Value::Int(4), "[3 to 4, 4]<feed>"),
    ];
    assert_same_numbers(&mut view, values);
}

fn assert_same_numbers(view: &mut View, values: [(Value, &str); 4]) {
    for (value, wanted) in values {
        assert!(view.deliver(1, value.clone()));
        assert_eq!(log(view), wanted, "{value:?}");
        let held = &view.slots()[view.slot("feed").unwrap()];
        assert_eq!(format!("{held:?}"), format!("{value:?}"), "the page has the value as it came");
    }
}

#[test]
fn each_value_between_two_updates_gets_the_one_before_it() {
    let mut view = open(changing(&format!("{TWO}{VALUES}")));
    for n in [1, 2, 2, 7] {
        view.deliver(1, Value::Int(n));
    }
    assert_eq!(log(&mut view), "[0 to 1, 1][1 to 2, 2][2 to 7, 7]");
    view.update(START + 1.0);
    view.deliver(1, Value::Null);
    assert_eq!(log(&mut view), "[7 to , ]");
}

#[test]
fn a_page_can_have_several_handlers_for_a_source() {
    let mut view = open(old_changing(&format!(
        "{OLD_TWO}on change(name) {{ log = \"\\(log)[\\(name)]\" }}\n\
         on feedChanged() {{ log = \"\\(log)[first]\" }}\n\
         on feedChanged2(old, new) {{ log = \"\\(log)[\\(old) to \\(new)]\" }}\n\
         on otherChanged() {{ log = \"\\(log)[other]\" }}"
    )));
    view.deliver(1, Value::Int(5));
    assert_eq!(log(&mut view), "[first][0 to 5][feed]", "in the page's order, and the one named change last");
    view.deliver(2, Value::Int(5));
    assert_eq!(log(&mut view), "[other][other]");
}

#[test]
fn each_source_has_a_handler_of_its_own_with_or_without_values() {
    let other = r#"    on change(of: other) { log = "\(log)[other]" }"#;
    let mut view = open(changing(&format!("{TWO}{VALUES}{other}")));
    view.deliver(1, Value::Int(5));
    assert_eq!(log(&mut view), "[0 to 5, 5]");
    view.deliver(2, Value::Int(5));
    assert_eq!(log(&mut view), "[other]");
}

#[test]
fn a_new_subscription_goes_on_from_the_last_value() {
    let mut view = open(changing(&format!("{TWO}{VALUES}    public func turn() {{ user = \"b\" }}")));
    view.deliver(1, Value::Int(5));
    log(&mut view);
    view.send("turn", &[]);
    view.update(START + 1.0);
    assert!(!view.deliver(1, Value::Int(6)));
    assert!(view.deliver(3, Value::Int(7)));
    assert_eq!(log(&mut view), "[5 to 7, 7]");
}

#[test]
fn a_source_with_a_value_at_once_changes_the_first_one() {
    let mut view = open(changing(
        r#"    state now: date? = nil from time.now(every: 1)
    on change(of: now) { old, new => log = "\(log)[\(old == nil), \(new == now)]" }"#,
    ));
    assert_eq!(log(&mut view), "[true, true]");
}

#[test]
fn a_handler_that_waits_keeps_its_values() {
    let mut document = changing(&format!(
        "{TWO}    on change(of: feed) {{ old, new => let v = await fetch(new); log = \"\\(log)[\\(old) to \\(new)]\" }}"
    ));
    let calls = |view: &mut View| -> Vec<u64> {
        let events = std::iter::from_fn(|| view.next_event());
        events.filter_map(|e| if let Event::Await { call, .. } = e { Some(call) } else { None }).collect()
    };
    let mut view = open(document.clone());
    view.deliver(1, Value::Int(1));
    view.deliver(1, Value::Int(2));
    for call in calls(&mut view) {
        assert!(view.answer(call, Ok(Value::Null)));
    }
    assert_eq!(log(&mut view), "[0 to 1][1 to 2]");
    let action = document.extra.as_ref().unwrap().changes[0].action as usize;
    document.actions[action].overlap = Overlap::Latest;
    let mut view = open(document);
    view.deliver(1, Value::Int(1));
    view.deliver(1, Value::Int(2));
    let answered: Vec<bool> = calls(&mut view).into_iter().map(|c| view.answer(c, Ok(Value::Null))).collect();
    assert_eq!((answered, log(&mut view)), (vec![false, true], "[1 to 2]".into()));
}
