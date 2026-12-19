use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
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
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(source, &options).unwrap().document;
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.resize(300.0, 400.0, 1.0);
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
