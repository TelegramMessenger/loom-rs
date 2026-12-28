use std::cell::Cell;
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
use loom_page::{Document, LongList, PropValue, Record, Value, json};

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
        READS.set(READS.get() + count);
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

const START: f64 = 10.0;

thread_local! {
    static READS: Cell<u64> = const { Cell::new(0) };
}

fn compiled(source: &str) -> Document {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(source, &options).unwrap_or_else(|e| panic!("{e:?}")).document
}

fn opened(source: &str) -> View {
    Page::open(source).view
}

fn scroll_id(view: &View) -> u64 {
    let drawing = view.drawing().unwrap();
    drawing.entries().iter().find(|e| drawing.look(e).kind == Kind::Scroll).unwrap().id
}

fn shown_texts(view: &View) -> Vec<String> {
    let drawing = view.drawing().unwrap();
    drawing.entries().iter().map(|e| text_in(drawing.look(e))).filter(|t| !t.is_empty()).collect()
}

struct Page {
    view: View,
    now: f64,
}

impl Page {
    fn open(source: &str) -> Page {
        let document = compiled(source);
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(Measurer));
        view.set_theme(Theme::default());
        view.resize(400.0, 600.0, 1.0);
        let mut page = Page { view, now: START };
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

#[test]
fn many_rows_of_one_name_each_ask_once() {
    let source = r#"title "Many"
state asked = 0
state name = "row"
state from = 0
on loadMore(id) { asked = asked + 1 }
on call(n) { name = n }
on start(n) { from = n }
ScrollView {
    VStack(spacing: 0) {
        for i in range(from, from + 100) key i { Text("\(i)").frame(height: 50).loadMore(id: name, token: 1) }
    }
}
"#;
    let mut view = opened(source);
    view.update(START);
    let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
    let mut now = START;
    let mut through = |view: &mut View| {
        for step in (0..100).chain((0..100).rev()) {
            now += 1.0;
            let at = f64::from(step) * 40.0;
            view.scrolled(id, at, at);
            view.update(now);
        }
        view.slots()[asked].clone()
    };
    assert_eq!(through(&mut view), Value::Int(100));
    view.send("call", &[Value::string("other")]);
    assert_eq!(through(&mut view), Value::Int(200));
    view.send("call", &[Value::string("row")]);
    assert_eq!(through(&mut view), Value::Int(200));
    view.send("start", &[Value::Int(100)]);
    assert_eq!(through(&mut view), Value::Int(300));
    view.send("start", &[Value::Int(0)]);
    assert_eq!(through(&mut view), Value::Int(400));
}

fn asked_through(source: &str, there_and_back: bool) -> Value {
    let mut view = opened(source);
    view.update(START);
    let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
    let back = (0..500).rev().filter(|_| there_and_back);
    for (n, step) in (0..500).chain(back).enumerate() {
        let at = f64::from(step) * 100.0;
        view.scrolled(id, at, at);
        view.update(START + n as f64);
    }
    view.slots()[asked].clone()
}

#[test]
fn each_row_of_a_list_asks_as_it_comes_into_view() {
    let page = |key: &str, id: &str| {
        format!(
            "title \"Rows\"\nstate asked = 0\non loadMore(id) {{ asked = asked + 1 }}\nScrollView {{ List {{ \
             for i in range(1000) key {key} {{ Text(\"\\(i)\").frame(height: 50).loadMore({id}threshold: 100) }} }} }}\n"
        )
    };
    for key in ["i", "i - i % 2", "\"row \\(i)\""] {
        assert_eq!(asked_through(&page(key, ""), false), Value::Int(1000), "key {key}");
    }
    assert_eq!(asked_through(&page("i", "id: \"row \\(i)\", "), true), Value::Int(1000));
}

#[test]
fn a_last_row_that_loads_more_does_so_for_each_page_and_again_after_a_refresh() {
    let text = "Text(\"\\(i)\").frame(height: 50)";
    let last = "i == count(rows) - 1";
    let mut found = Vec::new();
    for token in ["", ", token: count(rows)", ", loading: loading"] {
        let more = format!("loadMore(threshold: 100{token}");
        let rows = [
            format!("if {last} {{ {text}.{more}) }} else {{ {text} }}"),
            format!("{text}.{more}, enabled: {last})"),
            format!("{text}.{more}, hasMore: {last})"),
        ];
        for (row, list) in rows.iter().flat_map(|row| [(row, "List"), (row, "VStack(spacing: 0)")]) {
            let source = format!(
                "title \"Rows\"\nstate rows = range(40)\nstate loading = false\nstate asked = 0\n\
                 on refresh() {{ rows = range(40) }}\n\
                 on loadMore(id) {{ asked = asked + 1 rows = range(count(rows) + 40) }}\n\
                 ScrollView {{ {list} {{ for i in rows key i {{ {row} }} }} }}\n"
            );
            let mut view = opened(&source);
            view.update(START);
            let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
            let mut now = START;
            for _ in 0..3 {
                view.send("refresh", &[]);
                for at in [0.0, 1400.0, 3400.0, 5400.0] {
                    for _ in 0..4 {
                        now += 1.0;
                        view.scrolled(id, at, at);
                        view.update(now);
                    }
                }
            }
            if view.slots()[asked] != Value::Int(9) {
                found.push(format!("{list} {row}: {:?}", view.slots()[asked]));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_last_row_asks_again_after_a_refresh_to_fewer_rows() {
    for list in ["List", "VStack(spacing: 0)"] {
        let source = format!(
            "title \"Fewer\"\nstate rows = 20\nstate asked = 0\n\
             on fill(n) {{ rows = n }}\n\
             on loadMore(id) {{ asked = asked + 1 }}\n\
             ScrollView {{ {list} {{ for i in range(rows) key i {{ \
             if i == rows - 1 {{ Text(\"\\(i)\").frame(height: 50).loadMore(threshold: 100) }} \
             else {{ Text(\"\\(i)\").frame(height: 50) }} }} }} }}\n"
        );
        let mut view = opened(&source);
        view.update(START);
        let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
        let mut now = START;
        for (n, (rows, end)) in [(20, 400.0), (40, 1400.0), (20, 400.0)].into_iter().enumerate() {
            view.send("fill", &[Value::Int(rows)]);
            for at in [0.0, end, end] {
                now += 1.0;
                view.scrolled(id, at, at);
                view.update(now);
            }
            assert_eq!(view.slots()[asked], Value::Int(n as i64 + 1), "{list}, {rows} rows");
        }
    }
}

#[test]
fn two_lists_of_one_name_each_ask_once() {
    let source = r#"title "Two lists"
state asked = 0
state hasFirst = true
on loadMore(id) { asked = asked + 1 }
on turn() { hasFirst = !hasFirst }
ScrollView {
    VStack(spacing: 0) {
        if hasFirst { List { for i in range(40) key i { Text("\(i)").frame(height: 50) } }.loadMore(token: "a") }
        List { for i in range(40) key i { Text("\(i)").frame(height: 50) } }.loadMore(token: "b")
    }
}
"#;
    let mut view = opened(source);
    view.update(START);
    let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
    for step in 0..40 {
        let at = 1400.0 + f64::from(step) * 20.0;
        view.scrolled(id, at, at);
        view.update(START + f64::from(step));
    }
    assert_eq!(view.slots()[asked], Value::Int(2));
    for step in 0..4 {
        view.send("turn", &[]);
        view.update(START + 100.0 + f64::from(step));
    }
    assert_eq!(view.slots()[asked], Value::Int(2));
}

#[test]
fn handlers_run_in_a_small_stack() {
    let mut nested = String::from("count += 1");
    for i in 0..14 {
        nested = format!("if count > {i} {{ {nested} }} else {{ count += 1 }}");
    }
    let mut tree = String::from("Text(\"\\(count + i + j)\")");
    for depth in 0..24 {
        tree = if depth % 2 == 0 {
            format!("for i in range(count % 3 + 1) {{ VStack {{ {tree} }} }}")
        } else {
            format!("if count % 2 == {} {{ let j = count {tree} }} else {{ HStack {{ {tree} }} }}", depth % 4 / 2)
        };
    }
    let tree = format!("VStack {{ let i = 0\n let j = 1\n {tree} }}");
    let source = format!(
        "title \"Stack\"\nstate count = 0\non deep(n) {{\n    {nested}\n    if n < 20 {{ emit(\"deep\", n + 1) }}\n}}\n\
         on spin() {{ for i in range(200000) {{ emit(\"deep\", 0) }} }}\n{tree}\n"
    );
    let document = compiled(&source);
    let logic = Arc::new(Logic::prepare(&document));
    let bytes = loom_page::file::write(&document);
    let count = std::thread::Builder::new()
        .stack_size(256 << 10)
        .spawn(move || {
            let mut view = View::new(logic, loom_page::file::read(&bytes).unwrap());
            view.send("deep", &[Value::Int(0)]);
            view.update(0.0);
            view.send("spin", &[]);
            view.update(0.0);
            assert!(view.items().len() > 50);
            view.slots()[0].as_int()
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(count.is_some_and(|c| c > 9), "{count:?}");
}

const MOVES_TOLD: &str = r#"title "Moves told"
state chats = 0
ScrollView {
    List {
        for c in chats key c.id { Text("row \(c.n)").frame(height: 50).id("r\(c.n)") }.onMove {
            let first = "own"
            let second = "names"
            emit("moved", from, to, first, second)
        }
    }
}
"#;

#[test]
fn a_list_moves_an_item_to_an_index() {
    let mut view = opened(
        "state xs = [1, 2, 3, 4]\nstate rows = [[tags: [1, 2, 3]]]\non go(a, b) { xs.move(from: a, to: b) }\non tag(i, a, b) { rows[i].tags.move(from: a, to: b) }\nText(\"a\")",
    );
    view.update(START);
    let xs = view.slot("xs").unwrap();
    for (from, to, after) in [
        (0, 2, "[2, 3, 1, 4]"),
        (3, 0, "[4, 2, 3, 1]"),
        (1, 1, "[4, 2, 3, 1]"),
        (4, 0, "[4, 2, 3, 1]"),
        (0, -1, "[4, 2, 3, 1]"),
    ] {
        view.send("go", &[Value::Int(from), Value::Int(to)]);
        assert_eq!(view.slots()[xs], json::parse(after).unwrap(), "{from} {to}");
    }
    view.send("tag", &[Value::Int(0), Value::Int(2), Value::Int(0)]);
    assert_eq!(view.slots()[view.slot("rows").unwrap()], json::parse(r#"[{"tags": [3, 1, 2]}]"#).unwrap());
}

#[test]
fn a_list_in_state_with_section_rows_is_lazy_unless_they_span_a_grid() {
    let page = |list: &str| {
        format!(
            "title \"Sections\"\nstate chats = []\nScrollView {{\n    {list} {{\n        for c in chats key c.id {{\n            Text(\"row \\(c.n)\").frame(height: 40).section(c.n % 10 == 0)\n        }}\n    }}\n}}\n"
        )
    };
    for (list, lazy) in [("List(spacing: 0)", true), ("LazyGrid(columns: 2)", false)] {
        let mut view = opened(&page(list));
        let chats = view.slot("chats").unwrap();
        let row = |n: i64| Record::from_pairs([("id", n), ("n", n)].map(|(k, v)| (Rc::from(k), Value::Int(v))));
        view.set(chats, Value::list((0..1000).map(|n| Value::Record(row(n))).collect()));
        view.update(START);
        let built = view.items().len();
        assert_eq!(built < 200, lazy, "{list} built {built} items");
        assert!(shown_texts(&view).contains(&"row 0".to_string()), "{list}");
    }
}

#[test]
fn an_exit_lasts_ten_seconds_at_most_whatever_it_asks_for() {
    for modifiers in
        [r#".transition("grow|shrink/1e9")"#, r#".transition("opacity").animation([duration: 0.3, delay: 1000000])"#]
    {
        let mut view = opened(&format!(
            r#"title "For ever"
state shown = true
on hide() {{ withAnimation(0.3) {{ shown = false }} }}
VStack(spacing: 0) {{
    if shown {{ Rect().frame(width: 10, height: 10){modifiers}.id("card") }}
    Text("end")
}}
"#
        ));
        let cards = |view: &View| {
            let drawing = view.drawing().unwrap();
            drawing.entries().iter().filter(|e| &*drawing.look(e).name == "card").count()
        };
        view.update(START);
        view.send("hide", &[]);
        view.update(START + 0.1);
        assert_eq!(cards(&view), 1, "{modifiers}");
        assert!(view.next() <= START + 20.2, "{modifiers}");
        view.update(START + 20.2);
        assert_eq!(cards(&view), 0, "{modifiers}");
    }
}

#[test]
fn an_item_leaving_goes_with_a_parent_that_changes_kind() {
    let mut view = opened(
        r#"title "Replaced"
state path = "M0 0L10 0L10 10Z"
state shown = true
on hide() { withAnimation(1) { shown = false } }
on plain() { path = "" }
VStack(spacing: 0) {
    Rect(path) {
        if shown { Rect().frame(width: 10, height: 10).transition("opacity").id("child") }
        Text("kept")
    }.frame(width: 20, height: 20).id("parent")
}
"#,
    );
    let names = |view: &View| {
        let drawing = view.drawing().unwrap();
        drawing.entries().iter().map(|e| drawing.look(e).name.to_string()).filter(|n| !n.is_empty()).collect::<Vec<_>>()
    };
    view.update(START);
    let parent = view
        .drawing()
        .unwrap()
        .entries()
        .iter()
        .find(|e| &*view.drawing().unwrap().look(e).name == "parent")
        .unwrap()
        .id;
    view.send("hide", &[]);
    view.update(START + 0.1);
    assert_eq!(names(&view), ["parent", "child"]);
    view.send("plain", &[]);
    view.update(START + 0.2);
    assert!(view.drawing().unwrap().removed().contains(&parent));
    assert_eq!(names(&view), ["parent"]);
    assert_eq!(shown_texts(&view), ["kept"]);
    view.update(START + 2.0);
    assert_eq!(names(&view), ["parent"]);
}

#[test]
fn a_view_with_more_than_64_computed_properties_restyles() {
    let mut page = Page::open(
        r#"title "Many"
state m = 1
state n = 1
VStack {
    Text("many")
        .padding(m + 1)
        .paddingH(m + 1)
        .paddingV(m + 1)
        .paddingTop(m + 1)
        .paddingBottom(m + 1)
        .paddingLeading(m + 1)
        .paddingTrailing(m + 1)
        .width(m + 1)
        .height(m + 1)
        .minWidth(m + 1)
        .maxWidth(m + 1)
        .minHeight(m + 1)
        .maxHeight(m + 1)
        .grow(m + 1)
        .cornerRadius(m + 1)
        .borderWidth(m + 1)
        .opacity(n > 1 ? 0.5 : 1)
        .fontSize(m + 1)
        .lineLimit(m + 1)
        .offsetX(m + 1)
        .offsetY(m + 1)
        .scale(m + 1)
        .rotation(m + 1)
        .aspect(m + 1)
        .priority(m + 1)
        .margin(m + 1)
        .marginH(m + 1)
        .marginV(m + 1)
        .marginTop(m + 1)
        .marginBottom(m + 1)
        .marginLeading(m + 1)
        .marginTrailing(m + 1)
        .lineHeight(m + 1)
        .lineHeightPoints(m + 1)
        .minValue(m + 1)
        .scaleX(m + 1)
        .scaleY(m + 1)
        .pressScale(m + 1)
        .pressOpacity(m + 1)
        .spacing(m + 1)
        .step(m + 1)
        .rowSpacing(m + 1)
        .minCellWidth(m + 1)
        .cellHeight(m + 1)
        .background(m > 0 ? "text" : "text")
        .foreground(m > 0 ? "text" : "text")
        .borderColor(m > 0 ? "text" : "text")
        .tint(m > 0 ? "text" : "text")
        .hoverColor(m > 0 ? "text" : "text")
        .hoverTint(m > 0 ? "text" : "text")
        .pressTint(m > 0 ? "text" : "text")
        .maxValue(m + 1)
        .accessibilityLabel("a\(m)")
        .accessibilityValue("a\(m)")
        .accessibilityHelp("a\(m)")
        .tooltip("a\(m)")
        .cursor("a\(m)")
        .accessibilityRole("a\(m)")
        .clip(m > 9)
        .disabled(m > 9)
        .monospaced(m > 9)
        .strikethrough(m > 9)
        .underline(m > 9)
        .compact(m > 9)
        .hidden(m > 9)
        .pressColor(m > 0 ? "text" : "text")
        .id("many")
}
"#,
    );
    let item = page.entry("many").0;
    let view = &mut page.view;
    let node = &view.document().nodes[view.items().node(item) as usize];
    assert!(node.props.iter().filter(|p| matches!(p.value, PropValue::Expr(_))).count() > 64);
    let before = view.drawing().unwrap().look_of(item).unwrap().style.clone();
    view.set(view.slot("n").unwrap(), Value::Int(2));
    view.update(START + 0.1);
    assert_eq!(shown_texts(view), ["many"]);
    assert_ne!(view.drawing().unwrap().look_of(item).unwrap().style, before);
}

#[test]
fn a_pager_moves_only_between_pages_that_are_there() {
    let source = r#"title "Pages"
state page = 0
state n = 4
Pager(selection: $page) { for i in range(n) key i { Text("p \(i)") } }.frame(height: 40).id("pages")
"#;
    let opened = |page: i64| {
        let mut view = opened(source);
        view.resize(200.0, 800.0, 1.0);
        view.set(view.slot("page").unwrap(), Value::Int(page));
        view.update(START);
        while view.next_event().is_some() {}
        Page { view, now: START }
    };
    let set = |f: &mut Page, name: &str, to: i64| f.view.set(f.view.slot(name).unwrap(), Value::Int(to));

    let moved = |f: &mut Page| {
        f.now += 1.0;
        f.view.update(f.now);
        let scrolls = std::iter::from_fn(|| f.view.next_event()).filter_map(|e| match e {
            Event::Scroll { to, motion, .. } => Some((to, motion)),
            _ => None,
        });
        scrolls.collect::<Vec<_>>()
    };

    let mut f = opened(3);
    assert!(f.view.scrolled(f.entry("pages").1, 500.0, 500.0));
    set(&mut f, "n", 2);
    assert_eq!(moved(&mut f), [(200.0, Motion::Jump)]);

    let mut f = opened(2);
    set(&mut f, "n", 0);
    moved(&mut f);
    set(&mut f, "n", 4);
    assert_eq!(moved(&mut f), [(400.0, Motion::Jump)]);

    let mut f = opened(2);
    set(&mut f, "page", 3);
    f.view.resize(300.0, 800.0, 1.0);
    assert_eq!(moved(&mut f), [(900.0, Motion::Jump)]);
    set(&mut f, "page", 1);
    assert_eq!(moved(&mut f), [(300.0, Motion::Page)]);
}

#[test]
fn an_action_of_a_page_that_asks_for_no_keys_has_its_own_names_there() {
    let mut view = opened(MOVES_TOLD);
    let chats = view.slot("chats").unwrap();
    view.set(chats, Value::LongList(Rc::new(LongList { id: 9, len: 1000, version: 0 })));
    view.update(START);
    READS.set(0);
    view.move_row("r2", 0).unwrap();
    let told: Vec<Vec<Value>> = std::iter::from_fn(|| view.next_event())
        .filter_map(|e| if let Event::Named { args, .. } = e { Some(args) } else { None })
        .collect();
    assert_eq!(told, [[Value::Int(2), Value::Int(0), Value::string("own"), Value::string("names")]]);
    assert_eq!(READS.get(), 0);
}

#[test]
fn load_more_follows_a_local_to_the_states_behind_it() {
    for (before, busy, after) in [
        ("let busy = loading", "busy", ""),
        ("let busy = loading let still = busy || !hasMore", "still", ""),
        ("for busy in [loading] key 1 {", "busy", "}"),
        ("for tab in [[id: 1, busy: loading]] key tab.id {", "tab.busy", "}"),
    ] {
        let mut view = opened(&format!(
            "state rows = 3
state asked = 0
state loading = false
state hasMore = true
state unread = 0
on atOnce(n) {{ loading = true rows = n loading = false }}
on nothing() {{ loading = true loading = false }}
on other() {{ unread = unread + 1 }}
on loadMore(id) {{ asked = asked + 1 }}
VStack {{ {before} ScrollView {{ for i in range(rows) key i {{ Text(\"\\(i)\").frame(height: 50) }} }}
    .frame(height: 400).loadMore(threshold: 100, loading: {busy}) {after} }}"
        ));
        let mut now = START;
        let asked = [("", None), ("atOnce", Some(6)), ("other", None), ("atOnce", Some(7)), ("nothing", None)].map(
            |(name, n)| {
                view.send(name, &n.map(Value::Int).into_iter().collect::<Vec<_>>());
                for _ in 0..3 {
                    now += 1.0;
                    view.update(now);
                }
                view.slots()[view.slot("asked").unwrap()].as_int().unwrap()
            },
        );
        assert_eq!(asked, [1, 2, 2, 3, 3], "{before}");
    }
}

#[test]
fn a_scroll_view_and_a_pager_tell_the_page_where_they_are() {
    let mut page = Page::open(
        r#"state g = 0
state seen = 0
state page = 0
state moved = []
state locked = 0
state tries = 0
state bounces = []
VStack(spacing: 0) {
    ScrollView { Rect().frame(height: 900) }.geometry($g).onChange { seen = seen + 1 }.frame(height: 100).id("feed")
    Pager(selection: $page) {
        Text("a")
        Text("b")
        Text("c")
    }.onPage { moved = moved + [[position, animated]] }.frame(width: 200, height: 40).id("pages")
    Pager(selection: locked) {
        Text("a")
        Text("b")
    }.onChange { tries = tries + 1 }.onPage { bounces = bounces + [position] }.frame(width: 200, height: 40).id("fixed")
}"#,
    );
    let [feed, pages, fixed] = ["feed", "pages", "fixed"].map(|name| page.entry(name).1);
    let slot = |page: &Page, name: &str| page.view.slots()[page.view.slot(name).unwrap()].clone();
    assert_eq!(page.int("seen"), 1);
    assert!(page.view.scrolled(feed, 35.5, 100.0));
    assert_eq!(page.int("seen"), 2);
    assert!(page.view.scrolled(pages, 50.0, 50.0));
    assert!(page.view.scrolled(pages, 120.0, 200.0));
    assert_eq!(page.int("page"), 1);
    let place = |at: f64, animated| Value::list(vec![Value::Double(at), Value::Bool(animated)]);
    assert_eq!(slot(&page, "moved"), Value::list(vec![place(0.25, false), place(1.0, true)]));
    while page.view.next_event().is_some() {}
    assert!(page.view.scrolled(fixed, 200.0, 200.0));
    assert_eq!((page.int("tries"), page.int("locked")), (1, 0));
    page.view.update(page.now + 1.0);
    let back = std::iter::from_fn(|| page.view.next_event())
        .find_map(|e| if let Event::Scroll { id, to, motion } = e { Some((id, to, motion)) } else { None });
    assert_eq!(back, Some((fixed, 0.0, Motion::Page)));
    assert_eq!(slot(&page, "bounces"), Value::list(vec![Value::Double(1.0), Value::Double(0.0)]));
}

fn loads_of(view: &mut View, slot: usize) -> Vec<(String, f64)> {
    let (id, item) = {
        let drawing = view.drawing().unwrap();
        drawing.entries().iter().find(|e| drawing.look(e).kind == Kind::Scroll).map(|e| (e.id, e.item)).unwrap()
    };
    let max = view.layout().unwrap().extent(item).unwrap().max;
    let mut found: Vec<(String, f64)> = Vec::new();
    let mut at = 0.0;
    while at <= max {
        view.scrolled(id, at, at);
        view.update(START + 1.0 + at);
        let Value::List(names) = view.slots()[slot].clone() else { panic!() };
        for name in names.iter().skip(found.len()) {
            found.push((name.text(), at));
        }
        at += 50.0;
    }
    found
}

#[test]
fn load_more_on_a_stack_measures_to_its_end_and_says_its_id() {
    let loads = |views: &str| {
        let views = views.replace("ROWS", "for i in range(40) key i { Text(\"\\(i)\").frame(height: 50) }");
        let mut view = opened(&format!("state asked = []\non loadMore(id) {{ asked = asked + [id] }}\n{views}"));
        let slot = view.slot("asked").unwrap();
        loads_of(&mut view, slot).iter().map(|(id, at)| format!("{id} {at}")).collect::<Vec<_>>().join(", ")
    };
    let below = "Rect().frame(height: 2000)";
    let [a, b] = ["a", "b"].map(|id| format!("VStack(spacing: 0) {{ ROWS }}.loadMore(id: \"{id}\", threshold: 100)"));
    assert_eq!(loads(&format!("ScrollView {{ VStack(spacing: 0) {{ {a} }} }}")), "a 1300");
    assert_eq!(loads(&format!("ScrollView {{ VStack(spacing: 0) {{ {a} {below} }} }}")), "a 1300");
    assert_eq!(loads(&format!("ScrollView {{ VStack(spacing: 0) {{ {below} {a} }} }}")), "a 3300");
    assert_eq!(loads(&format!("ScrollView {{ VStack(spacing: 0) {{ {a} {b} }} }}")), "a 1300, b 3300");
    let few = "VStack(spacing: 0) { Text(\"One\").frame(height: 50) }.loadMore(id: \"few\", threshold: 100)";
    assert_eq!(loads(&format!("ScrollView {{ VStack(spacing: 0) {{ {few} {below} }} }}")), "few 0");
}

fn asks_with_0_5_and_0_rows(views: &str) -> [i64; 3] {
    let views = views.replace("ROWS", "for i in range(rows) key i { Text(\"\\(i)\").frame(height: 50) }");
    let views = views.replace("MORE", "loadMore(threshold: 600, token: rows)");
    let head = "state rows = 0\nstate asked = 0\non fill(n) { rows = n }\non loadMore(id) { asked = asked + 1 }";
    let mut page = Page::open(&format!("{head}\n{views}"));
    [0, 5, 0].map(|rows| {
        page.view.send("fill", &[Value::Int(rows)]);
        for _ in 0..4 {
            page.now += 1.0;
            page.view.update(page.now);
        }
        page.int("asked")
    })
}

#[test]
fn an_empty_stack_asks_for_its_first_rows() {
    let stack = "VStack(spacing: 0) { ROWS }.MORE";
    for page in [
        format!("ScrollView {{ {stack} }}"),
        format!("ScrollView {{ VStack(spacing: 0) {{ {stack} Rect().frame(height: 2000) }} }}"),
        format!("ScrollView {{ VStack(spacing: 0) {{ Text(\"Title\") {stack} }} }}"),
        format!("ScrollView {{ {stack} }}.contentInsets(top: 48)"),
        format!("ScrollView(anchor: .bottom) {{ {stack} }}"),
    ] {
        assert_eq!(asks_with_0_5_and_0_rows(&page), [1, 2, 3], "{page}");
    }
}

#[test]
fn what_lies_in_a_sideways_scroll_view_never_asks_for_more() {
    for list in ["List { ROWS }.MORE", "VStack(spacing: 0) { ROWS }.MORE", "List { ROWS }.padding(8).MORE"] {
        assert_eq!(asks_with_0_5_and_0_rows(&format!("ScrollView(.horizontal) {{ {list} }}")), [0; 3], "{list}");
    }
}

#[test]
fn geometry_that_keeps_changing_is_told_twice_in_an_update() {
    let mut page = Page::open(
        "state g = 0
state flips = 0
state other = 0
VStack {
    Text(\"x\").frame(width: g.width == 100 ? 50 : 100, height: 10).geometry($g).onChange { flips = flips + 1 }
}",
    );
    let other = page.view.slot("other").unwrap();
    assert_eq!(page.int("flips"), 2);
    page.view.set(other, Value::Int(1));
    page.view.update(START + 0.1);
    assert_eq!(page.int("flips"), 2);
    page.view.set(other, Value::Int(2));
    page.view.update(START + 1.0);
    assert_eq!(page.int("flips"), 3);
}

#[test]
fn a_header_that_sticks_on_a_condition_stays_in_sight() {
    for (what, row) in [
        ("no let", "Text(\"row \\(c.n)\").frame(height: 50).sticky(c.n % 1500 == 0)"),
        ("a let", "let head = c.n % 1500 == 0; Text(\"row \\(c.n)\").frame(height: 50).sticky(head)"),
        (
            "a let beside a let",
            "let n = c.n; let head = n % 1500 == 0; Text(\"row \\(n)\").frame(height: 50).sticky(head)",
        ),
    ] {
        let source =
            format!("state chats = []\nScrollView {{ List(spacing: 0) {{ for c in chats key c.id {{ {row} }} }} }}");
        for in_state in [false, true] {
            let mut view = opened(&source);
            let row = |n: i64| Record::from_pairs([("id", n), ("n", n)].map(|(k, v)| (Rc::from(k), Value::Int(v))));
            let rows = if in_state {
                Value::list((0..500).map(|n| Value::Record(row(n))).collect())
            } else {
                Value::LongList(Rc::new(LongList { id: 9, len: 500, version: 0 }))
            };
            view.set(view.slot("chats").unwrap(), rows);
            view.update(START + 1.0);
            view.scrolled(scroll_id(&view), 10_000.0, 10_000.0);
            view.update(START + 2.0);
            let texts = shown_texts(&view);
            assert!(texts.contains(&"row 200".to_string()), "{what}, in state {in_state}: {texts:?}");
            let drawing = view.drawing().unwrap();
            let header = drawing.entries().iter().find(|e| text_in(drawing.look(e)) == "row 0").map(|e| e.item);
            let sticky = header.and_then(|item| view.layout().unwrap().sticky(item));
            assert!(sticky.is_some(), "{what}, in state {in_state}: {texts:?}");
        }
    }
}
