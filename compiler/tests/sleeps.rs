use std::fs;
use std::path::Path;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_page::view::{Event, Logic, View};
use loom_page::{Extra, Value, file};

const START: f64 = 1_750_000_000.0;

fn open(wait: &str, gives_nothing: bool) -> View {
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

const EACH: [(bool, Value); 2] = [(false, Value::Bool(true)), (true, Value::Null)];

#[test]
fn a_sleep_alone() {
    for (gives_nothing, value) in EACH {
        let mut view = open("time.sleep(500)", gives_nothing);
        view.update(START + 0.4);
        assert_eq!(got(&view), Value::string("nothing yet"));
        view.update(START + 0.5);
        assert_eq!(got(&view), value);
    }
}

#[test]
fn a_sleep_that_wins_a_race() {
    for (gives_nothing, value) in EACH {
        let mut view = open("race(api.fetch(1), time.sleep(500))", gives_nothing);
        view.update(START + 0.5);
        assert_eq!(got(&view), value);
    }
}

#[test]
fn an_answer_that_wins_against_a_sleep() {
    for (gives_nothing, _) in EACH {
        let mut view = open("race(api.fetch(1), time.sleep(500))", gives_nothing);
        answer(&mut view, Value::Bool(true));
        view.update(START + 0.5);
        assert_eq!(got(&view), Value::Bool(true));
    }
}

#[test]
fn a_sleep_as_one_of_all() {
    for (gives_nothing, value) in EACH {
        for is_answered_first in [true, false] {
            let mut view = open("all(time.sleep(500), api.fetch(1))", gives_nothing);
            if is_answered_first {
                answer(&mut view, Value::Int(7));
                assert_eq!(got(&view), Value::string("nothing yet"), "it still waits for the sleep");
            }
            view.update(START + 0.5);
            if !is_answered_first {
                assert_eq!(got(&view), Value::string("nothing yet"), "it still waits for the answer");
                answer(&mut view, Value::Int(7));
            }
            assert_eq!(got(&view), Value::list(vec![value.clone(), Value::Int(7)]));
        }
    }
}
