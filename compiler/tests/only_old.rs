use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_page::drawing::{Content, Kind, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::{Extent, Motion, TextSize};
use loom_page::look::Theme;
use loom_page::pointer::{CONTROL, DOWN, LEFT, MOUSE, MOVE, Pointer, RIGHT, SHIFT, UP};
use loom_page::view::{Event, Logic, View};
use loom_page::{LongList, Record, Value};

struct Measurer;

impl Host for Measurer {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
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

    fn read_rows(&mut self, _: u64, first: u64, count: u64) -> Vec<Value> {
        let row = |n: u64| [("id", n + 1_000_000), ("n", n)].map(|(k, v)| (Rc::from(k), Value::Int(v as i64)));
        (first..first + count).map(|n| Value::Record(Record::from_pairs(row(n)))).collect()
    }

    fn measure_text(&mut self, text: &Text, _: f64) -> TextSize {
        let length: usize = text.runs.iter().map(|r| r.text.chars().count()).sum();
        TextSize { width: length as f64 * 8.0, height: 19.2, baseline: 16.0, last_baseline: 16.0, lines: 1 }
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }
}

struct Page {
    view: View,
    now: f64,
}

impl Page {
    fn open(source: &str) -> Page {
        let libraries = Libraries::standard();
        let options = Options {
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let document = compile(source, &options).unwrap_or_else(|e| panic!("{e:?}")).document;
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(Measurer));
        view.set_theme(Theme::default());
        view.resize(400.0, 600.0, 1.0);
        let mut page = Page { view, now: 10.0 };
        page.update();
        page
    }

    fn update(&mut self) {
        for _ in 0..4 {
            self.view.update(self.now);
            if !self.view.needs_update() {
                break;
            }
        }
    }

    fn send(&mut self, action: u32, button: u32, at: (f64, f64)) {
        self.send_with(action, button, at, 0);
    }

    fn send_with(&mut self, action: u32, button: u32, at: (f64, f64), modifiers: u32) {
        self.now += 0.01;
        let (x, y, time) = (at.0, at.1, self.now);
        let p = Pointer { action, kind: MOUSE, button, modifiers, clicks: 1, x, y, time, ..Pointer::default() };
        self.view.pointer(&p);
        self.update();
    }

    fn int(&self, name: &str) -> i64 {
        self.view.slots()[self.view.slot(name).unwrap()].as_int().unwrap()
    }

    fn entry(&self, name: &str) -> (u32, u64) {
        let drawing = self.view.drawing().unwrap();
        drawing.entries().iter().find(|e| &*drawing.look(e).name == name).map(|e| (e.item, e.id)).unwrap()
    }

    fn center(&mut self, name: &str) -> (f64, f64) {
        let c = self.view.corners(self.entry(name).1, f64::INFINITY).unwrap();
        ((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0)
    }
}

fn text_in(look: &Look) -> String {
    match &look.content {
        Content::Text(t) => t.runs.iter().map(|r| &*r.text).collect(),
        _ => String::new(),
    }
}

fn text_of(page: &Page, name: &str) -> String {
    text_in(page.view.drawing().unwrap().look_of(page.entry(name).0).unwrap())
}

#[test]
fn tap_on_press_runs_on_the_way_down() {
    let mut page = Page::open(
        r#"state n = 0
VStack { Rectangle().frame(width: 100, height: 50).id("a").tapOnPress().onTap { n = n + 1 } }"#,
    );
    let at = page.center("a");
    page.send(DOWN, LEFT, at);
    assert_eq!(page.int("n"), 1);
    page.send(UP, LEFT, at);
    assert_eq!(page.int("n"), 1);
}

#[test]
fn a_handler_that_yields_to_controls_steps_aside_for_one_above_it() {
    let mut page = Page::open(
        r#"state dragged = 0
state taps = 0
ZStack {
    Rectangle().frame(width: 300, height: 300).onDrag { dragged = dragged + 1 }.yieldsToControls()
    Rectangle().frame(width: 60, height: 40).id("button").onTap { taps = taps + 1 }
}
"#,
    );
    let button = page.center("button");
    page.send(DOWN, LEFT, button);
    page.send(MOVE, LEFT, (button.0 + 40.0, button.1));
    page.send(UP, LEFT, (button.0 + 40.0, button.1));
    assert_eq!(page.int("dragged"), 0);
    let open = (button.0 + 100.0, button.1 + 100.0);
    page.send(DOWN, LEFT, open);
    page.send(MOVE, LEFT, (open.0 + 40.0, open.1));
    page.send(UP, LEFT, (open.0 + 40.0, open.1));
    assert!(page.int("dragged") > 0);
}

#[test]
fn an_infinite_minimum_fills_what_is_offered_and_stays_finite() {
    let mut page = Page::open(
        r#"VStack(alignment: "leading", spacing: 0) {
    Rectangle().frame(width: 20, height: 10, minWidth: "infinity").id("wide")
    HStack(spacing: 0) {
        Rectangle().frame(width: 30, height: 10, minHeight: "infinity").id("tall")
    }.frame(height: 40)
    ScrollView(axis: "horizontal") {
        Rectangle().frame(width: 50, height: 10, minWidth: "infinity").id("loose")
    }
}"#,
    );
    let size = |page: &mut Page, name: &str| {
        let (_, id) = page.entry(name);
        let c = page.view.corners(id, f64::INFINITY).unwrap();
        (c[2].0 - c[0].0, c[2].1 - c[0].1)
    };
    assert_eq!(size(&mut page, "wide"), (400.0, 10.0));
    assert_eq!(size(&mut page, "tall"), (30.0, 40.0));
    assert_eq!(size(&mut page, "loose"), (50.0, 10.0));
}

#[test]
fn lifted_is_true_only_in_the_row_being_dragged() {
    let mut page = Page::open(
        r#"state a = [1, 2]
state b = [1, 2]
VStack(spacing: 0) {
    for r in a key r { Text(lifted ? "up" : "a \(r)").frame(width: 200, height: 40).id("a-\(r)") }.onMove { }
    for r in b key r { Text(lifted ? "up" : "b \(r)").frame(width: 200, height: 40).id("b-\(r)") }.onMove { }
}"#,
    );
    let at = page.center("a-1");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
    let texts: Vec<String> = ["a-1", "a-2", "b-1", "b-2"].iter().map(|n| text_of(&page, n)).collect();
    assert_eq!(texts, ["up", "a 2", "b 1", "b 2"]);
    page.send(MOVE, LEFT, (at.0, at.1 + 200.0));
    assert_eq!(text_of(&page, "b-1"), "b 1", "a row moves only within its own list");
    page.send(UP, LEFT, (at.0, at.1 + 200.0));
    assert_eq!(text_of(&page, "a-1"), "a 1");
}

#[test]
fn lifted_reaches_what_is_behind_a_let_and_in_a_loop_in_the_row() {
    let mut page = Page::open(
        r#"state rows = [1, 2, 3]
VStack(spacing: 0) {
    for r in rows key r {
        let name = "row \(r)"
        HStack(spacing: 0) {
            Text(lifted ? "up" : name).frame(width: 100, height: 40).id("text-\(r)")
            for part in ["a", "b"] key part {
                let kept = part
                Text(lifted ? "up" : kept).frame(width: 50, height: 40).id("\(part)-\(r)")
            }
        }
    }.onMove { rows.move(from: from, to: to) }
}"#,
    );
    let texts = |page: &Page, r: i64| ["text", "a", "b"].map(|part| text_of(page, &format!("{part}-{r}")));
    let at = page.center("text-1");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
    assert_eq!(texts(&page, 1), ["up"; 3]);
    assert_eq!(texts(&page, 2), ["row 2", "a", "b"]);
    page.send(UP, LEFT, (at.0, at.1 + 10.0));
    assert_eq!(texts(&page, 1), ["row 1", "a", "b"]);
}

fn with_awaits(source: &str) -> View {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(source, &options).unwrap_or_else(|e| panic!("{e:?}")).document;
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.update(10.0);
    view
}

fn calls(view: &mut View) -> Vec<u64> {
    let events = std::iter::from_fn(|| view.next_event());
    let call = |event| if let Event::Await { call, .. } = event { Some(call) } else { None };
    events.filter_map(call).collect()
}

#[test]
fn cancelling_all_awaits_frees_their_actions() {
    let mut view = with_awaits(
        "import api\nimport time\nstate log = []\n\
         exclusive on load(id) {\n    let v = await api.fetch(id)\n    log.append(v)\n}\n\
         exclusive on stop() {\n    time.cancelAwaits()\n    let v = await api.fetch(0)\n    log.append(v)\n}\nText(\"x\")",
    );
    view.send("load", &[Value::Int(1)]);
    let first = calls(&mut view)[0];
    view.send("stop", &[]);
    let mut events = Vec::new();
    while let Some(event) = view.next_event() {
        events.push(event);
    }
    assert!(matches!(events[0], Event::Cancel { call, .. } if call == first));
    let Event::Await { call: stopping, .. } = events[1] else { panic!("{events:?}") };
    view.send("stop", &[]);
    assert!(calls(&mut view).is_empty(), "the running action keeps its place");
    view.send("load", &[Value::Int(2)]);
    assert_eq!(calls(&mut view).len(), 1, "the cancelled one doesn't");
    assert!(!view.answer(first, Ok(Value::Int(1))));
    assert!(view.answer(stopping, Ok(Value::Int(0))));
    assert_eq!(&view.slots()[view.slot("log").unwrap()], &Value::list(vec![Value::Int(0)]));
}

fn row_top(page: &Page, text: &str) -> f64 {
    let drawing = page.view.drawing().unwrap();
    let row = drawing.entries().iter().find(|e| text_in(drawing.look(e)) == text);
    let row = row.unwrap_or_else(|| panic!("no {text}"));
    page.view.layout().unwrap().exact_frame(row.item).y
}

fn scroll_extent(page: &Page) -> Extent {
    let drawing = page.view.drawing().unwrap();
    let scroll = drawing.entries().iter().find(|e| drawing.look(e).kind == Kind::Scroll).unwrap();
    page.view.layout().unwrap().extent(scroll.item).unwrap()
}

fn scrolls(page: &mut Page, handler: &str, args: &[Value]) -> Vec<(f64, Motion)> {
    while page.view.next_event().is_some() {}
    page.now += 1.0;
    page.view.send(handler, args);
    page.view.update(page.now);
    let events = std::iter::from_fn(|| page.view.next_event());
    events.filter_map(|e| if let Event::Scroll { to, motion, .. } = e { Some((to, motion)) } else { None }).collect()
}

#[test]
fn scrolling_to_a_row_lands_on_it() {
    let mut page = Page::open(
        r#"import scroll
state chats = []
on jump(n, edge) { scroll.to("chats", n, edge) }
on leap(n) { scroll.to("chats", n, false) }
on land(n) { scroll.to("chats", n, "top", false) }
ScrollView {
    List(spacing: 0) {
        for c in chats key c.id { Text("row \(c.n)").frame(height: 30 + c.n % 3 * 20) }
    }.id("chats")
}"#,
    );
    let chats = page.view.slot("chats").unwrap();
    page.view.set(chats, Value::LongList(Rc::new(LongList { id: 1, len: 1000, version: 0 })));
    page.update();
    let to = scrolls(&mut page, "jump", &[Value::Int(500), Value::string("top")]);
    assert_eq!(to, [(row_top(&page, "row 500"), Motion::Ease)]);
    let to = scrolls(&mut page, "leap", &[Value::Int(20)]);
    assert_eq!(to, [(row_top(&page, "row 20"), Motion::Jump)]);
    let to = scrolls(&mut page, "land", &[Value::Int(300)]);
    assert_eq!(to.iter().map(|t| t.1).collect::<Vec<_>>(), [Motion::Jump], "an edge and then animated");
    row_top(&page, "row 300");
    let to = scrolls(&mut page, "jump", &[Value::Int(999), Value::string("bottom")]);
    assert_eq!(to.last().unwrap().0, scroll_extent(&page).max);
    row_top(&page, "row 999");
}

#[test]
fn scrolling_to_a_row_past_taller_ones_lands_on_it() {
    let source = r#"import scroll
on jump(n, edge) { scroll.to("rows", n, edge) }
ScrollView {
    List(spacing: 0) {
        for n in range(1000) key n { Text("row \(n)").frame(height: 40 + n % 7 * 13 + (n > 500 ? 60 : 0)) }
    }.id("rows")
}"#;
    for (row, edge) in [(700, "top"), (20, "top"), (970, "top"), (998, "top"), (990, "bottom"), (510, "center")] {
        let mut page = Page::open(source);
        let to = scrolls(&mut page, "jump", &[Value::Int(row), Value::string(edge)]).last().unwrap().0;
        let height = (40 + row % 7 * 13 + if row > 500 { 60 } else { 0 }) as f64;
        let (top, extent) = (row_top(&page, &format!("row {row}")), scroll_extent(&page));
        let want = match edge {
            "top" => top.min(extent.max),
            "center" => top - (600.0 - height) / 2.0,
            _ => top + height - 600.0,
        };
        assert!((to - want).abs() < 0.01, "to {to}, and row {row} is at {top}");
        assert!(
            extent.ready_from <= to - 600.0 && extent.ready_to >= (to + 1200.0).min(extent.max + 600.0),
            "{extent:?} for {to}"
        );
    }
}

#[test]
fn a_tap_and_a_menu_read_the_keys_held() {
    let mut page = Page::open(
        r#"state tapped = ""
state opened = ""
state plain = 0
VStack {
    Rect().frame(width: 100, height: 50).id("a").onTap { tapped = join(modifiers, "+") }.onMenu { opened = join(modifiers, "+") }
    Rect().frame(width: 100, height: 50).id("b").onTap { plain = plain + 1 }
}"#,
    );
    let at = page.center("a");
    for (action, button, modifiers) in
        [(DOWN, LEFT, 0), (UP, LEFT, CONTROL | SHIFT), (DOWN, RIGHT, 0), (UP, RIGHT, CONTROL)]
    {
        page.send_with(action, button, at, modifiers);
    }
    let get = |name: &str| page.view.slots()[page.view.slot(name).unwrap()].clone();
    assert_eq!(get("tapped"), Value::String("shift+ctrl".into()), "the keys held at the release");
    assert_eq!(get("opened"), Value::String("ctrl".into()));
    let b = page.center("b");
    page.send(DOWN, LEFT, b);
    page.send(UP, LEFT, b);
    assert_eq!(page.int("plain"), 1, "a tap that reads no keys still runs");
}

#[test]
fn a_control_that_is_given_a_value_asks_for_a_binding() {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let page = "state on = false\ncomponent Sw(on: bool) { Toggle(isOn: $on) }\nSw(on: true)";
    assert!(compile(page, &options).err().unwrap().message.starts_with("expected a $binding"));
}
