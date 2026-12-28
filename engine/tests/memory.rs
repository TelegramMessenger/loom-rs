#![cfg(feature = "compiler")]

use core::ffi::c_void;
use core::ptr;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use loom_engine::ffi::views::*;
use loom_engine::*;

struct Counting;

thread_local! {
    static LIVE: Cell<isize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.with(|n| n.set(n.get() + layout.size() as isize));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.with(|n| n.set(n.get() - layout.size() as isize));
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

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

fn page(container: &str) -> String {
    CHATS.replace("VStack(spacing: 8, alignment: .center)", container)
}

fn text(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

fn string(s: &'static str) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text(s) } }
}

fn int(i: i64) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_INT, as_: LoomValueAs { integer: i } }
}

fn boolean(b: bool) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: b } }
}

const NAMES: [&str; 5] = ["Anna Ivanova", "Boris Lopez", "Carla Chen", "Dmitri Ivanova", "Elena Lopez"];
const TEXTS: [&str; 12] = [
    "See you at 1 tomorrow, and bring the notes",
    "See you at 2 tomorrow, and bring the notes",
    "See you at 3 tomorrow, and bring the notes",
    "See you at 4 tomorrow, and bring the notes",
    "See you at 5 tomorrow, and bring the notes",
    "See you at 6 tomorrow, and bring the notes",
    "See you at 7 tomorrow, and bring the notes",
    "See you at 8 tomorrow, and bring the notes",
    "See you at 9 tomorrow, and bring the notes",
    "See you at 10 tomorrow, and bring the notes",
    "See you at 11 tomorrow, and bring the notes",
    "See you at 12 tomorrow, and bring the notes",
];

fn fields(i: usize) -> Vec<LoomField> {
    let field = |name: &'static str, value: LoomValue| LoomField { name: text(name), value };
    vec![
        field("id", int(i as i64)),
        field("name", string(NAMES[i % 5])),
        field("text", string(TEXTS[i % 12])),
        field("date", int(1_765_540_800 - i as i64 * 397)),
        field("unread", int(if i.is_multiple_of(9) { 0 } else { i as i64 % 4 * 3 })),
        field("muted", boolean(i.is_multiple_of(6))),
        field("pinned", boolean(i < 3)),
        field("draft", string(if i.is_multiple_of(11) { "half a thought" } else { "" })),
    ]
}

const TEXT_COLOR: [LoomNamedColor; 1] = [LoomNamedColor {
    name: LoomString { data: b"text".as_ptr().cast(), size: 4 },
    color: 0xff00_0000,
    gradient: std::ptr::null(),
    material: LoomString { data: std::ptr::null(), size: 0 },
}];

unsafe extern "C" fn wake(_: *mut c_void) {}

unsafe fn from_source(source: &str, library: &str, page: &mut *mut LoomPage) -> LoomStatus {
    let libraries = [text(library)];
    let compile = LoomCompile {
        source: text(source),
        name: text(""),
        prelude: text(""),
        libraries: libraries.as_ptr(),
        library_count: 1,
        context: ptr::null_mut(),
        module: None,
        flags: 0,
    };
    unsafe { loom_page_compile(&compile, page) }
}

fn view_bytes(source: &str, rows: Option<usize>) -> (isize, usize) {
    let source = &format!("// converted\n{source}");
    let mut page = ptr::null_mut();
    let status = unsafe { from_source(source, r#"{"name": "app", "functions": []}"#, &mut page) };
    let error = loom_error();
    assert_eq!(
        status,
        LOOM_OK,
        "{}",
        String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(error.data.cast::<u8>(), error.size) })
    );
    let app = LoomApp {
        context: ptr::null_mut(),
        measure_text: None,
        text_at: None,
        forget_text: None,
        measure: None,
        call: None,
        subscribe: None,
        unsubscribe: None,
        read_rows: None,
        row_with_key: None,
        string: None,
        format: None,
        wake: Some(wake),
        fault: None,
        functions: ptr::null(),
        function_count: 0,
    };
    let theme = LoomTheme {
        colors: TEXT_COLOR.as_ptr(),
        color_count: 1,
        fonts: ptr::null(),
        font_count: 0,
        dark: false,
        right_to_left: false,
        less_motion: false,
        screen_reader: false,
        hold_time: 0.0,
        drag_distance: 0.0,
        hover_keeps_press: false,
        hover_includes_parents: false,
        halves_up: false,
    };
    let records: Vec<Vec<LoomField>> = (0..rows.unwrap_or(0)).map(fields).collect();
    let list: Vec<LoomValue> = records
        .iter()
        .map(|f| LoomValue {
            kind: LOOM_VALUE_RECORD,
            as_: LoomValueAs { record: LoomValueRecord { data: f.as_ptr(), size: f.len() } },
        })
        .collect();
    let value = LoomValue {
        kind: LOOM_VALUE_ITEMS,
        as_: LoomValueAs { items: LoomValueItems { data: list.as_ptr(), size: list.len() } },
    };
    let before = live();
    let mut view = ptr::null_mut();
    let mut update = ptr::null();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK);
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme), LOOM_OK);
        assert_eq!(loom_view_resize(view, 400.0, 800.0, 1.0), LOOM_OK);
        assert_eq!(loom_view_update(view, 1.0, 1.0, &mut update), LOOM_OK);
        if rows.is_some() {
            assert_eq!(loom_view_set(view, 1.0, text("chats"), &value), LOOM_OK);
        }
        assert_eq!(loom_view_update(view, 2.0, 2.0, &mut update), LOOM_OK);
        while !loom_view_next_event(view).is_null() {}
    }
    let bytes = live() - before;
    let items = unsafe { (*update).item_count };
    unsafe { loom_view_free(view) };
    (bytes, items)
}

#[test]
fn what_a_view_costs_in_memory() {
    let eager = page("VStack(spacing: 8, alignment: .center)");
    let (empty, _) = view_bytes(&eager, Some(0));
    let (all, drawn) = view_bytes(&eager, Some(1000));
    let (lazy, shown) = view_bytes(&page("List"), Some(1000));
    println!(
        "a view of 1,000 rows built: {all} bytes, {drawn} items drawn, {} an item",
        (all - empty) / drawn as isize
    );
    println!("a view of 1,000 rows in a List: {lazy} bytes, {shown} items drawn");
    println!("an empty view: {empty} bytes");
    assert!(lazy < all / 4);
}

#[test]
fn a_list_that_is_full_at_the_start_builds_only_what_is_near() {
    let opened = |rows: usize| {
        let source = format!(
            "component Page {{ state rows = range({rows})\n ScrollView {{ List {{ for i in rows {{ \
             HStack(spacing: 8) {{ Rectangle().frame(width: 40, height: 40).fill(#f00) }}.padding(6) }} }} }} }}"
        );
        view_bytes(&source, None)
    };
    let (few, shown) = opened(100);
    let (many, as_many) = opened(10_000);
    println!("a view opened with 100 rows: {few} bytes, with 10,000: {many} bytes");
    assert_eq!(shown, as_many);
    assert!(many - few < 9_900 * 100);
}
