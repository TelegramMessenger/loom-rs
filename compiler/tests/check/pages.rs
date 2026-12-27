use std::fs;

use loom_compiler::next::contract::{Contract, Members};
use loom_compiler::next::files::Files;
use loom_compiler::next::{Options, compile, contract, show};
use loom_page::{Value, file, json};

use crate::support::{example, examples, with};

fn component(name: &str) -> Option<&'static str> {
    match name {
        "tasks" => Some("Tasks"),
        "people" => Some("People"),
        "recipes" => Some("Cook"),
        "weather" => Some("Weather"),
        "album" => Some("Album"),
        _ => None,
    }
}

#[test]
fn a_page_is_checked_as_by_hand() {
    for name in ["first", "counter", "tasks"] {
        let checked = with(&example(name), component(name), &[]);
        let page = checked.page.as_ref().unwrap_or_else(|| panic!("{name}\n{}", checked.told()));
        let answer = |kind: &str| {
            let text = fs::read_to_string(examples().join("checked").join(name).with_extension(kind)).unwrap();
            text.replace("\r\n", "\n")
        };
        assert_eq!(show::page(page), answer("txt"), "{name}");
        assert_eq!(Contract::of(page, &Files::default()).json(), answer("json"), "{name}");
        assert_eq!(checked.told(), "", "{name}");
    }
}

#[test]
fn the_app_is_told_every_function_that_a_file_declares() {
    let declared = "type Poll { of: Kind = usual }\nenum Kind { plain, poll }\nlet usual: Kind = .poll\n\
         extern library people { func greet(name: string) -> string\nasync func find(of: Kind = usual) -> [Poll] }\n\
         extern action note(text: string)\n";
    let page = |declared: &str| format!("{declared}component Page {{ Text(people.greet(\"a\")) }}");
    let contract = contract(&page(declared), &Options::default()).unwrap();
    let functions: Vec<_> = contract.functions.iter().map(|one| (one.name.as_str(), one.is_used)).collect();
    assert_eq!(functions, [("greet", true), ("find", false), ("note", false)]);
    let types: Vec<_> = contract.types.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(types, ["Poll", "Kind"]);
    let default = contract.functions[1].parameters[0].default.clone();
    assert_eq!(default, Some(json::parse("{\"case\":\"poll\"}").unwrap()));
    let json = contract.json();
    let marked: Vec<_> = json.lines().filter(|line| line.contains("\"used\":false")).collect();
    assert!(marked.len() == 2 && marked.iter().all(|line| !line.contains("greet")), "{json}");
}

#[test]
fn a_default_that_is_worked_out_is_a_constant_for_the_app() {
    let page = "type Row { size: int = 2 + 3, half: number = 1 / 4, name: string = \"a\" + \"b\", long: int = \"abc\".count() }\n\
                component Page(rows: [Row]) { Text(\"\\(rows.count())\") }";
    let contract = contract(page, &Options::default()).unwrap();
    let Members::Fields(fields) = &contract.types[0].members else { panic!() };
    let defaults: Vec<_> = fields.iter().map(|field| field.default.clone()).collect();
    assert_eq!(defaults, [Some(Value::Int(5)), Some(Value::Double(0.25)), Some(Value::string("ab")), None]);
    assert!(fields.iter().all(|field| !field.needed));
}

#[test]
fn the_app_is_told_the_fields_of_the_language_s_own_records() {
    let page = "type Note { spans: [Span] }\ncomponent Page(notes: [Note], $place: Frame, side: HorizontalAlignment = .leading) {\n\
                event tapped(at: Point?)\nText(\"\\(notes.count()) \\(place.x)\").onTap { place = Frame(x: 1)\nemit tapped(nil) } }";
    let contract = contract(page, &Options::default()).unwrap();
    let names: Vec<_> = contract.types.iter().map(|one| (one.name.as_str(), one.at.is_some())).collect();
    let own = ["Frame", "HorizontalAlignment", "Point", "Span", "FontWeight", "FontDesign", "Digits"];
    assert_eq!(names, [("Note", true)].into_iter().chain(own.map(|name| (name, false))).collect::<Vec<_>>());
    let json = contract.json();
    let line = |name: &str| {
        let start = format!("\"name\":\"{name}\"");
        json.lines().find(|line| line.contains(&start) && !line.contains("\"type\":{\"list\"")).unwrap().trim()
    };
    assert_eq!(
        line("Point"),
        "{\"fields\":[{\"name\":\"x\",\"type\":\"number\"},{\"name\":\"y\",\"type\":\"number\"}],\"name\":\"Point\"},"
    );
    assert!(
        line("Frame").contains("{\"default\":0,\"name\":\"width\",\"needed\":false,\"type\":\"number\"}"),
        "{json}"
    );
    let span = line("Span");
    for field in [
        "{\"name\":\"text\",\"type\":\"string\"}",
        "{\"default\":false,\"name\":\"bold\",\"needed\":false,\"type\":\"bool\"}",
        "{\"default\":null,\"name\":\"weight\",\"needed\":false,\"type\":{\"any\":[{\"optional\":\"FontWeight\"},{\"optional\":\"int\"}]}}",
    ] {
        assert!(span.contains(field), "{field}\n{span}");
    }
    assert!(!span.contains("kerning"), "{span}");
    assert!(line("HorizontalAlignment").starts_with("{\"cases\":[{\"name\":\"leading\"}"), "{json}");
}

#[test]
fn a_function_that_a_page_does_not_use_costs_its_file_nothing() {
    let used = "extern library people { func greet(name: string) -> string }\n";
    let more = "extern library people { func greet(name: string) -> string\nfunc find(of: [Kind]) -> Poll? }\n\
         extern action note(text: string)\ntype Poll { of: Kind }\nenum Kind { plain, poll }\n";
    let bytes = |declared: &str| {
        let page = format!("component Page {{ Text(people.greet(\"a\")) }}\n{declared}");
        file::write(&compile(&page, &Options::default()).unwrap().document)
    };
    assert_eq!(bytes(used), bytes(more));
}

#[test]
fn the_pages_that_work_have_no_mistake() {
    for name in ["settings", "people", "recipes", "weather", "album"] {
        let checked = with(&example(name), component(name), &[]);
        assert_eq!(checked.told(), "", "{name}");
    }
}

#[test]
fn a_let_beside_a_slot_is_declared_once_for_each() {
    let line = "component Line(name: string) { VStack { Text(name) content slot trailing { Text(\"none\") } } }";
    for body in [
        "Line(\"a\") { let two = n * 2 Text(\"\\(two)\") trailing: { Text(\"\\(two)\").onTap { n = two } } }",
        "Line(\"a\") { let two = n * 2 let four = two * 2 trailing: { Text(\"\\(two) \\(four)\") } }",
        "Line(\"a\") { let all = [n, 2].map(one => one * n) trailing: { for one in all { Text(\"\\(one)\") } } }",
        "Line(\"a\") { let two = n * 2 trailing: { Line(\"b\") { let four = two * 2 trailing: { Text(\"\\(four)\") } } } }",
    ] {
        let checked = with(&format!("{line}\ncomponent Page {{ state n = 3\n{body} }}"), Some("Page"), &[]);
        assert_eq!(checked.told(), "", "{body}");
    }
}
