use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::next;
use loom_page::drawing::{Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::look::Theme;
use loom_page::view::{Event, Logic, View};
use loom_page::{NodeKind, Value};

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

const STATES: &str = "state few = 5 state many = 5000 state tall = 80 state shows = true";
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
            if x >= around.width || y >= around.height {
                seen.push(None);
                continue;
            }
            let depth = around.depth + 1;
            let has_an_estimated_length = matches!(kind, NodeKind::List | NodeKind::Hlist);
            let size = if has_an_estimated_length { (0.0, 0.0) } else { (f.width, f.height) };
            writeln!(out, "{depth} {kind:?} {} {} {size:?}", f.x, f.y).unwrap();
            seen.push(Some(match kind {
                NodeKind::Scroll => Seen { depth, x: 0.0, y: 0.0, width: ENDLESS, height: f.height },
                NodeKind::Hscroll => Seen { depth, x: 0.0, y: 0.0, width: f.width, height: ENDLESS },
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
    assert_eq!((page.scrolls(), page.heights(NodeKind::Vstack)), (vec![2000.0], vec![2040.0]));
    for (largest, height) in [(600.0, 600.0), (700.0, 700.0), (0.0, 2000.0), (ENDLESS, 2000.0), (250.0, 250.0)] {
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
    assert_eq!(page.scrolls(), [90.0]);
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
const AROUND: [&str; 13] = [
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
];
const SIZES: [&str; 15] = [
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
    let mut looked_at = 0;
    for seed in first..first + rounds {
        let mut random = Random::of(seed);
        let tree = tree(&mut random, 3);
        if !compiles(&tree) {
            continue;
        }
        looked_at += 1;
        let most = MOST_BUILT * tree.matches("List").count().max(6) as u64;
        let mut states = [("few", 5), ("many", 5000), ("tall", 80)].map(|(name, n)| (name, Value::Int(n))).to_vec();
        states.push(("shows", Value::Bool(true)));
        let (mut width, mut height) = (300.0, 300.0);
        let mut page = Page::with(&tree, &states, width, height);
        for step in 0..6 {
            if pictures.is_some() {
                writeln!(written, "== {seed} {step} {tree}\n{}", page.picture()).unwrap();
            } else {
                let new = Page::with(&tree, &states, width, height);
                let shows_what_it_measured = new.widths(NodeKind::Fits).iter().all(|&fits| fits <= width);
                let differs = first_difference(&page.picture(), &new.picture()).filter(|_| shows_what_it_measured);
                assert_eq!(differs, None, "seed {seed}, step {step}, {states:?}, {width} {height}\n{tree}");
                assert!(new.view.work().rows <= most, "seed {seed}: {} rows\n{tree}", new.view.work().rows);
            }
            let value = match random.below(6) {
                0 => {
                    width = [200.0, 300.0, 420.0][random.below(3)];
                    height = [150.0, 300.0, 640.0, ENDLESS][random.below(4)];
                    page.resize(width, height);
                    continue;
                }
                1 => ("tall", Value::Int([0, 40, 200, 900][random.below(4)])),
                2 => ("shows", Value::Bool(random.below(2) == 0)),
                3 => ("many", Value::Int([2, 5000][random.below(2)])),
                _ => ("few", Value::Int([0, 1, 9, 60][random.below(4)])),
            };
            page.set(value.0, value.1.clone());
            *states.iter_mut().find(|(name, _)| *name == value.0).unwrap() = value.clone();
        }
    }
    println!("{looked_at} pages of {rounds}");
    if let Some(path) = pictures {
        std::fs::write(path, written).unwrap();
    }
    assert!(looked_at >= rounds / 3, "only {looked_at} pages of {rounds} compile");
}
