use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::ops::Sub;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::next;
use loom_page::drawing::{Look, Text};
use loom_page::faults::Fault;
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::look::Theme;
use loom_page::numbers::Counter;
use loom_page::pointer::{MOUSE, MOVE, Pointer};
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, LongList, NodeKind, PropKey, Record, Value};

mod older;

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.with(|n| n.set(n.get() + 1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const ROWS: u64 = 50_000;
const LIST: u64 = 7;

#[derive(Default)]
struct Seen {
    asked: Cell<u64>,
    read: Cell<u64>,
    calls: Cell<u64>,
    told: Cell<u64>,
    broken: Cell<Option<u64>>,
    listed: RefCell<Option<Vec<Value>>>,
}

struct App(Rc<Seen>);

fn row(id: u64, broken: Option<u64>) -> Value {
    let pairs = [
        ("id", Value::Int(id as i64)),
        ("title", Value::string(&format!("Row {id}"))),
        ("at", Value::Int(i64::from(broken == Some(id)))),
    ];
    Value::Record(Record::from_pairs(pairs.into_iter().map(|(k, v)| (Rc::from(k), v))))
}

impl Host for App {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, args: &[Value]) -> Value {
        self.0.calls.set(self.0.calls.get() + 1);
        args.first().cloned().unwrap_or(Value::Null)
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, first: u64, count: u64) -> Vec<Value> {
        self.0.asked.set(self.0.asked.get() + 1);
        self.0.read.set(self.0.read.get() + count);
        if let Some(rows) = &*self.0.listed.borrow() {
            return rows.iter().skip(first as usize).take(count as usize).cloned().collect();
        }
        (first..first + count).map(|id| row(id, self.0.broken.get())).collect()
    }

    fn measure_text(&mut self, _: &Text, _: f64) -> TextSize {
        TextSize { width: 80.0, height: 20.0, baseline: 16.0, last_baseline: 16.0, lines: 1 }
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }

    fn fault(&mut self, _: &Fault) {
        self.0.told.set(self.0.told.get() + 1);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Done {
    prepared: u64,
    read: u64,
    calls: u64,
    measured: u64,
    texts: u64,
    allocations: u64,
}

impl Sub for Done {
    type Output = Done;

    fn sub(self, was: Done) -> Done {
        Done {
            prepared: self.prepared - was.prepared,
            read: self.read - was.read,
            calls: self.calls - was.calls,
            measured: self.measured - was.measured,
            texts: self.texts - was.texts,
            allocations: self.allocations - was.allocations,
        }
    }
}

struct Page {
    view: View,
    seen: Rc<Seen>,
    now: f64,
}

const TYPES: &str = "type Row { id: int, title: string, at: int }\nextern func asked(n: int) -> int\n";

fn converted(source: &str) -> Document {
    let source = format!("// converted\n{TYPES}{source}");
    let options = next::Options { component: Some("Main"), ..next::Options::default() };
    next::compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

fn in_state(rows: u64) -> Value {
    Value::list((0..rows).map(|id| row(id, None)).collect())
}

fn long(rows: u64) -> Value {
    Value::LongList(Rc::new(LongList { id: LIST, len: rows, version: 0 }))
}

impl Page {
    fn open(document: Document, given: &[(&str, Value)]) -> Page {
        Page::with(document, given, None)
    }

    fn with(document: Document, given: &[(&str, Value)], broken: Option<u64>) -> Page {
        let seen = Rc::new(Seen::default());
        seen.broken.set(broken);
        let mut theme = Theme::default();
        theme.colors.insert("text".into(), 0xff00_0000);
        let logic = Arc::new(Logic::prepare(&document));
        let view = View::counted(Counter::default(), logic, document, Box::new(App(Rc::clone(&seen))), theme);
        let mut page = Page { view, seen, now: 1.0 };
        for (name, value) in given {
            page.view.give(page.slot(name), value.clone());
        }
        page.view.resize(300.0, 300.0, 1.0);
        page.settle();
        page
    }

    fn slot(&self, name: &str) -> usize {
        self.view.slot(name).unwrap_or_else(|| panic!("no state {name}"))
    }

    fn done(&self) -> Done {
        let work = self.view.work();
        Done {
            prepared: work.rows,
            read: self.seen.read.get(),
            calls: self.seen.calls.get(),
            measured: work.measured,
            texts: work.texts,
            allocations: ALLOCATIONS.with(Cell::get) as u64,
        }
    }

    fn settle(&mut self) {
        for _ in 0..16 {
            self.now += 1.0;
            self.view.update(self.now);
            while let Some(event) = self.view.next_event() {
                if let Event::Scroll { id, to, .. } = event {
                    self.view.scrolled(id, to, to);
                }
            }
            if !self.view.needs_update() {
                return;
            }
        }
        panic!("the page never rests");
    }

    fn during(&mut self, act: impl FnOnce(&mut Page)) -> Done {
        let before = self.done();
        act(self);
        self.settle();
        self.done() - before
    }

    fn set(&mut self, name: &str, value: Value) -> Done {
        self.during(|page| {
            page.view.give(page.slot(name), value);
        })
    }

    fn scroll(&mut self, to: f64) -> Done {
        self.during(|page| {
            let layout = page.view.layout().unwrap();
            let entries = page.view.drawing().unwrap().entries();
            let scroll = entries.iter().find(|e| layout.extent(e.item).is_some()).expect("something scrolls").id;
            page.view.scrolled(scroll, to, to);
        })
    }

    fn scrolls(&self) -> bool {
        let layout = self.view.layout().unwrap();
        self.view.drawing().unwrap().entries().iter().any(|e| layout.extent(e.item).is_some())
    }

    fn longest_scroll(&self, across: bool) -> f64 {
        let layout = self.view.layout().unwrap();
        let scrolls = self.view.drawing().unwrap().entries().iter().filter(|e| layout.extent(e.item).is_some());
        let lengths = scrolls.map(|e| layout.frame(e.item)).map(|f| if across { f.width } else { f.height });
        lengths.fold(0.0, f64::max)
    }

    fn idle(&mut self) -> Done {
        let before = self.done();
        self.view.update(self.now);
        self.done() - before
    }
}

const SHOWN: u64 = 60;
const NOTHING: Done = Done { prepared: 0, read: 0, calls: 0, measured: 0, texts: 0, allocations: 0 };

fn main(states: &str, tree: &str) -> Document {
    converted(&format!("component Main {{ state rows: [Row] = [] {states} {tree} }}"))
}

fn showing(states: &str, tree: &str, rows: Value) -> (Page, Done) {
    let mut page = Page::open(main(states, tree), &[]);
    let opened = page.set("rows", rows);
    (page, opened)
}

fn changed_at(rows: &Value, is_changed: impl Fn(u64) -> bool) -> Value {
    let new = |id: u64| {
        Record::from_pairs(
            [("id", Value::Int(id as i64)), ("title", Value::string("New")), ("at", Value::Int(0))]
                .map(|(k, v)| (Rc::from(k), v)),
        )
    };
    let rows = rows.as_list().unwrap().iter().zip(0..);
    Value::list(rows.map(|(row, id)| if is_changed(id) { Value::Record(new(id)) } else { row.clone() }).collect())
}

fn scrolled_length(page: &Page) -> f64 {
    let layout = page.view.layout().unwrap();
    let extent = page.view.drawing().unwrap().entries().iter().find_map(|e| layout.extent(e.item)).unwrap();
    extent.max - extent.min
}

#[test]
fn a_list_costs_what_is_on_the_screen() {
    for tree in [
        "List { for r in rows key r.id { Text(r.title) } }",
        "VStack { Text(\"above\") List { for r in rows key r.id { Text(r.title) } }.grow() }.fillHeight()",
        "ScrollView { Text(\"above\") List { for r in rows key r.id { Text(r.title) } } }",
        "List { if n == 0 { Group { for r in rows key r.id { Text(r.title) } } } }",
    ] {
        for is_long in [false, true] {
            let rows = in_state(ROWS);
            let (mut page, opened) = showing("state n = 0", tree, if is_long { long(ROWS) } else { rows.clone() });
            assert!(opened.prepared <= SHOWN && opened.read <= SHOWN && opened.texts <= SHOWN, "{tree}: {opened:?}");
            let scrolled = page.scroll(1000.0);
            assert!(scrolled.prepared <= SHOWN && scrolled.read <= SHOWN, "{tree}: {scrolled:?}");
            let changed = if is_long {
                page.during(|page| page.view.rows_changed(LIST, &[(50, 1, 1)]).unwrap())
            } else {
                page.set("rows", changed_at(&rows, |id| id == 50))
            };
            assert!(changed.prepared <= SHOWN && changed.read <= SHOWN && changed.texts <= 2, "{tree}: {changed:?}");
            assert_eq!(page.idle(), NOTHING, "{tree}");
        }
    }
}

#[test]
fn a_pager_builds_only_the_neighbors_of_its_page() {
    let (_, opened) = showing("state at = 0", "Pager($at) { for r in rows key r.id { Text(r.title) } }", long(ROWS));
    let Done { prepared, read, .. } = opened;
    assert!(prepared <= 3 && read <= 3, "A3: {prepared} pages prepared, {read} read");
}

#[test]
fn a_list_beside_a_text_builds_only_what_is_near_the_screen() {
    let (_, opened) =
        showing("", "VStack { Text(\"above\") List { for r in rows key r.id { Text(r.title) } } }", long(ROWS));
    let Done { prepared, read, texts, .. } = opened;
    assert!(prepared <= SHOWN && read <= SHOWN, "{prepared} rows prepared, {read} read, {texts} texts measured");
}

#[test]
fn a_list_in_a_scroll_view_of_its_own_height_in_another_builds_only_what_is_near_the_screen() {
    let inner = "ScrollView { Text(\"a\") List { for r in rows key r.id { Text(r.title) } } }.frame(height: 200)";
    let tree = &format!("ScrollView {{ {inner} }}");
    let (_, Done { prepared, .. }) = showing("", tree, in_state(ROWS));
    assert!(prepared <= SHOWN, "{prepared} rows prepared");
}

#[derive(Debug, PartialEq)]
struct Paged {
    selected: i64,
    at: f64,
    max: f64,
    frame: [f64; 4],
    states: Vec<Value>,
    shown: Vec<(f64, f64, String)>,
}

impl Page {
    fn pager(&self) -> Option<u32> {
        let is_pager = |item: u32| {
            let node = &self.view.document().nodes[self.view.items().node(item) as usize];
            node.prop(PropKey::Pager).is_some()
        };
        self.view.drawing().unwrap().entries().iter().map(|e| e.item).find(|&item| is_pager(item))
    }

    fn paged(&self) -> Option<Paged> {
        let layout = self.view.layout().unwrap();
        let pager = self.pager()?;
        let frame = layout.frame(pager);
        let at = layout.position(pager).unwrap();
        let items = self.view.items();
        let entries = self.view.drawing().unwrap().entries();
        let texts = entries.iter().filter(|e| {
            let page = entries.get(e.parent as usize);
            page.is_some_and(|page| page.item == pager)
        });
        let mut shown = Vec::new();
        for text in texts {
            let place = layout.frame(text.item);
            if place.x < at + frame.width - 0.01 && place.x + place.width > at + 0.01 {
                shown.push((place.x, place.width, items.values(text.item)[0].text()));
            }
        }
        Some(Paged {
            selected: layout.selected(pager),
            at,
            max: layout.extent(pager).unwrap().max,
            frame: [frame.x, frame.y, frame.width, frame.height],
            states: ["at", "turns"].map(|name| self.view.slots()[self.slot(name)].clone()).to_vec(),
            shown,
        })
    }

    fn texts(&self) -> Vec<String> {
        let (items, nodes) = (self.view.items(), &self.view.document().nodes);
        let entries = self.view.drawing().unwrap().entries().iter();
        let texts = entries.filter(|e| nodes[items.node(e.item) as usize].kind == NodeKind::Text);
        texts.map(|e| items.values(e.item).first().map_or_else(String::new, Value::text)).collect()
    }

    fn turn(&mut self, at: f64, rest: f64) {
        let Some(pager) = self.pager() else { return };
        let id = self.view.items().id(pager);
        self.view.scrolled(id, at, rest);
        self.settle();
    }
}

fn make_the_pages_show_nothing_at_times(document: &mut Document) {
    let first = document.nodes.iter().find(|node| node.kind == NodeKind::ForEach).unwrap().children[0];
    let page = &mut document.nodes[first as usize];
    assert_eq!((page.kind, page.children.len()), (NodeKind::Conditional, 2));
    page.children.pop();
}

#[test]
fn a_pager_does_with_the_pages_near_its_page_what_it_does_with_all_of_them() {
    let mut random = Random(asked_for("LOOM_PAGED_SEED", 0x9e37_79b9_7f4a_7c15));
    for round in 0..asked_for("LOOM_PAGED_ROUNDS", 80) {
        let key = random.one_of(&["r.id", "\"r\\(r.id)\""]);
        let first = if key == "r.id" { "3" } else { "\"r3\"" };
        let size = random.one_of(&[
            ".frame(width: wide, height: 90)",
            ".frame(height: 90)",
            ".frame(width: wide)",
            ".grow()",
            ".frame(height: 90).grow(wide > 200 ? 1 : 0)",
            "",
        ]);
        let heard = random.one_of(&["", ".onChange { now => turns += 1; at = now }"]);
        let page = random.one_of(&[
            "Text(r.title)",
            "let word = r.title Text(word)",
            "if r.id % 2 == 0 { Text(r.title) } else { Text(\"odd \\(r.id)\") }",
            "Text(r.title).frame(width: 60 + r.id % 3 * 20, height: 20 + r.id % 5 * 10)",
        ]);
        let around = random.one_of(&[
            "VStack { PAGER Text(\"below\") }",
            "PAGER",
            "VStack { if shows { PAGER } }.fillHeight()",
            "VStack { PAGER Text(\"below\") }.direction(.rightToLeft)",
            "HStack { Text(\"before\") PAGER }",
        ]);
        let is_inside = random.below(3) == 0;
        let written = |page: &str| {
            let pager = format!("Pager($at) {{ for r in rows key {key} {{ {page} }} }}{heard}{size}");
            let states =
                format!("state at = {first} state turns = 0 state wide = 200 state shows = true state yes = true");
            let tree = around.replace("PAGER", &pager);
            if is_inside {
                let given = "rows: [Row], $at: K, $turns: int, wide: int, shows: bool, yes: bool";
                let given = given.replace('K', if key == "r.id" { "int" } else { "string" });
                return format!(
                    "component Part({given}) {{ {tree} }}
component Main {{ state rows: [Row] = [] {states} Part(rows: rows, $at, $turns, wide: wide, shows: shows, yes: yes) }}"
                );
            }
            format!("component Main {{ state rows: [Row] = [] {states} {tree} }}")
        };
        let sources = [written(page), written(&format!("if yes {{ {page} }} else {{ Text(\"never\") }}"))];
        let is_long = random.below(2) == 0;
        let mut rows: Vec<Value> = (0..5 + random.below(40)).map(|id| row(id, None)).collect();
        let mut pages = sources.each_ref().map(|source| {
            let mut document = converted(source);
            if *source == sources[1] {
                make_the_pages_show_nothing_at_times(&mut document);
            }
            let mut page = Page::open(document, &[]);
            *page.seen.listed.borrow_mut() = Some(rows.clone());
            let given = if is_long { long(rows.len() as u64) } else { Value::list(rows.clone()) };
            page.set("rows", given);
            page
        });
        let mut done = Vec::new();
        for next in (100..).take(12) {
            assert_eq!(pages[0].paged(), pages[1].paged(), "round {round}, {is_long}, {done:?}\n{}", sources[0]);
            let wide = pages[0].paged().map_or(200.0, |paged| paged.frame[2]);
            let what = random.below(9);
            let (some, other) = (random.below(1 << 40), random.below(1 << 40));
            let len = rows.len() as u64;
            done.push((what, some % 100, other % 100));
            let mut changes = Vec::new();
            match what {
                0 => rows.insert((some % (len + 1)) as usize, row(next, None)),
                1 if len > 1 => drop(rows.remove((some % len) as usize)),
                _ => {}
            }
            match what {
                0 => changes.push((some % (len + 1), 0, 1)),
                1 if len > 1 => changes.push((some % len, 1, 0)),
                _ => {}
            }
            for page in &mut pages {
                *page.seen.listed.borrow_mut() = Some(rows.clone());
                match what {
                    0 | 1 if is_long && !changes.is_empty() => {
                        page.view.rows_changed(LIST, &changes).unwrap();
                        page.settle();
                    }
                    0 | 1 => drop(page.set("rows", Value::list(rows.clone()))),
                    2 | 3 => {
                        let id = (some % (len + 2)) as i64;
                        let id = if key == "r.id" { Value::Int(id) } else { Value::string(&format!("r{id}")) };
                        page.set("at", id);
                    }
                    4 => drop(page.set("wide", Value::Int(100 + 25 * (some % 5) as i64))),
                    5 => drop(page.set("shows", Value::Bool(some % 3 != 0))),
                    6 => {
                        let to = (some % len) as f64 * wide;
                        page.turn(to, to);
                    }
                    _ => {
                        let most = (len - 1) as f64 * wide;
                        let from = page.paged().map_or(0.0, |paged| paged.at);
                        let at = (from + (some % 21) as f64 / 10.0 * wide - wide).clamp(0.0, most);
                        page.turn(at, at);
                        if other % 2 == 0 {
                            let to = (at / wide).round() * wide;
                            page.turn(to, to);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_pager_over_a_long_list_finds_its_page_by_its_key() {
    let mut page = Page::open(
        main("state at = 40 state turns = 0", "Pager($at) { for r in rows key r.id { Text(r.title) } }"),
        &[],
    );
    page.set("rows", long(ROWS));
    let shown = |page: &Page| {
        let paged = page.paged().unwrap();
        (paged.selected, paged.at, paged.states[0].clone(), paged.shown.into_iter().map(|t| t.2).collect::<Vec<_>>())
    };
    assert_eq!(shown(&page), (40, 12_000.0, Value::Int(40), vec!["Row 40".to_owned()]));
    let turned = page.during(|page| page.turn(12_300.0, 12_300.0));
    assert_eq!(shown(&page), (41, 12_300.0, Value::Int(41), vec!["Row 41".to_owned()]));
    assert_eq!((turned.prepared, turned.read), (1, 1));
    let turned = page.set("at", Value::Int(42));
    assert_eq!(shown(&page), (42, 12_600.0, Value::Int(42), vec!["Row 42".to_owned()]));
    assert_eq!((turned.prepared, turned.read), (1, 1));
    assert_eq!(page.idle(), NOTHING);
}

const EACH: &str = "for r in rows key r.id { Text(r.title) }";

#[test]
fn a_pager_builds_only_the_neighbors_of_its_page_whatever_size_it_gets() {
    let pager = "Pager($at) { for r in rows key r.id { Text(r.title) } }";
    let states = "state at = 0 state isWide = false";
    let tree = format!("HStack {{ Text(\"a\") {pager}.frame(height: 90).grow(isWide ? 1 : 0) }}");
    let (mut page, opened) = showing(states, &tree, long(ROWS));
    assert!(opened.prepared <= 3 && opened.read <= 3, "{opened:?}");
    for is_wide in [true, false] {
        let changed = page.set("isWide", Value::Bool(is_wide));
        assert_eq!((changed.prepared, changed.read), (0, 0));
        assert_eq!(page.idle(), NOTHING);
    }
    let (mut page, _) = showing(states, pager, long(ROWS));
    for (width, height) in [(300.0, f64::INFINITY), (f64::INFINITY, 300.0), (f64::INFINITY, f64::INFINITY)] {
        let resized = page.during(|page| {
            page.view.resize(width, height, 1.0);
        });
        assert_eq!((resized.prepared, resized.read), (0, 0), "{width} by {height}");
        assert_eq!(page.idle(), NOTHING);
    }
}

fn heights_of_scrolls(page: &Page) -> Vec<f64> {
    let layout = page.view.layout().unwrap();
    let scrolls = page.view.drawing().unwrap().entries().iter().filter(|e| layout.extent(e.item).is_some());
    scrolls.map(|e| layout.frame(e.item).height).collect()
}

#[test]
fn a_short_list_between_two_texts_is_as_high_as_its_rows() {
    let tree = format!("VStack(spacing: 0) {{ Text(\"above\") List {{ {EACH} }} Text(\"below\") }}");
    for rows in [in_state(3), long(3)] {
        let (page, opened) = showing("", &tree, rows);
        assert_eq!((opened.prepared, heights_of_scrolls(&page)), (3, vec![60.0]));
    }
}

#[test]
fn a_long_list_between_two_texts_takes_the_height_that_they_leave() {
    let tree = format!("VStack(spacing: 0) {{ Text(\"above\") List {{ {EACH} }} Text(\"below\") }}");
    let (page, Done { prepared, .. }) = showing("", &tree, long(ROWS));
    assert!(prepared <= SHOWN, "{prepared} rows prepared");
    assert_eq!(heights_of_scrolls(&page), [260.0]);
}

#[test]
fn two_long_lists_in_a_stack_share_its_height() {
    let tree = format!("VStack(spacing: 0) {{ List {{ {EACH} }} List {{ {EACH} }} }}");
    let (page, Done { prepared, .. }) = showing("", &tree, in_state(ROWS));
    assert!(prepared <= 2 * SHOWN, "{prepared} rows prepared");
    assert_eq!(heights_of_scrolls(&page), [150.0, 150.0]);
}

#[test]
fn a_list_in_the_content_of_a_component_builds_only_what_is_near_the_screen() {
    let source = format!(
        "component Card {{ VStack {{ Text(\"title\") content }} }}
component Main {{ state rows: [Row] = [] VStack {{ Text(\"above\") Card {{ List {{ {EACH} }} }} }} }}"
    );
    let mut page = Page::open(converted(&source), &[]);
    let Done { prepared, .. } = page.set("rows", long(ROWS));
    assert!(prepared <= SHOWN, "{prepared} rows prepared");
}

#[test]
fn a_list_as_high_as_what_is_left_costs_no_more_than_one_that_grows() {
    let costs = |grows: &str| {
        let tree = format!("VStack(spacing: 0) {{ Text(\"n \\(n)\") List {{ {EACH} }}{grows} Text(\"below\") }}");
        let (mut page, _) = showing("state n = 0", &tree, long(ROWS));
        page.idle();
        let idle = page.idle();
        let scrolled = page.scroll(1000.0);
        let beside = page.set("n", Value::Int(1));
        let row = page.during(|page| page.view.rows_changed(LIST, &[(50, 1, 1)]).unwrap());
        [idle, scrolled, beside, row].map(|done| (done.prepared, done.read, done.measured, done.texts))
    };
    let ([idle, limited @ ..], [_, grown @ ..]) = (costs(""), costs(".grow()"));
    assert_eq!(idle, (0, 0, 0, 0));
    for ((what, limited), grown) in ["a scroll", "a text beside it", "a row"].iter().zip(limited).zip(grown) {
        let is_no_more = limited.0 <= grown.0 && limited.1 <= grown.1 && limited.3 <= grown.3;
        assert!(is_no_more && limited.2 <= grown.2 + 2, "{what}: {limited:?}, and {grown:?} when it grows");
    }
}

#[test]
fn a_horizontal_list_in_a_stack_takes_at_most_the_width_that_is_left() {
    let tree = format!("HStack {{ Text(\"before\") List(.horizontal) {{ {EACH} }} Text(\"after\") }}");
    let (_, opened) = showing("", &tree, long(ROWS));
    assert!(opened.prepared <= SHOWN && opened.read <= SHOWN, "{opened:?}");
}

#[test]
fn a_list_in_a_page_without_a_height_builds_only_what_is_near_the_screen() {
    let mut page = Page::open(main("", &format!("List {{ {EACH} }}")), &[]);
    page.view.set_largest(300.0, 300.0);
    page.view.resize(300.0, f64::INFINITY, 1.0);
    let Done { prepared, .. } = page.set("rows", long(ROWS));
    assert!(prepared <= SHOWN, "{prepared} rows prepared");
    assert_eq!(heights_of_scrolls(&page), [300.0]);
}

#[test]
fn a_list_in_a_page_whose_app_gave_no_theme_yet_builds_only_what_is_near_the_screen() {
    let document = main("", &format!("List {{ {EACH} }}"));
    let logic = Arc::new(Logic::prepare(&document));
    let mut view = View::drawn(logic, document, Box::new(App(Rc::new(Seen::default()))), Theme::default());
    view.resize(300.0, 300.0, 1.0);
    let rows = view.slot("rows").unwrap();
    view.give(rows, in_state(ROWS));
    view.update(1.0);
    let before = view.work().rows;
    view.set_theme(Theme::default());
    view.update(2.0);
    let after = view.work().rows - before;
    assert!(before <= SHOWN && after <= SHOWN, "{before} rows prepared before the theme, {after} after it");
}

#[test]
#[should_panic(expected = "A5: 50000 rows prepared, 50500 texts measured")]
fn a_grid_with_sections_over_a_list_in_state_builds_only_what_is_near_the_screen() {
    let source = "state rows = []
ScrollView { LazyGrid(columns: 3) { for r in rows key r.id { Text(r.title).section(r.id % 100 == 0) } } }";
    let mut page = Page::open(older::page("wasted", source).unwrap(), &[]);
    let Done { prepared, texts, .. } = page.set("rows", in_state(ROWS));
    assert!(prepared <= 3 * SHOWN, "A5: {prepared} rows prepared, {texts} texts measured");
}

fn length_lost_by(edits: u64) -> f64 {
    let rows = in_state(ROWS);
    let tree = "List { for r in rows key r.id { Text(r.title).frame(height: r.id < 50 ? 100 : 20) } }";
    let (mut page, _) = showing("", tree, rows.clone());
    for step in 1..60 {
        page.scroll(f64::from(step) * 300.0);
    }
    let before = scrolled_length(&page);
    page.set("rows", changed_at(&rows, |id| id % 400 == 1 && id / 400 < edits));
    (before - scrolled_length(&page)).abs().round()
}

#[test]
fn many_separate_edits_keep_the_heights_of_the_rows_between() {
    let (few, more) = (length_lost_by(32), length_lost_by(33));
    assert!(more <= 2.0 * few, "A7: 32 separate edits change the length by {few}, and 33 by {more}");
}

#[test]
fn a_let_above_a_list_that_did_not_change_works_out_no_keys_of_rows_out_of_sight() {
    let tree = "let twice = n * 2 + n VStack { Text(\"\\(twice) \\(twice)\")
List { for r in rows key asked(r.id) { Text(r.title) } }.grow() }.fillHeight()";
    let (mut page, _) = showing("state n = 1", tree, in_state(ROWS));
    assert_eq!(page.set("n", Value::Int(2)).calls, 0);
}

#[test]
fn a_change_of_a_long_list_leaves_the_other_lists_alone() {
    let tree =
        "VStack { Text(\"\\(others.count())\") List { for r in rows key r.id { Text(r.title) } }.grow() }.fillHeight()";
    let (mut page, _) = showing("state others: [Row] = []", tree, long(ROWS));
    page.set("others", in_state(ROWS));
    for _ in 0..2 {
        let calls = allocations_of_calls(&mut page);
        assert!(calls[0] <= 8 && calls[1] <= 2, "{calls:?}");
        page.settle();
    }
}

fn allocations_of_calls(page: &mut Page) -> [u64; 3] {
    [0, 1, 2].map(|_| {
        let before = page.done();
        page.view.rows_changed(LIST, &[(0, 0, 1)]).unwrap();
        (page.done() - before).allocations
    })
}

#[test]
fn a_change_of_a_long_list_leaves_the_lists_of_components_alone() {
    let source = "component Part(rows: [Row], others: [Row]) { state kept = once(others) state n = 0
VStack { Text(\"\\(kept.count()) \\(rows.count()) \\(n)\") } }
component Main { state rows: [Row] = [] state others: [Row] = [] state shows = false
VStack { if shows { Part(rows: rows, others: others) } } }";
    let mut page = Page::open(converted(source), &[]);
    page.set("rows", long(ROWS));
    page.set("others", in_state(ROWS));
    page.set("shows", Value::Bool(true));
    let calls = allocations_of_calls(&mut page);
    assert!(calls[0] <= 8 && calls[1] <= 2, "{calls:?}");
}

#[test]
fn a_change_of_a_long_list_inside_other_values_reaches_each_place_that_holds_it() {
    let source = "type Chat { id: int, first: [Row], all: [[Row]] }
component Main { state rows: [Row] = [] state chats: [Chat] = [] state one: [Chat] = []
VStack { Text(\"\\(rows.count())\") for c in chats key c.id { Text(\"\\(c.first.count()) \\(c.all[1].count())\") }
for c in one key c.id { Text(\"\\(c.first.count())\") } } }";
    let list = |id: u64, len: u64| Value::LongList(Rc::new(LongList { id, len, version: 0 }));
    let chat = |id: i64, first: Value, second: Value| {
        let pairs = [("id", Value::Int(id)), ("first", first), ("all", Value::list(vec![Value::list(vec![]), second]))];
        Value::Record(Record::from_pairs(pairs.map(|(k, v)| (Rc::from(k), v))))
    };
    let mut page = Page::open(converted(source), &[]);
    page.set("rows", list(1, 10));
    page.set("chats", Value::list(vec![chat(0, list(1, 10), list(2, 20)), chat(1, list(3, 30), list(1, 10))]));
    page.set("one", Value::list(vec![chat(0, list(2, 20), list(1, 10))]));
    let texts = |page: &Page| {
        let values = |item| page.view.items().values(item).first().and_then(Value::as_str).map(str::to_owned);
        page.view.drawing().unwrap().entries().iter().filter_map(|e| values(e.item)).collect::<Vec<_>>()
    };
    assert_eq!(texts(&page), ["10", "10 20", "30 10", "20"]);
    let mut change = |list: u64| {
        page.during(|page| page.view.rows_changed(list, &[(0, 0, 1)]).unwrap());
        texts(&page)
    };
    assert_eq!(change(1), ["11", "11 20", "30 11", "20"]);
    assert_eq!(change(2), ["11", "11 21", "30 11", "21"]);
    assert_eq!(change(1), ["12", "12 21", "30 12", "21"]);
    page.set("rows", list(3, 31));
    assert!(page.view.rows_changed(4, &[(0, 0, 1)]).is_err());
    page.during(|page| page.view.rows_changed(3, &[(0, 0, 1)]).unwrap());
    assert_eq!(texts(&page), ["32", "12 21", "32 12", "21"]);
}

#[test]
fn a_state_after_the_sixty_third_changes_only_what_reads_it() {
    let states: String = (0..90).map(|n| format!("state s{n} = 0\n")).collect();
    let shown: String = (0..90).map(|n| format!("Text(\"\\(s{n})\")\n")).collect();
    let tree = format!(
        "VStack {{ List {{ for r in rows key r.id {{ Text(\"\\(r.title) \\(s88)\") }} }}.grow()
VStack {{ {shown} }}.frame(height: 10) Text(\"\\(asked(4))\") }}.fillHeight()"
    );
    let (mut page, _) = showing(&states, &tree, in_state(ROWS));
    assert_eq!(page.set("s0", Value::Int(1)).prepared, 0);
    let Done { prepared, calls, .. } = page.set("s89", Value::Int(1));
    assert!(prepared == 0 && calls == 0, "A10: {prepared} rows prepared, {calls} calls of the app");
}

const READERS: [&str; 9] = [
    "List { for r in rows key r.id { Text(\"\\(r.title) \\(a)\") } }.grow() Text(\"\\(b)\") Text(\"\\(asked(4))\")",
    "List { for r in rows key r.id + a * 0 { Text(r.title) } }.grow() Text(\"\\(asked(b))\")",
    "List { for r in rows key r.id { if a == 0 { Text(r.title).sticky() } else { Text(\"\\(b)\").sticky() } } }.grow()",
    "List { for r in rows.filter(r => r.id >= a) key r.id { Line(r: r, n: b) } }.grow() Text(\"\\(a)\")",
    "Line(r: rows[a], n: b) Line(r: rows[b], n: 1) Text(\"\\(asked(a))\")",
    "if a == 0 { Text(\"zero\") } else { for r in rows.filter(r => r.id < 3) key r.id { Text(\"\\(r.at + b)\") } }",
    "let c = a + 1 Text(\"\\(c)\") Text(\"\\(c + b)\") Toggle($on)",
    "Pager($a) { for r in rows key r.id { Text(\"\\(r.title) \\(b)\") } }.frame(height: 90) Text(\"\\(on)\")",
    "Many(a: a, b: b) Text(\"\\(b)\")",
];

#[test]
fn a_page_with_many_states_does_as_much_as_one_with_few() {
    let unused = |name: &str, count: u64| (0..count).map(|k| format!("state {name}{k} = 0 ")).collect::<String>();
    let page = |tree: &str, before: u64| {
        let own = unused("own", before);
        let source = format!(
            "component Line(r: Row, n: int) {{ {own} state mine = 0 let both = mine + n Text(\"\\(r.title) \\(both) \\(asked(n))\") }}
component Many(a: int, b: int) {{ {own} state mine = 0 VStack {{ Text(\"\\(mine + a)\") Text(\"\\(b)\") Text(\"\\(asked(1))\") }} }}
component Main {{ {} state rows: [Row] = [] state a = 0 state b = 0 state on = false
VStack {{ {tree} }}.fillHeight() }}",
            unused("page", before)
        );
        let mut page = Page::open(converted(&source), &[]);
        page.set("rows", in_state(400));
        page
    };
    let mut random = Random(asked_for("LOOM_LATE_SEED", 0x9e37_79b9_7f4a_7c15));
    for tree in READERS {
        let mut pages = [0, 59, 60, 61, 62, 63, 200].map(|before| page(tree, before));
        for _ in 0..asked_for("LOOM_LATE_ROUNDS", 12) {
            let name = random.one_of(&["a", "b", "on", "rows"]);
            let value = match name {
                "on" => Value::Bool(random.below(2) == 0),
                "rows" => in_state(300 + random.below(100)),
                _ => Value::Int(random.below(3) as i64),
            };
            let done = pages.each_mut().map(|page| Done { allocations: 0, ..page.set(name, value.clone()) });
            let texts = pages.each_ref().map(Page::texts);
            for (count, (one, shown)) in done.iter().zip(&texts).enumerate() {
                assert_eq!((one, shown), (&done[0], &texts[0]), "{name} in page {count} of\n{tree}");
            }
        }
    }
}

impl Page {
    fn hover(&mut self, x: f64, y: f64) -> Done {
        self.during(|page| {
            let pointer = Pointer { action: MOVE, kind: MOUSE, x, y, time: page.now, ..Pointer::default() };
            page.view.pointer(&pointer);
        })
    }
}

#[test]
fn a_move_over_a_row_that_hears_where_it_is_builds_nothing_and_runs_one_block() {
    for rows in [in_state(ROWS), long(ROWS)] {
        let row = "Text(r.title).frame(width: 200, height: 20).onHover { e => runs += 1; x = e.x }";
        let states = "state runs = 0 state x = 0.0";
        let tree =
            format!("VStack {{ Text(\"\\(x)\") List {{ for r in rows key r.id {{ {row} }} }}.grow() }}.fillHeight()");
        let (mut page, _) = showing(states, &tree, rows);
        page.hover(10.0, 105.0);
        for step in 1..20 {
            let moved = page.hover(10.0 + f64::from(step), 105.0);
            assert_eq!(page.view.slots()[page.slot("runs")], Value::Int(i64::from(step) + 1));
            assert_eq!((moved.prepared, moved.read, moved.calls, moved.texts), (0, 0, 0, 1));
            assert!(moved.measured <= 1 && moved.allocations <= 8, "{moved:?}");
        }
        let still = page.hover(29.0, 105.0);
        assert_eq!((page.view.slots()[page.slot("runs")].clone(), still), (Value::Int(20), NOTHING));
    }
}

#[test]
fn a_move_over_a_row_that_hears_only_who_comes_and_goes_does_nothing() {
    for block in ["", ".onHover { e => isIn = e.inside }"] {
        let tree =
            format!("List {{ for r in rows key r.id {{ Text(r.title).frame(width: 200, height: 20){block} }} }}");
        let (mut page, _) = showing("state isIn = false", &tree, in_state(ROWS));
        page.hover(10.0, 105.0);
        page.hover(11.0, 105.0);
        for step in 1..20 {
            assert_eq!(page.hover(11.0 + f64::from(step), 105.0), NOTHING, "{block}");
        }
    }
}

const FAILING: &str = "List { for r in rows key r.id { Text(\"\\(r.title) \\(names[r.at])\") } }";

fn with_a_failed_row() -> Page {
    let mut page = Page::with(main("state names = [\"a\"]", FAILING), &[], Some(5));
    page.set("rows", long(ROWS));
    assert_eq!(page.seen.told.get(), 1);
    page
}

#[test]
fn an_update_with_nothing_to_do_allocates_nothing_after_a_failure() {
    assert_eq!(with_a_failed_row().idle(), NOTHING);
    let mut page =
        Page::open(converted("component Main { state n = 0 state names = [\"a\"] VStack { Text(names[n]) } }"), &[]);
    page.set("n", Value::Int(3));
    assert_eq!((page.seen.told.get(), page.idle()), (1, NOTHING));
}

#[test]
fn scrolling_past_a_failed_row_does_not_tell_the_app_again() {
    let mut page = with_a_failed_row();
    for _ in 0..3 {
        page.scroll(3000.0);
        page.scroll(0.0);
    }
    assert_eq!(page.seen.told.get(), 1);
}

#[test]
fn scrolling_past_failed_rows_in_rows_and_components_does_not_tell_the_app_again() {
    for (component, body) in [
        ("", "for k in [r.id, r.id + 1] key k { Text(names[r.at]) }"),
        ("component Name(at: int) { state names = [\"a\"] Text(names[at]) }", "Name(at: r.at)"),
        (
            "component Names(at: int) { state names = [\"a\"] VStack { for k in [0, 1] { Text(names[at + k * 0]) } } }",
            "VStack { Names(at: r.at) Names(at: r.at) }",
        ),
    ] {
        let source = format!(
            "{component}\ncomponent Main {{ state rows: [Row] = [] state names = [\"a\"]
List {{ for r in rows key r.id {{ {body} }} }} }}"
        );
        let mut page = Page::with(converted(&source), &[], Some(5));
        page.set("rows", long(ROWS));
        let told = page.seen.told.get();
        assert!(told > 0, "{body}");
        for _ in 0..3 {
            page.scroll(3000.0);
            page.scroll(0.0);
        }
        assert_eq!(page.seen.told.get(), told, "{body}");
    }
}

#[test]
fn a_row_that_was_seen_healthy_since_is_told_of_again() {
    let mut page = with_a_failed_row();
    let names = |all: &[&str]| Value::list(all.iter().map(|name| Value::string(name)).collect());
    page.scroll(3000.0);
    page.set("names", names(&["a", "b"]));
    page.scroll(0.0);
    assert_eq!(page.seen.told.get(), 1);
    page.scroll(3000.0);
    page.set("names", names(&["a"]));
    page.scroll(0.0);
    assert_eq!(page.seen.told.get(), 2);
    page.set("names", names(&["a", "b"]));
    page.set("names", names(&["a"]));
    assert_eq!(page.seen.told.get(), 3);
}

#[test]
fn one_changed_row_of_a_list_in_state_works_out_only_the_keys_near_it() {
    let rows = in_state(ROWS);
    let (mut page, _) = showing("", "List { for r in rows key asked(r.id) { Text(r.title) } }", rows.clone());
    assert_eq!(page.set("rows", changed_at(&rows, |id| id == 5)).calls, 1);
    let mut moved = rows.as_list().unwrap().to_vec();
    let last = moved.pop().unwrap();
    moved.insert(3, last);
    moved.remove(20);
    moved.insert(30, row(ROWS, None));
    let Done { calls, prepared, .. } = page.set("rows", Value::list(moved));
    assert!(calls <= 2 + prepared && prepared <= 3, "{calls} keys worked out, {prepared} rows prepared");
}

fn shown_rows(page: &Page) -> Vec<(Value, u64, Vec<Value>)> {
    let items = page.view.items();
    let mut rows = Vec::new();
    let mut stack = vec![items.root()];
    while let Some(item) = stack.pop() {
        if items.is_row(item) {
            let inside = items.children(item).iter().flat_map(|&child| items.values(child).to_vec()).collect();
            rows.push((items.key(item).clone(), items.id(item), inside));
        }
        stack.extend(items.children(item).iter().rev());
    }
    rows
}

#[test]
fn a_list_in_state_that_changes_keeps_the_rows_whose_keys_stay_and_shows_what_a_new_page_shows() {
    let mut random = Random(asked_for("LOOM_KEYED_SEED", 0x9e37_79b9_7f4a_7c15));
    for round in 0..asked_for("LOOM_KEYED_ROUNDS", 60) {
        let key = random.one_of(&[
            "r.id",
            "r.id + n",
            "\"\\(at):\\(r.id)\"",
            "r.id * 10 + m",
            "r.title",
            "keyed(r, n)",
            "asked(r.id)",
        ]);
        let source = format!(
            "func keyed(r: Row, n: int) -> int {{ return r.id - n }}
component Main {{ state rows: [Row] = [] state n = 0 state other = 0 let m = n % 3 VStack {{ Text(\"\\(other)\")
List {{ for r, at in rows key {key} {{ Text(\"\\(r.title) \\(at) \\(m) \\(other)\").frame(height: 20) }} }}.grow() }}.fillHeight() }}"
        );
        let document = converted(&source);
        let mut next = 200;
        let mut rows: Vec<Value> = (0..next).map(|id| row(id, None)).collect();
        let mut page = Page::open(document, &[("rows", Value::list(rows.clone()))]);
        for step in 0..10 {
            let before = shown_rows(&page);
            let is_scrolled = random.below(3) == 0;
            let mut keeps_keys = true;
            let len = rows.len() as u64;
            match random.below(6) {
                0 => {
                    keeps_keys = false;
                    page.set("n", Value::Int(random.below(4) as i64));
                }
                1 => drop(page.set("other", Value::Int(step))),
                _ if is_scrolled => drop(page.scroll(random.below(20 * len) as f64)),
                what => {
                    for _ in 0..1 + random.below(3) {
                        let at = random.below(rows.len() as u64) as usize;
                        match (what, random.below(3)) {
                            (2, _) => drop(rows.remove(at)),
                            (3, _) => rows.insert(at, row(next, None)),
                            (4, 0) => {
                                rows[at] = rows[at]
                                    .as_record()
                                    .map(|r| row(r.get("id").unwrap().as_int().unwrap() as u64, None))
                                    .unwrap()
                            }
                            (4, _) => rows[at] = row(next, None),
                            _ => {
                                let moved = rows.remove(at);
                                rows.insert(random.below(rows.len() as u64 + 1) as usize, moved);
                            }
                        }
                        next += 1;
                    }
                    page.set("rows", Value::list(rows.clone()));
                }
            }
            let after = shown_rows(&page);
            let told = format!("round {round}, step {step}\n{source}");
            let is_inside = |rows: &[(Value, u64, Vec<Value>)], at: usize| (8..rows.len().max(8) - 8).contains(&at);
            for (at, (key, id, _)) in after.iter().enumerate() {
                let was = before.iter().position(|row| row.0 == *key).filter(|&was| is_inside(&before, was));
                let is_same =
                    was.filter(|_| keeps_keys && is_inside(&after, at)).is_none_or(|was| before[was].1 == *id);
                assert!(is_same, "{key:?} is another row, {told}");
                assert!(before.iter().all(|row| row.1 != *id || row.0 == *key), "{key:?} was another row, {told}");
            }
            let new = page.view.build_items();
            let kept = page.view.items();
            let mut stack = vec![(new.root(), kept.root())];
            while let Some((a, b)) = stack.pop() {
                assert_eq!((new.key(a), new.values(a)), (kept.key(b), kept.values(b)), "{told}");
                assert_eq!(new.children(a).len(), kept.children(b).len(), "{told}");
                stack.extend(new.children(a).iter().copied().zip(kept.children(b).iter().copied()));
            }
        }
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }

    fn one_of<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len() as u64) as usize]
    }
}

const ROW_BODIES: [&str; 7] = [
    "Text(r.title).frame(height: 20)",
    "Text(r.title).padding(4)",
    "HStack { Text(r.title) Spacer() Text(\"b\") }",
    "if r.id % 2 == 0 { Text(r.title) } else { Rectangle().frame(height: 30) }",
    "Text(r.title).sticky()",
    "let t = r.title + \"x\" Text(\"\\(t)\\(t)\")",
    "Text(r.title) Text(\"two\")",
];

const INSIDE: [&str; 8] = [
    "@",
    "@",
    "@",
    "if n == 0 { @ }",
    "Group { @ }",
    "let m = n + 1 Text(\"\\(m)\\(m)\") @",
    "for a in [1] { @ }",
    "Text(\"above\") @ Text(\"below\")",
];

const LISTS: [&str; 8] = [
    "List { @ }",
    "List(spacing: 4) { @ }",
    "List(columns: 3) { @ }",
    "List(columns: .fit(90)) { @ }",
    "List(anchor: .end) { @ }",
    "List(.horizontal) { @ }",
    "Pager($page) { @ }.frame(height: 90)",
    "List { @ }.padding(8)",
];

const AROUND: [&str; 17] = [
    "@",
    "@.grow()",
    "VStack { Text(\"a\") @ }",
    "VStack { Text(\"a\") @.grow() }",
    "VStack { @ }.fillHeight()",
    "HStack { Text(\"a\") @ }",
    "HStack { Text(\"a\") @.grow() }",
    "ZStack { Text(\"a\") @ }",
    "ScrollView { Text(\"a\") @ }",
    "@.frame(height: 100)",
    "@.frame(maxHeight: 200)",
    "if n == 0 { @ }",
    "Group { @ }",
    "@.fillHeight()",
    "ScrollView(.horizontal) { @ }",
    "List { @ }",
    "@.hidden()",
];

const REFUSED: [&str; 8] = [
    "what scrolls",
    "is set twice",
    "Expected a view, and found `.`",
    "A Pager with these pages",
    "`anchor:` goes on the ",
    ".frame beside .fillHeight",
    ".fillHeight beside .frame",
    "doesn't go on `Group`",
];

fn put(outer: &str, inner: &str) -> String {
    outer.replace('@', inner)
}

fn asked_for(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |n| n.parse().unwrap())
}

#[test]
fn a_random_page_with_a_list_builds_about_what_it_shows() {
    const MANY: u64 = 400;
    let rounds = asked_for("LOOM_WASTED_ROUNDS", 150);
    let mut random = Random(asked_for("LOOM_WASTED_SEED", 0x9e37_79b9_7f4a_7c15));
    let mut looked_at = 0;
    for _ in 0..rounds {
        let rows = put("for r in rows key r.id { @ }", random.one_of(&ROW_BODIES));
        let (list, inside) = (random.one_of(&LISTS), random.one_of(&INSIDE));
        let (near, far) = (random.one_of(&AROUND), random.one_of(&AROUND));
        let tree = put(far, &put(near, &put(list, &put(inside, &rows))));
        let is_long = random.below(2) == 0;
        let is_pager = list.starts_with("Pager");
        let has_pages_of_many = rows.contains("two") || inside.contains("for a in");
        if is_pager && has_pages_of_many {
            continue;
        }
        let source = format!(
            "// converted\n{TYPES}component Main {{ state rows: [Row] = [] state n = 0 state page = 0 {tree} }}"
        );
        let options = next::Options { component: Some("Main"), ..next::Options::default() };
        let compiled = match next::compile(&source, &options) {
            Ok(compiled) => compiled,
            Err(why) if REFUSED.iter().any(|told| why.message.contains(told)) => continue,
            Err(why) => panic!("{why}\n{tree}"),
        };
        let mut page = Page::open(compiled.document, &[]);
        let all = in_state(3000);
        let opened = page.set("rows", if is_long { long(3000) } else { all.clone() });
        let longest = page.longest_scroll(list.contains("horizontal"));
        assert!(longest <= 300.0, "it is {longest} long\n{tree}");
        looked_at += 1;
        assert!(opened.prepared <= MANY && opened.read <= MANY, "opened: {opened:?}\n{tree}");
        if page.scrolls() {
            let scrolled = page.scroll(900.0);
            assert!(scrolled.prepared <= MANY && scrolled.read <= MANY, "scrolled: {scrolled:?}\n{tree}");
        }
        let changed = if is_long {
            page.during(|page| page.view.rows_changed(LIST, &[(50, 1, 1), (2000, 0, 5)]).unwrap())
        } else {
            page.set("rows", changed_at(&all, |id| id == 50 || id == 2000))
        };
        assert!(changed.prepared <= MANY && changed.read <= MANY, "changed: {changed:?}\n{tree}");
        assert_eq!(page.idle(), NOTHING, "{tree}");
    }
    assert!(looked_at >= rounds / 4, "only {looked_at} pages of {rounds} compile");
}

#[test]
fn an_update_with_nothing_to_do_allocates_nothing_in_what_scrolls_sideways() {
    let tree = "List(.horizontal) { for r in rows key r.id { Text(r.title) } }";
    let list = showing("", tree, in_state(3000)).0.idle().allocations;
    let source = "component Main { ScrollView(.horizontal) { Text(\"wide\").frame(width: 900) } }";
    let view = Page::open(converted(source), &[]).idle().allocations;
    assert_eq!((list, view), (0, 0));
}

#[test]
fn a_hidden_page_that_changes_does_no_more_than_a_shown_one() {
    let tree = |hidden: &str| {
        let texts: String = (0..8).map(|k| format!("Text(\"\\(n + {k})\") ")).collect();
        format!("VStack {{ {texts} }}.hidden({hidden})")
    };
    let described = |hidden: &str| {
        let (mut page, _) = showing("state n = 1", &tree(hidden), in_state(1));
        page.set("n", Value::Int(2));
        let before = page.view.work().described;
        page.set("n", Value::Int(3));
        page.view.work().described - before
    };
    assert_eq!((described("n > 0"), described("n < 0")), (8, 8));
}

#[test]
fn an_update_with_nothing_to_do_allocates_nothing_in_a_hidden_page() {
    let tree = "List { for r in rows key r.id { Text(r.title) } }.hidden(n == 1)";
    let (mut page, _) = showing("state n = 0", tree, in_state(ROWS));
    page.set("n", Value::Int(1));
    page.idle();
    assert_eq!(page.idle(), NOTHING);
}
