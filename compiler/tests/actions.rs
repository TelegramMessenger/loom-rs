use std::sync::Arc;

use loom_compiler::dump::value;
use loom_compiler::next::{Options, compile};
use loom_page::Value;
use loom_page::view::{Logic, View};

fn view(source: &str) -> View {
    let options = Options { component: Some("Page"), ..Options::default() };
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
    let mut put = view(
        r#"type Part { f: int }

component Page {
    state x = ["a": Part(f: 1), "b": Part(f: 2)]
    public func put(k: string, v: int) { if let part = x[k] { x[k] = { ...part, f: v } } }

    Text("")
}"#,
    );
    put.send("put", &[text("b"), Value::Int(9)]);
    assert_eq!(state(&put, "x"), r#"{"a": {"f": 1} "b": {"f": 9}}"#);
    put.send("put", &[text("c"), Value::Int(9)]);
    assert_eq!(state(&put, "x"), r#"{"a": {"f": 1} "b": {"f": 9}}"#);
    let mut own = view(
        r#"type Part { f: int }
type Whole { a: Part, b: Part, f: int }

component Page {
    state x = Whole(a: Part(f: 1), b: Part(f: 9), f: 0)
    public func own(v: int) { x.f = v }

    Text("")
}"#,
    );
    own.send("own", &[Value::Int(3)]);
    assert_eq!(state(&own, "x"), r#"{"a": {"f": 1} "b": {"f": 9} "f": 3}"#);
}

#[test]
fn a_binding_follows_the_component_s_parameter() {
    let view = view(
        r"component Sw($on: bool) {
    Toggle($on)
}

component Page(on: bool = false) {
    state other = false

    Sw(on: $other)
}",
    );
    let toggle = view.document().nodes.iter().find(|n| n.kind == loom_page::NodeKind::Toggle).unwrap();
    assert_eq!(toggle.prop(loom_page::PropKey::Binding), Some(&loom_page::PropValue::Binding(1)));
    let options = Options { component: Some("Page"), ..Options::default() };
    let page = "component Sw($on: bool) { Toggle($on) }\ncomponent Page(on: bool = false) { Sw(on: true) }";
    assert!(compile(page, &options).err().unwrap().message.starts_with("`Sw` takes a `$`"));
}

#[test]
fn a_binding_goes_through_two_components_past_a_state_of_that_name() {
    let mut view = view(
        r#"type R { a: int, b: int }

component Sw($on: int, $said: [int]) {
    Button("sw")
        .onTap {
            said = [on, on]
            on = on + 5
        }
        .id("sw")
}

component Out($on: int, $said: [int]) { Sw(on: $on, said: $said) }
component Part($on: int) { Button("part").onTap { on = on + 5 }.id("part") }
component Past($on: int) { Part(on: $on) }

component Page(on: int = 1) {
    state other = 2
    state r = R(a: 3, b: 4)
    state said: [int] = []

    Out(on: $other, said: $said)
    Past(on: $r.b)
}"#,
    );
    assert!(view.tap("sw") && view.tap("part"));
    let states = ["on", "other", "r", "said"].map(|name| state(&view, name));
    assert_eq!(states, ["1", "7", r#"{"a": 3 "b": 9}"#, "[2 2]"]);
}

#[test]
fn a_part_of_a_part_is_changed_and_not_a_state_of_that_name() {
    let mut view = view(
        r#"type R { a: int, b: int }
type Rec { x: R, b: int }

component Q($on: int) { Button("b").onTap { on = 9 }.id("b") }
component P($r: R) { Q(on: $r.b) }

component Page {
    state r = R(a: 1, b: 2)
    state rec = Rec(x: R(a: 3, b: 4), b: 5)

    P(r: $rec.x)
}"#,
    );
    assert!(view.tap("b"));
    assert_eq!(
        (state(&view, "r"), state(&view, "rec")),
        (r#"{"a": 1 "b": 2}"#.into(), r#"{"b": 5 "x": {"a": 3 "b": 9}}"#.into())
    );
}
