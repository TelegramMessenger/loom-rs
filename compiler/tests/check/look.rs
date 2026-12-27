use loom_compiler::ModuleSource;
use loom_compiler::next::Options;
use loom_compiler::next::check::look;

use crate::support::example;

fn told(text: &str, may_be_page: bool) -> Vec<String> {
    let resolver = |path: &str, _: Option<&str>| match path {
        "./parts.loom" => Ok(ModuleSource { id: "parts.loom".into(), text: example("parts") }),
        _ => Err(format!("There is no {path}")),
    };
    let options = Options { resolver: Some(&resolver), id: Some("page.loom"), ..Options::default() };
    let (files, mistakes) = look(text, &options, may_be_page);
    let told = mistakes.iter().map(|mistake| format!("{} {}", files.line_and_column(mistake.place).0, mistake.message));
    told.collect()
}

#[test]
fn a_right_file_has_no_mistake_without_its_page_named() {
    for name in ["first", "counter", "tasks", "settings", "people", "parts"] {
        assert_eq!(told(&example(name), true), [""; 0], "{name}");
        assert_eq!(told(&example(name), false), [""; 0], "{name}");
    }
}

#[test]
fn what_the_output_cannot_do_is_told() {
    let columns = "110 Columns of different widths can't be compiled";
    for (name, mistake) in [("recipes", columns), ("weather", "15 mix can't be compiled")] {
        assert_eq!(told(&example(name), true), [mistake], "{name}");
        assert_eq!(told(&example(name), false), [""; 0], "{name}");
    }
}

#[test]
fn a_file_of_parts_needs_no_page() {
    for text in ["", "type A { a: int }", "func twice(n: int) -> int = n * 2"] {
        assert_eq!(told(text, true), [""; 0], "{text}");
    }
    let parts = "component A { slot row }\ncomponent B { VStack { content } }\ncomponent C { Text(1) }";
    let found = told(parts, true);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("3 "), "{found:?}");
}

#[test]
fn the_component_that_no_other_uses_is_the_page() {
    let page = "component Row { Text(\"a\") }\ncomponent Page {\n  Row().onTap { scroll.to(\"b\") }\n}";
    assert_eq!(told(page, true), ["3 No view has the id `b`"]);
    assert_eq!(told(page, false), [""; 0]);
}

#[test]
fn the_component_named_like_the_file_is_the_page() {
    for name in ["Page", "PAGE"] {
        let page = format!(
            "component {name} {{\n  Text(\"a\").onTap {{ scroll.to(\"b\") }}\n}}\ncomponent Other {{ Text(\"a\") }}"
        );
        assert_eq!(told(&page, true), ["2 No view has the id `b`"]);
        assert_eq!(told(&page.replace(name, "Row"), true), [""; 0]);
    }
}

#[test]
fn a_name_with_a_capital_is_warned_about_in_the_editor() {
    let page = "import Parts from \"./parts.loom\"\ncomponent Page {\n  let Count = 1\n  Text(\"\\(Count)\")\n}";
    let wanted =
        ["1 The name of an import starts with a small letter", "3 The name of a `let` starts with a small letter"];
    assert_eq!(told(page, true), wanted);
    assert_eq!(told(page, false), wanted);
}

#[test]
fn every_mistake_is_told() {
    let page = "component Page {\n  Text(1)\n  Txt(\"a\")\n  Text(name)\n}";
    assert_eq!(told(page, true).len(), 3, "{:?}", told(page, true));
}
