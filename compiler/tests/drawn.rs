use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::Value;
use loom_page::drawing::{Content, Look, Run};
use loom_page::look::Theme;
use loom_page::view::{Logic, View};

fn opened(source: &str) -> View {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    let mut theme = Theme::default();
    theme.colors.insert("text".into(), 0xff10_1010);
    view.set_theme(theme);
    view.resize(200.0, 100.0, 1.0);
    view.update(0.0);
    view
}

fn looks(view: &View) -> Vec<Look> {
    let drawing = view.drawing().unwrap();
    drawing.entries().iter().map(|e| drawing.look(e).clone()).collect()
}

#[test]
fn a_link_without_a_link_color_takes_the_text_s() {
    let view = opened("Text { Span(\"go\").link(\"https://telegram.org\") }");
    let colors: Vec<u32> = looks(&view)
        .iter()
        .filter_map(|l| match &l.content {
            Content::Text(t) => Some(t.runs.iter().map(|r| r.color).collect::<Vec<_>>()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(colors, [0xff10_1010]);
}

fn span(fields: &str) -> Run {
    let view = opened(&format!("Text(spans: [[\"text\": \"a\", {fields}]]).fontWeight(\"light\")"));
    let run = looks(&view).into_iter().find_map(|look| match look.content {
        Content::Text(text) => Some(text.runs[0].clone()),
        _ => None,
    });
    run.unwrap()
}

#[test]
fn a_span_is_read_by_its_new_names_too() {
    let plain = span("\"size\": 20");
    for (new, old) in [
        ("\"foreground\": \"#ff0000\"", "\"color\": \"#ff0000\""),
        ("\"strikethrough\": true", "\"strike\": true"),
        ("\"bold\": true", "\"weight\": \"bold\""),
        ("\"design\": \"monospaced\"", "\"mono\": true"),
        ("\"design\": \"rounded\"", "\"rounded\": true"),
        ("\"foreground\": \"#ff0000\", \"link\": \"a.b\"", "\"color\": \"#ff0000\", \"link\": \"a.b\""),
    ] {
        let (new_s, old_s) = (span(&format!("{new}, \"size\": 20")), span(&format!("{old}, \"size\": 20")));
        assert_eq!(new_s, old_s, "{new}");
        assert_ne!(new_s, plain, "{new}");
    }
}

#[test]
fn a_span_s_new_name_wins_unless_it_says_nothing() {
    for (both, one) in [
        ("\"foreground\": \"#ff0000\", \"color\": \"#00ff00\"", "\"color\": \"#ff0000\""),
        ("\"bold\": true, \"weight\": 900", "\"weight\": 700"),
        ("\"design\": \"rounded\", \"mono\": true", "\"rounded\": true"),
        ("\"design\": \"serif\", \"mono\": true", "\"mono\": false"),
        ("\"strikethrough\": true, \"strike\": false", "\"strike\": true"),
        ("\"foreground\": null, \"color\": \"#00ff00\"", "\"color\": \"#00ff00\""),
        ("\"bold\": false, \"weight\": 900", "\"weight\": 900"),
        ("\"bold\": false", "\"italic\": false"),
        ("\"design\": null, \"mono\": true", "\"mono\": true"),
        ("\"strikethrough\": false, \"strike\": true", "\"strike\": true"),
    ] {
        assert_eq!(span(both), span(one), "{both}");
    }
}

#[test]
fn path_data_that_cant_be_read_draws_nothing() {
    let view = opened(
        "VStack {\n    Path(\"M 0 0 L 10 x\").fill(.text).frame(width: 10, height: 10)\n    Path(\"\").fill(.text).frame(width: 10, height: 10)\n}",
    );
    let kinds: Vec<String> = looks(&view)
        .iter()
        .filter_map(|l| match &l.content {
            Content::Path(p) => Some(format!("path {}", p.shape.steps.len())),
            Content::None if l.style.as_ref().is_some_and(|s| s.background != 0) => Some("filled".into()),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, ["path 0", "filled"]);
}

#[test]
fn clear_is_a_color_with_any_opacity() {
    let view = opened("state o = 0.5\nText(color(.clear, o) ?? \"none\")");
    let texts: Vec<String> = looks(&view)
        .iter()
        .filter_map(|l| match &l.content {
            Content::Text(t) => Some(t.runs.iter().map(|r| r.text.to_string()).collect()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["#00000000"]);
}

#[test]
fn elastic_says_which_ends_bounce() {
    use loom_page::drawing::{SCROLL_BOUNCES_END, SCROLL_BOUNCES_START};
    let both = SCROLL_BOUNCES_START | SCROLL_BOUNCES_END;
    for (value, bounces) in [
        ("true", both),
        ("false", 0),
        ("\"none\"", 0),
        ("\"off\"", 0),
        ("\"\"", 0),
        ("\"false\"", 0),
        ("\"top\"", SCROLL_BOUNCES_START),
        ("\"bottom\"", SCROLL_BOUNCES_END),
        ("\"vertical\"", both),
    ] {
        let view = opened(&format!("ScrollView {{ Text(\"a\") }}.elastic({value})"));
        let flags = looks(&view).iter().find_map(|l| match &l.content {
            Content::Scroll(s) => Some(s.flags & both),
            _ => None,
        });
        assert_eq!(flags, Some(bounces), "{value}");
    }
}

#[test]
fn an_aspect_gives_a_shape_that_fills_the_width_its_height() {
    let view = opened(
        "VStack {\n    Rect().aspect(2)\n    Circle().fillWidth().aspect(4)\n    Rect().frame(height: 30).aspect(2)\n    Rect().aspect(2).frame(maxHeight: 400)\n    Rect().aspect(2).frame(maxHeight: 30)\n}",
    );
    let (items, layout) = (view.items(), view.layout().unwrap());
    let sizes: Vec<(f64, f64)> = items
        .children(items.root())
        .iter()
        .map(|&c| {
            let f = layout.exact_frame(c);
            (f.width, f.height)
        })
        .collect();
    assert_eq!(sizes, [(200.0, 100.0), (200.0, 50.0), (60.0, 30.0), (200.0, 100.0), (60.0, 30.0)]);
}

#[test]
fn a_scene_with_only_a_perspective_lays_its_views_out_as_a_zstack() {
    let view = opened(
        "Scene3D(perspective: 600) {\n    Rect().frame(width: 50, height: 40)\n    Rect().frame(width: 20, height: 20)\n}",
    );
    let (items, layout) = (view.items(), view.layout().unwrap());
    let frames: Vec<(f64, f64, f64, f64)> = items
        .children(items.root())
        .iter()
        .map(|&c| {
            let f = layout.exact_frame(c);
            (f.x, f.y, f.width, f.height)
        })
        .collect();
    assert_eq!(frames, [(75.0, 30.0, 50.0, 40.0), (90.0, 40.0, 20.0, 20.0)]);
}

#[test]
fn a_scene_with_nothing_in_it_has_no_size() {
    let mut view = opened(
        "state on = true\nHStack { Scene3D(perspective: 600) {}; Scene3D(perspective: 600) { if on { Rect().frame(width: 20, height: 20) } } }",
    );
    let sizes = |view: &View| {
        let (items, layout) = (view.items(), view.layout().unwrap());
        let frames = items.children(items.root()).iter().map(|&c| layout.exact_frame(c));
        frames.map(|f| (f.width, f.height)).collect::<Vec<_>>()
    };
    assert_eq!(sizes(&view), [(0.0, 0.0), (20.0, 20.0)]);
    let on = view.slot("on").unwrap();
    view.set(on, Value::Bool(false));
    view.update(1.0);
    assert_eq!(sizes(&view), [(0.0, 0.0), (0.0, 0.0)]);
}
