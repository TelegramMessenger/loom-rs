use std::sync::Arc;

use loom_compiler::dump::value;
use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::Value;
use loom_page::view::{Logic, View};

fn view(source: &str) -> View {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.update(0.0);
    view
}

fn state(view: &View, name: &str) -> String {
    value(&view.slots()[view.slot(name).unwrap()])
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

#[test]
fn a_field_of_a_record_in_a_record_state_is_set_at_its_key() {
    let mut view =
        view("state x = [a: [f: 1], b: [f: 2]]\non put(k, v) { x[k].f = v }\non own(v) { x.f = v }\nText(\"\")");
    view.send("put", &[text("b"), Value::Int(9)]);
    assert_eq!(state(&view, "x"), r#"{"a": {"f": 1} "b": {"f": 9}}"#);
    view.send("put", &[text("c"), Value::Int(9)]);
    assert_eq!(state(&view, "x"), r#"{"a": {"f": 1} "b": {"f": 9}}"#);
    view.send("own", &[Value::Int(3)]);
    assert_eq!(state(&view, "x"), r#"{"a": {"f": 1} "b": {"f": 9} "f": 3}"#);
}
