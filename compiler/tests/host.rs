use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_page::host::Host;
use loom_page::view::{Logic, View};
use loom_page::{PropKey, Value};

#[derive(Default)]
struct Asked {
    calls: Vec<String>,
    strings: Vec<String>,
    language: u32,
}

struct App(Rc<RefCell<Asked>>);

impl Host for App {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, args: &[Value]) -> Value {
        let mut asked = self.0.borrow_mut();
        let n = args.first().and_then(Value::as_int).unwrap_or(0);
        asked.calls.push(n.to_string());
        Value::Int(n * 10)
    }

    fn string(&mut self, key: &str, args: &[Value]) -> Option<Rc<str>> {
        let mut asked = self.0.borrow_mut();
        let shown: Vec<String> = args.iter().map(Value::text).collect();
        asked.strings.push(format!("{key} {}", shown.join(" ")));
        (key != "missing %@").then(|| format!("{} {key} {}", asked.language, shown.join(" ")).into())
    }

    fn language(&mut self) {
        self.0.borrow_mut().language += 1;
    }
}

fn view(body: &str) -> (View, Rc<RefCell<Asked>>) {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let source = format!("title \"Host\"\nimport api\n{body}\n");
    let options = Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false };
    let document = compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    let asked = Rc::new(RefCell::new(Asked::default()));
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(App(asked.clone())));
    view.update(1.0);
    (view, asked)
}

fn texts(view: &View) -> Vec<String> {
    let items = view.items();
    items
        .children(items.root())
        .iter()
        .map(|&i| view.items().value_of(view.document(), i, PropKey::Text).map(|v| v.text()).unwrap_or_default())
        .collect()
}

#[test]
fn the_view_calls_the_app() {
    let (mut view, asked) = view("state n = 1\non bump() { n += 1 }\nVStack {\n    Text(\"\\(api.lookup(n))\")\n}");
    assert_eq!(texts(&view), ["10"]);
    view.send("bump", &[]);
    view.update(1.0);
    assert_eq!(texts(&view), ["20"]);
    assert_eq!(asked.borrow().calls, ["1", "2"]);
}

#[test]
fn strings_are_asked_once_until_the_language_changes() {
    let (mut view, asked) = view(
        "state n = 1\nstate other = 0\non bump() { other += 1 }\nVStack {\n    \
         Text(l10n(\"hi %@\", n))\n    Text(l10n(\"missing %@\", n))\n    Text(\"\\(other) \\(l10n(\"hi %@\", n))\")\n    \
         Text(l10nPlural(\"apples\", n))\n}",
    );
    assert_eq!(texts(&view), ["0 hi %@ 1", "missing 1", "0 0 hi %@ 1", "0 apples_other 1"]);
    view.send("bump", &[]);
    view.update(1.0);
    assert_eq!(asked.borrow().strings, ["hi %@ 1", "missing %@ 1", "hi %@ 1", "apples_other 1", "hi %@ 1"]);
    asked.borrow_mut().strings.clear();
    assert!(!view.needs_update());
    view.language();
    assert!(view.needs_update());
    view.update(1.0);
    assert_eq!(texts(&view), ["1 hi %@ 1", "missing 1", "1 1 hi %@ 1", "1 apples_other 1"]);
    assert_eq!(asked.borrow().strings.len(), 4, "every text that asks is asked again");
}
