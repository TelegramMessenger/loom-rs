use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::PropKey;
use loom_page::drawing::Content;
use loom_page::look::{Font, NamedFont, Theme};
use loom_page::view::{Logic, View};

fn theme(right_to_left: bool) -> Theme {
    let body = Font { family: "".into(), size: 16.0, weight: 400, flags: 0 };
    let mut theme = Theme { right_to_left, ..Theme::default() };
    theme.fonts.insert("body".into(), NamedFont { font: body, line_height: 0.0 });
    theme
}

fn opened(source: &str, right_to_left: bool) -> View {
    opened_at(source, 300.0, 400.0, right_to_left)
}

fn opened_at(source: &str, width: f64, height: f64, right_to_left: bool) -> View {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(source, &options).unwrap().document;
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

const NESTED: &str = r#"
state turned = false

VStack {
    Text("page")
    HStack {
        Text("kept")
        VStack { Text("again") }.layoutDirection(.rightToLeft)
    }
    .layoutDirection(turned ? .rightToLeft : .leftToRight)
}
"#;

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

const ROW: &str = r#"
VStack(alignment: .leading, spacing: 0) {
    HStack(spacing: 4) {
        Rect().fill("red").frame(width: 20, height: 10).id("a")
        Rect().fill("blue").frame(width: 30, height: 10).id("b")
    }.padding(leading: 6).id("row")
    Rect().fill("green").frame(width: 10, height: 10).margin(leading: 3).id("m")
    Spacer()
}
"#;

#[test]
fn stacks_padding_and_margins_run_from_the_trailing_edge() {
    let ltr = opened_at(ROW, 100.0, 60.0, false);
    assert_eq!([left(&ltr, "a"), left(&ltr, "b"), left(&ltr, "m")], [6.0, 30.0, 3.0]);
    let rtl = opened_at(ROW, 100.0, 60.0, true);
    assert_eq!([left(&rtl, "a"), left(&rtl, "b"), left(&rtl, "m")], [74.0, 40.0, 87.0]);
}

#[test]
fn a_left_to_right_subtree_keeps_its_order() {
    let source = r#"
VStack(alignment: .leading, spacing: 0) {
    HStack(spacing: 0) {
        Rect().fill("red").frame(width: 20, height: 10).id("a")
        Rect().fill("blue").frame(width: 30, height: 10).id("b")
    }.layoutDirection(.leftToRight)
    Spacer()
}
"#;
    let rtl = opened_at(source, 100.0, 60.0, true);
    assert_eq!([left(&rtl, "a"), left(&rtl, "b")], [50.0, 70.0]);
}

#[test]
fn alignment_and_overlays_flip() {
    let source = r#"
ZStack(alignment: .leading) {
    Rect().fill("red").frame(width: 20, height: 10).id("lead")
    Rect().fill("blue").frame(width: 10, height: 10).alignSelf(.trailing).id("trail")
}.frame(width: 100, height: 60)
"#;
    let ltr = opened_at(source, 100.0, 60.0, false);
    assert_eq!([left(&ltr, "lead"), left(&ltr, "trail")], [0.0, 90.0]);
    let rtl = opened_at(source, 100.0, 60.0, true);
    assert_eq!([left(&rtl, "lead"), left(&rtl, "trail")], [80.0, 0.0]);
}

#[test]
fn a_padded_leaf_keeps_its_inset_on_the_leading_side() {
    let source = r#"
VStack(alignment: .leading, spacing: 0) {
    HStack(spacing: 0) {
        Text("x").padding(trailing: 10).frame(width: 30, height: 4).id("d")
        Spacer()
    }
}
"#;
    let ltr = opened_at(source, 100.0, 60.0, false);
    let rtl = opened_at(source, 100.0, 60.0, true);
    assert_eq!(left(&rtl, "d"), 70.0);
    assert_eq!(ltr.layout().unwrap().text_box(item(&ltr, "d")).x, 0.0);
    assert_eq!(rtl.layout().unwrap().text_box(item(&rtl, "d")).x, 10.0);
}
