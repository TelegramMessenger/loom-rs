use loom_compiler::next::parser::{MOST_MISTAKES, parse};
use loom_compiler::next::syntax::{Declaration, File};

fn told(marked: &str) -> (File, Vec<(usize, String)>) {
    let (file, mistakes) = parse(marked, 0);
    let told = mistakes.into_iter().map(|mistake| {
        let line = marked[..mistake.place.start as usize].matches('\n').count() + 1;
        (line, mistake.message)
    });
    (file, told.collect())
}

fn tells(text: &str, wanted: &[(usize, &str)]) -> File {
    let (file, all) = told(text);
    let all: Vec<_> = all.iter().map(|(line, message)| (*line, message.as_str())).collect();
    assert_eq!(all, wanted, "{text}");
    file
}

fn names(file: &File) -> Vec<&str> {
    let named = file.declarations.iter().filter_map(|declaration| match declaration {
        Declaration::Component(component) => Some(component.name.text.as_str()),
        Declaration::Record(record) => Some(record.name.text.as_str()),
        Declaration::Constant(constant) => Some(constant.name.text.as_str()),
        Declaration::Function(function) => Some(function.name.text.as_str()),
        _ => None,
    });
    named.collect()
}

#[test]
fn a_list_without_its_brace_ends_before_the_next_declaration() {
    for open in ["enum E {", "enum E { a,", "enum E { a", "type T {", "type T { a: int,"] {
        let all = [
            "component A { B() }",
            "type U { a: int }",
            "enum F { a }",
            "extern font big",
            "func f() { }",
            "let a = 1",
        ];
        for next in all {
            let text = format!("{open}\n{next}\nfunc last() = c = 1\n");
            tells(&text, &[(2, "`}` is missing"), (3, "Expected a declaration, and found `=`")]);
        }
    }
    tells("enum E { component, type, let }\ntype T { component: int, type: int }\n", &[]);
}

#[test]
fn every_mistake_is_told_once() {
    let text = "\
import a \"./a.loom\"
type Task { id: int, title string }
let a = = 1
component Row(title) {
    Text(title)
}
component Page {
    state b =
    state c = 1
    func save() {
        c = = 2
        c = 3
        c ++
    }

    VStack {
        Text(\"a\" \"b\")
        Text(\"c\").padding(8)
        if c == { Text(\"d\") }
        Text(\"e\").onTap { c. }
        Text(\"f\")
    }
}
func last() = 1
";
    let file = tells(
        text,
        &[
            (1, "Expected `from`, and found a text"),
            (2, "Expected `:`, and found `string`"),
            (3, "Expected a value, and found `=`"),
            (4, "The parameter `title` doesn't say its type"),
            (9, "Expected a value, and found `state`"),
            (11, "Expected a value, and found `=`"),
            (13, "Expected a value, and found `+`"),
            (17, "A comma is missing before this"),
            (19, "Expected a value, and found `{`"),
            (20, "Expected a name, and found `}`"),
        ],
    );
    assert_eq!(names(&file), ["Page", "last"]);
}

#[test]
fn an_open_bracket_hides_nothing_that_follows() {
    let in_stack = |lines: &str| format!("component A {{\n    VStack {{\n{lines}\n    }}\n}}\nlet a = = 1\n");
    let last = (0, "Expected a value, and found `=`");
    let hides_nothing = |lines: &str, wanted: &[(usize, &str)]| {
        let last_line = lines.matches('\n').count() + 6;
        let wanted: Vec<_> = wanted.iter().copied().chain([(last_line, last.1)]).collect();
        tells(&in_stack(lines), &wanted);
    };
    let missing = "`)` is missing";
    let comma = "A comma is missing before this";
    hides_nothing("Text(\"a\"\nText(\"b\")\nText(c d)", &[(4, missing), (5, comma)]);
    hides_nothing("Text(\n\"a\",\nb c,\nd)\nText(c d)", &[(5, comma), (7, comma)]);
    hides_nothing("Text(\"a\nText(b c)", &[(3, "`\"` is missing at the end of a text"), (4, comma)]);
    hides_nothing("Text(\"a)\nText(\"b\")", &[(3, "`\"` is missing at the end of a text")]);
    hides_nothing("Text(\"a\"))\nText(c d)", &[(3, "Expected a view, and found `)`"), (4, comma)]);
}

#[test]
fn a_brace_that_is_missing_is_told_once() {
    let text = "component A {\n    VStack {\n        Text(\"a\")\n}\n\ncomponent B {\n    Text(b c)\n}\n";
    let file = tells(text, &[(6, "`}` is missing"), (7, "A comma is missing before this")]);
    assert_eq!(names(&file), ["B"]);
    tells(
        "component A {\n    VStack {\n        if a {\n            Text(b c)\n",
        &[(4, "A comma is missing before this"), (5, "`}` is missing")],
    );
    for (word, inside) in [("type", "a: int"), ("look", ""), ("enum", "a"), ("component", "")] {
        let name = if word == "look" { "Button.b()" } else { "B" };
        let text = format!("func f() {{\n    if a {{\n    g()\n}}\n\n{word} {name} {{ {inside} }}\n");
        tells(&text, &[(6, "`}` is missing")]);
    }
}

#[test]
fn a_brace_that_is_missing_makes_up_no_mistakes() {
    let rest =
        "\n    func b() {\n        c = 1\n    }\n    on start() {\n        b()\n    }\n    VStack { Text(\"a\") }\n}\n";
    let page = |first: &str| format!("component A {{\n    {first}{rest}component B {{ }}\n");
    for (first, line) in [("func a() {\n        if b {\n    }", 5), ("func a() {", 3), ("on stop() { if a {\n    }", 4)]
    {
        let file = tells(&page(first), &[(line, "`}` is missing")]);
        let Declaration::Component(component) = &file.declarations[0] else { panic!() };
        assert_eq!((component.members.len(), component.views.len()), (2, 1), "{first}");
        assert_eq!(names(&file), ["A", "B"]);
    }
    let text = "`\"` is missing at the end of a text";
    tells(&page("func a() { b(\"c) }"), &[(2, text)]);
    tells(&page("func a() { b(\"c) }\n    func d() {"), &[(2, text), (4, "`}` is missing")]);
    let last = "component A {\n    func a() {\n        b()\n    VStack { Text(\"a\") }\n    Text(b c)\n}\n";
    tells(last, &[(4, "`}` is missing"), (5, "A comma is missing before this")]);
    tells("component A {\n    func a() {\n        b()\n    Text(\"a\")\n}\n", &[(4, "`}` is missing")]);
    for block in ["if b {", "for b in c key b {", "switch b {\n        case .d:", "if b {\n        if c {\n        }"] {
        let is_deep = block.contains("if c");
        let inside = if is_deep { "" } else { "\n            Text(\"a\")" };
        let views = format!("    {block}{inside}\n    }}\n    Text(\"end\")\n}}\n");
        for open in ["func a() {", "on start() {", "Button(\"a\").onTap {"] {
            let line = if is_deep { 8 } else { 4 };
            let file = tells(&format!("component A {{\n    {open}\n        b()\n{views}"), &[(line, "`}` is missing")]);
            let Declaration::Component(component) = &file.declarations[0] else { panic!() };
            assert!(is_deep || component.views.len() >= 2, "{open} {block}: {component:?}");
        }
    }
    let text = "component A {\n    func a() -> B {\n        return\n        B(id: 1)\n    Text(\"a\")\n}\n";
    tells(text, &[(5, "`}` is missing")]);
    let functions = "func a() {\n    if b {\n}\nfunc b() {\n    c = = 1\n}\n";
    tells(functions, &[(4, "`}` is missing"), (5, "Expected a value, and found `=`")]);
}

#[test]
fn functions_after_an_unclosed_component_belong_to_the_file() {
    let open = "component A {\n    state b = 1\n    if a {\n        Text(\"a\")\n}\n";
    let missing = "`}` is missing";
    let file = tells(&format!("{open}func f() {{ }}\nasync func g() {{ }}\ntype T {{ a: int }}\n"), &[(6, missing)]);
    assert_eq!(names(&file), ["f", "g", "T"]);
    let file = tells(&format!("{open}extern image a\nfunc g() {{ }}\n"), &[(6, missing)]);
    assert_eq!(names(&file), ["g"]);
    let message = "`func` belongs to the component's members";
    tells("component A {\n    Text(\"a\")\n    func f() { }\n}\n", &[(3, message)]);
}

#[test]
fn an_unclosed_library_ends_at_the_next_extern() {
    let open = "extern library a {\n    func b() -> int\n";
    let next = "extern image c\nextern library d {\n    action e()\n}\ncomponent F { }\n";
    let file = tells(&format!("{open}{next}"), &[(3, "`}` is missing")]);
    assert_eq!((names(&file), file.declarations.len()), (vec!["F"], 3));
    let inside = "extern library a {\n    extern func b() -> int\n}\n";
    tells(inside, &[(2, "`extern` isn't something that the app can give")]);
}

#[test]
fn a_library_gives_components_and_layouts_over_several_lines() {
    let library =
        "extern library a {\n    component B(id: int)\n    layout C(gap: number)\n    func d(a: int) -> int\n";
    tells(&format!("{library}}}\ncomponent E {{ }}\n"), &[]);
    let file = tells(&format!("{library}\ncomponent E(id: int) {{ }}\n"), &[(6, "`}` is missing")]);
    assert_eq!(names(&file), ["E"]);
}

#[test]
fn a_brace_too_many_is_told_once() {
    let text = "component A { Text(a b) }\n}\ncomponent B { }\n";
    let comma = "A comma is missing before this";
    tells(text, &[(1, comma), (2, "Expected a declaration, and found `}`")]);
    let text = "component A {\n    VStack {\n        B() }\n    }\n    C()\n}\n}\nlet a = = 1\n";
    tells(text, &[(5, "A view stands in a component"), (8, "Expected a value, and found `=`")]);
    tells("component A { }\n}\n}\nlet a = 1\n", &[(2, "Expected a declaration, and found `}`")]);
    let (_, mistakes) = parse("component A {\n    func b() { c() }}\n    Text(\"a\")\n}\n", 0);
    let [mistake] = mistakes.as_slice() else { panic!("{mistakes:?}") };
    assert_eq!(mistake.notes[0].message, "The component before it ends here");
    assert_eq!(mistake.notes[0].place.start, 34);
    assert!(parse("component A { }\ntype B { a: int }\nText(\"a\")\n", 0).1[0].notes.is_empty());
}

#[test]
fn a_member_that_cannot_be_read_does_not_end_the_members() {
    let text = "component A {\n    state = 1\n    state b = 1\n    func c( { }\n    on start() { b = }\n    B()\n}\n";
    let (file, all) = told(text);
    assert_eq!(all.iter().map(|(line, _)| *line).collect::<Vec<_>>(), [2, 4, 5], "{all:?}");
    let Declaration::Component(component) = &file.declarations[0] else { panic!() };
    assert_eq!((component.members.len(), component.views.len()), (2, 1));
}

#[test]
fn a_block_whose_views_cannot_be_read_is_not_called_empty() {
    tells("component A {\n    VStack { Text(a b) }\n}\n", &[(2, "A comma is missing before this")]);
    tells("component A {\n    List { a => 1 }\n}\n", &[(2, "Expected a view, and found a number")]);
}

#[test]
fn a_page_tells_no_more_than_a_hundred_mistakes() {
    for line in ["    Text(a b)\n", "    #\n", "    Text(\"a)\n"] {
        let (_, all) = told(&format!("component A {{\n{}}}\n", line.repeat(3 * MOST_MISTAKES)));
        assert_eq!(all.len(), MOST_MISTAKES, "{line}");
    }
}

#[test]
fn what_cannot_be_written_comes_in_the_order_of_the_page() {
    tells(
        "let a = 1 2\nlet b = \"\\q\"\nlet c = = 1\n",
        &[
            (1, "Expected a declaration, and found a number"),
            (2, "After `\\` in a text comes `n`, `t`, `\"`, `\\`, `u{…}` or `(…)`"),
            (3, "Expected a value, and found `=`"),
        ],
    );
}
