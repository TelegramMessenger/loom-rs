use std::sync::Arc;

use loom_compiler::next;
use loom_page::curve::{Curve, DEFAULT, EASE_OUT, Shape};
use loom_page::host::NoHost;
use loom_page::look::Theme;
use loom_page::motion::{FRAME, OPACITY, Running};
use loom_page::transition::{FADE, GROW};
use loom_page::view::{Logic, View};
use loom_page::{PropKey, Record, Value, file};

const START: f64 = 1_750_000_000.0;

fn open(body: &str) -> View {
    let source = format!("component Page {{\n    state on = false\n{body}\n}}\n");
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    let compiled = next::compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}"));
    let document = file::read(&file::write(&compiled.document)).unwrap();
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

const BOX: &str =
    "    VStack { Rectangle().frame(width: on ? 200 : 100, height: 40).opacity(on ? 1 : 0.5).id(\"box\") }";

enum Along<'a> {
    Written(&'a str),
    Given(Value),
}
use Along::{Given, Written};

fn turning(curves: &[Along]) -> String {
    let handlers = curves.iter().enumerate().map(|(i, along)| {
        let curve = if let Written(curve) = along { curve } else { "name" };
        format!("    public func go{i}(name: curve) {{ withAnimation({curve}) {{ on = true }} }}\n")
    });
    handlers.collect::<String>() + BOX
}

fn turned(curves: &[Along]) -> Vec<(u32, Curve)> {
    let mut view = open(&turning(curves));
    for (i, along) in curves.iter().enumerate() {
        let given = if let Given(value) = along { value.clone() } else { Value::string("snappy") };
        assert!(view.send(&format!("go{i}"), &[given]));
    }
    view.update(START + 1.0);
    self::curves(&view, "box")
}

#[test]
fn changes_move_along_the_curve_they_are_given() {
    let bezier = Curve::timed(Shape::Bezier(0.2, 0.0, 0.0, 1.0), 0.25);
    let bouncy = Curve::response(0.5, 0.3);
    for (along, curve) in [
        (Given(Value::string("bouncy")), bouncy),
        (Written("name"), Curve::response(0.3, 0.15)),
        (Written(".spring(duration: 0.5, bounce: 0.3)"), bouncy),
        (Written(".spring(duration: 0.5, bounce: 0.3).delay(0.2)"), delayed(bouncy, 0.2)),
        (Written(".linear(0.4)"), Curve::timed(Shape::Linear, 0.4)),
        (Written(".bezier(0.2, 0, 0, 1)"), bezier),
        (Given(Value::list([0.2, 0.0, 0.0, 1.0].map(Value::Double).to_vec())), bezier),
        (
            Given(Value::Record(Record::from_pairs([("spring".into(), 0.5.into()), ("bounce".into(), 0.3.into())]))),
            bouncy,
        ),
        (Given(true.into()), Curve::timed(DEFAULT, 0.25)),
    ] {
        let written = turning(std::slice::from_ref(&along));
        assert_eq!(turned(&[along]), [(FRAME, curve), (OPACITY, curve)], "{written}");
    }
}

#[test]
fn a_time_moves_as_it_does_without_a_curve() {
    let eased = Curve::timed(EASE_OUT, 0.4);
    assert_eq!(turned(&[Given(0.4.into())]), [(FRAME, eased), (OPACITY, eased)]);
    assert_eq!(turned(&[Given(0.4.into())]), turned(&[Written(".easeOut(0.4)")]));
    assert_eq!(turned(&[Given(Value::Int(1))]), turned(&[Written(".easeOut(1)")]));
    assert_eq!(turned(&[Given(0.3.into())]), turned(&[Written(".easeOut(0.3)")]));
}

#[test]
fn no_curve_moves_nothing() {
    let no_time = Value::Record(Record::from_pairs([("duration".into(), Value::Int(0))]));
    for none in [Value::Null, false.into(), Value::Int(0), Value::string(""), no_time] {
        assert_eq!(turned(&[Given(none.clone())]), [], "{none:?}");
    }
    for none in [".linear(0)", ".easeOut(0)"] {
        assert_eq!(turned(&[Written(none)]), [], "{none}");
    }
    let eased = || Written(".easeOut(0.4)");
    assert_eq!(turned(&[eased(), Given(Value::Null)]), turned(&[eased()]), "and leaves another's animation alone");
}

#[test]
fn the_longest_wins_and_of_two_as_long_the_later() {
    let linear = |duration| Curve::timed(Shape::Linear, duration);
    let of = |curve| [(FRAME, curve), (OPACITY, curve)];
    let time = |seconds: f64| Given(seconds.into());
    let short = || Written(".linear(0.3)");
    let long = || Written(".linear(0.6)");
    assert_eq!(turned(&[short(), long()]), of(linear(0.6)));
    assert_eq!(turned(&[long(), short()]), of(linear(0.6)));
    assert_eq!(turned(&[long(), time(0.3)]), of(linear(0.6)));
    assert_eq!(turned(&[time(0.3), long()]), of(linear(0.6)));
    assert_eq!(turned(&[time(0.6), short()]), of(Curve::timed(EASE_OUT, 0.6)));
    assert_eq!(turned(&[long(), time(0.6)]), of(Curve::timed(EASE_OUT, 0.6)));
    assert_eq!(turned(&[time(0.6), long()]), of(linear(0.6)));
    let ease = || Written(".ease(0.6)");
    assert_eq!(turned(&[long(), ease()]), turned(&[ease()]), "an ease takes the place of the curve before it");
    assert_ne!(turned(&[ease()]), of(linear(0.6)));
    let late = || Written(".linear(0.3).delay(0.5)");
    for both in [[late(), long()], [long(), late()]] {
        assert_eq!(turned(&both), of(delayed(linear(0.3), 0.5)), "a delay counts");
    }
}

#[test]
#[should_panic(expected = "an ease with a delay keeps its time")]
fn an_ease_with_a_delay_keeps_its_time() {
    let (_, curve) = turned(&[Written(".ease(1).delay(0.2)")])[0];
    assert_eq!(curve.delay, 0.2);
    assert!(curve.duration == 1.0, "an ease with a delay keeps its time");
}

#[test]
fn nothing_moves_before_the_delay_is_over() {
    let mut view = open(&turning(&[Written(".linear(0.4).delay(0.5)")]));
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
        r#"    public func go(name: curve) { withAnimation(.spring(duration: 0.5, bounce: 0.3)) { on = true } }

    VStack { Rectangle().frame(width: on ? 200 : 100, height: 40).animation(.ease(0.7), for: .all).id("box") }"#,
    );
    send(&mut view, &["go"]);
    assert_eq!(curves(&view, "box"), [(FRAME, Curve::timed(DEFAULT, 0.7))]);
}

#[test]
fn views_that_come_and_go_take_the_curve() {
    let bouncy = Curve::response(0.5, 0.3);
    let timed = |shape, duration| Curve::timed(shape, duration);
    let written = ".spring(duration: 0.5, bounce: 0.3)";
    for (transition, curve, came, went) in [
        ("", written, vec![(FADE, bouncy)], vec![(FADE, bouncy)]),
        (".transition(.fade)", written, vec![(FADE, bouncy)], vec![(FADE, bouncy)]),
        (".transition(.scale)", written, vec![(FADE, bouncy), (GROW, bouncy)], vec![(FADE, bouncy), (GROW, bouncy)]),
        (".transition(.scale, out: .fade)", written, vec![(FADE, bouncy), (GROW, bouncy)], vec![(FADE, bouncy)]),
        (".transition(.fade, .linear(0.6))", written, vec![(FADE, timed(Shape::Linear, 0.6))], vec![(FADE, bouncy)]),
        (
            ".transition(.fade).animation(.ease(0.7), for: .all)",
            written,
            vec![(FADE, timed(DEFAULT, 0.7))],
            vec![(FADE, timed(DEFAULT, 0.7))],
        ),
        (
            ".transition(.fade)",
            "name",
            vec![(FADE, timed(Shape::Linear, 0.4))],
            vec![(FADE, timed(Shape::Linear, 0.4))],
        ),
        (".transition(.fade)", ".easeOut(0.4)", vec![(FADE, timed(EASE_OUT, 0.4))], vec![(FADE, timed(EASE_OUT, 0.4))]),
    ] {
        let mut view = open(&format!(
            r#"    public func turn(name: curve) {{ withAnimation({curve}) {{ on = !on }} }}

    VStack {{
        if on {{ Rectangle().frame(width: 40, height: 40).id("it"){transition} }}
        Text("a")
    }}"#
        ));
        assert!(view.send("turn", &[0.4.into()]));
        view.update(START + 1.0);
        assert_eq!(curves(&view, "it"), came, "{transition} {curve}");
        view.update(START + 20.0);
        view.send("turn", &[0.4.into()]);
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
        r#"    public func go(name: curve) { withAnimation(.spring(duration: 0.5, bounce: 0.3)) { on = true } }

    VStack {
        if on { Rectangle().frame(width: 200, height: 200).matchedGeometry("m").id("big") }
        if !on { Rectangle().frame(width: 40, height: 40).matchedGeometry("m").id("small") }
    }"#,
    );
    send(&mut view, &["go"]);
    assert_eq!(curves(&view, "big"), [(FRAME, Curve::response(0.5, 0.3))]);
}

#[test]
fn a_change_measured_before_an_animated_one_does_not_join_its_animation() {
    let page = r#"    state isWide = false
    public func plain() { isWide = true }
    public func glide() { withAnimation(.easeOut(1)) { on = true } }

    VStack {
        Rectangle().frame(width: isWide ? 200 : 100, height: 40).id("plain")
        Rectangle().frame(width: on ? 200 : 100, height: 40).id("glides")
    }"#;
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
        r#"    public func go() { withAnimation(.easeOut(1)) { on = true } }

    VStack {
        if !on {
            Rectangle().frame(width: 40, height: 40).matchedGeometry("m").id("small")
        } else {
            Rectangle().frame(width: 40, height: 40)
        }
        ScrollView {
            VStack {
                Rectangle().frame(width: 10, height: 150)
                if on { Rectangle().frame(width: 80, height: 80).matchedGeometry("m").id("big") }
                Rectangle().frame(width: 10, height: 900)
            }
        }.frame(width: 300, height: 200).id("list")
    }"#,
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
    let photo = "Rectangle().frame(width: 40, height: 40).matchedGeometry(\"m\").id(\"small\")";
    let inside = if list_leaves { photo.into() } else { format!("if !on {{ {photo} }}") };
    let list = format!(
        "ScrollView({axis}) {{ {stack} {{\n{spacer}\n{inside}\n{spacer}\n}} }}\
         .frame(width: 300, height: 200).id(\"list\")"
    );
    let around = if list_leaves { format!("if !on {{ {list} }}") } else { list };
    let mut view = open(&format!(
        "    public func go() {{ withAnimation(.easeOut(1)) {{ on = true }} }}\n\n    VStack {{\n{around}\n\
         if on {{ Rectangle().frame(width: 80, height: 80).matchedGeometry(\"m\").id(\"big\") }}\n    }}.justify(.center)"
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
    let down = ("", "VStack", "Rectangle().frame(width: 10, height: 400)");
    let across = (".horizontal", "HStack(alignment: .top)", "Rectangle().frame(width: 400, height: 10)");
    for (axis, stack, spacer) in [down, across] {
        for list_leaves in [true, false] {
            for is_measured in [false, true] {
                starts_where_it_was_drawn(axis, stack, spacer, list_leaves, is_measured);
            }
        }
    }
}
