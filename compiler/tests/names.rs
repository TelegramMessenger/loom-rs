use std::fs;
use std::path::Path;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile, next};
use loom_page::host::NoHost;
use loom_page::keys::{Key, Taken};
use loom_page::look::Theme;
use loom_page::view::{Event, Logic, To, View, WHOLE};
use loom_page::{Document, Extra, PropKey, Value, file};

const START: f64 = 1_750_000_000.0;

const NAMES: [&str; 6] = ["change", "link", "loadMore", "key", "keyUp", "fieldKey"];

const OLD_PAGE: &str = "state feed = 0 from api.feed(1)\nstate code = \"\"\n\
    VStack { Text { Span(\"terms\").link(\"a.b\") }.id(\"terms\"); TextField(\"Code\", text: $code).id(\"code\")\n\
    ScrollView { VStack(spacing: 0) { for i in range(20) key i { Text(\"x\").frame(height: 20) } }\
    .loadMore(id: \"feed\", loading: false) }.frame(height: 200) }";

fn document(heard: bool) -> Document {
    let functions: String =
        NAMES.iter().map(|n| format!("    public func {n}(a: int) {{ log = \"\\(log)[{n} \\(a)]\" }}\n")).collect();
    let when = |modifier: &str, says: &str| {
        if heard { format!("{modifier} log = \"\\(log)[engine_{says}]\" }}") } else { String::new() }
    };
    let source = format!(
        r#"extern source follow(user: int) -> int

component Page {{
    state log = ""
    state feed: int = 0 from follow(1)
    state code = ""
    {change}
{functions}
    VStack(spacing: 8, alignment: .center) {{
        Text {{ Span("terms").link("a.b") }}.id("terms"){link}
        TextField($code, placeholder: "Code").id("code"){field_key}
        ScrollView {{
            VStack(alignment: .center) {{ for i in range(20) {{ Text("x").frame(height: 20) }} }}
        }}{load_more}.frame(height: 200)
    }}{key}
}}
"#,
        change = when("on change(of: feed) {", "change feed"),
        link = when(".onLink { url =>", "link \\(url)"),
        field_key = when(".onKey(\"Up\") {", "fieldKey up"),
        load_more = when(".onLoadMore(when: code == \"\") {", "loadMore feed"),
        key = when(".onKey(\"F1\") {", "key f1"),
    );
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    let document = next::compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    file::read(&file::write(&document)).unwrap()
}

fn old_document(own: bool, dotted: bool) -> Document {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let handlers = |of: &str| -> String {
        NAMES.iter().map(|n| format!("on {of}{n}(a) {{ log = \"\\(log)[{of}{n} \\(a)]\" }}\n")).collect()
    };
    let engines = if dotted { handlers("engine_") } else { String::new() };
    let source = format!("title \"Names\"\nimport api\nstate log = \"\"\n{}{engines}{OLD_PAGE}\n", handlers(""));
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let mut document = compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    for handler in &mut document.handlers {
        if let Some(name) = handler.name.strip_prefix("engine_") {
            handler.name = format!(".{name}").into();
        }
    }
    document.extra = own.then(|| Box::new(Extra { own_names: true, ..Extra::default() }));
    file::read(&file::write(&document)).unwrap()
}

struct Page {
    view: View,
    used: Vec<Taken>,
    now: f64,
}

impl Page {
    fn driven(document: Document) -> Page {
        let mut view = View::drawn(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost), Theme::default());
        view.resize(300.0, 400.0, 1.0);
        view.update(START);
        let mut page = Page { view, used: Vec::new(), now: START };
        page.drive(5);
        page
    }

    fn drive(&mut self, n: i64) {
        assert!((1..10).any(|subscription| self.view.deliver(subscription, Value::Int(n))));
        let code = self.id("code");
        self.key("f1", 0, true);
        self.key("f1", 0, false);
        self.key("up", code, true);
        let terms = self.id("terms");
        self.view.focus(To::Item(terms, WHOLE));
        self.now += 1.0;
        self.view.update(self.now);
        self.key("return", 0, true);
    }

    fn reload(&mut self, document: Document) {
        self.view.reload(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost));
        self.view.set(self.view.slot("log").unwrap(), Value::string(""));
        self.now += 1.0;
        self.view.update(self.now);
    }

    fn key(&mut self, name: &str, field: u64, down: bool) {
        let key = Key { name, modifiers: 0, field, down, repeats: false, sends: false };
        self.used.push(self.view.key(&key).unwrap());
    }

    fn id(&self, name: &str) -> u64 {
        let items = self.view.items();
        let mut stack = vec![items.root()];
        while let Some(item) = stack.pop() {
            let id = items.value_of(self.view.document(), item, PropKey::Id);
            if id.is_some_and(|id| id.as_str() == Some(name)) {
                return items.id(item);
            }
            stack.extend(items.children(item));
        }
        panic!("no {name}")
    }

    fn log(&self) -> String {
        self.view.slots()[self.view.slot("log").unwrap()].text()
    }

    fn links(&mut self) -> Vec<Event> {
        let events = std::iter::from_fn(|| self.view.next_event());
        events.filter(|e| matches!(e, Event::Named { .. })).collect()
    }
}

const HEARD: &str = "[loadMore feed][change feed][key f1][keyUp f1][fieldKey up][link a.b]";
const NEW_HEARD: &str =
    "[engine_loadMore feed][engine_change feed][engine_key f1][engine_fieldKey up][engine_link a.b]";

#[test]
fn the_engine_calls_the_page_by_its_plain_names() {
    let mut page = Page::driven(old_document(false, false));
    assert_eq!(page.log(), HEARD);
    assert_eq!(page.used, [Taken::Used; 4]);
    assert_eq!(page.links(), []);
}

#[test]
fn a_page_with_names_of_its_own_is_called_by_the_dotted_ones() {
    let mut page = Page::driven(old_document(true, true));
    assert_eq!(page.log(), HEARD.replace('[', "[engine_"));
    assert_eq!(page.used, [Taken::Used; 4]);
    assert_eq!(page.links(), []);

    let mut page = Page::driven(document(true));
    assert_eq!(page.log(), NEW_HEARD);
    assert_eq!(page.used, [Taken::Used, Taken::Unused, Taken::Used, Taken::Used], "it can't hear a key let go");
    assert_eq!(page.links(), []);
}

#[test]
fn a_page_with_names_of_its_own_can_leave_the_engine_s_out() {
    for document in [document(false), old_document(true, false)] {
        let mut page = Page::driven(document);
        assert_eq!(page.log(), "");
        assert_eq!(page.used, [Taken::Unused, Taken::Unused, Taken::Unused, Taken::Used]);
        assert_eq!(page.links(), [Event::Named { name: "link".into(), args: vec![Value::string("a.b")] }]);
        for name in NAMES {
            assert!(page.view.send(name, &[Value::Int(1)]), "the app still reaches {name}");
        }
        assert_eq!(page.log(), "[change 1][link 1][loadMore 1][key 1][keyUp 1][fieldKey 1]");
    }
}

#[test]
fn the_app_reaches_no_dotted_name() {
    for document in [document(true), old_document(true, true), old_document(false, false)] {
        let mut page = Page::driven(document);
        let log = page.log();
        for name in NAMES {
            assert!(!page.view.send(&format!(".{name}"), &[Value::Int(1)]), "{name}");
        }
        assert_eq!(page.log(), log);
    }
}

#[test]
fn a_reload_changes_the_names_with_the_page() {
    let mut page = Page::driven(document(true));
    let old_heard = HEARD.replace('[', "[engine_");
    for (n, next, heard) in [
        (6, old_document(false, false), HEARD),
        (7, document(true), NEW_HEARD),
        (8, old_document(false, false), HEARD),
        (3, old_document(true, true), &*old_heard),
        (4, document(true), NEW_HEARD),
    ] {
        page.reload(next);
        page.drive(n);
        assert_eq!(page.log(), heard, "{n}");
        assert_eq!(page.links(), []);
    }
    page.reload(document(false));
    page.drive(9);
    assert_eq!(page.log(), "");
    assert_eq!(page.links().len(), 1);
}
