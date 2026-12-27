use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_page::drawing::{Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::look::Theme;
use loom_page::numbers::Counter;
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, Value};

struct App(Rc<RefCell<Vec<u64>>>);

impl Host for App {
    fn subscribe(&mut self, subscription: u64, _: u32, _: &[Value]) -> Option<Value> {
        self.0.borrow_mut().push(subscription);
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, _: &[Value]) -> Value {
        Value::Null
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, _: &Text, _: f64) -> TextSize {
        TextSize::default()
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }
}

const PAGE: &str = r#"title "Numbers"
import api
state rows = 2
state got = 0
state feed = 0 from api.feed("news")
on ask() { let v = await api.fetch(1); got = v }
on grow() { rows += 1 }
VStack {
    for i in rows { Text("\(i) \(feed)") }
}
"#;

fn document() -> Document {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(PAGE, &options).unwrap_or_else(|e| panic!("{e}")).document
}

struct Page {
    view: View,
    subscribed: Rc<RefCell<Vec<u64>>>,
    calls: Vec<u64>,
    now: f64,
}

impl Page {
    fn open(counter: Counter) -> Page {
        let (document, subscribed) = (document(), Rc::new(RefCell::new(Vec::new())));
        let logic = Arc::new(Logic::prepare(&document));
        let host = Box::new(App(subscribed.clone()));
        let mut view = View::counted(counter, logic, document, host, Theme::default());
        view.resize(100.0, 100.0, 1.0);
        let mut page = Page { view, subscribed, calls: Vec::new(), now: 0.0 };
        page.update();
        page
    }

    fn update(&mut self) {
        self.now += 1.0;
        self.view.update(self.now);
        while let Some(event) = self.view.next_event() {
            if let Event::Await { call, .. } = event {
                self.calls.push(call);
            }
        }
    }

    fn send(&mut self, name: &str) {
        self.view.send(name, &[]);
        self.update();
    }

    fn reload(&mut self) {
        let document = document();
        let host = Box::new(App(self.subscribed.clone()));
        self.view.reload(Arc::new(Logic::prepare(&document)), document, host);
        self.update();
    }

    fn items(&self) -> Vec<u64> {
        self.view.drawing().unwrap().entries().iter().map(|e| e.id).collect()
    }
}

fn differ(mut numbers: Vec<u64>) -> bool {
    let count = numbers.len();
    numbers.sort_unstable();
    numbers.dedup();
    numbers.len() == count
}

#[test]
fn pages_that_share_a_counter_share_no_number() {
    let counter = Counter::default();
    let mut pages = [Page::open(counter.clone()), Page::open(counter)];
    for page in &mut pages {
        page.send("ask");
        page.send("grow");
    }
    let old = pages[0].items();
    pages[0].reload();
    pages[1].send("grow");
    for page in &mut pages {
        page.send("ask");
    }
    let calls: Vec<u64> = pages.iter().flat_map(|p| p.calls.clone()).collect();
    let subscriptions: Vec<u64> = pages.iter().flat_map(|p| p.subscribed.borrow().clone()).collect();
    assert_eq!((calls.len(), subscriptions.len()), (4, 3));
    assert!(differ(calls));
    assert!(differ(subscriptions));
    assert!(old.len() > 3);
    assert!(differ(pages.iter().flat_map(Page::items).chain(old).collect()));
}
