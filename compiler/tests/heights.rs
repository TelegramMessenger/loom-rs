use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::next;
use loom_page::drawing::{Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::look::Theme;
use loom_page::view::{Event, Logic, View};
use loom_page::{NodeKind, PropKey, Value};

struct App;

impl Host for App {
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

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, text: &Text, _: f64) -> TextSize {
        let width = 8.0 * text.runs.iter().map(|run| run.text.len()).sum::<usize>() as f64;
        TextSize { width, height: 20.0, baseline: 16.0, last_baseline: 16.0, lines: 1 }
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }
}

const STATES: &str = "state few = 5 state many = 5000 state tall = 80 state shows = true state at = 0";
const ENDLESS: f64 = f64::INFINITY;

struct Page {
    view: View,
    now: f64,
}

impl Page {
    fn of(tree: &str, width: f64, height: f64) -> Page {
        Page::with(tree, &[], width, height)
    }

    fn with(tree: &str, states: &[(&str, Value)], width: f64, height: f64) -> Page {
        let source = format!("// converted\ncomponent Main {{ {STATES} {tree} }}");
        let options = next::Options { component: Some("Main"), ..next::Options::default() };
        let document = next::compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
        let mut theme = Theme::default();
        theme.colors.insert("text".into(), 0xff00_0000);
        let logic = Arc::new(Logic::prepare(&document));
        let mut page = Page { view: View::drawn(logic, document, Box::new(App), theme), now: 1.0 };
        for (name, value) in states {
            page.view.give(page.view.slot(name).unwrap(), value.clone());
        }
        page.resize(width, height);
        page
    }

    fn within(tree: &str, states: &[(&str, Value)], width: f64, largest: f64) -> Page {
        let mut page = Page::with(tree, states, width, ENDLESS);
        page.view.set_largest(0.0, largest);
        page.settle();
        page
    }

    fn whole(&self) -> f64 {
        self.view.layout().unwrap().frame(self.view.items().root()).height
    }

    fn resize(&mut self, width: f64, height: f64) {
        self.view.resize(width, height, 1.0);
        self.settle();
    }

    fn set(&mut self, name: &str, value: Value) {
        self.view.give(self.view.slot(name).unwrap(), value);
        self.settle();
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

    fn items(&self, kind: NodeKind) -> Vec<u32> {
        let (items, nodes) = (self.view.items(), &self.view.document().nodes);
        let entries = self.view.drawing().unwrap().entries().iter();
        entries.map(|e| e.item).filter(|&item| nodes[items.node(item) as usize].kind == kind).collect()
    }

    fn heights(&self, kind: NodeKind) -> Vec<f64> {
        let layout = self.view.layout().unwrap();
        self.items(kind).into_iter().map(|item| layout.frame(item).height).collect()
    }

    fn widths(&self, kind: NodeKind) -> Vec<f64> {
        let layout = self.view.layout().unwrap();
        self.items(kind).into_iter().map(|item| layout.frame(item).width).collect()
    }

    fn scrolls(&self) -> Vec<f64> {
        self.heights(NodeKind::Scroll)
    }

    fn picture(&self) -> String {
        let (layout, items) = (self.view.layout().unwrap(), self.view.items());
        let entries = self.view.drawing().unwrap().entries();
        let mut seen: Vec<Option<Seen>> = Vec::with_capacity(entries.len());
        let mut out = String::new();
        for entry in entries {
            let kind = self.view.document().nodes[items.node(entry.item) as usize].kind;
            let f = layout.frame(entry.item);
            let around = match seen.get(entry.parent as usize) {
                Some(None) => {
                    seen.push(None);
                    continue;
                }
                Some(Some(around)) => *around,
                None => Seen { depth: 0, x: 0.0, y: 0.0, width: ENDLESS, height: ENDLESS },
            };
            let (x, y) = (around.x + f.x, around.y + f.y);
            let nodes = &self.view.document().nodes;
            let is_page = entries
                .get(entry.parent as usize)
                .is_some_and(|parent| nodes[items.node(parent.item) as usize].prop(PropKey::Pager).is_some());
            let padding = (around.width - f.width) / 2.0;
            let is_beside = is_page && (x - padding).abs() >= f.width / 2.0;
            let has_gone_by = is_beside || around.width != ENDLESS && (f.width == 0.0 || x + f.width <= 0.0);
            if x >= around.width || y >= around.height || has_gone_by {
                seen.push(None);
                continue;
            }
            let depth = around.depth + 1;
            let has_an_estimated_length = matches!(kind, NodeKind::List | NodeKind::Hlist);
            let size = if has_an_estimated_length { (0.0, 0.0) } else { (f.width, f.height) };
            writeln!(out, "{depth} {kind:?} {} {} {size:?}", f.x, f.y).unwrap();
            seen.push(Some(match kind {
                NodeKind::Scroll => Seen { depth, x: 0.0, y: 0.0, width: ENDLESS, height: f.height },
                NodeKind::Hscroll => {
                    let at = layout.position(entry.item).unwrap_or(0.0);
                    Seen { depth, x: -at, y: 0.0, width: f.width, height: ENDLESS }
                }
                _ => Seen { depth, x, y, ..around },
            }));
        }
        out
    }
}

#[derive(Clone, Copy)]
struct Seen {
    depth: usize,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

const FEW: &str = "List { for i in range(few) key i { Text(\"\\(i)\") } }";
const MANY: &str = "List { for i in range(many) key i { Text(\"\\(i)\") } }";
const SCROLLED: &str = "ScrollView { Rectangle().frame(width: 40, height: 500) }";
const MOST_BUILT: u64 = 300;

#[test]
fn what_scrolls_shares_the_height_that_the_others_leave() {
    for (inside, heights) in [
        (format!("{FEW} {MANY}"), vec![100.0, 200.0]),
        (format!("{MANY} {FEW}"), vec![200.0, 100.0]),
        (format!("{MANY} {MANY}"), vec![150.0, 150.0]),
        (format!("{FEW} {FEW}"), vec![100.0, 100.0]),
        (format!("{SCROLLED} {FEW} {MANY}"), vec![100.0, 100.0, 100.0]),
        (format!("Text(\"a\") {SCROLLED} Text(\"b\")"), vec![260.0]),
        (format!("Text(\"a\") {FEW} Text(\"b\")"), vec![100.0]),
        (format!("Rectangle().frame(height: 290) {MANY}"), vec![10.0]),
        (format!("Rectangle().frame(height: 400) {MANY}"), vec![0.0]),
        (format!("Rectangle().frame(height: 100) {MANY}.padding(10)"), vec![200.0]),
        (format!("{MANY}.margin(10) Text(\"b\")"), vec![260.0]),
        (format!("{MANY}.frame(height: 90) {MANY}"), vec![90.0, 210.0]),
        (format!("{MANY}.frame(maxHeight: 90) {MANY}"), vec![90.0, 210.0]),
        (format!("{MANY}.frame(height: 50%) {MANY}"), vec![150.0, 150.0]),
        (format!("Rectangle().frame(height: 250) {MANY}.frame(maxHeight: 200) Text(\"b\")"), vec![30.0]),
        (format!("Rectangle().frame(height: 250) VStack {{ {MANY} }}.frame(maxHeight: 200) Text(\"b\")"), vec![30.0]),
        (format!("{MANY}.priority(1) {MANY}.priority(1) {MANY}"), vec![150.0, 150.0, 0.0]),
        (format!("{MANY}.priority(1) {FEW}.priority(2) {MANY}.priority(1)"), vec![100.0, 100.0, 100.0]),
        (format!("{MANY} {FEW}.priority(1) {MANY}"), vec![100.0, 100.0, 100.0]),
        (format!("{MANY} {MANY}.priority(1)"), vec![0.0, 300.0]),
        (format!("Text(\"a\") VStack {{ Text(\"b\") {MANY} }}"), vec![260.0]),
        (format!("Text(\"a\") HStack {{ Text(\"b\") {MANY} }}"), vec![280.0]),
        (format!("Text(\"a\") ZStack {{ Text(\"b\") {MANY} }}"), vec![280.0]),
        (format!("Text(\"a\") ViewThatFits {{ {MANY} }}"), vec![280.0]),
        (format!("Text(\"a\") ScrollView(.horizontal) {{ HStack {{ {MANY} {MANY} }} }}"), vec![280.0, 280.0]),
    ] {
        let page = Page::of(&format!("VStack {{ {inside} }}"), 300.0, 300.0);
        assert_eq!(page.scrolls(), heights, "{inside}\n{}", page.picture());
        assert!(page.view.work().rows <= 2 * MOST_BUILT, "{} rows of\n{inside}", page.view.work().rows);
    }
}

#[test]
fn lists_share_an_odd_height_in_their_order_and_not_by_how_high_they_seem() {
    let list = |n: &str, height: u32| {
        format!("List {{ for i in range({n}) key i {{ Rectangle().frame(height: {height}) }} }}")
    };
    for priority in ["", ".priority(1)"] {
        let tree = format!("VStack {{ {}{priority} {}{priority} {MANY} }}", list("many", 9), list("tall", 70));
        let tree = if priority.is_empty() { tree.replace(MANY, "") } else { tree };
        let shared = |page: &Page| page.scrolls()[..2].to_vec();
        let mut page = Page::of(&tree, 300.0, 301.0);
        assert_eq!(shared(&page), [150.0, 151.0], "{tree}");
        for (many, tall) in [(20, 4), (30, 3), (5000, 3), (20, 5000)] {
            page.set("many", Value::Int(many));
            page.set("tall", Value::Int(tall));
            assert_eq!(shared(&page), [150.0, 151.0], "{many} {tall} {tree}");
        }
    }
}

#[test]
fn a_view_that_grows_gets_what_a_list_beside_it_leaves() {
    for (list, height) in [(FEW, 200.0), (MANY, 0.0)] {
        let page = Page::of(&format!("VStack {{ {list} Rectangle().grow() }}"), 300.0, 300.0);
        assert_eq!(page.heights(NodeKind::Rect), [height], "{list}");
    }
}

#[test]
fn a_list_in_a_box_higher_than_the_page_takes_the_room_of_the_box() {
    let tree = |inside: &str| format!("ScrollView {{ VStack {{ {inside} Text(\"b\") }}.frame(height: tall) }}");
    let mut page = Page::of(&tree(SCROLLED), 300.0, 300.0);
    assert_eq!(page.scrolls(), [300.0, 60.0]);
    for (tall, height) in [(1000, 500.0), (400, 380.0), (1200, 500.0), (90, 70.0)] {
        page.set("tall", Value::Int(tall));
        assert_eq!(page.scrolls(), [300.0, height], "in {tall}");
    }
}

#[test]
fn a_list_in_the_cell_of_a_grid_or_a_wrap_is_at_most_as_high_as_the_page() {
    for around in ["Grid(columns: 2) { @ }", "Wrap { @ }", "Group { Wrap { VStack { @ } } }"] {
        for (list, height) in [(FEW, 100.0), (MANY, 300.0)] {
            let mut page = Page::of(&around.replace('@', list), 300.0, 300.0);
            assert_eq!(page.scrolls(), [height], "{list} in {around}");
            assert!(page.view.work().rows <= MOST_BUILT, "{} rows", page.view.work().rows);
            for room in [90.0, 700.0] {
                page.resize(300.0, room);
                let height = if list == FEW { room.min(100.0) } else { room };
                assert_eq!(page.scrolls(), [height], "{list} in {around} in {room}");
            }
        }
    }
}

#[test]
fn a_list_that_gets_rows_grows_until_the_room_ends() {
    let mut page = Page::of(&format!("VStack {{ Text(\"a\") VStack {{ {FEW} }} Text(\"b\") }}"), 300.0, 300.0);
    for (rows, height) in [(5, 100.0), (13, 260.0), (14, 260.0), (5000, 260.0), (0, 0.0), (3, 60.0)] {
        page.set("few", Value::Int(rows));
        assert_eq!(page.scrolls(), [height], "{rows} rows");
        let y = page.items(NodeKind::Text).last().map(|&item| page.view.layout().unwrap().frame(item).y);
        assert_eq!(y, Some(20.0 + height), "{rows} rows");
    }
}

#[test]
fn a_list_in_a_page_without_a_height_is_at_most_as_high_as_the_app_says() {
    let mut page = Page::of(&format!("VStack {{ Text(\"a\") {MANY} Text(\"b\") }}"), 300.0, ENDLESS);
    assert_eq!((page.scrolls(), page.heights(NodeKind::Vstack)), (vec![1960.0], vec![2000.0]));
    for (largest, height) in [(600.0, 560.0), (700.0, 660.0), (0.0, 1960.0), (ENDLESS, 1960.0), (250.0, 210.0)] {
        let rows = page.view.work().rows;
        assert_eq!(page.view.set_largest(900.0, largest), largest != ENDLESS, "{largest}");
        page.settle();
        assert_eq!((page.scrolls(), page.heights(NodeKind::Vstack)), (vec![height], vec![height + 40.0]));
        assert!(page.view.work().rows - rows <= MOST_BUILT, "{} rows in {largest}", page.view.work().rows - rows);
    }
    page.set("many", Value::Int(4));
    assert_eq!(page.scrolls(), [80.0]);
    page.resize(300.0, 200.0);
    assert!(!page.view.set_largest(900.0, 90.0));
    page.set("many", Value::Int(50));
    assert_eq!(page.scrolls(), [160.0]);
    page.resize(300.0, ENDLESS);
    assert_eq!(page.scrolls(), [50.0]);
}

fn rows(count: &str) -> String {
    format!("List {{ for i in range({count}) key i {{ Rectangle().frame(height: 40) }} }}")
}

#[test]
fn a_page_without_a_height_stays_within_what_the_app_says_where_its_lists_can_get_lower() {
    let (few, many) = (&rows("few"), &rows("many"));
    let box_of = |height: u32| format!("Rectangle().frame(height: {height})");
    let (search, text) = (&box_of(50), &box_of(60));
    for (inside, lists, height) in [
        (format!("{search} {few} {text}"), vec![200.0], 310.0),
        (format!("{search} {many} {text}"), vec![690.0], 800.0),
        (format!("{search} {many}"), vec![750.0], 800.0),
        (format!("{search} {few} {many} {text}"), vec![200.0, 490.0], 800.0),
        (format!("{search} {many} {many} {text}"), vec![345.0, 345.0], 800.0),
        (format!("{search} {many}.priority(1) {many} {text}"), vec![690.0, 0.0], 800.0),
        (format!("{search} VStack {{ {text} {many} }}.padding(10)"), vec![670.0], 800.0),
        (format!("{search} {many}.grow() {text}"), vec![690.0], 800.0),
        (format!("{search} {few} Spacer() {text}"), vec![200.0], 310.0),
        (format!("{search} {many} Spacer() {text}"), vec![690.0], 800.0),
        (format!("{search} {many} {}", box_of(740)), vec![10.0], 800.0),
        (format!("{search} {many} {}", box_of(900)), vec![0.0], 950.0),
        (format!("{search} {many}.frame(minHeight: 100) {}", box_of(900)), vec![100.0], 1050.0),
        (format!("{} {text}", box_of(900)), vec![], 960.0),
        (format!("{search} Grid(columns: 1) {{ {many} }} {text}"), vec![800.0], 910.0),
        (format!("{search} Wrap {{ {many} }} {text}"), vec![800.0], 910.0),
        (format!("{search} ScrollView {{ {many} }} {text}"), vec![690.0], 800.0),
    ] {
        let page = Page::within(&format!("VStack {{ {inside} }}"), &[], 300.0, 800.0);
        assert_eq!((page.scrolls(), page.whole()), (lists, height), "{inside}\n{}", page.picture());
        assert!(page.view.work().rows <= 2 * MOST_BUILT, "{} rows of\n{inside}", page.view.work().rows);
    }
}

#[test]
fn a_page_without_a_height_goes_past_what_the_app_says_and_back_without_a_jump() {
    let tree = format!("VStack {{ Rectangle().frame(height: 50) {} Rectangle().frame(height: 60) }}", rows("few"));
    let mut page = Page::within(&tree, &[], 300.0, 800.0);
    for count in [5, 17, 18, 100, 50_000, 18, 17, 0, 50_000, 3] {
        let before = page.view.work().rows;
        page.set("few", Value::Int(count));
        let list = (count as f64 * 40.0).min(690.0);
        assert_eq!((page.scrolls(), page.whole()), (vec![list], list + 110.0), "{count} rows");
        assert!(page.view.work().rows - before <= MOST_BUILT, "{} rows", page.view.work().rows - before);
    }
}

#[test]
fn the_last_row_of_a_lowered_list_scrolls_into_view() {
    let tree = format!("VStack {{ Rectangle().frame(height: 50) {} Rectangle().frame(height: 60) }}", rows("few"));
    let mut page = Page::within(&tree, &[("few", Value::Int(100))], 300.0, 800.0);
    let list = page.items(NodeKind::Scroll)[0];
    page.view.scrolled(page.view.items().id(list), 3310.0, 3310.0);
    page.settle();
    let layout = page.view.layout().unwrap();
    let ends = page.items(NodeKind::Rect).into_iter().filter(|&row| layout.scroll_around(row).is_some());
    let last = ends.map(|row| layout.from_start(row, list).y + 40.0).fold(0.0, f64::max);
    assert_eq!((last, layout.offset(list), layout.frame(list).height), (4000.0, Some(3310.0), 690.0));
}

#[test]
fn what_counts_from_the_height_of_a_page_without_one_goes_on_evenly_past_what_the_app_says() {
    let list = "List { for i in range(1) key i { Rectangle().frame(height: tall) } }";
    for (inside, kind) in [
        (format!("{list} Rectangle().frame(height: 25%)"), NodeKind::Rect),
        (format!("Rectangle().frame(height: 50) {list} Spacer() Text(\"b\")"), NodeKind::Text),
        (format!("{list} Text(\"b\").grow()"), NodeKind::Text),
        (format!("Text(\"b\") {list}.grow() Rectangle().grow()"), NodeKind::Rect),
        (format!("HStack {{ {list} Text(\"b\").fillHeight() }} Text(\"b\")"), NodeKind::Text),
        (format!("ZStack {{ {list}.padding(9) Text(\"b\").fillHeight() }} Text(\"b\")"), NodeKind::Text),
        (format!("{list} Pager($at) {{ Text(\"b\") }}.grow()"), NodeKind::Hscroll),
        (format!("{list} Pager($at) {{ Text(\"b\") }}"), NodeKind::Hscroll),
        (format!("VStack {{ {list} Text(\"b\") }}.frame(height: 50%)"), NodeKind::Text),
    ] {
        let mut page = Page::within(&format!("VStack {{ {inside} }}"), &[], 300.0, 400.0);
        let mut last = None;
        for tall in (200..600).step_by(2) {
            page.set("tall", Value::Int(tall));
            let now = [page.heights(kind), page.scrolls(), vec![page.whole()]].concat();
            let jumped = |last: &Vec<f64>| last.iter().zip(&now).any(|(a, b)| (a - b).abs() > 3.0);
            assert!(!last.as_ref().is_some_and(jumped), "{last:?} {now:?} at {tall}\n{inside}");
            last = Some(now);
        }
    }
}

#[test]
fn a_reloaded_page_keeps_how_high_the_app_lets_its_lists_get() {
    let tree = format!("VStack {{ Text(\"a\") {MANY} }}");
    let mut page = Page::of(&tree, 300.0, ENDLESS);
    page.view.set_largest(300.0, 250.0);
    page.settle();
    let source = format!("component Main {{ {STATES} {tree} }}");
    let options = next::Options { component: Some("Main"), ..next::Options::default() };
    let document = next::compile(&source, &options).unwrap().document;
    page.view.reload(Arc::new(Logic::prepare(&document)), document, Box::new(App));
    page.settle();
    assert_eq!(page.scrolls(), [230.0]);
}

#[test]
fn another_limit_stops_the_animations_of_the_next_update_where_the_page_has_no_height() {
    let moving = "Rectangle().frame(height: tall).animation(.linear(9), for: .all)";
    for inside in [moving.to_string(), format!("{moving} {MANY}")] {
        for (height, largest, moves) in [(ENDLESS, 0.0, true), (ENDLESS, 500.0, false), (300.0, 500.0, true)] {
            let mut page = Page::of(&format!("VStack {{ {inside} }}"), 300.0, height);
            page.view.give(page.view.slot("tall").unwrap(), Value::Int(120));
            page.view.set_largest(0.0, largest);
            let now = page.now + 1.0;
            page.view.update(now);
            assert_eq!(page.view.animations().moving_until() > now, moves, "{height} {largest} {inside}");
        }
    }
}

#[test]
fn a_horizontal_list_in_a_page_without_a_width_is_at_most_as_wide_as_the_app_says() {
    let tree = MANY.replace("List", "List(.horizontal)");
    let mut page = Page::of(&format!("VStack {{ {tree} }}"), ENDLESS, 100.0);
    let width = |page: &Page| page.widths(NodeKind::Hscroll)[0];
    assert_eq!(width(&page), 2000.0);
    page.view.set_largest(500.0, 500.0);
    page.settle();
    assert_eq!(width(&page), 500.0);
    let [endless, given] = [page, Page::of(&format!("VStack {{ {tree} }}"), 2000.0, 100.0)].map(|p| p.view.work().rows);
    assert!(endless <= given + MOST_BUILT, "{endless} rows, and {given} in a page 2000 wide");
}

#[test]
fn a_list_in_the_choice_that_fits_keeps_to_its_room_when_the_choice_changes_and_comes_back() {
    let wide = "Rectangle().frame(width: 400, height: 50)";
    for (choice, height) in [(MANY.to_string(), 280.0), (format!("VStack {{ Text(\"t\") {MANY} }}"), 260.0)] {
        let mut page = Page::of(&format!("VStack {{ Text(\"a\") ViewThatFits {{ {wide} {choice} }} }}"), 300.0, 300.0);
        assert_eq!(page.scrolls(), [height], "{choice}");
        page.resize(500.0, 300.0);
        page.resize(300.0, 300.0);
        assert_eq!(page.scrolls(), [height], "{choice} again");
        for many in [4000, 2, 4000] {
            page.set("many", Value::Int(many));
        }
        assert_eq!(page.scrolls(), [height], "{choice} with other rows");
    }
}

#[test]
fn an_aspect_limits_what_scrolls_only_where_its_width_is_known() {
    for (inside, low, high) in [
        (format!("Text(\"a\") {MANY}.aspect(1) Text(\"b\")"), 260.0, 560.0),
        (format!("Text(\"a\") VStack {{ {MANY} }}.aspect(1) Text(\"b\")"), 260.0, 560.0),
        (format!("Text(\"a\") {MANY}.frame(width: 200).aspect(2) Text(\"b\")"), 100.0, 100.0),
        (format!("Text(\"a\") {MANY}.fillWidth().aspect(2) Text(\"b\")"), 150.0, 150.0),
        (format!("Text(\"a\") VStack {{ {MANY} }}.fillWidth().aspect(2) Text(\"b\")"), 150.0, 150.0),
    ] {
        let mut page = Page::of(&format!("VStack {{ {inside} }}"), 300.0, 300.0);
        assert_eq!(page.scrolls(), [low], "{inside}");
        page.resize(300.0, 600.0);
        assert_eq!(page.scrolls(), [high], "{inside} in a higher page");
    }
}

#[test]
fn what_an_aspect_gives_a_height_builds_only_what_shows_there() {
    let long = "for i in range(many) key i { Text(\"\\(i)\") }";
    for inside in [format!("List {{ {long} }}"), format!("VStack {{ List {{ {long} }} }}")] {
        for size in [".fillWidth().aspect(2)", ".frame(width: 300).aspect(2)", ".frame(height: 150)"] {
            for around in ["ScrollView", "List", "VStack"] {
                let page = Page::of(&format!("{around} {{ {inside}{size} }}"), 300.0, 300.0);
                assert!(
                    page.view.work().rows <= MOST_BUILT,
                    "{} rows: {around}, {inside}{size}",
                    page.view.work().rows
                );
            }
        }
    }
}

#[test]
fn a_horizontal_list_takes_the_width_that_its_page_gets_and_that_of_a_box_around_it() {
    let list = MANY.replace("List", "List(.horizontal)");
    let width = |page: &Page| page.widths(NodeKind::Hscroll)[0];
    let tree = format!("VStack {{ HStack {{ {list} Text(\"b\") }} }}");
    let mut page = Page::of(&tree, ENDLESS, 100.0);
    for wide in [5000.0, ENDLESS, 900.0] {
        page.resize(wide, 100.0);
        assert_eq!(width(&page), if wide == ENDLESS { 2000.0 } else { wide - 8.0 }, "in {wide}");
    }
    let page = Page::of(&format!("VStack {{ HStack {{ {list} Text(\"b\") }}.frame(width: 3000) }}"), ENDLESS, 100.0);
    assert_eq!(width(&page), 2992.0);
}

struct Random(u64);

impl Random {
    fn of(seed: u64) -> Random {
        let mut random = Random(seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        (0..8).for_each(|_| _ = random.below(2));
        random
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }

    fn one_of<'a>(&mut self, these: &[&'a str]) -> &'a str {
        these[self.below(these.len())]
    }
}

const LEAVES: [&str; 9] = [
    "Text(\"leaf\")",
    "Rectangle().frame(height: tall)",
    "Rectangle().frame(width: 30, height: 30)",
    "Spacer()",
    "if shows { Text(\"shown\") }",
    "Text(\"grows\").grow()",
    "List(.horizontal) { for i in range(few) key i { Text(\"\\(i)\") } }",
    "Rectangle().frame(height: 25%)",
    "Divider()",
];
const SCROLLERS: [&str; 6] = [
    "List { for i in range(few) key i { Text(\"\\(i)\").frame(width: 30) } }",
    "List { for i in range(many) key i { Text(\"\\(i)\").frame(width: 30) } }",
    "List(spacing: 5, columns: 2) { for i in range(few) key i { Text(\"\\(i)\").frame(width: 30) } }",
    "ScrollView { Rectangle().frame(width: 40, height: tall) Text(\"end\") }",
    "ScrollView { Text(\"start\") List { for i in range(few) key i { Text(\"\\(i)\").frame(width: 30) } } }",
    "List { Text(\"head\") if shows { for i in range(few) key i { Text(\"\\(i)\").frame(width: 30, height: 20) } } }",
];
const AROUND: [&str; 17] = [
    "VStack { @ }",
    "VStack { @ }",
    "VStack(spacing: 7) { @ }",
    "HStack { @ }",
    "ZStack { @ }",
    "Group { @ }",
    "ViewThatFits { VStack { @ } }",
    "ViewThatFits { Rectangle().frame(width: 310, height: 40) VStack { @ } }",
    "Grid(columns: 2) { @ }",
    "Wrap { @ }",
    "if shows { VStack { @ } }",
    "Button { VStack { @ } }",
    "VStack(alignment: .center) { @ }.justify(.spaceBetween)",
    "Pager($at) { @ }",
    "Pager($at) { VStack { @ } Text(\"b\") }",
    "Pager($at) { for i in range(few) key i { VStack { Text(\"\\(i)\") @ } } }",
    "Pager($at) { for i in range(many) key i { VStack { Rectangle().frame(height: i % 4 * 30) @ } } }",
];
const SIZES: [&str; 16] = [
    "",
    "",
    "",
    "",
    "",
    ".padding(6)",
    ".margin(5)",
    ".grow()",
    ".fillHeight()",
    ".frame(height: 120)",
    ".frame(maxHeight: 150)",
    ".frame(minHeight: tall)",
    ".aspect(2)",
    ".fillWidth().aspect(1)",
    ".priority(1)",
    ".frame(width: 90).aspect(1.5)",
];

fn tree(random: &mut Random, depth: usize) -> String {
    let kind = random.below(10);
    if depth == 0 || kind < 2 {
        let leaves: &[&str] = if random.below(5) < 3 { &SCROLLERS } else { &LEAVES };
        let leaf = random.one_of(leaves);
        let sized = !leaf.starts_with("if") && !leaf.starts_with("Spacer") && !leaf.starts_with("Divider");
        return format!("{leaf}{}", if sized { random.one_of(&SIZES) } else { "" });
    }
    let inside: Vec<String> = (0..1 + random.below(3)).map(|_| tree(random, depth - 1)).collect();
    let around = random.one_of(&AROUND);
    let sized = !around.starts_with("if") && !around.starts_with("Group");
    let size = if sized { random.one_of(&SIZES) } else { "" };
    format!("{}{size}", around.replace('@', &inside.join(" ")))
}

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |n| n.parse().unwrap())
}

fn compiles(tree: &str) -> bool {
    let source = format!("// converted\ncomponent Main {{ {STATES} {tree} }}");
    next::compile(&source, &next::Options { component: Some("Main"), ..next::Options::default() }).is_ok()
}

fn first_difference(changed: &str, new: &str) -> Option<String> {
    let (mut changed, mut new) = (changed.lines(), new.lines());
    (0..).find_map(|at| match (changed.next(), new.next()) {
        (None, None) => Some(None),
        (a, b) if a != b => Some(Some(format!("line {at}: {a:?}, and in a new page {b:?}"))),
        _ => None,
    })?
}

#[test]
fn a_page_with_lists_that_changes_looks_as_a_new_one_and_builds_only_what_shows() {
    let first = setting("LOOM_HEIGHTS_SEED", 0);
    let rounds = setting("LOOM_HEIGHTS_ROUNDS", 300);
    let pictures = std::env::var("LOOM_HEIGHTS_WRITE").ok();
    let mut written = String::new();
    let (mut looked_at, mut filled) = (0, 0);
    for seed in first..first + rounds {
        let mut random = Random::of(seed);
        let tree = tree(&mut random, 3);
        if !compiles(&tree) {
            continue;
        }
        looked_at += 1;
        let lists = tree.matches("List").count().max(6) as u64;
        let most = MOST_BUILT * lists * 3u64.pow(tree.matches("Pager").count() as u32);
        let mut states = [("few", 5), ("many", 5000), ("tall", 80)].map(|(name, n)| (name, Value::Int(n))).to_vec();
        states.push(("shows", Value::Bool(true)));
        states.push(("at", Value::Int(0)));
        let has_pages = tree.contains("Pager");
        let (mut width, mut height) = (300.0, 300.0);
        let largest = [2000.0, 400.0, 250.0][seed as usize % 3];
        let opened = |states: &[(&str, Value)], width: f64, height: f64| {
            let mut page = Page::with(&tree, states, width, height);
            page.view.set_largest(0.0, largest);
            page.settle();
            page
        };
        let mut page = opened(&states, width, height);
        for step in 0..6 {
            if pictures.is_some() {
                writeln!(written, "== {seed} {step} {tree}\n{}", page.picture()).unwrap();
            } else {
                let new = opened(&states, width, height);
                let shows_what_it_measured = new.widths(NodeKind::Fits).iter().all(|&fits| fits <= width);
                let differs = first_difference(&page.picture(), &new.picture()).filter(|_| shows_what_it_measured);
                assert_eq!(differs, None, "seed {seed}, step {step}, {states:?}, {width} {height}\n{tree}");
                assert!(new.view.work().rows <= most, "seed {seed}: {} rows\n{tree}", new.view.work().rows);
                if height == ENDLESS && new.whole() == largest {
                    let given = opened(&states, width, largest);
                    let differs = first_difference(&new.picture(), &given.picture());
                    assert_eq!(differs, None, "seed {seed}, step {step}, {states:?}, {width} {largest}\n{tree}");
                    filled += 1;
                }
            }
            let value = match random.below(6) {
                0 => {
                    width = [200.0, 300.0, 420.0][random.below(3)];
                    height = [150.0, 300.0, 640.0, ENDLESS][random.below(4)];
                    page.resize(width, height);
                    continue;
                }
                1 => ("tall", Value::Int([0, 40, 200, 900][random.below(4)])),
                2 if has_pages => ("at", Value::Int([0, 1, 3, 40][random.below(4)])),
                2 => ("shows", Value::Bool(random.below(2) == 0)),
                3 => ("many", Value::Int([2, 5000][random.below(2)])),
                _ => ("few", Value::Int([0, 1, 9, 60][random.below(4)])),
            };
            page.set(value.0, value.1.clone());
            *states.iter_mut().find(|(name, _)| *name == value.0).unwrap() = value.clone();
        }
    }
    println!("{looked_at} pages of {rounds}, {filled} times as high as they get");
    if let Some(path) = pictures {
        std::fs::write(path, written).unwrap();
    }
    assert!(looked_at >= rounds / 3, "only {looked_at} pages of {rounds} compile");
}

const PAGES: &str = "for i in range(many) key i { Rectangle().frame(width: 40, height: 40 + i % 5 * 20) }";
const SHOWN_PAGES: u64 = 12;

impl Page {
    fn pager(&self) -> (u32, u64) {
        let nodes = &self.view.document().nodes;
        let is_pager = |item: &u32| nodes[self.view.items().node(*item) as usize].prop(PropKey::Pager).is_some();
        let item = self.items(NodeKind::Hscroll).into_iter().find(is_pager).unwrap();
        (item, self.view.items().id(item))
    }

    fn high(&self) -> f64 {
        self.view.layout().unwrap().frame(self.pager().0).height
    }

    fn wide(&self) -> f64 {
        self.view.layout().unwrap().frame(self.pager().0).width
    }

    fn page_width(&self) -> f64 {
        let (pager, entries) = (self.pager().0, self.view.drawing().unwrap().entries());
        let is_page = |parent: u32| entries.get(parent as usize).is_some_and(|around| around.item == pager);
        let page = entries.iter().find(|entry| is_page(entry.parent)).unwrap();
        self.view.layout().unwrap().frame(page.item).width
    }

    fn highs_of_pages(&self) -> Vec<f64> {
        let (pager, entries) = (self.pager().0, self.view.drawing().unwrap().entries());
        let is_page = |parent: u32| entries.get(parent as usize).is_some_and(|around| around.item == pager);
        let pages = entries.iter().filter(|entry| is_page(entry.parent));
        pages.map(|page| self.view.layout().unwrap().frame(page.item).height).collect()
    }

    fn turn(&mut self, at: f64, rest: f64) -> (u64, u64, u64) {
        let (id, wide) = (self.pager().1, self.page_width());
        let before = self.view.work();
        self.view.scrolled(id, at * wide, rest * wide);
        for _ in 0..16 {
            if !self.view.needs_update() {
                break;
            }
            self.now += 1.0 / 60.0;
            self.view.update(self.now);
        }
        assert!(!self.view.needs_update(), "the page never rests");
        let after = self.view.work();
        (after.rows - before.rows, after.measured - before.measured, after.texts - before.texts)
    }

    fn goes_to(&mut self, page: i64) -> Option<f64> {
        self.view.give(self.view.slot("at").unwrap(), Value::Int(page));
        self.now += 1.0;
        self.view.update(self.now);
        let to = std::iter::from_fn(|| self.view.next_event()).find_map(|event| match event {
            Event::Scroll { to, .. } => Some(to),
            _ => None,
        });
        to.map(|to| to / self.page_width())
    }
}

fn paged(around: &str, pages: &str, width: f64, height: f64) -> Page {
    let tree = around.replace('@', &format!("Pager($at) {{ {pages} }}"));
    Page::with(&tree, &[("many", Value::Int(50_000))], width, height)
}

#[test]
fn a_pager_is_as_high_as_the_page_it_shows() {
    for (around, width, height) in [
        ("VStack { Text(\"a\") @ Text(\"b\") }", 300.0, 300.0),
        ("VStack { Text(\"a\") @ Text(\"b\") }", 300.0, ENDLESS),
        ("ScrollView { VStack { Text(\"a\") @ Text(\"b\") } }", 300.0, 300.0),
        ("ZStack { @ }", 300.0, 300.0),
        ("HStack { VStack { @ }.frame(width: 200) Text(\"b\") }", 300.0, 300.0),
        ("Grid(columns: 2) { @ Text(\"b\") }", 300.0, 300.0),
        ("Wrap { @ Text(\"b\") }", 300.0, 300.0),
        ("@", 300.0, ENDLESS),
    ] {
        let mut page = paged(around, PAGES, width, height);
        assert_eq!(page.high(), 40.0, "{around}\n{}", page.picture());
        for (at, high) in [(3, 100.0), (4, 120.0), (40_000, 40.0), (39_998, 100.0), (0, 40.0)] {
            let before = page.view.work().rows;
            page.set("at", Value::Int(at));
            assert_eq!(page.high(), high, "page {at} of {around}\n{}", page.picture());
            assert!(page.view.work().rows - before <= SHOWN_PAGES, "{} pages", page.view.work().rows - before);
        }
        assert!(page.view.items().len() < 40, "{} items in {around}", page.view.items().len());
    }
}

#[test]
fn a_pager_without_a_width_takes_the_width_that_is_left() {
    for (around, width, wide) in [
        ("HStack { Text(\"abc\") @ Text(\"d\") }", 300.0, 268.0),
        ("HStack { Text(\"abc\") VStack { @ } }", 300.0, 276.0),
        ("HStack { @ }.frame(width: 120)", 300.0, 120.0),
        ("HStack { @ Text(\"d\") }", ENDLESS, 2000.0),
        ("@", ENDLESS, 2000.0),
        ("VStack { @ }.frame(width: 2500)", ENDLESS, 2500.0),
        ("@.frame(width: 120)", ENDLESS, 120.0),
    ] {
        let around = &format!("VStack {{ {around} Text(\"b\") }}");
        let mut page = paged(around, PAGES, width, 300.0);
        for (at, high) in [(0, 40.0), (3, 100.0), (40_000, 40.0)] {
            page.set("at", Value::Int(at));
            assert_eq!((page.wide(), page.high()), (wide, high), "page {at} of {around}\n{}", page.picture());
        }
        assert!(page.view.work().rows <= 3 * SHOWN_PAGES, "{} pages in {around}", page.view.work().rows);
    }
}

#[test]
fn a_pager_that_fills_in_a_page_without_a_height_follows_its_page() {
    let around = "HStack { @.fillHeight() }.frame(minHeight: 50)";
    let mut page = paged(around, PAGES, 300.0, ENDLESS);
    for (at, high) in [(0, 50.0), (4, 120.0), (3, 100.0)] {
        page.set("at", Value::Int(at));
        assert_eq!(page.high(), high, "page {at}\n{}", page.picture());
    }
}

#[test]
fn a_pager_that_fills_builds_the_same_pages() {
    for (around, high) in [
        ("@", 300.0),
        ("VStack { Text(\"a\") @.grow() }", 280.0),
        ("VStack { Text(\"a\") @.fillHeight() }", 280.0),
        ("VStack { Text(\"a\") @.frame(height: 90) }", 90.0),
        ("VStack { Text(\"a\") @.frame(height: 50%) }", 150.0),
        ("VStack { Text(\"a\") @.fillWidth().aspect(2) }", 150.0),
    ] {
        let mut page = paged(around, PAGES, 300.0, 300.0);
        for at in [0, 1, 40_000] {
            page.set("at", Value::Int(at));
            assert_eq!(page.high(), high, "page {at} of {around}\n{}", page.picture());
        }
        assert!(page.view.work().rows <= 3 * SHOWN_PAGES, "{} pages in {around}", page.view.work().rows);
    }
}

#[test]
fn a_pager_is_at_most_as_high_as_the_space_that_is_left() {
    let high = "Rectangle().frame(width: 40, height: 5000) Text(\"b\")";
    for (around, height, most, halfway) in [
        ("VStack { Text(\"a\") @.frame(maxHeight: 90) Text(\"b\") }", 300.0, 90.0, 55.0),
        ("VStack { Text(\"a\") @ Text(\"b\") }", ENDLESS, 1960.0, 1010.0),
        ("ScrollView { VStack { Text(\"a\") @ Text(\"b\") } }", 300.0, 5000.0, 2510.0),
        ("ZStack { @ }", 300.0, 300.0, 160.0),
    ] {
        let mut page = paged(around, high, 300.0, height);
        assert_eq!(page.high(), most, "{around}\n{}", page.picture());
        page.turn(0.5, 1.0);
        assert_eq!(page.high(), halfway, "{around}\n{}", page.picture());
        page.turn(1.0, 1.0);
        assert_eq!(page.high(), 20.0, "{around}\n{}", page.picture());
    }
}

#[test]
fn a_pager_stops_at_the_space_that_is_left_while_it_turns() {
    let high = "Rectangle().frame(width: 40, height: 5000) Text(\"b\")";
    let mut page = paged("VStack { Text(\"a\") @ Text(\"b\") }", high, 300.0, 300.0);
    let highs = [0.0, 0.1, 0.5, 0.9, 1.0].map(|at| {
        page.turn(at, 1.0);
        page.high()
    });
    assert_eq!(highs, [260.0, 260.0, 160.0, 48.0, 20.0]);
}

#[test]
fn a_list_in_a_pager_scrolls_in_the_space_that_is_left() {
    let mut page = paged("VStack { Text(\"a\") @ Text(\"b\") }", &format!("{FEW} {MANY}"), 300.0, 300.0);
    assert_eq!((page.high(), page.scrolls()), (100.0, vec![100.0, 300.0]));
    page.set("at", Value::Int(1));
    assert_eq!((page.high(), page.scrolls()), (260.0, vec![100.0, 260.0]));
    assert!(page.view.work().rows <= 2 * MOST_BUILT, "{} rows", page.view.work().rows);
}

#[test]
fn the_height_of_a_pager_follows_its_turn() {
    let around = "VStack { Text(\"a\") @ Text(\"b\") }";
    let mut page = paged(around, PAGES, 300.0, 300.0);
    let mut seen = |turns: &[(f64, f64)]| {
        let highs = turns.iter().map(|&(at, rest)| {
            page.turn(at, rest);
            page.high()
        });
        highs.collect::<Vec<_>>()
    };
    assert_eq!(seen(&[(0.25, 0.25), (0.5, 0.5), (0.75, 1.0), (1.0, 1.0)]), [45.0, 50.0, 55.0, 60.0]);
    assert_eq!(seen(&[(1.4, 1.4), (1.2, 1.0), (1.0, 1.0)]), [68.0, 64.0, 60.0], "a turn that is given up");
}

#[test]
fn a_turn_over_many_pages_goes_from_the_first_height_to_the_last() {
    let mut page = paged("VStack { Text(\"a\") @ Text(\"b\") }", PAGES, 300.0, 300.0);
    let before = page.view.work().rows;
    let to = page.goes_to(44);
    assert_eq!((to, page.high()), (Some(44.0), 40.0));
    let highs = [11.0, 22.0, 33.0, 43.0, 44.0].map(|at| {
        page.turn(at, 44.0);
        page.high()
    });
    assert_eq!(highs, [60.0, 80.0, 100.0, 118.0, 120.0]);
    let built = page.view.work().rows - before;
    assert!(built <= SHOWN_PAGES + 5 * 3, "{built} pages");
}

#[test]
fn a_turn_that_is_caught_or_sent_elsewhere_goes_on_from_its_height() {
    let mut page = paged("VStack { Text(\"a\") @ Text(\"b\") }", PAGES, 300.0, 300.0);
    page.goes_to(44);
    page.turn(22.5, 44.0);
    assert_eq!(page.high(), 81.0);
    page.turn(22.5, 22.5);
    assert_eq!(page.high(), 81.0);
    page.turn(22.75, 23.0);
    assert_eq!(page.high(), 90.0, "halfway to page 23, which is 100 high");
    page.turn(23.0, 23.0);
    assert_eq!(page.high(), 100.0);
    page.turn(23.5, 24.0);
    assert_eq!(page.high(), 110.0);
    page.goes_to(30);
    page.turn(27.0, 30.0);
    assert_eq!(page.high(), 72.0, "from 110 at page 23.5 to 40 at page 30");
    page.turn(30.0, 30.0);
    assert_eq!(page.high(), 40.0);
}

#[test]
fn a_frame_of_a_turn_lays_out_only_the_pager_and_what_it_moves() {
    let page_of = |height: &str| {
        let texts = "Text(\"one\") Text(\"two\") Text(\"three\")";
        format!("for i in range(many) key i {{ VStack {{ {texts} }}.frame({height}) }}")
    };
    let rest = "VStack { Text(\"a\") Text(\"b\") Text(\"c\") } VStack { Text(\"d\") Text(\"e\") }";
    let around = |sized: &str| format!("VStack {{ HStack {{ Text(\"x\") Text(\"y\") }} @{sized} {rest} }}");
    let cost = |sized: &str, height: &str| {
        let mut page = paged(&around(sized), &page_of(height), 300.0, 600.0);
        page.turn(0.2, 0.2);
        [0.3, 0.4, 0.5].map(|at| page.turn(at, at))
    };
    assert_eq!(cost("", "height: 80 + i % 5 * 20"), [(0, 2, 0); 3]);
    assert_eq!(cost("", "height: 80"), [(0, 0, 0); 3]);
    assert_eq!(cost(".frame(height: 90)", "height: 80 + i % 5 * 20"), [(0, 0, 0); 3]);
}

#[test]
fn a_random_turn_leaves_the_page_as_a_new_one_and_never_jumps() {
    let first = setting("LOOM_TURNED_SEED", 0);
    for seed in first..first + setting("LOOM_TURNED_ROUNDS", 300) {
        let mut random = Random::of(seed);
        let page = random.one_of(&[
            "Rectangle().frame(width: 40, height: 40 + i % 5 * 20)",
            "VStack { Text(\"\\(i)\") Rectangle().frame(height: i % 3 * 150) }",
            "VStack { Rectangle().frame(height: i % 4 * 30) List { for k in range(i % 2 * 100) key k { Text(\"\\(k)\") } } }",
            "Text(\"\\(i)\").fillHeight()",
        ]);
        let size =
            random.one_of(&["", "", "", ".padding(6)", ".frame(maxHeight: 90)", ".fillHeight()", ".frame(height: 70)"]);
        let around = random.one_of(&[
            "VStack { Text(\"a\") @ Text(\"b\") }",
            "VStack { @ List { for k in range(many) key k { Text(\"\\(k)\") } } }",
            "HStack { Text(\"a\") @ }",
            "Grid(columns: 2) { @ Rectangle().frame(height: 80) }",
            "Wrap { Text(\"a\") @ Text(\"b\") }",
            "ZStack { @ }",
            "@",
        ]);
        let around = around.replace('@', &format!("@{size}"));
        let height = [300.0, 300.0, 640.0, ENDLESS][random.below(4)];
        let pages = format!("for i in range(many) key i {{ {page} }}");
        let within = |mut page: Page| {
            page.view.set_largest(0.0, [2000.0, 300.0][seed as usize % 2]);
            page.settle();
            page
        };
        let mut turned = within(paged(&around, &pages, 300.0, height));
        let mut at = 0.0f64;
        let mut told = Vec::new();
        for _ in 0..6 {
            let before = at;
            let to = (at.round() + [-1.0, 1.0, 1.0, 3.0, 30.0][random.below(5)]).clamp(0.0, 49_999.0);
            let is_sent = random.below(2) == 0 && to != at.round();
            if is_sent {
                turned.goes_to(to as i64);
            }
            let (steps, stops) = (4 + random.below(8), random.below(3) == 0);
            let mut high = turned.high();
            for step in 1..=steps {
                at = if step == steps { to } else { before + (to - before) * step as f64 / steps as f64 };
                let (rows, ..) = turned.turn(at, to);
                told.push((at, to, turned.high()));
                assert!(rows <= 400, "seed {seed}: {rows} rows, {told:?}\n{around}\n{page}");
                high = turned.high();
                if stops && step == steps / 2 {
                    break;
                }
            }
            if stops {
                turned.turn(at, at);
                told.push((at, at, turned.high()));
                assert!(
                    at.fract() == 0.0 || (turned.high() - high).abs() <= 1.0,
                    "seed {seed}: {told:?}\n{around}\n{page}"
                );
            }
        }
        let rest = at.round();
        turned.turn(rest, rest);
        turned.settle();
        let new = {
            let tree = around.replace('@', &format!("Pager($at) {{ {pages} }}"));
            within(Page::with(&tree, &[("many", Value::Int(50_000)), ("at", Value::Int(rest as i64))], 300.0, height))
        };
        let differs = first_difference(&turned.picture(), &new.picture());
        assert_eq!(differs, None, "seed {seed}: page {rest} after {told:?}\n{around}\n{page}");
    }
}

#[test]
fn a_turn_back_after_a_caught_one_goes_between_the_two_pages() {
    let pages = "for i in range(many) key i { Rectangle().frame(width: 40, height: i < 20 ? 40 : 200) }";
    let mut page = paged("VStack { Text(\"a\") @ Text(\"b\") }", pages, 300.0, 300.0);
    page.goes_to(44);
    page.turn(21.5, 44.0);
    let caught = page.high();
    page.turn(21.5, 22.0);
    page.turn(22.0, 22.0);
    assert_eq!(page.high(), 200.0);
    page.settle();
    let highs = [21.75, 21.5, 21.25, 21.0].map(|at| {
        page.turn(at, 21.0);
        page.high()
    });
    assert_eq!(highs, [200.0; 4], "both pages are 200 high, caught at {caught}");
}

#[test]
fn a_list_at_its_end_stays_there_while_its_page_turns() {
    let list = "ScrollView { for i in range(30) key i { Text(\"\\(i)\") } }";
    let mut page = paged("VStack { Text(\"a\") @ Text(\"b\") }", &format!("{list} Text(\"c\")"), 300.0, 300.0);
    let item = page.items(NodeKind::Scroll)[0];
    let id = page.view.items().id(item);
    let end = page.view.layout().unwrap().extent(item).unwrap().max;
    page.view.scrolled(id, end, end);
    page.settle();
    let place = |page: &Page| page.view.layout().unwrap().position(item).unwrap();
    let places = [0.1, 0.2, 0.3, 0.1, 0.0].map(|at| {
        page.turn(at, if at == 0.0 { 0.0 } else { at });
        (page.high(), page.scrolls(), place(&page))
    });
    assert_eq!(places.each_ref().map(|p| p.2), [end; 5], "{places:?}");
}

#[test]
fn a_pager_that_fills_a_box_that_begins_to_grow_is_as_a_new_one() {
    let around = "VStack { VStack { Text(\"a\") @.grow() }.grow(shows ? 0 : 1) Text(\"b\") }";
    let pages = "for i in range(many) key i { VStack { Text(\"\\(i)\") Rectangle().frame(width: 40, height: i % 2 * 100) }.justify(.center) }";
    let mut page = paged(around, pages, 300.0, 300.0);
    page.set("shows", Value::Bool(false));
    let tree = around.replace('@', &format!("Pager($at) {{ {pages} }}"));
    let mut new = Page::with(&tree, &[("many", Value::Int(50_000)), ("shows", Value::Bool(false))], 300.0, 300.0);
    assert_eq!(page.high(), new.high());
    page.turn(0.2, 0.2);
    new.turn(0.2, 0.2);
    assert_eq!(first_difference(&page.picture(), &new.picture()), None);
    assert_eq!((page.turn(0.3, 0.3), new.turn(0.3, 0.3)), ((0, 0, 0), (0, 0, 0)));
}

#[test]
fn a_pager_that_fills_a_box_that_begins_to_grow_shows_a_list_as_a_new_one() {
    let around = "VStack { VStack { Text(\"a\") @.grow() }.grow(shows ? 0 : 1) Text(\"b\") }";
    let pages = format!("Text(\"c\") {MANY}");
    let mut page = paged(around, &pages, 300.0, 300.0);
    page.set("shows", Value::Bool(false));
    let tree = around.replace('@', &format!("Pager($at) {{ {pages} }}"));
    let mut new = Page::with(&tree, &[("many", Value::Int(50_000)), ("shows", Value::Bool(false))], 300.0, 300.0);
    page.turn(0.5, 0.5);
    new.turn(0.5, 0.5);
    assert_eq!((page.high(), page.scrolls()), (new.high(), new.scrolls()));
}

#[test]
fn a_pager_with_a_max_height_in_a_scroll_view_turns_between_the_heights_it_has() {
    let high = "Rectangle().frame(width: 40, height: 5000) Text(\"b\")";
    for around in ["VStack { @.frame(maxHeight: 90) }", "ScrollView { VStack { @.frame(maxHeight: 90) } }"] {
        let mut page = paged(around, high, 300.0, 300.0);
        let highs = [0.0, 0.25, 0.5, 0.75, 1.0].map(|at| {
            page.turn(at, 1.0);
            page.high()
        });
        assert_eq!(highs, [90.0, 73.0, 55.0, 38.0, 20.0], "{around}");
    }
}

#[test]
fn a_pager_with_a_max_height_in_a_page_that_gets_lower() {
    let around = "VStack { Text(\"a\") @.frame(maxHeight: 90) }";
    let pages = "Rectangle().frame(width: 40, height: 5000) Text(\"b\")";
    let mut page = paged(around, pages, 300.0, 300.0);
    page.resize(300.0, 60.0);
    let new = paged(around, pages, 300.0, 60.0);
    assert_eq!(page.high(), new.high());
}

#[test]
fn a_pager_in_a_box_that_gets_wider() {
    for size in ["", ".frame(height: 90)"] {
        let around = "VStack { VStack { HStack { Text(\"abc\") @ } }.frame(width: tall) }";
        let tree = around.replace('@', &format!("Pager($at) {{ {PAGES} }}{size}"));
        let states = |tall: i64| [("many", Value::Int(50_000)), ("tall", Value::Int(tall))];
        let mut page = Page::with(&tree, &states(400), 300.0, 300.0);
        page.set("tall", Value::Int(900));
        let new = Page::with(&tree, &states(900), 300.0, 300.0);
        assert_eq!(page.wide(), new.wide(), "{size}");
    }
}

#[test]
fn a_page_that_turns_in_after_a_resize_is_as_high_as_in_a_new_page() {
    let high = format!("{MANY} Text(\"b\")");
    let low = "Text(\"b\") Rectangle().frame(width: 40, height: 160)";
    let beside = "VStack { HStack { Rectangle().frame(width: 10, height: shows ? 120 : 60) @.fillHeight() } }";
    for (around, pages, from, at) in [("VStack { @ Text(\"c\") }", high.as_str(), 90.0, 0.9), (beside, low, 200.0, 0.8)]
    {
        let mut page = paged(around, pages, 300.0, from);
        page.turn(1.0, 1.0);
        page.set("shows", Value::Bool(false));
        page.resize(300.0, 300.0);
        let tree = around.replace('@', &format!("Pager($at) {{ {pages} }}"));
        let states = [("at", Value::Int(1)), ("shows", Value::Bool(false))];
        let mut new = Page::with(&tree, &states, 300.0, 300.0);
        page.turn(at, 0.0);
        new.turn(at, 0.0);
        assert_eq!(page.highs_of_pages(), new.highs_of_pages(), "{around}");
    }
}

#[test]
fn a_pager_of_any_height_gets_as_wide_as_a_page_that_grows() {
    let around = "Button { VStack { Text(\"abc\") @.frame(height: 90) } }.margin(5)";
    let mut page = paged(around, PAGES, 300.0, 300.0);
    page.resize(420.0, 300.0);
    let new = paged(around, PAGES, 420.0, 300.0);
    assert_eq!(first_difference(&page.picture(), &new.picture()), None);
}

#[test]
fn a_caught_turn_is_over_at_a_page_whose_place_is_no_whole_number() {
    let pages = "for i in range(many) key i { Rectangle().frame(width: 40, height: tall) }";
    let mut page = paged("VStack { Text(\"a\") @ Text(\"b\") }", pages, 300.0, 300.0);
    page.view.resize(243.2, 300.0, 1.25);
    page.settle();
    assert!(24.0 * page.page_width() / page.page_width() < 24.0);
    page.goes_to(44);
    for (at, rest) in [(23.5, 44.0), (23.52, 23.52), (24.0, 24.0)] {
        page.turn(at, rest);
    }
    page.set("tall", Value::Int(200));
    page.turn(23.9, 23.9);
    assert_eq!(page.high(), 200.0, "every page is 200 high");
}

#[test]
fn what_a_page_shows_does_not_jump_while_it_turns() {
    let page_of = "for i in range(many) key i { VStack { Text(\"\\(i)\") Rectangle().frame(width: 10, height: 10 + (i + 1) % 2 * 200) }.justify(.center) }";
    let mut wrong = Vec::new();
    for around in [
        "VStack { @.frame(minHeight: 100) }",
        "VStack { HStack { Rectangle().frame(width: 10, height: 100) @.fillHeight() } }",
    ] {
        let mut page = paged(around, page_of, 300.0, 300.0);
        let mut tops = Vec::new();
        for step in 0..=20 {
            let at = f64::from(step) / 20.0;
            page.turn(at, 1.0);
            let texts = page.items(NodeKind::Text);
            let layout = page.view.layout().unwrap();
            let text = texts[1];
            tops.push((at, page.high(), layout.frame(text).y));
        }
        let jumps = tops.windows(2).filter(|pair| (pair[0].2 - pair[1].2).abs() > 15.0);
        wrong.extend(jumps.map(|pair| (around, pair[0], pair[1])));
    }
    assert!(wrong.is_empty(), "(place, height of the Pager, y of the text): {wrong:#?}");
}

#[test]
fn a_turn_over_many_pages_in_a_width_that_is_no_whole_number_ends_at_its_page() {
    for (width, scale, to) in [(333.0, 1.5, 7), (360.8, 1.25, 7), (360.8, 1.25, 14), (356.0, 1.75, 3)] {
        let mut page = paged("VStack { Text(\"a\") @ Text(\"b\") }", PAGES, 300.0, 300.0);
        page.view.resize(width, 300.0, scale);
        page.settle();
        assert_eq!(page.high(), 40.0);
        let sent = page.goes_to(to).unwrap();
        assert!((sent - to as f64).abs() < 1e-9);
        let highs = [0.5, 0.9, 0.99, 1.0].map(|part| {
            page.turn(sent * part, sent);
            page.high()
        });
        let end = 40.0 + (to % 5 * 20) as f64;
        assert!((highs[2] - end).abs() < 3.0, "width {width}, scale {scale}, to page {to}, {end} high: {highs:?}");
    }
}

#[test]
fn a_pager_at_rest_after_a_caught_turn_does_not_jump_when_it_is_touched() {
    let pages = "for i in range(many) key i { Rectangle().frame(width: 40, height: tall) }";
    let mut page = paged("VStack { Text(\"a\") @ Text(\"b\") }", pages, 300.0, 300.0);
    page.goes_to(44);
    page.turn(22.0, 44.0);
    page.turn(22.02, 22.02);
    page.turn(23.0, 23.0);
    page.set("tall", Value::Int(200));
    assert_eq!(page.high(), 200.0);
    page.turn(22.99, 22.99);
    page.turn(22.02, 22.02);
    assert_eq!(page.high(), 200.0, "every page is 200 high");
}

#[test]
fn a_pager_with_the_height_of_its_width_shows_and_costs_the_same_in_an_hstack() {
    let pages = format!("Text(\"c\") {MANY}");
    let mut wrong = Vec::new();
    for around in [
        "VStack { @.fillWidth().aspect(2) }",
        "HStack { VStack { @.fillWidth().aspect(2) } Text(\"b\") }",
        "ViewThatFits { VStack { @.fillWidth().aspect(2) } }",
    ] {
        let mut page = paged(around, &pages, 300.0, 300.0);
        page.turn(0.5, 0.5);
        let cost = page.turn(0.6, 0.6);
        if page.scrolls() != [page.high()] || cost != (0, 0, 0) {
            wrong.push((around, page.high(), page.scrolls(), cost));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_drag_over_a_page_leaves_nothing_behind_for_the_next_one() {
    let pages = "for i in range(many) key i { Rectangle().frame(width: 40, height: tall) }";
    let mut page = paged("VStack { Text(\"a\") @ Text(\"b\") }", pages, 300.0, 300.0);
    for (at, rest) in [(0.5, 0.5), (1.001, 1.001), (1.2, 1.2), (1.1, 1.0), (1.0, 1.0)] {
        page.turn(at, rest);
        while page.view.next_event().is_some() {}
    }
    page.settle();
    page.set("tall", Value::Int(200));
    assert_eq!(page.high(), 200.0);
    page.turn(1.19, 1.19);
    assert_eq!(page.high(), 200.0, "every page is 200 high");
}

#[test]
fn a_pager_in_a_page_with_a_margin_is_as_high_as_a_new_one_after_a_jump() {
    let around = "VStack { @ Text(\"b\") }.margin(5)";
    let pages = "for i in range(few) key i { Rectangle().fillWidth().aspect(1) }";
    let tree = around.replace('@', &format!("Pager($at) {{ {pages} }}"));
    let states = |few: i64| [("few", Value::Int(few)), ("at", Value::Int(0))];
    let mut page = Page::with(&tree, &states(5), 420.0, ENDLESS);
    page.set("at", Value::Int(40));
    page.set("few", Value::Int(60));
    let new = Page::with(&tree, &[("few", Value::Int(60)), ("at", Value::Int(40))], 420.0, ENDLESS);
    assert_eq!(first_difference(&page.picture(), &new.picture()), None);
}
