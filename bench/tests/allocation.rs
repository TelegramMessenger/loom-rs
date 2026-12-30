use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::next;
use loom_page::drawing::{Kind, Look, Text};
use loom_page::host::{Format, Host, NoHost};
use loom_page::layout::TextSize;
use loom_page::look::{Font, FontSpec, NamedFont, Theme};
use loom_page::machine::{Machine, Program};
use loom_page::pointer::{DOWN, LEFT, MOUSE, MOVE, Pointer, UP};
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, LongList, Record, Value};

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

fn compiled(source: &str) -> Document {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

const PAGE: &str = r#"
type Rock { x: number, y: number }
type Place { x: number, y: number, z: number? = nil }

component Page {
    state n = 7
    state x = 2.5
    state on = true
    state rocks = range(12).map(i => Rock(x: i * 8.0, y: i % 4 * 13.0))
    state p = Place(x: 1.5, y: 2)

    VStack(spacing: n * 2) {
        if on && n % 3 == 1 { Spacer() }
        if p.x + p.y > x { Spacer() }
        if n > 5 ? x < 3.0 : on { Spacer() }
        if p.z == nil { Spacer() }
        if x * n > p.x { Spacer() }
        if n < x { Spacer() }
        if x + n >= n * p.y { Spacer() }
        if rocks.count(r => r.x > x) > 3 { Spacer() }
        if rocks.any(r => (p.x - r.x) * (p.x - r.x) + (p.y - r.y) * (p.y - r.y) < 16) { Spacer() }
        if rocks.sum(r => r.y) > 10 { Spacer() }
        if rocks.all(r => r.y >= 0) { Spacer() }
        Rectangle().frame(width: x * 4 + 1, height: (-n).abs())
    }
}
"#;

#[test]
fn numbers_bools_and_null_allocate_nothing() {
    let document = compiled(PAGE);
    let program = Program::prepare(&document.exprs);
    let mut machine = Machine::new(&program);
    let mut slots: Vec<Value> = document.state.iter().map(|s| s.initial.clone()).collect();
    let place = document.state.iter().position(|s| &*s.name == "p").unwrap();
    let without_z = [("x", Value::Double(1.5)), ("y", Value::Int(2))];
    slots[place] = Value::Record(Record::from_pairs(without_z.into_iter().map(|(k, v)| (Rc::from(k), v))));
    let mut checked = 0;
    for index in 0..document.exprs.len() {
        let mut work = 0;
        for _ in 0..2 {
            machine.eval(&program, &document.exprs, index, &slots, &[], &mut work);
        }
        let before = ALLOCATIONS.with(Cell::get);
        let value = machine.eval(&program, &document.exprs, index, &slots, &[], &mut work);
        let allocations = ALLOCATIONS.with(Cell::get) - before;
        if matches!(value, Value::Null | Value::Bool(_) | Value::Int(_) | Value::Double(_)) {
            assert_eq!(allocations, 0, "expression {index} gave {value:?}");
            checked += 1;
        }
    }
    assert!(checked >= 10, "only {checked} expressions gave a number, a bool or null");
}

const LAID_OUT: &str = r#"extern color accent, secondary
extern font headline

type Chat { id: int, name: string, unread: int }

component Page(chats: [Chat] = range(40).map(i => Chat(id: i, name: "Chat \(i)", unread: i % 4))) {
    state selected = 3

    ScrollView {
        List {
            for c in chats key c.id {
                HStack(spacing: 10) {
                    Circle().frame(width: 40, height: 40).background(.accent)
                    VStack(spacing: 2) {
                        Text(c.name).font(.headline).lineLimit(1)
                        Text("Unread: \(c.unread)").foreground(.secondary)
                    }
                    Spacer()
                }
                .padding(8)
                .background(selected == c.id ? .accent : .clear)
                .onTap { selected = c.id }
                .onHover { selected = c.id }
            }
        }
    }
}"#;

fn idle_allocations(page: &str, screen_reader: bool, materials: bool) -> usize {
    let document = compiled(page);
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost));
    let mut theme = Theme { screen_reader, ..Theme::default() };
    theme.colors.insert("text".into(), 0xff00_0000);
    theme.colors.insert("accent".into(), 0xff20_80f0);
    if materials {
        theme.materials.insert("accent".into(), "acrylic".into());
    }
    view.set_theme(theme);
    view.resize(400.0, 600.0, 1.0);
    view.update(1.0);
    view.pointer(&Pointer { action: MOVE, kind: MOUSE, x: 100.0, y: 30.0, time: 1.0, ..Pointer::default() });
    for _ in 0..3 {
        view.update(1.0);
        while view.next_event().is_some() {}
    }
    assert!(!view.drawing().unwrap().entries().is_empty());
    assert_eq!(view.spoken().is_some_and(|s| s.entries().len() > 10), screen_reader);
    let before = ALLOCATIONS.with(Cell::get);
    view.update(1.0);
    ALLOCATIONS.with(Cell::get) - before
}

#[test]
fn an_update_with_nothing_to_do_allocates_nothing() {
    assert_eq!(idle_allocations(LAID_OUT, false, false), 0);
    assert_eq!(idle_allocations(LAID_OUT, true, false), 0);
    assert_eq!(idle_allocations(LAID_OUT, false, true), 0);
    assert_eq!(idle_allocations(REORDERED, false, false), 0);
    assert_eq!(idle_allocations(REORDERED, true, false), 0);
    assert_eq!(idle_allocations(MEASURED, false, false), 0);
}

const MEASURED: &str = r#"component Page {
    state list = Frame()
    state row = Frame()

    ScrollView {
        VStack {
            Text("Tea").geometry($row)
            for n in range(40) { Text("Row \(n)").frame(height: 40) }
        }
    }
    .geometry($list)
}"#;

const REORDERED: &str = r#"type Chat { id: int, name: string }

component Page {
    state chats = range(40).map(i => Chat(id: i, name: "Chat \(i)"))

    ScrollView {
        List {
            for c in chats key c.id {
                Text(c.name).frame(height: 40)
            }
            .onMove { e =>
                chats.move(
                    from: chats.findIndex(item => item.id == e.key),
                    before: e.before == nil
                        ? chats.count()
                        : chats.findIndex(item => item.id == e.before)
                )
            }
        }
    }
}"#;

fn allocations_with_a_long_list(height: f64) -> (usize, usize) {
    let page = r#"component Page {
    state tall = 50
    VStack {
        Rectangle().frame(height: tall)
        List { for n in range(50000) key n { Rectangle().frame(height: 40) } }
        Rectangle().frame(height: 60)
    }
}"#;
    let document = compiled(page);
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost));
    view.set_theme(Theme::default());
    view.resize(400.0, height, 1.0);
    view.set_largest(0.0, 600.0);
    let tall = view.slot("tall").unwrap();
    let mut changing = 0;
    for k in 0..12 {
        view.give(tall, Value::Int(50 + k % 2));
        let before = ALLOCATIONS.with(Cell::get);
        view.update(1.0 + k as f64);
        changing = ALLOCATIONS.with(Cell::get) - before;
        while view.next_event().is_some() {}
    }
    assert_eq!(view.layout().unwrap().frame(view.items().root()).height, 600.0);
    let before = ALLOCATIONS.with(Cell::get);
    view.update(20.0);
    (changing, ALLOCATIONS.with(Cell::get) - before)
}

#[test]
fn a_page_whose_list_gets_lower_allocates_as_little_as_one_with_a_height() {
    let (changing, idle) = allocations_with_a_long_list(f64::INFINITY);
    assert_eq!((changing, idle), (allocations_with_a_long_list(600.0).0, 0));
}

fn compiling_allocations(view: &str) -> usize {
    let source = format!("component Page {{\n    VStack {{\n{} }}\n}}", format!("{view}\n").repeat(100));
    compiled(&source);
    let before = ALLOCATIONS.with(Cell::get);
    compiled(&source);
    ALLOCATIONS.with(Cell::get) - before
}

#[test]
fn a_padding_allocates_at_most_66_times_in_the_compiler() {
    let plain = compiling_allocations("Text(\"a\")");
    let each = (compiling_allocations("Text(\"a\").padding(top: 4)") - plain) / 100;
    assert!(each <= 66, "{each} allocations a padding");
}

fn allocations_a_text_of(names: usize) -> usize {
    let declared: String = (0..names).map(|n| format!("extern string Name{n}\n")).collect();
    let page = |uses: usize| {
        let texts = "Text(l10n(\"Name3\"))\n".repeat(uses);
        let source = format!("{declared}component Page {{\n    VStack {{\n{texts} }}\n}}");
        compiled(&source);
        let before = ALLOCATIONS.with(Cell::get);
        compiled(&source);
        ALLOCATIONS.with(Cell::get) - before
    };
    (page(300) - page(100)) / 200
}

#[test]
fn a_text_of_the_app_allocates_as_often_among_1000_as_among_10() {
    let (few, many) = (allocations_a_text_of(10), allocations_a_text_of(1000));
    assert!(many <= few + 1, "{few} among 10, {many} among 1000");
}

#[test]
fn a_plain_name_of_a_color_or_a_font_is_found_without_allocating() {
    let mut theme = Theme::default();
    theme.colors.insert("accent".into(), 0xff20_80f0);
    theme.fonts.insert("title".into(), NamedFont { font: Font::body(), line_height: 20.0 });
    let [accent, darker, none] = ["accent", "accent.darker", "none"].map(Value::string);
    let title = FontSpec { style: Some("title".into()), ..FontSpec::default() };
    let before = ALLOCATIONS.with(Cell::get);
    let colors = [&accent, &darker, &none].map(|name| theme.color(name));
    let (_, line_height) = theme.font(&title);
    assert_eq!(ALLOCATIONS.with(Cell::get) - before, 0);
    assert_eq!((colors[0], colors[1].is_some(), colors[2]), (Some(0xff20_80f0), true, None));
    assert_eq!(line_height, 20.0);
}

#[test]
fn a_drag_that_doesnt_move_the_slot_allocates_nothing() {
    let document = compiled(REORDERED);
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost));
    let mut theme = Theme::default();
    theme.colors.insert("text".into(), 0xff00_0000);
    view.set_theme(theme);
    view.resize(400.0, 600.0, 1.0);
    view.update(1.0);
    let pointer =
        |action, y, time| Pointer { action, kind: MOUSE, button: LEFT, x: 100.0, y, time, ..Pointer::default() };
    let lift = |view: &mut View| {
        view.pointer(&pointer(DOWN, 60.0, 1.0));
        view.update(1.0);
        let before = ALLOCATIONS.with(Cell::get);
        view.pointer(&pointer(MOVE, 70.0, 1.0));
        let lifted = ALLOCATIONS.with(Cell::get) - before;
        view.update(2.0);
        (lifted, ALLOCATIONS.with(Cell::get) - before)
    };
    let first = lift(&mut view);
    view.pointer(&pointer(UP, 70.0, 2.0));
    for k in 0..4 {
        view.update(3.0 + f64::from(k));
    }
    let second = lift(&mut view);
    assert!(first.0 <= 4, "the first lift: {first:?}");
    assert_eq!(second.0, 1, "a later lift reuses the drag state: {second:?}");
    for k in 0..4 {
        view.update(2.0 + f64::from(k));
        while view.next_event().is_some() {}
    }
    assert!(view.drawing().unwrap().entries().iter().any(|e| view.layout().unwrap().lift(e.item).is_some()));
    let before = ALLOCATIONS.with(Cell::get);
    view.update(6.0);
    assert_eq!(ALLOCATIONS.with(Cell::get) - before, 0, "an idle update");
    let mut moved = 0;
    for k in 0..10 {
        let y = 70.0 + f64::from(k % 2);
        let before = ALLOCATIONS.with(Cell::get);
        view.pointer(&pointer(MOVE, y, 7.0));
        view.update(7.0);
        moved = moved.max(ALLOCATIONS.with(Cell::get) - before);
        while view.next_event().is_some() {}
    }
    assert_eq!(moved, 0, "a move within the slot");
}

const LONG: &str = r#"
type Chat { id: int, name: string }

component Page(chats: [Chat] = []) {
    ScrollView {
        List { for c in chats key c.id { Text(c.name).frame(height: 40) } }
    }
}
"#;

struct Chats;

impl Host for Chats {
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
        let row = |id: u64| {
            let pairs = [("id", Value::Int(id as i64)), ("name", Value::string("Chat"))];
            Value::Record(Record::from_pairs(pairs.into_iter().map(|(k, v)| (Rc::from(k), v))))
        };
        (first..first + count).map(row).collect()
    }

    fn measure_text(&mut self, _: &Text, _: f64) -> TextSize {
        TextSize::default()
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }
}

fn scroll_allocations(source: &str) -> (usize, View) {
    let document = compiled(source);
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(Chats));
    let mut theme = Theme::default();
    theme.colors.insert("text".into(), 0xff00_0000);
    view.set_theme(theme);
    view.resize(400.0, 600.0, 1.0);
    let slot = view.slot("chats").unwrap();
    view.set(slot, Value::LongList(Rc::new(LongList { id: 1, len: 1000, version: 0 })));
    view.update(1.0);
    view.update(3.0);
    let layout = view.layout().unwrap();
    let scroll = view.drawing().unwrap().entries().iter().find(|e| layout.extent(e.item).is_some()).unwrap().id;
    let mut before = 0;
    for step in 1..=300 {
        if step == 101 {
            before = ALLOCATIONS.with(Cell::get);
        }
        let at = f64::from(step) * 5.0;
        view.scrolled(scroll, at, at);
        view.update(3.0 + f64::from(step) * 0.016);
        while view.next_event().is_some() {}
    }
    (ALLOCATIONS.with(Cell::get) - before, view)
}

#[test]
fn a_scroll_whose_offset_the_page_keeps_allocates_no_more_than_another() {
    let bound = LONG
        .replace("    ScrollView {", "    state scrolled = 0.0\n    ScrollView(offset: $scrolled) {")
        .replace("\n    }\n}", "\n    }.contentAnimation(.easeOut(0.2))\n}");
    let (plain, view) = scroll_allocations(LONG);
    assert_eq!(view.next(), f64::INFINITY);
    let (kept, mut view) = scroll_allocations(&bound);
    assert!(kept <= plain + 5, "{kept} in 200 steps, {plain} without the offset");
    let release = view.next();
    assert!(release > 7.8 && release < 8.8, "what the scroll kept goes at {release}");
    view.update(release);
    assert_eq!(view.next(), f64::INFINITY);
}

fn held_allocations(view: &View) -> (usize, usize) {
    let before = ALLOCATIONS.with(Cell::get);
    let mut runs = 0;
    let mut from = 0;
    while let Some((first, count)) = view.rows_held(3, from) {
        from = first + count;
        runs += 1;
    }
    let _ = view.rows_held(3, 5000);
    (ALLOCATIONS.with(Cell::get) - before, runs)
}

#[test]
fn asking_which_rows_are_held_allocates_nothing() {
    let document = compiled(LONG);
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(Chats));
    let mut theme = Theme::default();
    theme.colors.insert("text".into(), 0xff00_0000);
    view.set_theme(theme);
    view.resize(400.0, 600.0, 1.0);
    let slot = view.slot("chats").unwrap();
    view.set(slot, Value::LongList(Rc::new(LongList { id: 3, len: 10_000, version: 0 })));
    for _ in 0..3 {
        view.update(1.0);
        while view.next_event().is_some() {}
    }
    assert_eq!(held_allocations(&view), (0, 1));
    view.rows_changed(3, &[(0, 0, 1), (4, 1, 1)]).unwrap();
    assert_eq!(held_allocations(&view), (0, 2));
}

#[test]
fn a_glide_allocates_no_more_than_scrolling_does() {
    let reports = |lifts: bool| {
        let document = compiled(REORDERED);
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost));
        let mut theme = Theme::default();
        theme.colors.insert("text".into(), 0xff00_0000);
        view.set_theme(theme);
        view.resize(400.0, 600.0, 1.0);
        view.update(1.0);
        let drawing = view.drawing().unwrap();
        let list = drawing.entries().iter().find(|e| drawing.look(e).kind == Kind::Scroll).unwrap().id;
        view.scrolled(list, 10.0, 10.0);
        view.update(1.0);
        let pointer =
            |action, y, time| Pointer { action, kind: MOUSE, button: LEFT, x: 100.0, y, time, ..Pointer::default() };
        let mut glides = Vec::new();
        if lifts {
            view.pointer(&pointer(DOWN, 60.0, 1.0));
            view.update(1.0);
            view.pointer(&pointer(MOVE, 70.0, 1.0));
            view.update(1.0);
            view.pointer(&pointer(MOVE, 599.0, 1.0));
        }
        for k in 0..8 {
            view.update(1.0 + f64::from(k));
            while let Some(event) = view.next_event() {
                if let Event::Glide { speed, .. } = event {
                    glides.push(speed);
                }
            }
        }
        let mut most = 0;
        for k in 1..=9 {
            let before = ALLOCATIONS.with(Cell::get);
            view.scrolled(list, 10.0 + f64::from(k), 1000.0);
            view.update(10.0 + f64::from(k) / 60.0);
            most = most.max(ALLOCATIONS.with(Cell::get) - before);
            while let Some(event) = view.next_event() {
                if let Event::Glide { speed, .. } = event {
                    glides.push(speed);
                }
            }
        }
        (most, glides)
    };
    let (scrolled, none) = reports(false);
    let (glided, glides) = reports(true);
    assert_eq!((none.len(), glides.len()), (0, 1), "one glide: {glides:?}");
    assert!(glided <= scrolled, "a glide's report {glided}, a scroll's {scrolled}");
}
