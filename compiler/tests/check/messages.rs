use loom_compiler::next::mistake::Mistake;
use loom_compiler::next::table::{GUESSES, Part};

use crate::support::{Checked, with};

const MARK: char = '«';

fn told(mistake: &Mistake) -> String {
    let notes = mistake.notes.iter().map(|note| note.message.as_str());
    let parts = [mistake.message.as_str()].into_iter().chain(mistake.help.as_deref()).chain(notes);
    parts.collect::<Vec<_>>().join(" / ")
}

fn checked(marked: &str, component: Option<&str>, others: &[(&str, &str)]) -> Checked {
    with(&marked.replace(MARK, ""), component, others)
}

fn tells_in(marked: &str, component: Option<&str>, others: &[(&str, &str)], wanted: &str) {
    let checked = checked(marked, component, others);
    let all: Vec<String> = checked.mistakes.iter().map(told).collect();
    assert_eq!(all, [wanted], "{marked}");
    let place = checked.mistakes[0].place;
    assert_eq!(place.file, 0, "{marked}");
    let at = marked.find(MARK).unwrap_or_else(|| panic!("no place is marked in {marked}"));
    assert_eq!(place.start as usize, at, "{marked}\n{}", checked.told());
}

fn tells(marked: &str, wanted: &str) {
    tells_in(marked, None, &[], wanted);
}

fn page_tells(body: &str, wanted: &str) {
    tells(&format!("component Page(id: int) {{\n    {body}\n}}\n"), wanted);
}

fn row_and_page(row: &str, page: &str) -> String {
    format!("component Row(title: string) {{\n{row}\n}}\ncomponent Page {{\n{page}\n}}\n")
}

fn with_row_tells(row: &str, page: &str, wanted: &str) {
    tells_in(&row_and_page(row, page), Some("Page"), &[], wanted);
}

fn has_no_mistake(text: &str) {
    let checked = with(text, None, &[]);
    assert_eq!(checked.told(), "", "{text}");
}

#[test]
fn the_build_says_which_component_is_the_page() {
    tells(
        "component «Row { Text(\"\") }\ncomponent Card { Text(\"\") }\ncomponent Tasks { Text(\"\") }\n",
        "This file has 3 components, and the build doesn't say which one is the page: Row, Card, Tasks / Name one of them like the file, or give a name with `--component`",
    );
    for text in [
        "component Row { Text(\"\") }\ncomponent Page { Row() }\n",
        "component Page { }\ncomponent Last { Text(\"\") }\n",
    ] {
        assert_eq!(with(text, None, &[]).told(), "", "the file is page.loom");
    }
}

#[test]
fn a_corner_places_only_a_child_of_a_z_stack() {
    let text = "Text(\"a\").alignSelf(@)";
    let in_a = |around: &str, corner: &str| around.replace('#', &text.replace('@', corner));
    for around in [
        "ZStack { # }",
        "ZStack { if id > 0 { # } }",
        "ZStack { if id > 0 { Text(\"\") } else { # } }",
        "ZStack { switch step { case .one: #\nelse: Text(\"\") } }",
        "ZStack { for i in [1] { # } }",
        "ZStack { Group { # } }",
        "ZStack { let b = 1\n# }",
        "VStack { ZStack { Group { Group { # } } } }",
        "#",
        "if id > 0 { # }",
        "Group { # }",
    ] {
        for value in [
            ".topTrailing",
            ".leading",
            ".top",
            ".stretch",
            "id > 0 ? .topLeading : .bottomTrailing",
            "id > 0 ? .top : .bottomLeading",
            "id > 0 ? .top : .leading",
            "id > 0 ? corner : .center",
            "id > 0 ? .top : corner",
            "switch step { case .one: .topLeading\ncase .two: .bottomTrailing }",
            "switch step { case .one: .top\ncase .two: .bottom }",
            "switch step { case .one: .leading\nelse: .trailing }",
            "switch step { case .one: corner\nelse: .center }",
            "corner",
        ] {
            let body = in_a(around, value);
            has_no_mistake(&format!(
                "enum Step {{ one, two }}\nlet corner: Alignment = .bottomLeading\ncomponent Page(id: int, step: Step) {{ {body} }}"
            ));
        }
    }
    let across_components = checked(
        "component Badge { Text(\"1\").alignSelf(.topTrailing) }\ncomponent Card { VStack { content } }\n\
         component Page { VStack { Badge()\nCard { Text(\"a\").alignSelf(.topTrailing) }\n\
         ZStack { Badge().alignSelf(.bottomLeading) } } }",
        Some("Page"),
        &[],
    );
    assert_eq!(across_components.told(), "");
}

#[test]
fn a_corner_elsewhere_is_told_what_to_write() {
    let stands = |corner: &str, parent: &str, help: &str| {
        let a = if parent == "HStack" { "an" } else { "a" };
        format!("`.{corner}` places a child of a `ZStack`, and this stands in {a} `{parent}` / {help}")
    };
    for (corner, up, across) in [
        ("topLeading", "top", "leading"),
        ("topTrailing", "top", "trailing"),
        ("bottomLeading", "bottom", "leading"),
        ("bottomTrailing", "bottom", "trailing"),
    ] {
        for (parent, side) in [("VStack", across), ("HStack", up), ("Button", up)] {
            page_tells(
                &format!("{parent} {{ Text(\"a\").alignSelf(«.{corner}) }}"),
                &stands(corner, parent, &format!("Write `.{side}`")),
            );
        }
    }
    page_tells(
        "ZStack { Text(\"a\").alignSelf(«.topRight) }",
        "There is no Alignment `.topRight` / There is `topLeading`, `top`, `topTrailing`, `leading`, `center`, `trailing`, `bottomLeading`, `bottom` and `bottomTrailing`",
    );
    let elsewhere = "Put it into a `ZStack`, or leave out `.alignSelf`";
    page_tells("ScrollView { Text(\"a\").alignSelf(«.topLeading) }", &stands("topLeading", "ScrollView", elsewhere));
    page_tells("Wrap { Text(\"a\").alignSelf(«.topLeading) }", &stands("topLeading", "Wrap", elsewhere));
    let leading = stands("topLeading", "VStack", "Write `.leading`");
    page_tells("ZStack { VStack { Text(\"a\").alignSelf(«.topLeading) } }", &leading);
    page_tells("VStack { Group { if id > 0 { Text(\"a\").alignSelf(«.topLeading) } } }", &leading);
    page_tells(
        "let to: Alignment = .top\nVStack { Text(\"a\").alignSelf(«to) }",
        "An `Alignment` places a child of a `ZStack`, and this stands in a `VStack` / Give it a `HorizontalAlignment`, such as `.leading` or `.trailing`",
    );
    tells_in(
        "component Badge { Text(\"1\") }\ncomponent Page { HStack { Badge().alignSelf(«.topTrailing) } }",
        Some("Page"),
        &[],
        &stands("topTrailing", "HStack", "Write `.top`"),
    );
}

#[test]
fn a_side_of_another_stack_is_told_what_to_write() {
    let across = "A `VStack` takes `.leading`, `.center`, `.trailing` and `.stretch`";
    let along = "An `HStack` takes `.top`, `.center`, `.bottom` and `.stretch`";
    let button = along.replace("An `HStack`", "A `Button`");
    let (after, before) = (", or put a `Spacer()` after it", ", or put a `Spacer()` before it");
    for (stack, side, of, help) in [
        ("VStack", "top", "an `HStack`", format!("{across}{after}")),
        ("VStack", "bottom", "an `HStack`", format!("{across}{before}")),
        ("HStack", "leading", "a `VStack`", format!("{along}{after}")),
        ("HStack", "trailing", "a `VStack`", format!("{along}{before}")),
        ("Button", "leading", "a `VStack`", button.clone()),
        ("Button", "trailing", "a `VStack`", button.clone()),
    ] {
        let a = if stack == "HStack" { "an" } else { "a" };
        let wanted = format!("`.{side}` places a child of {of}, and this stands in {a} `{stack}` / {help}");
        for body in [
            format!("{stack} {{ Text(\"a\").alignSelf(«.{side}) }}"),
            format!("{stack} {{ Group {{ if id > 0 {{ Text(\"a\").alignSelf(«.{side}) }} }} }}"),
            format!("{stack} {{ Text(\"a\").alignSelf(id > 0 ? .center : «.{side}) }}"),
        ] {
            page_tells(&body, &wanted);
        }
    }
    let both = "VStack { Text(\"a\").alignSelf(id > 0 ? .leading : «.top) }";
    page_tells(both, &format!("`.top` places a child of an `HStack`, and this stands in a `VStack` / {across}{after}"));

    let across = "A `VStack` takes `.leading`, `.center` and `.trailing`, or write `.justify";
    let along = "An `HStack` takes `.top`, `.center` and `.bottom`, or write `.justify";
    let button = "A `Button` takes `.top`, `.center` and `.bottom`";
    for (stack, side, of, help) in [
        ("VStack", "top", "an `HStack`", format!("{across}(.start)`")),
        ("VStack", "bottom", "an `HStack`", format!("{across}(.end)`")),
        ("HStack", "leading", "a `VStack`", format!("{along}(.start)`")),
        ("HStack", "trailing", "a `VStack`", format!("{along}(.end)`")),
        ("Button", "leading", "a `VStack`", button.to_owned()),
        ("VStack", "topLeading", "a `ZStack`", "Write `.leading`".to_owned()),
        ("VStack", "topTrailing", "a `ZStack`", "Write `.trailing`".to_owned()),
        ("VStack", "bottomLeading", "a `ZStack`", "Write `.leading`, and add `.justify(.end)`".to_owned()),
        ("VStack", "bottomTrailing", "a `ZStack`", "Write `.trailing`, and add `.justify(.end)`".to_owned()),
        ("HStack", "topLeading", "a `ZStack`", "Write `.top`".to_owned()),
        ("HStack", "topTrailing", "a `ZStack`", "Write `.top`, and add `.justify(.end)`".to_owned()),
        ("HStack", "bottomLeading", "a `ZStack`", "Write `.bottom`".to_owned()),
        ("HStack", "bottomTrailing", "a `ZStack`", "Write `.bottom`, and add `.justify(.end)`".to_owned()),
        ("Button", "topLeading", "a `ZStack`", "Write `.top`".to_owned()),
        ("Button", "bottomTrailing", "a `ZStack`", "Write `.bottom`".to_owned()),
    ] {
        let a = if stack == "HStack" { "an" } else { "a" };
        let wanted =
            |what: &str| format!("`.{side}` places the children of {of}, and {what} is {a} `{stack}` / {help}");
        page_tells(&format!("{stack} {{ Text(\"a\") }}.align(«.{side})"), &wanted("this"));
        page_tells(&format!("{stack} {{ Text(\"a\") }}.align(id > 0 ? .center : «.{side})"), &wanted("this"));
        tells_in(
            &format!(
                "component Card {{ {stack} {{ content }} }}\ncomponent Page {{ Card {{ Text(\"a\") }}.align(«.{side}) }}"
            ),
            Some("Page"),
            &[],
            &wanted("`Card`"),
        );
    }
}

#[test]
fn a_side_is_right_where_the_stack_takes_it_or_isn_t_known() {
    for (body, sides) in [
        ("VStack { Text(\"a\").alignSelf(@) }", "leading center trailing stretch"),
        ("HStack { Text(\"a\").alignSelf(@) }", "top center bottom stretch"),
        ("Toggle($isOn) { Text(\"a\").alignSelf(@) }", "top center bottom stretch"),
        ("Button { Text(\"a\").alignSelf(@) }", "top center bottom stretch"),
        ("ScrollView { Text(\"a\").alignSelf(@) }", "leading top bottom"),
        ("List { Text(\"a\").alignSelf(@) }", "leading top bottom"),
        ("Card { Text(\"a\").alignSelf(@) }", "leading top bottom topLeading"),
        ("Text(\"a\").alignSelf(@)", "leading top bottom topLeading"),
        ("VStack { Text(\"a\") }.align(@)", "leading center trailing"),
        ("HStack { Text(\"a\") }.align(@)", "top center bottom"),
        ("Button { Text(\"a\") }.align(@)", "top center bottom"),
        ("ZStack { Text(\"a\") }.align(@)", "leading top bottomTrailing"),
        ("Rectangle().align(@)", "leading top bottomTrailing"),
        ("Either(on: true).align(@)", "leading top bottomTrailing"),
    ] {
        for side in sides.split(' ') {
            let body = body.replace('@', &format!(".{side}"));
            let page = format!(
                "component Card {{ VStack {{ content }} }}\n\
                 component Either(on: bool) {{ if on {{ VStack {{ Divider() }} }} else {{ HStack {{ Divider() }} }} }}\n\
                 component Page {{ state isOn = true\n{body} }}"
            );
            let told_all: Vec<_> = checked(&page, Some("Page"), &[]).mistakes.iter().map(told).collect();
            assert_eq!(told_all, [""; 0], "{page}");
        }
    }
    has_no_mistake("let up: VerticalAlignment = .top\ncomponent Page { VStack { Text(\"a\").alignSelf(up) } }");
    has_no_mistake("let up: Alignment = .top\ncomponent Page { VStack { Text(\"a\") }.align(up) }");
}

#[test]
fn a_child_can_t_line_up_its_text_on_its_own_yet() {
    for side in ["firstBaseline", "lastBaseline"] {
        let wanted =
            format!("`.{side}` in `.alignSelf` doesn't work / Line up all children: `HStack(alignment: .{side})`");
        for stack in ["HStack", "VStack", "ZStack", "Button", "ScrollView"] {
            page_tells(&format!("{stack} {{ Text(\"a\").alignSelf(«.{side}) }}"), &wanted);
        }
        page_tells(&format!("Text(\"a\").alignSelf(id > 0 ? .top : «.{side})"), &wanted);
        has_no_mistake(&format!("component Page {{ HStack(alignment: .{side}) {{ Text(\"a\") }} }}"));
    }
}

#[test]
fn a_control_places_what_it_holds_as_a_button_does() {
    let along = "takes `.top`, `.center`, `.bottom` and `.stretch`";
    for (view, sign) in [("Toggle", ""), ("CheckBox", ""), ("RadioButton", ", 1")] {
        let state = if view == "RadioButton" { "state on = 1" } else { "state on = true" };
        let page =
            |side: &str| format!("component Page {{ {state}\n{view}($on{sign}) {{ Text(\"a\").alignSelf({side}) }} }}");
        let stands = format!("this stands in a `{view}`");
        tells(
            &page("«.leading"),
            &format!("`.leading` places a child of a `VStack`, and {stands} / A `{view}` {along}"),
        );
        tells(
            &page("«.topLeading"),
            &format!("`.topLeading` places a child of a `ZStack`, and {stands} / Write `.top`"),
        );
    }
}

#[test]
fn a_side_inside_a_call_or_a_comparison_has_all_its_names() {
    let page = |argument: &str| {
        format!(
            "component Page(m: Alignment) {{\nfunc takes(a: Alignment) -> Alignment = m\n\
             VStack {{ Text(\"a\") }}.align({argument}) }}\n"
        )
    };
    for argument in ["takes(«.tpo)", "m == «.tpo ? .leading : .center"] {
        tells(&page(argument), "There is no Alignment `.tpo` / Write `.top`");
    }
}

#[test]
fn a_component_with_a_justify_inside_isn_t_told_to_write_one() {
    let row = |row: &str| format!("VStack {{ Text(title) }}{row}");
    let told = |help: &str| {
        format!("`.bottomLeading` places the children of a `ZStack`, and `Row` is a `VStack` / Write `.leading`{help}")
    };
    let page = "Row(title: \"a\").align(«.bottomLeading)";
    with_row_tells(&row(".justify(.center)"), page, &told(""));
    with_row_tells(&row(""), page, &told(", and add `.justify(.end)`"));
}

#[test]
fn a_stack_with_a_justify_isn_t_told_to_write_one() {
    let across = "A `VStack` takes `.leading`, `.center` and `.trailing`";
    let top = format!("`.top` places the children of an `HStack`, and this is a `VStack` / {across}");
    page_tells("VStack { Text(\"a\") }.align(«.top).justify(.center)", &top);
    page_tells("VStack { Text(\"a\") }.justify(.center).align(«.top)", &top);
    page_tells(
        "VStack { Text(\"a\") }.align(«.bottomLeading).justify(.center)",
        "`.bottomLeading` places the children of a `ZStack`, and this is a `VStack` / Write `.leading`",
    );
}

#[test]
fn a_misspelled_side_gets_the_sides_of_its_stack() {
    let across = "There is `leading`, `center`, `trailing` and `stretch`";
    let along = "There is `top`, `center`, `bottom` and `stretch`";
    for (stack, value, ty, help) in [
        ("VStack", "«.leadng", "HorizontalAlignment", "Write `.leading`"),
        ("VStack", "«.left", "HorizontalAlignment", across),
        ("VStack", "id > 0 ? .leading : «.rigth", "HorizontalAlignment", across),
        ("HStack", "«.botom", "VerticalAlignment", "Write `.bottom`"),
        ("HStack", "«.leadng", "VerticalAlignment", along),
        ("Button", "«.topp", "VerticalAlignment", "Write `.top`"),
        ("ScrollView", "«.leadng", "HorizontalAlignment", "Write `.leading`"),
        ("ScrollView", "«.left", "HorizontalAlignment", across),
        ("ScrollView", "id > 0 ? .top : «.botom", "VerticalAlignment", "Write `.bottom`"),
        ("ZStack", "«.leadng", "Alignment", "Write `.leading`"),
    ] {
        let wrong = value.split('«').nth(1).unwrap();
        page_tells(
            &format!("{stack} {{ Text(\"a\").alignSelf({value}) }}"),
            &format!("There is no {ty} `{wrong}` / {help}"),
        );
    }
}

#[test]
fn a_text_that_the_app_lacks_gets_the_nearest_name() {
    let tells = |declared: &str, name: &str, help: &str| {
        let source = format!("{declared}\ncomponent Page {{\n    Text(l10n(«\"{name}\"))\n}}\n");
        tells(&source, &format!("There is no string `{name}` / {help}"));
    };
    let declared = "extern string Sent, Send, Cancel";
    tells(declared, "Sen", "Write `\"Send\"`");
    tells("extern string Send, Sent, Cancel", "Sen", "Write `\"Send\"`");
    tells(declared, "sent", "Write `\"Sent\"`");
    tells(declared, "Close", "Write `extern string Close`, if the app has it");
}

#[test]
fn a_text_that_only_the_page_declares_is_unknown_in_the_file_it_imports() {
    let page = "import \"./other.loom\"\nextern string Page\ncomponent Page { Other() }\n";
    let told = |key: &str| {
        let other = format!("extern string Other\ncomponent Other() {{ Text(l10n(\"{key}\")) }}\n");
        with(page, Some("Page"), &[("other.loom", &other)]).mistakes.iter().map(told).collect::<Vec<_>>()
    };
    let unknown =
        |key: &str| vec![format!("There is no string `{key}` / Write `extern string {key}`, if the app has it")];
    assert_eq!(told("Other"), Vec::<String>::new());
    assert_eq!(told("Page"), unknown("Page"));
    assert_eq!(told("Pag"), unknown("Pag"));
}

#[test]
fn a_name_with_a_capital_is_warned_about() {
    let warns = |page: &str, what: &str, help: &str| {
        let wanted = format!("The name of {what} starts with a small letter / {help}");
        tells_in(page, Some("Page"), &[], &wanted);
        let all = checked(page, Some("Page"), &[]);
        assert!(!all.mistakes[0].is_error() && all.page.is_some(), "{page}");
    };
    let text = "Text(\"\\(Count)\")";
    let on = |action: &str| format!("Button(\"\").onTap {{ {action} }}");
    for (page, what) in [
        (format!("component Page {{ state «Count = 0\n{text} }}"), "a state"),
        (format!("component Page {{ let «Count = 0\n{text} }}"), "a `let`"),
        (format!("let «Count = 0\ncomponent Page {{ {text} }}"), "a `let`"),
        (format!("component Page {{ if true {{ let «Count = 0\n{text} }} }}"), "a `let`"),
        (format!("component Page(«Count: int) {{ {text} }}"), "a parameter"),
        (format!("component Page($«Count: int) {{ {text}\n{} }}", on("Count += 1")), "a parameter"),
        ("func one(«Count: int) -> int = Count + 1\ncomponent Page { Text(\"\\(one(1))\") }".to_owned(), "a parameter"),
        ("func «Total() -> int = 1\ncomponent Page { Text(\"\\(Total())\") }".to_owned(), "a function"),
        (
            format!("component Page {{ func «Total() {{ emit done() }}\nevent done()\n{} }}", on("Total()")),
            "a function",
        ),
        (format!("component Page {{ event «Count()\n{} }}", on("emit Count()")), "an event"),
        ("type Box { «Count: int }\ncomponent Page(box: Box) { Text(\"\\(box.Count)\") }".to_owned(), "a field"),
        ("extern func «Total() -> int\ncomponent Page { Text(\"\\(Total())\") }".to_owned(), "a function"),
        (format!("extern action «Total()\ncomponent Page {{ {} }}", on("Total()")), "an action"),
        (
            "extern source «Total() -> int\ncomponent Page { state a = 0 from Total()\nText(\"\\(a)\") }".to_owned(),
            "a source",
        ),
        (format!("component Page {{ event done(«Count: int)\n{} }}", on("emit done(1)")), "a parameter"),
        (format!("component Page {{ for «Count in [1, 2] {{ {text} }} }}"), "a value"),
        ("component Page { Text(\"\\([1].map(«Count => Count + 1).count())\") }".to_owned(), "a parameter"),
        (format!("component Page {{ state a = 0\n{} }}", on("var «Count = 1\nCount += 1\na = Count")), "a `var`"),
    ] {
        let better = if page.contains("«Total") { "total" } else { "count" };
        warns(&page, what, &format!("Write `{better}`"));
    }
    for (name, better) in [
        ("URL", "url"),
        ("URLText", "urlText"),
        ("URLs", "urls"),
        ("IDsSeen", "idsSeen"),
        ("USize", "uSize"),
        ("MAX_SIZE", "max_size"),
        ("Имя", "имя"),
        ("X", "x"),
    ] {
        let page = format!("component Page {{ let «{name} = 0\nText(\"\\({name})\") }}");
        warns(&page, "a `let`", &format!("Write `{better}`"));
    }
}

#[test]
fn a_type_that_never_ends_is_refused() {
    let page = "\ncomponent Page { Text(\"\") }";
    let list = "`Node` would hold itself without an end / Hold a list `[Node]`, or `Node?`, which may be `nil`";
    let case = "`Tree` would hold itself without an end / Add a case that holds nothing";
    tells(&format!("type «Node {{ next: Node }}{page}"), list);
    tells(&format!("type «Node {{ next: Tree }}\nenum Tree {{ a(Node), b(Node) }}{page}"), list);
    tells(&format!("enum «Tree {{ a(Tree) }}{page}"), case);
    tells(&format!("type Holder {{ tree: Tree }}\nenum «Tree {{ a(Tree) }}{page}"), case);
    tells(&format!("type Holder {{ node: Node }}\ntype «Node {{ next: Tree }}\nenum Tree {{ a(Node) }}{page}"), list);
    tells(&format!("enum «Tree {{ a(Node), b(Tree) }}\ntype Node {{ id: int, of: Tree }}{page}"), case);
    for ends in [
        "enum Tree { a(Tree), leaf }",
        "enum Tree { a(Tree), b(string) }",
        "enum Tree { a([Tree]) }",
        "enum Tree { a(Tree?) }",
        "enum Tree { a(Node), b(int) }\ntype Node { left: Tree, right: Tree }",
        "type Node { next: Node?, all: [Node], named: [string: Node] }",
        "type A { b: B, c: B }\ntype B { c: C, d: C }\nenum C { a(D), b(D) }\ntype D { id: int }",
    ] {
        has_no_mistake(&format!("{ends}{page}"));
    }
}

#[test]
fn a_space_or_a_slot_with_a_capital_is_warned_about() {
    tells_in(
        "import «Parts from \"./parts.loom\"\ncomponent Page { Text(\"\\(Parts.size)\") }",
        None,
        &[("parts.loom", "let size = 1\n")],
        "The name of an import starts with a small letter / Write `parts`",
    );
    tells(
        "extern library «People { func greet() -> string }\ncomponent Page { Text(People.greet()) }",
        "The name of a library starts with a small letter / Write `people`",
    );
    tells(
        "component Page { slot «Side { Text(\"\") } }",
        "The name of a slot starts with a small letter / Write `side`",
    );
    tells(
        "component Page { slot side { Text(\"\") }\nslot «Side { Text(\"\") } }",
        "The name of a slot starts with a small letter / Choose another name that starts small, since `side` is taken",
    );
}

#[test]
fn a_small_name_that_is_taken_is_not_the_help() {
    for (declares, name) in [
        ("let count = 1\nlet «Count = count", "Count"),
        ("let «If = 1", "If"),
        ("let «Round = round(1.5)", "Round"),
        ("let «Env = 1", "Env"),
        ("func total() -> int = 1\nlet «Total = total()", "Total"),
        ("event total()\nlet «Total = 1\nButton(\"\").onTap { emit total() }", "Total"),
    ] {
        let small = name.to_lowercase();
        page_tells(
            &format!("{declares}\nText(\"\\({name})\")"),
            &format!(
                "The name of a `let` starts with a small letter / Choose another name that starts small, since `{small}` is taken"
            ),
        );
    }
    tells(
        "type Box { «Count: int, id: int }\ncomponent Page(box: Box, count: int) { Text(\"\\(box.Count + box.id + count)\") }",
        "The name of a field starts with a small letter / Write `count`",
    );
    tells(
        "func «Count() -> int = 1\ncomponent Page { Text(\"\\(Count())\") }",
        "The name of a function starts with a small letter / Choose another name that starts small, since `count` is taken",
    );
    page_tells(
        "let «Count = [1].count()\nText(\"\\(Count)\")",
        "The name of a `let` starts with a small letter / Write `count`",
    );
}

#[test]
fn a_small_name_elsewhere_is_not_taken() {
    let warns = |page: &str, what: &str, better: &str| {
        tells_in(page, Some("Page"), &[], &format!("The name of {what} starts with a small letter / Write `{better}`"));
    };
    let text = "Text(Title)";
    warns(
        &format!("component Row(«Title: string) {{ {text} }}\ncomponent Page(title: string) {{ Row(Title: title) }}"),
        "a parameter",
        "title",
    );
    warns(
        "func one(«X: int) -> int = X\nfunc two(x: int) -> int = x\ncomponent Page { Text(\"\\(one(1) + two(1))\") }",
        "a parameter",
        "x",
    );
    warns(
        "component Page { func one(«X: int) -> int = X\nfunc two(x: int) -> int = x\nText(\"\\(one(1) + two(1))\") }",
        "a parameter",
        "x",
    );
    let taken = "Choose another name that starts small, since `x` is taken";
    tells(
        "component Page { state x = 0\nfunc one(«X: int) -> int = X + x\nText(\"\\(one(1))\") }",
        &format!("The name of a parameter starts with a small letter / {taken}"),
    );
}

#[test]
fn the_name_that_is_offered_is_free() {
    let told = |page: &str, others: &[(&str, &str)]| {
        let checked = checked(page, None, others);
        assert!(checked.page.is_some(), "{page}\n{}", checked.told());
        checked.mistakes.iter().map(|one| one.help.clone().unwrap_or_default()).collect::<Vec<_>>()
    };
    let taken = |name: &str| format!("Choose another name that starts small, since `{name}` is taken");
    let two = "let Count = 1\nlet COUNT = 2\ncomponent Page { Text(\"\\(Count + COUNT)\") }";
    assert_eq!(told(two, &[]), ["Write `count`".to_owned(), taken("count")]);
    let fields =
        "type Box { Count: int, COUNT: int }\ncomponent Page(box: Box) { Text(\"\\(box.Count + box.COUNT)\") }";
    assert_eq!(told(fields, &[]), ["Write `count`".to_owned(), taken("count")]);
    let sizes = [("parts.loom", "let Size = 1\n")];
    let page = "import \"./parts.loom\"\nlet size = 2\ncomponent Page { Text(\"\\(Size + size)\") }";
    assert_eq!(told(page, &sizes), [taken("size")]);
    let page = "import parts from \"./parts.loom\"\nlet size = 2\ncomponent Page { Text(\"\\(parts.Size + size)\") }";
    assert_eq!(told(page, &sizes), ["Write `size`"]);
    let page = "import Max from \"./parts.loom\"\ncomponent Page { Text(\"\\(max(1, 2) + Max.size)\") }";
    let small_size = [("parts.loom", "let size = 1\n")];
    assert_eq!(told(page, &small_size), [taken("max")]);
    let imports = |names: &str, uses: &str| format!("{names}component Page {{ Text(\"\\({uses})\") }}");
    let count = "import Count from \"./parts.loom\"\n";
    for called in ["[1].count()", "[1].count ()", "[1]. count()", "[1]\n.count()"] {
        assert_eq!(told(&imports(count, &format!("{called} + Count.size")), &small_size), [taken("count")], "{called}");
    }
    assert_eq!(told(&imports(count, "Count.size"), &small_size), ["Write `count`"]);
    let two = "import Max from \"./parts.loom\"\nimport MAX from \"./parts.loom\"\n";
    assert_eq!(told(&imports(two, "Max.size + MAX.size"), &small_size), ["Write `max`".to_owned(), taken("max")]);
    let beside = "import Size from \"./parts.loom\"\nlet SIZE = 1\n";
    let once = ["Write `size`".to_owned(), taken("size")];
    assert_eq!(told(&imports(beside, "Size.size + SIZE"), &small_size), once);
    let sizes = [("a.loom", "let Size = 1\n"), ("b.loom", "let SIZE = 1\n")];
    for page in ["import \"./a.loom\"\nimport \"./b.loom\"\n", "import \"./b.loom\"\nimport \"./a.loom\"\n"] {
        let checked = checked(&imports(page, "Size + SIZE"), None, &sizes);
        let help = |name: &str| {
            let of = checked.mistakes.iter().find(|one| checked.files.written(one.place) == name);
            of.and_then(|one| one.help.clone()).unwrap()
        };
        assert_eq!([help("Size"), help("SIZE")], once, "{page}");
    }
}

#[test]
fn names_that_may_have_a_capital_have_no_warning() {
    has_no_mistake(
        "enum Step { Open, Done }\nextern color Accent\nfunc start<T>(all: [T]) -> T? = all.first()\n\
         component Page(step: Step) { let 名 = 1\nlet _A = 2\n\
         Text(\"\\(名 + _A + (start([1]) ?? 0))\").foreground(step == .Open ? .Accent : .white) }\n",
    );
}

#[test]
fn only_the_page_declares_an_event_that_every_view_has() {
    with_row_tells(
        "event «tap()\nButton(title).onTap { emit tap() }",
        "event done()\nRow(\"a\")\nButton(\"b\").onTap { emit done() }",
        "Every view has `.onTap` already, so only the page can declare an event `tap` / Choose another name, such as `picked`",
    );
    has_no_mistake("component Page { event tap()\nButton(\"a\").onTap { emit tap() } }");
    tells_in(
        "import \"./profile.loom\"\ncomponent Page { «Profile() }\n",
        None,
        &[("profile.loom", "component Profile { event tap()\nButton(\"a\").onTap { emit tap() } }\n")],
        "Profile sends `tap` to the app, and every view has `.onTap` already, so Profile can't be used here / Rename the event in Profile, such as `picked` / It is declared here",
    );
}

#[test]
fn an_event_is_heard_by_its_name_and_once() {
    let row = "event open(id: int)\nButton(title).onTap { emit open(1) }";
    with_row_tells(row, "Row(\"a\").«onOpne { id => }", "Row sends no event `opne` / It has `.onOpen`");
    with_row_tells(
        row,
        "Row(\"a\").onOpen { id => }.«onOpen { id => }",
        "Row's `open` is heard twice here / It is heard here first",
    );
    tells_in(
        "component Row { event open(id: int)\nButton(\"\").onTap { emit open(1) } }\n\
         component Link { event open(url: string)\nButton(\"\").onTap { emit open(\"\") } }\n\
         component Page { VStack { Row()\n«Link() } }\n",
        Some("Page"),
        &[],
        "Page would send two events called `open`: `open(id: int)` from Row, and `open(url: string)` from Link / Hear one of them here, or rename it / One is declared here / The other one is here",
    );
    page_tells(
        "event open()\nevent «Open()\nButton(\"\").onTap { emit open()\nemit Open() }",
        "Both would be heard with `.onOpen` / Rename one of them / `open` is the other one",
    );
    page_tells("event «open()\nText(\"\")", "Page never sends `open`");
    with_row_tells(
        row,
        "on «open(id) { }\nRow(\"a\")",
        "A component hears another one's event where it uses it / Write `Row(…).onOpen { id => … }`",
    );
}

#[test]
fn a_slot_is_filled_by_its_name() {
    page_tells(
        "slot «side",
        "Nobody can fill `side`, since this component is the page / Write what it shows: `slot side { … }`",
    );
    with_row_tells(
        "slot trailing { Text(title) }",
        "Row(\"a\") { «trialing: { Text(\"\") } }",
        "Row has no slot `trialing` / It has `trailing`",
    );
    with_row_tells(
        "slot trailing",
        "«Row(\"a\")",
        "Row needs its slot `trailing` / Write `trailing: { … }` in its block",
    );
    with_row_tells(
        "HStack { content\nslot trailing { Text(title) } }",
        "Row(\"a\") { slot «trailing { Text(\"\") } }",
        "This declares a slot of Page's, and doesn't fill Row's / Write `trailing: { … }`",
    );
}

#[test]
fn a_first_value_that_changes_is_a_let_or_once() {
    page_tells(
        "state chosen = «id\nText(\"\\(chosen)\")",
        "`chosen` starts from `id`, and doesn't change when `id` does / Write `let` if it should follow, or `once(id)` if it shouldn't",
    );
    page_tells(
        "state a = 1\nstate b = «a + 1\nText(\"\\(b)\")",
        "`b` starts from `a`, and doesn't change when `a` does / Write `let` if it should follow, or `once(a + 1)` if it shouldn't",
    );
    for (first, from) in [
        ("env.reducedMotion", "`env.reducedMotion`, and doesn't change when `env.reducedMotion` does"),
        ("env.dark || still", "`env.dark`, and doesn't change when `env.dark` does"),
        ("calm()", "`env.reducedMotion`, which `calm()` reads, and doesn't change when `env.reducedMotion` does"),
        ("on && calm()", "`on`, and doesn't change when `on` does"),
        ("still", "`still`, and doesn't change when `still` does"),
        ("moves", "`moves`, and doesn't change when `moves` does"),
    ] {
        let help = "Write `let` if it should follow, or read `env.reducedMotion` where you use it";
        let page = format!(
            "let still = env.reducedMotion\nlet moves = !still && !still\nfunc calm() -> bool = env.reducedMotion\n\
             component Page(on: bool) {{ state a = «{first}\nText(a ? \"\" : \"a\") }}\n"
        );
        tells(&page, &format!("`a` starts from {from} / {help}"));
    }
    for first in ["still ? 1 : 0", "id"] {
        let head = "extern library app { source all() -> int }\nlet still = env.reducedMotion\n";
        let body = "from app.all()\nText(\"\\(a)\") }\n";
        let (from, help) = match first {
            "id" => ("id", "Write `once(id)`"),
            _ => ("still", "Start it with a value that stands on its own"),
        };
        tells(
            &format!("{head}component Page(id: int) {{ state a = «{first} {body}"),
            &format!("`a` starts from `{from}`, and doesn't change when `{from}` does / {help}"),
        );
        let followed = format!("{head}component Page(id: int) {{ state a = once(id) {body}");
        assert_eq!(checked(&followed, None, &[]).mistakes.iter().map(told).collect::<Vec<_>>(), [""; 0]);
    }
    let still = "let one = 1\ncomponent Page { state a = one\nText(\"\\(a)\") }\n";
    assert_eq!(checked(still, None, &[]).mistakes.iter().map(told).collect::<Vec<_>>(), [""; 0]);
    page_tells(
        "state a = once(«b)\nstate b = 1\nText(\"\\(a)\")",
        "`b` has no value yet when `a` gets its first one / Put `b` above `a`",
    );
    tells(
        "extern library music { source volume() -> number }\ncomponent Page {\n\
         state volume = 0.5 from music.volume()\nstate shown = once(«volume)\nText(\"\\(shown)\") }\n",
        "`volume` has only its first value here, and not yet the one from its source / Set `shown` in `on change(of: volume)`",
    );
}

#[test]
fn a_block_says_how_two_runs_of_it_meet() {
    page_tells(
        "let isFast = id > 1\nButton(\"\").onTap(«latest: isFast) { }",
        "`latest` has to be `true` or `false`, written out",
    );
    page_tells(
        "Button(\"\").onTap(latest: true, «exclusive: true) { }",
        "A block is `latest` or `exclusive`, not both / `latest` ends the run before, `exclusive` ignores the new one",
    );
}

#[test]
fn a_public_function_takes_what_the_app_can_give() {
    page_tells(
        "public func total() -> «int = 1\nText(\"\")",
        "A `public func` gives nothing back to the app / Send an event, or leave out `-> int`",
    );
    page_tells(
        "public func pick($«name: string) { }\nText(\"\")",
        "The app can't give `$name` / Take a value, and send an event with the new one",
    );
}

#[test]
fn a_value_that_stands_alone_is_told() {
    page_tells(
        "state total = 0\nButton(\"\").onTap { let discount = 1\ntotal = id\n«-discount }",
        "This value isn't used / After a line break, `- discount` with a space goes on with the line above",
    );
}

#[test]
fn a_property_is_set_once() {
    for (modifiers, wanted) in [
        (".padding(8).«padding(4)", "`padding` is set twice on this view / Leave one out"),
        (".frame(width: 1).«frame(width: 2)", "`frame` is set twice on this view / Leave one out"),
        (
            ".padding(8).«padding(top: 4)",
            "The top of `padding` is set twice on this view / Write one: `.padding(8, top: 4)`",
        ),
        (
            ".bold().«font(16, weight: .medium)",
            "The weight of the font is set twice on this view / Leave out `.bold()`",
        ),
    ] {
        page_tells(&format!("Text(\"\"){modifiers}"), &format!("{wanted} / It is set here first"));
    }
}

#[test]
fn a_value_that_cant_be_meant_is_told() {
    page_tells(
        "Text(\"\").lineHeight(«1.4)",
        "A line height of 1.4 points is smaller than any text / Write `.lineHeight(140%)`",
    );
    page_tells(
        "Text(\"\").onKey(«\"Crtl+F\") { }",
        "There is no key `Crtl` / Write `\"Ctrl+F\"`, or `\"Mod+F\"` for Cmd on a Mac",
    );
    page_tells("Text(\"\").onKey(«\"Ctrl\") { }", "`Ctrl` is only held, and needs a key after it / Write `\"Ctrl+F\"`");
    page_tells("Path(«\"M0 0 X\")", "This isn't a path: `X` can't stand at character 6");
    page_tells(
        "Text(\"\").animation(.ease(«200), for: .all)",
        "This would take 200 seconds / Times are in seconds: `.ease(0.2)`",
    );
    page_tells("VStack(spacing: «50%) { Text(\"\") }", "A percentage of what? `spacing` takes points or `px`");
}

#[test]
fn a_modifier_goes_to_the_view_that_a_component_shows() {
    with_row_tells(
        "if title.isEmpty() { Divider() } else { Text(title) }",
        "Row(\"a\").«lineLimit(1)",
        "`.lineLimit` doesn't go on the `Divider` that Row can show / Put it on the `Text` in Row",
    );
    with_row_tells(
        "Text(title)\nText(title)",
        "VStack { Row(\"a\").«padding(8) }",
        "Row shows several views, so a modifier has none to go to / Put a `VStack` around it, here or in Row",
    );
}

#[test]
fn what_ends_with_the_view_cant_wait() {
    page_tells(
        "«on stop() { await sleep(1) }\nText(\"\")",
        "`on stop()` can't wait: what runs in it is gone right after it",
    );
}

#[test]
fn a_moved_row_is_told_by_its_key() {
    let list = |event: &str| {
        format!("state rows = [1, 2]\nList {{ for row in rows {{ Text(\"\\(row)\") }}.onMove {{ e => {event} }} }}")
    };
    for name in ["from", "to"] {
        page_tells(
            &list(&format!("let a = e.«{name}")),
            "A moved row is told by its key / `e.key` is the row, and `e.before` the one it now stands before, or `nil` at the end",
        );
    }
    page_tells(
        "state rows = [1, 2]\nButton(\"\").onTap { «rows.move(from: 0, to: id) }",
        "`list.move` takes `before:`, counted before the move / Write `before: id`, or `before: id + 1` if the row moves down",
    );
}

#[test]
fn an_animation_says_what_moves() {
    page_tells("Text(\"\").«animation(.ease)", "`.animation` needs `for:` / Write what moves: `.color` or `.all`");
    page_tells(
        "Text(\"\").animation(.ease, for: «.foo)",
        "There is no AnimationKind `.foo` / There is `all` and `color`",
    );
}

#[test]
fn what_people_guess_has_its_form() {
    for (body, wanted) in [
        ("«Icon(\"a\")", "There is no `Icon` / Write `Image(name)`"),
        ("Text(\"\").«foregroundColor(.white)", "There is no `.foregroundColor` / Write `.foreground(paint)`"),
        ("let a: string? = «null\nText(a ?? \"\")", "There is no `null` / Write `nil`"),
        ("state on = true\nToggle(«isOn: $on)", "`Toggle` has no `isOn:` / Write `Toggle($on)`"),
        ("Text(\"\").padding(«horizontal: 8)", "`.padding` has no `horizontal:` / Write `h: 8`"),
        ("Text(\"\").padding(«horizontal: [8])", "`.padding` has no `horizontal:` / Write `h:`, which takes a length"),
        ("Text(\"\").font(size: 12, «weigth: .bold)", "`.font` has no `weigth:` / Write `weight: .bold`"),
        ("state y = 0.0\nScrollView(«ofset: $y) { Text(\"\") }", "`ScrollView` has no `ofset:` / Write `offset: $y`"),
        (
            "Text(\"\").keyframes(x: [0, 8, 0], «curves: .easeIn, duration: 1)",
            "`.keyframes` has no `curves:` / Write `curve: .easeIn`",
        ),
        (
            "Text(\"\").keyframes(x: [0, 8, 0], «curves: [.easeIn, .linear], duration: 1)",
            "`.keyframes` has no `curves:` / Write `curve:`, which takes a curve",
        ),
        ("Text(\"\").frame(maxWidth: «.infinity)", "`maxWidth` takes a length / Write `.fillWidth()`"),
        (
            "Text(\"\").animation(.ease, «value: id)",
            "`.animation` has no `value:` / `for:` says what moves, such as `for: .color`, and not what caused it",
        ),
        ("Text(\"\").clip(«.circle)", "`.clip` takes no shape / Write `.cornerRadius(n).clip()`"),
        ("Text(\"\").onKey(«.escape) { }", "A key is a text / Write `\"Escape\"`"),
        ("let a = [1]\nText(\"\\(a.«count)\")", "`count` is a function / Write `a.count()`"),
        ("let a = [1]\nText(\"\\(a.«cuont())\")", "There is no `cuont` / Write `count`"),
    ] {
        page_tells(body, wanted);
    }
}

#[test]
fn every_guessed_name_gets_its_hint() {
    for guess in GUESSES {
        for name in guess.names {
            let body = match guess.part {
                Part::View => format!("{name}(id) {{ Text(\"\") }}"),
                Part::Modifier => format!("Text(\"\").{name}(id)"),
                Part::Name => format!("let a = {name}\nText(\"\")"),
                Part::Label => continue,
            };
            let checked = with(&format!("component Page(id: int) {{ {body} }}"), None, &[]);
            let sign = if guess.part == Part::Modifier { "." } else { "" };
            let wanted = format!("There is no `{sign}{name}` / Write `{}`", guess.write);
            let all: Vec<String> = checked.mistakes.iter().map(told).collect();
            assert_eq!(all, [wanted], "{body}");
        }
    }
}

#[test]
fn one_wrong_name_gives_one_message() {
    for text in [
        "component Page { let a = b\nlet c = a + 1\nVStack { Text(\"\\(c)\")\nText(\"\\(b)\").padding(b) } }",
        "type A { b: B }\ncomponent Page(a: A, c: [B]) { for d in c { Text(d.e).padding(a.b) } }",
        "component Page { Rwo(\"a\") { Text(\"\") }.onOpen { id => }.lineLimit(1) }",
        "component Page { state a: [int] = missing(1)\nfor b in a.filter(c => c > d.e) { Text(\"\\(b)\") } }",
        "func f(a: int) = missing(a)\ncomponent Page { Text(f(1) + f(2)).font(f(3)) }",
        "component Page { Button(\"\").onTap { let a = await missing()\nif a > 1 { let b = a.trim() }\nmissing() } }",
        "component Page { switch missing { case .a: Text(\"\")\ncase .b(c): Text(c) } }",
    ] {
        let checked = with(text, None, &[]);
        let errors = checked.mistakes.iter().filter(|mistake| mistake.is_error()).count();
        let names = if text.contains("d.e)") && text.contains("missing(1)") { 2 } else { 1 };
        assert_eq!(errors, names, "{text}\n{}", checked.told());
    }
}

#[test]
fn a_first_value_from_the_environment_is_once() {
    for (name, value) in [("env.dark", "env.dark"), ("env.gap", "env.gap > 2")] {
        let page =
            format!("environment gap: number = 4\ncomponent Page {{ state a = «{value}\nText(a ? \"\" : \"a\") }}\n");
        let help = format!("Write `let` if it should follow, or `once({value})` if it shouldn't");
        tells(&page, &format!("`a` starts from `{name}`, and doesn't change when `{name}` does / {help}"));
        has_no_mistake(&page.replace(&format!("«{value}"), &format!("once({value})")));
    }
}

#[test]
fn a_value_of_the_environment_has_one_name_a_type_and_a_default() {
    let page = "component Page { Text(\"\\(env.gap)\") }\n";
    has_no_mistake(&format!("let one = 1\nfunc half(n: number) = n / 2\nenvironment gap: number = half(one)\n{page}"));
    has_no_mistake("environment gap: number = 4\ncomponent Page { Text(\"\") }\n");
    for (declared, wanted) in [
        (
            "environment gap: number = «\"a\"",
            "`env.gap` takes a number, not a string / `number(\"a\")` gives one, or `nil` when the text isn't one",
        ),
        (
            "environment gap: number = 1\nenvironment «dark: bool = true",
            "`dark` is a name of the language / Choose another name",
        ),
        (
            "environment gap: number = 1\nenvironment «rtl: bool = true",
            "`rtl` is a name of the language / Choose another name",
        ),
        (
            "environment gap: number = 1\nenvironment «gap: number = 1",
            "`gap` is declared twice / Rename one of them / It is declared here first",
        ),
        (
            "environment gap: «(int) => int = n => n",
            "Only a function takes another function / Give what it works out instead",
        ),
    ] {
        tells(&format!("{declared}\n{page}"), wanted);
    }
    let alone = "It is worked out before the page opens. Write a value that stands on its own";
    let head = "extern func width() -> number\nlet now = env.textScale\nfunc wide() = width() + 1\n";
    for (default, read) in [
        ("env.textScale", "env.textScale"),
        ("now + 1", "env.textScale"),
        ("wide()", "width()"),
        ("l10n(\"a\").count()", "l10n()"),
    ] {
        let page = format!("{head}environment gap: number = «{default}\n{page}");
        tells(&page, &format!("The default of `env.gap` can't use `{read}` / {alone}"));
    }
}

#[test]
fn a_view_sets_only_the_page_s_own_values() {
    let page = |modifier: &str| {
        format!(
            "environment gap: number = 4\nenvironment name: string = \"\"\ncomponent Page {{ state x = 1 VStack {{ Text(\"\\(env.gap)\") }}{modifier} }}\n"
        )
    };
    has_no_mistake(&page(".environment(gap: 5, name: \"a\")"));
    for (modifier, wanted) in [
        (
            ".environment(gap: «\"a\")",
            "`gap` takes a number, not a string / `number(\"a\")` gives one, or `nil` when the text isn't one",
        ),
        (".environment(«gab: 5)", "There is no `env.gab` / Write `gap:`"),
        (
            ".environment(«theme: 5)",
            "There is no `env.theme` / Declare it at the top of the file: `environment theme: number = 0`",
        ),
        (".environment(«5)", "`.environment` takes this value with its label / There is `gap` and `name`"),
        (".environment(«gap: $x)", "`gap` takes a value, and not `$x` / Write `x`, without the `$`"),
        (".environment(gap: 5, «gap: 6)", "`gap:` is given twice / Leave one out / It is given here first"),
        (
            ".«environment()",
            "`.environment` changes nothing / Write the name of a value, and what it is inside: `.environment(gap: 4)`",
        ),
        (".environment(«enabled: false)", "A page can't set `env.enabled` / Write `.disabled(…)`"),
        (".environment(«rightToLeft: true)", "A page can't set `env.rightToLeft` / Write `.direction(…)`"),
        (
            ".environment(«dark: true)",
            "A page can't set `env.dark` / Declare a value of your own at the top of the file, and set that one",
        ),
        (
            ".environment(gap: 5) «{ Text(\"\") }",
            "`.environment` takes no block / Write `.environment(…)`, and the views in the block of the view",
        ),
        (
            ".environment(gap: 5).«environment(name: \"a\")",
            "`.environment` stands here twice / Write one, with all the values: `.environment(a: 1, b: 2)` / The first is here",
        ),
    ] {
        tells(&page(modifier), wanted);
    }
    let gap = "environment gap: number = 4\n";
    tells(
        &format!("{gap}component Page {{ Text(\"\\(env.gap)\").«environment(gap: 5) }}"),
        "`Text` holds no views, so nothing reads this / Put it on the view around what reads it",
    );
    tells(
        "component Page { VStack { Text(\"\") }.«environment(5) }",
        "`.environment` sets values that a file declares, and here is none \
         / Declare one at the top of the file: `environment gap: number = 4`",
    );
    let several = "component Two { Text(\"\\(env.gap)\") Text(\"b\") }";
    has_no_mistake(&format!("{gap}{several}\ncomponent Page {{ VStack {{ Two().environment(gap: 5) }} }}"));
}

#[test]
fn a_file_reads_the_environment_of_the_files_that_it_imports() {
    let gap = "environment gap: number = 4\ncomponent Gap { Text(\"\\(env.gap)\") }\n";
    let page = |head: &str, read: &str| format!("{head}component Page {{ Text(\"\\(env.{read})\") }}\n");
    for import in ["import \"./gap.loom\"\n", "import gap from \"./gap.loom\"\n"] {
        assert_eq!(with(&page(import, "gap"), None, &[("gap.loom", gap)]).told(), "");
    }
    let row = "import \"./gap.loom\"\ncomponent Row { Gap() }\n";
    let others = [("gap.loom", gap), ("row.loom", row)];
    tells_in(
        &page("import \"./row.loom\"\n", "«gap"),
        None,
        &others,
        "There is no `env.gap` / Import `gap.loom`, which declares it / It is declared here",
    );
    tells_in(&page("import \"./gap.loom\"\n", "«gab"), None, &others, "There is no `env.gab` / Write `env.gap`");
    tells(
        &page("", "«theme"),
        "There is no `env.theme` / Declare it at the top of the file: `environment theme: number = 0`",
    );
    tells_in(
        &page("import \"./gap.loom\"\nenvironment «gap: number = 4\n", "gap"),
        None,
        &others,
        "Two files of this page declare `env.gap`, and the app gives both with one name \
         / Declare it in one file, and import that file in the other / It is also declared here",
    );
}

#[test]
fn what_the_language_does_not_have_is_told_by_name() {
    for (page, wanted) in [
        ("component Page { on start() { }\nText(\"\") }", "`on start` isn't in the language"),
        ("component Page { on stop() { }\nText(\"\") }", "`on stop` isn't in the language"),
        ("component Page { kept state a = 1\nText(\"\\(a)\") }", "`kept` isn't in the language"),
        ("component Page { driven a = 1 / 2\nText(\"\") }", "`driven` isn't in the language"),
        ("look Row.wide(n: int) { content }\ncomponent Page { Text(\"\") }", "`look` isn't in the language"),
        (
            "layout Flow(gap: number) { slot body\nsize(proposal) { return body.size(proposal) }\n\
             place(size) { body.place(x: 0, y: 0) } }\ncomponent Page { Text(\"\") }",
            "`layout` isn't in the language",
        ),
        ("extern effect grain(n: int)\ncomponent Page { Text(\"\") }", "`extern effect` isn't in the language"),
        ("extern drawing Wave(n: int)\ncomponent Page { Text(\"\") }", "`extern drawing` isn't in the language"),
        ("extern layout Rows(n: int)\ncomponent Page { Text(\"\") }", "`extern layout` isn't in the language"),
        ("extern component Map(n: int)\ncomponent Page { Text(\"\") }", "`extern component` isn't in the language"),
        ("component Page { Text(\"\").blur(3) }", "There is no `.blur`"),
        ("component Page { Tabs(1) { Text(\"\") } }", "There is no `Tabs`"),
        ("component Page { Progress() }", "`Progress` needs `value`"),
        ("component Page { Text(\"\").tooltip { Text(\"\") } }", "`.tooltip` takes no block"),
        ("component Page { Text(\"\").opacity(1, focus: 0.5) }", "`.opacity` has no `focus:`"),
        ("component Page { Image(\"a\", plays: 2) }", "`Image` has no `plays:`"),
        (
            "component Page { state a = 1\non change(of: a) { }\nText(\"\\(a)\") }",
            "`on change` hears only a state that follows a source",
        ),
        (
            "component Row(n: int) { Text(\"\")\nif n > 0 { Row(n: n - 1) } }\ncomponent Page { Row(n: 3) }",
            "A component can't stand inside itself",
        ),
    ] {
        let checked = with(page, Some("Page"), &[]);
        let told: Vec<&str> = checked.mistakes.iter().map(|mistake| mistake.message.as_str()).collect();
        assert_eq!(told, [wanted], "{page}");
    }
}

#[test]
fn what_is_waited_for_together_is_the_apps() {
    let page = |call: &str| {
        format!(
            "extern library api {{ async func size(id: int) -> int\nasync func name() -> string }}\n\
             extern func ask(id: int) -> int\ncomponent Page(id: int) {{\n\
             async func load() -> int {{ let a = await api.size(1)\nreturn a }}\n\
             Button(\"\").onTap {{ {call} }} }}\n"
        )
    };
    for call in [
        "let a: int? = await race(api.size(id), sleep(5))",
        "let a: [int?] = await all(api.size(id), sleep(5))",
        "let a: [int] = await all(api.size(1), api.size(2))",
        "let a: int = await(timeout: nil) api.size(id)",
        "await all(sleep(1), sleep(2))",
        "ask(1)",
    ] {
        has_no_mistake(&page(call));
    }
    for (call, wanted) in [
        (
            "let a = await race(«load(), sleep(5))",
            "`race` waits for the app's functions and `sleep` only / Wait for `load` on a line of its own",
        ),
        (
            "let a = await race(api.size(1), «api.name())",
            "`race` waits for one type, and here are an int or a string / Wait for them one after the other",
        ),
    ] {
        tells(&page(call), wanted);
    }
}

#[test]
fn an_event_link_gives_the_address() {
    has_no_mistake("component Page { event link(url: string)\nButton(\"\").onTap { emit link(\"\") } }");
    page_tells(
        "event «link(id: int)\nButton(\"\").onTap { emit link(1) }",
        "The app already gets `link(url: string)` for a click on a link in a text, so `link` can't mean anything else / Choose another name, such as `picked`, or write `event link(url: string)`",
    );
}

#[test]
fn a_change_with_a_sign_is_written_out_in_the_help() {
    let states = "state d: [string: int] = [:]\nstate on: [string: bool] = [:]\nstate w = 1\n";
    for (action, wanted) in [
        ("«d[\"a\"] += 1", "`d[\"a\"]` may be `nil`, and `+=` takes a value / Write `d[\"a\"] = (d[\"a\"] ?? 0) + 1`"),
        ("«on[\"a\"].toggle()", "`on[\"a\"]` may be `nil` / Write `on[\"a\"] = !(on[\"a\"] ?? false)`"),
        (
            "«w *= 0.5",
            "`w` takes an int, not a number / Write `w = round(w * 0.5)`, `floor(w * 0.5)` or `ceil(w * 0.5)`",
        ),
    ] {
        page_tells(&format!("{states}Button(\"\").onTap {{ {action} }}"), wanted);
    }
}

#[test]
fn an_answer_of_another_type_is_kept_first() {
    let page = |action: &str| {
        format!(
            "extern library api {{ async func size() -> int?\nasync func name() -> string }}\n\
             component Page {{ state a = 1\nButton(\"\").onTap {{ {action} }} }}\n"
        )
    };
    tells(
        &page("a = «await api.size()"),
        "`a` takes an int, not `int?`, which may be `nil` / Write `let answer = await api.size()` first. For `a`: Write `answer ?? 0`, or take it with `if let`",
    );
    tells(
        &page("a = «await api.name()"),
        "`a` takes an int, not a string / Write `let answer = await api.name()` first. For `a`: `int(answer)` gives one, or `nil` when the text isn't one",
    );
}

#[test]
fn only_a_source_stands_after_from() {
    for (declared, source) in
        [("func vol() -> int = 1", "vol()"), ("func vol() { }", "vol()"), ("extern func vol() -> int", "vol()")]
    {
        let text = format!("{declared}\ncomponent Page {{ state v = 1 from «{source}\nText(\"\\(v)\") }}\n");
        let checked = checked(&text, None, &[]);
        assert_eq!(checked.mistakes.len(), 1, "{}", checked.told());
        assert!(checked.told().contains("`vol` is no source"), "{}", checked.told());
    }
}

#[test]
fn the_moment_is_asked_once_where_nothing_would_change() {
    let wanted = "`time.now()` is asked only once, so this would never change / Write `state now = time.now() from time.now(every: 60)` and read `now` here";
    for body in [
        "let now = «time.now()\nText(format.date(now))",
        "Text(format.date(«time.now()))",
        "Text(\"\").opacity(«time.now() > time.parse(\"\") ? 1 : 0)",
        "func now() -> date = «time.now()\nText(format.date(now()))",
    ] {
        let checked = checked(&format!("component Page {{ {body} }}\n"), None, &[]);
        assert_eq!(checked.mistakes.first().map(told).as_deref(), Some(wanted), "{body}\n{}", checked.told());
    }
    has_no_mistake(
        "component Page { state now = time.now() from time.now(every: 60)\nstate then = time.now()\n\
         func ask() { then = time.now() }\nButton(format.date(now)).onTap { ask()\nthen = time.now() }\nText(format.date(then)) }",
    );
}

#[test]
fn what_needs_each_other_is_told_once() {
    let message = "`a` and `b` would be worked out from each other / The other one is here";
    for lets in ["let a: int = b + 1\nlet «b: int = a + 1", "let a = b + 1\nlet «b = a + 1"] {
        let wanted = message.replace("`a` and `b`", "`b` and `a`");
        tells(&format!("{lets}\ncomponent Page {{ Text(\"\\(a)\") }}\n"), &wanted);
        page_tells(&format!("{lets}\nText(\"\\(a)\")"), &wanted);
    }
    let own = "`a` would be worked out from itself";
    tells("let «a: int = f()\nfunc f() -> int = a + 1\ncomponent Page { Text(\"\\(a)\") }\n", own);
    page_tells("let «a: int = f()\nfunc f() -> int = a + 1\nText(\"\\(a)\")", own);
}

#[test]
fn a_part_of_a_view_stands_only_in_it() {
    let option = "`Option` stands only inside `Segments` or `ComboBox` / Put it into one";
    page_tells("«Option(1) { Text(\"a\") }", option);
    page_tells("if true { «Span(\"a\") }", "`Span` stands only inside `Text` / Write `Text(…)`");
    let page = |inner: &str| format!("state c = 1\nSegments($c) {{ {inner} }}");
    with_row_tells(
        "Text(title)",
        &page("«Row(\"a\")"),
        "`Segments` holds only `Option`, and no `Row` / Put it into an `Option`",
    );
    with_row_tells(
        "Text(title)",
        &page("«Text(\"a\")"),
        "`Segments` holds only `Option`, and no `Text` / Put it into an `Option`",
    );
    page_tells(&page("Option(2) { «Option(1) { Text(\"a\") } }"), option);
    page_tells(
        &page("Option(«\"b\") { Text(\"a\") }"),
        "`Option` takes an int, not a string / `int(\"b\")` gives one, or `nil` when the text isn't one",
    );
    with_row_tells("Text(title)\ncontent", &page("Option(2) { Row(\"\") { «Option(1) { Text(\"a\") } } }"), option);
}

#[test]
fn what_stands_once_is_told_when_it_comes_twice() {
    let app = "extern modifier ripple(tint: color)\n";
    tells(
        &format!("{app}component Page {{ Text(\"\").ripple(.white).«ripple(.black) }}\n"),
        "`ripple` is set twice on this view / Leave one out / It is set here first",
    );
    page_tells(
        "state l = [1]\nList { for x in l { Text(\"\\(x)\") }.onMove { e => }.«onMove { e => } }",
        "`onMove` is set twice on this view / Leave one out / It is set here first",
    );
    page_tells(
        "state l = [1]\nList { for x in l { Text(\"\\(x)\") } }.onLoadMore { }.«onLoadMore(.end) { }",
        "`onLoadMore` is set twice on this view / Leave one out / It is set here first",
    );
    has_no_mistake(
        "component Page { state l = [1]\nList { for x in l { Text(\"\\(x)\") } }.onLoadMore { }.onLoadMore(.start) { } }",
    );
    page_tells(
        "Text(\"\").frame(width: 1, height: 1).«frame(width: 2)",
        "The width of `frame` is set twice on this view / Leave it out of one of them / It is set here first",
    );
    page_tells(
        "Button(\"\").onTap(latest: true, «latest: true) { }",
        "`latest:` is given twice / Leave one out / It is given here first",
    );
}

#[test]
fn no_name_hides_an_imported_file() {
    let others = [("o.loom", "func f() -> int = 1\n")];
    for body in [
        "component Page(«parts: int) { Text(\"\\(parts)\") }",
        "component Page { state «parts = 1\nText(\"\\(parts)\") }",
        "component Page { func «parts() -> int = 1\nText(\"\\(parts())\") }",
        "func f(«parts: int) -> int = parts\ncomponent Page { Text(\"\\(f(1))\") }",
        "component Page { let «parts = 1\nText(\"\") }",
    ] {
        let text = format!("import parts from \"./o.loom\"\n{body}\n");
        tells_in(&text, None, &others, "`parts` is declared twice / Rename one of them / It is declared here first");
    }
}

#[test]
fn one_mistake_gives_one_message() {
    let row = "slot trailing\nText(title)";
    with_row_tells(row, "Row(\"a\") { «trialing: { Text(\"\") } }", "Row has no slot `trialing` / It has `trailing`");
    let page =
        |body: &str| format!("enum Way {{ alpha, beta, held(int), kept(int) }}\ncomponent Page(e: Way) {{ {body} }}\n");
    tells(
        &page("switch e { case .«alhpa: Text(\"\") case .beta, .held, .kept: Text(\"\") }"),
        "Way has no case `alhpa` / It has `alpha`",
    );
    tells(
        &page("switch e { case .held(«x), .kept(x): Text(\"\\(x)\") else: Text(\"\") }"),
        "Several cases together can't name what one of them holds / Give it a `case` of its own, or leave out the name",
    );
    page_tells("let «f = x => x > 1\nText(\"\")", "`f` doesn't say what it takes / Write `func f(…) = …`");
    page_tells("Text(«foo.bar())", "There is no `foo`");
    tells(
        "let f: «int => bool = x => x > 1\ncomponent Page { if f(1) { Text(\"\") } }\n",
        "A `let` of a file holds no function / Write `func name(…) = …`",
    );
    with_row_tells(
        "Text(title)\nslot trailing { Text(\"\") }",
        "Row(\"a\") { slot «trailing { Text(\"\") } }",
        "This declares a slot of Page's, and doesn't fill Row's / Write `trailing: { … }`",
    );
}

#[test]
fn the_help_says_what_can_be_written() {
    tells(
        "func f(a: int) { «a = 1 }\ncomponent Page { Button(\"\").onTap { f(1) } }\n",
        "`a` is a parameter, and only read / Keep it in a `var` with another name: `var changed = a`",
    );
    tells(
        "func isBig(x: int) -> bool = x > 1\ncomponent Page(l: [int]) { Text(\"\\(l.filter(«isBig).count())\") }\n",
        "`isBig` is a function with a name / Write `x => isBig(x)`",
    );
    tells(
        "enum Way { up, down }\ncomponent Page(l: [Way]) { List { for «x in l { Text(\"\") } } }\n",
        "Each `x` needs a key, so that its row stays the same when others come / Write `for x in l key x { … }`",
    );
    tells(
        "let names = [\"a\"]\ncomponent Page { Button(\"\").onTap { «names.append(\"x\") } }\n",
        "`names` is a `let` of the file, and never changes / Keep what changes in a `state` of the page",
    );
    page_tells("Text(\"\\(«min())\")", "`min` needs `list` / It is a list of numbers");
    page_tells("Text(\"\\(«\"a\".map(x => x))\")", "`map` takes a list, not a string");
    page_tells(
        "let a = { ...«5 }\nText(\"\")",
        "`{ ...x }` copies fields, and this is an int / Only a value of a type with fields can be copied like this",
    );
    tells(
        "component Page(ys: [number]) { Text(\"\\(ys.reduce(0, (all, x) => «all + x))\") }\n",
        "This function has to give an int, not a number / Start with `0.0`, since `0` is an int",
    );
}

fn scrolling(row: &str) -> String {
    format!(
        "type Line {{ id: int, name: string }}
        enum Way {{ up, down, held(int) }}
        enum Turn {{ up, round }}
        component Page {{
            state lines: [Line] = []
            state chosen: int? = nil
            state isOn = true
            VStack {{
                Text(\"\").onTap {{ {row} }}
                List {{ for line in lines key line.id {{ Text(line.name) }} }}.id(\"list\")
            }}
        }}"
    )
}

#[test]
fn a_row_to_scroll_to_that_can_have_no_such_key_is_told() {
    let to = |row: &str| scrolling(&format!("scroll.to(\"list\", row: {row}, .start)"));
    for row in ["3", "2.5", "chosen", "isOn ? 3 : nil", "lines[0].id"] {
        assert_eq!(checked(&to(row), None, &[]).mistakes, [], "{row}");
    }
    let key = |not: &str| {
        let help = "Write what stands after `key` in the `for` of the rows";
        format!("A key is a text, a number or a case of an enum, not {not} / {help}")
    };
    tells(&to("«true"), &key("a bool"));
    tells(&to("«nil"), &key("`nil`"));
    tells(&to("«lines[0]"), &key("`Line`"));
    tells(&to("«[1, 2]"), &key("`[int]`"));
    let help = "`row:` takes what stands after `key` in the `for` of the rows";
    tells(&to("«\"5\""), &format!("No row has a text as its key / {help}"));
    let names = |row: &str| to(row).replace("key line.id", "key line.name");
    assert_eq!(checked(&names("\"5\""), None, &[]).mistakes, []);
    tells(&names("«5"), &format!("No row has a number as its key / {help}"));
    let plain =
        |row: &str| to(row).replace("lines key line.id", "lines.map(one => one.name)").replace("line.name", "line");
    assert_eq!(checked(&plain("\"5\""), None, &[]).mistakes, []);
}

#[test]
fn a_case_as_the_row_to_scroll_to_is_told_to_have_a_name_first() {
    let help = |of: &str, case: &str| {
        format!("Give it a name with its type first, `let there: {of} = .{case}`, and write `row: there`")
    };
    let nothing = |case: &str| format!("Nothing says of which type `.{case}` is");
    tells(&scrolling("scroll.to(\"list\", row: «.down)"), &format!("{} / {}", nothing("down"), help("Way", "down")));
    tells(
        &scrolling("scroll.to(\"list\", row: «Way.down, .start)"),
        &format!("A case of `Way` is written with its dot alone / {}", help("Way", "down")),
    );
    let open = "Give it a name with its type first, in a `let`, and write that name here";
    tells(&scrolling("scroll.to(\"list\", row: «.up)"), &format!("{} / {open}", nothing("up")));
    tells(&scrolling("scroll.to(\"list\", row: «.red)"), &format!("{} / {open}", nothing("red")));
    let right = scrolling("let there: Turn = .round; scroll.to(\"list\", row: there)")
        .replace("line in lines key line.id { Text(line.name) }", "turn in Turn.allCases key turn { Text(\"\") }");
    assert_eq!(checked(&right, None, &[]).mistakes, []);
}

#[test]
fn a_value_that_nothing_gives_a_type_is_told() {
    let wanted = "Nothing says which type this has / Give what goes in a `let` with its type first, such as `let list: [string] = []`";
    page_tells("let l = [1]\nlet a = «l.map(x => nil).count()\nText(\"\\(a)\")", wanted);
    page_tells("let l = [1]\nlet a = «l.map(x => [])\nText(\"\\(a.count())\")", wanted);
    page_tells("«Segments(x => x) { Option(1) { Text(\"\") } }", wanted);
    page_tells(
        "Segments(«.top) { Option(1) { Text(\"\") } }",
        "Nothing says of which type `.top` is / Write the type, such as `let a: color = .top`",
    );
    page_tells("Text(\"\\(«[true].sort().count())\")", "`sort` takes a list that can be sorted, not `[bool]`");
    page_tells("Text(\"\\(min(«[\"a\"]))\")", "`min` takes a list of numbers, not `[string]`");
}

#[test]
fn two_types_with_one_name_are_told_apart() {
    tells_in(
        "import parts from \"./o.loom\"\ntype Item { a: int }\nfunc f(x: Item) -> int = x.a\n\
         component Page { Text(\"\\(f(«parts.Item(a: 1)))\") }\n",
        None,
        &[("o.loom", "type Item { a: int }\n")],
        "`f` takes `Item`, not `Item` / It takes this one / And here is this one",
    );
}

#[test]
fn the_nearest_name_is_the_same_in_every_run() {
    for _ in 0..20 {
        page_tells("state cola = 1\nstate colb = 1\nText(\"\\(«colx)\")", "There is no `colx` / Write `cola`");
    }
}

#[test]
fn a_name_beside_a_function_of_the_language_calls_it() {
    has_no_mistake(
        "let round = round(1.5)\nlet first = 3\ncomponent Page(rows: [int]) {\n    let count = rows.count()\n    \
         state max = max(1, 2)\n    let join = count + rows.count()\n    let last = rows.first()\n    \
         Text(\"\\(count) \\(max) \\(join) \\(last ?? first) \\(round)\")\n}\n",
    );
    page_tells("let «a = a(1)\nText(\"\\(a)\")", "`a` would be worked out from itself");
}

#[test]
fn a_name_that_hides_a_function_with_a_dot_is_told() {
    page_tells(
        "state text = \"a\"\nText(«text.digits(\"12\"))",
        "This `text` hides `text.digits` / Give it another name / It is declared here",
    );
    tells(
        "extern library app { func name() -> string }\ncomponent Page { state app = 1\nText(«app.name()) }\n",
        "This `app` hides `app.name` / Give it another name / It is declared here",
    );
}

const FIELD: &str = "component Field(a: bool, $on: bool, $t: string) { if a { Toggle($on) } else { TextField($t) } }\n";

#[test]
fn a_value_has_one_type_whatever_a_component_shows() {
    let page = |block: &str| {
        format!(
            "{FIELD}component Page {{ state on = false\nstate t = \"\"\nstate last = false\nField(last, $on, \
             $t).onChange {{ {block} }} }}\n"
        )
    };
    tells_in(
        &page("«now => last = now"),
        Some("Page"),
        &[],
        "`.onChange` gives a bool from the `Toggle`, and a string from the `TextField`, so `now` has no type / Put `.onChange` on each of them in Field",
    );
    let checked = with(&page("last = true"), Some("Page"), &[]);
    assert_eq!(checked.told(), "");
}

#[test]
fn an_id_that_no_view_has_is_told() {
    page_tells(
        "Text(\"\").id(\"chats\").onTap { ui.focus(«\"chat\") }",
        "No view has the id `chat` / Write `\"chats\"`",
    );
    page_tells(
        "Text(\"\").onTap { ui.focus(«\"nope\") }",
        "No view has the id `nope` / Give it to the view: `.id(\"nope\")`",
    );
    has_no_mistake("component Page { Text(\"\").id(\"a\").onTap { ui.focus(\"a\") } }\n");
    has_no_mistake("component Page(id: int) { Text(\"\").id(\"a\\(id)\").onTap { ui.focus(\"a1\") } }\n");
}

#[test]
fn each_branch_of_a_written_value_is_looked_at() {
    page_tells(
        "VStack(spacing: id > 1 ? «50% : 8) { Text(\"\") }",
        "A percentage of what? `spacing` takes points or `px`",
    );
    page_tells("Text(\"\").padding(id > 1 ? 8 : «50%)", "A percentage of what? `.padding` takes points or `px`");
    page_tells(
        "Text(\"\").lineHeight(id > 1 ? «1.4 : 20)",
        "A line height of 1.4 points is smaller than any text / Write `.lineHeight(140%)`",
    );
    page_tells(
        "Text(\"\").lineHeight(«-20)",
        "A line height of -20 points is smaller than any text / Write `.lineHeight(140%)`",
    );
    page_tells("Path(id > 1 ? «\"M0 0 X\" : \"M0 0\")", "This isn't a path: `X` can't stand at character 6");
    page_tells(
        "Text(\"\").onKey(id > 1 ? \"F\" : «\"Ctrl\") { }",
        "`Ctrl` is only held, and needs a key after it / Write `\"Ctrl+F\"`",
    );
}

#[test]
fn a_function_takes_sixteen_values_at_most() {
    let names: Vec<String> = (0..16).map(|i| format!("a{i}: int")).collect();
    let page = "component Page { Text(\"\") }\n";
    has_no_mistake(&format!("func f({}) = a0\n{page}", names.join(", ")));
    tells(
        &format!("func f({}, «b: int) = a0\n{page}", names.join(", ")),
        "`f` takes 17 values, and 16 is the most / Put some of them into a `type`",
    );
}

#[test]
fn a_change_inside_a_value_of_a_dictionary_that_may_be_missing_is_told() {
    let page = |change: &str| {
        format!(
            "type Vote {{ count: int, on: bool = false, names: [string] = [] }}\nextern async func load() -> int\ncomponent \
             Page {{ state votes: [string: Vote] = [:]\nstate lists: [string: [int]] = [:]\nstate deep: [string: \
             [string: Vote]] = [:]\nText(\"\").onTap {{ {change} }} }}\n"
        )
    };
    for (change, wanted) in [
        ("votes[\"a\"].count = 1", "if let vote = votes[\"a\"] { votes[\"a\"] = {...vote, count: 1} }"),
        (
            "votes[\"a\"].count += 2",
            "if let vote = votes[\"a\"] { var changed = vote; changed.count += 2; votes[\"a\"] = changed }",
        ),
        (
            "votes[\"a\"].on.toggle()",
            "if let vote = votes[\"a\"] { var changed = vote; changed.on.toggle(); votes[\"a\"] = changed }",
        ),
        (
            "votes[ \"a\" ].names.append(\"x\")",
            "if let vote = votes[ \"a\" ] { var changed = vote; changed.names.append(\"x\"); votes[ \"a\" ] = changed }",
        ),
        (
            "lists[\"a\"][0] = 1",
            "if let value = lists[\"a\"] { var changed = value; changed[0] = 1; lists[\"a\"] = changed }",
        ),
        (
            "lists[\"a\"].append(2)",
            "if let value = lists[\"a\"] { var changed = value; changed.append(2); lists[\"a\"] = changed }",
        ),
        (
            "lists[\"a\"].remove(at: 0)",
            "if let value = lists[\"a\"] { var changed = value; changed.remove(at: 0); lists[\"a\"] = changed }",
        ),
        (
            "deep[\"a\"][\"b\"] = Vote(count: 1)",
            "if let value = deep[\"a\"] { var changed = value; changed[\"b\"] = Vote(count: 1); deep[\"a\"] = changed }",
        ),
    ] {
        let missing = &change[..=change.find(']').unwrap()];
        tells(&page(&format!("«{change}")), &format!("`{missing}` may be `nil` / Write `{wanted}`"));
        has_no_mistake(&page(wanted));
    }
    for change in ["deep[\"a\"][\"b\"].count = 1", "votes[\"a\"].count = await load()"] {
        let missing = &change[..=change.find(']').unwrap()];
        tells(
            &page(&format!("«{change}")),
            &format!("`{missing}` may be `nil` / Take it with `if let`, change it, and set `{missing}` again"),
        );
    }
    tells(
        &page("let vote = 3\n«votes[\"a\"].count = vote"),
        "`votes[\"a\"]` may be `nil` / Write `if let value = votes[\"a\"] { votes[\"a\"] = {...value, count: vote} }`",
    );
    has_no_mistake(&page("votes[\"a\"] = Vote(count: 1)\nlists[\"a\"] = [1]\ndeep[\"a\"] = [\"b\": Vote(count: 1)]"));
}

#[test]
fn a_binding_into_a_value_of_a_dictionary_that_may_be_missing_is_told() {
    tells(
        "type Vote { on: bool }\ncomponent Page { state votes: [string: Vote] = [:]\nToggle($«votes[\"a\"].on) }\n",
        "`votes[\"a\"]` may be `nil` / Keep it in a `state` of its own, and set `votes[\"a\"]` when that changes",
    );
}

#[test]
fn an_event_and_a_public_function_have_two_names() {
    let wanted = "An event and a `public func` can't both be called `refresh` / Rename one of them / It is declared here \
                  first";
    let sends = "Text(\"\").onTap { emit refresh() }";
    page_tells(&format!("event refresh()\npublic func «refresh() {{ }}\n{sends}"), wanted);
    page_tells(&format!("public func refresh() {{ }}\nevent «refresh()\n{sends}"), wanted);
    has_no_mistake(
        "component Page { event refresh()\nfunc refresh() { emit refresh() }\nText(\"\").onTap { refresh() } }\n",
    );
    let row = format!("component Row {{ event refresh()\n{sends} }}\n");
    tells_in(
        &format!("{row}component Page {{ public func refresh() {{ }}\n«Row() }}\n"),
        Some("Page"),
        &[],
        "Row sends `refresh` to the app, and a `public func` has that name / Hear the event here, or rename one of them / It is declared here",
    );
    let heard = format!("{row}component Page {{ public func refresh() {{ }}\nRow().onRefresh {{ refresh() }} }}\n");
    assert_eq!(with(&heard, Some("Page"), &[]).told(), "");
}

#[test]
fn a_page_calls_its_own_public_function_where_it_calls_another_that_changes_states() {
    let go = "state n = 0\npublic func go(to: int) { n = to }\n";
    has_no_mistake(&format!(
        "component Page {{ {go}func twice() {{ go(to: 1); go(2) }}\n\
         Text(\"\\(n)\").onTap {{ twice(); go(4) }} }}\n"
    ));
    has_no_mistake(
        "component Page { state n = 0\npublic func go() { await sleep(1)\nn = 2 }\nText(\"\\(n)\").onTap { await go() \
         } }\n",
    );
    page_tells(
        &format!("{go}let a = «go(1)\nText(\"\\(n)\")"),
        "`go` is an action, and no value / Write it on a line of its own",
    );
    tells_in(
        "component Row { public func go() { }\nText(\"\").onTap { go() } }\ncomponent Page { Row()\nText(\"\").onTap { \
         «go() } }\n",
        Some("Page"),
        &[],
        "There is no `go`",
    );
}

#[test]
fn a_type_with_a_name_of_the_language_is_the_only_mistake() {
    let taken = |name: &str| format!("`{name}` is a name of the language / Choose another name");
    for name in ["Size", "Move", "Point"] {
        let uses =
            "state a: NAME = .small\nlet b = a == .large\nText(switch a { case .small: \"\" case .large: \"\\(b)\" })";
        let page = format!("enum «NAME {{ small, large }}\ncomponent Page {{ {uses} }}\n").replace("NAME", name);
        tells(&page, &taken(name));
    }
    let record = "type «Size { a: int }\nfunc one(size: Size) -> int = size.a\ncomponent Page { Text(\"\") }\n";
    tells(record, &taken("Size"));
    let axis = "enum «Axis { vertical, horizontal }\ncomponent Page { let a: Axis = .vertical\nScrollView(a) { Text(\"\") } }\n";
    tells(axis, &taken("Axis"));
    let made = "type «Size { a: int }\ncomponent Page { let s = Size(a: 1)\nText(\"\\(s.a)\") }\n";
    tells(made, &taken("Size"));
    for library in ["extern library «env { }", "extern library «env { func dark() -> bool }"] {
        tells(&format!("{library}\ncomponent Page {{ Text(env.dark ? \"\" : \"a\") }}\n"), &taken("env"));
    }
}

#[test]
fn an_imported_type_with_a_name_of_the_language_is_the_only_mistake() {
    let other = "enum Size { small, large }\ncomponent Row { Text(\"\") }\n";
    let uses = [
        "let a = Size(width: 1, height: 2)\nText(\"\\(a.width)\")",
        "let a: Size = Size(width: 1, height: 2)\nText(\"\\(a.width)\")",
        "let a: Size = .small\nText(a == .large ? \"\" : \"a\")",
    ];
    for uses in uses {
        let page = format!("import \"./other.loom\"\ncomponent Page {{ {uses} }}\n");
        let checked = checked(&page, Some("Page"), &[("other.loom", other)]);
        let wanted = "`Size` is a name of the language / Choose another name";
        assert_eq!(checked.mistakes.iter().map(told).collect::<Vec<_>>(), [wanted], "{page}");
        assert_eq!(checked.mistakes[0].place.file, 1, "{page}");
    }
}

#[test]
fn an_enum_without_cases_hides_no_other_mistake() {
    let page = "enum E { }\ncomponent Page(e: E) { Text(e == .one ? \"\" : \"a\")\nText(E.one == e ? \"\" : \"a\")\n\
                Text(switch e { case .one: \"\" })\nIcon(\"a\") }\n";
    let all: Vec<String> = checked(page, None, &[]).mistakes.iter().map(told).collect();
    let none = "`E` has no cases / Write their names, with commas between them";
    assert_eq!(all, [none, "There is no `Icon` / Write `Image(name)`"]);
}

#[test]
fn what_has_no_names_is_told_without_a_list() {
    tells(
        "func one(a: Size) -> int = 1\ncomponent Page { Text(\"\\(one(«.small))\") }\n",
        "There is no Size `.small` / Write `Size(…)`",
    );
    tells("type T { }\ncomponent Page(t: T) { Text(t.«x) }\n", "T has no `x` / It has no fields");
    tells(
        "extern library app { }\ncomponent Page { Text(app.«title()) }\n",
        "There is no `app.title` / Declare it in `extern library app { … }`",
    );
}

#[test]
fn a_function_that_gives_a_value_as_an_action_says_how_to_write_it() {
    let only = "A function that gives a value holds only `let`s and one `return` at its end";
    for (body, help) in [
        ("‹if a > 1 { return 1 }\nreturn 2", "Write `return … ? … : …` instead of the `if`"),
        ("let b = a\n‹if b > 1 { return 1 } else { return 2 }", "Write `return … ? … : …` instead of the `if`"),
        ("‹if let a = m { return a }\nreturn 2", "Write `return m ?? …` instead of the `if let`"),
        ("‹if let m { return m } else { return 2 }", "Write `return m ?? …` instead of the `if let`"),
        ("if a > 1 { ‹if let b = m { return b } }\nreturn 2", "Write `return m ?? …` instead of the `if let`"),
        (
            "‹switch way { case .up: return 1 else: return a }",
            "Write `return switch … { … }`, with a value in each case",
        ),
        ("‹for i in [1] { return i }\nreturn 2", only),
        ("if a > 1 { ‹n = 1\nreturn 1 }\nreturn 2", only),
    ] {
        let page = format!(
            "enum Way {{ up, down }}\ncomponent Page {{ state n = 0\nstate way: Way = .up\n\
             func one(a: int, m: int? = nil) -> int {{ {body} }}\nText(\"\\(n + «one(1))\") }}\n"
        );
        let place = page.replace('«', "").find('‹').unwrap();
        let checked = checked(&page.replace('‹', ""), None, &[]);
        let wanted = format!("`one` is an action, and no value / {help} / This makes it an action");
        assert_eq!(checked.mistakes.iter().map(told).collect::<Vec<_>>(), [wanted], "{page}");
        assert_eq!(checked.mistakes[0].notes[0].place.start as usize, place, "{page}");
    }
    let untold = "func one(a: int) { if a > 1 { return 1 } }\ncomponent Page { Text(\"\\(one(1))\") }\n";
    let all: Vec<String> = checked(untold, None, &[]).mistakes.iter().map(told).collect();
    let help = "Write `return … ? … : …` instead of the `if`";
    assert_eq!(all[1], format!("`one` is an action, and no value / {help} / This makes it an action"));
    assert_eq!(all.len(), 2, "{all:?}");
}

#[test]
fn an_action_uses_the_value_of_a_function_that_acts_but_nothing_else_does() {
    let page = |members: &str, action: &str| {
        format!(
            "component Page {{ state n = 0\nfunc add(by: int) -> int {{ n += by; return n }}\n\
             async func slow() -> int {{ await sleep(1); return n }}\nfunc go() {{ n = 1 }}\n{members}\n\
             Text(\"a\").onTap {{ {action} }} }}\n"
        )
    };
    for action in [
        "n = add(1) + add(2)",
        "let a = add(1); n = a",
        "if add(1) > 2 && add(2) > 3 { n = 1 }",
        "for i in [add(1)] { n = i }",
        "add(add(1))",
        "after(1) { n = add(1) }",
    ] {
        assert_eq!(checked(&page("", action), None, &[]).mistakes.iter().map(told).collect::<Vec<_>>(), [""; 0]);
    }
    let only = "A function that gives a value holds only `let`s and one `return` at its end / This makes it an action";
    let handed = "Call it in the action, and hand its value to this function";
    let refused = [
        ("let a = «add(1)", "n = 1", only),
        ("state a = «add(1)", "n = 1", only),
        ("func two() -> int = «add(1) * 2", "n = two()", handed),
        ("func two() -> int { let a = «add(1); return a * 2 }", "n = two()", handed),
        ("func two(by: int = «add(1)) { n = by }", "two()", only),
    ];
    for (members, action, help) in refused {
        tells(&page(members, action), &format!("`add` is an action, and no value / {help}"));
    }
    let inside = "A function with `=>` can't call `add`, which is an action / Write a `for` that calls it";
    tells(&page("", "n = [1].map(i => «add(i)).count()"), inside);
    let slow = "`slow` gives its answer later / Write `let answer = await slow(…)` first";
    tells(&page("", "n = «slow()"), slow);
    tells(&page("", "n = «go()"), "`go` is an action, and no value / Write it on a line of its own");
}

#[test]
fn a_function_that_waits_and_gives_a_value_needs_async_and_await() {
    let page = |members: &str, action: &str| {
        format!(
            "extern async func pick() -> int\ncomponent Page {{ state n = 0\nstate total = 0\n{members}\n\
             Button(\"a\").onTap {{ {action} }} }}\n"
        )
    };
    let slow = "async func slow() -> int { await sleep(1); return n }";
    let rest = "func rest() { await sleep(1) }";
    let early = "async func early(a: int) -> int { return a }";
    let short = "async func short(a: int) = a * 2";
    let still = "async func still() { n = 1 }";
    let around = "func one(a: int) { if a > 0 { two(a) } }\nfunc two(a: int) { one(a - 1); await sleep(1) }";

    let unsaid = |name: &str| format!("`{name}` waits, so it gives its answer later / Write `async func {name}`");
    let mark = |member: &str, name: &str| member.replacen(name, &format!("«{name}"), 1);
    for (members, name) in [
        ("func unsaid() -> int { let got = await pick(); return got }".to_owned(), "unsaid"),
        (format!("{slow}\nfunc outer() -> int {{ await slow(); return n }}"), "outer"),
        (format!("{rest}\nfunc outer() -> int {{ rest(); return n }}"), "outer"),
        (
            format!("{rest}\nfunc middle() {{ rest() }}\nfunc outer() -> int {{ if n > 1 {{ middle() }}; return n }}"),
            "outer",
        ),
        (format!("{still}\nfunc outer() -> int {{ still(); return n }}"), "outer"),
        (format!("{early}\nfunc outer() -> int {{ n = await early(1); return n }}"), "outer"),
        (format!("{around}\nfunc outer() -> int {{ one(3); return n }}"), "outer"),
    ] {
        tells(&page(&mark(&members, name), ""), &unsaid(name));
    }

    let later_with = |name: &str, help: &str| format!("`{name}` gives its answer later / {help}");
    let later = |name: &str, help: &str| later_with(name, &format!("Write `{help}"));
    for (members, name) in [(slow, "slow"), (early, "early"), (short, "short")] {
        let given = if name == "slow" { "" } else { "1" };
        let alone = later(name, &format!("await {name}(…)`"));
        tells(&page(members, &format!("«{name}({given}); n = 1")), &alone);
        let first = later(name, &format!("let answer = await {name}(…)` first"));
        tells(&page(members, &format!("total = «{name}({given})")), &first);
        let outside = later(name, &format!("let answer = await {name}(…)` in an action, and use `answer`"));
        tells(&page(&format!("{members}\nlet m = «{name}({given})"), ""), &outside);
        tells(&page(&format!("{members}\nText(\"\\(«{name}({given}))\")"), ""), &outside);
        let block =
            later(name, &format!("let answer = await {name}(…)` in the block of an `async func`, and use `answer`"));
        tells(&page(&format!("{members}\nfunc plain() -> int = «{name}({given}) + 1"), ""), &block);
        let each = later_with(name, &format!("Write a `for`, with `let answer = await {name}(…)` in it"));
        tells(&page(members, &format!("n = [1].map(i => «{name}({given})).count()")), &each);
    }

    for (members, action) in [
        (slow, "total = await slow(); let a = await slow(); n = a"),
        (early, "total = await early(1); await early(2)"),
        (short, "total = await short(1) ; let a = await short(2); n = a + 1"),
        (rest, "rest(); n = 1; await rest(); n = 2"),
        (still, "still(); n = 2; await still(); n = 3"),
        (around, "one(3); await two(1); n = 1"),
        ("func outer() { rest(); n = 1 }\nfunc rest() { await sleep(1) }", "outer(); await outer()"),
        ("func soon() -> int { after(1) { n = 1 }; return n }", "total = soon()"),
        ("func add() -> int { n += 1; return n }\nfunc twice() -> int { add(); return add() }", "total = twice()"),
    ] {
        let told_all: Vec<_> = checked(&page(members, action), None, &[]).mistakes.iter().map(told).collect();
        assert_eq!(told_all, [""; 0], "{members}");
    }
    tells(&page("func plain() { n = 1 }", "await «plain()"), "`plain` never waits / Leave out `await`");
    let wait = "Wait for `early` on a line of its own";
    let only = format!("`race` waits for the app's functions and `sleep` only / {wait}");
    tells(&page(early, "let a = await race(«early(1), sleep(5))"), &only);
}

#[test]
fn a_function_of_another_file_that_waits_needs_await_too() {
    let parts = "async func slow() -> int { await sleep(1); return 1 }\nfunc rest() { await sleep(1) }\n";
    let others = [("other.loom", parts)];
    let page =
        |import: &str, member: &str| format!("{import}\ncomponent Page {{ state n = 0\n{member}\nText(\"\\(n)\") }}\n");
    let all = "import \"./other.loom\"";
    let named = "import other from \"./other.loom\"";
    for (import, of) in [(all, ""), (named, "other.")] {
        let rest = page(import, &format!("func «outer() -> int {{ {of}rest(); return n }}"));
        tells_in(&rest, None, &others, "`outer` waits, so it gives its answer later / Write `async func outer`");
        let slow = page(import, &format!("func go() {{ «{of}slow(); n = 1 }}"));
        tells_in(&slow, None, &others, &format!("`slow` gives its answer later / Write `await {of}slow(…)`"));
    }
}

#[test]
fn a_call_of_something_else_with_the_name_of_a_function_that_waits_doesn_t_wait() {
    let page = |members: &str, action: &str| {
        format!(
            "extern library api {{ action refresh()\nasync func pick() -> int }}\ncomponent Page {{ state n = 0\n\
             state l = [0]\nstate on = false\nstate total = 0\n{members}\nButton(\"a\").onTap {{ {action} }} }}\n"
        )
    };
    let next = |body: &str| format!("func next() -> int {{ n += 1; {body}; return n }}");
    for (own, call) in [("refresh()", "api.refresh()"), ("append(a: int)", "l.append(2)"), ("toggle()", "on.toggle()")]
    {
        let waits = format!("func {own} {{ await sleep(1) }}\n{}", next(call));
        has_no_mistake(&page(&waits, "total = next()"));
    }
    let go = "func refresh() { await sleep(1) }\nfunc go() { api.refresh() }";
    tells(&page(go, "await «go()"), "`go` never waits / Leave out `await`");
}

#[test]
fn a_function_that_waits_is_seen_after_its_first_argument_too() {
    let page = |members: &str, action: &str| {
        format!(
            "extern library api {{ action rest()\nfunc count() -> int }}\ntype Box {{ n: int }}\n\
             component Page {{ state n = 0\nstate l = [0]\nstate box = Box(n: 1)\nstate total = 0\n\
             func rest(a: int) {{ await sleep(1) }}\nfunc append(a: int, b: int) {{ await sleep(1) }}\n{members}\n\
             Button(\"a\").onTap {{ {action} }} }}\n"
        )
    };
    let wanted = "`next` waits, so it gives its answer later / Write `async func next`";
    for call in ["n.rest()", "l[0].rest()", "box.n.rest()", "(n + 1).rest()", "api.count().rest()", "3.append(4)"] {
        let next = format!("func «next() -> int {{ {call}; return n }}");
        tells(&page(&next, "n = 1"), wanted);
        has_no_mistake(&page(&format!("func go() {{ {call} }}"), "await go()"));
    }
    for (given, call) in [("api: int", "api.rest()"), ("a: int", "let api = a; api.rest()")] {
        let next = format!("func «next({given}) -> int {{ {call}; return n }}");
        tells(&page(&next, "n = 1"), wanted);
    }
    for call in ["api.rest()", "l.append(3)"] {
        has_no_mistake(&page(&format!("func next() -> int {{ {call}; return n }}"), "total = next()"));
    }
}

#[test]
fn an_await_that_is_left_out_of_the_page_is_always_told() {
    let page = |member: &str, action: &str| {
        format!(
            "extern async func pick(a: int) -> int\nextern library api {{ async func pick(a: int) -> int }}\n\
             component Page {{ state n = 0\nasync func own(a: int) -> int {{ await sleep(1); return a }}\n{member}\n\
             Button(\"a\").onTap {{ {action} }} }}\n"
        )
    };
    let never = "`f` never waits / Leave out `await`";
    let names = ["pick", "own"].map(|name| format!("func f({name}: (int) => int) -> int = {name}(5)"));
    for member in &names {
        for (before, after) in [("n = ", ""), ("", ""), ("let a = ", "; n = a"), ("await all(", ", sleep(1))")] {
            let is_among = before.starts_with("await");
            let call = if is_among { "«f(x => x)" } else { "await «f(x => x)" };
            tells(&page(member, &format!("{before}{call}{after}")), never);
        }
    }
    for member in ["func f(api: string) -> int = api.count()", "func f() -> int { let api = \"\"; return api.count() }"]
    {
        let given = if member.contains("f()") { "" } else { "\"\"" };
        tells(&page(member, &format!("n = await «f({given})")), never);
    }
}

#[test]
fn a_function_with_a_forgotten_await_inside_a_value_isn_t_told_that_it_never_waits() {
    let page = |value: &str| {
        format!(
            "extern async func pick() -> int\ncomponent Page {{ state n = 0\nstate on = false\n\
             func f() -> int {{ {value} }}\nButton(\"a\").onTap {{ let a = await f(); n = a }} }}\n"
        )
    };
    let help = "in the block of an `async func`, and use `answer`";
    let wanted = format!("`pick` gives its answer later / Write `let answer = await pick(…)` {help}");
    for value in ["return «pick() + 1", "return [«pick()].count()", "return on ? «pick() : 1", "return max(«pick(), 2)"]
    {
        tells(&page(value), &wanted);
    }
}

#[test]
fn the_help_for_a_call_after_its_first_argument_is_one_that_works() {
    let page = |action: &str| {
        format!(
            "extern async func pick(a: int) -> int\ncomponent Page {{ state n = 0\n\
             func quick(a: int) -> int = a\nasync func slow(a: int) -> int {{ await sleep(1); return a }}\n\
             async func more(a: int, b: int) -> int {{ await sleep(1); return a + b }}\nfunc rest(a: int) {{ await sleep(1) }}\n\
             Button(\"a\").onTap {{ {action} }} }}\n"
        )
    };
    let first = "`await` stands before the function's own name";
    for (call, help) in [
        ("n.slow()", "slow(n)"),
        ("n.quick().slow()", "slow(n.quick())"),
        ("n.more(2)", "more(n, …)"),
        ("n.pick()", "pick(n)"),
        ("n.rest()", "rest(n)"),
    ] {
        tells(&page(&format!("await «{call}")), &format!("{first} / Write `await {help}`"));
    }
    for (call, help) in [("n.slow()", "slow(n)"), ("(n + 1).slow()", "slow((n + 1))"), ("n.pick()", "pick(n)")] {
        let name = &help[..4];
        tells(&page(&format!("«{call}")), &format!("`{name}` gives its answer later / Write `await {help}`"));
        has_no_mistake(&page(&format!("await {help}")));
    }
}

#[test]
fn the_help_for_a_library_of_another_file_names_the_file() {
    let others = [("other.loom", "extern library api { async func pick() -> int }\n")];
    let page = "import m from \"./other.loom\"\ncomponent Page { Button(\"a\").onTap { «m.api.pick() } }\n";
    tells_in(page, None, &others, "`api.pick` gives its answer later / Write `await m.api.pick(…)`");
}

#[test]
fn a_function_that_forgot_its_await_isn_t_told_that_it_never_waits() {
    let page = |member: &str| {
        format!(
            "extern async func pick() -> int\ncomponent Page {{ state n = 0\n{member}\n\
             Button(\"a\").onTap {{ n = await f() }} }}\n"
        )
    };
    let help = "Write `let answer = await pick(…)`";
    let block = format!("`pick` gives its answer later / {help} in the block of an `async func`, and use `answer`");
    tells(&page("func f() -> int { let a = «pick(); return a }"), &block);
    tells(&page("func f() -> int = «pick()"), &block);
    tells(&page("func f() -> int { n = «pick(); return n }"), &format!("`pick` gives its answer later / {help} first"));
}

#[test]
fn functions_that_wait_for_each_other_in_a_later_block_are_told() {
    let never = |name: &str| format!("`{name}` never waits / Leave out `await`");
    for (members, wanted) in [
        ("func f() { after(0.1) { await f() } }", vec![never("f")]),
        ("func f() { after(0.1) { await all(f(), sleep(1)) } }", vec![never("f")]),
        ("func f() { after(0.1) { await g() } }\nfunc g() { after(0.1) { await f() } }", vec![never("g"), never("f")]),
        ("func f() { after(0.1) { await g() } }\nfunc g() { n = 1 }", vec![never("g")]),
    ] {
        let page = format!("component Page {{ state n = 0\n{members}\nButton(\"a\").onTap {{ f() }} }}\n");
        let told_all: Vec<_> = checked(&page, None, &[]).mistakes.iter().map(told).collect();
        assert_eq!(told_all, wanted, "{page}");
    }
}

#[test]
fn a_let_of_a_component_can_t_wait() {
    let page = |member: &str| format!("extern async func pick() -> int\ncomponent Page {{ {member}\nText(\"a\") }}\n");
    let wanted = "Only an action can wait / Set a `state` in an action, such as `.onTap { answer = await pick() }`";
    tells(&page("let r = «await pick()"), wanted);
    tells(&page("state r = «await pick()"), wanted);
}

#[test]
fn a_help_with_a_function_that_waits_says_async() {
    let page = |member: &str| format!("component Page {{ {member}\nText(\"a\") }}\n");
    let none = "What `none` gives has no type / Write it: `async func none(…) -> [string]`";
    tells(&page("async func none() = «[]"), none);
    let again = "What `again` gives can't be told, since it calls itself / Write it: `async func again(…) -> int`";
    let page = page("async func again(n: int) = again(n - 1)");
    let told_all: Vec<_> = checked(&page, None, &[]).mistakes.iter().map(told).collect();
    assert!(told_all.iter().any(|told| told == again), "{told_all:?}");
}

#[test]
fn the_help_for_an_if_let_in_a_value_gives_the_same_when_followed() {
    let long = "[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18].first()";
    let several = "[\n1,\n2\n].first()";
    let plain = |value: &str| format!("Write `return {value} ?? …` instead of the `if let`");
    let chosen = |value: &str| format!("Write `return {value} == nil ? … : …`, with `({value} ?? …)` for its value");
    let named = |name: &str, help: String| help.replacen("Write", &format!("Write `let {name} = …`, and then"), 1);
    let page = |body: &str| {
        format!(
            "type Box {{ a: int }}\ncomponent Page(way: int?, box: Box?, text: string?) {{ let on = true\n\
             func one(m: int?, k: int?, b: Box?, s: string?, f: bool?) -> int {{ {body} }}\n\
             Text(\"\\(«one(way, 1, box, text, on))\") }}\n"
        )
    };
    let all = [
        ("if let v = m { return v * 2 }\nreturn 5", chosen("m"), "return m == nil ? 5 : (m ?? 0) * 2"),
        ("if let m { return m + 1 }\nreturn 5", chosen("m"), "return m == nil ? 5 : (m ?? 0) + 1"),
        (
            "if let v = m && v > 1 { return v }\nreturn 5",
            chosen("m"),
            "return m == nil ? 5 : (m ?? 0) > 1 ? (m ?? 0) : 5",
        ),
        ("if let v = s { return v.count() }\nreturn 5", chosen("s"), "return s == nil ? 5 : (s ?? \"\").count()"),
        ("if let v = b { return v.a }\nreturn 5", chosen("b"), "return b == nil ? 5 : (b ?? Box(a: 0)).a"),
        ("if let v = f { return v ? 1 : 2 }\nreturn 5", chosen("f"), "return f == nil ? 5 : (f ?? false) ? 1 : 2"),
        ("if let v = on ? m : k { return v }\nreturn 5", plain("(on ? m : k)"), "return (on ? m : k) ?? 5"),
        ("if let v = (on ? m : k) { return v }\nreturn 5", plain("(on ? m : k)"), "return (on ? m : k) ?? 5"),
        ("if let v = b?.a { return v }\nreturn 5", plain("b?.a"), "return b?.a ?? 5"),
        (
            &format!("if let v = {long} {{ return v }}\nreturn 5"),
            named("v", plain("v")),
            &format!("let v = {long}\nreturn v ?? 5"),
        ),
        (
            &format!("if let v = {several} {{ return v + 1 }}\nreturn 5"),
            named("v", chosen("v")),
            &format!("let v = {several}\nreturn v == nil ? 5 : (v ?? 0) + 1"),
        ),
        (
            &format!("if let k = {long} {{ return k }}\nreturn 5"),
            named("found", plain("found")),
            &format!("let found = {long}\nreturn found ?? 5"),
        ),
        (
            &format!("let v = 1\nlet found = v\nif let v = {long} {{ return v * 2 }}\nreturn found"),
            named("found2", chosen("found2")),
            &format!("let v = 1\nlet found = v\nlet found2 = {long}\nreturn found2 == nil ? found : (found2 ?? 0) * 2"),
        ),
        (
            &format!("if let way = {long} {{ return way }}\nreturn way ?? 5"),
            named("found", plain("found")),
            &format!("let found = {long}\nreturn found ?? way ?? 5"),
        ),
        (
            &format!("let c = way ?? 1\nif let way = {long} {{ return way }}\nreturn c"),
            named("found", plain("found")),
            &format!("let c = way ?? 1\nlet found = {long}\nreturn found ?? c"),
        ),
        (
            &format!("if let way = [way ?? 1, {} {{ return way }}\nreturn 5", &long[1..]),
            named("found", plain("found")),
            &format!("let found = [way ?? 1, {}\nreturn found ?? 5", &long[1..]),
        ),
        (
            &format!("if let way = {long} && way > 1 {{ return way }}\nreturn 5"),
            named("way", chosen("way")),
            &format!("let way = {long}\nreturn way == nil ? 5 : (way ?? 0) > 1 ? (way ?? 0) : 5"),
        ),
    ];
    for (body, help, followed) in all {
        tells(&page(body), &format!("`one` is an action, and no value / {help} / This makes it an action"));
        let followed = page(followed).replace('«', "");
        assert_eq!(checked(&followed, None, &[]).mistakes.iter().map(told).collect::<Vec<_>>(), [""; 0], "{followed}");
    }
}

#[test]
fn a_type_that_only_the_language_makes_says_so() {
    page_tells("let a = «Move(1)\nText(\"\")", "`Move` can't be made like this / Only the language makes one");
}

#[test]
fn a_value_of_an_unknown_type_may_be_left_out() {
    let empty = ("enum «E { }\n", "`E` has no cases / Write their names, with commas between them");
    for ty in ["E", "E?", "[E]?"] {
        for page in [
            "type Box { a: int, one: @ }\ncomponent Page { let b = Box(a: 1)\nText(\"\\(b.a)\") }\n",
            "component Row(a: int, one: @) { Text(\"\\(a)\") }\ncomponent Page { Row(1) }\n",
            "func f(a: int, one: @) -> int = a\ncomponent Page { Text(\"\\(f(1))\") }\n",
            "extern func f(a: int, one: @) -> int\ncomponent Page { Text(\"\\(f(1))\") }\n",
            "component Page { event sent(a: int, one: @)\nText(\"\").onTap { emit sent(1) } }\n",
        ] {
            if ty == "[E]?" && !page.starts_with("type") {
                continue;
            }
            let page = page.replace('@', ty);
            let all = checked(&format!("{}{page}", empty.0.replace('«', "")), Some("Page"), &[]);
            assert_eq!(all.mistakes.iter().map(told).collect::<Vec<_>>(), [empty.1], "{page}");
        }
    }
}

#[test]
fn the_help_after_the_second_review_can_be_written() {
    for (body, wanted) in [
        ("Text(\"\").frame(«.infinity)", "`.frame` takes a length / Write `.fillWidth()`"),
        ("let l = 1\nText(\"\\(l)\").onTap { «l = 2 }", "`l` is a `let`, and never changes / Write `state l = …`"),
        ("Text(\"\").onTap { let l = 1\n«l = 2 }", "`l` is a `let`, and never changes / Write `var l = …`"),
        (
            "Text(\"\").animation(.bezier(0.1, 0.2, 0.3, 0.4, «200), for: .all)",
            "This would take 200 seconds / Times are in seconds: `.bezier(0.1, 0.2, 0.3, 0.4, 0.2)`",
        ),
        (
            "Text(\"\").animation(.spring(duration: «200, bounce: 0.2), for: .all)",
            "This would take 200 seconds / Times are in seconds: `.spring(duration: 0.2, bounce: 0.2)`",
        ),
        (
            "let a = [id].first() ?? «\"x\"\nText(\"\\(a)\")",
            "`[id].first()` is an int if it isn't `nil`, and here is a string / Both sides of `??` have one type",
        ),
        ("if let c = «nil { Text(\"\") }", "This is always `nil` / Give a value that isn't always `nil`"),
        ("if «missing == .up { Text(\"\") }", "There is no `missing`"),
        (
            "Button(«\"a\") { Text(\"b\") }",
            "With a block of views, `Button` takes nothing else / Leave out the block, or show this in it",
        ),
        (
            "state t = \"\"\nTextField(\"a\", «$t)",
            "`TextField` takes `$t` first / Write `TextField($t, placeholder: \"a\")`",
        ),
        (
            "let w = 3px\nRectangle().frame(width: «w / 2)",
            "`width` takes a length or a percentage, not a part of a pixel / Write `round(w / 2)`, `floor(w / 2)` or `ceil(w / 2)`",
        ),
    ] {
        page_tells(body, wanted);
    }
    tells(
        "extern source src() -> number\ncomponent Page { state a = 0 from «src()\nText(\"\\(a)\") }\n",
        "`a` takes an int, not a number / Write `state a: number = 0 from src()`",
    );
}

#[test]
fn a_guessed_modifier_on_a_component_is_told_as_on_a_view() {
    for (written, wanted) in [
        ("onClick", "There is no `.onClick` / Write `.onTap { … }`"),
        ("onTpa", "There is no `.onTpa` / Write `.onTap`"),
        ("onOpen", "Row sends no event `open` / Write `event open(…)` in Row, and send it"),
        ("onÄpfel", "Row sends no event `äpfel` / Write `event äpfel(…)` in Row, and send it"),
    ] {
        with_row_tells("Text(title)", &format!("Row(\"\").«{written} {{ }}"), wanted);
    }
}

#[test]
fn the_note_shows_the_event_of_the_used_component() {
    let checked = with(
        "import \"./card.loom\"\ncomponent Page { event tap()\nCard().onTap { emit tap() } }\n",
        None,
        &[("card.loom", "component Card { event tap()\nText(\"\").onTap { emit tap() } }\n")],
    );
    let use_of_card = checked.mistakes.iter().find(|mistake| mistake.message.starts_with("Card sends `tap`")).unwrap();
    assert_eq!(use_of_card.notes[0].place.file, 1, "{}", checked.told());
}

#[test]
fn a_name_that_leads_to_no_function_is_no_function() {
    has_no_mistake(
        "component Page(rows: [int], big: bool) {\n    let count = total\n    let total = rows.count()\n    \
         let max = big ? total : count\n    Text(\"\\(count) \\(max)\")\n}\n",
    );
    has_no_mistake(
        "component Page {\n    let f: (int => int)? = nil\n    let g: int => int = x => x + 1\n    \
         let y = count(3)\n    let count = f ?? g\n    Text(\"\\(count(3)) \\(y)\")\n}\n",
    );
}

#[test]
fn one_mistake_of_the_third_review_gives_one_message() {
    let beside = "With a block of views, `Button` takes nothing else / Leave out the block, or show this in it";
    tells_in(
        "component Save { Button(«\"a\") { slot side } }\ncomponent Page { Save { side: { Text(\"\") } } }\n",
        Some("Page"),
        &[],
        beside,
    );
    tells_in(
        "component Save { Button(«\"a\") { Text(\"b\") } }\ncomponent Page { Save().padding(8) }\n",
        Some("Page"),
        &[],
        beside,
    );
    tells_in(
        &format!(
            "{FIELD}component Page {{ state on = false\nstate t = \"\"\nField(on, $on, $t).onChange {{ «now => t = \
             now }} }}\n"
        ),
        Some("Page"),
        &[],
        "`.onChange` gives a bool from the `Toggle`, and a string from the `TextField`, so `now` has no type / Put `.onChange` on each of them in Field",
    );
    page_tells(
        "state time = «time.now() from time.now(every: 60)\nText(\"\")",
        "This `time` hides `time.now` / Give it another name / It is declared here",
    );
    page_tells(
        "Text(\"\").id(\"chats\").onTap { ui.focus(«\"chat\")\nui.focus(\"chat\") }",
        "No view has the id `chat` / Write `\"chats\"`",
    );
    for value in ["«missing ?? .up", "id > 1 ? «missing : .up", "[«missing, .up]"] {
        page_tells(&format!("let a = {value}\nText(\"\")"), "There is no `missing`");
    }
}

#[test]
fn a_hidden_source_and_a_hidden_function_are_told_everywhere() {
    tells(
        "extern library chats { source all() -> [int] }\ncomponent Page { state chats: [int] = [] from \
         «chats.all()\nText(\"\\(chats.first() ?? 0)\") }\n",
        "This `chats` hides `chats.all` / Give it another name / It is declared here",
    );
    let digits = "This `text` hides `text.digits` / Give it another name / It is declared here";
    tells("func f(text: string) -> string = «text.digits(\"1\")\ncomponent Page { Text(f(\"\")) }\n", digits);
    tells("let text = \"a\"\ncomponent Page { Text(«text.digits(\"12\")) }\n", digits);
}

#[test]
fn the_help_after_the_third_review_can_be_written() {
    let keep = "`l` is a `let`, and never changes / Keep what changes in a `state` of the component";
    for (body, wanted) in [
        (
            "state x = false\nText(\"\").onKey(\"F\", «$x) { }",
            "`.onKey` takes this value with its label / Write `when: x`",
        ),
        ("state x = false\nText(\"\").animation(.ease, «$x)", "`.animation` takes no `$x` / Leave it out"),
        ("state x = false\nCheckBox(\"a\", «$x)", "`CheckBox` takes `$x` first / Put it first"),
        ("VStack { let l = 1\nText(\"\\(l)\").onTap { «l = 2 } }", keep),
        ("Text(\"\").onTap { if let l = [1].first() { «l = 2 } }", keep),
        (
            "Text(\"\").lineHeight(«0.001)",
            "A line height of 0.001 points is smaller than any text / Write `.lineHeight(140%)`",
        ),
        (
            "Text(\"\").animation(.ease(id > 1 ? «200 : 0.2), for: .all)",
            "This would take 200 seconds / Times are in seconds: `.ease(id > 1 ? 0.2 : 0.2)`",
        ),
        (
            "Text(\"\").onTap { ui.focus(«\"a\\\"b\") }",
            "No view has the id `a\"b` / Give it to the view: `.id(\"a\\\"b\")`",
        ),
    ] {
        page_tells(body, wanted);
    }
    let source = "extern source src() -> number\n";
    tells(
        &format!("{source}component Page(id: int) {{ state a = once(id) from «src()\nText(\"\") }}\n"),
        "`a` takes an int, not a number / Write `state a: number = once(id) from src()`",
    );
    tells(
        &format!("{source}component Page {{ state a = \"\" from «src()\nText(\"\") }}\n"),
        "`a` takes a string, not a number",
    );
}

#[test]
fn an_event_that_isnt_sent_is_no_modifier_that_doesnt_fit() {
    for (written, wanted) in [
        ("onMore", "Row sends no event `more` / It has `.onOpen`"),
        ("onChanged", "Row sends no event `changed` / It has `.onOpen`"),
        ("onClick", "There is no `.onClick` / Write `.onTap { … }`"),
        ("onHovr", "There is no `.onHovr` / Write `.onHover`"),
    ] {
        let row = "event open()\nText(title).onTap { emit open() }";
        with_row_tells(row, &format!("Row(\"\").«{written} {{ }}"), wanted);
    }
}

#[test]
fn a_length_is_never_a_percentage() {
    let of_what = |takes: &str| format!("A percentage of what? {takes} points or `px`");
    tells("component Page { Text(\"\").padding(«50%) }\n", &of_what("`.padding` takes"));
    tells_in(
        "component Box(p: length) { Text(\"a\").padding(p) }\ncomponent Page { Box(p: «50%) }\n",
        Some("Page"),
        &[],
        &of_what("`Box` takes"),
    );
    let either = "let p = id > 1 ? 50% : 8\n";
    for (body, takes) in [
        ("Text(\"\").padding(«p)", "`.padding` takes"),
        ("Text(\"\").padding(id > 1 ? 8 : «p)", "`.padding` takes"),
        ("let q: length = id > 1 ? 8 : «50%\nText(\"\")", "`q` takes"),
        ("let q: [length] = [8, «50%]\nText(\"\")", "`q` takes"),
        ("state q: length = 8\nText(\"\").onTap { q = «50% }", "`q` takes"),
    ] {
        page_tells(&format!("{either}{body}"), &of_what(takes));
    }
    let page = "component Page { Text(\"\") }\n";
    tells(&format!("func f(on: bool) -> length = on ? «50% : 8\n{page}"), &of_what("`f` gives"));
    tells(&format!("type Row {{ gap: length = «50% }}\n{page}"), &of_what("`gap` takes"));
    tells("component Page(p: «extent) { Text(\"\") }\n", "There is no type `extent`");
}

#[test]
fn a_frame_takes_points_pixels_and_percentages() {
    has_no_mistake(
        "func half(on: bool) = on ? 50% : 8\ncomponent Page(on: bool, w: length) { let p = on ? 50% : 8\nlet q = on ? \
         10% : 0\nlet r = [50%, 8].first()\nText(\"\").frame(width: p, height: on ? 1px : 16, minWidth: on ? 16 : 50%, \
         maxWidth: w, minHeight: q, maxHeight: r ?? 16)\nText(\"\").frame(width: half(on), height: on ? w : \
         50%).lineHeight(140%).padding(w) }\n",
    );
    has_no_mistake(
        "component Page(on: bool, w: length?, v: length?, ws: [length]) { let p = on ? 50% : nil\nText(\"\").frame(width: \
         w ?? 50%, height: ws.first() ?? 50%, minWidth: w ?? v ?? 50%, maxWidth: p ?? (w ?? 8.0)) }\n",
    );
    tells(
        "component Page(w: length?) { Text(\"\").padding(w ?? «50%) }\n",
        "A percentage of what? `.padding` takes points or `px`",
    );
    tells(
        "component Page(on: bool, w: length?) { Text(\"\").frame(width: «on ? w : 50%) }\n",
        "`width` takes a length or a percentage, and this may be `nil` / Write `(on ? w : 50%) ?? …`, or take it with `if let`",
    );
    page_tells("state w = 50%\nText(\"\").frame(width: w).onTap { w = «8 }", "`w` takes a percentage, not an int");
}

#[test]
fn the_help_for_a_missing_key_can_be_written_with_any_names() {
    let page = |change: &str| {
        format!(
            "type Vote {{ n: int, on: bool = false, by: [string: int] = [:] }}\ntype Time {{ at: date? }}\nextern func \
             load() -> bool\ncomponent Page {{ state vs: [string: Vote] = [:]\nstate ls: [string: [int]] = [:]\nstate \
             ts: [string: Time] = [:]\nText(\"\").onTap {{ {change} }} }}\n"
        )
    };
    let missing = |key: &str| format!("`{key}` may be `nil`");
    for (before, change, key, wanted) in [
        (
            "let changed = 2\n",
            "vs[\"a\"].n += changed",
            "vs[\"a\"]",
            "if let vote = vs[\"a\"] { var copy = vote; copy.n += changed; vs[\"a\"] = copy }",
        ),
        (
            "var changed = vs\n",
            "changed[\"a\"].n += 1",
            "changed[\"a\"]",
            "if let vote = changed[\"a\"] { var copy = vote; copy.n += 1; changed[\"a\"] = copy }",
        ),
        (
            "",
            "vs[\"a\"].n = vs[\"a\"].n + 1",
            "vs[\"a\"]",
            "if let vote = vs[\"a\"] { vs[\"a\"] = {...vote, n: vote.n + 1} }",
        ),
        (
            "",
            "ls[\"a\"][ls[\"a\"].count() - 1] = 1",
            "ls[\"a\"]",
            "if let value = ls[\"a\"] { var changed = value; changed[value.count() - 1] = 1; ls[\"a\"] = changed }",
        ),
        (
            "",
            "ts[\"a\"].at = time.now()",
            "ts[\"a\"]",
            "if let value = ts[\"a\"] { ts[\"a\"] = {...value, at: time.now()} }",
        ),
        (
            "",
            "vs[\"a\" /* ] */].n = 1",
            "vs[\"a\" /* ] */]",
            "if let vote = vs[\"a\" /* ] */] { vs[\"a\" /* ] */] = {...vote, n: 1} }",
        ),
    ] {
        tells(&page(&format!("{before}«{change}")), &format!("{} / Write `{wanted}`", missing(key)));
        has_no_mistake(&page(&format!("{before}{wanted}")));
    }
    let again = |key: &str| format!("{} / Take it with `if let`, change it, and set `{key}` again", missing(key));
    tells(&page("«vs[\"a\"].by[\"b\"] += 1"), &again("vs[\"a\"]"));
    for (change, own) in [
        ("«vs[\"a\"].n = ‹\"x\"", "`vs[\"a\"].n` takes an int, not a string"),
        ("«vs[\"a\"].n = ‹missing + vs[\"a\"].n", "There is no `missing`"),
        ("«vs[\"a\"].on = await ‹loda()", "There is no `loda`"),
    ] {
        let told = with(&page(&change.replace(['«', '‹'], "")), None, &[]).told();
        let lines: Vec<&str> = told.lines().collect();
        assert_eq!(lines.len(), 2, "{told}");
        assert!(lines[0].contains(&again("vs[\"a\"]")), "{told}");
        assert!(lines[1].contains(own), "{told}");
    }
}

#[test]
fn a_type_that_no_page_can_write_is_told_in_words() {
    for (body, wanted) in [
        ("let l = [[50%, 8]]\nlet s: int = «l", "`s` takes an int, not a list of percentages"),
        ("let l = [\"a\": 50%]\nlet s: int = «l", "`s` takes an int, not a dictionary of percentages"),
        ("let s: int = «[50%].first()", "`s` takes an int, not a percentage, which may be `nil`"),
        (
            "let w = id > 1 ? 50% : 8\nText(\"\").lineHeight(«w)",
            "`.lineHeight` takes points or a percentage, and this may be either / Write both sides in points, or both as a percentage",
        ),
        (
            "state w = once(id > 1 ? 50% : 8)\nText(\"\").onTap { w = «nil }",
            "`w` takes a length or a percentage, not `nil`",
        ),
        ("let s: [length] = [8, «25%, 10%]", "A percentage of what? `s` takes points or `px`"),
    ] {
        let view = if body.contains("Text(") { "" } else { "\nText(\"\")" };
        page_tells(&format!("{body}{view}"), wanted);
    }
}

#[test]
fn both_sides_of_a_choice_may_be_different_lengths() {
    for sides in [
        "width: part ?? 8",
        "width: part ?? 0",
        "width: part ?? n",
        "width: part ?? 1px",
        "width: thin ?? 50%",
        "width: count ?? 50%",
        "width: size ?? 1px",
        "width: part ?? count ?? 1px",
        "width: (part ?? count) ?? 4",
    ] {
        has_no_mistake(&format!(
            "component Page(on: bool, n: int) {{ let part = on ? 50% : nil\nlet thin = on ? 1px : nil\nlet count = on ? \
             n : nil\nlet size = on ? 3.5 : nil\nText(\"\").frame({sides}) }}\n"
        ));
    }
    for gives in ["thin ?? 8", "thin ?? n", "count ?? 1px", "size ?? 1px", "thin ?? 0"] {
        has_no_mistake(&format!(
            "component Page(on: bool, n: int) {{ let thin = on ? 1px : nil\nlet count = on ? n : nil\nlet size = on ? 3.5 \
             : nil\nText(\"\").padding({gives}) }}\n"
        ));
    }
    for zero in ["0", "-0", "(on ? 0 : 0)"] {
        has_no_mistake(&format!(
            "component Page(on: bool) {{ let thin = on ? 1px : nil\nText(\"\").padding((thin ?? {zero}) + 2px) }}\n"
        ));
    }
    has_no_mistake(
        "component Page(on: bool) { let thin = on ? 1px : nil\nText(\"\").padding(thin ?? (on ? 0 : 8)) }\n",
    );
    tells(
        "component Page(on: bool) { let part = on ? 50% : nil\nText(\"\").padding(«part ?? 8) }\n",
        "A percentage of what? `.padding` takes points or `px`",
    );
    tells(
        "component Page(on: bool) { let part = on ? 50% : nil\nText(\"\").frame(width: part ?? «\"a\") }\n",
        "`part` is a percentage if it isn't `nil`, and here is a string / Both sides of `??` have one type",
    );
}

#[test]
fn only_a_control_changes_a_value_that_may_be_missing() {
    has_no_mistake(
        "component Page { state flags: [string: bool] = [:]\nstate texts: [string: string] = [:]\nstate sizes: [string: \
         number] = [:]\nstate pages: [string: int] = [:]\nVStack { Pager($pages[\"a\"]) { Text(\"\") }\nToggle($flags[\"a\"])\nCheckBox($flags[\"a\"])\nTextField($texts[\"a\"])\n\
         Slider($sizes[\"a\"]) } }\n",
    );
    for (ty, given, value) in [
        ("int", "$«all[\"a\"]", "all[\"a\"]"),
        ("int", "n: $«all[\"a\"]", "all[\"a\"]"),
        ("int", "$«all[\"a$b\"]", "all[\"a$b\"]"),
        ("[int]", "$«all[\"a\"]", "all[\"a\"]"),
        ("int", "n: /* it is $5 */ $«all[\"a\"]", "all[\"a\"]"),
    ] {
        tells_in(
            &format!(
                "component Page {{ state all: [string: {ty}] = [:]\nCounter({given}) }}\ncomponent Counter($n: {ty}) {{ \
                 Text(\"\") }}\n"
            ),
            Some("Page"),
            &[],
            &format!("`{value}` may be `nil` / Keep it in a `state` of its own, and set `{value}` when that changes"),
        );
    }
    let given = |mark: &str, value: &str| {
        format!(
            "component Page {{ state all: [string: {value}] = [:]\nCounter(${mark}all[\"a\"]) }}\ncomponent Counter($n: \
             int?) {{ Text(\"\") }}\n"
        )
    };
    assert_eq!(with(&given("", "int?"), Some("Page"), &[]).told(), "");
    tells_in(
        &given("«", "int"),
        Some("Page"),
        &[],
        "`all[\"a\"]` may be `nil` / Keep it in a `state` of its own, and set `all[\"a\"]` when that changes",
    );
}

#[test]
fn a_component_changes_an_item_of_a_list() {
    let text = "component Page { state expanded = [false, true]\nfor i in [0, 1] { Row($expanded[i])\n\
                Toggle($expanded[i]) } }\ncomponent Row($open: bool) { Toggle($open) }\n";
    assert_eq!(with(text, Some("Page"), &[]).told(), "");
}

#[test]
fn a_size_is_never_written_negative() {
    for (size, right) in
        [("-50", "50"), ("-50%", "50%"), ("-1px", "1px"), ("- 1.5", "1.5"), ("(-50)", "50"), ("-(50%)", "50%")]
    {
        tells(
            &format!("component Page {{ Text(\"\").frame(width: «{size}) }}\n"),
            &format!("`width` is a size, and never negative / Write `{right}`, or leave out `width`"),
        );
    }
    tells(
        "component Page(on: bool) { Text(\"\").frame(width: 8, maxHeight: on ? 4 : «-4) }\n",
        "`maxHeight` is a size, and never negative / Write `4`, or leave out `maxHeight`",
    );
    tells(
        "component Page(w: length?) { Text(\"\").frame(height: w ?? «-4) }\n",
        "`height` is a size, and never negative / Write `4`, or leave out `height`",
    );
    for size in ["on ? «-4 : n", "on ? n : «-4", "m ?? «-4", "switch kind { case .a: «-4\ncase .b: 4 }"] {
        tells(
            &format!(
                "enum Kind {{ a, b }}\ncomponent Page(on: bool, n: int, m: int?, kind: Kind) {{ Text(\"\").frame(width: {size}) }}\n"
            ),
            "`width` is a size, and never negative / Write `4`, or leave out `width`",
        );
    }
    has_no_mistake(
        "component Page(w: number) { let below = -50\nHStack(spacing: -4) { Text(\"\").frame(width: -w, height: below, \
         minWidth: 0, maxWidth: -0, minHeight: 4 - 8).padding(-4) } }\n",
    );
}
