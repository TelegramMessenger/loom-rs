use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use loom_compiler::contract::{Contract, Event, Function, Handler, Place, Shape, State, Text, Type};
use loom_compiler::libraries::{FunctionKind, Libraries, Library};
use loom_compiler::next::contract::{At, Members, Message, Parameter, Told};
use loom_compiler::next::syntax::CodeKind;
use loom_compiler::syntax::LoomType;
use loom_compiler::{ModuleSource, Options, Prelude, compile, contract, next};
use loom_page::view::{Logic, View};
use loom_page::{Document, Value};

const PRELUDE: &str = "component Titled(title, count = 0) {\n    Text(l10n(title))\n    VStack { content }\n}\n";

const ICONS: &str = r#"{"name": "icons", "functions": [
    {"name": "named", "parameters": ["name", "size"], "optional": 1},
    {"name": "rows", "parameters": ["columns", "cell"], "kind": "source"},
    {"name": "show", "parameters": ["id"], "kind": "action"},
    {"name": "find", "parameters": ["text"], "kind": "async"}
]}"#;

fn contract_of(source: &str) -> Contract {
    let mut libraries = Libraries::standard();
    libraries.declare(Library::from_json(ICONS).unwrap());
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
        [Handler {
            name: "refresh".into(),
            parameters: vec!["count".into(), "all".into()],
            types: vec![LoomType::Unknown; 2],
            place: at(14, 4)
        }]
    );
    let text = |key: &str, arguments: usize, place: Place| Text { key: key.into(), arguments, place };
    assert_eq!(
        found.strings,
        [text("Closed", 0, at(16, 5)), text("Hidden", 1, at(16, 52)), text("Open", 0, at(16, 5))]
    );
}

#[test]
fn it_says_what_the_page_calls() {
    let page = r#"import format
import icons
import scroll
import ui
type Row { id: int, icon: string }
type Data { rows: [Row], empty: bool }
func mark(row: Row) -> string = icons.named(row.icon, 12)
func unused(x) = icons.named(x)
state data: Data = ["rows": [], "empty": true] from icons.rows(8, 1.5)
state found = ""
VStack {
    Text(mark(data.rows[0]))
    Text(icons.named("a", 12.5))
    Text(icons.named(found))
    Text(format.number(1)).onTap { icons.show(3); ui.focus("a") }
    Text("").onTap { found = await icons.find(found) }
}
"#;
    let found = contract_of(page);
    let function = |name: &str, kind, arguments: &[&str], state: Option<&str>, place: Place| Function {
        name: name.into(),
        kind,
        arguments: arguments.iter().map(|a| named(a)).collect(),
        state: state.map(str::to_owned),
        place,
    };
    assert_eq!(
        found.functions,
        [
            function("icons.find", FunctionKind::Async, &["string"], None, at(16, 30)),
            function("icons.named", FunctionKind::Pure, &["string", "double"], None, at(7, 33)),
            function("icons.named", FunctionKind::Pure, &["string"], None, at(14, 10)),
            function("icons.rows", FunctionKind::Source, &["int", "double"], Some("data"), at(9, 53)),
            function("icons.show", FunctionKind::Action, &["int"], None, at(15, 36)),
        ]
    );
    assert_eq!(found.libraries, ["icons"]);
    assert_eq!(found.modules, []);
}

#[test]
fn a_new_page_says_what_it_needs_and_what_it_calls() {
    let page = r#"type Chat { id: int, title: string, tags: [string]?, kind: Kind }
enum Kind { plain, secret }
extern library icons {
    func named(name: string, size: number = 16) -> string
    source rows(columns: int) -> [int]
    async func find(text: string) -> string
    func size(name: string) -> number
}
extern action show(id: int)
let side = 12

component Titled(title: string) { Text(title) }

component Page(chats: [Chat], $sounds: bool, volume: number = 0.5) {
    event typed(text: string)
    event open(id: int, at: int, kind: Kind, chat: Chat)
    state query = ""
    state isOpen = false
    state cells: [int] = [] from icons.rows(8)

    func unused() -> string = l10n("Unused")
    func unusedSize() -> number = icons.size("a")
    func mark(chat: Chat) -> string = icons.named(chat.title)
    public func refresh(count: int, all: bool = false) { isOpen = false }

    VStack {
        Titled(isOpen ? l10n("Open") : l10n("Closed"))
        Text(l10n("Hidden", side))
        Text(l10n("Rooms", count: cells.count()))
        Toggle($sounds)
        TextField($query).onChange { now => emit typed(now) }
        for chat, i in chats key chat.id {
            Text(mark(chat)).onTap { emit open(chat.id, i, chat.kind, chat); isOpen = true }
        }
        Text("Find").onTap { show(3); query = await icons.find(query) }
        Text("\(volume)")
    }
}"#;
    let options = next::Options { id: Some("page.loom"), component: Some("Page"), ..next::Options::default() };
    let found = next::contract(page, &options).unwrap();
    let name = |name: &str| Told::Name(name.into());
    let declared = |name: &str| Told::Declared { name: name.into(), file: "page.loom".into() };
    let of = |all: &[Parameter]| all.iter().map(|one| (one.name.clone(), one.ty.clone())).collect::<Vec<_>>();
    let place = |at: &At| {
        assert_eq!(at.file, "page.loom");
        (at.line, at.column)
    };
    let said = |all: &[Message]| {
        all.iter().map(|one| (one.name.clone(), of(&one.parameters), place(&one.at))).collect::<Vec<_>>()
    };
    assert_eq!(found.component, "Page");
    let chats = Told::List(Box::new(declared("Chat")));
    assert_eq!(
        of(&found.parameters),
        [("chats".into(), chats), ("sounds".into(), name("bool")), ("volume".into(), name("number"))]
    );
    let asked: Vec<_> = found.parameters.iter().map(|one| (one.binding, one.default.clone())).collect();
    assert_eq!(asked, [(false, None), (true, None), (false, Some(Value::Double(0.5)))]);
    let open = [("id", name("int")), ("at", name("int")), ("kind", declared("Kind")), ("chat", declared("Chat"))];
    assert_eq!(
        said(&found.events),
        [
            ("typed".into(), vec![("text".into(), name("string"))], (15, 5)),
            ("open".into(), open.map(|(name, ty)| (name.into(), ty)).to_vec(), (16, 5)),
        ]
    );
    let refresh = vec![("count".into(), name("int")), ("all".into(), name("bool"))];
    assert_eq!(said(&found.handlers), [("refresh".into(), refresh, (24, 5))]);
    assert_eq!(found.handlers[0].parameters[1].default, Some(Value::Bool(false)));
    let types: Vec<_> = found.types.iter().map(|one| (&*one.name, place(one.at.as_ref().unwrap()))).collect();
    assert_eq!(types, [("Chat", (1, 1)), ("Kind", (2, 1))]);
    let Members::Fields(fields) = &found.types[0].members else { panic!("{:?}", found.types[0]) };
    let tags = Told::Optional(Box::new(Told::List(Box::new(name("string")))));
    assert_eq!(
        of(fields),
        [
            ("id".into(), name("int")),
            ("title".into(), name("string")),
            ("tags".into(), tags),
            ("kind".into(), declared("Kind"))
        ]
    );
    assert_eq!(found.types[1].members, Members::Cases(vec![("plain".into(), None), ("secret".into(), None)]));
    let calls: Vec<_> =
        found.functions.iter().map(|one| (one.kind, &*one.app_name, one.is_used, place(&one.at))).collect();
    assert_eq!(
        calls,
        [
            (CodeKind::Function, "icons.named", true, (4, 5)),
            (CodeKind::Source, "icons.rows", true, (5, 5)),
            (CodeKind::Async, "icons.find", true, (6, 5)),
            (CodeKind::Function, "icons.size", false, (7, 5)),
            (CodeKind::Action, "page.loom.show", true, (9, 1)),
        ]
    );
    let texts: Vec<_> = found.texts.iter().map(|one| (&*one.key, one.values, one.is_plural, place(&one.at))).collect();
    assert_eq!(
        texts,
        [
            ("Open", 0, false, (27, 25)),
            ("Closed", 0, false, (27, 40)),
            ("Hidden", 1, false, (28, 14)),
            ("Rooms", 0, true, (29, 14))
        ]
    );
    assert_eq!(found.files, ["page.loom"]);
}

#[test]
fn a_new_page_says_what_it_imports() {
    let parts = r#"extern library icons { func named(name: string) -> string }
component Part() { Text(icons.named(l10n("Part"))) }
"#;
    let resolve = |_: &str, _: Option<&str>| Ok(ModuleSource { id: "parts.loom".into(), text: parts.into() });
    let options = next::Options {
        id: Some("page.loom"),
        component: Some("Page"),
        resolver: Some(&resolve),
        ..next::Options::default()
    };
    let found = next::contract("import \"./parts.loom\"\ncomponent Page { Part() }\n", &options).unwrap();
    assert_eq!(found.files, ["page.loom", "parts.loom"]);
    let functions: Vec<_> = found.functions.iter().map(|one| (&*one.app_name, &*one.at.file, one.at.line)).collect();
    assert_eq!(functions, [("icons.named", "parts.loom", 1)]);
    let texts: Vec<_> = found.texts.iter().map(|one| (&*one.key, &*one.at.file, one.at.line)).collect();
    assert_eq!(texts, [("Part", "parts.loom", 2)]);
}

#[test]
fn a_function_too_long_to_inline_has_arguments_of_its_own_types() {
    let body = vec!["icons.named(x, n)"; 40].join(" + ");
    let page = format!("import icons\nfunc long(x, n: int) -> string = {body}\nText(long(\"a\", 1))\n");
    let found = contract_of(&page);
    let arguments: Vec<_> = found.functions.iter().map(|f| f.arguments.clone()).collect();
    assert_eq!(arguments, [vec![LoomType::Unknown, named("int")]]);
}

#[test]
fn a_handler_s_parameters_have_the_types_of_the_states_they_go_to() {
    let page = r#"type Chat { id: int }
state docked = false
state width = 1.5
state chats: [Chat] = []
state names = [""]
state any = []
on dock(value) { docked = value }
on size(w, h) { if h { width = w } }
on add(chat, name) { chats.append(chat); withAnimation { names = name } }
on mixed(x) { docked = x; width = x }
on last(x) { let x = 1; width = x }
on every(x) { any = x }
Text("")
"#;
    let found = contract_of(page);
    let types = |name: &str| found.handlers.iter().find(|h| h.name == name).unwrap().types.clone();
    assert_eq!(types("dock"), [named("bool")]);
    assert_eq!(types("size"), [named("double"), LoomType::Unknown]);
    assert_eq!(types("add"), [named("Chat"), list(named("string"))]);
    assert_eq!(types("mixed"), [LoomType::Unknown]);
    assert_eq!(types("last"), [LoomType::Unknown]);
    assert_eq!(types("every"), [list(LoomType::Unknown)]);
}

#[test]
fn the_builtins_that_answer_yes_or_no_and_the_keys_held_are_typed() {
    let page = r#"state names: [string] = []
state name = ""
VStack {
    Rect().onTap { emit("tap", modifiers.contains("ctrl"), modifiers) }
    Rect().onMenu { emit("menu", modifiers) }
    Rect().onScroll { emit("wheel", modifiers) }
    Rect().onTap { emit("tests", contains(names, name), isEmpty(names), name.startsWith("a"), endsWith(name, "z"), regexMatches(name, "^a")) }
}
"#;
    let found = contract_of(page);
    let arguments = |name: &str| found.events.iter().find(|e| e.name == name).unwrap().arguments.clone();
    let keys = list(named("string"));
    assert_eq!(arguments("tap"), [named("bool"), keys.clone()]);
    assert_eq!(arguments("menu"), std::slice::from_ref(&keys));
    assert_eq!(arguments("wheel"), [keys]);
    assert_eq!(arguments("tests"), vec![named("bool"); 5]);
}

#[test]
fn a_menu_and_a_tap_give_the_place_on_the_page_as_numbers() {
    let page = r#"VStack {
    Rect().onMenu { emit("menu", x, y, rootX, rootY) }
    Rect().onTap { emit("tap", rootX, rootY) }
}
"#;
    let found = contract_of(page);
    let arguments = |name: &str| found.events.iter().find(|e| e.name == name).unwrap().arguments.clone();
    assert_eq!(arguments("menu"), vec![named("double"); 4]);
    assert_eq!(arguments("tap"), vec![named("double"); 2]);
}

#[test]
fn it_says_what_the_page_imports() {
    let text = "import icons\ncomponent Part() { Text(icons.named(\"b\")) }\n";
    let resolve = |_: &str, _: Option<&str>| Ok(ModuleSource { id: "parts.loom".into(), text: text.into() });
    let mut libraries = Libraries::standard();
    libraries.declare(Library::from_json(ICONS).unwrap());
    let options = Options {
        prelude: None,
        libraries: &libraries,
        resolver: Some(&resolve),
        source_id: Some("page.loom"),
        lints: false,
        pixels: false,
    };
    let found = contract("import format\nimport \"./parts.loom\"\nPart()\n", &options).unwrap();
    assert_eq!(found.libraries, ["icons"]);
    assert_eq!(found.modules.iter().map(|m| m.path.as_str()).collect::<Vec<_>>(), ["./parts.loom"]);
    assert_eq!(found.functions.len(), 1);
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
        "compiler/pages/demos",
        "compiler/pages/edge",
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
                source_id: path.to_str(),
                lints: false,
                pixels: false,
            };
            let compiled = match compile(&source, &options) {
                Ok(compiled) => compiled,
                Err(error) => {
                    assert!(!next::is_converted(&source), "{}: {error}", path.display());
                    continue;
                }
            };
            if next::is_converted(&source) {
                let options = next::Options::of(&options, None).unwrap();
                let found = next::contract(&source, &options).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                assert!(found.parameters.len() <= compiled.document.state.len(), "{}", path.display());
                let json = loom_page::json::parse(&found.json()).unwrap();
                assert!(json.as_record().is_some_and(|told| !told.is_empty()), "{}", path.display());
                pages += 1;
                continue;
            }
            let found = contract(&source, &options).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(found.states.len() <= compiled.document.state.len(), "{}", path.display());
            let json = loom_page::json::parse(&found.json("page.loom")).unwrap();
            assert_eq!(json.as_record().unwrap().len(), 11);
            pages += 1;
        }
    }
    assert!(pages > 40, "only {pages} pages");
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

#[test]
fn a_component_changes_the_part_of_a_state_it_was_given() {
    let page = r#"type Row { on: bool, count: int }

component Flip($on: bool) { Text("").onTap { on = !on } }
component Pass($on: bool) { Flip($on) }
component Add($n: int) { Text("").onTap { n += 2 } }
component Switch($on: bool) { Text("").onTap { on.toggle() } }

component Page {
    state flags = [false, false, false]
    state rows = [Row(on: false, count: 1), Row(on: false, count: 1)]
    state settings = Row(on: false, count: 5)

    VStack {
        for flag, i in flags key i { Pass($flags[i]).id("flag\(i)") }
        for row, i in rows key i { Add($rows[i].count).id("count\(i)") }
        Switch($settings.on).id("on")
    }
}"#;
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    let document = next::compile(page, &options).unwrap_or_else(|e| panic!("{e}")).document;
    assert_parts_change(document);
}

#[test]
fn a_component_of_an_old_page_changes_the_part_of_a_state_it_was_given() {
    let page = r#"type Row { on: bool, count: int }
component Flip(on) { Text("").onTap { on = !on } }
component Pass(on) { Flip(on: on) }
component Add(n) { Text("").onTap { n += 2 } }
component Switch(on) { Text("").onTap { on.toggle() } }
state flags = [false, false, false]
state rows: [Row] = [["on": false, "count": 1], ["on": false, "count": 1]]
state settings: Row = ["on": false, "count": 5]
VStack {
    for flag, i in flags key i { Pass(on: $flags[i]).id("flag\(i)") }
    for row, i in rows key i { Add(n: $rows[i].count).id("count\(i)") }
    Switch(on: $settings.on).id("on")
}
"#;
    let options = Options {
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let document = compile(page, &options).unwrap_or_else(|e| panic!("{e}")).document;
    assert_parts_change(document);
    let changed: Vec<_> = contract_of(page).states.into_iter().filter(|s| s.changed_by_page).map(|s| s.name).collect();
    assert_eq!(changed, ["flags", "rows", "settings"]);
}

fn assert_parts_change(document: Document) {
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.update(0.0);
    let state = |view: &View, name: &str| view.slots()[view.slot(name).unwrap()].clone();
    let field = |value: &Value, name: &str| value.as_record().unwrap().get(name).unwrap().clone();

    assert!(view.tap("flag1"));
    view.update(1.0);
    assert_eq!(state(&view, "flags"), Value::list(vec![Value::Bool(false), Value::Bool(true), Value::Bool(false)]));

    assert!(view.tap("count1"));
    view.update(2.0);
    let rows = state(&view, "rows");
    let rows = rows.as_list().unwrap();
    assert_eq!((field(&rows[0], "count"), field(&rows[1], "count")), (Value::Int(1), Value::Int(3)));

    assert!(view.tap("on"));
    view.update(3.0);
    let settings = state(&view, "settings");
    assert_eq!((field(&settings, "on"), field(&settings, "count")), (Value::Bool(true), Value::Int(5)));
}

#[test]
fn a_parameter_given_a_value_never_changes_a_state_of_its_name() {
    let wrong = |page: &str| {
        let options = Options {
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        compile(page, &options).err().unwrap().message
    };
    assert_eq!(
        wrong(
            "component Row(isOn) { Text(\"\").onTap { isOn = !isOn } }\nstate isOn = true\nstate a = true\nRow(isOn: a)"
        ),
        "isOn was given a value, and only a $state can be changed"
    );
    assert_eq!(
        wrong("component Add(list) { Text(\"\").onTap { list.append(1) } }\nstate lists = [[1]]\nAdd(list: $lists[0])"),
        "list is a part of lists: only =, a compound assignment and toggle() change it"
    );
    assert_eq!(
        wrong(
            "type Row { on: bool }\ncomponent Set(on) { Text(\"\").onTap { on = 1 } }\nstate rows: [Row] = [[\"on\": true]]\nSet(on: $rows[0].on)"
        ),
        "expected bool, got int"
    );
    assert_eq!(
        wrong("component Level(n) { Slider(value: n) }\nstate flags = [0.5]\nLevel(n: $flags[0])"),
        "a control binds a whole state, not a part of flags"
    );
}
