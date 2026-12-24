use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_page::drawing::{Look, Text};
use loom_page::host::{Format, Host};
use loom_page::keys::{Key, Taken};
use loom_page::layout::TextSize;
use loom_page::look::Theme;
use loom_page::pointer::{DOWN, LEFT, MOUSE, Pointer, PointerResult, UP};
use loom_page::view::{Act, Event, Logic, To, View};
use loom_page::{ActionOp, Document, Extra, FirstValue, LongList, Value, file};

const START: f64 = 1000.0;

struct App(Rc<RefCell<Vec<String>>>);

impl App {
    fn asked(&self, what: &str, args: &[Value]) {
        let shown: Vec<String> = args.iter().map(Value::text).collect();
        self.0.borrow_mut().push(format!("{what} {}", shown.join(" ")));
    }
}

impl Host for App {
    fn subscribe(&mut self, _: u64, _: u32, args: &[Value]) -> Option<Value> {
        self.asked("subscribe", args);
        None
    }

    fn unsubscribe(&mut self, _: u64) {
        self.asked("unsubscribe", &[]);
    }

    fn call(&mut self, _: u32, args: &[Value]) -> Value {
        self.asked("call", args);
        Value::string(&format!("about {}", args[0].text()))
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, first: u64, count: u64) -> Vec<Value> {
        self.asked("rows", &[Value::Int(first as i64), Value::Int(count as i64)]);
        (first..first + count).map(|n| Value::Int(n as i64)).collect()
    }

    fn measure_text(&mut self, text: &Text, _: f64) -> TextSize {
        let length: usize = text.runs.iter().map(|r| r.text.chars().count()).sum();
        TextSize { width: length as f64 * 8.0, height: 20.0, baseline: 16.0, last_baseline: 16.0, lines: 1 }
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }
}

struct Page {
    view: View,
    asked: Rc<RefCell<Vec<String>>>,
    now: f64,
}

fn document(body: &str) -> Document {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let source = format!("title \"First\"\nimport api\nimport time\n{body}\n");
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

fn slot(document: &Document, name: &str) -> i32 {
    document.state.iter().position(|s| &*s.name == name).unwrap() as i32
}

fn needing(body: &str, names: &[&str]) -> Document {
    starting(body, names, "")
}

fn starting(body: &str, needed: &[&str], first: &str) -> Document {
    let mut document = document(&format!("on first() {{ {first} }}\n{body}"));
    let needed = needed.iter().map(|n| slot(&document, n)).collect();
    let at = document.handlers.iter().position(|h| &*h.name == "first").unwrap();
    let sets = &document.actions[document.handlers.remove(at).action as usize].ops;
    let first = sets.iter().map(|op| match op {
        ActionOp::Set { slot, expr } => FirstValue { slot: *slot, expr: *expr },
        other => panic!("{other:?}"),
    });
    document.extra = Some(Box::new(Extra { needed, first: first.collect(), ..Extra::default() }));
    document
}

impl Page {
    fn open(document: Document) -> Page {
        let asked = Rc::new(RefCell::new(Vec::new()));
        let theme = Theme { screen_reader: true, ..Theme::default() };
        let document = file::read(&file::write(&document)).unwrap();
        let mut view = View::drawn(Arc::new(Logic::prepare(&document)), document, Box::new(App(asked.clone())), theme);
        view.resize(300.0, 400.0, 1.0);
        Page { view, asked, now: START }
    }

    fn reload(&mut self, document: Document) {
        let app = Box::new(App(self.asked.clone()));
        let document = file::read(&file::write(&document)).unwrap();
        self.view.reload(Arc::new(Logic::prepare(&document)), document, app);
    }

    fn give(&mut self, name: &str, value: Value) {
        let slot = self.view.slot(name).unwrap();
        self.view.give(slot, value);
    }

    fn update(&mut self) {
        self.now += 1.0;
        self.view.update(self.now);
    }

    fn state(&self, name: &str) -> String {
        self.view.slots()[self.view.slot(name).unwrap()].text()
    }

    fn asked(&self) -> Vec<String> {
        self.asked.borrow_mut().drain(..).collect()
    }

    fn drawn(&self) -> usize {
        self.view.drawing().unwrap().entries().len()
    }

    fn named(&self, name: &str) -> u64 {
        let drawing = self.view.drawing().unwrap();
        drawing.entries().iter().find(|e| &*drawing.look(e).name == name).unwrap().id
    }

    fn click(&mut self, x: f64, y: f64) -> Vec<PointerResult> {
        let at = |action| Pointer {
            action,
            kind: MOUSE,
            button: LEFT,
            clicks: 1,
            x,
            y,
            time: self.now,
            ..Pointer::default()
        };
        [DOWN, UP].map(|action| self.view.pointer(&at(action))).into()
    }

    fn press(&mut self, name: &str) -> Taken {
        self.view.key(&Key { name, modifiers: 0, field: 0, down: true, repeats: false, sends: false }).unwrap()
    }
}

const PAGE: &str = "state user = \"\"\nstate title = \"\"\nstate log = \"\"\nstate feed = 0 from api.feed(user)\n\
    on note(text) { log = \"\\(log)[\\(text) of \\(user)]\" }\n\
    on key(name, held) { log = \"\\(log)[key \\(name)]\" }\n\
    on ask() { let v = await api.fetch(user); log = \"\\(log)[got \\(v)]\" }\n\
    VStack(spacing: 0) {\n\
        Text(api.lookup(user)).frame(width: 300, height: 40).onTap { log = \"\\(log)[tap]\" }.id(\"top\")\n\
        ScrollView { Rect().frame(height: 900) }.onChange { log = \"\\(log)[scroll]\" }.frame(height: 360).id(\"rows\")\n\
    }";

#[test]
fn a_page_waits_for_every_state_it_needs() {
    let mut page = Page::open(needing(PAGE, &["user", "title"]));
    assert_eq!(page.view.missing(), ["user", "title"]);
    page.update();
    assert_eq!((page.drawn(), page.asked()), (0, vec![]), "nothing of the page has run");
    assert!(!page.view.needs_update(), "another update gives the same");
    page.give("title", Value::string("Hello"));
    assert!(page.view.needs_update());
    page.update();
    assert_eq!((page.view.missing(), page.drawn(), page.asked()), (vec!["user"], 0, vec![]));
    page.give("user", Value::string("Anna"));
    assert!(page.view.needs_update());
    page.update();
    assert_eq!(page.view.missing(), [""; 0]);
    assert_eq!(page.asked(), ["call Anna", "subscribe Anna"]);
    assert!(page.drawn() > 0);
}

#[test]
fn an_empty_value_is_a_value() {
    let mut page = Page::open(needing(PAGE, &["user"]));
    page.update();
    assert!(!page.view.needs_update());
    page.give("user", Value::string(""));
    assert!(page.view.needs_update(), "though the state is what it was");
    page.update();
    assert_eq!(page.asked(), ["call ", "subscribe "]);
}

#[test]
fn a_page_given_everything_before_its_first_update_never_waits() {
    let mut page = Page::open(needing(PAGE, &["user"]));
    page.give("user", Value::string("Anna"));
    page.update();
    assert_eq!(page.asked(), ["call Anna", "subscribe Anna"]);
}

#[test]
fn events_before_the_first_update_run_in_it() {
    let mut page = Page::open(needing(PAGE, &["user"]));
    assert!(page.view.send("note", &[Value::string("one"), Value::string("too many")]));
    assert!(!page.view.send("nobody", &[]));
    page.update();
    assert!(page.view.send("note", &[]));
    assert!(!page.view.needs_update(), "an event doesn't help a page that waits for a state");
    assert_eq!(page.state("log"), "");
    page.give("user", Value::string("Anna"));
    page.update();
    assert_eq!(page.state("log"), "[one of Anna][ of Anna]");
    assert!(page.view.send("note", &[Value::string("now")]));
    assert_eq!(page.state("log"), "[one of Anna][ of Anna][now of Anna]");
}

#[test]
fn a_page_that_needs_nothing_runs_events_at_once() {
    let mut page = Page::open(document(PAGE));
    assert!(page.view.send("note", &[Value::string("one")]));
    assert_eq!(page.state("log"), "[one of ]");
    page.update();
    assert_eq!(page.asked(), ["call ", "subscribe "]);
}

fn touch_everything(page: &mut Page, top: u64, rows: u64) {
    page.click(20.0, 20.0);
    page.press("f1");
    page.press("tab");
    page.press("space");
    page.view.focus(To::First);
    page.view.focus(To::Item(top, 0));
    page.view.act(top, 0, Act::Press);
    page.view.scrolled(rows, 300.0, 300.0);
    page.view.size_changed(top);
    assert!(page.view.changed(top, Value::Bool(true), true).is_err());
    assert!(page.view.corners(top, page.now).is_none());
    assert_eq!(page.view.item_at(20.0, 20.0, page.now), 0);
    assert!(page.view.rows_changed(1, &[(0, 0, 1)]).is_err());
    assert_eq!(page.view.rows_held(1, 0), None);
    assert!(!page.view.answer(1, Ok(Value::Null)));
    assert!(!page.view.deliver(1, Value::Int(1)));
    page.view.advance(page.now + 100.0);
}

#[test]
fn nothing_reaches_a_page_that_waits() {
    let mut page = Page::open(needing(PAGE, &["user"]));
    for _ in 0..2 {
        touch_everything(&mut page, 1, 2);
        page.update();
        assert_eq!((page.state("log").as_str(), page.drawn(), page.asked()), ("", 0, vec![]));
        assert_eq!(page.view.next_event(), None);
    }
    page.give("user", Value::string("Anna"));
    page.update();
    assert_eq!(page.state("log"), "", "nothing was kept for later either");
    page.click(20.0, 20.0);
    page.press("f1");
    assert_eq!(page.state("log"), "[tap][key f1]");
}

#[test]
fn a_reloaded_page_keeps_what_it_was_given() {
    let mut page = Page::open(needing(PAGE, &["user", "title"]));
    page.give("user", Value::string(""));
    page.give("title", Value::string("Hello"));
    page.update();
    page.asked();
    page.reload(needing(PAGE, &["title", "user"]));
    assert_eq!(page.asked(), ["unsubscribe "]);
    page.update();
    assert_eq!(page.view.missing(), [""; 0], "an empty value was given too");
    assert_eq!(page.state("title"), "Hello");
    assert_eq!(page.asked(), ["call ", "subscribe "]);
    page.reload(document(PAGE));
    page.reload(needing(PAGE, &["user", "title"]));
    assert_eq!(page.view.missing(), ["user"], "the page between them had a first value for it");
}

#[test]
fn a_reloaded_page_that_needs_more_keeps_the_old_items_out_of_reach() {
    let mut page = Page::open(needing(PAGE, &["user"]));
    page.give("user", Value::string("Anna"));
    page.update();
    let (top, rows) = (page.named("top"), page.named("rows"));
    assert!(page.view.spoken().is_some_and(|s| s.entries().iter().any(|e| e.id == top)));
    page.asked();
    while page.view.next_event().is_some() {}

    page.reload(needing(PAGE, &["user", "title"]));
    assert_eq!(page.asked(), ["unsubscribe "]);
    assert!(page.view.needs_update());
    for _ in 0..2 {
        page.update();
        assert_eq!(page.view.missing(), ["title"]);
        touch_everything(&mut page, top, rows);
        assert_eq!((page.state("log").as_str(), page.drawn(), page.asked()), ("", 0, vec![]));
        assert_eq!(page.view.next_event(), None);
    }

    page.give("title", Value::string("Hello"));
    page.update();
    assert_eq!((page.state("log"), page.state("user")), (String::new(), "Anna".into()));
    assert!(page.named("top") > rows.max(top), "ids go on counting");
}

#[test]
fn events_kept_for_a_page_outlive_its_reload() {
    let mut page = Page::open(needing(PAGE, &["user"]));
    page.view.send("note", &[Value::string("one")]);
    page.reload(needing(PAGE, &["user"]));
    assert_eq!(page.state("log"), "");
    page.give("user", Value::string("Anna"));
    page.update();
    assert_eq!(page.state("log"), "[one of Anna]");
}

#[test]
fn an_event_kept_for_later_can_wait_for_the_app() {
    let mut page = Page::open(needing(PAGE, &["user"]));
    page.view.send("ask", &[]);
    page.give("user", Value::string("Anna"));
    page.update();
    let call = match page.view.next_event() {
        Some(Event::Await { call, args, .. }) if args == [Value::string("Anna")] => call,
        other => panic!("{other:?}"),
    };
    assert!(page.view.answer(call, Ok(Value::Int(5))));
    assert_eq!(page.state("log"), "[got 5]");
}

#[test]
fn rows_that_change_before_the_first_update_are_read_once() {
    const ROWS: &str = "state rows = []\n\
        ScrollView { LazyVStack(spacing: 0) { for r in rows { Text(\"\\(r)\").frame(height: 40) } } }";
    let list = |len| Value::LongList(Rc::new(LongList { id: 7, len, version: 1 }));
    let mut changed = Page::open(needing(ROWS, &["rows"]));
    changed.give("rows", list(1000));
    changed.view.rows_changed(7, &[(0, 0, 2), (900, 100, 0)]).unwrap();
    changed.update();
    let mut given = Page::open(needing(ROWS, &["rows"]));
    given.give("rows", list(902));
    given.update();
    assert_eq!(changed.asked(), given.asked());
    assert_eq!(changed.drawn(), given.drawn());
    assert!(changed.drawn() > 5);
}

const TOTALS: &str = "state user = \"\"\nstate about = \"\"\nstate title = \"none\"\nstate n = 1\nstate log = \"\"\n\
    on note(text) { log = \"\\(log)[\\(text) \\(title)]\" }\n\
    on change(name) { log = \"\\(log)[\\(name)]\" }\n\
    on put(text) { title = text }\n\
    Text(\"\\(title) \\(api.lookup(title))\").onTap { emit(\"tap\", title) }";
const FIRST: &str = "about = api.lookup(user); title = \"\\(about), \\(n)\"";

#[test]
fn first_values_are_worked_out_in_order_from_what_the_app_gave() {
    let mut page = Page::open(starting(TOTALS, &["user"], FIRST));
    page.give("user", Value::string("Anna"));
    page.give("n", Value::Int(5));
    assert!(page.view.send("note", &[Value::string("one")]));
    assert_eq!((page.asked(), page.state("title")), (vec![], "none".into()), "nothing is worked out yet");
    page.update();
    assert_eq!(page.state("title"), "about Anna, 5");
    assert_eq!(page.asked(), ["call Anna", "call about Anna, 5"], "once each, and the items are built once");
    assert_eq!(page.state("log"), "[one about Anna, 5]", "an event kept for later sees them");
    page.give("user", Value::string("Bo"));
    page.update();
    assert_eq!((page.asked(), page.state("title")), (vec![], "about Anna, 5".into()), "they aren't worked out again");
}

#[test]
fn a_first_value_the_app_gave_is_not_worked_out() {
    for given in ["none", "Mine", ""] {
        let mut page = Page::open(starting(TOTALS, &[], FIRST));
        page.give("title", Value::string(given));
        page.give("about", Value::string(""));
        page.update();
        assert_eq!(page.state("title"), given);
        assert_eq!(page.asked(), [format!("call {given}")]);
    }
}

#[test]
fn a_first_value_that_gives_nothing_leaves_the_state_as_it_is() {
    let mut page = Page::open(starting(TOTALS, &[], "title = user.missing; n = title"));
    page.update();
    assert_eq!((page.state("title"), page.state("n")), ("none".into(), "none".into()));
}

#[test]
fn the_app_hears_first_values_it_watches() {
    let mut page = Page::open(starting(TOTALS, &[], FIRST));
    page.view.watch(["title", "about", "n"].map(Rc::from).into());
    page.give("about", Value::string("Given"));
    page.update();
    let title = Event::State { name: "title".into(), value: Value::string("Given, 1") };
    assert_eq!(page.view.next_event(), Some(title));
    assert_eq!(page.view.next_event(), None);
}

#[test]
fn a_reload_works_out_the_first_values_nobody_changed() {
    let mut page = Page::open(starting(TOTALS, &["user"], FIRST));
    page.give("user", Value::string("Anna"));
    page.update();
    page.reload(starting(TOTALS, &["user"], "about = api.lookup(user); title = \"\\(about)!\""));
    page.update();
    assert_eq!((page.state("user"), page.state("title")), ("Anna".into(), "about Anna!".into()));
    page.view.send("put", &[Value::string("Mine")]);
    page.reload(starting(TOTALS, &["user"], FIRST));
    page.update();
    assert_eq!((page.state("about"), page.state("title")), ("about Anna".into(), "Mine".into()));
    page.give("title", Value::string("none"));
    page.reload(starting(TOTALS, &["user"], FIRST));
    page.update();
    assert_eq!(page.state("title"), "none", "given by the app, though it is the first value written down");
}

#[test]
fn a_first_value_from_a_source_sees_the_state_before_it() {
    let mut page = Page::open(starting(PAGE, &[], "title = \"feed \\(feed)\""));
    page.update();
    assert_eq!(page.state("title"), "feed 0");
    assert_eq!(page.asked(), ["call ", "subscribe "]);
}

#[test]
fn a_state_with_a_source_has_its_first_value_until_the_source_answers() {
    let first = "user = \"Anna\"; feed = user == \"Anna\" ? 7 : 8; title = \"feed \\(feed)\"";
    let mut page = Page::open(starting(PAGE, &[], first));
    page.update();
    assert_eq!((page.state("feed"), page.state("title")), ("7".into(), "feed 7".into()));
    assert_eq!(page.asked(), ["call Anna", "subscribe Anna"], "the source gets the first value of its argument");
    assert!(page.view.deliver(1, Value::Int(9)));
    page.update();
    assert_eq!((page.state("feed"), page.state("title")), ("9".into(), "feed 7".into()));
    assert_eq!(page.asked(), [""; 0]);
}

#[test]
fn a_first_value_the_app_gave_reaches_a_source() {
    let mut page = Page::open(starting(PAGE, &[], "user = \"Anna\"; feed = 7"));
    page.give("user", Value::string("Bo"));
    page.give("feed", Value::Int(1));
    page.update();
    assert_eq!((page.state("feed"), page.asked()), ("1".into(), vec!["call Bo".into(), "subscribe Bo".into()]));
}
