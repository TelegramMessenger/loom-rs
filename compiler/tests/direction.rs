use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{CompileError, Options, compile, next};
use loom_page::drawing::{Align, Content, IS_RIGHT_TO_LEFT, Style, Text};
use loom_page::look::{Font, NamedFont, Theme};
use loom_page::view::{Logic, View};
use loom_page::{Document, PropKey, Record, Value};

mod older;

fn theme(right_to_left: bool) -> Theme {
    let body = Font { family: "".into(), size: 16.0, weight: 400, flags: 0 };
    let mut theme = Theme { right_to_left, ..Theme::default() };
    theme.fonts.insert("body".into(), NamedFont { font: body, line_height: 0.0 });
    theme
}

fn opened(source: &str, right_to_left: bool) -> View {
    opened_at(source, 300.0, 400.0, right_to_left)
}

const OPTIONS: next::Options =
    next::Options { component: Some("Page"), shared: None, resolver: None, id: None, root: None, lints: false };

fn opened_at(source: &str, width: f64, height: f64, right_to_left: bool) -> View {
    let document = next::compile(source, &OPTIONS).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    drawn(document, width, height, right_to_left)
}

fn old_opened_at(source: &str, width: f64, height: f64, right_to_left: bool) -> View {
    let document = older::page("direction", source).unwrap_or_else(|_| old_compiled(source).unwrap());
    drawn(document, width, height, right_to_left)
}

fn old_compiled(source: &str) -> Result<Document, CompileError> {
    let libraries = Libraries::standard();
    compile(source, &old_options(&libraries)).map(|c| c.document)
}

fn old_options(libraries: &Libraries) -> Options<'_> {
    Options { prelude: None, libraries, resolver: None, source_id: None, lints: false, pixels: false }
}

fn drawn(document: Document, width: f64, height: f64, right_to_left: bool) -> View {
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.resize(width, height, 1.0);
    view.set_theme(theme(right_to_left));
    view.update(0.0);
    view
}

fn text_item(view: &View, text: &str) -> u32 {
    let drawing = view.drawing().unwrap();
    drawing
        .entries()
        .iter()
        .find_map(|e| match &drawing.look(e).content {
            Content::Text(t) if t.runs.iter().map(|r| &*r.text).collect::<String>() == text => Some(e.item),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no text {text}"))
}

fn right_to_left(view: &View, text: &str) -> bool {
    let item = text_item(view, text);
    let by_drawing = view.drawing().unwrap().right_to_left(item);
    assert_eq!(by_drawing, view.layout().unwrap().right_to_left(item), "{text}");
    by_drawing
}

const NESTED: &str = r#"component Page(turned: bool = false) {
    VStack(spacing: 8, alignment: .center) {
        Text("page")
        HStack(spacing: 8) {
            Text("kept")
            VStack(spacing: 8, alignment: .center) { Text("again") }.direction(.rightToLeft)
        }.direction(turned ? .rightToLeft : .leftToRight)
    }.justify(.center)
}"#;

#[test]
fn an_item_takes_the_direction_of_the_view_or_of_its_own_modifier() {
    let rtl = opened(NESTED, true);
    assert!(right_to_left(&rtl, "page"));
    assert!(!right_to_left(&rtl, "kept"));
    assert!(right_to_left(&rtl, "again"));

    let ltr = opened(NESTED, false);
    assert!(!right_to_left(&ltr, "page"));
    assert!(!right_to_left(&ltr, "kept"));
    assert!(right_to_left(&ltr, "again"));
}

#[test]
fn an_item_follows_a_direction_that_changes() {
    let mut view = opened(NESTED, false);
    view.set(view.slot("turned").unwrap(), true.into());
    view.update(1.0);
    assert!(right_to_left(&view, "kept"));
    assert!(!right_to_left(&view, "page"));

    view.set_theme(theme(true));
    view.update(2.0);
    assert!(right_to_left(&view, "page"));
    assert!(right_to_left(&view, "kept"));
}

fn item(view: &View, id: &str) -> u32 {
    let items = view.items();
    view.drawing()
        .unwrap()
        .entries()
        .iter()
        .map(|e| e.item)
        .find(|&i| items.value_of(view.document(), i, PropKey::Id).is_some_and(|v| v.as_str() == Some(id)))
        .unwrap_or_else(|| panic!("no item {id}"))
}

fn left(view: &View, id: &str) -> f64 {
    let layout = view.layout().unwrap();
    let mut at = item(view, id);
    let mut x = 0.0;
    while at != loom_page::items::NO_ITEM {
        x += layout.exact_frame(at).x;
        at = view.items().parent(at);
    }
    x
}

const ROW: &str = r#"extern color blue, green, red

component Page {
    VStack {
        HStack(spacing: 4) {
            Rectangle().fill(.red).frame(width: 20, height: 10).id("a")
            Rectangle().fill(.blue).frame(width: 30, height: 10).id("b")
        }.padding(leading: 6).id("row")
        Rectangle().fill(.green).frame(width: 10, height: 10).margin(leading: 3).id("m")
        Spacer()
    }
}"#;

#[test]
fn stacks_padding_and_margins_run_from_the_trailing_edge() {
    let ltr = opened_at(ROW, 100.0, 60.0, false);
    assert_eq!([left(&ltr, "a"), left(&ltr, "b"), left(&ltr, "m")], [6.0, 30.0, 3.0]);
    let rtl = opened_at(ROW, 100.0, 60.0, true);
    assert_eq!([left(&rtl, "a"), left(&rtl, "b"), left(&rtl, "m")], [74.0, 40.0, 87.0]);
}

#[test]
fn a_left_to_right_subtree_keeps_its_order() {
    let source = r#"extern color blue, red

component Page {
    VStack {
        HStack {
            Rectangle().fill(.red).frame(width: 20, height: 10).id("a")
            Rectangle().fill(.blue).frame(width: 30, height: 10).id("b")
        }.direction(.leftToRight)
        Spacer()
    }
}"#;
    let rtl = opened_at(source, 100.0, 60.0, true);
    assert_eq!([left(&rtl, "a"), left(&rtl, "b")], [50.0, 70.0]);
}

#[test]
fn alignment_and_overlays_flip() {
    let source = r#"extern color blue, red

component Page {
    ZStack(alignment: .leading) {
        Rectangle().fill(.red).frame(width: 20, height: 10).id("lead")
        Rectangle().fill(.blue).frame(width: 10, height: 10).alignSelf(.trailing).id("trail")
    }.frame(width: 100, height: 60)
}"#;
    let ltr = opened_at(source, 100.0, 60.0, false);
    assert_eq!([left(&ltr, "lead"), left(&ltr, "trail")], [0.0, 90.0]);
    let rtl = opened_at(source, 100.0, 60.0, true);
    assert_eq!([left(&rtl, "lead"), left(&rtl, "trail")], [80.0, 0.0]);
}

#[test]
fn a_padded_leaf_keeps_its_inset_on_the_leading_side() {
    let source = r#"component Page {
    VStack {
        HStack {
            Text("x").padding(trailing: 10).frame(width: 30, height: 4).id("d")
            Spacer()
        }
    }.justify(.center)
}"#;
    let ltr = opened_at(source, 100.0, 60.0, false);
    let rtl = opened_at(source, 100.0, 60.0, true);
    assert_eq!(left(&rtl, "d"), 70.0);
    assert_eq!(ltr.layout().unwrap().text_box(item(&ltr, "d")).x, 0.0);
    assert_eq!(rtl.layout().unwrap().text_box(item(&rtl, "d")).x, 10.0);
}

fn style(view: &View, id: &str) -> Style {
    view.drawing().unwrap().look_of(item(view, id)).and_then(|l| l.style.as_deref()).cloned().unwrap_or_default()
}

const STYLED: &str = r#"extern color red, separator

component Page {
    VStack {
        Rectangle().fill(.red).frame(width: 20, height: 10).offset(x: 7).id("o")
        Rectangle()
            .frame(width: 50, height: 40)
            .fill(#eee)
            .cornerRadius(topLeading: 16, topTrailing: 4, bottomLeading: 10, bottomTrailing: 0)
            .id("c")
        Rectangle()
            .frame(width: 50, height: 40)
            .border(.separator, top: 2, bottom: 4, leading: 1, trailing: 3)
            .id("b")
        Rectangle()
            .frame(width: 50, height: 30)
            .fill(.linear([#fdd835, #43a047], from: Point(x: 0.25, y: 0), to: Point(x: 1, y: 1)))
            .id("g")
        Rectangle().frame(width: 50, height: 30).scale(2).anchor(.leading).id("a")
        VStack(spacing: 8, alignment: .center) {
            Rectangle().frame(width: 5, height: 5).offset(x: 3).id("kept")
        }.direction(.leftToRight)
    }.justify(.center)
}"#;

#[test]
fn offsets_corners_borders_gradients_and_anchors_mirror() {
    let ltr = opened_at(STYLED, 100.0, 300.0, false);
    let rtl = opened_at(STYLED, 100.0, 300.0, true);
    assert_eq!(style(&ltr, "o").offset, (7.0, 0.0));
    assert_eq!(style(&rtl, "o").offset, (-7.0, 0.0));
    assert_eq!(style(&ltr, "c").corners, [16.0, 4.0, 0.0, 10.0]);
    assert_eq!(style(&rtl, "c").corners, [4.0, 16.0, 10.0, 0.0]);
    assert_eq!(style(&ltr, "b").border.unwrap().widths, [1.0, 2.0, 3.0, 4.0]);
    assert_eq!(style(&rtl, "b").border.unwrap().widths, [3.0, 2.0, 1.0, 4.0]);
    let (l, r) = (style(&ltr, "g").gradient.unwrap(), style(&rtl, "g").gradient.unwrap());
    assert_eq!((l.start, l.end), ((0.25, 0.0), (1.0, 1.0)));
    assert_eq!((r.start, r.end), ((0.75, 0.0), (0.0, 1.0)));
    assert_eq!(style(&ltr, "a").anchor, (0.0, 0.5));
    assert_eq!(style(&rtl, "a").anchor, (1.0, 0.5));
    assert_eq!(style(&rtl, "kept").offset, (3.0, 0.0));
}

#[test]
fn an_offset_that_changes_stays_mirrored() {
    let source = r#"component Page(x: number = 4) {
    VStack(spacing: 8) { Rectangle().frame(width: 20, height: 10).offset(x: x).id("o") }
        .justify(.center)
}"#;
    let mut rtl = opened_at(source, 100.0, 60.0, true);
    rtl.set(rtl.slot("x").unwrap(), 9.into());
    rtl.update(1.0);
    assert_eq!(style(&rtl, "o").offset, (-9.0, 0.0));
}

fn moved(view: &View, id: &str, now: f64) -> Style {
    let shown = style(view, id);
    view.animations().style_at(item(view, id), Some(&shown), now).unwrap_or(shown)
}

#[test]
fn slides_and_key_frames_come_from_the_trailing_side() {
    let source = r#"component Page(shown: bool = false) {
    VStack {
        if shown {
            Rectangle().frame(width: 40, height: 40).keyframes(x: [10, 20], duration: 1).id("k")
        }
        if shown {
            Rectangle()
                .frame(width: 20, height: 10)
                .transition(.slide(.leading) + .fade, out: .fade)
                .id("s")
        }
        if shown {
            Rectangle()
                .frame(width: 20, height: 10)
                .transition(.slide(.trailing), out: .fade)
                .id("r")
        }
    }.justify(.center)
}"#;
    for (right_to_left, sign) in [(false, 1.0), (true, -1.0)] {
        let mut view = opened_at(source, 100.0, 200.0, right_to_left);
        view.set(view.slot("shown").unwrap(), true.into());
        view.update(1.0);
        assert_eq!(moved(&view, "s", 1.0).shift.0, -20.0 * sign);
        assert_eq!(moved(&view, "r", 1.0).shift.0, 20.0 * sign);
        let k = moved(&view, "k", 1.5).offset.0 * sign;
        assert!((10.0..=20.0).contains(&k), "{k}");
    }
}

fn spans(view: &View, now: f64) -> Vec<(u64, f64, f64)> {
    let (drawing, layout) = (view.drawing().unwrap(), view.layout().unwrap());
    let mut lefts: Vec<f64> = Vec::new();
    let mut found = Vec::new();
    for entry in drawing.entries() {
        let still = drawing.look(entry).style.as_deref();
        let frame = view.animations().frame_at(entry.item, layout.frame(entry.item), now);
        let style = view.animations().style_at(entry.item, still, now).or_else(|| still.cloned()).unwrap_or_default();
        let outside = lefts.get(entry.parent as usize).copied().unwrap_or(0.0);
        let x = outside + frame.x + style.offset.0 + style.shift.0;
        lefts.push(x);
        found.push((entry.id, x, frame.width));
    }
    found
}

fn assert_mirrored(what: &str, pair: &[View; 2], width: f64, now: f64) {
    let [ltr, rtl] = [spans(&pair[0], now), spans(&pair[1], now)];
    assert_eq!(ltr.len(), rtl.len(), "{what} at {now}");
    for (l, r) in ltr.iter().zip(&rtl) {
        assert_eq!(l.0, r.0, "{what} at {now}");
        let mirrored = width - r.1 - r.2;
        assert!(
            (l.1 - mirrored).abs() < 0.01 && (l.2 - r.2).abs() < 0.01,
            "{what}, item {} at {now}: {} wide {}, but mirrored {mirrored} wide {}",
            l.0,
            l.1,
            l.2,
            r.2
        );
    }
}

fn assert_moves_as_a_mirror(what: &str, source: &str, updates: &[(f64, bool)]) {
    let mut pair = [false, true].map(|right_to_left| opened_at(source, 300.0, 200.0, right_to_left));
    for (k, &(at, on)) in updates.iter().enumerate() {
        for view in &mut pair {
            view.set(view.slot("on").unwrap(), on.into());
            view.update(at);
        }
        let until = updates.get(k + 1).map_or(at + 3.0, |u| u.0);
        for step in 0..=6 {
            assert_mirrored(what, &pair, 300.0, at + (until - at) * f64::from(step) / 6.0);
        }
    }
    for view in &mut pair {
        view.update(100.0);
    }
    assert_mirrored(what, &pair, 300.0, 100.0);
}

const ONCE: [(f64, bool); 1] = [(1.0, true)];
const INTERRUPTED: [(f64, bool); 3] = [(1.0, true), (1.4, false), (1.7, true)];
const BACK_AT_ONCE: [(f64, bool); 2] = [(1.0, true), (1.0, false)];
const BACK_IN_THE_DELAY: [(f64, bool); 2] = [(1.0, true), (1.1, false)];

#[test]
fn a_view_that_leaves_stays_beside_the_views_it_was_beside() {
    let body = r#"extern color blue, red

component Page(on: bool = false) {
    VStack {
        HStack {
            Rectangle().fill(.red).frame(width: 20, height: 10)
            if !on {
                HStack { Rectangle().fill(.blue).frame(width: 30, height: 10) }LEAVING
            }
        }OWN
        Spacer()
    }PAGE
}"#;
    let row = |own: &str, leaving: &str, page: &str| {
        body.replace("OWN", own).replace("LEAVING", leaving).replace("PAGE", page)
    };
    let fades = ".animation(.ease(1), for: .all).transition(.fade)";
    let slides = ".animation(.ease(1), for: .all).transition(.slide(.trailing))";
    for updates in [&ONCE[..], &INTERRUPTED] {
        assert_moves_as_a_mirror("a view fades out", &row("", fades, ""), updates);
        assert_moves_as_a_mirror("a view slides out", &row("", slides, ""), updates);
        assert_moves_as_a_mirror("its row glides", &row(".animation(.ease(0.5), for: .all)", fades, ""), updates);
        assert_moves_as_a_mirror(
            "the page glides",
            &row("", ".transition(.fade)", ".contentAnimation(.easeOut(1))"),
            updates,
        );
    }
    let mut rtl = opened_at(&row("", fades, ""), 300.0, 200.0, true);
    rtl.set(rtl.slot("on").unwrap(), true.into());
    rtl.update(1.0);
    let leaving = spans(&rtl, 1.0).into_iter().find(|s| s.2 == 30.0).unwrap();
    assert_eq!(leaving.1, 250.0);
}

#[test]
fn a_text_that_swaps_in_a_row_that_hugs_fades_out_in_its_place() {
    let body = r#"extern color red

component Page(on: bool = false) {
    VStack {
        HStack {
            Text(on ? "longer words here" : "9").textTransition(.fade)
            Rectangle().fill(.red).frame(width: on ? 10 : 40, height: 10)
        }OWN
        Spacer()
    }
}"#;
    for updates in [&ONCE[..], &INTERRUPTED] {
        assert_moves_as_a_mirror("a text swaps", &body.replace("OWN", ""), updates);
        assert_moves_as_a_mirror("its row glides", &body.replace("OWN", ".animation(.ease(1), for: .all)"), updates);
    }
}

#[test]
fn children_keep_their_distance_from_the_leading_edge_of_a_container_that_widens() {
    let body = r#"extern color blue, gray, green, pink, red, teal

component Page(on: bool = false) {
    VStack {
        VStack {
            Rectangle().fill(.red).frame(width: 20, height: 10)CHILD
            Rectangle().fill(.green).frame(height: 10).margin(leading: 5)CHILD
            Rectangle().fill(.blue).frame(width: 20, height: 10).alignSelf(.trailing)CHILD
            Rectangle().fill(.pink).frame(width: 20, height: 10).alignSelf(.center)CHILD
            HStack {
                Spacer()
                Rectangle().fill(.teal).frame(width: 8, height: 10)
            }CHILD
            if on { Rectangle().fill(.gray).frame(width: 12, height: 10) }
        }.frame(width: on ? 200 : 100).background(#eee)OWN
        Spacer()
    }
}"#;
    let page = |own: &str, child: &str| body.replace("OWN", own).replace("CHILD", child);
    let glides = ".animation(.linear(1), for: .all)";
    for updates in [&ONCE[..], &INTERRUPTED] {
        assert_moves_as_a_mirror("the container glides", &page(glides, ""), updates);
        assert_moves_as_a_mirror("the children glide", &page("", glides), updates);
        assert_moves_as_a_mirror("both glide alike", &page(glides, glides), updates);
        assert_moves_as_a_mirror(
            "the container springs",
            &page(".animation(.spring(duration: 0.5), for: .all)", ""),
            updates,
        );
    }
}

#[test]
fn a_view_that_arrives_in_a_container_that_already_widens_stays_at_its_leading_edge() {
    let source = r"extern color gray, red

component Page(on: bool = false, more: bool = false) {
    VStack {
        VStack {
            if more { Rectangle().fill(.gray).frame(width: 12, height: 10) }
            Rectangle().fill(.red).frame(width: 20, height: 10)
        }
        .justify(.center)
        .frame(width: on ? 200 : 100, height: 50)
        .background(#eee)
        .animation(.ease(1), for: .all)
        Spacer()
    }
}";
    let mut pair = [false, true].map(|right_to_left| opened_at(source, 300.0, 200.0, right_to_left));
    for (name, at) in [("on", 1.0), ("more", 1.3)] {
        for view in &mut pair {
            view.set(view.slot(name).unwrap(), true.into());
            view.update(at);
        }
        for step in 0..4 {
            assert_mirrored(name, &pair, 300.0, at + 0.1 * f64::from(step));
        }
    }
}

const GLIDING: [(&str, &str); 9] = [
    (
        "a view comes back to a row",
        r#"extern color blue, gray, red, teal

component Page(on: bool = false) {
    VStack {
        HStack {
            Rectangle().fill(.red).frame(width: 20, height: 10)
            HStack {
                Rectangle().fill(.blue).frame(width: 30, height: 10)KID
                HStack { Rectangle().fill(.teal).frame(width: 12, height: 10)KID }
            }.background(.gray)OWN.transition(.fade).hidden(on)
        }
        Spacer()
    }PAGE
}"#,
    ),
    (
        "a container comes back with its child at the other side",
        r#"extern color red

component Page(on: bool = false) {
    VStack {
        ZStack(alignment: .trailing) {
            HStack {
                Rectangle().fill(.red).frame(width: 20, height: 10)KID
                Spacer()
            }.frame(width: 160)
        }.hidden(on)OWN
        Spacer()
    }PAGE
}"#,
    ),
    (
        "a view goes and comes back",
        r#"extern color blue, red

component Page(on: bool = false) {
    VStack {
        HStack {
            Rectangle().fill(.red).frame(width: 20, height: 10)
            if !on {
                HStack { Rectangle().fill(.blue).frame(width: 30, height: 10)KID }
                    OWN
                    .transition(.fade)
            }
        }
        Spacer()
    }PAGE
}"#,
    ),
    (
        "a view comes at the far side",
        r#"extern color blue, gray, red

component Page(on: bool = false) {
    VStack {
        HStack {
            Spacer()
            HStack {
                if on {
                    Rectangle()
                        .fill(.blue)
                        .frame(width: 30, height: 10)
                        .transition(.fade)
                        KID
                }
                Rectangle().fill(.red).frame(width: 20, height: 10)
            }.background(.gray)OWN
        }
        Spacer()
    }PAGE
}"#,
    ),
    (
        "a text swaps in a row that glides",
        r#"component Page(on: bool = false) {
    VStack {
        HStack { Text(on ? "one" : "two and three").textTransition(.fade)KID }
            .justify(.center)
            .frame(width: on ? 168 : 106)
            OWN
        Spacer()
    }PAGE
}"#,
    ),
    (
        "a view comes from another place",
        r#"extern color blue, red

component Page(on: bool = false) {
    VStack {
        HStack {
            if on {
                Rectangle()
                    .fill(.blue)
                    .frame(width: 20, height: 10)
                    .matchedGeometry("m")
                    KID
            }
            Spacer()
        }.frame(width: on ? 200 : 100, height: 20)OWN
        HStack {
            Rectangle().fill(.red).frame(width: 60, height: 10)
            if !on {
                Rectangle()
                    .fill(.blue)
                    .frame(width: 20, height: 10)
                    .matchedGeometry("m")
                    KID
            }
        }
        Spacer()
    }PAGE
}"#,
    ),
    (
        "a container opens from nothing",
        r#"extern color red

component Page(on: bool = false) {
    VStack {
        HStack { Rectangle().fill(.red).frame(width: 20, height: 10)KID }
            .justify(.center)
            .frame(width: on ? 200 : 0, height: 20)
            OWN
        Spacer()
    }PAGE
}"#,
    ),
    (
        "a child grows on another curve",
        r#"extern color blue, red

component Page(on: bool = false) {
    VStack {
        VStack {
            Rectangle()
                .fill(.red)
                .frame(width: 20, height: on ? 100 : 10)
                .animation(.linear(2), for: .all)
            Rectangle()
                .fill(.blue)
                .frame(width: on ? 60 : 20, height: 10)
                .offset(x: on ? 8 : 0)
                .animation(.spring(duration: 0.5, bounce: 0.3), for: .all)
        }.justify(.center).frame(width: on ? 200 : 100, height: 120)OWN
        Spacer()
    }PAGE
}"#,
    ),
    (
        "both wait before they glide",
        r#"extern color gray, red

component Page(on: bool = false) {
    VStack {
        HStack {
            Rectangle()
                .fill(.red)
                .frame(width: 20, height: 10)
                .animation(.bezier(0.25, 0.1, 0.25, 1, 1).delay(0.2), for: .all)
            Spacer()
        }.frame(width: on ? 200 : 100).background(.gray).animation(.bezier(0.25, 0.1, 0.25, 1, 1).delay(0.2), for: .all)
        Spacer()
    }PAGE
}"#,
    ),
];

#[test]
fn a_container_that_glides_wider_moves_its_children_as_a_mirror() {
    let glides = ".animation(.ease(1), for: .all)";
    for (what, body) in GLIDING {
        for (page, own, kid) in
            [("", glides, ""), ("", glides, glides), ("", "", glides), (".contentAnimation(.easeOut(1))", "", "")]
        {
            let what = format!("{what}, page '{page}' own '{own}' child '{kid}'");
            let source = body.replace("OWN", own).replace("KID", kid).replace("PAGE", page);
            for updates in [&ONCE[..], &INTERRUPTED, &BACK_AT_ONCE, &BACK_IN_THE_DELAY] {
                assert_moves_as_a_mirror(&what, &source, updates);
            }
        }
    }
}

#[test]
fn a_child_beside_a_gliding_edge_is_sent_once() {
    let source = r#"extern color red

component Page(on: bool = false) {
    VStack {
        HStack {
            Rectangle().fill(.red).frame(width: 20, height: 10).id("child")
            Spacer()
        }.frame(width: on ? 200 : 100).animation(.ease(1), for: .all)
        Spacer()
    }
}"#;
    let mut view = opened_at(source, 300.0, 200.0, true);
    view.set(view.slot("on").unwrap(), true.into());
    view.update(1.0);
    let child = item(&view, "child");
    let sent = view.animations().runs(child).to_vec();
    assert_eq!(sent.len(), 1);
    for now in [1.1, 1.6] {
        view.update(now);
        assert!(view.drawing().unwrap().changes().is_empty(), "{now}");
        assert_eq!(view.animations().runs(child).to_vec(), sent, "{now}");
    }
    view.update(2.1);
    assert!(view.animations().runs(child).is_empty());
}

#[test]
fn a_parent_and_the_parent_around_it_may_both_change_their_width() {
    let body = r#"extern color blue, green, pink, red, teal

component Page(on: bool = false) {
    VStack {
        VStack {
            HStack {
                Rectangle().fill(.red).frame(width: 20, height: 10)
                Spacer()
                Rectangle().fill(.blue).frame(width: 10, height: 10)
            }.frame(width: on ? 60 : 90).background(#ccc)INNER
            HStack {
                Rectangle().fill(.green).frame(width: 20, height: 10)
                if on {
                    Rectangle()
                        .fill(.teal)
                        .frame(width: 30, height: 10)
                        .transition(.fade)
                }
            }.background(#ddd)INNER
            Rectangle().fill(.pink).frame(width: 15, height: 10)
        }.frame(width: on ? 200 : 100).background(#eee)OUTER
        Spacer()
    }PAGE
}"#;
    let glides = ".animation(.ease(1), for: .all)";
    for updates in [&ONCE[..], &INTERRUPTED] {
        for (outer, inner) in [("", ""), (glides, ""), ("", glides), (glides, glides)] {
            let page = body.replace("OUTER", outer).replace("INNER", inner).replace("PAGE", "");
            assert_moves_as_a_mirror(&format!("outer '{outer}' and inner '{inner}'"), &page, updates);
        }
        let page = body.replace("OUTER", "").replace("INNER", "").replace("PAGE", ".contentAnimation(.easeOut(1))");
        assert_moves_as_a_mirror("the page glides", &page, updates);
    }
}

fn assert_drawn_mirrored(what: &str, pair: &mut [View; 2], width: f64, now: f64) {
    let ids: Vec<u64> = pair[0].drawing().unwrap().entries().iter().map(|e| e.id).collect();
    for id in ids {
        let [l, r] = pair.each_mut().map(|view| {
            let xs = view.corners(id, now).unwrap().map(|c| c.0);
            (xs.iter().copied().fold(f64::INFINITY, f64::min), xs.iter().copied().fold(f64::NEG_INFINITY, f64::max))
        });
        let mirrored = (width - r.1, width - r.0);
        assert!(
            (l.0 - mirrored.0).abs() < 0.01 && (l.1 - mirrored.1).abs() < 0.01,
            "{what}, item {id} at {now}: {l:?}, but mirrored {mirrored:?}"
        );
    }
}

#[test]
fn a_scroll_across_moves_on_while_its_width_glides() {
    let body = r#"extern color blue, red

component Page(on: bool = false) {
    VStack {
        VStack {
            ScrollView(.horizontal) {
                HStack {
                    Rectangle().fill(.red).frame(width: 100, height: 10)
                    Rectangle().fill(.blue).frame(width: 400, height: 10)
                }
            }.frame(height: 10).id("s")OWN
        }.frame(width: on ? 200 : 100).background(#eee)AROUND
        Spacer()
    }
}"#;
    let glides = ".animation(.ease(1), for: .all)";
    for (around, own) in [("", ""), (glides, ""), ("", glides), (glides, glides)] {
        let source = body.replace("AROUND", around).replace("OWN", own);
        let what = format!("around '{around}' and own '{own}'");
        let mut pair = [false, true].map(|right_to_left| opened_at(&source, 300.0, 200.0, right_to_left));
        for (at, on, to) in [(1.0, true, 0.0), (1.2, true, 40.0), (1.4, true, 90.0), (1.6, false, 120.0)] {
            for (view, sign) in pair.iter_mut().zip([1.0, -1.0]) {
                view.set(view.slot("on").unwrap(), on.into());
                let id = view.items().id(scroll_of(view));
                view.scrolled(id, sign * to, sign * to);
                view.update(at);
            }
            for step in 0..4 {
                assert_drawn_mirrored(&what, &mut pair, 300.0, at + 0.05 * f64::from(step));
            }
        }
        assert_drawn_mirrored(&what, &mut pair, 300.0, 9.0);
    }
}

#[test]
fn a_held_row_stays_under_the_pointer_while_its_list_widens() {
    use loom_page::pointer::{DOWN, MOVE, UP};
    let body = r#"component Page(on: bool = false) {
    state rows = range(4)

    VStack {
        VStack {
            for r in rows {
                Text("row \(r)").frame(width: 80, height: 40)
            }
            .onMove { e =>
                rows.move(
                    from: rows.findIndex(item => item == e.key),
                    before: e.before == nil
                        ? rows.count()
                        : rows.findIndex(item => item == e.before)
                )
            }
        }.frame(width: on ? 200 : 100).background(#eee)OWN
        Spacer()
    }
}"#;
    for (own, [early, late]) in [("", [50.0, 90.0]), (".animation(.ease(1), for: .all)", [36.0, 38.0])] {
        let source = body.replace("OWN", own);
        let what = format!("own '{own}'");
        let mut pair = [false, true].map(|right_to_left| opened_at(&source, 300.0, 200.0, right_to_left));
        for (at, on, action, x, y) in [
            (1.0, false, DOWN, 30.0, 20.0),
            (1.1, false, MOVE, 30.0, 32.0),
            (1.2, true, MOVE, 60.0, early),
            (1.5, true, MOVE, 70.0, late),
            (2.5, true, MOVE, 40.0, 90.0),
            (2.9, true, UP, 40.0, 90.0),
        ] {
            for (view, right_to_left) in pair.iter_mut().zip([false, true]) {
                view.set(view.slot("on").unwrap(), on.into());
                press(view, action, (if right_to_left { 300.0 - x } else { x }, y), at);
            }
            for step in 0..3 {
                assert_drawn_mirrored(&what, &mut pair, 300.0, at + 0.1 * f64::from(step));
            }
        }
        assert_drawn_mirrored(&what, &mut pair, 300.0, 9.0);
        for view in &pair {
            assert_ne!(
                view.slots()[view.slot("rows").unwrap()],
                Value::list((0..4).map(Value::Int).collect::<Vec<_>>())
            );
        }
    }
}

fn drop_a_row(what: &str, pair: &mut [View; 2]) {
    use loom_page::pointer::{DOWN, MOVE, UP};
    for (at, action, y) in [(1.0, DOWN, 20.0), (1.05, MOVE, 32.0), (1.1, MOVE, 70.0), (1.5, UP, 70.0)] {
        for (view, x) in pair.iter_mut().zip([30.0, 270.0]) {
            press(view, action, (x, y), at);
        }
        for step in 0..6 {
            assert_drawn_mirrored(what, pair, 300.0, at + 0.05 * f64::from(step));
        }
    }
    for view in pair.iter() {
        assert_eq!(view.slots()[view.slot("on").unwrap()], true.into());
    }
}

#[test]
fn a_row_dropped_as_its_list_changes_width_lands_where_its_mirror_does() {
    let body = r#"component Page {
    state on = false
    state rows = range(4)

    VStack {
        VStack {
            for r in rows {
                Text("row \(r)").frame(width: 80, height: 40)
            }.onMove { e =>
                rows.move(
                    from: rows.findIndex(item => item == e.key),
                    before: e.before == nil
                        ? rows.count()
                        : rows.findIndex(item => item == e.before)
                )
                on = true
            }
        }LIST
        Spacer()
    }
}"#;
    for list in [".frame(width: on ? 200 : 100)", ".frame(width: on ? 200 : 100).animation(.ease(1), for: .all)"] {
        let source = body.replace("LIST", list);
        let mut pair = [false, true].map(|right_to_left| opened_at(&source, 300.0, 200.0, right_to_left));
        drop_a_row(list, &mut pair);
    }
}

#[test]
fn a_row_that_is_narrower_once_dropped_lands_where_its_mirror_does() {
    let source = r#"
state on = false
state rows = range(4)
VStack(alignment: .leading, spacing: 0) {
    VStack(alignment: .leading, spacing: 0) {
        for r in rows key r { Text("row \(r)").frame(width: lifted ? 140 : 100, height: 40) }.onMove { rows.move(from: from, to: to); on = true }
    }
    Spacer()
}
"#;
    let mut pair = [false, true].map(|right_to_left| old_opened_at(source, 300.0, 200.0, right_to_left));
    drop_a_row("lifted", &mut pair);
}

#[test]
fn a_child_goes_on_from_where_it_is_when_its_gliding_container_turns() {
    let source = r#"extern color red

component Page(on: bool = false, turned: bool = false) {
    VStack {
        HStack {
            Rectangle()
                .fill(.red)
                .frame(width: 20, height: 10)
                .id("kid")
                .animation(.ease(1), for: .all)
            Spacer()
        }
        .frame(width: on ? 200 : 100, height: 20)
        .direction(turned ? .leftToRight : .rightToLeft)
        .animation(.ease(1), for: .all)
        Spacer()
    }
}"#;
    let mut view = opened_at(source, 300.0, 200.0, false);
    view.set(view.slot("on").unwrap(), true.into());
    view.update(1.0);
    let id = view.items().id(item(&view, "kid"));
    let left = |view: &mut View, now: f64| view.corners(id, now).unwrap()[0].0;
    let before = left(&mut view, 1.4);
    assert!(before > 81.0 && before < 179.0, "{before}");
    view.set(view.slot("turned").unwrap(), true.into());
    view.update(1.4);
    assert!((left(&mut view, 1.4) - before).abs() < 0.01, "{} and not {before}", left(&mut view, 1.4));
    let after = left(&mut view, 1.8);
    assert!(after > 0.0 && after < before, "{after}");
    assert_eq!(left(&mut view, 3.0), 0.0);
}

#[test]
fn an_offset_that_changes_mid_glide_is_told_with_the_glide_that_plays_on_it() {
    use loom_page::drawing::{CHANGE_ADDED, CHANGE_ANIMATIONS};
    use loom_page::motion::OFFSET;
    let source = r#"extern color blue, red

component Page(here: bool = false, on: bool = false, more: bool = false, far: bool = false) {
    VStack {
        HStack {
            if more { Rectangle().fill(.blue).frame(width: 30, height: 10) }
            if here {
                Rectangle()
                    .fill(.red)
                    .frame(width: 20, height: 10)
                    .offset(x: far ? 14 : 4)
                    .transition(.slide(.leading) + .fade, out: .fade)
                    .id("kid")
            }
            Spacer()
            if on { Rectangle().fill(.blue).frame(width: 6, height: 10) }
        }.frame(width: on ? 200 : 100)
        Spacer()
    }.contentAnimation(.easeOut(1))
}"#;
    let mut view = opened_at(source, 300.0, 200.0, true);
    let mut told = Vec::new();
    let mut ids = Vec::new();
    for (at, name) in [(1.0, "here"), (1.05, "on"), (1.1, "more"), (1.15, "far")] {
        view.set(view.slot(name).unwrap(), true.into());
        view.update(at);
        let (drawing, kid) = (view.drawing().unwrap(), item(&view, "kid"));
        let position = drawing.position(kid, view.items().id(kid)).unwrap();
        if drawing.changes().iter().any(|c| c.0 == position && c.1 & (CHANGE_ADDED | CHANGE_ANIMATIONS) != 0) {
            told = view.animations().runs(kid).to_vec();
        }
        ids.push(told.iter().find(|r| r.property == OFFSET).map(|r| r.id));
    }
    let glide = told.iter().find(|r| r.property == OFFSET).unwrap_or_else(|| panic!("{told:?}"));
    assert_eq!((glide.start, glide.to[0]), (1.05, -14.0));
    assert!(ids[2].is_some() && ids[2] != ids[3], "{ids:?}");
}

const READ: &str = r#"extern color red

component Page(a: bool = false, b: bool = false, other: int = 0) {
    VStack {
        Text("other \(other)").id("other")
        VStack {
            Rectangle().fill(.red).frame(width: 20, height: 10).id("still")
            Rectangle()
                .fill(.red)
                .frame(width: 20, height: 10)
                .margin(leading: a ? 30 : 0)
                .animation(.ease(1), for: .all)
                .id("with")
            Rectangle()
                .fill(.red)
                .frame(width: 20, height: 10)
                .offset(x: b ? 9 : 0)
                .animation(.ease(3), for: .all)
                .id("own")
        }.frame(width: a ? 200 : 100).animation(.ease(1), for: .all).id("glides")
    }.justify(.center)
}"#;

type Read = Vec<(u32, Vec<loom_page::motion::Running>)>;

fn read(view: &View) -> Read {
    let items = view.drawing().unwrap().entries().iter().map(|e| e.item);
    items.map(|i| (i, view.animations().runs(i).to_vec())).collect()
}

#[test]
fn the_animations_of_a_gliding_container_s_children_read_the_same_in_any_order() {
    for right_to_left in [false, true] {
        let [mut read_each_time, mut read_at_the_end] = [0, 1].map(|_| opened(READ, right_to_left));
        for (at, name) in [(1.0, "b"), (1.2, "a"), (1.5, "b"), (1.9, "a"), (2.0, "other")] {
            for view in [&mut read_each_time, &mut read_at_the_end] {
                let slot = view.slot(name).unwrap();
                let on = view.slots()[slot] == Value::Bool(true);
                view.set(slot, if name == "other" { Value::Int(1) } else { (!on).into() });
                view.update(at);
            }
            let forwards = read(&read_each_time);
            let items = read_each_time.drawing().unwrap().entries().iter().rev().map(|e| e.item);
            let backwards = items.map(|i| (i, read_each_time.animations().runs(i).to_vec()));
            let mut backwards: Read = backwards.collect();
            backwards.reverse();
            assert_eq!(forwards, backwards);
        }
        let last = read(&read_at_the_end);
        assert_eq!(read(&read_each_time), last);
        assert_eq!(last.iter().filter(|(_, runs)| !runs.is_empty()).count(), if right_to_left { 4 } else { 3 });
    }
}

#[test]
fn a_child_is_told_a_glide_once_and_keeps_its_id_until_the_next() {
    let mut view = opened(READ, true);
    view.set(view.slot("a").unwrap(), true.into());
    view.update(1.0);
    let children = ["still", "with", "own"].map(|id| item(&view, id));
    let told = |view: &View| {
        let drawing = view.drawing().unwrap();
        let place = |i: u32| drawing.entries().iter().position(|e| e.item == i).unwrap() as u32;
        let changes = drawing.changes().iter().filter(|c| c.1 & loom_page::drawing::CHANGE_ANIMATIONS != 0);
        let changed: Vec<u32> = changes.map(|c| c.0).collect();
        children.map(|i| changed.contains(&place(i)))
    };
    let ids = |view: &View| children.map(|i| view.animations().runs(i).iter().map(|r| r.id).collect::<Vec<_>>());
    assert_eq!(told(&view), [true; 3]);
    let first = ids(&view);
    assert!(first.iter().all(|ids| ids.len() == 1), "{first:?}");

    view.set(view.slot("other").unwrap(), 1.into());
    view.update(1.2);
    assert!(!view.drawing().unwrap().changes().is_empty());
    assert_eq!(told(&view), [false; 3]);
    assert_eq!(ids(&view), first);

    view.set(view.slot("b").unwrap(), true.into());
    view.update(1.3);
    assert_eq!(told(&view), [false, false, true]);
    assert_eq!(ids(&view)[..2], first[..2]);

    view.set(view.slot("a").unwrap(), false.into());
    view.update(1.4);
    assert_eq!(told(&view), [true; 3]);
    let second = ids(&view);
    assert!((0..3).all(|k| second[k].iter().any(|id| !first[k].contains(id))), "{first:?} and {second:?}");
}

#[test]
fn a_child_that_a_gliding_container_leaves_in_place_plays_nothing() {
    let source = r#"extern color red

component Page {
    state wide = false
    public func widen() { withAnimation(.ease(1)) { wide = true } }

    VStack {
        VStack(alignment: .trailing) {
            Rectangle().fill(.red).frame(width: 20, height: 10).id("child")
        }.frame(width: wide ? 200 : 100).id("glides")
        Rectangle().fill(.red).frame(width: 300, height: 10)
    }.justify(.center)
}"#;
    for (turned, leading, trailing) in [(false, 0, 1), (true, 1, 0)] {
        for (side, plays) in [(".leading", leading), (".trailing", trailing)] {
            let mut view = opened(&source.replace(".trailing", side), turned);
            view.send("widen", &[]);
            view.update(1.0);
            let runs = view.animations().runs(item(&view, "child"));
            assert_eq!((runs.len(), runs.is_empty()), (plays, plays == 0), "{side}: {:?}", runs.to_vec());
        }
    }
}

#[test]
fn a_view_without_an_offset_plays_none_when_it_gets_a_style() {
    let source = r#"component Page(a: bool = false) {
    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 40)
            .id("still")
            .animation(.ease(1), for: .all)
            .opacity(a ? 0.5 : 1)
    }.justify(.center)
}"#;
    for right_to_left in [false, true] {
        let mut view = opened(source, right_to_left);
        for (at, a) in [(1.0, true), (1.2, false)] {
            view.set(view.slot("a").unwrap(), a.into());
            view.update(at);
            let runs = view.animations().runs(item(&view, "still"));
            assert!(!runs.is_empty());
            assert!(runs.iter().all(|r| r.property == loom_page::motion::OPACITY), "{:?}", runs.to_vec());
        }
    }
}

#[test]
fn a_child_that_starts_to_move_halfway_through_a_glide_moves_as_a_mirror() {
    use loom_page::pointer::{DOWN, MOVE, UP};
    let body = r#"extern color blue, red

component Page(on: bool = false, more: bool = false) {
    state rows = range(3)

    VStack {
        VStack {
            KIDS
            for r in rows {
                Text("row \(r)").frame(width: 80, height: 40)
            }
            .onMove { e =>
                rows.move(
                    from: rows.findIndex(item => item == e.key),
                    before: e.before == nil
                        ? rows.count()
                        : rows.findIndex(item => item == e.before)
                )
            }
        }.frame(width: on ? 200 : 100).background(#eee).animation(.ease(1), for: .all)
        Spacer()
    }
}"#;
    let kids = [
        (
            "an offset",
            r#"Rectangle()
                .fill(.red)
                .frame(width: 20, height: 10)
                .offset(x: more ? 30 : 0)
                .animation(.ease(0.4), for: .all)"#,
        ),
        (
            "a slide",
            r#"if more {
                Rectangle()
                    .fill(.red)
                    .frame(width: 20, height: 10)
                    .transition(.slide(.leading) + .fade, out: .fade)
            }"#,
        ),
        (
            "another place",
            r#"HStack {
                if more {
                    Rectangle()
                        .fill(.blue)
                        .frame(width: 30, height: 10)
                        .transition(.fade)
                }
                Rectangle().fill(.red).frame(width: 20, height: 10).animation(.ease(0.4), for: .all)
            }"#,
        ),
    ];
    for (what, kid) in kids {
        let source = body.replace("KIDS", kid);
        let mut pair = [false, true].map(|right_to_left| opened_at(&source, 300.0, 200.0, right_to_left));
        for (at, on, more) in [(1.0, true, false), (1.3, true, true), (1.5, false, true), (1.6, false, false)] {
            for view in &mut pair {
                view.set(view.slot("on").unwrap(), on.into());
                view.set(view.slot("more").unwrap(), more.into());
                view.update(at);
            }
            for step in 0..4 {
                assert_drawn_mirrored(what, &mut pair, 300.0, at + 0.03 * f64::from(step));
            }
        }
        assert_drawn_mirrored(what, &mut pair, 300.0, 9.0);
    }
    let source = body.replace("KIDS", "");
    let mut pair = [false, true].map(|right_to_left| opened_at(&source, 300.0, 200.0, right_to_left));
    for (at, on, action, x, y) in [
        (1.0, true, MOVE, 30.0, 20.0),
        (1.2, true, DOWN, 30.0, 20.0),
        (1.3, true, MOVE, 30.0, 34.0),
        (1.4, false, MOVE, 45.0, 60.0),
        (1.6, true, MOVE, 40.0, 90.0),
        (1.8, true, UP, 40.0, 90.0),
    ] {
        for (view, right_to_left) in pair.iter_mut().zip([false, true]) {
            view.set(view.slot("on").unwrap(), on.into());
            press(view, action, (if right_to_left { 300.0 - x } else { x }, y), at);
        }
        for step in 0..4 {
            assert_drawn_mirrored("a drag", &mut pair, 300.0, at + 0.05 * f64::from(step));
        }
        let held = pair[0].layout().unwrap();
        let lifted = pair[0].drawing().unwrap().entries().iter().any(|e| held.lift(e.item).is_some());
        assert_eq!(lifted, (1.3..1.8).contains(&at), "{at}");
    }
    assert_drawn_mirrored("a drag", &mut pair, 300.0, 9.0);
}

const STRIP: &str = r#"extern color blue, red

component Page {
    state seen = 0.0
    public func jump() { scroll.to("s", offset: 0.0) }

    ScrollView(.horizontal, offset: $seen) {
        HStack {
            Rectangle().fill(.red).frame(width: 100, height: 10).id("first")
            Rectangle().fill(.blue).frame(width: 200, height: 10)
        }
    }.frame(width: 100, height: 10).id("s")
}"#;

fn scroll_of(view: &View) -> u32 {
    item(view, "s")
}

#[test]
fn a_horizontal_scroll_starts_at_its_trailing_edge() {
    let ltr = opened_at(STRIP, 100.0, 10.0, false);
    let rtl = opened_at(STRIP, 100.0, 10.0, true);
    let (l, r) = (ltr.layout().unwrap(), rtl.layout().unwrap());
    let (ls, rs) = (scroll_of(&ltr), scroll_of(&rtl));
    assert_eq!((l.extent(ls).unwrap().min, l.extent(ls).unwrap().max), (0.0, 200.0));
    assert_eq!((r.extent(rs).unwrap().min, r.extent(rs).unwrap().max), (-200.0, 0.0));
    assert_eq!(r.position(rs), Some(0.0));
    assert_eq!(left(&rtl, "first"), 0.0);
    assert_eq!(left(&ltr, "first"), 0.0);
}

#[test]
fn a_horizontal_scroll_tells_the_page_how_far_it_is_from_its_start() {
    let mut rtl = opened_at(STRIP, 100.0, 10.0, true);
    let id = rtl.items().id(scroll_of(&rtl));
    assert!(rtl.scrolled(id, -50.0, -50.0));
    rtl.update(1.0);
    assert_eq!(rtl.slots()[rtl.slot("seen").unwrap()].as_double(), Some(50.0));
    assert_eq!(rtl.layout().unwrap().position(scroll_of(&rtl)), Some(-50.0));
}

#[test]
fn a_horizontal_scroll_at_its_start_is_at_zero_without_a_sign() {
    let mut rtl = opened_at(STRIP, 100.0, 10.0, true);
    let id = rtl.items().id(scroll_of(&rtl));
    assert!(rtl.scrolled(id, -50.0, -50.0));
    rtl.update(1.0);
    assert!(rtl.scrolled(id, 0.0, 0.0));
    rtl.update(2.0);
    let seen = rtl.slots()[rtl.slot("seen").unwrap()].as_double().unwrap();
    let (layout, scroll) = (rtl.layout().unwrap(), scroll_of(&rtl));
    for at in [layout.position(scroll).unwrap(), layout.target(scroll).unwrap()] {
        assert!(at == 0.0 && at.is_sign_positive(), "{at}");
    }
    assert!(rtl.scrolled(id, -50.0, -50.0));
    rtl.update(3.0);
    rtl.send("jump", &[]);
    rtl.update(4.0);
    let told = std::iter::from_fn(|| rtl.next_event()).find_map(|e| match e {
        loom_page::view::Event::Scroll { to, .. } => Some(to),
        _ => None,
    });
    let (layout, scroll) = (rtl.layout().unwrap(), scroll_of(&rtl));
    let extent = layout.extent(scroll).unwrap();
    assert_eq!(extent.min, -200.0);
    for at in [seen, extent.max, told.unwrap()] {
        assert!(at == 0.0 && at.is_sign_positive(), "{at}");
    }
}

#[test]
fn a_horizontal_list_from_right_to_left_lays_out_its_first_rows_at_the_right_edge() {
    let source = r#"type Item {
    id: int
}

component Page(items: [Item] = []) {
    ScrollView(.horizontal) {
        List(.horizontal, spacing: 4) {
            for item in items key item.id {
                Rectangle().fill(#369).frame(width: 60).fillHeight().id("cell-\(item.id)")
            }
        }
    }.frame(width: 400, height: 80).id("strip")
}"#;
    let mut view = opened_at(source, 400.0, 80.0, true);
    let rows: Vec<Value> =
        (0..10_000).map(|i| Value::Record(Record::from_pairs(vec![("id".into(), Value::Int(i))]))).collect();
    view.set(view.slot("items").unwrap(), Value::list(rows));
    view.update(1.0);
    assert_eq!(left(&view, "cell-0"), 340.0);
    assert_eq!(left(&view, "cell-1"), 276.0);
    let drawn = view.drawing().unwrap().entries().len();
    assert!(drawn < 60, "{drawn}");
    let strip = item(&view, "strip");
    let extent = view.layout().unwrap().extent(strip).unwrap();
    assert!(extent.min < -500_000.0 && extent.max == 0.0, "{extent:?}");
    let id = view.items().id(strip);
    view.scrolled(id, -3000.0, -3000.0);
    view.update(2.0);
    let at = left(&view, "cell-47");
    assert!((0.0..400.0).contains(&(at + 3000.0)), "{at}");
    let shown = |view: &View, id: &str| {
        let items = view.items();
        view.drawing()
            .unwrap()
            .entries()
            .iter()
            .any(|e| items.value_of(view.document(), e.item, PropKey::Id).is_some_and(|v| v.as_str() == Some(id)))
    };
    assert!(!shown(&view, "cell-0"));
    assert!(shown(&view, "cell-50"));
}

#[test]
fn a_pager_puts_its_first_page_on_the_right_and_pages_to_the_left() {
    let source = r#"component Page {
    state page = 0

    Pager($page) {
        Text("one").id("one")
        Text("two").id("two")
        Text("three").id("three")
    }.frame(width: 200, height: 100).id("s")
}"#;
    let mut view = opened_at(source, 200.0, 100.0, true);
    assert_eq!([left(&view, "one"), left(&view, "two"), left(&view, "three")], [0.0, -200.0, -400.0]);
    let extent = view.layout().unwrap().extent(scroll_of(&view)).unwrap();
    assert_eq!((extent.min, extent.max), (-400.0, 0.0));
    while view.next_event().is_some() {}
    view.set(view.slot("page").unwrap(), 1.into());
    view.update(1.0);
    let mut to = None;
    while let Some(event) = view.next_event() {
        if let loom_page::view::Event::Scroll { to: at, .. } = event {
            to = Some(at);
        }
    }
    assert_eq!(to, Some(-200.0));
    let id = view.items().id(scroll_of(&view));
    view.scrolled(id, -400.0, -400.0);
    view.update(2.0);
    assert_eq!(view.slots()[view.slot("page").unwrap()].as_int(), Some(2));
}

#[test]
fn a_left_to_right_list_in_a_right_to_left_scroll_starts_with_its_last_rows() {
    let source = r#"type Item {
    id: int
}

component Page(items: [Item] = []) {
    ScrollView(.horizontal) {
        List(.horizontal, spacing: 4) {
            for item in items key item.id {
                Rectangle().fill(#369).frame(width: 60).fillHeight().id("cell-\(item.id)")
            }
        }.direction(.leftToRight)
    }.frame(width: 400, height: 80).id("strip")
}"#;
    let mut view = opened_at(source, 400.0, 80.0, true);
    let rows: Vec<Value> =
        (0..10_000).map(|i| Value::Record(Record::from_pairs(vec![("id".into(), Value::Int(i))]))).collect();
    view.set(view.slot("items").unwrap(), Value::list(rows));
    for now in 1..4 {
        view.update(now as f64);
    }
    let drawn = view.drawing().unwrap().entries().len();
    assert!(drawn < 60, "{drawn}");
    assert_eq!(left(&view, "cell-9999"), 340.0);
    assert_eq!(left(&view, "cell-9998"), 276.0);
}

fn press(view: &mut View, action: u32, at: (f64, f64), now: f64) {
    use loom_page::pointer::{LEFT, MOUSE, Pointer};
    let p = Pointer { action, kind: MOUSE, button: LEFT, clicks: 1, x: at.0, y: at.1, time: now, ..Pointer::default() };
    view.pointer(&p);
    view.update(now);
}

const REORDERED: &str = r#"component Page {
    state rows = range(30)
    state few = range(4)

    VStack(alignment: .center) {
        ScrollView {
            VStack(spacing: 4) {
                for r in rows {
                    Text("row \(r)").frame(width: 200 + r % 3 * 10, height: 40)
                }
                .onMove { e =>
                    rows.move(
                        from: rows.findIndex(item => item == e.key),
                        before: e.before == nil
                            ? rows.count()
                            : rows.findIndex(item => item == e.before)
                    )
                }
            }.padding(top: 8, bottom: 8, leading: 16, trailing: 4)
        }.frame(height: 200)
        VStack {
            for r in few {
                Text("few \(r)").frame(width: 120, height: 40)
            }
            .onMove { e =>
                few.move(
                    from: few.findIndex(item => item == e.key),
                    before: e.before == nil ? few.count() : few.findIndex(item => item == e.before)
                )
            }
        }.justify(.center).frame(width: 330, height: 160).padding(leading: 30)
    }.justify(.center)
}"#;

#[test]
fn a_dragged_row_is_held_where_its_mirror_is() {
    use loom_page::pointer::{DOWN, MOVE, UP};
    let held = |view: &View| {
        let layout = view.layout().unwrap();
        let mut rows = view.drawing().unwrap().entries().iter().filter_map(|e| Some((e.item, layout.lift(e.item)?)));
        let (item, lift) = rows.next().unwrap();
        assert!(rows.next().is_none());
        (lift.scroll, lift.x, lift.y, layout.exact_frame(item).width)
    };
    let order = |view: &View| ["rows", "few"].map(|name| view.slots()[view.slot(name).unwrap()].clone());
    let dragged = |right_to_left: bool, (x, from, to): (f64, f64, f64)| {
        let mut view = opened_at(REORDERED, 330.0, 360.0, right_to_left);
        let before = order(&view);
        let at = |y: f64| (if right_to_left { 330.0 - x } else { x }, y);
        press(&mut view, DOWN, at(from), 1.0);
        press(&mut view, MOVE, at(from + 12.0 * (to - from).signum()), 1.1);
        view.update(1.2);
        let first = held(&view);
        press(&mut view, MOVE, at(to), 1.3);
        view.update(3.0);
        let last = held(&view);
        press(&mut view, UP, at(to), 3.1);
        assert_ne!(order(&view), before);
        ([first, last], order(&view))
    };
    for way in
        [(40.0, 72.0, 132.0), (180.0, 116.0, 10.0), (40.0, 72.0, 195.0), (60.0, 220.0, 300.0), (60.0, 340.0, 250.0)]
    {
        let ((plain, moved), (turned, mirrored)) = (dragged(false, way), dragged(true, way));
        let mirror = plain.map(|(scroll, x, y, width)| (scroll, 330.0 - x - width, y, width));
        assert_eq!(turned, mirror, "{way:?}");
        assert_eq!(moved, mirrored, "{way:?}");
    }
}

#[test]
fn drags_taps_and_presses_report_logical_points() {
    use loom_page::pointer::{DOWN, MOVE, UP};
    let source = r#"extern color red

component Page {
    state moved = 0.0
    state grab = 0.0
    state tapped = 0.0
    state pressed = 0.0

    VStack {
        Rectangle()
            .fill(.red)
            .frame(width: 100, height: 60)
            .onDrag { e => moved = e.dx; grab = e.x }
            .id("pad")
        Rectangle()
            .fill(.red)
            .frame(width: 100, height: 60)
            .onTap { e => tapped = e.x }
            .onPress { e => pressed = e.x }
            .id("tap")
    }
}"#;
    let read = |view: &View, name: &str| view.slots()[view.slot(name).unwrap()].as_double().unwrap();
    for right_to_left in [false, true] {
        let mut view = opened_at(source, 100.0, 120.0, right_to_left);
        press(&mut view, DOWN, (10.0, 30.0), 1.0);
        press(&mut view, MOVE, (30.0, 30.0), 1.1);
        press(&mut view, UP, (30.0, 30.0), 1.2);
        assert_eq!(read(&view, "moved"), if right_to_left { -20.0 } else { 20.0 });
        assert_eq!(read(&view, "grab"), if right_to_left { 90.0 } else { 10.0 });
        press(&mut view, DOWN, (25.0, 90.0), 2.0);
        assert_eq!(read(&view, "pressed"), if right_to_left { 75.0 } else { 25.0 });
        press(&mut view, UP, (25.0, 90.0), 2.1);
        assert_eq!(read(&view, "tapped"), if right_to_left { 75.0 } else { 25.0 });
    }
}

fn text_of(view: &View, text: &str) -> (Text, u32) {
    let drawing = view.drawing().unwrap();
    let look = drawing.look_of(text_item(view, text)).unwrap();
    match &look.content {
        Content::Text(t) => (t.clone(), look.flags),
        _ => unreachable!(),
    }
}

#[test]
fn texts_and_items_tell_the_app_their_direction() {
    let source = r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        Text("plain")
        Text("told").direction(.leftToRight)
        Text("natural").textAlign(.natural)
    }.justify(.center)
}"#;
    for right_to_left in [false, true] {
        let view = opened(source, right_to_left);
        let (plain, flags) = text_of(&view, "plain");
        assert_eq!(plain.right_to_left, right_to_left);
        assert_eq!(flags & IS_RIGHT_TO_LEFT != 0, right_to_left);
        let (told, flags) = text_of(&view, "told");
        assert!(!told.right_to_left && flags & IS_RIGHT_TO_LEFT == 0);
        assert_eq!(plain.align, Align::Start);
        assert_eq!(text_of(&view, "natural").0.align, Align::Natural);
    }
}

#[test]
fn a_text_that_changes_direction_is_measured_again() {
    let mut view = opened(
        r#"component Page {
    Text("words")
}"#,
        false,
    );
    let before = text_of(&view, "words").0.layout;
    view.set_theme(theme(true));
    view.update(1.0);
    let (after, flags) = text_of(&view, "words");
    assert!(after.right_to_left && flags & IS_RIGHT_TO_LEFT != 0);
    assert_ne!(after.layout, before);
}

const FLIPPED: &str = r#"
state tapped = ""
VStack(alignment: .leading, spacing: 0) {
    HStack(spacing: 0) {
        Rect().fill("red").frame(width: 20, height: 40).onTap { tapped = "narrow" }.id("narrow")
        Rect().fill("blue").frame(width: 40, height: 40).onTap { tapped = "wide" }.id("wide")
    }.flipsForRightToLeft().id("row")
    Image("arrow").frame(width: 16, height: 16).flipsForRightToLeft().id("arrow")
    Image("logo").frame(width: 16, height: 16).flipsForRightToLeft(false).id("logo")
}
"#;

#[test]
fn a_mirrored_picture_mirrors_only_from_right_to_left() {
    let source = r#"extern image arrow, logo

component Page {
    VStack {
        Image(.arrow).frame(width: 16, height: 16).mirrored().id("arrow")
        Image(.logo).frame(width: 16, height: 16).id("logo")
    }
}"#;
    let view = opened_at(source, 60.0, 100.0, false);
    assert!(view.drawing().unwrap().look_of(item(&view, "arrow")).unwrap().style.is_none());
    let view = opened_at(source, 60.0, 100.0, true);
    assert!(style(&view, "arrow").mirrored && !style(&view, "logo").mirrored);
}

#[test]
fn flipped_items_mirror_only_from_right_to_left() {
    let view = old_opened_at(FLIPPED, 60.0, 100.0, false);
    assert!(
        !style(&view, "row").mirrored && view.drawing().unwrap().look_of(item(&view, "arrow")).unwrap().style.is_none()
    );
    let view = old_opened_at(FLIPPED, 60.0, 100.0, true);
    assert!(style(&view, "row").mirrored && style(&view, "arrow").mirrored && !style(&view, "logo").mirrored);
}

#[test]
fn a_press_reaches_what_a_flipped_item_draws_there() {
    use loom_page::pointer::{DOWN, UP};
    let mut view = old_opened_at(FLIPPED, 60.0, 100.0, true);
    assert_eq!(left(&view, "narrow"), 40.0, "laid out from the right");
    let id = view.items().id(item(&view, "narrow"));
    let corners = view.corners(id, f64::INFINITY).unwrap();
    let xs = corners.map(|c| c.0);
    assert_eq!((xs.iter().cloned().fold(f64::INFINITY, f64::min), xs.iter().cloned().fold(0.0, f64::max)), (0.0, 20.0));
    press(&mut view, DOWN, (5.0, 20.0), 1.0);
    press(&mut view, UP, (5.0, 20.0), 1.1);
    assert_eq!(view.slots()[view.slot("tapped").unwrap()].as_str(), Some("narrow"));
    press(&mut view, DOWN, (55.0, 20.0), 2.0);
    press(&mut view, UP, (55.0, 20.0), 2.1);
    assert_eq!(view.slots()[view.slot("tapped").unwrap()].as_str(), Some("wide"));
}

#[test]
fn an_item_reports_logical_points_also_from_outside_and_from_a_child() {
    let source = r#"component Page {
    state held = 0.0
    state opened = 0.0

    VStack {
        HStack {
            Button("a").onTap { }.frame(width: 20, height: 40)
            Spacer()
        }
        .frame(width: 100, height: 40)
        .onPinch { e => held = e.x }
        .onMenu { e => opened = e.x }
        Spacer()
    }
}"#;
    for right_to_left in [false, true] {
        let across = |x: f64| if right_to_left { 300.0 - x } else { x };
        assert_logical_points(&mut opened_at(source, 300.0, 100.0, right_to_left), across);
    }
}

#[test]
fn a_flipped_item_reports_logical_points_also_from_outside_and_from_a_child() {
    let source = r#"
state held = 0.0
state opened = 0.0
VStack(spacing: 0, alignment: .leading) {
    HStack(spacing: 0) {
        Button("a") { }.frame(width: 20, height: 40)
        Spacer()
    }.frame(width: 100, height: 40).flipsForRightToLeft().onMagnify { held = x }.onMenu { opened = x }
    Spacer()
}
"#;
    assert_logical_points(&mut old_opened_at(source, 300.0, 100.0, true), |x| 200.0 + x);
}

fn assert_logical_points(view: &mut View, across: impl Fn(f64) -> f64) {
    use loom_page::keys::Key;
    use loom_page::pointer::{MAGNIFY, PHASE_BEGAN, PHASE_CHANGED, Pointer};
    let read = |view: &View, name: &str| view.slots()[view.slot(name).unwrap()].as_double().unwrap();
    for (phase, x) in [(PHASE_BEGAN, 10.0), (PHASE_CHANGED, 90.0), (PHASE_CHANGED, 105.0), (PHASE_CHANGED, -5.0)] {
        view.pointer(&Pointer { action: MAGNIFY, x: across(x), y: 20.0, amount: 0.1, phase, ..Pointer::default() });
        view.update(1.0);
        assert_eq!(read(view, "held"), x);
    }
    for name in ["tab", "menu"] {
        view.key(&Key { name, modifiers: 0, field: 0, down: true, repeats: false, sends: false }).unwrap();
        view.update(2.0);
    }
    assert_eq!(read(view, "opened"), 10.0);
}

#[test]
fn only_an_image_is_mirrored() {
    for view in [r#"Text("Next")"#, r#"TextField($name, placeholder: "Name")"#, r#"HStack { Text("Next") }"#] {
        let source = format!("component Page {{ state name = \"\" {view}.mirrored() }}");
        let error = next::compile(&source, &OPTIONS).err().unwrap_or_else(|| panic!("{view} compiled"));
        assert!(error.message.contains(".mirrored` doesn't go on"), "{error:?}");
    }
    assert!(next::compile("extern image arrow component Page { Image(.arrow).mirrored() }", &OPTIONS).is_ok());
}

#[test]
fn glyphs_never_flip() {
    for view in [r#"Text("Next")"#, r#"TextField("Name", text: $name)"#, r#"SearchField("Find", text: $name)"#] {
        let error = old_compiled(&format!("state name = \"\"\n{view}.flipsForRightToLeft()"));
        let error = error.err().unwrap_or_else(|| panic!("{view} compiled"));
        assert!(format!("{error:?}").contains("never mirror"), "{error:?}");
    }
    assert!(old_compiled("Image(\"arrow\").flipsForRightToLeft()").is_ok());
}

fn text_of_id(view: &View, id: &str) -> String {
    match &view.drawing().unwrap().look_of(item(view, id)).unwrap().content {
        Content::Text(t) => t.runs.iter().map(|r| &*r.text).collect(),
        _ => unreachable!(),
    }
}

#[test]
fn pages_read_the_direction_as_env_rtl() {
    let source = r#"component Page {
    VStack(spacing: 8, alignment: .center) { Text(env.rightToLeft ? "right" : "left").id("t") }
        .justify(.center)
}"#;
    assert_eq!(text_of_id(&opened(source, false), "t"), "left");
    let mut view = opened(source, true);
    assert_eq!(text_of_id(&view, "t"), "right");
    view.set_theme(theme(false));
    view.update(1.0);
    assert_eq!(text_of_id(&view, "t"), "left", "it follows the direction");
    let slot = view.slot("env.rtl").unwrap();
    assert_eq!(view.document().state[slot].initial, Value::Bool(false));
}

#[test]
fn a_string_reads_env_rtl_too() {
    let source = r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        Text("go \(env.rightToLeft ? "left" : "right"), \("\(env.rightToLeft)")").id("t")
    }.justify(.center)
}"#;
    let mut view = opened(source, true);
    assert_eq!(text_of_id(&view, "t"), "go left, true");
    view.set_theme(theme(false));
    view.update(1.0);
    assert_eq!(text_of_id(&view, "t"), "go right, false");
}

#[test]
fn only_a_page_that_reads_env_rtl_has_it() {
    let view = opened(
        r#"component Page {
    Text("plain")
}"#,
        true,
    );
    assert!(view.slot("env.rtl").is_none());
    let view = opened(
        r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        Text(env.rightToLeft ? "a" : "b")
        Text(env.rightToLeft ? "c" : "d")
    }.justify(.center)
}"#,
        true,
    );
    assert_eq!(view.document().state.iter().filter(|s| &*s.name == "env.rtl").count(), 1);
}

#[test]
fn other_env_fields_are_unknown_names() {
    let source = r#"component Page { Text(env.reduceMotion ? "a" : "b") }"#;
    let error = next::compile(source, &OPTIONS).err().expect("env.reduceMotion compiled");
    assert!(format!("{error:?}").contains("env"), "{error:?}");
}

#[test]
fn the_app_never_sees_env_rtl_in_a_contract() {
    let source = r#"component Page(n: int = 0) { Text(env.rightToLeft ? "a" : "b") }"#;
    let found = next::contract(source, &OPTIONS).unwrap();
    assert_eq!(found.parameters.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["n"]);
    let written = found.json();
    assert!(!written.contains("rtl") && !written.contains("rightToLeft"), "{written}");
}

#[test]
fn an_old_page_reads_env_rtl_and_no_other_field() {
    let source =
        r#"VStack { Text("go \(env.rtl ? "left" : "right"), \(env.rtl)").id("t"); Text(env.rtl ? "a" : "b") }"#;
    let mut view = old_opened_at(source, 300.0, 400.0, true);
    assert_eq!(text_of_id(&view, "t"), "go left, true");
    view.set_theme(theme(false));
    view.update(1.0);
    assert_eq!(text_of_id(&view, "t"), "go right, false");
    assert_eq!(view.document().state.iter().filter(|s| &*s.name == "env.rtl").count(), 1);
    let plain = old_compiled("Text(\"plain\")").unwrap();
    assert!(plain.state.iter().all(|s| &*s.name != "env.rtl"));
    let error = old_compiled(r#"Text(env.reduceMotion ? "a" : "b")"#).expect_err("env.reduceMotion compiled");
    assert!(format!("{error:?}").contains("env"), "{error:?}");
    let libraries = Libraries::standard();
    let found =
        loom_compiler::contract("state n = 0\nText(env.rtl ? \"a\" : \"b\")", &old_options(&libraries)).unwrap();
    assert_eq!(found.states.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["n"]);
}
