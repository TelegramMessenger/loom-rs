use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use loom_compiler::next::contract::{At, Members, Message, Parameter, Told};
use loom_compiler::next::syntax::CodeKind;
use loom_compiler::{ModuleSource, next};
use loom_page::view::{Logic, View};
use loom_page::{Document, Value};

#[test]
fn a_page_says_what_it_needs_and_what_it_calls() {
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
fn a_page_says_what_it_imports() {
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

fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let paths = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
    let mut files: Vec<PathBuf> = paths.filter(|p| p.extension().is_some_and(|x| x == extension)).collect();
    files.sort();
    files
}

#[test]
fn every_page_has_a_contract() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests");
    let folders = [
        "compiler/pages/demos",
        "runtime/pages",
        "layout/pages",
        "interpreter/pages",
        "drawing/pages",
        "drawing/edges",
    ];
    let mut pages = 0;
    for folder in folders.map(|f| tests.join(f)) {
        for path in files(&folder, "loom") {
            let source = fs::read_to_string(&path).unwrap();
            let options = next::Options { id: path.to_str(), ..next::Options::default() };
            let compiled = next::compile_with_contract(&source, &options);
            let (compiled, found) = compiled.unwrap_or_else(|e| panic!("{}: {}", path.display(), e[0]));
            assert!(found.parameters.len() <= compiled.document.state.len(), "{}", path.display());
            let json = loom_page::json::parse(&found.json()).unwrap();
            assert!(json.as_record().is_some_and(|told| !told.is_empty()), "{}", path.display());
            pages += 1;
        }
    }
    assert!(pages > 40, "only {pages} pages");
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
