use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile, next};
use loom_page::host::NoHost;
use loom_page::look::Theme;
use loom_page::view::{Logic, View};
use loom_page::{Document, Record, Value};

struct Counting;

thread_local! {
    static LIVE: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let now = LIVE.with(|n| {
            n.set(n.get() + layout.size() as isize);
            n.get()
        });
        PEAK.with(|p| p.set(p.get().max(now)));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.with(|n| n.set(n.get() - layout.size() as isize));
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn compiled(source: &str) -> Document {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

fn live() -> isize {
    LIVE.with(Cell::get)
}

const CHATS: &str = r#"
extern color accent, blue, orange, red, secondary, surface, white
extern font headline

type Chat {
    id: int,
    name: string,
    text: string,
    date: int,
    unread: int,
    muted: bool,
    pinned: bool,
    draft: string
}

func initials(name: string) -> string {
    let parts = name.split(" ")
    return (parts[0].substring(0, 1) + (parts.count() > 1 ? parts[1].substring(0, 1) : "")).upper()
}

component Page(chats: [Chat] = [], now: int = 1765540800) {
    state selected = -1

    func stamp(date: int) -> string {
        let age = now - date
        return age < 3600 ? "\(age / 60) min" : "\(age / 3600) h"
    }

    ScrollView {
        VStack(spacing: 8, alignment: .center) {
            for c in chats key c.id {
                HStack(spacing: 10) {
                    ZStack {
                        Circle()
                            .frame(width: 54, height: 54)
                            .background(c.id % 7 == 0 ? .red : c.id % 7 == 1 ? .orange : .blue)
                        Text(initials(c.name)).font(size: 20).foreground(.white)
                    }
                    VStack(spacing: 2) {
                        HStack(spacing: 8) {
                            Text(c.name).font(.headline).lineLimit(1)
                            Spacer()
                            Text(stamp(c.date)).foreground(.secondary)
                        }
                        HStack(spacing: 8) {
                            Text(c.draft != "" ? "Draft: " + c.draft : c.text)
                                .foreground(c.draft != "" ? .red : .secondary)
                                .lineLimit(2)
                            Spacer()
                            if c.unread > 0 {
                                Text("\(c.unread)")
                                    .font(size: 12)
                                    .padding(h: 6, v: 2)
                                    .background(c.muted ? .secondary : .accent)
                                    .cornerRadius(10)
                            }
                        }
                    }
                }
                .padding(h: 10, v: 6)
                .background(selected == c.id ? .accent : c.pinned ? .surface : .clear)
                .onTap { selected = c.id }
            }
        }
    }
}
"#;

const EAGER: &str = "VStack(spacing: 8, alignment: .center)";

fn page(container: &str) -> String {
    CHATS.replace(EAGER, container)
}

fn chats(n: usize) -> Value {
    let names = ["Anna Ivanova", "Boris Lopez", "Carla Chen", "Dmitri Ivanova", "Elena Lopez"];
    Value::list(
        (0..n)
            .map(|i| {
                let pairs = [
                    ("id", Value::Int(i as i64)),
                    ("name", Value::string(names[i % 5])),
                    ("text", Value::string(&format!("See you at {} tomorrow, and bring the notes", i % 12 + 1))),
                    ("date", Value::Int(1_765_540_800 - i as i64 * 397)),
                    ("unread", Value::Int(if i % 9 == 0 { 0 } else { i as i64 % 4 * 3 })),
                    ("muted", Value::Bool(i % 6 == 0)),
                    ("pinned", Value::Bool(i < 3)),
                    ("draft", Value::string(if i % 11 == 0 { "half a thought" } else { "" })),
                ];
                Value::Record(Record::from_pairs(pairs.into_iter().map(|(k, v)| (Rc::from(k), v))))
            })
            .collect(),
    )
}

struct Measured {
    items_only: isize,
    view: isize,
    data: isize,
    items: usize,
    drawn: usize,
    peak: isize,
}

fn measure(source: &str, rows: usize) -> Measured {
    let document = compiled(source);
    let logic = Arc::new(Logic::prepare(&document));
    let data = {
        let at = live();
        let data = chats(rows);
        (data, live() - at)
    };
    let before = live();
    let mut view = View::with_host(Arc::clone(&logic), document.clone(), Box::new(NoHost));
    let slot = view.slot("chats").unwrap();
    view.set(slot, data.0.clone());
    view.update(1.0);
    while view.next_event().is_some() {}
    let items_only = live() - before;
    drop(view);
    let before = live();
    PEAK.with(|p| p.set(before));
    let mut view = View::with_host(logic, document, Box::new(NoHost));
    let mut theme = Theme::default();
    theme.colors.insert("text".into(), 0xff00_0000);
    view.set_theme(theme);
    view.resize(400.0, 800.0, 1.0);
    view.update(1.0);
    view.set(slot, data.0);
    view.update(2.0);
    while view.next_event().is_some() {}
    view.resize(300.0, 800.0, 1.0);
    view.update(3.0);
    view.resize(400.0, 800.0, 1.0);
    view.update(4.0);
    let measured = Measured {
        items_only,
        view: live() - before,
        data: data.1,
        items: view.items().len(),
        drawn: view.drawing().map_or(0, |d| d.entries().len()),
        peak: PEAK.with(Cell::get) - before,
    };
    drop(view);
    measured
}

#[test]
fn a_dropped_view_frees_everything() {
    let document = compiled(&page(EAGER));
    let logic = Arc::new(Logic::prepare(&document));
    let data = chats(1000);
    let round = || {
        let mut view = View::with_host(Arc::clone(&logic), document.clone(), Box::new(NoHost));
        let mut theme = Theme::default();
        theme.colors.insert("text".into(), 0xff00_0000);
        view.set_theme(theme);
        view.resize(400.0, 800.0, 1.0);
        view.update(1.0);
        let slot = view.slot("chats").unwrap();
        view.set(slot, data.clone());
        view.update(2.0);
        for (k, width) in [300.0, 350.0, 400.0].into_iter().enumerate() {
            view.resize(width, 800.0, 1.0);
            view.update(3.0 + k as f64);
        }
        while view.next_event().is_some() {}
    };
    round();
    let before = live();
    round();
    round();
    let left = live() - before;
    assert!(left < 4096, "{left} bytes left behind by two views");
}

#[test]
fn a_dropped_benchmark_view_frees_everything() {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let source =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/benchmarks/built.loom")).unwrap();
    let document = compile(&source, &options).unwrap().document;
    let logic = Arc::new(Logic::prepare(&document));
    let round = || {
        let mut view = View::with_host(Arc::clone(&logic), document.clone(), Box::new(NoHost));
        let mut theme = Theme::default();
        theme.colors.insert("text".into(), 0xff00_0000);
        view.set_theme(theme);
        view.resize(400.0, 800.0, 1.0);
        view.update(1.0);
        for part in 0..10 {
            view.send("setup", &[Value::Int(part)]);
            view.update(2.0);
        }
        for (k, width) in [300.0, 350.0, 400.0].into_iter().enumerate() {
            view.resize(width, 800.0, 1.0);
            view.update(3.0 + k as f64);
        }
        while view.next_event().is_some() {}
    };
    round();
    let before = live();
    round();
    round();
    let left = live() - before;
    assert!(left < 4096, "{left} bytes left behind by two views");
}

#[test]
fn what_a_page_costs_in_memory() {
    let eager = page(EAGER);
    let lazy = page("List");
    let none = measure(&eager, 0);
    let all = measure(&eager, 1000);
    let near = measure(&lazy, 1000);
    let far = measure(&lazy, 100_000);
    let row = (all.view - none.view) / 1000;
    let item = (all.view - none.view) / (all.items - none.items) as isize;
    println!("empty page: {} bytes, {} items", none.view, none.items);
    println!("1,000 rows built, items only: {} bytes", all.items_only);
    println!("1,000 rows built, at most {} bytes at once, two resizes included", all.peak);
    println!(
        "1,000 rows built: {} bytes, {} items, {} drawn; {row} bytes a row, {item} an item",
        all.view, all.items, all.drawn
    );
    println!(
        "1,000 rows in a List: {} bytes, {} items, {} drawn; the rows' data {} bytes",
        near.view, near.items, near.drawn, near.data
    );
    println!(
        "100,000 rows in a List: {} bytes, {} items, {} drawn; the rows' data {} bytes",
        far.view, far.items, far.drawn, far.data
    );
    assert!(far.items < 2 * near.items + 100);
    assert!(far.view - near.view < 40 * 99_000, "{} bytes for 99,000 rows not built", far.view - near.view);
}
