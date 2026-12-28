use loom_page::Document;

use super::{Book, at_most, old, old_in_pixels, old_source};
use crate::controls::{THREE, read_out};
use crate::cost::{COUNTER_COSTS, Cost, FIRST_COSTS, TASKS_COST, cost_of_counter, cost_of_first, cost_of_tasks};
use crate::library::shown_each;
use crate::pixels::at;
use crate::roots::{placed, top_level_case};
use crate::steps::scrolled;
use crate::told::{sizes, told};
use crate::views::meta_of;
use crate::{count, count_and_save, work_on_tasks};

const TEXT: (&str, &str) = ("Text(words)", "Text(words)");
const BOX: (&str, &str) = ("Rectangle()", "Rect()");
const FIRST: &str = include_str!("pages/first.loom");
const COUNTER: &str = include_str!("pages/counter.loom");
const TASKS: &str = include_str!("pages/tasks.loom");

fn each(book: &mut Book, on: (&str, &str), new: &str, old: &str, names: &[(&str, &str)]) {
    let cases: Vec<(String, String)> = names.iter().map(|(a, b)| (new.replace('_', a), old.replace('_', b))).collect();
    book.modifiers(on, &borrowed(&cases));
}

fn same(names: &[&'static str]) -> Vec<(&'static str, &'static str)> {
    names.iter().map(|name| (*name, *name)).collect()
}

fn borrowed(cases: &[(String, String)]) -> Vec<(&str, &str)> {
    cases.iter().map(|(new, old)| (&**new, &**old)).collect()
}

pub fn the_first_page_is_the_same_document(book: &mut Book) {
    let old = old(FIRST);
    let told = told(&old);
    let after_the_states = told.lines().take_while(|line| line.starts_with("state ")).map(|line| line.len() + 1).sum();
    let (states, rest) = told.split_at(after_the_states);
    let needs = format!("{}{states}needs title\n{rest}", at_most(sizes(&old)));
    book.add("the first page, which also says that it needs its title", needs);
}

pub fn the_first_page_counts_and_saves(book: &mut Book) {
    book.add("the first page", count_and_save(old(FIRST)));
}

pub fn the_counter_is_the_same_document(book: &mut Book) {
    let old = old(COUNTER);
    book.add("the counter", at_most(sizes(&old)) + &count(old));
}

pub fn the_tasks_look_and_work_the_same(book: &mut Book) {
    let old = old(TASKS);
    let most = sizes(&old).map(|(what, count)| (what, count + usize::from(matches!(what, "exprs" | "code"))));
    book.add("the tasks, with one more expression for a curve", at_most(most) + &work_on_tasks(old));
}

const KNOWS_ITS_NEEDS: isize = 160;
const A_CURVE: usize = 40;
const A_FILE: usize = "page.loom".len();

pub fn a_page_costs_no_more_than_the_old_one(book: &mut Book) {
    for (case, page, cost, more) in [
        (FIRST_COSTS, FIRST, cost_of_first as fn(&Document) -> Cost, A_FILE),
        (COUNTER_COSTS, COUNTER, cost_of_counter, A_FILE),
        (TASKS_COST, TASKS, cost_of_tasks, A_CURVE),
    ] {
        let old = old(page);
        cost(&old);
        let Cost { bytes, held, later } = cost(&old);
        book.add(case, format!("bytes {}\nheld {}\nlater {later}\n", bytes + more, held + KNOWS_ITS_NEEDS));
    }
}

pub fn every_place_has_its_old_name(book: &mut Book) {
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
    each(book, BOX, ".align(._)", ".align(._)", &same(&places));
    each(book, BOX, ".anchor(._)", ".anchor(._)", &same(&places));
    let stack =
        |kind: &str, side: &str, spacing: &str| format!("{kind}({spacing}alignment: .{side}) {{ Text(words) }}");
    let of = |kind: &'static str, sides: &[&'static str], spacing: &'static str| {
        sides.iter().map(|side| (stack(kind, side, ""), stack(kind, side, spacing))).collect::<Vec<_>>()
    };
    let mut cases = of("ZStack", &places, "");
    cases.extend(of("VStack", &["leading", "center", "trailing", "stretch"], "spacing: 0, "));
    let sides = ["top", "center", "bottom", "firstBaseline", "lastBaseline", "stretch"];
    cases.extend(of("HStack", &sides, "spacing: 0, "));
    book.documents(&borrowed(&cases));
    let row = ("HStack { Text(words) }", "HStack(spacing: 0) { Text(words) }");
    each(book, row, ".justify(._)", ".justify(._)", &same(&["center", "end", "spaceBetween"]));
}

pub fn every_font_choice_has_its_old_name(book: &mut Book) {
    let weights = ["ultraLight", "thin", "light", "regular", "medium", "semibold", "bold", "heavy", "black"];
    each(book, TEXT, ".font(weight: ._)", ".fontWeight(._)", &same(&weights));
    each(book, TEXT, ".font(design: ._)", ".fontDesign(._)", &same(&["standard", "monospaced", "rounded", "serif"]));
    each(book, TEXT, ".font(digits: ._)", ".monospaced(_)", &[("equal", "\"digits\""), ("natural", "false")]);
    each(book, TEXT, ".truncation(._)", ".truncation(._)", &same(&["start", "middle", "end"]));
    each(book, TEXT, ".textAlign(._)", ".textAlign(._)", &same(&["leading", "center", "trailing", "natural"]));
}

pub fn every_line_and_color_has_its_old_name(book: &mut Book) {
    let colors = [("clear", ".clear"), ("white", "\"#ffffff\""), ("black", "\"#000000\"")];
    each(book, BOX, ".fill(._)", ".fill(_)", &colors);
    let line = (".stroke(.accent, ", ".border(.accent, width: 1)");
    let caps = [("flat", "flat"), ("round", "round"), ("square", "square")];
    each(book, BOX, &format!("{}cap: ._)", line.0), &format!("{}.lineCap(._)", line.1), &caps);
    let joins = same(&["miter", "round", "bevel"]);
    each(book, BOX, &format!("{}join: ._)", line.0), &format!("{}.lineJoin(._)", line.1), &joins);
    let sides = [("full", "outer"), ("inner", "inner")];
    each(book, BOX, ".border(.outline, background: ._)", ".border(.outline, width: 1, background: ._)", &sides);
    book.drawings(&[
        ("Rectangle().fill(color(h: 120, s: 0.5, l: 0.25))", "Rect().fill(hsl(120, 0.5, 0.25))"),
        (
            "Path(\"M0 0L10 10\").stroke(.accent, from: part, to: 1)",
            "Path(\"M0 0L10 10\").border(.accent, width: 1).stroke(start: part, end: 1)",
        ),
        ("Rectangle().cornerRadius(bottom: 16)", "Rect().cornerRadius(bottomLeading: 16, bottomTrailing: 16)"),
    ]);
}

pub fn every_pointer_and_role_has_its_old_name(book: &mut Book) {
    let cursors = [
        ("arrow", "arrow"),
        ("hand", "pointingHand"),
        ("text", "iBeam"),
        ("resizeH", "resizeLeftRight"),
        ("resizeV", "resizeUpDown"),
    ];
    each(book, BOX, ".cursor(._)", ".cursor(._)", &cursors);
    let mut roles = same(&[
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
    ]);
    roles.extend([
        ("menuButton", "button"),
        ("progress", "progressIndicator"),
        ("text", "staticText"),
        ("tabs", "tabGroup"),
    ]);
    each(book, BOX, ".accessibility(words, role: ._)", ".accessibility(label: words, role: ._)", &roles);
}

pub fn every_axis_and_bar_has_its_old_name(book: &mut Book) {
    let rows = "for one in all key one { Text(words) }";
    let cases = [
        (format!("List(.vertical) {{ {rows} }}"), format!("ScrollView {{ List {{ {rows} }} }}")),
        (format!("ScrollView(.vertical) {{ {rows} }}"), format!("ScrollView {{ {rows} }}")),
        (format!("ScrollView(anchor: .start) {{ {rows} }}"), format!("ScrollView(anchor: .top) {{ {rows} }}")),
        (
            format!("ScrollView {{ {rows} }}.scrollBar(.automatic)"),
            format!("ScrollView {{ {rows} }}.scrollIndicators(true)"),
        ),
    ];
    book.documents(&borrowed(&cases));
}

pub fn every_curve_and_key_frame_has_its_old_name(book: &mut Book) {
    let curves = [
        (".linear(0.2)", "curve: .linear, duration: 0.2"),
        (".ease(0.2)", "0.2"),
        (".easeIn(0.2)", "curve: .easeIn, duration: 0.2"),
        (".easeOut(0.2)", "curve: .easeOut, duration: 0.2"),
        (".easeInOut(0.2)", "curve: .easeInOut, duration: 0.2"),
        (".bezier(0.1, 0.2, 0.3, 1, 0.2)", "curve: [0.1, 0.2, 0.3, 1], duration: 0.2"),
        (".spring(duration: 0.4, bounce: 0.2)", "response: 0.4, bounce: 0.2"),
        (".ease(0.2).delay(0.1)", "duration: 0.2, delay: 0.1"),
        (".easeIn(0.2).delay(0.1)", "curve: .easeIn, duration: 0.2, delay: 0.1"),
    ];
    let cases: Vec<(String, String)> = curves
        .iter()
        .map(|(new, old)| (format!("Rectangle().animation({new}, for: .all)"), format!("Rect().animation({old})")))
        .collect();
    book.documents(&borrowed(&cases));
    book.documents(&[
        (
            "Rectangle().keyframes(rotation: [0, 90], y: [0, 5], times: [0, 1], duration: 2)",
            "Rect().keyframes(rotation: [0, 90], y: [0, 5], times: [0, 1], duration: 2)",
        ),
        (
            "Rectangle().keyframes(background: [.accent, .card], foreground: [.text, .accent], duration: 2)",
            "Rect().keyframes(background: [\"accent\", \"card\"], foreground: [\"text\", \"accent\"], duration: 2)",
        ),
    ]);
}

pub fn controls_are_the_same_documents(book: &mut Book) {
    book.documents(&[
        ("Button(\"Go\").onTap { on = true }", "Button(\"Go\") { on = true }"),
        ("Button { Text(words) }.onTap { on = true }", "Button { Text(words) }.onTap { on = true }"),
        ("Toggle($on)", "Toggle(isOn: $on)"),
        ("CheckBox($on, mixed: true)", "CheckBox(isOn: $on, mixed: true)"),
        ("Slider($part, min: 0, max: 10, step: 0.5)", "Slider(value: $part, minValue: 0, maxValue: 10, step: 0.5)"),
        ("Slider($part, max: 6, step: 1, ticks: 2)", "Slider(value: $part, maxValue: 6, step: 1, ticks: 2)"),
        ("Slider($part, ticks: on ? 0.25 : 0)", "Slider(value: $part, ticks: on ? 0.25 : 0.0)"),
        ("Slider($part).onChange { save(part) }", "Slider(value: $part).onChange { app.save(part) }"),
        (
            "TextField($words, placeholder: \"Name\").limit(4).secure()",
            "TextField(\"Name\", text: $words).limit(4).secure()",
        ),
        (
            "TextField($words, placeholder: \"\").onSubmit { on = true }",
            "TextField(\"\", text: $words).onTap { on = true }",
        ),
        ("Button(\"Go\").disabled(on).opacity(0.7)", "Button(\"Go\").disabled(on).opacity(0.7)"),
        ("TextField($words, placeholder: \"\").disabled(on)", "TextField(\"\", text: $words).disabled(on)"),
    ]);
}

pub fn a_chooser_shows_its_titles(book: &mut Book) {
    book.documents(&[
        (&format!("Segments($n) {{ {THREE} }}"), "Segments(steps: [\"a\", \"b\", words], binding: $n)"),
        (&format!("ComboBox($n) {{ {THREE} }}"), "ComboBox(steps: [\"a\", \"b\", words], binding: $n)"),
    ]);
}

pub fn a_pager_says_that_its_page_changed(book: &mut Book) {
    let body = "Pager($n) { Text(\"a\") Text(\"b\") }.onChange { now => save(now) }";
    let old = "Pager(selection: n) { Text(\"a\") Text(\"b\") }.onChange { n = newValue; app.save(newValue) }";
    book.documents(&[(body, old)]);
}

pub fn controls_have_a_color_until_looks_come(book: &mut Book) {
    let toggle = ("Toggle($on)", "Toggle(isOn: $on)");
    book.modifiers(toggle, &[(".tint(.accent)", ".tint(.accent)"), (".tint(#ff0000)", ".tint(\"#ff0000\")")]);
    let new = "Segments($n) { Option(0) { Text(\"a\") } Option(1) { Text(\"b\") } }";
    let segments = (new, "Segments(titles: [\"a\", \"b\"], binding: $n)");
    let cases = [(".compact()", ".compact()"), (".compact(on)", ".compact(on)"), (".tint(.accent)", ".tint(.accent)")];
    book.modifiers(segments, &cases);
}

pub fn a_pager_goes_to_a_page(book: &mut Book) {
    book.documents(&[("Pager($n) { Text(\"a\") Text(\"b\") }", "Pager(selection: $n) { Text(\"a\") Text(\"b\") }")]);
}

pub fn a_view_hears_the_pointer(book: &mut Book) {
    book.modifiers(
        BOX,
        &[
            (".onTap { on = true }", ".onTap { on = true }"),
            (".onTap { e => part = e.x }", ".onTap { part = x }"),
            (".onMenu { on = true }", ".onMenu { on = true }"),
            (".onMenu { e => part = e.y }", ".onMenu { part = y }"),
            (".onMenu { e => part = e.inPage.x + e.inPage.y }", ".onMenu { part = rootX + rootY }"),
            (".onTap { e => let at = e.inPage; part = at.y }", ".onTap { let at = [x: rootX, y: rootY]; part = at.y }"),
            (".onDoubleTap { e => part = e.x + e.y }", ".onDoubleTap { part = x + y }"),
            (".onLongPress { on = true }", ".onLongPress { on = true }"),
            (".onPress { e => on = e.down }", ".onPress { on = pressed }"),
            (".onHover { e => on = e.inside }", ".onHover { on = hovering }"),
            (".onDrag { e => part = e.dx + e.y }", ".onDrag { part = dx + y }"),
            (".onDrag { e => on = e.ended }", ".onDrag { on = ended }"),
            (".onRotate { e => part = e.degrees }", ".onRotate { part = degrees }"),
            (".onScroll { e => part = e.dy }", ".onScroll { part = dy }"),
            (".onMenu { e => if e.keys.shift { n += 1 } }", ".onMenu { if modifiers.contains(\"shift\") { n += 1 } }"),
            (
                ".onScroll { e => on = e.ended || e.keys.alt }",
                ".onScroll { on = phase == \"ended\" || phase == \"cancelled\" || modifiers.contains(\"option\") }",
            ),
            (".onRotate { e => part = e.x + e.y; on = e.ended }", ".onRotate { part = x + y on = ended }"),
            (".onPinch { e => part = e.x + e.y; on = e.ended }", ".onMagnify { part = x + y on = ended }"),
            (".onScroll { e => on = e.precise }", ".onScroll { on = precise }"),
            (".onFocus { e => on = e.focused }", ".onFocus { on = focused }"),
            (".onAccessibilityPress { on = true }", ".onAccessibilityPress { on = true }"),
            (
                ".onAccessibilityAction([\"Away\", words]) { i => n = i }",
                ".accessibilityAction([\"Away\", words]) { n = action }",
            ),
            (".disabled()", ".disabled(true)"),
            (".disabled(on)", ".disabled(on)"),
            (".focusable(false)", ".focusable(false).takesFocus(false)"),
            (".cursor(.hand)", ".cursor(.pointingHand)"),
            (
                ".accessibility(words, role: .button, value: words, hint: words, selected: on)",
                ".accessibility(label: words, role: .button, value: words, help: words, selected: on)",
            ),
            (".accessibility(hidden: true)", ".accessibility(role: .none)"),
        ],
    );
    book.documents(&[(
        "Text { Span(\"x\").link(\"a\") }.onLink { url => words = url }",
        "Text { Span(\"x\").link(\"a\") }.onLink { words = url }",
    )]);
}

pub fn a_view_takes_its_place(book: &mut Book) {
    book.modifiers(
        TEXT,
        &[
            (".frame(width: 100, height: 40)", ".frame(width: 100, height: 40)"),
            (".frame(minWidth: 10, maxWidth: 50%)", ".frame(minWidth: 10, maxWidth: \"50%\")"),
            (".frame(minHeight: 10, maxHeight: 90)", ".frame(minHeight: 10, maxHeight: 90)"),
            (".fillWidth()", ".fillWidth()"),
            (".fillHeight()", ".fillHeight()"),
            (".grow()", ".grow()"),
            (".grow(2)", ".grow(2)"),
            (".priority(2)", ".priority(2)"),
            (".aspect(1.5)", ".aspect(1.5)"),
            (
                ".padding(top: 1, bottom: 2, leading: 3, trailing: 4)",
                ".padding(top: 1, bottom: 2, leading: 3, trailing: 4)",
            ),
            (".margin(h: 5, v: 6)", ".margin(h: 5, v: 6)"),
            (
                ".margin(top: 1, bottom: 2, leading: 3, trailing: 4)",
                ".margin(top: 1, bottom: 2, leading: 3, trailing: 4)",
            ),
            (".padding(on ? 4 : 8)", ".padding(on ? 4.0 : 8.0)"),
            (".margin(n)", ".margin(n)"),
            (".align(.bottomTrailing)", ".textAlign(.trailing)"),
            (".frame(height: 40).align(.top)", ".frame(height: 40).textAlign(.center)"),
            (".alignSelf(.center)", ".alignSelf(.center)"),
            (".hidden()", ".hidden(true)"),
            (".hidden(on)", ".hidden(on)"),
            (".offset(x: 3, y: n)", ".offset(x: 3, y: n)"),
            (".id(\"words\")", ".id(\"words\")"),
        ],
    );
    book.documents(&[
        (
            "VStack(spacing: 4, alignment: .center) { Text(words) }.justify(.end)",
            "VStack(spacing: 4, alignment: .center) { Text(words) }.justify(.end)",
        ),
        (
            "HStack(alignment: .firstBaseline) { Text(words) }.justify(.spaceBetween)",
            "HStack(spacing: 0, alignment: .firstBaseline) { Text(words) }.justify(.spaceBetween)",
        ),
    ]);
}

pub fn a_view_is_turned_and_scaled(book: &mut Book) {
    book.modifiers(
        BOX,
        &[
            (".scale(0.5)", ".scale(0.5)"),
            (".scale(x: 0.5, y: part)", ".scale(x: 0.5, y: part)"),
            (".scale(1, press: 0.9)", ".scale(1).pressScale(0.9)"),
            (".rotation(45)", ".rotation(45)"),
            (".anchor(.topLeading)", ".anchor(.topLeading)"),
            (".transform([1, 0, 0, 1, 5, 6])", ".transform([1, 0, 0, 1, 5, 6])"),
            (".opacity(part)", ".opacity(part)"),
            (".opacity(1, press: 0.4)", ".opacity(1).pressOpacity(0.4)"),
        ],
    );
}

pub fn a_text_has_its_look(book: &mut Book) {
    book.modifiers(
        TEXT,
        &[
            (".font(size: 20, weight: .semibold)", ".font(size: 20, weight: .semibold)"),
            (".font(.heading, size: 20)", ".font(.heading, size: 20)"),
            (".font(20)", ".font(size: 20)"),
            (".font(size: 20, weight: 600, italic: true)", ".font(size: 20, weight: 600).italic()"),
            (".font(design: .monospaced)", ".fontDesign(.monospaced)"),
            (".font(design: .rounded)", ".fontDesign(.rounded)"),
            (".font(design: .serif)", ".fontDesign(.serif)"),
            (".font(digits: .equal)", ".monospaced(.digits)"),
            (".bold()", ".bold()"),
            (".italic()", ".italic()"),
            (".underline()", ".underline()"),
            (".strikethrough()", ".strikethrough()"),
            (".foreground(.accent)", ".foreground(.accent)"),
            (".foreground(on ? .accent : #ff0000)", ".foreground(on ? .accent : \"#ff0000\")"),
            (
                ".foreground(.accent, hover: .warning, press: .text)",
                ".foreground(.accent).hoverTint(.warning).pressTint(.text)",
            ),
            (".lineLimit(2)", ".lineLimit(2)"),
            (".truncation(.middle)", ".truncation(.middle)"),
            (".textAlign(.trailing)", ".textAlign(.trailing)"),
            (".lineHeight(140%)", ".lineHeight(1.4)"),
            (".lineHeight(18)", ".lineHeight(points: 18)"),
            (".textTransition(.push)", ".contentTransition(.push)"),
            (".textTransition(.push(.bottom))", ".contentTransition(.push)"),
            (".textTransition(.push(.top))", ".contentTransition(\"pushUp\")"),
            (
                ".textTransition(.push(on ? .top : .bottom))",
                ".contentTransition((on ? \"top\" : \"bottom\") == \"top\" ? \"pushUp\" : \"push\")",
            ),
            (".textTransition(.fade)", ".contentTransition(.fade)"),
            (".revealsSpoilers(false)", ".revealsSpoilers(false)"),
            (".tooltip(words)", ".tooltip(words)"),
        ],
    );
}

pub fn a_box_has_its_paint(book: &mut Book) {
    book.modifiers(
        BOX,
        &[
            (".background(.card)", ".background(.card)"),
            (".background(#ff000080)", ".background(\"#ff000080\")"),
            (".background(.accent.opacity(0.2))", ".background(.accent, opacity: 0.2)"),
            (".background(color(light: #ffffff, dark: #000000))", ".background(light: \"#ffffff\", dark: \"#000000\")"),
            (
                ".background(.card, hover: .cardHover, press: .accent)",
                ".background(.card).hoverColor(.cardHover).pressColor(.accent)",
            ),
            (".fill(.card)", ".fill(.card)"),
            (".border(.outline)", ".border(.outline, width: 1)"),
            (
                ".border(.outline, 2, hover: .accent, press: .text)",
                ".border(.outline, width: 2).hoverBorder(.accent).pressBorder(.text)",
            ),
            (".border(.outline, background: .inner)", ".border(.outline, width: 1, background: .inner)"),
            (
                ".stroke(.accent, width: 3, cap: .round, join: .bevel, dash: [4, 2])",
                ".border(.accent, width: 3).lineCap(.round).lineJoin(.bevel).dash([4, 2])",
            ),
            (".cornerRadius(8)", ".cornerRadius(8)"),
            (".clip()", ".clip()"),
        ],
    );
}

pub fn a_text_has_spans(book: &mut Book) {
    book.drawings(&[
        (
            "Text { Span(\"Rain \").bold() Span(words).foreground(.warning) Span(\" Share\").underline().link(\"share\") }",
            "Text { Span(\"Rain \").bold() Span(words).foreground(.warning) Span(\" Share\").underline().link(\"share\") }",
        ),
        ("Text { Span(words) Span(image: \"cat\") }", "Text { Span(words) Span(\"\").image(\"cat\") }"),
        ("Text(spans: [Span(text: \"\", image: \"cat\")])", "Text { Span(\"\").image(\"cat\") }"),
        (
            "Text { Span(words).font(size: 20, weight: .thin, italic: true) Span(\"x\").strikethrough().spoiler() Span(\"y\").font(design: .monospaced) }",
            "Text { Span(words).size(20).weight(.thin).italic() Span(\"x\").strikethrough().spoiler() Span(\"y\").mono() }",
        ),
        (
            "Text { for one in all { Span(\"\\(one)\") } if on { Span(\"no\") } else { Span(\"yes\").italic() } }",
            "Text { Span(\"3\") Span(\"5\") Span(\"8\") Span(\"yes\").italic() }",
        ),
        (
            "Text(spans: [Span(text: words, size: 72, weight: .thin), Span(text: \"°\", size: 40, foreground: #ffffffaa, bold: true)])",
            "Text { Span(words).size(72).weight(.thin) Span(\"°\").size(40).foreground(\"#ffffffaa\").bold() }",
        ),
    ]);
}

pub fn views_stand_in_grids_and_rows(book: &mut Book) {
    book.documents(&[
        (
            "Grid(columns: 3) { Text(words) Text(\"b\") }",
            "Grid(3, spacing: 0, rowSpacing: 0) { Text(words) Text(\"b\") }",
        ),
        (
            "Grid(columns: n, spacing: 4, rowSpacing: 2) { Text(words) }",
            "Grid(n, spacing: 4, rowSpacing: 2) { Text(words) }",
        ),
        ("Grid(columns: [.fill, .fill]) { Text(words) }", "Grid(2, spacing: 0, rowSpacing: 0) { Text(words) }"),
        ("Wrap(spacing: 4, rowSpacing: 4) { Text(words) }", "Wrap(4) { Text(words) }"),
        ("ViewThatFits { Text(words) Text(\"a\") }", "ViewThatFits { Text(words) Text(\"a\") }"),
        ("HStack { Text(words) Spacer() Divider() }", "HStack(spacing: 0) { Text(words) Spacer() Divider() }"),
        ("VStack { Group { Text(words) } }", "VStack(0) { Group { Text(words) } }.align(.leading)"),
        ("Surface(\"video\")", "Media(\"video\")"),
        ("Port(\"map\")", "Media(\"map\")"),
        ("Spinner()", "Spinner()"),
        ("Progress(part)", "Progress(part)"),
        ("Progress(3, min: 1, max: 9)", "Progress(3, minValue: 1, maxValue: 9)"),
    ]);
}

pub fn shapes_and_images(book: &mut Book) {
    book.documents(&[
        ("Path(\"M0 0L10 10\").fill(.accent)", "Path(\"M0 0L10 10\").fill(.accent)"),
        ("Path(\"M0 0L10 10\", holes: true).fill(.accent)", "Path(\"M0 0L10 10\").fill(.accent).fillRule(\"evenOdd\")"),
        (
            "Path(\"M0 0L10 10\", box: Size(width: 20, height: 30)).fill(.accent)",
            "Path(\"M0 0L10 10M0 0M20 30\").fill(.accent)",
        ),
        (
            "Path(\"M0 0L10 10\").stroke(.accent, width: 2, to: part)",
            "Path(\"M0 0L10 10\").border(.accent, width: 2).stroke(start: 0, end: part)",
        ),
        ("Circle().fill(.accent)", "Circle().fill(.accent)"),
        ("Image(.cat).fit(.cover)", "Image(\"cat\").contentMode(.fill)"),
        ("Image(.cat).fit(.contain)", "Image(\"cat\").contentMode(.fit)"),
        ("Image(words).fit(.stretch)", "Image(words).contentMode(.stretch)"),
        ("Image(.cat, hover: .dog, press: words)", "Image(\"cat\").hoverImage(\"dog\").pressImage(words)"),
    ]);
}

pub fn lists_and_scrolls(book: &mut Book) {
    let rows = "for one in all key one { Text(\"\\(one)\") }";
    let page = |new: &str, old: &str| (new.replace("ROWS", rows), old.replace("ROWS", rows));
    let cases = [
        page("List(columns: 2, spacing: 3) { ROWS }", "ScrollView { LazyGrid(columns: 2, spacing: 3) { ROWS } }"),
        page("List(columns: .fit(width: 90)) { ROWS }", "ScrollView { LazyGrid(minCellWidth: 90, spacing: 0) { ROWS } }"),
        page("List(columns: 2) { ROWS }", "ScrollView { LazyGrid(columns: 2, spacing: 0) { ROWS } }"),
        page("ScrollView { List(anchor: .start) { ROWS } }", "ScrollView { List { ROWS } }"),
        page("List(anchor: .end) { ROWS }", "ScrollView(anchor: .bottom) { List { ROWS } }"),
        page("List(.horizontal) { ROWS }", "ScrollView(.horizontal) { List(.horizontal) { ROWS } }"),
        page("ScrollView { Text(words) List { ROWS } }", "ScrollView { Text(words) List { ROWS } }"),
        page("ScrollView(.horizontal) { List { ROWS } }", "ScrollView(.horizontal) { ScrollView { List { ROWS } } }"),
        page("ScrollView(.horizontal) { ROWS }", "ScrollView(.horizontal) { ROWS }"),
        page("ScrollView(anchor: .end) { ROWS }", "ScrollView(anchor: .bottom) { ROWS }"),
        page("List { ROWS }.contentInsets(top: 4, bottom: 8)", "ScrollView { List { ROWS } }.contentInsets(top: 4, bottom: 8)"),
        page("List { ROWS }.scrollBar(.hidden)", "ScrollView { List { ROWS } }.scrollIndicators(false)"),
        page("List { ROWS }.scrollBar(top: 4, bottom: 8)", "ScrollView { List { ROWS } }.scrollerInsets(top: 4, bottom: 8)"),
        page("List { ROWS }.elastic(false).grow()", "ScrollView { List { ROWS } }.elastic(false).grow()"),
        (
            "List { for one in all key one { Text(\"\\(one)\").sticky() } }".into(),
            "ScrollView { List { for one in all key one { Text(\"\\(one)\").sticky() } } }".into(),
        ),
        (
            "List { for one in all key one { Text(\"\\(one)\").movable(on) } }".into(),
            "ScrollView { List { for one in all key one { Text(\"\\(one)\").moveDisabled(!on) } } }".into(),
        ),
        (
            "List { for one in all key one { HStack { Text(\"\\(one)\").moveHandle() Text(words).moveHandle(on) } } }".into(),
            "ScrollView { List { for one in all key one { HStack(spacing: 0) { Text(\"\\(one)\").moveHandle() Text(words).moveHandle(on) } } } }".into(),
        ),
        (
            "List { for one in all key one { Text(words).reveal(trailing: [RevealAction(id: \"x\", title: \"Away\", color: .warning, destructive: true)], edge: 4).onReveal { what => say(what) } } }".into(),
            "ScrollView { List { for one in all key one { Text(words).reveal(trailing: [[\"id\": \"x\", \"title\": \"Away\", \"icon\": \"\", \"color\": \"warning\", \"destructive\": true, \"fill\": false]], edge: 4) { emit(\"say\", action) } } } }".into(),
        ),
    ];
    let cases = borrowed(&cases);
    book.documents(&cases[..cases.len() - 1]);
    book.drawings(&cases[cases.len() - 1..]);
}

pub fn a_swipe_has_its_whole_look(book: &mut Book) {
    let new = "ScrollView { Text(words).reveal(leading: [RevealAction(id: \"x\", icon: \"pin\", iconColor: .accent, textColor: .text, fill: true)], trailingInset: 5, style: \"pills\", surface: .card, surfaceRadius: 9, surfaceInset: 2).onReveal { what => say(what) } }";
    let old = "ScrollView { Text(words).reveal(leading: [[\"id\": \"x\", \"icon\": \"pin\", \"iconColor\": \"accent\", \"textColor\": \"text\", \"fill\": true]], trailingInset: 5, style: \"pills\", surface: .card, surfaceRadius: 9, surfaceInset: 2) { emit(\"say\", action) } }";
    book.drawings(&[(new, old)]);
}

pub fn gradients_borders_corners_and_shadows_are_drawn_the_same(book: &mut Book) {
    book.drawings(&[
        (
            "Rectangle().fill(.linear([#ff0000, .accent], angle: 45))",
            "Rect().gradient(colors: [\"#ff0000\", \"accent\"], angle: 45)",
        ),
        ("Rectangle().fill(.linear([#ff0000, #00ff00]))", "Rect().gradient(colors: [\"#ff0000\", \"#00ff00\"])"),
        (
            "Rectangle().background(.linear([#ff0000, #00ff00], stops: [0.2, 0.7], from: .topLeading, to: .bottomTrailing))",
            "Rect().gradient(colors: [\"#ff0000\", \"#00ff00\"], stops: [0.2, 0.7], start: [0, 0], end: [1, 1])",
        ),
        (
            "Rectangle().fill(.radial([#ff0000, #00ff00], center: .top))",
            "Rect().gradient(type: \"radial\", colors: [\"#ff0000\", \"#00ff00\"], center: [0.5, 0])",
        ),
        (
            "Rectangle().fill(.conic([#ff0000, #00ff00], start: 30))",
            "Rect().gradient(type: \"conic\", colors: [\"#ff0000\", \"#00ff00\"], startAngle: 30)",
        ),
        (
            "Rectangle().border(.outline, 1, top: 3, leading: 0)",
            "Rect().border(.outline, top: 3, bottom: 1, leading: 0, trailing: 1)",
        ),
        (
            "Rectangle().cornerRadius(8, topLeading: 2)",
            "Rect().cornerRadius(topLeading: 2, topTrailing: 8, bottomLeading: 8, bottomTrailing: 8)",
        ),
        ("Rectangle().cornerRadius(top: 16)", "Rect().cornerRadius(topLeading: 16, topTrailing: 16)"),
        (
            "Rectangle().cornerRadius(Corners(topLeading: 4, bottomTrailing: 9))",
            "Rect().cornerRadius(topLeading: 4, bottomTrailing: 9)",
        ),
        (
            "Rectangle().cornerRadius(topTrailing: 4, bottomLeading: 9)",
            "Rect().cornerRadius(topTrailing: 4, bottomLeading: 9)",
        ),
        (
            "Rectangle().background(.card).shadow(#00000080, radius: 9, x: 1, y: 2)",
            "Rect().background(.card).shadow(color: \"#00000080\", radius: 9, x: 1, y: 2, opacity: 1)",
        ),
    ]);
}

pub fn views_move_the_same(book: &mut Book) {
    book.movements(&[
        ("Rectangle().frame(width: 10).matchedGeometry(\"box\")", "Rect().frame(width: 10).matchedGeometry(\"box\")"),
        ("Rectangle().animation(.easeOut(0.2), for: .all)", "Rect().animation(duration: 0.2, curve: \"easeOut\")"),
        (
            "Rectangle().animation(.spring(duration: 0.3, bounce: 0.1), for: .color)",
            "Rect().colorAnimation(response: 0.3, bounce: 0.1)",
        ),
        (
            "Rectangle().keyframes(opacity: [1, 0], x: [0, 5], duration: 2, curve: .easeIn, repeat: .forever, reverses: true)",
            "Rect().keyframes(opacity: [1, 0], x: [0, 5], duration: 2, curve: \"easeIn\", repeat: true, autoreverse: true)",
        ),
        (
            "Rectangle().keyframes(scale: [1, 2], duration: 1, curve: .easeOut.delay(0.5))",
            "Rect().keyframes(scale: [1, 2], duration: 1, delay: 0.5, curve: \"easeOut\")",
        ),
        (
            "Rectangle().keyframes(scale: [1, 2], duration: 1, curve: .ease(0.2).delay(0.5))",
            "Rect().keyframes(scale: [1, 2], duration: 1, delay: 0.5, curve: \"default\")",
        ),
        (
            "Rectangle().animation(.easeOut(0.2).delay(0.1), for: .all)",
            "Rect().animation(duration: 0.2, curve: \"easeOut\", delay: 0.1)",
        ),
        (
            "Rectangle().keyframes(scale: [1, 2], duration: 2, repeat: 3)",
            "Rect().keyframes(scale: [1, 2], duration: 2, repeat: 3)",
        ),
        (
            "Rectangle().keyframes(scale: [1, n], duration: 2, reverses: on, restart: n)",
            "Rect().keyframes(scale: [1, n], duration: 2.0, autoreverse: on, restart: n)",
        ),
        (
            "Rectangle().keyframes(x: [-n - 9, n - 9], duration: 1, repeat: .forever, restart: \"\\(n)\")",
            "Rect().keyframes(x: [-n - 9, n - 9], duration: 1.0, repeat: true, restart: \"\\(n)\")",
        ),
    ]);
}

pub fn views_come_and_go_the_same(book: &mut Book) {
    let view = |stack: &str, look: &str| format!("{stack} {{ if !on {{ Text(words){look} }} }}");
    let cases = [
        (".transition(.fade)", ".transition(.fade)"),
        (".transition(.scale(from: 0.4), out: .fade)", ".transition(\"grow@0.4|fade\")"),
        (
            ".transition(.slide(.trailing, by: 40), .easeOut(0.3))",
            ".transition(\"slideRight@40/0.3/easeOut|slideRight@40/0.3/easeOut\")",
        ),
        (".transition(.slide(.top) + .fade)", ".transition(\"slideTopFade|slideTopFade\")"),
    ];
    let cases: Vec<(String, String)> =
        cases.map(|(new, old)| (view("VStack", new), view("VStack(spacing: 0, alignment: .leading)", old))).into();
    book.movements(&borrowed(&cases));
}

pub fn views_turn_around_and_show_a_material(book: &mut Book) {
    book.documents(&[
        (
            "VStack { Text(words) }.direction(.rightToLeft)",
            "VStack(alignment: .leading, spacing: 0) { Text(words) }.layoutDirection(\"rightToLeft\")",
        ),
        (
            "Text(words).direction(on ? .leftToRight : .rightToLeft)",
            "Text(words).layoutDirection(on ? \"leftToRight\" : \"rightToLeft\")",
        ),
        ("Image(.cat).mirrored()", "Image(\"cat\").flipsForRightToLeft()"),
        ("Rectangle().fill(.material(.glass, else: .card))", "Rect().backdrop(material: \"glass\").background(.card)"),
        (
            "Text(words).background(.material(\"glass\", else: #ffffff80))",
            "Text(words).backdrop(material: \"glass\").background(\"#ffffff80\")",
        ),
    ]);
}

pub fn functions_of_text_are_the_old_ones(book: &mut Book) {
    book.lines(&[
        ("words.count()", "words.count()"),
        ("words.isEmpty()", "words.isEmpty()"),
        ("words.contains(\"at\")", "words.contains(\"at\")"),
        ("words.startsWith(\"Ca\")", "words.startsWith(\"Ca\")"),
        ("words.endsWith(\"x\")", "words.endsWith(\"x\")"),
        ("words.indexOf(\"t\")", "words.indexOf(\"t\")"),
        ("words.indexOf(\"t\", from: 3)", "words.indexOf(\"t\", 3)"),
        ("words.substring(1)", "words.substring(1)"),
        ("words.substring(1, to: 3)", "words.substring(1, 3)"),
        ("words.split(\"t\").join(\"-\")", "words.split(\"t\").join(\"-\")"),
        ("words.replace(\"t\", \"p\")", "words.replace(\"t\", \"p\")"),
        ("\" x \".trim()", "\" x \".trim()"),
        ("words.upper() + words.lower()", "words.upper() + words.lower()"),
        ("words.padStart(6) + words.padEnd(8, \".\")", "words.padStart(6) + words.padEnd(8, \".\")"),
        ("words.reverse()", "words.reverse()"),
        ("words.utf16()", "words.utf16()"),
        ("text.digits(words)", "text.digits(words)"),
        ("text.number(\"1,2\") ?? 0", "text.number(\"1,2\") ?? 0"),
        ("int(\"12\") ?? 0", "parseInt(\"12\") ?? 0"),
        ("number(\"1.5\") ?? 0", "parseDouble(\"1.5\") ?? 0"),
        ("l10n(\"Hello\")", "l10n(\"Hello\")"),
        ("l10n(\"Hello\", words, n)", "l10n(\"Hello\", words, n)"),
        ("l10n(\"Members\", count: n)", "l10nPlural(\"Members\", n)"),
    ]);
}

pub fn functions_of_numbers_are_the_old_ones(book: &mut Book) {
    book.lines(&[
        ("abs(0 - n)", "abs(0 - n)"),
        ("round(part) + floor(part) + ceil(part)", "round(part) + floor(part) + ceil(part)"),
        ("min(n, 5) + max(n, 5, 7)", "min(n, 5) + max(n, 5, 7)"),
        ("(all.min() ?? 0) + (all.max() ?? 0)", "(all.min() ?? 0) + (all.max() ?? 0)"),
        ("clamp(n, 2, 4)", "clamp(n, 2, 4)"),
        ("part.fixed(3)", "part.fixed(3)"),
        ("sin(part) + cos(part) + tan(part)", "sin(part) + cos(part) + tan(part)"),
        ("atan2(part, 1) + sqrt(part) + pow(part, 3)", "atan2(part, 1) + sqrt(part) + pow(part, 3)"),
        ("random(7) + random(7, 10)", "random(7) + random(7, 10)"),
    ]);
}

pub fn functions_of_lists_are_the_old_ones(book: &mut Book) {
    book.lines(&[
        (
            "all.count() + (all.first() ?? 0) + (all.last() ?? 0)",
            "all.count() + (all.first() ?? 0) + (all.last() ?? 0)",
        ),
        ("all.at(1) ?? 0", "all[1] ?? 0"),
        ("all.at(9) ?? 0", "all[9] ?? 0"),
        ("all.contains(5)", "all.contains(5)"),
        ("all.indexOf(8)", "all.indexOf(8)"),
        ("all.slice(1).count() + all.slice(0, to: 2).count()", "all.slice(1).count() + all.slice(0, 2).count()"),
        ("range(4).sum() + range(2, 5).sum()", "range(4).sum() + range(2, 5).sum()"),
        ("all.reverse().sort().first() ?? 0", "all.reverse().sort().first() ?? 0"),
        ("[3, 3, 4].unique().count()", "[3, 3, 4].unique().count()"),
        ("zip(all, all).count() + all.chunk(2).count()", "zip(all, all).count() + all.chunk(2).count()"),
        ("all.map((x) => x * 2).sum()", "all.map(x => x * 2).sum()"),
        ("all.filter((x) => x > 3).count()", "all.filter(x => x > 3).count()"),
        ("all.any((x) => x > 7)", "all.any(x => x > 7)"),
        ("all.all((x) => x > 7)", "all.all(x => x > 7)"),
        ("all.find((x) => x > 3) ?? 0", "all.find(x => x > 3) ?? 0"),
        ("all.findIndex((x) => x > 3)", "all.findIndex(x => x > 3)"),
        ("all.count((x) => x > 3)", "all.count(x => x > 3)"),
        ("all.sum((x) => x * n)", "all.sum(x => x * n)"),
        ("all.sortBy((x) => 0 - x).first() ?? 0", "all.sortBy(x => 0 - x).first() ?? 0"),
        ("all.minBy((x) => 0 - x) ?? 0", "all.minBy(x => 0 - x) ?? 0"),
        ("all.maxBy((x) => 0 - x) ?? 0", "all.maxBy(x => 0 - x) ?? 0"),
        ("all.reduce(1, (sum, x) => sum * x)", "all.reduce(1, (sum, x) => sum * x)"),
        (
            "all.groupBy((x) => x > 3 ? \"a\" : \"b\").keys().join()",
            "all.groupBy(x => x > 3 ? \"a\" : \"b\").keys().join()",
        ),
    ]);
}

pub fn the_app_s_language_writes_numbers(book: &mut Book) {
    book.lines(&[
        ("format.number(part)", "format.number(part)"),
        ("format.number(part, digits: 1)", "format.number(part, 1)"),
        ("format.percent(part)", "format.percent(part)"),
        ("format.currency(n, \"EUR\")", "format.currency(n, \"EUR\")"),
        ("format.duration(part)", "format.duration(part)"),
        ("format.duration(part, .units)", "format.duration(part, \"units\")"),
        ("format.duration(part, .clock)", "format.duration(part, \"clock\")"),
        ("format.fileSize(n)", "format.fileSize(n)"),
    ]);
}

pub fn changes_do_what_they_did(book: &mut Book) {
    book.clicks(&[
        ("n = 5", "n = 5"),
        ("n += 2; n *= 3; n -= 1", "n += 2 n *= 3 n -= 1"),
        ("part = part / 2", "part = part / 2"),
        ("on = !on", "on = !on"),
        ("words += \"!\"", "words += \"!\""),
        ("all.append(n)", "all.append(n)"),
        ("all[1] = 7", "all[1] = 7"),
        ("all[0] += 1", "all[0] += 1"),
        ("all.remove(at: 0)", "all.remove(0)"),
        ("let twice = n * 2; n = twice; save(twice)", "let twice = n * 2 n = twice save(twice)"),
        (
            "var sum = 0; for one in all { sum += one }; save(sum)",
            "var sum = 0 for one in all { sum += one } save(sum)",
        ),
        (
            "for one, i in all { if one > 7 { return }; save(one + i) }",
            "for one, i in all { if one > 7 { return } save(one + i) }",
        ),
        ("if n > 2 { return }; n += 1; save(n)", "if n > 2 { return } n += 1 save(n)"),
        (
            "if on { n = 1 } else if n > 1 { n = 9 } else { n += 1 }",
            "if on { n = 1 } else if n > 1 { n = 9 } else { n += 1 }",
        ),
    ]);
}

pub fn timers_do_what_they_did(book: &mut Book) {
    book.clicks(&[
        ("after(0.3) { n += 1 }", "after(0.3) { n += 1 }"),
        ("after(0.3) { save(n) }; n += 1", "after(0.3) { save(n) } n += 1"),
        ("debounce(0.3) { n += 1 }", "debounce(\"a\", 0.3) { n += 1 }"),
        ("throttle(0.3) { n += 1 }", "throttle(\"a\", 0.3) { n += 1 }"),
        ("await sleep(0.2); n += 1", "await time.sleep(200) n += 1"),
        (
            "n += 1; await sleep(0.2); save(n); await sleep(0.2); save(n)",
            "n += 1 await time.sleep(200) save(n) await time.sleep(200) save(n)",
        ),
    ]);
}

pub fn an_animation_carries_what_its_block_changes(book: &mut Book) {
    book.clicks(&[
        ("withAnimation(.linear(0.2)) { n += 1 }", "withAnimation(0.2) { n += 1 }"),
        ("withAnimation(.ease(0.4)) { n += 1 }", "withAnimation(0.4) { n += 1 }"),
    ]);
    book.documents(&[(
        "Text(words).onTap { withAnimation(.ease(0.4)) { n += 1 } }",
        "Text(words).onTap { withAnimation(0.4) { n += 1 } }",
    )]);
}

pub fn a_page_scrolls_and_moves_the_keyboard(book: &mut Book) {
    let rows = "for one in all key one { Text(\"\\(one)\").id(\"\\(one)\").frame(height: 400) }";
    for (new, before) in [
        ("scroll.to(\"list\", .end)", "scroll.to(\"list\", \"bottom\")"),
        ("scroll.to(\"8\")", "scroll.to(\"8\", \"nearest\")"),
        ("scroll.to(\"8\", .nearest)", "scroll.to(\"8\", \"nearest\")"),
        ("scroll.to(\"5\", .center, animated: false)", "scroll.to(\"5\", \"center\", false)"),
        ("scroll.to(\"5\", .start, animated: false)", "scroll.to(\"5\", \"top\", false)"),
        ("scroll.to(\"list\", offset: 90)", "scroll.toOffset(\"list\", 90)"),
    ] {
        let page = format!("ScrollView {{ Button(\"Go\") {{ {before} }} {rows} }}.id(\"list\")");
        book.add(new, scrolled(old(&old_source(&page))).0);
    }
}

pub fn a_selected_check_box_or_switch_is_read_as_checked(book: &mut Book) {
    let views = [
        ("Text(\"Dogs\")", "Text(\"Dogs\")"),
        ("HStack { Text(\"Dogs\") }", "HStack { Text(\"Dogs\") }"),
        ("Button { Text(\"Dogs\") }", "Button { Text(\"Dogs\") }"),
        ("Image(.cat)", "Image(\"cat\")"),
        ("Rectangle().onTap { n = 2 }", "Rect().onTap { n = 2 }"),
    ];
    for role in ["checkBox", "switch"] {
        for (new, before) in views {
            let page = format!("{before}.accessibility(label: \"Cats\", role: \"{role}\", value: n == 1)");
            let case = format!("{new}.accessibility(\"Cats\", role: .{role}, selected: n == 1)");
            book.add(&case, read_out(old(&old_source(&page))).0);
        }
    }
    book.modifiers(
        TEXT,
        &[(".accessibility(role: .radioButton, selected: on)", ".accessibility(role: \"radioButton\", selected: on)")],
    );
}

pub fn a_check_that_cannot_be_read_out_is_refused(book: &mut Book) {
    book.modifiers(
        TEXT,
        &[(
            ".accessibility(role: on ? .link : .button, value: words, selected: on)",
            ".accessibility(role: on ? \"link\" : \"button\", value: words, selected: on)",
        )],
    );
}

pub fn a_line_height_in_percent_is_worked_out(book: &mut Book) {
    book.drawings(&[
        ("Text(words).lineHeight(on ? 140% : 120%)", "Text(words).lineHeight(on ? 1.4 : 1.2)"),
        ("Text(words).lineHeight(n == 1 ? 150% : 120%)", "Text(words).lineHeight(n == 1 ? 1.5 : 1.2)"),
        ("Text(words).lineHeight(100% * 1.5)", "Text(words).lineHeight(1.5)"),
        ("Text(words).lineHeight([100%, 175%][n])", "Text(words).lineHeight(1.75)"),
    ]);
    book.documents(&[("Text(words).lineHeight(on ? 140% : 120%)", "Text(words).lineHeight(on ? 1.4 : 1.2)")]);
}

pub fn children_move_along_a_curve(book: &mut Book) {
    let old = old(
        "title \"Main\"\nmeta structuralAnimation = 0.2\nstate on = false\nVStack(0) { if on { Text(\"a\") } }.align(.leading)\n",
    );
    book.add("the meta of the page", meta_of(&old));
}

pub fn the_app_s_language_writes_dates(book: &mut Book) {
    for (new, before) in [
        ("format.date(now)", "format.date(now)"),
        ("format.date(now, .long)", "format.date(now, \"long\")"),
        ("format.date(now, .short)", "format.date(now, \"short\")"),
        ("format.date(now, .medium)", "format.date(now, \"medium\")"),
        ("format.date(now, .time)", "format.date(now, \"time\")"),
        ("format.date(now, .dateTime)", "format.date(now, \"dateTime\")"),
        ("format.date(now, .relative)", "format.date(now, \"relative\")"),
        ("time.parts(now).offset", "time.dateParts(now).tzOffset"),
        ("format.relativeDate(now, now)", "format.relativeDate(now, now)"),
        ("time.seconds(now)", "now"),
        ("time.parts(now, utc: true).hour", "time.dateParts(now, true).hour"),
        ("time.parts(now).minute", "time.dateParts(now).minute"),
    ] {
        let page = format!(
            "title \"Main\"\nimport format\nimport time\nstate now = 0 from time.now(60000)\nText(\"\\({before})\")\n"
        );
        book.add(new, shown_each(old(&page), 60.0, 2));
    }
}

pub fn sources_of_time_go_on_as_before(book: &mut Book) {
    for (new, before) in [
        ("time.now() from time.now(every: 0.5)", "0 from time.now(500)"),
        ("time.now() from time.now(running: false)", "0 from time.now(1000, false)"),
        ("0 from time.tick(every: 0.25)", "0 from time.tick(250)"),
        ("0 from time.tick(every: 0.25, limit: 3)", "0 from time.tick(250, 3)"),
        ("0 from time.tick(every: 0.25, running: false)", "0 from time.tick(250, 0, 0, false)"),
        ("0 from time.tick(every: 0.25, limit: 9, restart: 2)", "0 from time.tick(250, 9, 2)"),
    ] {
        let page = format!("title \"Main\"\nimport time\nstate t = {before}\nText(\"\\(t)\")\n");
        book.add(new, shown_each(old(&page), 0.3, 6));
    }
}

pub fn lengths_are_whole_pixels_at_every_scale(book: &mut Book) {
    for (new, before) in [
        (".frame(width: 13px, height: 1px)", ".frame(width: 13px, height: 1px)"),
        (".frame(width: 13px + 1px, height: 20px - 3px)", ".frame(width: 13px + 1px, height: 20px - 3px)"),
        (
            ".frame(width: round(20px / 3), height: ceil(20px / 3))",
            ".frame(width: round(20px / 3), height: ceil(20px / 3))",
        ),
        (
            ".frame(width: floor(7px * part), height: max(1px, 0))",
            ".frame(width: floor(7px * part), height: max(1px, 0))",
        ),
        (".padding(h: 3px).offset(y: -1px)", ".padding(h: 3px).offset(y: -1px)"),
        (".border(.accent, 1px)", ".border(.accent, width: 1px)"),
        (
            ".frame(width: 7px > 6px ? 10 : 20, height: 7px == 7px ? 10 : 20)",
            ".frame(width: 7px > 6px ? 10 : 20, height: 7px == 7px ? 10 : 20)",
        ),
        (".frame(width: 10 * (21px / 7px))", ".frame(width: 10 * (21px / 7px))"),
    ] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let page = old_in_pixels(&format!(
                "title \"Main\"\nstate part: number = 0.25\nVStack(0) {{ Rect(){before} }}.align(.leading)\n"
            ));
            book.add(&format!("{new} at {scale}"), at(page, scale));
        }
    }
}

const IN_BOTH_LANGUAGES: [(&str, &str); 14] = [
    ("Text(\"a\")", "Text(\"a\")"),
    ("Text(\"a\").frame(width: 50, height: 30)", "Text(\"a\").frame(width: 50, height: 30)"),
    ("Text(\"a\").margin(7)", "Text(\"a\").margin(7)"),
    ("Text(\"a\").frame(maxWidth: 60).padding(5)", "Text(\"a\").frame(maxWidth: 60).padding(5)"),
    ("Rectangle()", "Rect()"),
    (
        "Text(\"a\") Text(\"bcd\")",
        "VStack(alignment: .leading, spacing: 0) { Text(\"a\") Text(\"bcd\") }.justify(.top)",
    ),
    (
        "VStack { Text(\"a\") Text(\"bcd\") }.justify(.end)",
        "VStack(alignment: .leading, spacing: 0) { Text(\"a\") Text(\"bcd\") }.justify(.bottom)",
    ),
    (
        "HStack { Text(\"a\") Text(\"bcd\").grow() }",
        "HStack(spacing: 0) { Text(\"a\") Text(\"bcd\").grow() }.justify(.leading)",
    ),
    ("ZStack { Text(\"a\") Text(\"bcd\") }", "ZStack { Text(\"a\") Text(\"bcd\") }"),
    ("ScrollView { Text(\"a\") }", "ScrollView { VStack(alignment: .leading, spacing: 0) { Text(\"a\") } }"),
    (
        "List { for n in range(100) key n { Text(\"r\\(n)\") } }",
        "ScrollView { List { for n in range(100) key n { Text(\"r\\(n)\") } } }",
    ),
    (
        "Text(\"a\") List { for n in range(100) key n { Text(\"r\\(n)\") } }.grow()",
        "VStack(alignment: .leading, spacing: 0) { Text(\"a\")
            ScrollView { List { for n in range(100) key n { Text(\"r\\(n)\") } } }.grow() }.justify(.top)",
    ),
    (
        "for n in range(3) key n { Text(\"r\\(n)\") }",
        "VStack(alignment: .leading, spacing: 0) { for n in range(3) key n { Text(\"r\\(n)\") } }.justify(.top)",
    ),
    (
        "for n in range(1) key n { Text(\"r\\(n)\") }",
        "VStack(alignment: .leading, spacing: 0) { for n in range(1) key n { Text(\"r\\(n)\") } }.justify(.top)",
    ),
];

const FORMS_OF_BOTH: [(&str, &str, &str); 8] = [
    ("", "VIEWS", ""),
    ("", "Group { VIEWS }", ""),
    ("state on = true", "if on { VIEWS } else { Text(\"no\") Text(\"no\") }", ""),
    ("state on = false", "if on { Text(\"no\") } else { VIEWS }", ""),
    ("state on = true", "if on { if on { VIEWS } else { Text(\"no\") } }", ""),
    ("state on = true", "if on { Group { VIEWS } }", ""),
    ("", "Inside()", "component Inside() { VIEWS }"),
    (
        "state k = 1",
        "Inside(k: k)",
        "component Inside(k) { let m = k * k + 1  if m == 2 && m < 9 { VIEWS } else { Text(\"no\") Text(\"no\") } }",
    ),
];

pub fn a_page_s_top_level_is_laid_out_as_in_the_old_language(book: &mut Book) {
    for (views, before) in IN_BOTH_LANGUAGES {
        for right_to_left in [false, true] {
            let mut all = FORMS_OF_BOTH.map(|(state, main, others)| {
                let page = format!("{}\n{state}\n{}", others.replace("VIEWS", before), main.replace("VIEWS", before));
                placed(old(&page), right_to_left)
            });
            for (form, one) in FORMS_OF_BOTH.iter().zip(&all) {
                assert_eq!(*one, all[0], "{views} in {form:?}");
            }
            book.add(&top_level_case(views, right_to_left), std::mem::take(&mut all[0]));
        }
    }
}
