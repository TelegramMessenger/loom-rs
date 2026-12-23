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

#[test]
fn a_binding_follows_the_component_s_parameter() {
    let view =
        view("state on = false\nstate other = false\ncomponent Sw(on: bool) { Toggle(isOn: $on) }\nSw(on: $other)");
    let toggle = view.document().nodes.iter().find(|n| n.kind == loom_page::NodeKind::Toggle).unwrap();
    assert_eq!(toggle.prop(loom_page::PropKey::Binding), Some(&loom_page::PropValue::Binding(1)));
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let page = "state on = false\ncomponent Sw(on: bool) { Toggle(isOn: $on) }\nSw(on: true)";
    assert!(compile(page, &options).err().unwrap().message.starts_with("expected a $binding"));
}

#[test]
fn a_binding_goes_through_two_components_past_a_state_of_that_name() {
    let mut view = view(
        r#"state on = 1
state other = 2
state r = [a: 3, b: 4]
state said = []
component Sw(on: int) { Button("sw") { said = [on, $on]; on = on + 5 }.id("sw") }
component Out(on: int) { Sw(on: $on) }
component Part(on: int) { Button("part") { on = on + 5 }.id("part") }
component Past(on: int) { Part(on: $on) }
Out(on: $other)
Past(on: $r["b"])"#,
    );
    assert!(view.tap("sw") && view.tap("part"));
    let states = ["on", "other", "r", "said"].map(|name| state(&view, name));
    assert_eq!(states, ["1", "7", r#"{"a": 3 "b": 9}"#, "[2 2]"]);
}

#[test]
fn a_part_of_a_part_is_not_changed_in_a_state_of_that_name() {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let page = |given: &str| {
        format!(
            r#"state r = [a: 1, b: 2]
state rec = [x: [a: 3, b: 4]]
component Q(on: int) {{ Button("b") {{ on = 9 }}.id("b") }}
component P(r: any) {{ Q(on: $r["b"]) }}
P(r: {given})"#
        )
    };
    let refused = compile(&page(r#"$rec["x"]"#), &options).err().unwrap();
    assert_eq!(refused.message, "on was given a value, and only a $state can be changed");
    let mut view = view(&page("$rec"));
    assert!(view.tap("b"));
    assert_eq!(
        (state(&view, "r"), state(&view, "rec")),
        (r#"{"a": 1 "b": 2}"#.into(), r#"{"b": 9 "x": {"a": 3 "b": 4}}"#.into())
    );
}
