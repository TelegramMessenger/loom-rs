use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile, next};
use loom_page::look::Theme;
use loom_page::motion::CORNERS;
use loom_page::view::{Logic, View};
use loom_page::{Document, Value};

mod older;

fn compiled(source: &str) -> Result<Document, String> {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).map(|c| c.document).map_err(|e| e.message)
}

fn old_compiled(source: &str) -> Result<Document, String> {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(source, &options).map(|c| c.document).map_err(|e| e.message)
}

fn opened(source: &str) -> View {
    shown(compiled(source).unwrap())
}

fn shown(document: Document) -> View {
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    let mut theme = Theme::default();
    for (name, color) in [("text", 0xff10_1010), ("separator", 0xffc0_c0c0), ("line", 0x4000_0000)] {
        theme.colors.insert(name.into(), color);
    }
    view.set_theme(theme);
    view.resize(200.0, 100.0, 1.0);
    view.update(0.0);
    view
}

fn backgrounds_inside(view: &View) -> Vec<bool> {
    let drawing = view.drawing().unwrap();
    let borders = drawing.entries().iter().filter_map(|e| drawing.look(e).style.as_ref()?.border.as_deref());
    borders.map(|b| b.background_inside).collect()
}

#[test]
fn a_border_says_where_the_background_stops() {
    let view = opened(
        "extern color line

component Page {
    VStack {
        Rectangle().border(.line)
        Rectangle().border(.line, background: .full)
        Rectangle().border(.line, background: .inner)
        Rectangle().border(.line, top: 1, background: .inner)
    }
}",
    );
    assert_eq!(backgrounds_inside(&view), [false, false, true, true]);
}

#[test]
fn a_state_can_choose_it() {
    let mut view = opened(
        "extern color line

component Page(inside: bool = false) {
    Rectangle().border(.line, background: inside ? .inner : .full)
}",
    );
    assert_eq!(backgrounds_inside(&view), [false]);
    view.set(0, Value::Bool(true));
    view.update(1.0);
    assert_eq!(backgrounds_inside(&view), [true]);
}

#[test]
fn a_wrong_word_is_an_error() {
    let message = compiled(
        "extern color line

component Page {
    Rectangle().border(.line, background: .middle)
}",
    )
    .unwrap_err();
    assert_eq!(message, "There is no BorderBackground `.middle`. There is `full` and `inner`");
    let message = old_compiled("Rect().border(.line, width: 1, background: .middle)").unwrap_err();
    assert_eq!(message, "a border's background is .inner or .outer");
}

#[test]
fn key_frames_of_a_size_keep_a_circle_round() {
    let source = "ZStack(alignment: .topLeading) {
            Circle().frame(width: 12, height: 12).keyframes(width: [4, 12, 20], height: [4, 12, 20], duration: 1)
            Circle().frame(width: 10, height: 10).keyframes(height: [10, 30], duration: 1)
            Rect().cornerRadius(2).frame(width: 10, height: 10).keyframes(width: [10, 30], duration: 1)
            Rect().cornerRadius(99).frame(width: 10, height: 10).keyframes(width: [10, 30], height: [10, 20], duration: 1)
        }";
    let view = shown(older::page("borders", source).unwrap());
    let corners: Vec<Vec<f64>> = view
        .drawing()
        .unwrap()
        .entries()
        .iter()
        .filter_map(|e| view.animations().tracks(e.item).iter().find(|t| t.property == CORNERS))
        .map(|t| t.keys.iter().map(|k| k.value[0]).collect())
        .collect();
    assert_eq!(corners, [vec![2.0, 6.0, 10.0], vec![5.0, 10.0]]);
}
