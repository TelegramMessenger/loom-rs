use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::curve::{Curve, DEFAULT, EASE_OUT, Shape};
use loom_page::host::NoHost;
use loom_page::look::Theme;
use loom_page::motion::{FRAME, OPACITY, Running};
use loom_page::transition::{FADE, GROW};
use loom_page::view::{Logic, View};
use loom_page::{ActionOp, Document, PropKey, Value, file};

const START: f64 = 1_750_000_000.0;

fn curved(body: &str) -> Document {
    let source = format!("title \"Curve\"\nstate curve = nil\nstate on = false\nstate kind = \"\"\n{body}\n");
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let mut document = compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    for op in document.actions.iter_mut().flat_map(|a| &mut a.ops) {
        if let ActionOp::Animate { curve, ops, .. } = op
            && let [ActionOp::Set { slot: 0, expr }, ..] = ops[..]
        {
            *curve = Some(expr);
            ops.remove(0);
        }
    }
    document
}

fn open(body: &str) -> View {
    let document = file::read(&file::write(&curved(body))).unwrap();
    let mut view = View::drawn(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost), Theme::default());
    view.resize(400.0, 400.0, 1.0);
    view.update(START);
    view
}

fn send(view: &mut View, names: &[&str]) {
    for name in names {
        assert!(view.send(name, &[Value::string("snappy")]), "{name}");
    }
    view.update(START + 1.0);
}

fn runs(view: &View, id: &str) -> Vec<Running> {
    let mut stack = vec![view.items().root()];
    while let Some(item) = stack.pop() {
        let name = view.items().value_of(view.document(), item, PropKey::Id);
        if name.is_some_and(|name| name.as_str() == Some(id)) {
            return view.animations().runs(item).to_vec();
        }
        stack.extend(view.items().children(item));
    }
    panic!("no {id}")
}

fn curves(view: &View, id: &str) -> Vec<(u32, Curve)> {
    runs(view, id).iter().map(|r| (r.property, r.curve)).collect()
}

fn delayed(curve: Curve, delay: f64) -> Curve {
    Curve { delay, ..curve }
}

const BOX: &str = "VStack { Rect().frame(width: on ? 200 : 100, height: 40).opacity(on ? 1 : 0.5).id(\"box\") }";

fn turning(curves: &[&str]) -> String {
    let handlers = curves.iter().enumerate().map(|(i, c)| {
        let set = if c.starts_with(|c: char| c.is_ascii_digit()) {
            format!("withAnimation({c}) {{ on = true }}")
        } else {
            format!("withAnimation {{ curve = {}; on = true }}", c.trim_start_matches('='))
        };
        format!("on go{i}(name) {{ {set} }}\n")
    });
    handlers.collect::<String>() + BOX
}

fn turned(curves: &[&str]) -> Vec<(u32, Curve)> {
    let mut view = open(&turning(curves));
    let names: Vec<String> = (0..curves.len()).map(|i| format!("go{i}")).collect();
    send(&mut view, &names.iter().map(String::as_str).collect::<Vec<_>>());
    self::curves(&view, "box")
}

#[test]
fn changes_move_along_the_curve_they_are_given() {
    let bouncy = Curve::response(0.5, 0.3);
    for (written, curve) in [
        ("\"bouncy\"", bouncy),
        ("name", Curve::response(0.3, 0.15)),
        ("[spring: 0.5, bounce: 0.3]", bouncy),
        ("[spring: 0.5, bounce: 0.3, delay: 0.2]", delayed(bouncy, 0.2)),
        ("[curve: \"linear\", duration: 0.4]", Curve::timed(Shape::Linear, 0.4)),
        ("[0.2, 0, 0, 1]", Curve::timed(Shape::Bezier(0.2, 0.0, 0.0, 1.0), 0.25)),
        ("true", Curve::timed(DEFAULT, 0.25)),
    ] {
        assert_eq!(turned(&[written]), [(FRAME, curve), (OPACITY, curve)], "{written}");
    }
}

#[test]
fn a_time_moves_as_it_does_without_a_curve() {
    let eased = Curve::timed(EASE_OUT, 0.4);
    assert_eq!(turned(&["0.4"]), [(FRAME, eased), (OPACITY, eased)]);
    assert_eq!(turned(&["= 0.4"]), turned(&["0.4"]));
    assert_eq!(turned(&["= 1"]), turned(&["1"]));
    assert_eq!(turned(&["[curve: \"easeOut\", duration: 0.4]"]), turned(&["0.4"]));
    assert_eq!(turned(&["[curve: \"easeOut\", duration: 0.3]"]), turned(&["= 0.3"]));
}

#[test]
fn no_curve_moves_nothing() {
    for none in ["nil", "false", "0", "\"\"", "[duration: 0]"] {
        assert_eq!(turned(&[&format!("= {none}")]), [], "{none}");
    }
    assert_eq!(turned(&["0.4", "nil"]), turned(&["0.4"]), "and leaves another's animation alone");
}

#[test]
fn the_longest_wins_and_of_two_as_long_the_later() {
    let linear = |duration| Curve::timed(Shape::Linear, duration);
    let of = |curve| [(FRAME, curve), (OPACITY, curve)];
    let written = |d: f64| format!("[curve: \"linear\", duration: {d}]");
    let (short, long) = (written(0.3), written(0.6));
    assert_eq!(turned(&[&short, &long]), of(linear(0.6)));
    assert_eq!(turned(&[&long, &short]), of(linear(0.6)));
    assert_eq!(turned(&[&long, "0.3"]), of(linear(0.6)));
    assert_eq!(turned(&["0.3", &long]), of(linear(0.6)));
    assert_eq!(turned(&["0.6", &short]), of(Curve::timed(EASE_OUT, 0.6)));
    assert_eq!(turned(&[&long, "0.6"]), of(Curve::timed(EASE_OUT, 0.6)));
    assert_eq!(turned(&["0.6", &long]), of(linear(0.6)));
    let late = "[curve: \"linear\", duration: 0.3, delay: 0.5]";
    for both in [[late, &long], [&long, late]] {
        assert_eq!(turned(&both), of(delayed(linear(0.3), 0.5)), "a delay counts");
    }
}

#[test]
fn nothing_moves_before_the_delay_is_over() {
    let mut view = open(&turning(&["[curve: \"linear\", duration: 0.4, delay: 0.5]"]));
    send(&mut view, &["go0"]);
    let run = runs(&view, "box")[0];
    let width = |after: f64| (run.value(START + 1.0 + after)[2] * 1000.0).round() / 1000.0;
    assert_eq!([0.0, 0.5, 0.7, 0.9].map(width), [100.0, 100.0, 150.0, 200.0]);
    assert_eq!(view.animations().moving_until(), run.end());
    view.update(START + 1.6);
    assert_eq!(runs(&view, "box").len(), 2);
    view.update(START + 2.0);
    assert!(runs(&view, "box").is_empty());
    send(&mut view, &["go0"]);
    assert!(runs(&view, "box").is_empty(), "the curve counts once");
}

#[test]
fn a_view_keeps_its_own_animation() {
    let mut view = open(
        "on go(name) { withAnimation { curve = \"bouncy\"; on = true } }\n\
         VStack { Rect().frame(width: on ? 200 : 100, height: 40).animation(0.7).id(\"box\") }",
    );
    send(&mut view, &["go"]);
    assert_eq!(curves(&view, "box"), [(FRAME, Curve::timed(DEFAULT, 0.7))]);
}

#[test]
fn views_that_come_and_go_take_the_curve() {
    let bouncy = Curve::response(0.5, 0.3);
    let timed = |shape, duration| Curve::timed(shape, duration);
    for (transition, curve, came, went) in [
        ("", "\"bouncy\"", vec![(FADE, bouncy)], vec![(FADE, bouncy)]),
        (".transition(\"opacity\")", "\"bouncy\"", vec![(FADE, bouncy)], vec![(FADE, bouncy)]),
        (".transition(\"grow\")", "\"bouncy\"", vec![(FADE, bouncy), (GROW, bouncy)], vec![(FADE, bouncy)]),
        (
            ".transition(\"opacity/0.6/linear\")",
            "\"bouncy\"",
            vec![(FADE, timed(Shape::Linear, 0.6))],
            vec![(FADE, bouncy)],
        ),
        (
            ".transition(\"opacity\").animation(0.7)",
            "\"bouncy\"",
            vec![(FADE, timed(DEFAULT, 0.7))],
            vec![(FADE, timed(DEFAULT, 0.7))],
        ),
        (
            ".transition(\"opacity\")",
            "0.4",
            vec![(FADE, timed(Shape::Linear, 0.4))],
            vec![(FADE, timed(Shape::Linear, 0.4))],
        ),
    ] {
        let mut view = open(&format!(
            "on turn(name) {{ withAnimation {{ curve = {curve}; on = !on }} }}\n\
             VStack {{ if on {{ Rect().frame(width: 40, height: 40).id(\"it\"){transition} }}; Text(\"a\") }}"
        ));
        send(&mut view, &["turn"]);
        assert_eq!(curves(&view, "it"), came, "{transition} {curve}");
        view.update(START + 20.0);
        view.send("turn", &[]);
        view.update(START + 21.0);
        let gone: Vec<_> = view
            .drawing()
            .unwrap()
            .entries()
            .iter()
            .flat_map(|e| view.animations().runs(e.item).to_vec())
            .filter(|r| r.property == FADE || r.property == GROW)
            .map(|r| (r.property, r.curve))
            .collect();
        assert_eq!(gone, went, "{transition} {curve}");
    }
}

#[test]
fn a_matched_view_takes_the_curve() {
    let mut view = open(
        "on go(name) { withAnimation { curve = \"bouncy\"; on = true } }\n\
         VStack { if on { Rect().frame(width: 200, height: 200).matchedGeometry(\"m\").id(\"big\") }\n\
         if !on { Rect().frame(width: 40, height: 40).matchedGeometry(\"m\").id(\"small\") } }",
    );
    send(&mut view, &["go"]);
    assert_eq!(curves(&view, "big"), [(FRAME, Curve::response(0.5, 0.3))]);
}

#[test]
fn a_change_measured_before_an_animated_one_does_not_join_its_animation() {
    let page = "on plain() { kind = \"wide\" }\non glide() { withAnimation(1) { on = true } }\n\
                VStack(alignment: .leading) {\n\
                Rect().frame(width: kind == \"wide\" ? 200 : 100, height: 40).id(\"plain\")\n\
                Rect().frame(width: on ? 200 : 100, height: 40).id(\"glides\")\n}";
    let moved = |names: [&str; 2], measures: bool| {
        let mut view = open(page);
        for name in names {
            assert!(view.send(name, &[]));
            if measures {
                view.measure(START + 1.0);
            }
        }
        view.update(START + 1.0);
        ["plain", "glides"].map(|id| runs(&view, id).iter().map(|r| (r.from[2], r.to[2])).collect::<Vec<_>>())
    };
    let moves = vec![(100.0, 200.0)];
    for names in [["plain", "glide"], ["glide", "plain"]] {
        assert_eq!(moved(names, false), [moves.clone(), moves.clone()], "{names:?}");
    }
    assert_eq!(moved(["plain", "glide"], true), [Vec::new(), moves.clone()]);
    assert_eq!(moved(["glide", "plain"], true), [moves.clone(), moves]);
}

#[test]
fn a_matched_view_that_comes_in_a_scrolled_list_starts_where_the_old_one_was() {
    let mut view = open(
        "on go() { withAnimation(1) { on = true } }\n\
         VStack(alignment: .leading, spacing: 0) {\n\
         if !on { Rect().frame(width: 40, height: 40).matchedGeometry(\"m\").id(\"small\") } else { Rect().frame(width: 40, height: 40) }\n\
         ScrollView { VStack(alignment: .leading, spacing: 0) {\n\
         Rect().frame(width: 10, height: 150)\n\
         if on { Rect().frame(width: 80, height: 80).matchedGeometry(\"m\").id(\"big\") }\n\
         Rect().frame(width: 10, height: 900) } }.frame(width: 300, height: 200).id(\"list\") }",
    );
    let list =
        view.drawing().unwrap().entries().iter().find(|e| &*view.drawing().unwrap().look(e).name == "list").unwrap().id;
    assert!(view.scrolled(list, 100.0, 100.0));
    view.update(START + 0.5);
    send(&mut view, &["go"]);
    let [run] = runs(&view, "big")[..] else { panic!() };
    assert_eq!((run.from, run.to), ([0.0, 60.0, 40.0, 40.0], [0.0, 150.0, 80.0, 80.0]));
}

fn starts_where_it_was_drawn(axis: &str, stack: &str, spacer: &str, list_leaves: bool, is_measured: bool) {
    let photo = "Rect().frame(width: 40, height: 40).matchedGeometry(\"m\").id(\"small\")";
    let (around, inside) =
        if list_leaves { ("if !on", photo.into()) } else { ("if true", format!("if !on {{ {photo} }}")) };
    let mut view = open(&format!(
        "on go() {{ withAnimation(1) {{ on = true }} }}\n\
         VStack(alignment: .leading, spacing: 0) {{\n\
         {around} {{ ScrollView{axis} {{ {stack} {{\n\
         {spacer}\n{inside}\n{spacer} }} }}.frame(width: 300, height: 200).id(\"list\") }}\n\
         if on {{ Rect().frame(width: 80, height: 80).matchedGeometry(\"m\").id(\"big\") }} }}"
    ));
    let drawing = view.drawing().unwrap();
    let list = drawing.entries().iter().find(|e| &*drawing.look(e).name == "list").unwrap().id;
    assert!(view.scrolled(list, 390.0, 390.0));
    view.update(START + 0.5);
    if is_measured {
        assert!(view.send("go", &[]));
        view.measure(START + 0.6);
    }
    send(&mut view, if is_measured { &[] } else { &["go"] });
    let [run] = runs(&view, "big")[..] else { panic!("one flight") };
    let from = if axis.is_empty() { [0.0, 110.0, 40.0, 40.0] } else { [10.0, 100.0, 40.0, 40.0] };
    assert_eq!(run.from, from, "{axis} {list_leaves} {is_measured}");
}

#[test]
fn a_matched_view_that_leaves_a_scrolled_list_starts_where_it_was_drawn() {
    let down = ("", "VStack(alignment: .leading, spacing: 0)", "Rect().frame(width: 10, height: 400)");
    let across = ("(.horizontal)", "HStack(alignment: .top, spacing: 0)", "Rect().frame(width: 400, height: 10)");
    for (axis, stack, spacer) in [down, across] {
        for list_leaves in [true, false] {
            for is_measured in [false, true] {
                starts_where_it_was_drawn(axis, stack, spacer, list_leaves, is_measured);
            }
        }
    }
}
