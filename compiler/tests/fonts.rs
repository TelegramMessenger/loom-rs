use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::Value;
use loom_page::drawing::Content;
use loom_page::look::{ITALIC, MONOSPACED, Theme};
use loom_page::view::{Logic, View};

fn opened(source: &str) -> View {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(source, &options).map_err(|e| e.message).unwrap().document;
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.set_theme(Theme::default());
    view.resize(200.0, 100.0, 1.0);
    view.update(0.0);
    view
}

fn flags(view: &View) -> Vec<u32> {
    let drawing = view.drawing().unwrap();
    let texts = drawing.entries().iter().filter_map(|e| match &drawing.look(e).content {
        Content::Text(text) => Some(text),
        _ => None,
    });
    texts.flat_map(|t| t.runs.iter().map(|r| r.font.flags)).collect()
}

#[test]
fn italic_reaches_the_texts_inside() {
    let view = opened(
        r#"VStack {
    Text("a")
    Text("b").italic()
    Text("c").italic().monospaced()
    HStack { Text("d"); Text("e").italic(false) }.italic()
    Text { Span("f"); Span("g").italic(false) }.italic()
}"#,
    );
    assert_eq!(flags(&view), [0, ITALIC, ITALIC | MONOSPACED, ITALIC, 0, ITALIC, 0]);
}

#[test]
fn a_state_turns_italic_on() {
    let mut view = opened("state on = false\nText(\"a\").italic(on)");
    assert_eq!(flags(&view), [0]);
    view.set(0, Value::Bool(true));
    view.update(1.0);
    assert_eq!(flags(&view), [ITALIC]);
}
