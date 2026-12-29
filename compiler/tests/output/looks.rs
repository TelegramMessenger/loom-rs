use loom_page::drawing::Content;
use loom_page::file;

use crate::kept::Kept;
use crate::shown::Shown;
use crate::written::{document, drawn, page, whole, why_not, why_not_whole};

const TEXT: &str = "Text(words)";
const BOX: &str = "Rectangle()";

#[test]
fn a_view_takes_its_place() {
    let mut kept = Kept::of("a_view_takes_its_place");
    kept.same_modifiers(
        TEXT,
        &[
            ".frame(width: 100, height: 40)",
            ".frame(minWidth: 10, maxWidth: 50%)",
            ".frame(minHeight: 10, maxHeight: 90)",
            ".fillWidth()",
            ".fillHeight()",
            ".grow()",
            ".grow(2)",
            ".priority(2)",
            ".aspect(1.5)",
            ".padding(top: 1, bottom: 2, leading: 3, trailing: 4)",
            ".margin(h: 5, v: 6)",
            ".margin(top: 1, bottom: 2, leading: 3, trailing: 4)",
            ".padding(on ? 4 : 8)",
            ".margin(n)",
            ".align(.bottomTrailing)",
            ".frame(height: 40).align(.top)",
            ".alignSelf(.center)",
            ".hidden()",
            ".hidden(on)",
            ".offset(x: 3, y: n)",
            ".id(\"words\")",
        ],
    );
    kept.same_documents(&[
        "VStack(spacing: 4, alignment: .center) { Text(words) }.justify(.end)",
        "HStack(alignment: .firstBaseline) { Text(words) }.justify(.spaceBetween)",
    ]);
}

#[test]
fn a_view_is_turned_and_scaled() {
    let mut kept = Kept::of("a_view_is_turned_and_scaled");
    kept.same_modifiers(
        BOX,
        &[
            ".scale(0.5)",
            ".scale(x: 0.5, y: part)",
            ".scale(1, press: 0.9)",
            ".rotation(45)",
            ".anchor(.topLeading)",
            ".transform([1, 0, 0, 1, 5, 6])",
            ".opacity(part)",
            ".opacity(1, press: 0.4)",
        ],
    );
}

#[test]
fn a_text_has_its_look() {
    let mut kept = Kept::of("a_text_has_its_look");
    kept.same_modifiers(
        TEXT,
        &[
            ".font(size: 20, weight: .semibold)",
            ".font(.heading, size: 20)",
            ".font(20)",
            ".font(size: 20, weight: 600, italic: true)",
            ".font(design: .monospaced)",
            ".font(design: .rounded)",
            ".font(design: .serif)",
            ".font(digits: .equal)",
            ".bold()",
            ".italic()",
            ".underline()",
            ".strikethrough()",
            ".foreground(.accent)",
            ".foreground(on ? .accent : #ff0000)",
            ".foreground(.accent, hover: .warning, press: .text)",
            ".lineLimit(2)",
            ".truncation(.middle)",
            ".textAlign(.trailing)",
            ".lineHeight(140%)",
            ".lineHeight(18)",
            ".textTransition(.push)",
            ".textTransition(.push(.bottom))",
            ".textTransition(.push(.top))",
            ".textTransition(.push(on ? .top : .bottom))",
            ".textTransition(.fade)",
            ".revealsSpoilers(false)",
            ".tooltip(words)",
        ],
    );
}

#[test]
fn a_box_has_its_paint() {
    let mut kept = Kept::of("a_box_has_its_paint");
    kept.same_modifiers(
        BOX,
        &[
            ".background(.card)",
            ".background(#ff000080)",
            ".background(.accent.opacity(0.2))",
            ".background(color(light: #ffffff, dark: #000000))",
            ".background(.card, hover: .cardHover, press: .accent)",
            ".fill(.card)",
            ".border(.outline)",
            ".border(.outline, 2, hover: .accent, press: .text)",
            ".border(.outline, background: .inner)",
            ".stroke(.accent, width: 3, cap: .round, join: .bevel, dash: [4, 2])",
            ".cornerRadius(8)",
            ".clip()",
        ],
    );
}

#[test]
fn a_percentage_is_worked_out() {
    let wide = |width: &str| {
        let page = whole(&format!(
            "enum Way {{ up, down }}
            func same<T>(a: T) -> T = a
            component Main {{
                state m = 1.5
                state on = false
                state way: Way = .down
                state quarter = 25%
                let third = 30%
                let more = on ? 10% : quarter * m
                HStack {{ Rectangle().frame(width: {width}, height: 10) }}.frame(width: 200)
            }}"
        ));
        let layout = page.view.layout().unwrap();
        let mut widths = page.view.drawing().unwrap().entries().iter().map(|entry| layout.frame(entry.item).width);
        widths.next_back().unwrap()
    };
    let whole = wide("100%");
    for (width, part) in [
        ("50%", 0.5),
        ("50% * 1.5", 0.75),
        ("2.0 * 25%", 0.5),
        ("2 * 25%", 0.5),
        ("50% * m", 0.75),
        ("m * 50%", 0.75),
        ("quarter", 0.25),
        ("quarter * m * 2.0", 0.75),
        ("third * 2.0", 0.6),
        ("more", 0.375),
        ("-(-50%)", 0.5),
        ("-quarter * -1.0", 0.25),
        ("m > 1.0 ? 50% : 20% * m", 0.5),
        ("(on ? 50% : 20%) * 2.0", 0.4),
        ("switch way { case .up: 50%\nelse: 20% * m }", 0.3),
        ("(switch way { case .up: 50%\nelse: 20% }) * m", 0.3),
        ("[10%, 20% * m][1]", 0.3),
        ("same(20%) * m", 0.3),
        ("25% * 2.0 == 50% ? 10% : 20%", 0.1),
        ("quarter * 2.0 == 50% ? 10% : 20%", 0.1),
    ] {
        assert!((wide(width) - part * whole).abs() < 1e-3, "{width}: {} of {whole}", wide(width));
    }
}

#[test]
fn a_line_height_in_percent_is_worked_out() {
    let mut kept = Kept::of("a_line_height_in_percent_is_worked_out");
    kept.same_drawings(&[
        "Text(words).lineHeight(on ? 140% : 120%)",
        "Text(words).lineHeight(n == 1 ? 150% : 120%)",
        "Text(words).lineHeight(100% * 1.5)",
        "Text(words).lineHeight([100%, 175%][n])",
    ]);
    kept.same_documents(&["Text(words).lineHeight(on ? 140% : 120%)"]);
    let height = |height: &str| {
        let text = "Text(\"\\(n)\").font(size: 20)";
        let mut page = whole(&format!(
            "component Main {{ state n = 1 state tall = 150% let held = n > 1 ? tall : 200%
            VStack {{ {text}.lineHeight({height}) Button(\"Go\").onTap {{ n = 2; tall = 300% }} }} }}"
        ));
        let measure = |page: &Shown| {
            let drawing = page.view.drawing().unwrap();
            let texts = drawing.entries().iter().filter_map(|entry| match &drawing.look(entry).content {
                Content::Text(text) => Some(text.line_height),
                _ => None,
            });
            texts.max_by(f64::total_cmp).unwrap()
        };
        let before = measure(&page);
        page.click("Go");
        (before, measure(&page))
    };
    assert_eq!(height("tall"), (30.0, 60.0));
    assert_eq!(height("held"), (40.0, 60.0));
    assert_eq!(height("n > 1 ? 125% : 200%"), (40.0, 25.0));
}

#[test]
fn what_a_modifier_cannot_do_yet_is_named() {
    for (modifier, what) in [
        (".scale(1, hover: 1.1)", ".scale(hover:)"),
        (".scale(hover: 1.1)", ".scale(hover:)"),
        (".scale(x: 2, press: 0.9, hover: 1.1)", ".scale(hover:)"),
        (".opacity(0.5, hover: 1)", ".opacity(hover:)"),
    ] {
        let view = format!("Text(words){modifier}");
        let why = why_not(&view);
        assert!(why.ends_with(&format!(" {what} can't be compiled")), "{modifier}: {why}");
        let column: usize = why.split([':', ' ']).nth(1).unwrap().parse().unwrap();
        let at = view.find("hover: ").unwrap() + "hover: ".len();
        assert_eq!(column, at + 1, "{modifier}: {why}");
    }
}

#[test]
fn a_dash_of_more_than_two_numbers_is_refused() {
    let dashed = |dash: &str| {
        format!(
            "enum Line {{ whole, cut }}
            let long = [10, 6, 5]
            component Main {{
                state on = false
                state line: Line = .whole
                let twice = [1, 2, 3]
                Rectangle().stroke(#ff0000, width: 2, dash: {dash})
                Path(\"M0 0 L9 9\").stroke(#ff0000, dash: {dash})
            }}"
        )
    };
    for (dash, at) in [
        ("[10, 6, 5]", 0),
        ("on ? [4, 2] : [10, 6, 5]", 14),
        ("on ? [10, 6, 5] : [4, 2]", 5),
        ("on ? twice : [4, 2]", 5),
        ("switch line { case .whole: [4] case .cut: [4, 4, 4] }", 42),
        ("switch line { case .whole: [4] else: [4, 4, 4] }", 37),
    ] {
        let why = why_not_whole(&dashed(dash));
        let column = 61 + at;
        assert_eq!(why, format!("17:{column} A dash of more than two numbers can't be compiled"), "{dash}");
    }
    for dash in ["long", "on ? [4, 2] : long", "twice", "[10, 6] + [5]"] {
        let why = why_not_whole(&dashed(dash));
        assert!(why.ends_with(" A dash of more than two numbers can't be compiled"), "{dash}: {why}");
    }
    for dash in ["[]", "[4]", "[10, 6]", "on ? [4, 2] : [10]", "[10] + [6]", "[long.count(), twice.count()]"] {
        whole(&dashed(dash));
    }
}

#[test]
fn a_dash_behind_many_lets_is_looked_at_once() {
    let lets: String = (1..60).map(|n| format!("let d{n} = on ? d{} : d{}\n", n - 1, n - 1)).collect();
    let page = |first: &str| {
        format!(
            "component Main {{
                state on = false
                let d0 = [on ? 1 : 2, 3{first}]
                {lets}
                Rectangle().stroke(#ff0000, dash: d59)
            }}"
        )
    };
    whole(&page(""));
    let why = why_not_whole(&page(", 4"));
    assert!(why.ends_with(" A dash of more than two numbers can't be compiled"), "{why}");
}

#[test]
fn a_modifier_that_says_nothing_is_a_mistake() {
    let nothing = |name: &str| format!(" `.{name}()` needs a value. Leave it out if it has none");
    for (view, name) in [
        ("Text(words).scale()", "scale"),
        ("Button(\"b\").font()", "font"),
        ("Text { Span(words).bold().font() }", "font"),
    ] {
        let why = why_not(view);
        assert!(why.ends_with(&nothing(name)), "{view}: {why}");
    }
    for (view, instead) in [
        ("Text(words).padding()", "`.padding(0)`"),
        ("Text(words).margin()", "`.margin(0)`"),
        ("Text(words).offset()", "`.offset(x: 0)`"),
        ("Text(words).cornerRadius()", "`.cornerRadius(0)`"),
        ("List { Text(words) }.contentInsets()", "`.contentInsets(top: 0)`"),
        ("Text(words).reveal()", "`.reveal(trailing: [RevealAction(…)])`"),
        ("List { Text(words) }.scrollBar()", "`.scrollBar(.automatic)`"),
    ] {
        let why = why_not(view);
        assert!(why.ends_with(&format!(" needs a value. Write {instead}, or leave it out")), "{view}: {why}");
    }
    let card = "component Card { VStack { Text(\"a\") }.frame(width: 20) }";
    let why = why_not_whole(&format!("{card} component Main {{ Card().frame() }}"));
    assert!(why.ends_with(&nothing("frame")), "{why}");
    page("List { Text(words) }.scrollBar(.automatic)");
    page("Text(words).grow().hidden().disabled().focusable().bold()");
}

#[test]
fn a_material_that_cannot_stand_there_yet_is_named() {
    let material = ".material(\"menu\", else: .accent)";
    for modifier in [
        format!(".border({material})"),
        format!(".foreground({material})"),
        format!(".background(.accent, hover: {material})"),
        format!(".background(on ? {material} : .accent)"),
    ] {
        let why = why_not(&format!("Text(words){modifier}"));
        assert!(why.ends_with(" A material here can't be compiled"), "{modifier}: {why}");
    }
}

#[test]
fn a_color_takes_its_saturation_and_lightness_from_0_to_1() {
    let filled = |color: &str| {
        let page = document(&format!(
            "let night = color(h: 230, s: 0.45, l: 0.6)
            func dimmed(by: number) -> color = color(h: 230, s: 0.45, l: 1 - by)
            component Main {{ state hue = 230 state part = 0.45 state light = 0.6 state all = 1
            Rectangle().fill({color}) }}"
        ));
        let read = file::read(&file::write(&page)).unwrap();
        let drawn = drawn(read);
        drawn.trim_end().rsplit_once("background #ff").unwrap_or_else(|| panic!("{color}: {drawn}")).1.to_owned()
    };
    for color in [
        "color(h: 230, s: 0.45, l: 0.6)",
        "night",
        "color(h: hue, s: 0.45, l: 0.6)",
        "color(h: 230, s: part, l: 0.6)",
        "color(h: 230, s: 0.45, l: light)",
        "color(h: hue, s: part, l: light)",
        "color(h: hue, s: hue > 200 ? part : 0.1, l: hue > 200 ? light : 0.1)",
        "dimmed(by: 0.4)",
        "dimmed(by: 1 - light)",
    ] {
        assert_eq!(filled(color), "6b7ac7", "{color}");
    }
    for color in ["color(h: 0, s: 1, l: 0.5)", "color(h: 0, s: all, l: 0.5)"] {
        assert_eq!(filled(color), "ff0000", "{color}");
    }
    for color in ["color(h: 0, s: 50, l: 0.5)", "color(h: 0, s: all * 50, l: 0.5)"] {
        assert_eq!(filled(color), "ff0000", "more than 1 counts as 1, as in `.opacity(50)`: {color}");
    }
    assert_eq!(page("Rectangle().fill(color(h: 230, s: 0.45, l: 0.6))").exprs.len(), 0);
}

#[test]
fn a_first_value_from_env_says_where_to_read_it() {
    let why = why_not_whole("component Main { state calm = once(env.reducedMotion) Text(calm ? \"a\" : \"b\") }");
    assert!(
        why.ends_with(" `env.reducedMotion` in a first value can't be compiled. Read it where you use it"),
        "{why}"
    );
}
