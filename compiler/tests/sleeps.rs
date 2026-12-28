use std::fs;
use std::path::Path;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile, next};
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, Extra, Value, file};

const START: f64 = 1_750_000_000.0;

fn open(got: &str, wait: &str) -> View {
    let source = format!(
        "extern async func fetch(n: int) -> string\n\n\
         component Page {{\n    state got: {got}\n    public func ask() {{ {wait} }}\n\n    Text(\"x\")\n}}\n"
    );
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    asked(next::compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document)
}

fn old_open(wait: &str, gives_nothing: bool) -> View {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let source = format!(
        "title \"Sleeps\"\nimport api\nimport time\nstate got = \"nothing yet\"\n\
         on ask() {{ got = await {wait} }}\nText(\"x\")\n"
    );
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let mut document = compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    document.extra = gives_nothing.then(|| Box::new(Extra { sleeps_give_nothing: true, ..Extra::default() }));
    asked(document)
}

fn asked(document: Document) -> View {
    let document = file::read(&file::write(&document)).unwrap();
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.update(START);
    view.send("ask", &[]);
    view
}

fn got(view: &View) -> Value {
    view.slots()[view.slot("got").unwrap()].clone()
}

fn answer(view: &mut View, value: Value) {
    let call = std::iter::from_fn(|| view.next_event()).find_map(|event| match event {
        Event::Await { call, .. } => Some(call),
        _ => None,
    });
    assert!(view.answer(call.unwrap(), Ok(value)));
}

const ONE: &str = "string? = \"nothing yet\"";
const RACE: &str = "got = await race(fetch(1), sleep(0.5))";
const OLD_RACE: &str = "race(api.fetch(1), time.sleep(500))";

#[test]
fn a_sleep_alone() {
    let mut view = open(ONE, "await sleep(0.5); got = \"over\"");
    view.update(START + 0.4);
    assert_eq!(got(&view), Value::string("nothing yet"));
    view.update(START + 0.5);
    assert_eq!(got(&view), Value::string("over"));
}

#[test]
fn a_sleep_that_an_old_page_keeps() {
    for (gives_nothing, value) in [(false, Value::Bool(true)), (true, Value::Null)] {
        let mut view = old_open("time.sleep(500)", gives_nothing);
        view.update(START + 0.4);
        assert_eq!(got(&view), Value::string("nothing yet"));
        view.update(START + 0.5);
        assert_eq!(got(&view), value);
    }
}

#[test]
fn a_sleep_that_wins_a_race() {
    for (mut view, value) in [(open(ONE, RACE), Value::Null), (old_open(OLD_RACE, false), Value::Bool(true))] {
        view.update(START + 0.5);
        assert_eq!(got(&view), value);
    }
}

#[test]
fn an_answer_that_wins_against_a_sleep() {
    for mut view in [open(ONE, RACE), old_open(OLD_RACE, false)] {
        answer(&mut view, Value::string("the answer"));
        view.update(START + 0.5);
        assert_eq!(got(&view), Value::string("the answer"));
    }
}

#[test]
fn a_sleep_as_one_of_all() {
    for is_answered_first in [true, false] {
        let new = open("[string?] = [\"nothing yet\"]", "got = await all(sleep(0.5), fetch(1))");
        let old = old_open("all(time.sleep(500), api.fetch(1))", false);
        for (mut view, value) in [(new, Value::Null), (old, Value::Bool(true))] {
            let before = got(&view);
            if is_answered_first {
                answer(&mut view, Value::string("the answer"));
                assert_eq!(got(&view), before, "it still waits for the sleep");
            }
            view.update(START + 0.5);
            if !is_answered_first {
                assert_eq!(got(&view), before, "it still waits for the answer");
                answer(&mut view, Value::string("the answer"));
            }
            assert_eq!(got(&view), Value::list(vec![value, Value::string("the answer")]));
        }
    }
}
