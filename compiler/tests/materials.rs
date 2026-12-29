use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile, next};
use loom_page::look::Theme;
use loom_page::view::{Logic, View};
use loom_page::{Document, Value};

mod older;

fn old_compiled(source: &str) -> Result<Document, String> {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(source, &options).map(|c| c.document).map_err(|e| e.message)
}

fn theme(dark: bool, materials: &[(&str, &str)]) -> Theme {
    let mut theme = Theme { dark, ..Theme::default() };
    for (name, color) in [("text", 0xff10_1010), ("header", 0xff20_2020), ("menu", 0xff30_3030), ("red", 0xffff_0000)] {
        theme.colors.insert(name.into(), color);
    }
    theme.colors.insert("surface".into(), 0xff40_4040);
    for &(name, material) in materials {
        theme.materials.insert(name.into(), material.into());
    }
    theme
}

fn opened(source: &str, theme: Theme) -> View {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    shown(next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document, theme)
}

fn old_opened(source: &str, theme: Theme) -> View {
    shown(older::page("materials", source).unwrap(), theme)
}

fn shown(document: Document, theme: Theme) -> View {
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.set_theme(theme);
    view.resize(400.0, 800.0, 1.0);
    view.update(0.0);
    view
}

fn drawn(view: &View, name: &str) -> (u32, String) {
    let drawing = view.drawing().unwrap();
    let entry = drawing.entries().iter().find(|e| &*drawing.look(e).name == name).unwrap();
    let style = drawing.look(entry).style.as_deref().cloned().unwrap_or_default();
    (style.background, style.material.to_string())
}

fn materials(view: &View) -> Vec<String> {
    let drawing = view.drawing().unwrap();
    let styles = drawing.entries().iter().filter_map(|e| drawing.look(e).style.as_deref());
    styles.map(|s| s.material.to_string()).filter(|m| !m.is_empty()).collect()
}

const NAMES: &str = r##"extern color header, menu

component Page {
    state query = ""

    VStack {
        Rectangle().frame(width: 20, height: 20).background(.header).id("background")
        Rectangle().frame(width: 20, height: 20).fill(.header).id("fill")
        Circle().frame(width: 20, height: 20).foreground(.header).id("shape")
        Text("a").background(.header).id("text")
        Rectangle().frame(width: 20, height: 20).fill(.header.opacity(0.5)).id("faded")
        Rectangle().frame(width: 20, height: 20).fill(color(light: .header, dark: .menu)).id("sides")
        Rectangle().frame(width: 20, height: 20).fill(#ff0000).id("plain")
        Divider().foreground(.header).id("divider")
        TextField($query).id("field")
    }
}"##;

#[test]
fn a_name_with_a_material_draws_it_in_place_of_its_color() {
    let view = opened(NAMES, theme(false, &[("header", "acrylic"), ("surface", "field")]));
    assert_eq!(drawn(&view, "background"), (0xff20_2020, "acrylic".into()), "the color stays as the fallback");
    assert_eq!(drawn(&view, "fill"), (0xff20_2020, "acrylic".into()));
    assert_eq!(drawn(&view, "shape"), (0xff20_2020, "acrylic".into()));
    assert_eq!(drawn(&view, "text"), (0xff20_2020, "acrylic".into()));
    assert_eq!(drawn(&view, "faded"), (0x8020_2020, String::new()));
    assert_eq!(drawn(&view, "sides"), (0xff20_2020, "acrylic".into()));
    assert_eq!(drawn(&view, "plain"), (0xffff_0000, String::new()));
    assert_eq!(drawn(&view, "divider"), (0xff20_2020, String::new()));
    assert_eq!(drawn(&view, "field"), (0xff40_4040, "field".into()));
}

#[test]
fn a_darker_or_a_lighter_name_draws_no_material() {
    let view = old_opened(
        r#"VStack {
    Rect().frame(width: 20, height: 20).background("header.darker").id("darker")
    Rect().frame(width: 20, height: 20).background("header.lighter").id("lighter")
}"#,
        theme(false, &[("header", "acrylic")]),
    );
    assert_eq!(drawn(&view, "darker").1, "");
    assert_eq!(drawn(&view, "lighter").1, "");
}

#[test]
fn light_or_dark_takes_the_material_of_its_side() {
    let view = opened(NAMES, theme(true, &[("header", "acrylic"), ("menu", "smoke")]));
    assert_eq!(drawn(&view, "sides"), (0xff30_3030, "smoke".into()));
    assert_eq!(drawn(&view, "background"), (0xff20_2020, "acrylic".into()));
}

#[test]
fn text_borders_and_shadows_draw_the_color() {
    let view = opened(
        r#"extern color header

component Page {
    VStack {
        Text("a").foreground(.header)
        Rectangle().frame(width: 20, height: 20).border(.header)
        Rectangle().frame(width: 20, height: 20).shadow(.header, radius: 4)
    }
}"#,
        theme(false, &[("header", "acrylic")]),
    );
    let drawing = view.drawing().unwrap();
    let texts = drawing.entries().iter().filter_map(|e| match &drawing.look(e).content {
        loom_page::drawing::Content::Text(t) => Some(t.runs[0].color),
        _ => None,
    });
    assert_eq!(texts.collect::<Vec<_>>(), [0xff20_2020]);
    assert!(materials(&view).is_empty());
}

#[test]
fn a_theme_without_materials_draws_colors() {
    let view = opened(NAMES, theme(false, &[]));
    assert_eq!(drawn(&view, "background"), (0xff20_2020, String::new()));
    assert_eq!(drawn(&view, "field"), (0xff40_4040, String::new()));
}

#[test]
fn a_backdrop_names_a_material_and_its_fallback() {
    let view = opened(
        r#"extern color menu, red
extern material header

component Page {
    VStack {
        VStack { Text("a") }.background(.material("menu", else: .menu)).id("menu")
        VStack { Text("a") }.background(.material("menu", else: .red)).id("own")
        VStack { Text("a") }.background(.material(.header, else: .menu)).id("over")
        VStack { Text("a") }.background(.material("red", else: .red)).id("none")
        VStack { Text("a") }.background(.material("unknown", else: .clear)).id("unknown")
    }
}"#,
        theme(false, &[("menu", "smoke"), ("header", "acrylic")]),
    );
    assert_eq!(drawn(&view, "menu"), (0xff30_3030, "smoke".into()));
    assert_eq!(drawn(&view, "own"), (0xffff_0000, "smoke".into()), "the other color is the fallback");
    assert_eq!(drawn(&view, "over"), (0xff30_3030, "acrylic".into()));
    assert_eq!(drawn(&view, "none"), (0xffff_0000, String::new()));
    assert_eq!(drawn(&view, "unknown"), (0, String::new()));
}

#[test]
fn a_backdrop_alone_falls_back_to_the_color_of_its_name() {
    let view = old_opened(
        r#"VStack {
    VStack { Text("a") }.backdrop(material: "menu").id("menu")
    VStack { Text("a") }.backdrop(material: "red").id("none")
    VStack { Text("a") }.backdrop(material: "unknown").id("unknown")
}"#,
        theme(false, &[("menu", "smoke")]),
    );
    assert_eq!(drawn(&view, "menu"), (0xff30_3030, "smoke".into()));
    assert_eq!(drawn(&view, "none"), (0xffff_0000, String::new()));
    assert_eq!(drawn(&view, "unknown"), (0, String::new()));
}

#[test]
fn a_state_can_change_the_material() {
    let mut view = opened(
        r#"extern color header, menu

component Page(menu: bool = false) {
    Rectangle().frame(width: 20, height: 20).background(menu ? .menu : .header).id("a")
}"#,
        theme(false, &[("header", "acrylic")]),
    );
    assert_eq!(drawn(&view, "a"), (0xff20_2020, "acrylic".into()));
    view.set(0, Value::Bool(true));
    view.update(1.0);
    assert_eq!(drawn(&view, "a"), (0xff30_3030, String::new()));
}

#[test]
fn a_new_theme_changes_the_material() {
    let mut view = opened(NAMES, theme(false, &[("header", "acrylic")]));
    view.set_theme(theme(false, &[("header", "mica")]));
    view.update(1.0);
    assert_eq!(drawn(&view, "background"), (0xff20_2020, "mica".into()));
    view.set_theme(theme(false, &[]));
    view.update(2.0);
    assert_eq!(drawn(&view, "background"), (0xff20_2020, String::new()));
}

#[test]
fn a_held_row_takes_the_color_of_the_material_around_its_list() {
    use loom_page::pointer::{DOWN, LEFT, MOUSE, MOVE, Pointer};
    let source = r#"extern color header

component Page {
    state rows = range(4)

    VStack(alignment: .center) {
        for r in rows {
            Text("row").frame(width: 200, height: 40).id("row \(r)")
        }
        .onMove { e =>
            rows.move(
                from: rows.findIndex(item => item == e.key),
                before: e.before == nil ? rows.count() : rows.findIndex(item => item == e.before)
            )
        }
    }.background(.header)
}"#;
    let mut view = opened(source, theme(false, &[("header", "acrylic")]));
    assert_eq!(drawn(&view, "row 1"), (0, String::new()));
    let drawing = view.drawing().unwrap();
    let row = drawing.entries().iter().find(|e| &*drawing.look(e).name == "row 1").unwrap().item;
    let at = view.layout().unwrap().exact_frame(row);
    let mut press = |action: u32, down: f64, time: f64| {
        let (x, y) = (at.x + 100.0, at.y + 20.0 + down);
        view.pointer(&Pointer { action, kind: MOUSE, button: LEFT, clicks: 1, x, y, time, ..Pointer::default() });
        view.update(time);
    };
    press(DOWN, 0.0, 1.0);
    press(MOVE, 15.0, 1.1);
    assert!(view.layout().unwrap().lift(row).is_some());
    assert_eq!(drawn(&view, "row 1"), (0xff20_2020, String::new()));
    assert_eq!(materials(&view), ["acrylic"], "only the list draws the material");
}

#[test]
fn only_the_material_of_a_backdrop_compiles() {
    assert!(old_compiled(r#"Text("a").backdrop(material: "menu")"#).is_ok());
    for (argument, message) in [
        ("blur: 20", "`backdrop.blur` isn't supported yet"),
        ("material: \"menu\", saturation: 1.8", "`backdrop.saturation` isn't supported yet"),
        ("material: \"variableBlur\", blur: 1, fade: \"bottom\"", "`backdrop.blur` isn't supported yet"),
        ("followsWindow: true", "`backdrop.followsWindow` isn't supported yet"),
        ("", ".backdrop takes material:, the name of one of the app's colors"),
        ("\"menu\"", ".backdrop takes material:, the name of one of the app's colors"),
        ("shine: 2", ".backdrop takes material:, the name of one of the app's colors"),
    ] {
        let message = message.to_string();
        assert_eq!(old_compiled(&format!("Text(\"a\").backdrop({argument})")).unwrap_err(), message, "{argument}");
    }
}

#[test]
fn a_name_that_says_nothing_or_is_too_long_finds_neither_a_color_nor_a_material() {
    let long = "a".repeat(65);
    let mut theme = Theme::default();
    for name in ["", "clear", "none", &long, &long[1..]] {
        theme.colors.insert(name.into(), 0xff20_80f0);
        theme.materials.insert(name.into(), "glass".into());
    }
    let found = |name: &str| (theme.color(&Value::string(name)), theme.material(name).is_some());
    assert_eq!(found("clear"), (Some(0), false));
    for name in ["", "none", &long] {
        assert_eq!(found(name), (None, false), "{name}");
    }
    assert_eq!(found(&long[1..]), (Some(0xff20_80f0), true));
}
