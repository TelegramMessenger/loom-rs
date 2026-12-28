use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use loom_compiler::next::{Options, compile};
use loom_page::host::NoHost;
use loom_page::look::Theme;
use loom_page::view::{Logic, View};
use loom_page::{Document, PropKey, PropValue, Record, Value};

struct Counting;

thread_local! {
    static LIVE: Cell<isize> = const { Cell::new(0) };
    static MADE: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.with(|n| n.set(n.get() + layout.size() as isize));
        MADE.with(|n| n.set(n.get() + 1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.with(|n| n.set(n.get() - layout.size() as isize));
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const TYPE: &str = "type Chat { id: int, name: string, text: string, time: string, muted: bool }";

const PARTS: &str = "HStack(spacing: 10) {
        Circle().frame(width: 54, height: 54).fill(#2080f0)
        VStack(spacing: 2) {
            Text(c.name).lineLimit(1)
            Text(c.text).lineLimit(2)
        }
        Spacer()
        Text(c.time)
    }";

const LINE: &str = "Rectangle().fill(#ddd).frame(height: 1px)";

const SHOWN: &str = "let shown = [c.name, c.text, c.time].filter(x => x != \"\").count() > 2";

fn cell(parameters: &str, members: &str, color: &str, tap: &str) -> String {
    format!(
        "component Cell(c: Chat{parameters}) {{\n    {members}\n    {PARTS}\n    .background({color} ? #ccc : #fff)\n    \
         .onTap {{ {tap} }}\n}}"
    )
}

fn page(component: &str, state: &str, given: &str) -> String {
    format!(
        "// converted\n{TYPE}\n{component}\ncomponent Chats(chats: [Chat] = [], unrelated: int = 0) {{\n    {state}\n    \
         ScrollView {{ VStack(spacing: 0) {{ for c in chats key c.id {{ Cell(c{given}) }} }} }}\n}}\n"
    )
}

fn plain() -> String {
    page(&cell("", "event open(id: int)", "c.muted", "emit open(c.id)"), "", "")
}

fn with(states: usize, given: usize) -> String {
    let parameters: String = (0..given).map(|n| format!(", p{n}: int")).collect();
    let values: String = (0..given).map(|n| format!(", p{n}: c.id + {n}")).collect();
    let states: String = (1..states).map(|n| format!("state s{n} = {n}\n    ")).collect();
    page(&cell(&parameters, &format!("state isOpen = false\n    {states}"), "isOpen", "isOpen = !isOpen"), "", &values)
}

fn with_let(has_state: bool) -> String {
    if has_state {
        let members = format!("state isOpen = false\n    {SHOWN}");
        return page(&cell("", &members, "shown && isOpen || !shown", "isOpen = !isOpen"), "", "");
    }
    let members = format!("event open(id: int)\n    {SHOWN}");
    page(&cell("", &members, "shown && c.muted || !shown", "emit open(c.id)"), "", "")
}

fn as_pages_have_them(has_state: bool) -> String {
    let (members, color, tap) = if has_state {
        ("state isOpen = false\n    state isOver = false", "isOpen || isOver", "isOpen = !isOpen; isOver = isOpen")
    } else {
        ("event open(id: int)", "c.muted", "emit open(c.id)")
    };
    let members = format!("{members}\n    {SHOWN}");
    let cell = cell(", p0: int, p1: int", &members, &format!("shown && ({color}) || !shown"), tap);
    let cell = cell.replace("\n    .onTap", "\n    .opacity(p0 == p1 ? 0.5 : 1)\n    .onTap");
    let cell = cell.replace("lineLimit(2)", &format!("lineLimit(2)\n            {LINE}"));
    page(&cell, "", ", p0: c.id + 1, p1: c.name.count()")
}

fn on_the_page() -> String {
    page(&cell(", $open: int", "", "open == c.id", "open = c.id"), "state open = -1", ", open: $open")
}

fn chat(id: usize, time: &str) -> Value {
    let names = ["Anna Ivanova", "Boris Lopez", "Carla Chen", "Dmitri Ivanova", "Elena Lopez"];
    let fields = [
        ("id", Value::Int(id as i64)),
        ("name", Value::string(names[id % 5])),
        ("text", Value::string(&format!("See you at {} tomorrow, and bring the notes", id % 12 + 1))),
        ("time", Value::string(time)),
        ("muted", Value::Bool(id.is_multiple_of(6))),
    ];
    Value::Record(Record::from_pairs(fields.map(|(name, value)| (Rc::from(name), value))))
}

fn chats(from: usize, count: usize, time: &str) -> Value {
    Value::list((from..from + count).map(|id| chat(id, time)).collect())
}

fn compiled(source: &str) -> (Arc<Logic>, Document) {
    let options = Options { component: Some("Chats"), ..Options::default() };
    let document = compile(source, &options).unwrap_or_else(|error| panic!("{error}\n{source}")).document;
    (Arc::new(Logic::prepare(&document)), document)
}

fn open((logic, document): &(Arc<Logic>, Document)) -> View {
    let mut view = View::with_host(Arc::clone(logic), document.clone(), Box::new(NoHost));
    view.update(1.0);
    view
}

fn drawn(page: &(Arc<Logic>, Document)) -> View {
    let mut view = View::with_host(Arc::clone(&page.0), page.1.clone(), Box::new(NoHost));
    let mut theme = Theme::default();
    theme.colors.insert("text".into(), 0xff00_0000);
    view.set_theme(theme);
    view.resize(400.0, 800.0, 1.0);
    view.update(1.0);
    view
}

fn give(view: &mut View, name: &str, value: Value) {
    let slot = view.slot(name).unwrap();
    view.set(slot, value);
}

fn drain(view: &mut View) {
    while view.next_event().is_some() {}
}

fn median(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
}

fn held_by_a_row(page: &(Arc<Logic>, Document)) -> (isize, usize) {
    let of = |rows: usize| {
        let data = chats(0, rows, "12:30");
        let before = LIVE.get();
        let mut view = open(page);
        give(&mut view, "chats", data);
        view.update(2.0);
        drain(&mut view);
        (LIVE.get() - before, view.items().len())
    };
    let full = 16_200 / (of(1000).1 / 1000);
    let (rows, none) = (of(full), of(0));
    ((rows.0 - none.0) / full as isize, rows.1 / full)
}

const POINTER: usize = size_of::<usize>();

#[test]
fn an_instance_holds_at_most_what_was_agreed() {
    let (plain, items) = held_by_a_row(&compiled(&plain()));
    println!("without a state: {plain} bytes, {items} items");
    let value = if POINTER == 8 { 24 } else { 16 };
    for (states, given) in [(1, 0), (4, 0), (1, 3), (8, 7)] {
        let (bytes, now) = held_by_a_row(&compiled(&with(states, given)));
        println!("{states} states, {} parameters: {} bytes more", given + 1, bytes - plain);
        assert_eq!(now, items);
        assert!(bytes - plain <= 200 + value * (states + given + 1) as isize);
    }
    let pair = [false, true].map(|has_state| held_by_a_row(&compiled(&as_pages_have_them(has_state))));
    println!("as pages have them: {} bytes more", pair[1].0 - pair[0].0);
    assert!(pair[1].1 <= pair[0].1);
    assert!(pair[1].0 - pair[0].0 <= 600);
}

#[test]
#[ignore = "measures time"]
fn what_a_row_takes() {
    let pages = [
        ("no state", plain()),
        ("1 state", with(1, 0)),
        ("4 states", with(4, 0)),
        ("8 states", with(8, 0)),
        ("4 parameters", with(1, 3)),
        ("8 parameters", with(1, 7)),
        ("a let, no state", with_let(false)),
        ("a let", with_let(true)),
        ("as pages, no state", as_pages_have_them(false)),
        ("as pages", as_pages_have_them(true)),
    ];
    let pages = pages.map(|(name, source)| (name, compiled(&source)));
    let mut times = pages.each_ref().map(|_| [const { Vec::new() }; 3]);
    for _ in 0..61 {
        for ((_, page), times) in pages.iter().zip(&mut times) {
            let mut view = open(page);
            for (n, from, time) in [(0, 0, "12:30"), (1, 1000, "12:30"), (1, 2000, "12:30"), (2, 2000, "12:31")] {
                give(&mut view, "chats", chats(from, 1000, time));
                let start = Instant::now();
                view.update(2.0);
                times[n].push(start.elapsed().as_nanos() as f64 / 1000.0);
            }
        }
    }
    println!("nanoseconds a row     new   another   changed");
    for ((name, _), times) in pages.iter().zip(times) {
        let [new, another, changed] = times.map(median);
        println!("{name:<18}{new:>7.0}{another:>10.0}{changed:>10.0}");
    }
}

fn tappable(view: &View, document: &Document) -> Vec<(u32, u32)> {
    let (mut found, mut stack) = (Vec::new(), vec![view.items().root()]);
    while let Some(item) = stack.pop() {
        if let Some(PropValue::Action(action)) = document.nodes[view.items().node(item) as usize].prop(PropKey::OnTap) {
            found.push((*action as u32, item));
        }
        stack.extend(view.items().children(item).iter().rev());
    }
    found
}

fn tap(view: &mut View, (action, item): (u32, u32)) {
    let scope = view.items().scope(item).to_vec();
    view.perform(action, item, &scope, &[]);
}

struct Change {
    updated: Vec<f64>,
    made: usize,
    prepared: u64,
}

impl Change {
    fn of(view: &mut View, mut change: impl FnMut(&mut View, usize)) -> Change {
        let (mut updated, mut made, mut prepared) = (Vec::new(), 0, 0);
        let begun = Instant::now();
        for n in 0.. {
            if n > 100 && begun.elapsed() > Duration::from_millis(400) {
                break;
            }
            change(view, n);
            let (at, before) = (MADE.get(), view.items().prepared());
            let start = Instant::now();
            view.update(n as f64 + 3.0);
            updated.push(start.elapsed().as_nanos() as f64 / 1000.0);
            (made, prepared) = (MADE.get() - at, view.items().prepared() - before);
            drain(view);
        }
        updated.drain(..updated.len() / 2);
        Change { updated, made, prepared }
    }
}

fn filled(page: &(Arc<Logic>, Document), rows: usize) -> View {
    let mut view = drawn(page);
    give(&mut view, "chats", chats(0, rows, "12:30"));
    view.update(2.0);
    drain(&mut view);
    view
}

#[test]
fn a_row_that_changes_by_its_own_state_prepares_no_row() {
    println!("one row changes             rows  microseconds  allocations  rows prepared");
    let pages = [("its own state", with(1, 0), true), ("a state of the page", on_the_page(), false)];
    for (name, source, is_own) in pages {
        let page = compiled(&source);
        for rows in [20, 200, 2000] {
            let mut view = filled(&page, rows);
            let cells = tappable(&view, &page.1);
            let change = Change::of(&mut view, |view, n| tap(view, cells[n % 5]));
            println!("{name:<24}{rows:>8}{:>14.2}{:>13}{:>15}", median(change.updated), change.made, change.prepared);
            if is_own {
                assert_eq!((change.made, change.prepared), (0, 0));
            }
        }
    }
}

#[test]
fn an_update_with_nothing_to_do_makes_nothing() {
    println!("nothing to do, 2000 rows    microseconds   another state changes");
    for (name, source) in [("no state", plain()), ("1 state", with(1, 0)), ("8 states", with(8, 7))] {
        let mut view = filled(&compiled(&source), 2000);
        let still = Change::of(&mut view, |_, _| {});
        let other = Change::of(&mut view, |view, n| give(view, "unrelated", Value::Int(n as i64)));
        println!("{name:<24}{:>16.3}{:>24.3}", median(still.updated), median(other.updated));
        assert_eq!((still.made, still.prepared, other.made, other.prepared), (0, 0, 0, 0));
    }
}
