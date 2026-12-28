use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile, next};
use loom_page::drawing::{Content, Look, Run, SCROLL_BOUNCES_END, SCROLL_BOUNCES_START};
use loom_page::look::Theme;
use loom_page::view::{Logic, View};
use loom_page::{Document, Value};

fn opened(source: &str) -> View {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    shown(next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document)
}

fn old_opened(source: &str) -> View {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    shown(compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document)
}

fn shown(document: Document) -> View {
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
    let view = opened(
        r#"component Page {
    Text { Span("go").link("https://telegram.org") }
}"#,
    );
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
    let view = old_opened(&format!("Text(spans: [[\"text\": \"a\", {fields}]]).fontWeight(\"light\")"));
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
fn a_span_of_a_list_is_drawn_like_one_with_modifiers() {
    let run = |span: &str| {
        let page = format!("component Page {{ Text {span}.font(weight: .light) }}");
        let look = looks(&opened(&page)).into_iter().find_map(|look| match look.content {
            Content::Text(text) => Some(text.runs[0].clone()),
            _ => None,
        });
        look.unwrap()
    };
    let plain = run("{ Span(\"a\") }");
    for (part, modifier) in [
        ("foreground: #ff0000", ".foreground(#ff0000)"),
        ("strikethrough: true", ".strikethrough()"),
        ("underline: true", ".underline()"),
        ("bold: true", ".bold()"),
        ("italic: true", ".italic()"),
        ("size: 20", ".font(size: 20)"),
        ("weight: .heavy", ".font(weight: .heavy)"),
        ("design: .monospaced", ".font(design: .monospaced)"),
        ("design: .rounded", ".font(design: .rounded)"),
        ("link: \"a.b\"", ".link(\"a.b\")"),
    ] {
        let listed = run(&format!("(spans: [Span(text: \"a\", {part})])"));
        assert_eq!(listed, run(&format!("{{ Span(\"a\"){modifier} }}")), "{part}");
        assert_ne!(listed, plain, "{part}");
    }
}

#[test]
fn path_data_that_cant_be_read_draws_nothing() {
    let view = opened(
        r#"extern color text

component Page(wrong: string = "M 0 0 L 10 x", empty: string = "") {
    VStack {
        Path(wrong).fill(.text).frame(width: 10, height: 10)
        Path(empty).fill(.text).frame(width: 10, height: 10)
    }
}"#,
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
    let view = opened(
        r#"component Page(o: number = 0.5) {
    Text("a").foreground(.clear.opacity(o))
}"#,
    );
    let colors: Vec<u32> = looks(&view)
        .iter()
        .filter_map(|l| match &l.content {
            Content::Text(t) => Some(t.runs[0].color),
            _ => None,
        })
        .collect();
    assert_eq!(colors, [0]);
}

#[test]
fn elastic_says_whether_both_ends_bounce() {
    for (value, bounces) in [("true", BOTH_ENDS), ("false", 0)] {
        let view = opened(&format!(
            "component Page(elastic: bool = {value}) {{ ScrollView {{ Text(\"a\") }}.elastic(elastic) }}"
        ));
        assert_eq!(bouncing_ends(&view), Some(bounces), "{value}");
        let view = opened(&format!("component Page {{ ScrollView {{ Text(\"a\") }}.elastic({value}) }}"));
        assert_eq!(bouncing_ends(&view), Some(bounces), "{value}");
    }
}

const BOTH_ENDS: u32 = SCROLL_BOUNCES_START | SCROLL_BOUNCES_END;

fn bouncing_ends(view: &View) -> Option<u32> {
    looks(view).iter().find_map(|l| match &l.content {
        Content::Scroll(s) => Some(s.flags & BOTH_ENDS),
        _ => None,
    })
}

#[test]
fn elastic_says_which_ends_bounce() {
    for (value, bounces) in [
        ("true", BOTH_ENDS),
        ("false", 0),
        ("\"none\"", 0),
        ("\"off\"", 0),
        ("\"\"", 0),
        ("\"false\"", 0),
        ("\"top\"", SCROLL_BOUNCES_START),
        ("\"bottom\"", SCROLL_BOUNCES_END),
        ("\"vertical\"", BOTH_ENDS),
    ] {
        let view = old_opened(&format!("ScrollView {{ Text(\"a\") }}.elastic({value})"));
        assert_eq!(bouncing_ends(&view), Some(bounces), "{value}");
    }
}

#[test]
fn an_aspect_gives_a_shape_that_fills_the_width_its_height() {
    let view = opened(
        "component Page {
    VStack(alignment: .center) {
        Rectangle().aspect(2)
        Circle().fillWidth().aspect(4)
        Rectangle().frame(height: 30).aspect(2)
        Rectangle().aspect(2).frame(maxHeight: 400)
        Rectangle().aspect(2).frame(maxHeight: 30)
    }
}",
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
    let view = old_opened(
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
    let mut view = old_opened(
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
