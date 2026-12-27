use crate::kept::Kept;

const TEXT: &str = "Text(words)";
const BOX: &str = "Rectangle()";

fn each(kept: &mut Kept, on: &str, modifier: &str, names: &[&str]) {
    let all: Vec<String> = names.iter().map(|name| modifier.replace('_', name)).collect();
    kept.same_modifiers(on, &borrowed(&all));
}

fn borrowed(all: &[String]) -> Vec<&str> {
    all.iter().map(|one| &**one).collect()
}

#[test]
fn every_place_has_its_old_name() {
    let mut kept = Kept::of("every_place_has_its_old_name");
    let places = [
        "topLeading",
        "top",
        "topTrailing",
        "leading",
        "center",
        "trailing",
        "bottomLeading",
        "bottom",
        "bottomTrailing",
    ];
    each(&mut kept, BOX, ".align(._)", &places);
    each(&mut kept, BOX, ".anchor(._)", &places);
    let of = |kind: &str, sides: &[&str]| {
        sides.iter().map(|side| format!("{kind}(alignment: .{side}) {{ Text(words) }}")).collect::<Vec<_>>()
    };
    let mut pages = of("ZStack", &places);
    pages.extend(of("VStack", &["leading", "center", "trailing", "stretch"]));
    let sides = ["top", "center", "bottom", "firstBaseline", "lastBaseline", "stretch"];
    pages.extend(of("HStack", &sides));
    kept.same_documents(&borrowed(&pages));
    let row = "HStack { Text(words) }";
    each(&mut kept, row, ".justify(._)", &["center", "end", "spaceBetween"]);
}

#[test]
fn every_font_choice_has_its_old_name() {
    let mut kept = Kept::of("every_font_choice_has_its_old_name");
    let weights = ["ultraLight", "thin", "light", "regular", "medium", "semibold", "bold", "heavy", "black"];
    each(&mut kept, TEXT, ".font(weight: ._)", &weights);
    each(&mut kept, TEXT, ".font(design: ._)", &["standard", "monospaced", "rounded", "serif"]);
    each(&mut kept, TEXT, ".font(digits: ._)", &["equal", "natural"]);
    each(&mut kept, TEXT, ".truncation(._)", &["start", "middle", "end"]);
    each(&mut kept, TEXT, ".textAlign(._)", &["leading", "center", "trailing", "natural"]);
}

#[test]
fn every_line_and_color_has_its_old_name() {
    let mut kept = Kept::of("every_line_and_color_has_its_old_name");
    each(&mut kept, BOX, ".fill(._)", &["clear", "white", "black"]);
    each(&mut kept, BOX, ".stroke(.accent, cap: ._)", &["flat", "round", "square"]);
    each(&mut kept, BOX, ".stroke(.accent, join: ._)", &["miter", "round", "bevel"]);
    each(&mut kept, BOX, ".border(.outline, background: ._)", &["full", "inner"]);
    kept.same_drawings(&[
        "Rectangle().fill(color(h: 120, s: 0.5, l: 0.25))",
        "Path(\"M0 0L10 10\").stroke(.accent, from: part, to: 1)",
        "Rectangle().cornerRadius(bottom: 16)",
    ]);
}

#[test]
fn every_pointer_and_role_has_its_old_name() {
    let mut kept = Kept::of("every_pointer_and_role_has_its_old_name");
    let cursors = ["arrow", "hand", "text", "resizeH", "resizeV"];
    each(&mut kept, BOX, ".cursor(._)", &cursors);
    let roles = [
        "button",
        "menuItem",
        "checkBox",
        "switch",
        "radioButton",
        "image",
        "slider",
        "comboBox",
        "group",
        "link",
        "heading",
        "menuButton",
        "progress",
        "text",
        "tabs",
    ];
    each(&mut kept, BOX, ".accessibility(words, role: ._)", &roles);
}

#[test]
fn every_axis_and_bar_has_its_old_name() {
    let mut kept = Kept::of("every_axis_and_bar_has_its_old_name");
    let rows = "for one in all key one { Text(words) }";
    kept.same_documents(&[
        &format!("List(.vertical) {{ {rows} }}"),
        &format!("ScrollView(.vertical) {{ {rows} }}"),
        &format!("ScrollView(anchor: .start) {{ {rows} }}"),
        &format!("ScrollView {{ {rows} }}.scrollBar(.automatic)"),
    ]);
}

#[test]
fn every_curve_and_key_frame_has_its_old_name() {
    let mut kept = Kept::of("every_curve_and_key_frame_has_its_old_name");
    let curves = [
        ".linear(0.2)",
        ".ease(0.2)",
        ".easeIn(0.2)",
        ".easeOut(0.2)",
        ".easeInOut(0.2)",
        ".bezier(0.1, 0.2, 0.3, 1, 0.2)",
        ".spring(duration: 0.4, bounce: 0.2)",
        ".ease(0.2).delay(0.1)",
        ".easeIn(0.2).delay(0.1)",
    ];
    let pages = curves.map(|curve| format!("Rectangle().animation({curve}, for: .all)"));
    kept.same_documents(&borrowed(&pages));
    kept.same_documents(&[
        "Rectangle().keyframes(rotation: [0, 90], y: [0, 5], times: [0, 1], duration: 2)",
        "Rectangle().keyframes(background: [.accent, .card], foreground: [.text, .accent], duration: 2)",
    ]);
}
