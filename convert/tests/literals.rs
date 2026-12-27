#[path = "../examples/tests/literals.rs"]
mod literals;
#[path = "../examples/tests/pages.rs"]
mod pages;

use literals::{literals, written};
use pages::{Text, inside, is_a_piece, parameters, replaced, what_is};

#[test]
fn every_text_of_a_test_is_found_as_the_test_sees_it() {
    let code = r####"// "a comment"
fn first<'a>(it: &'a str) {
    /* "another" */
    let quote = ('"', '\'', '\u{41}', b'"');
    view("state n = 0\n\
          Text(\"\\(n)\")", b"bytes");
}
fn second() { view(r#"Text("two")"#); format!("{r}", for = r"plain"); caller("é\u{e9}\x41"); }
"####;
    let found = literals(code);
    let texts: Vec<&str> = found.iter().map(|one| one.text.as_str()).collect();
    assert_eq!(texts, ["state n = 0\nText(\"\\(n)\")", "bytes", "Text(\"two\")", "{r}", "plain", "ééA"]);
    let tests: Vec<&str> = found.iter().map(|one| one.test.as_str()).collect();
    assert_eq!(tests, ["first", "first", "second", "second", "second", "second"]);
    assert_eq!(found.iter().map(|one| one.line).collect::<Vec<_>>(), [5, 6, 8, 8, 8, 8]);
    assert_eq!(found.iter().filter(|one| one.is_format).count(), 1);
    assert_eq!(&code[found[2].at.clone()], r##"r#"Text("two")"#"##);
}

#[test]
fn a_text_is_the_same_after_it_was_written() {
    for text in ["Text", "Text(\"a\")", "a\nb", "\"#\"##", "\\(n)", "", "é\"\n\\"] {
        let code = written(text);
        let found = literals(&code);
        assert_eq!(found.len(), 1, "{code}");
        assert_eq!((found[0].text.as_str(), found[0].at.clone()), (text, 0..code.len()), "{code}");
    }
}

#[test]
fn a_page_is_never_passed_over_in_silence() {
    let around = "import time\nstate log = []\n{}\nRect()";
    assert_eq!(what_is("state n = 0", None), Text::Page);
    assert_eq!(what_is("VStack { Text(\"a\") }", None), Text::Page);
    assert_eq!(what_is("func f(x) = x + 1", None), Text::Part);
    for text in ["the count (of rows)", "a = b", "plain"] {
        assert_eq!(what_is(text, None), Text::Other, "{text}");
    }
    let needs_the_library = "on go() { time.cancelAwaits() }";
    assert!(matches!(what_is(needs_the_library, None), Text::Unread(_)));
    assert_eq!(what_is(needs_the_library, Some(around)), Text::Page);
    assert!(matches!(what_is("on go() { let = }", Some(around)), Text::Unread(_)));
    assert!(matches!(what_is("exclusive on go() { time.cancelAwaits() }", None), Text::Unread(_)));
    assert_eq!(what_is("meta structuralAnimation = 0.2", None), Text::Part);
    assert_eq!(what_is(".moveDisabled(true).background(\"red\")", None), Text::Part);
    assert!(is_a_piece("alignment: \"leading\"") && !is_a_piece("\r\n"));
}

#[test]
fn a_text_of_several_lines_keeps_its_spaces() {
    let page = |body: &str| format!("component Page {{\n    state log = \"\"\n{body}}}\n");
    let raw = "    state a = \"\"\"one\n    two\n        three\"\"\"\n    Text(a)\n        .bold()\n";
    let empty = "component Page {\n    state log = \"\"\n}\n";
    let body = |text: &str| text.replace("    state log = \"\"\n", "");
    let (new, more) = inside(&body(&page(raw)), &body(empty)).unwrap();
    assert_eq!(new, "state a = \"\"\"one\n    two\n        three\"\"\"\nText(a)\n    .bold()");
    assert_eq!(more, "");
}

#[test]
fn a_state_that_became_a_parameter_is_seen() {
    let with = "component Row(n: int) {\n}\ncomponent Page(wide: string = \"abc\") {\n    Text(wide)\n}\n";
    assert_eq!(parameters(with), "(wide: string = \"abc\")");
    assert_eq!(parameters("component Page {\n    Text(\"a\")\n}\n"), "");
}

#[test]
fn a_look_into_a_page_is_found_too() {
    let code = "assert!(!PAGE.contains(\"Rect()\")); PAGE.find(\"Text\"); PAGE.matches(x);";
    let texts = literals(code);
    let found: Vec<_> = replaced(code, &texts).iter().map(|one| (one.call, one.needle)).collect();
    assert_eq!(found, [(".contains", Some("Rect()")), (".find", Some("Text")), (".matches", None)]);
}

#[test]
fn a_replacement_that_finds_nothing_any_more_is_found() {
    let code = "let a = PAGE.replace(\n    \"on go\", \"x\").replacen(\"Text\", what, 1);\nb.replace(row, \"y\"); \".replace(\"";
    let texts = literals(code);
    let found = replaced(code, &texts);
    let lines: Vec<_> = found.iter().map(|one| (one.line, one.needle)).collect();
    assert_eq!(lines, [(1, Some("on go")), (2, Some("Text")), (3, None)]);
    let given = |text: &str| found.iter().any(|one| one.given.contains(&code.find(text).unwrap()));
    assert_eq!(["PAGE", "\"x\"", "what", "b.", "\"y\"", "; "].map(given), [false, true, true, false, true, false]);
    let lost = |old: &str, new: &str| found.iter().map(|one| one.is_lost(old, new)).collect::<Vec<_>>();
    assert_eq!(lost("on go() {} Text()", "public func go() {} Text()"), [true, false, false]);
    assert_eq!(lost("Text()", "Text()"), [false, false, false]);
}
