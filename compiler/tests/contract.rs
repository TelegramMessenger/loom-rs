use std::fs;
use std::path::{Path, PathBuf};

use loom_compiler::contract::{Contract, Event, Handler, Place, Shape, State, Text, Type};
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::syntax::LoomType;
use loom_compiler::{Options, Prelude, compile, contract};

const PRELUDE: &str = "component Titled(title, count = 0) {\n    Text(l10n(title))\n    VStack { content }\n}\n";

fn contract_of(source: &str) -> Contract {
    let libraries = Libraries::standard();
    let prelude = Prelude::parse(PRELUDE).unwrap();
    let options = Options {
        prelude: Some(&prelude),
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    contract(source, &options).unwrap()
}

fn named(name: &str) -> LoomType {
    LoomType::Named(name.into())
}

fn list(element: LoomType) -> LoomType {
    LoomType::List(Box::new(element))
}

fn at(line: u32, column: u32) -> Place {
    Place { line, column }
}

#[test]
fn a_page_says_what_it_needs() {
    let page = r#"import ui
title "Page"
type Chat { id: int, title: string, tags: [string]?, kind: Kind }
enum Kind { plain, secret }
let side = 12
state chats: [Chat] = []
state sounds = true
state volume = 0.5
state query = ""
state open = false
state untyped = []
state offset = 0.0
state size = ["width": 0, "height": 0]
on refresh(count, all) { open = false }
VStack {
    Titled(title: open ? "Open" : "Closed") { Text(l10n("Hidden", side)) }
    Toggle("", isOn: $sounds)
    TextField("", text: $query).onChange { emit("typed", newValue) }
    for chat, i in chats key chat.id {
        Text(chat.title).onTap { emit("open", chat.id, i, chat.kind, chat); open = true }.onHover { emit("over", hovering) }
    }
    for n in range(3) { Text("\(n)").onTap { let twice = n * 2; emit("number", twice) } }
    ScrollView(offset: $offset) { Text("\(query)").geometry($size) }
    Text("\(volume)").onTap { emit("number", volume); emit("none", untyped) }
}
"#;
    let found = contract_of(page);
    let state = |name: &str, ty: LoomType, changed_by_page: bool, line: u32| State {
        name: name.into(),
        ty,
        changed_by_page,
        place: at(line, 7),
    };
    assert_eq!(found.title, "Page");
    assert_eq!(
        found.states,
        [
            state("chats", list(named("Chat")), false, 6),
            state("sounds", named("bool"), true, 7),
            state("volume", named("double"), false, 8),
            state("query", named("string"), true, 9),
            state("open", named("bool"), true, 10),
            state("untyped", list(LoomType::Unknown), false, 11),
            state("offset", named("double"), true, 12),
            state("size", named("record"), true, 13),
        ]
    );
    let chat = vec![
        ("id".to_owned(), named("int")),
        ("kind".to_owned(), named("Kind")),
        ("tags".to_owned(), LoomType::Optional(Box::new(list(named("string"))))),
        ("title".to_owned(), named("string")),
    ];
    assert_eq!(
        found.types,
        [
            Type { name: "Chat".into(), shape: Shape::Record(chat), place: at(3, 6) },
            Type {
                name: "Kind".into(),
                shape: Shape::Cases(vec![("plain".into(), None), ("secret".into(), None)]),
                place: at(4, 6)
            },
        ]
    );
    let event = |name: &str, arguments: Vec<LoomType>, place: Place| Event { name: name.into(), arguments, place };
    assert_eq!(
        found.events,
        [
            event("typed", vec![named("string")], at(18, 49)),
            event("open", vec![named("int"), named("int"), named("Kind"), named("Chat")], at(20, 39)),
            event("over", vec![named("bool")], at(20, 106)),
            event("number", vec![named("double")], at(22, 70)),
            event("none", vec![list(LoomType::Unknown)], at(24, 60)),
        ]
    );
    assert_eq!(
        found.handlers,
        [Handler { name: "refresh".into(), parameters: vec!["count".into(), "all".into()], place: at(14, 4) }]
    );
    let text = |key: &str, arguments: usize, place: Place| Text { key: key.into(), arguments, place };
    assert_eq!(
        found.strings,
        [text("Closed", 0, at(16, 5)), text("Hidden", 1, at(16, 52)), text("Open", 0, at(16, 5))]
    );
}

fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let paths = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
    let mut files: Vec<PathBuf> = paths.filter(|p| p.extension().is_some_and(|x| x == extension)).collect();
    files.sort();
    files
}

#[test]
fn every_page_has_a_contract() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests");
    let mut libraries = Libraries::standard();
    for folder in ["compiler/libraries", "runtime/libraries"] {
        for path in files(&tests.join(folder), "json") {
            libraries.declare(Library::from_json(&fs::read_to_string(&path).unwrap()).unwrap());
        }
    }
    let folders = [
        "compiler/pages/edge",
        "compiler/pages/prototype",
        "compiler/pages/swift",
        "runtime/pages",
        "layout/pages",
        "interpreter/pages",
        "drawing/pages",
        "drawing/edges",
    ];
    let mut pages = 0;
    for folder in folders.map(|f| tests.join(f)) {
        let prelude = fs::read_to_string(folder.join("prelude.loom")).ok().map(|s| Prelude::parse(&s).unwrap());
        for path in files(&folder, "loom") {
            let source = fs::read_to_string(&path).unwrap();
            let options = Options {
                prelude: prelude.as_ref(),
                libraries: &libraries,
                resolver: None,
                source_id: None,
                lints: false,
                pixels: false,
            };
            let Ok(compiled) = compile(&source, &options) else { continue };
            let found = contract(&source, &options).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(found.states.len() <= compiled.document.state.len(), "{}", path.display());
            let json = loom_page::json::parse(&found.json("page.loom")).unwrap();
            assert_eq!(json.as_record().unwrap().len(), 8);
            pages += 1;
        }
    }
    assert!(pages > 50, "only {pages} pages");
}

#[test]
fn a_component_changes_the_state_it_was_given() {
    let parts = "component Inner(on) { Text(\"\").onTap { on = !on } }
component Row(isOn) { Inner(on: isOn) }
component Count(level, names) { Text(\"\").onTap { level += 1; names.append(\"a\"); emit(\"went\", level) } }
";
    let page = format!(
        "{parts}state isOn = \"\"\nstate a = true\nstate n = 1\nstate l = [\"\"]\nVStack {{ Row(isOn: $a); Count(level: $n, names: $l) }}"
    );
    let found = contract_of(&page);
    let changed: Vec<_> = found.states.iter().filter(|s| s.changed_by_page).map(|s| s.name.as_str()).collect();
    assert_eq!(changed, ["a", "n", "l"]);

    let wrong = |page: &str| {
        compile(
            page,
            &Options {
                prelude: None,
                libraries: &Libraries::standard(),
                resolver: None,
                source_id: None,
                lints: false,
                pixels: false,
            },
        )
        .err()
        .unwrap()
        .message
    };
    assert_eq!(
        wrong("component Row(isOn) { Text(\"\").onTap { isOn = !isOn } }\nstate a = true\nRow(isOn: a)"),
        "isOn was given a value, and only a $state can be changed"
    );
    assert_eq!(
        wrong("component Row(isOn) { Text(\"\").onTap { isOn = \"\" } }\nstate a: bool = true\nRow(isOn: $a)"),
        "expected bool, got string"
    );
}
