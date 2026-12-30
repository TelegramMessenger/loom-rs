use std::collections::{BTreeSet, HashMap};

use loom_compiler::next::keys::{HELD, KEYS, MOD};
use loom_compiler::next::table::*;

use crate::features::NOT_COMPILED;
use crate::instead;
use crate::samples::{Sample, compiled};

const HOST: &str = "enum Cup { small, large }
extern func moment() -> date
extern func price(id: int) -> string
extern async func ask(id: int) -> int
extern source battery(id: int) -> number
extern action copy(text: string)
extern modifier ripple(color: color)
extern string Send
environment name: number = 4

component Page(rows: [int], counts: [string: int], words: [string], maybe: int?) {
    state isOn = false
    state typed = \"\"
    state part = 0.5
    state pick = 1
    state place = Frame()
    state clock: Timer? = nil
    state many = [1, 2]
";

const PLAIN: [(&str, &[&str]); 25] = [
    ("Timer", &["clock"]),
    ("string", &["\"Tea\""]),
    ("bool", &["true", "isOn"]),
    ("int", &["2"]),
    ("number", &["0.5", "part"]),
    ("numeric", &["2", "0.5"]),
    ("ordered", &["2"]),
    ("T", &["1"]),
    ("R", &["0"]),
    ("length", &["4", "1px"]),
    ("extent", &["40", "50%"]),
    ("percent", &["120%"]),
    ("px", &["3px"]),
    ("pxPart", &["3px / 2"]),
    ("color", &[".accent", "#ff8800", "color(light: #ffffff, dark: #000000)"]),
    ("font", &[".heading"]),
    ("image", &[".cat"]),
    ("material", &[".menu"]),
    ("date", &["moment()"]),
    ("[string: T]", &["counts"]),
    ("[T]", &["rows"]),
    ("[string]", &["words"]),
    ("[int]", &["rows"]),
    ("[ordered]", &["rows"]),
    ("[numeric]", &["rows"]),
];

const BOUND: [(&str, &str); 7] = [
    ("bool", "$isOn"),
    ("number", "$part"),
    ("string", "$typed"),
    ("int", "$pick"),
    ("T", "$pick"),
    ("Frame", "$place"),
    ("string | int | T", "$pick"),
];

const SPECIAL: [(&str, &str, &[&str]); 9] = [
    ("l10n", "key", &["\"Send\""]),
    ("onKey", "key", &["\"Escape\"", "\"Mod+N\"", "\"Enter\"", "\"Up\"", "\"N\"", "\"/\"", "\"Shift+A\""]),
    ("lineHeight", "height", &["20", "120%"]),
    ("Path", "data", &["\"M0 0 L8 8\""]),
    ("transform", "matrix", &["[1, 0, 0, 1, 4, 4]"]),
    ("substring", "to", &["3"]),
    ("RadioButton", "option", &["2"]),
    ("Slider", "max", &["10"]),
    ("stops", "stops", &["[0]"]),
];

const PLACES: [&str; 3] = [
    "VStack { Text(\"Milk\")\n@ }",
    "List { for n in many key n { VStack { @ }.frame(height: 90) } }",
    "VStack { if let one = maybe { Text(\"\\(one)\")\n@ } }",
];

const VIEW_SAMPLES: [(&str, &str); 26] = [
    ("VStack", "VStack { Text(\"Tea\") }"),
    ("HStack", "HStack { Text(\"Tea\") }"),
    ("ZStack", "ZStack { Text(\"Tea\") }"),
    ("Grid", "Grid(columns: 2) { Text(\"Tea\") }"),
    ("Wrap", "Wrap { Text(\"Tea\") }"),
    ("Group", "Group { Text(\"Tea\") }"),
    ("ViewThatFits", "ViewThatFits { Text(\"Tea\") }"),
    ("Spacer", "Spacer()"),
    ("Divider", "Divider()"),
    ("Text", "Text(\"Tea\")"),
    ("Rectangle", "Rectangle()"),
    ("Circle", "Circle()"),
    ("Path", "Path(\"M0 0 L8 8\")"),
    ("Image", "Image(.cat)"),
    ("Surface", "Surface(\"video\")"),
    ("Port", "Port(\"web\")"),
    ("ScrollView", "ScrollView { Text(\"Tea\") }"),
    ("List", "List { for n in rows { Text(\"\\(n)\") } }"),
    ("Pager", "Pager($pick) { Text(\"Tea\") }"),
    ("Button", "Button(\"Tea\")"),
    ("Toggle", "Toggle($isOn)"),
    ("CheckBox", "CheckBox($isOn)"),
    ("RadioButton", "RadioButton($pick, 2)"),
    ("Slider", "Slider($part)"),
    ("Progress", "Progress(part)"),
    ("Spinner", "Spinner()"),
];

const MORE_SAMPLES: [(&str, &str); 6] = [
    ("Segments", "Segments($pick) { Option(1) { Text(\"Tea\") } }"),
    ("ComboBox", "ComboBox($pick) { Option(1) { Text(\"Tea\") } }"),
    ("TextField", "TextField($typed)"),
    ("Span", "Text { Span(\"Tea\")@ }"),
    ("for", "List { for n in many key n { Text(\"\\(n)\") }@ }"),
    ("Option", "Segments($pick) { Option(1) { Text(\"Tea\") }@ }"),
];

const HOLDING: [(&str, &str); 5] = [
    ("Text", "Text { Span(\"Tea\") }"),
    ("Button", "Button { Text(\"Tea\") }"),
    ("Toggle", "Toggle($isOn) { Text(\"Tea\") }"),
    ("CheckBox", "CheckBox($isOn) { Text(\"Tea\") }"),
    ("RadioButton", "RadioButton($pick, 2) { Text(\"Tea\") }"),
];

const PAIRS: [(&str, &str); 55] = [
    ("Pager", "Pager($pick) { Text(\"Tea\") if isOn { Text(\"Milk\") } }"),
    ("Pager", "Pager($pick) { Text(\"Tea\") for n in rows { Text(\"\\(n)\") } }"),
    ("Pager", "Pager($pick) { for n in rows key n { if isOn { Text(\"\\(n)\") } } }"),
    ("Pager", "Pager($pick) { for n in rows key n { Text(\"\\(n)\").hidden(isOn) } }"),
    ("Pager", "Pager($pick) { for n in rows key n { Text(\"\\(n)\") Text(\"Milk\") } }"),
    ("Pager", "Pager($pick) { for n in rows key n { for m in rows key m { Text(\"\\(m)\") } } }"),
    ("Pager", "Pager($pick) { Group { Text(\"Tea\") for n in rows key n { Text(\"\\(n)\") } } }"),
    ("Pager", "Pager($pick) { Group { if isOn { for n in rows key n { Text(\"\\(n)\") } } } }"),
    ("Option", "Segments($pick) { Option(1) { Text(\"Tea\") } if let one = maybe { Option(one) { Text(\"Milk\") } } }"),
    ("Option", "Segments($pick) { for n in rows { Option(n) { Text(\"Tea\") } Option(n + 9) { Text(\"Milk\") } } }"),
    ("Option", "Segments($pick) { Option(1) { Text(\"Tea\") } if isOn { Option(2) { Text(\"Milk\") } } }"),
    ("List", "List(isOn ? .horizontal : .vertical) { Text(\"Tea\") }"),
    ("List", "List { VStack { for n in rows { Text(\"\\(n)\") } } }"),
    ("List", "List { for n in rows { if isOn { Text(\"\\(n)\") } } }"),
    ("List", "List { for n in rows { Text(\"\\(n)\").hidden(isOn) } }"),
    ("ScrollView", "ScrollView { ScrollView { Text(\"Tea\") } }"),
    ("ScrollView", "ScrollView(isOn ? .horizontal : .vertical) { Text(\"Tea\") }"),
    ("ScrollView", "state places = [0.0]\nScrollView(offset: $places[0]) { Text(\"Tea\") }"),
    (".geometry", "state places = [Frame()]\nText(\"Tea\").geometry($places[0])"),
    ("after", "state clocks: [Timer?] = [nil]\nText(\"Tea\").onTap { clocks[0] = after(1) { pick = 3 } }"),
    ("every", "state clocks: [Timer?] = [nil]\nText(\"Tea\").onTap { clocks[0] = every(1) { pick = 3 } }"),
    ("debounce", "state clocks: [Timer?] = [nil]\nText(\"Tea\").onTap { clocks[0] = debounce(1) { pick = 3 } }"),
    ("throttle", "state clocks: [Timer?] = [nil]\nText(\"Tea\").onTap { clocks[0] = throttle(1) { pick = 3 } }"),
    ("Text", "state cup: Cup = .small\nText { switch cup { case .small: Span(\"Tea\") else: Span(\"Milk\") } }"),
    ("Text", "Text { if let one = maybe { Span(\"\\(one)\") } }"),
    ("Text", "Text { for n in rows { if isOn { Span(\"\\(n)\") } } }"),
    ("Text", "Text { if isOn { Span(\"Tea\") } else { Span(\"Milk\") } }"),
    (".align", "Text(\"Tea\").align(isOn ? .leading : .trailing)"),
    (".font", "Text(\"12\").font(design: .rounded, digits: .natural)"),
    (".background", "Rectangle().fill(.accent).background(.card)"),
    (".background", "Text(\"Tea\").background(isOn ? .material(.menu, else: .card) : .card)"),
    (".border", "Rectangle().stroke(.accent).border(.card)"),
    (".transition", "if isOn { Text(\"Tea\").transition(.scale + .slide(.top)) }"),
    (".onKey", "Text(\"Tea\").onKey(typed) { pick = 3 }"),
    (".transition", "if isOn { Text(\"Tea\").transition(.slide(pick > 1 ? .top : .bottom)) }"),
    ("Pager", "Pager($typed) { Text(\"Tea\").id(\"a\") }"),
    ("Pager", "Pager($typed) { for word in words key word { Text(word) } }"),
    ("Pager", "Pager($pick) { for n in rows key n { Text(\"\\(n)\") } }"),
    ("CheckBox", "CheckBox(isOn, mixed: true) { Text(\"Tea\") }"),
    (".onTap", "Toggle(isOn).onTap { pick = 3 }.onChange { now => isOn = now }"),
    (".align", "Text(\"Tea\").frame(height: 40).align(.center)"),
    (".align", "Toggle($isOn) { Text(\"Tea\") }.align(.trailing)"),
    (".accessibility", "Toggle($isOn) { Text(\"Tea\") }.accessibility(value: \"3 cups\")"),
    (".accessibility", "Text(\"Tea\").accessibility(role: .checkBox, value: \"3 cups\", selected: isOn)"),
    (".accessibility", "Text(\"Tea\").accessibility(role: .checkBox, selected: isOn)"),
    (".accessibility", "Text(\"Tea\").accessibility(role: isOn ? .link : .button, value: \"3 cups\", selected: true)"),
    (
        ".accessibility",
        "state role: Role = .link\nText(\"Tea\").accessibility(role: role, value: \"3 cups\", selected: true)",
    ),
    (".accessibility", "Slider($part).accessibility(role: .switch, selected: isOn)"),
    (".accessibility", "Toggle($isOn) { Text(\"Tea\") }.accessibility(role: .checkBox)"),
    (".onAccessibilityPress", "Toggle($isOn) { Text(\"Tea\") }.onAccessibilityPress { pick = 3 }"),
    (".onLoadMore", "List(.horizontal) { for n in rows { Text(\"\\(n)\") } }.onLoadMore { pick = 3 }"),
    (".onLoadMore", "List { for n in rows { for m in rows { Text(\"\\(n + m)\") } } }.onLoadMore { pick = 3 }"),
    (
        ".onLoadMore",
        "List { for m in many key m { List { for n in rows { Text(\"\\(n)\") } }.onLoadMore { pick = 3 } } }",
    ),
    (".contentInsets", "List(.horizontal) { for n in rows { Text(\"\\(n)\") } }.contentInsets(top: 4)"),
    (".tint", "Toggle($isOn) { Text(\"Tea\") }.tint(.accent)"),
];

const WORD_PAGES: [(&str, &str); 28] = [
    ("state", "Text(typed)"),
    ("once", "state first = once(maybe ?? 0)\nText(\"\\(first)\").onTap { first += 1 }"),
    ("public", "public func clear() { typed = \"\" }\nText(typed)"),
    (
        "on change of a source",
        "state level = 0.0 from battery(1)\non change(of: level) { old, new => part = new - old }\nText(\"\\(level)\")",
    ),
    ("exclusive", "Text(typed).onTap(exclusive: true) { pick = await ask(1) }"),
    ("latest", "Text(typed).onTap(latest: true) { pick = await ask(1) }"),
    ("switch", "state size: Cup = .small\nswitch size { case .small: Text(\"Tea\") else: Text(\"Milk\") }"),
    ("test", "Text(typed)\n}\ntest \"nothing\" {"),
    ("environment", "Text(\"\\(env.room)\")\n}\nenvironment room: number = 4\ntest \"nothing\" {"),
    ("extern func", "Text(price(1))"),
    ("extern async func", "Text(typed).onTap { pick = await ask(1) }"),
    ("extern source", "state level = 0.0 from battery(1)\nText(\"\\(level)\")"),
    ("extern action", "Text(typed).onTap { copy(typed) }"),
    ("extern modifier", "Text(typed).ripple(.accent)"),
    ("extern color", "Text(typed).foreground(.accent)"),
    ("extern font", "Text(typed).font(.heading)"),
    ("extern image", "Image(.cat)"),
    ("extern material", "Text(typed).background(.material(.menu, else: .card))"),
    ("extern string", "Text(l10n(\"Send\"))"),
    ("after", "Text(typed).onTap { after(1) { pick = 3 } }"),
    ("every", "Text(typed).onTap { clock = every(1) { pick = 3 } }"),
    ("debounce", "Text(typed).onTap { debounce(1) { pick = 3 } }"),
    ("throttle", "Text(typed).onTap { throttle(1) { pick = 3 } }"),
    ("await", "Text(typed).onTap { await sleep(1); pick = 3 }"),
    ("all", "Text(typed).onTap { let both = await all(ask(1), ask(2)); pick = both.sum() }"),
    ("race", "Text(typed).onTap { let one = await race(ask(1), sleep(5)); pick = one ?? 0 }"),
    ("withAnimation", "Text(typed).opacity(part).onTap { withAnimation(.spring) { part = 1 } }"),
    ("try", "Text(typed).onTap { try { pick = await ask(1) } catch { pick = 0 } }"),
];

pub struct Partly {
    of: &'static str,
    pub but: &'static str,
    messages: &'static [Refusal],
}

type Refusal = (&'static str, &'static [&'static str]);

const fn partly(of: &'static str, but: &'static str, messages: &'static [Refusal]) -> Partly {
    Partly { of, but, messages }
}

const ONLY_WHOLE: &str = "into a part of a state";
const TIMER: &[Refusal] = &[("A timer in a part of a state", &["clocks[0] = "])];

const PARTLY: [Partly; 35] = [
    partly(
        "Grid",
        "columns of different widths",
        &[("Columns of different widths", &["columns: [.width(", "columns: [.auto"])],
    ),
    partly(
        "Wrap",
        "another `alignment:` than `.leading`, or two different spacings",
        &[
            ("A Wrap whose rows stand further apart than its views", &["Wrap(spacing: ", "Wrap(rowSpacing: "]),
            ("A Wrap with this alignment", &["alignment: .center", "alignment: .trailing", "alignment: .stretch"]),
        ],
    ),
    partly(
        "Text",
        "`font:` and `digits:` in `spans:`, or a `switch`, an `if let` or a `for` with more than one span among its spans",
        &[
            ("font of a span", &["Span(…, font: "]),
            ("digits of a span", &["Span(…, digits: "]),
            ("This among spans", &["Text { switch "]),
            ("Spans behind an if let", &["Text { if let "]),
            ("A for with more than one span in it", &["Text { for n in rows { if "]),
        ],
    ),
    partly(
        "Option",
        "anything but one plain `Text` in it, behind an `if let`, or two in one `for`",
        &[
            ("An option that isn't one plain text", &["{ Option(1) }"]),
            ("Options behind an if let", &["if let …Option("]),
            ("A for with more than one option in it", &["for …Option(…Option("]),
        ],
    ),
    partly(
        "List",
        "an axis that is worked out, a stack around a `for` without an end, or a row that is only an `if` without `else` or has `.hidden`",
        &[
            ("An axis that is worked out", &["List(isOn ? "]),
            ("This VStack between a List and its `for`", &["List { VStack { for "]),
            ("A row of a List that is only an `if`", &["{ if isOn { "]),
            ("A row of a List that can be hidden", &[".hidden(isOn)"]),
        ],
    ),
    partly(
        "ScrollView",
        "an axis that is worked out, `offset:` into a part of a state, or another around it that scrolls the same way",
        &[
            ("An axis that is worked out", &["ScrollView(isOn ? "]),
            ("A part of a state as this offset", &["offset: $places[0]"]),
            ("This ScrollView scrolls down inside", &["ScrollView { ScrollView {"]),
        ],
    ),
    partly(".geometry", "into a part of a state", &[("A frame in a part of a state", &["$places[0]"])]),
    partly("after", ONLY_WHOLE, TIMER),
    partly("every", ONLY_WHOLE, TIMER),
    partly("debounce", ONLY_WHOLE, TIMER),
    partly("throttle", ONLY_WHOLE, TIMER),
    partly(
        "CheckBox",
        "`mixed:` beside a label, where it only shows its state",
        &[("mixed: on a check box", &["CheckBox(isOn, mixed: …) {"])],
    ),
    partly(
        "Pager",
        "pages with an `.id`, an `if` among the pages, a `for` beside another page or in an `if`, or a `for` without an end whose page is only an `if` without `else`, has `.hidden`, or is several views",
        &[
            ("A Pager whose pages have names", &[".id("]),
            ("A Pager with these pages", &["Pager($pick) { Text(\"Tea\") for ", "{ Text(\"Tea\") if "]),
            ("A page that is only an `if` without `else`", &["key n { if isOn { "]),
            ("A page that can be hidden", &[".hidden(isOn)"]),
            ("A page of several views", &[" Text(\"Milk\") } }"]),
            ("A `for` in the `for` of the pages", &["key n { for "]),
            ("A `for` beside other pages", &["Group { Text(\"Tea\") for "]),
            ("A `for` in an `if` or a `switch`", &["Group { if isOn { for "]),
        ],
    ),
    partly(
        ".align",
        "on a control with a label, up and down in a `Text`, or a place of a `Text` that is worked out",
        &[
            ("A text in the middle of a higher frame", &[".frame(height: 40).align("]),
            (".align on a control with a label", &["Toggle(…}.align("]),
            ("This place of a text in its frame", &[".align(isOn ? "]),
        ],
    ),
    partly(
        ".alignSelf",
        "`.firstBaseline` or `.lastBaseline`",
        &[(" in `.alignSelf`", &[".alignSelf(.firstBaseline)", ".alignSelf(.lastBaseline)"])],
    ),
    partly(
        ".font",
        "`digits: .natural` with a design, or `name`, `digits:` and two of the designs on a `Span`",
        &[
            (".font(name:) of a span", &["Span(….font(.heading"]),
            (".font(digits:) of a span", &["Span(…digits: "]),
            ("This design in a span", &["Span(…design: .serif", "Span(…design: .standard"]),
            ("Digits of their own width in a font with a design", &["design: .rounded, digits: .natural"]),
        ],
    ),
    partly(
        ".foreground",
        "a gradient or a material",
        &[
            ("A gradient here", &[".linear(", ".radial(", ".conic("]),
            ("A material here", &[".material("]),
            (
                "This foreground of a span",
                &[
                    "Span(….linear(",
                    "Span(….radial(",
                    "Span(….conic(",
                    "Span(….material(",
                    "Span(…hover: ",
                    "Span(…press: ",
                ],
            ),
        ],
    ),
    partly(
        ".background",
        "a gradient or a material for `hover:` and `press:`, behind a `Path`, or beside `.fill`",
        &[
            (
                "A gradient here",
                &[
                    "hover: .linear(",
                    "hover: .radial(",
                    "hover: .conic(",
                    "press: .linear(",
                    "press: .radial(",
                    "press: .conic(",
                ],
            ),
            ("A material here", &["hover: .material(", "press: .material(", "? .material("]),
            (".background behind a Path", &["Path(….background("]),
            (".background beside .fill", &[".fill(….background("]),
        ],
    ),
    partly(
        ".border",
        "a gradient or a material, or beside `.stroke`",
        &[
            ("A gradient here", &[".linear(", ".radial(", ".conic("]),
            ("A material here", &[".material("]),
            (".border beside .stroke", &[".stroke(….border("]),
        ],
    ),
    partly(
        ".stroke",
        "a gradient or a material, a dash of more than two numbers, or a part of a `Rectangle` or `Circle`",
        &[
            ("A gradient here", &[".linear(", ".radial(", ".conic("]),
            ("A material here", &[".material("]),
            (
                "A part of the line around this shape",
                &["Rectangle()…from: ", "Rectangle()…to: ", "Circle()…from: ", "Circle()…to: "],
            ),
        ],
    ),
    partly(".scale", "`hover:`", &[(".scale(hover:)", &["hover: "])]),
    partly(".opacity", "`hover:`", &[(".opacity(hover:)", &["hover: "])]),
    partly(
        ".contentAnimation",
        "another curve than `.easeOut` with a fixed time, or on a view inside the page",
        &[
            (
                "Children that move along this curve",
                &[".bezier(", ".ease(", ".easeIn(", ".easeInOut(", ".linear(", ".spring(", "(part)"],
            ),
            (".contentAnimation on a view inside the page", &["VStack {…List {….contentAnimation("]),
        ],
    ),
    partly(
        ".contentInsets",
        "on what scrolls sideways",
        &[(".contentInsets on what scrolls sideways", &["List(.horizontal)"])],
    ),
    partly(
        ".onLoadMore",
        "`.start`, on a list that scrolls sideways or stands in a row, or for a `for` inside a `for`",
        &[
            (".onLoadMore at the start", &[".start"]),
            (".onLoadMore on what scrolls sideways", &["List(.horizontal)"]),
            (".onLoadMore on a list in a row", &["List {…List {"]),
            (".onLoadMore on a list whose rows come from this", &["{ for n in rows { for "]),
        ],
    ),
    partly(
        ".onTap",
        "on a text field, or beside `.onChange`",
        &[(".onTap on a field", &["TextField("]), (".onTap beside .onChange", &[".onTap …}.onChange"])],
    ),
    partly(".onDoubleTap", "`e.inPage` and `e.keys`", &[("This part of the event", &["e.keys", "e.inPage"])]),
    partly(".onLongPress", "a name for what it gets", &[("This part of the event", &["{ e => "])]),
    partly(".onDrag", "`axis:`", &[(".onDrag(axis:)", &["axis: "])]),
    partly(
        ".onKey",
        "a letter or a sign without `Mod`, the key `Menu`, a key that is worked out, `e.repeated`, or on a view inside the page",
        &[
            ("This key here", &["(\"/\")", "(\"N\")", "(\"Shift+A\")", "(\"Menu\")"]),
            ("A key that is worked out", &[".onKey(typed)"]),
            ("This part of the event", &["e.repeated"]),
            (".onKey on a view inside the page", &["VStack {…Text(\"Tea\").onKey("]),
        ],
    ),
    partly(
        ".keyframes",
        "a spring, or a curve that is worked out",
        &[("Keyframes with this curve", &[".spring(", "curve: …part"])],
    ),
    partly(
        ".transition",
        "`.ease`, `.bezier` and springs, a scale and a slide together, or an amount, a side or a time that is worked out",
        &[
            ("A transition with an amount that is worked out", &["from: part", "by: part"]),
            (
                "A transition with this curve",
                &[".bezier(", ".ease(", ".spring(", ".easeIn(part", ".easeOut(part", ".easeInOut(part", ".linear(part"],
            ),
            ("A slide from an edge that is worked out", &[".slide(pick > 1 ? "]),
            ("A scale and a slide together", &[".scale + .slide("]),
        ],
    ),
    partly(
        ".accessibility",
        "`value:` and `role:` on a control with a label, or `selected:` as a check beside `value:` or on a view with a value of its own",
        &[
            ("value: beside selected: on a checkBox", &["role: .checkBox, value: "]),
            ("value: beside selected: with a role that is worked out", &["role: role, value: "]),
            ("selected: with this role on a view that has a value of its own", &["Slider(…role: .switch, selected: "]),
            (".accessibility(value:) on a control", &["Toggle(…value: "]),
            (".accessibility(role:) on a control", &["Toggle(…role: "]),
        ],
    ),
    partly(
        ".onAccessibilityPress",
        "on a control with a label",
        &[(".onAccessibilityPress on a control with a label", &["Toggle(…}.onAcc"])],
    ),
    partly("mix", "two colors", &[("mix", &["foreground(mix("])]),
];

pub fn partly_works(name: &str) -> Option<&'static Partly> {
    PARTLY.iter().find(|partly| partly.of == name && !partly.but.is_empty())
}

fn plain(ty: &str) -> Option<Vec<String>> {
    let found = PLAIN.iter().find(|(name, _)| *name == ty)?;
    Some(found.1.iter().map(|value| (*value).to_owned()).collect())
}

fn values(ty: &str, depth: usize) -> Vec<String> {
    let ty = ty.trim();
    if let Some(mut found) = plain(ty) {
        found.truncate(if depth > 0 && ty == "color" { 1 } else { found.len() });
        return found;
    }
    if ty.contains(" | ") && !ty.starts_with('[') {
        return ty.split(" | ").flat_map(|one| values(one, depth)).collect();
    }
    if let Some(ty) = ty.strip_suffix('?') {
        return values(ty, depth);
    }
    if let Some(item) = ty.strip_prefix('[').and_then(|ty| ty.strip_suffix(']')) {
        return values(item, depth).into_iter().map(|value| format!("[{value}, {value}]")).collect();
    }
    if ty.contains("=>") {
        let given = if ty.starts_with("(R") { "sum, n" } else { "n" };
        let made = match ty.rsplit("=> ").next().unwrap() {
            "bool" => "n > 1",
            "string" => "\"\\(n)\"",
            "R" if given != "n" => "sum + n",
            _ => "n * 2",
        };
        return vec![if given == "n" { format!("n => {made}") } else { format!("({given}) => {made}") }];
    }
    if ty == "paint" && depth > 0 {
        return vec![".accent".into()];
    }
    let shape = SHAPES.iter().find(|shape| shape.name == ty).unwrap_or_else(|| panic!("no value for {ty}"));
    let mut found = if ty == "paint" { vec![".accent".to_owned()] } else { Vec::new() };
    if !shape.fields().is_empty() {
        let given = calls(shape.name, shape.fields(), depth + 1);
        found.extend(given.into_iter().map(|given| format!("{}({given})", shape.name)));
    }
    for choice in shape.choices() {
        if choice.arguments.is_empty() {
            found.push(format!(".{}", choice.name));
        } else {
            let given = calls(choice.name, choice.arguments, depth + 1);
            found.extend(given.into_iter().map(|given| format!(".{}({given})", choice.name)));
        }
    }
    found
}

fn given(of: &str, argument: &Argument, depth: usize) -> Vec<String> {
    let special = SPECIAL.iter().find(|(entry, name, _)| *entry == of && *name == argument.name);
    let mut found = match special {
        Some((.., values)) if argument.binding == Binding::Never || of != "Pager" => {
            values.iter().map(|value| (*value).to_owned()).collect()
        }
        None if argument.binding == Binding::Always => Vec::new(),
        _ => values(argument.types, depth),
    };
    if argument.binding != Binding::Never {
        let bound = BOUND.iter().find(|(ty, _)| *ty == argument.types);
        found.insert(0, bound.unwrap_or_else(|| panic!("no state for {}", argument.types)).1.into());
    }
    let label = if argument.labelled { format!("{}: ", argument.name) } else { String::new() };
    found.iter().map(|value| format!("{label}{value}")).collect()
}

fn calls(of: &str, arguments: &[Argument], depth: usize) -> Vec<String> {
    let is_needed = |argument: &Argument| argument.default == Default::Needed;
    let mut found = Vec::new();
    if arguments.iter().any(is_needed) || arguments.is_empty() {
        let all = arguments.iter().filter(|argument| is_needed(argument));
        found.push(all.map(|argument| given(of, argument, depth)[0].clone()).collect::<Vec<_>>().join(", "));
    }
    for (n, tried) in arguments.iter().enumerate() {
        for value in given(of, tried, depth) {
            let mut all = Vec::new();
            for (other, argument) in arguments.iter().enumerate() {
                if other == n {
                    all.push(value.clone());
                } else if is_needed(argument) || !argument.labelled && other < n && !tried.labelled {
                    all.push(given(of, argument, depth)[0].clone());
                }
            }
            let call = all.join(", ");
            if !found.contains(&call) {
                found.push(call);
            }
        }
    }
    found
}

fn uses(ty: &str, value: &str) -> String {
    match ty {
        "bool" => format!("isOn = {value}"),
        "number" => format!("part = {value}"),
        "int" => format!("pick = {value}"),
        "T" => format!("typed = \"\\({value})\""),
        "string" => format!("typed = {value}"),
        "T?" => format!("pick = {value} ?? 0"),
        "Point" => format!("part = {value}.x"),
        "Keys" => format!("isOn = {value}.shift; isOn = {value}.mod; isOn = {value}.alt"),
        _ => panic!("no use for {ty}"),
    }
}

fn blocks(block: &Block) -> Vec<String> {
    let inside = match block.only.first() {
        Some(&"Option") => "Option(1) { Text(\"Tea\") }",
        Some(&"Span") => "Span(\"Tea\")",
        _ => "Text(\"Tea\")",
    };
    if block.holds == Holds::Views {
        return vec![format!(" {{ {inside} }}")];
    }
    let mut found = vec![" { pick = 3 }".to_owned()];
    let names: Vec<&str> = block.gives.iter().map(|(name, _)| *name).collect();
    for (name, ty) in block.gives {
        let ty = if *ty == "Move<T>" { "Move" } else { ty };
        let fields = SHAPES.iter().find(|shape| shape.name == ty).map(|shape| shape.fields());
        match fields {
            None => found.push(format!(" {{ {} => {} }}", names.join(", "), uses(ty, name))),
            Some(fields) => found.extend(fields.iter().map(|field| {
                format!(" {{ {} => {} }}", names.join(", "), uses(field.types, &format!("{name}.{}", field.name)))
            })),
        }
    }
    found
}

fn written(entry: &Entry, form: &Form) -> Vec<String> {
    let mut arguments: Vec<Argument> = form.arguments.to_vec();
    for state in entry.states {
        let first = form.arguments[0];
        arguments.push(Argument { name: state, labelled: true, default: Default::None, ..first });
    }
    let calls = calls(entry.name, &arguments, 0);
    let Some(block) = &form.block else {
        return calls.iter().map(|call| format!("{}({call})", entry.name)).collect();
    };
    let blocks = blocks(block);
    let with = |call: &str, block: &str| match (call, block) {
        ("", block) if !block.is_empty() => format!("{}{block}", entry.name),
        _ => format!("{}({call}){block}", entry.name),
    };
    let mut found: Vec<String> = calls.iter().map(|call| with(call, &blocks[0])).collect();
    found.extend(blocks[1..].iter().map(|block| with(&calls[0], block)));
    if !block.needed && form.arguments.iter().any(|argument| !argument.labelled) {
        found.push(format!("{}({})", entry.name, calls[0]));
    }
    found
}

fn on(view: &str, modifier: &str) -> String {
    let is_asking = view == "ScrollView" && modifier.starts_with(".onLoadMore");
    let modifier = &match modifier.split_once(") {") {
        _ if !is_asking || modifier.contains("when: isOn") => modifier.to_owned(),
        _ if modifier.contains("when:") => modifier.replace("when: true", "when: isOn"),
        Some((given, rest)) => format!("{given}, when: isOn) {{{rest}"),
        None => modifier.replace(".onLoadMore", ".onLoadMore(when: isOn)"),
    };
    let all = VIEW_SAMPLES.iter().chain(&MORE_SAMPLES);
    let (_, sample) = all.clone().find(|(name, _)| *name == view).unwrap_or_else(|| panic!("no page for {view}"));
    if sample.contains('@') { sample.replace('@', modifier) } else { format!("{sample}{modifier}") }
}

fn shown(result: &str, call: &str) -> String {
    match result {
        "color" => format!("Text(\"Tea\").foreground({call})"),
        "curve" => format!("Text(\"Tea\").animation({call}, for: .all)"),
        "date" => format!("Text(format.date({call}))"),
        "px" => format!("Text(\"Tea\").padding({call})"),
        "bool" => format!("Text({call} ? \"a\" : \"b\")"),
        "DateParts" => format!("Text(\"\\({call}.year)\")"),
        "[string: [T]]" => format!("let made = {call}\nText(\"\\(made.count())\")"),
        list if list.starts_with('[') => format!("Text(\"\\({call}.count())\")"),
        maybe if maybe.ends_with('?') => format!("Text(\"\\({call} ?? 0)\")"),
        _ => format!("Text(\"\\({call})\")"),
    }
}

const EVERYWHERE: [(&str, &str); 1] = [("align", "align(.center)")];

pub fn trials() -> Vec<(String, String)> {
    let mut found = Vec::new();
    let is_there = |entry: &&Entry| !NOT_COMPILED.contains(&entry.name);
    for entry in entries().filter(is_there) {
        for form in entry.forms {
            let calls = written(entry, form);
            let name = if entry.kind == Kind::Modifier { format!(".{}", entry.name) } else { entry.name.to_owned() };
            let mut put = |code: String| found.push((name.clone(), code));
            match entry.kind {
                Kind::View | Kind::Control if entry.name == "Span" => {
                    calls.iter().for_each(|call| put(format!("Text {{ {call} }}")));
                }
                Kind::View | Kind::Control if entry.name == "Option" => {
                    calls.iter().for_each(|call| put(format!("Segments($pick) {{ {call} }}")));
                }
                Kind::View | Kind::Control => {
                    PLACES.iter().for_each(|place| put(place.replace('@', &calls[0])));
                    calls.into_iter().for_each(put);
                }
                Kind::Modifier if entry.name == "environment" => form.on.iter().for_each(|view| {
                    let holding = HOLDING.iter().find(|(name, _)| name == view).map(|(_, code)| format!("{code}@"));
                    let code = holding.unwrap_or_else(|| on(view, "@"));
                    put(code.replace("\"Tea\"", "\"\\(env.name)\"").replace('@', &format!(".{}", calls[0])));
                }),
                Kind::Modifier => {
                    let views: Vec<&str> = if form.on.contains(&"*") {
                        let more = MORE_SAMPLES.iter().take(3);
                        let all = VIEW_SAMPLES.iter().chain(more).map(|(name, _)| *name);
                        all.chain(form.on.iter().copied().filter(|name| *name != "*"))
                            .filter(|name| *name != "Group")
                            .collect()
                    } else {
                        form.on.to_vec()
                    };
                    let first = if views.contains(&"Text") { "Text" } else { views[0] };
                    calls.iter().for_each(|call| put(on(first, &format!(".{call}"))));
                    let plain = calls.iter().find(|call| answer(&on(first, &format!(".{call}"))).is_none());
                    let everywhere = EVERYWHERE.iter().find(|(name, _)| *name == entry.name).map(|(_, call)| *call);
                    let plain = everywhere.unwrap_or(plain.unwrap_or(&calls[0]));
                    if form.on != ANY {
                        let others = views.iter().filter(|view| form.on.contains(view) && **view != first);
                        others.for_each(|view| calls.iter().for_each(|call| put(on(view, &format!(".{call}")))));
                    }
                    if first != "for" {
                        let one = on(first, &format!(".{plain}"));
                        let places = PLACES.iter().filter(|_| form.on != SCROLLS);
                        places.for_each(|place| put(place.replace('@', &one)));
                    }
                    views.iter().filter(|view| **view != first).for_each(|view| put(on(view, &format!(".{plain}"))));
                }
                Kind::Function => calls.iter().for_each(|call| put(shown(form.result, call))),
                Kind::Action | Kind::Async => {
                    let wait = if entry.kind == Kind::Async { "await " } else { "" };
                    let run = |call: &String| match entry.name {
                        "cancel" => "if let clock = clock { cancel(clock) }".to_owned(),
                        _ => format!("{wait}{call}"),
                    };
                    calls.iter().for_each(|call| put(format!("Text(\"Tea\").id(\"Tea\").onTap {{ {} }}", run(call))));
                }
                Kind::Source => {
                    let (first, read) = match form.result {
                        "date" => ("moment()", "Text(format.date(now))"),
                        "number" => ("0.0", "Text(\"\\(now)\")"),
                        _ => ("0", "Text(\"\\(now)\")"),
                    };
                    calls.iter().for_each(|call| put(format!("state now = {first} from {call}\n{read}")));
                }
            }
        }
    }
    for value in ENVIRONMENT {
        let name = format!("env.{}", value.name);
        found.push((name.clone(), shown(value.ty, &name)));
    }
    let held = HELD.iter().map(|(name, _)| *name).chain([MOD]).map(|name| format!("{name}+Enter"));
    let keys = KEYS.iter().map(|(name, _)| (*name).to_owned()).chain(held);
    found.extend(keys.map(|key| (".onKey".into(), format!("Text(\"Tea\").onKey(\"{key}\") {{ pick = 3 }}"))));
    found.extend(PAIRS.iter().map(|(name, code)| ((*name).to_owned(), (*code).to_owned())));
    found
}

fn answer(code: &str) -> Option<String> {
    let text = format!("{HOST}{code}\n}}\n");
    let sample = Sample { at: String::new(), text: &text, steps: Vec::new() };
    compiled(&sample, &HashMap::new()).err()
}

fn without_place(message: &str) -> &str {
    message.lines().next().unwrap()
}

fn is_like(code: &str, page: &str) -> bool {
    let mut rest = code;
    page.split('…').all(|part| match rest.find(part) {
        Some(at) => {
            rest = &rest[at + part.len()..];
            true
        }
        None => false,
    })
}

#[test]
fn what_works_now_compiles_but_for_what_the_list_names() {
    let known = instead::messages();
    let mut failures = Vec::new();
    let mut met = BTreeSet::new();
    let mut told = BTreeSet::new();
    for (name, code) in trials() {
        let refusals = PARTLY.iter().find(|partly| partly.of == name).map_or(&[][..], |partly| partly.messages);
        let Some(message) = answer(&code) else {
            let expected = refusals.iter().filter(|(_, pages)| pages.iter().any(|page| is_like(&code, page)));
            failures.extend(expected.map(|(part, _)| format!("{name} compiles, and not: {part}\n    {code}")));
            continue;
        };
        let message = without_place(&message);
        let named = refusals.iter().find(|(part, _)| message.contains(part));
        if let Some((part, pages)) = named {
            met.extend(pages.iter().filter(|page| is_like(&code, page)).map(|page| (name.clone(), *part, *page)));
            if !pages.iter().any(|page| is_like(&code, page)) {
                failures.push(format!("{name} is refused on another page than those of: {part}\n    {code}"));
                continue;
            }
        }
        match named {
            Some(_) if known.iter().any(|known| known == message) => {}
            _ if !told.insert((name.clone(), message.to_owned())) => {}
            Some(_) => failures.push(format!("instead.md has no row for: {name}, {message}\n    {code}")),
            None => failures.push(format!("{name}: {message}\n    {code}")),
        }
    }
    for partly in &PARTLY {
        for (part, pages) in partly.messages {
            let gone = pages.iter().filter(|page| !met.contains(&(partly.of.to_owned(), *part, **page)));
            failures.extend(gone.map(|page| format!("{} isn't refused any more: {part}, with {page}", partly.of)));
        }
    }
    assert!(failures.is_empty(), "{}\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn every_word_that_works_now_compiles() {
    let mut failures = Vec::new();
    for word in WORDS {
        let page = WORD_PAGES.iter().find(|(name, _)| *name == word.name).map(|(_, page)| *page);
        match page.map(answer) {
            None => failures.push(format!("{} has no page", word.name)),
            Some(message) => failures.extend(message.map(|message| format!("{}: {message}", word.name))),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
