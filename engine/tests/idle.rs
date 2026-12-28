#![cfg(feature = "compiler")]

use core::ffi::c_void;
use core::ptr;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use loom_engine::ffi::views::*;
use loom_engine::*;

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

fn text(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

fn error() -> String {
    let e = loom_error();
    String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(e.data.cast::<u8>(), e.size) }).into_owned()
}

unsafe extern "C" fn wake(context: *mut c_void) {
    let woken = unsafe { &*context.cast::<Cell<u32>>() };
    woken.set(woken.get() + 1);
}

fn app(context: &Cell<u32>) -> LoomApp {
    LoomApp {
        context: ptr::from_ref(context).cast_mut().cast(),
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
    }
}

fn compiled(source: &str) -> *mut LoomPage {
    let source = format!("// converted\n{source}");
    let compile = LoomCompile {
        source: text(&source),
        name: text(""),
        prelude: text(""),
        libraries: ptr::null(),
        library_count: 0,
        context: ptr::null_mut(),
        module: None,
        flags: 0,
    };
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { loom_page_compile(&compile, &mut page) }, LOOM_OK, "{}", error());
    page
}

const COLORS: [LoomNamedColor; 2] = [
    LoomNamedColor {
        name: LoomString { data: b"text".as_ptr().cast(), size: 4 },
        color: 0xff00_0000,
        gradient: std::ptr::null(),
        material: LoomString { data: std::ptr::null(), size: 0 },
    },
    LoomNamedColor {
        name: LoomString { data: b"card".as_ptr().cast(), size: 4 },
        color: 0xffee_eeee,
        gradient: std::ptr::null(),
        material: LoomString { data: b"acrylic".as_ptr().cast(), size: 7 },
    },
];

fn theme() -> LoomTheme {
    LoomTheme {
        colors: COLORS.as_ptr(),
        color_count: 2,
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
    }
}

unsafe fn update(view: *mut LoomView, now: f64) -> &'static LoomUpdate {
    let mut update = ptr::null();
    assert_eq!(unsafe { loom_view_update(view, now, now, &mut update) }, LOOM_OK, "{}", error());
    unsafe { &*update }
}

unsafe fn open(source: &str, woken: &Cell<u32>) -> *mut LoomView {
    let page = compiled(source);
    let app = app(woken);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme()), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
    }
    view
}

fn allocations() -> usize {
    ALLOCATIONS.with(Cell::get)
}

unsafe fn removed(update: &LoomUpdate) -> &[LoomId] {
    if update.removed_count == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(update.removed, update.removed_count) }
    }
}

const MOVING: &str = r#"component Page {
    state lifted = 0
    state shown = true
    public func lift() { withAnimation(.ease(0.4)) { lifted = 40 } }
    public func hide() { withAnimation(.ease(0.3)) { shown = false } }

    VStack(alignment: .center) {
        Rectangle()
            .frame(width: 40, height: 40)
            .keyframes(x: [0, 10, 0], duration: 1, repeat: .forever)
            .id("drift")
        Rectangle().frame(width: 40, height: lifted + 10).id("grows")
        if shown {
            Rectangle()
                .frame(width: 100, height: 20)
                .transition(.scale(from: 0.2) + .fade, .easeInOut(0.2))
                .id("card")
        }
        Rectangle().frame(width: 40, height: 40).id("below")
    }.justify(.center)
}"#;

const HELD: &str = r#"component Page(rows: [int] = range(3)) {
    event moved(from: int, to: int)

    VStack(alignment: .center) {
        for r in rows {
            Rectangle().frame(width: 100, height: 40).id("row-\(r)")
        }.onMove { e =>
            let from = rows.findIndex(item => item == e.key)
            let next = rows.findIndex(item => item == e.before)
            let to = next < 0 ? rows.count() - 1 : next > from ? next - 1 : next
            emit moved(from, to)
        }
    }.justify(.center)
}"#;

unsafe fn touch(view: *mut LoomView, action: LoomPointerAction, id: u32, y: f64, time: f64) -> LoomPointerFlags {
    let pointer = LoomPointer {
        action,
        kind: LOOM_POINTER_TOUCH,
        id,
        button: LOOM_BUTTON_LEFT,
        modifiers: 0,
        clicks: 1,
        position: LoomPoint { x: 100.0, y },
        wheel: LoomPoint { x: 0.0, y: 0.0 },
        phase: 0,
        momentum: false,
        precise: false,
        taken: false,
        amount: 0.0,
        time,
    };
    let mut result = LoomPointerResult { flags: 0, item: 0, scroll: 0, cursor: 0 };
    assert_eq!(unsafe { loom_view_pointer(view, &pointer, &mut result) }, LOOM_OK, "{}", error());
    result.flags
}

#[test]
fn a_finger_on_a_row_wakes_the_app_for_the_hold_and_is_kept_until_it_is_up() {
    const FINGER: u32 = 1_000_007;
    let woken = Cell::new(0);
    unsafe {
        let view = open(HELD, &woken);
        for _ in 0..3 {
            update(view, 1.0);
        }
        let mut corners = [LoomPoint { x: 0.0, y: 0.0 }; 4];
        assert!(loom_view_corners(view, 1.0, loom_view_find(view, text("row-0")), corners.as_mut_ptr()));
        let y = (corners[0].y + corners[2].y) / 2.0;
        woken.set(0);
        let flags = touch(view, LOOM_POINTER_DOWN, FINGER, y, 2.0);
        assert_eq!(flags & (LOOM_POINTER_USED | LOOM_POINTER_KEEPS), LOOM_POINTER_USED);
        assert_eq!(woken.get(), 1, "the hold is due sooner than anything else");
        let waits = update(view, 2.0);
        assert_eq!((waits.next, waits.keeps_pointer, waits.kept_pointer), (2.0 + 0.35, false, 0));
        let held = update(view, 2.0 + 0.35);
        assert_eq!((held.next, held.keeps_pointer, held.kept_pointer), (f64::INFINITY, true, FINGER));
        let still = update(view, 3.0);
        assert_eq!(
            (still.change_count, still.keeps_pointer, still.kept_pointer),
            (0, true, FINGER),
            "every update says it"
        );
        touch(view, LOOM_POINTER_MOVE, FINGER, y + 50.0, 3.1);
        assert!(update(view, 3.1).keeps_pointer);
        let key = LoomKey {
            name: text("escape"),
            modifiers: 0,
            field: 0,
            down: true,
            repeats: false,
            sends: false,
            time: 3.2,
        };
        let mut taken = 0;
        assert_eq!(loom_view_key(view, &key, &mut taken), LOOM_OK);
        for now in [3.2, 4.0, 5.0] {
            assert!(update(view, now).keeps_pointer, "after the drag, at {now}");
        }
        woken.set(0);
        touch(view, LOOM_POINTER_UP, FINGER, y + 50.0, 5.1);
        assert_eq!(woken.get(), 1, "for the update that says it is over");
        let after = update(view, 5.1);
        assert_eq!((after.next, after.keeps_pointer, after.kept_pointer), (f64::INFINITY, false, 0));
        loom_view_free(view);
    }
}

const MENU: &str = r#"component Page {
    event menu()

    VStack(alignment: .center) {
        Rectangle().frame(width: 100, height: 40).id("row").onMenu { emit menu() }
    }.justify(.center)
}"#;

unsafe fn named(view: *mut LoomView) -> Vec<String> {
    let mut names = Vec::new();
    while let Some(event) = unsafe { loom_view_next_event(view).as_ref() } {
        if event.kind == LOOM_EVENT_NAMED {
            let name = unsafe { core::slice::from_raw_parts(event.name.data.cast::<u8>(), event.name.size) };
            names.push(String::from_utf8_lossy(name).into_owned());
        }
    }
    names
}

#[test]
fn a_finger_on_a_view_with_a_menu_wakes_the_app_for_the_hold_and_is_kept_until_it_is_up() {
    const FINGER: u32 = 1_000_007;
    let woken = Cell::new(0);
    unsafe {
        let view = open(MENU, &woken);
        for _ in 0..3 {
            update(view, 1.0);
        }
        let mut corners = [LoomPoint { x: 0.0, y: 0.0 }; 4];
        assert!(loom_view_corners(view, 1.0, loom_view_find(view, text("row")), corners.as_mut_ptr()));
        let y = (corners[0].y + corners[2].y) / 2.0;
        woken.set(0);
        touch(view, LOOM_POINTER_DOWN, FINGER, y, 2.0);
        assert_eq!(woken.get(), 1, "the hold is due sooner than anything else");
        let waits = update(view, 2.0);
        assert_eq!((waits.next, waits.keeps_pointer), (2.0 + 0.35, false));
        assert!(named(view).is_empty());
        let held = update(view, 2.0 + 0.35);
        assert_eq!((held.next, held.keeps_pointer, held.kept_pointer), (f64::INFINITY, true, FINGER));
        assert_eq!(named(view), ["menu"]);
        touch(view, LOOM_POINTER_UP, FINGER, y, 3.0);
        assert!(!update(view, 3.0).keeps_pointer);
        assert!(named(view).is_empty(), "the release opens nothing more");
        loom_view_free(view);
    }
}

#[test]
fn nothing_is_asked_while_the_app_plays_animations() {
    let woken = Cell::new(0);
    unsafe {
        let view = open(MOVING, &woken);
        let first = update(view, 1.0);
        assert_eq!(first.next, f64::INFINITY, "keyframes that repeat are the app's to play");

        assert_eq!(loom_view_send(view, 1.5, text("lift"), ptr::null(), 0), LOOM_OK);
        let lifted = update(view, 2.0);
        assert!((lifted.moving_until - 2.4).abs() < 1e-9 || lifted.moving_until == f64::INFINITY);
        assert_eq!(lifted.next, f64::INFINITY, "a move is the app's to play");
        let quiet = woken.get();
        for now in [2.1, 2.2, 2.39, 2.5, 60.0] {
            let before = allocations();
            let frame = update(view, now);
            assert_eq!(allocations() - before, 0, "at {now}");
            assert_eq!((frame.change_count, frame.removed_count), (0, 0), "at {now}");
            assert_eq!(frame.next, f64::INFINITY, "at {now}");
        }
        assert_eq!(woken.get(), quiet);

        let card = loom_view_find(view, text("card"));
        assert_eq!(loom_view_send(view, 60.5, text("hide"), ptr::null(), 0), LOOM_OK);
        let hidden = update(view, 61.0);
        let gone_at = hidden.next;
        assert!(gone_at > 61.0 && gone_at <= 61.3 + 1e-9, "next is {gone_at}");
        let quiet = woken.get();
        let waiting = update(view, 61.1);
        assert_eq!((waiting.change_count, waiting.removed_count, waiting.next), (0, 0, gone_at));
        let gone = update(view, gone_at);
        assert_eq!(removed(gone), [card]);
        assert_eq!(gone.next, f64::INFINITY);
        assert_eq!(woken.get(), quiet);
        loom_view_free(view);
    }
}

fn rows(count: usize) -> String {
    format!(
        r#"extern color card

type Person {{ id: int, name: string }}

component Page {{
    state people = range({count}).map(i => Person(id: i, name: "Person \(i)"))

    ScrollView {{
        VStack(spacing: 8, alignment: .center) {{
            for p in people key p.id {{
                HStack(spacing: 8) {{
                    Text(p.name)
                    Rectangle().frame(width: 10, height: 10).background(.card)
                        .keyframes(opacity: [1, 0.5, 1], duration: 1, repeat: .forever)
                }}
            }}
        }}
    }}
}}"#
    )
}

#[test]
fn an_update_with_nothing_to_do_allocates_nothing_whatever_the_page() {
    for count in [10, 1000] {
        let woken = Cell::new(0);
        unsafe {
            let view = open(&rows(count), &woken);
            for _ in 0..3 {
                update(view, 1.0);
            }
            let quiet = woken.get();
            let before = allocations();
            let idle = update(view, 2.0);
            assert_eq!(allocations() - before, 0, "{count} rows");
            assert!(idle.item_count > count);
            assert_eq!((idle.change_count, idle.removed_count, idle.next), (0, 0, f64::INFINITY), "{count} rows");
            assert_eq!(woken.get(), quiet);
            loom_view_free(view);
        }
    }
}

const COUNTER: &str = r#"component Page {
    state count = 0
    public func add() { count += 1 }

    VStack(spacing: 8, alignment: .center) {
        Text("\(count)").padding(8).background(#f00).cornerRadius(4).id("count")
        Text("still")
    }.justify(.center)
}"#;

#[test]
fn a_tap_that_changes_one_text_changes_only_that_text() {
    let woken = Cell::new(0);
    unsafe {
        let view = open(COUNTER, &woken);
        update(view, 1.0);
        for tap in 0..20 {
            let now = 2.0 + f64::from(tap);
            assert_eq!(loom_view_send(view, now, text("add"), ptr::null(), 0), LOOM_OK);
            let before = allocations();
            let changed = update(view, now);
            let allocated = allocations() - before;
            assert!(tap < 4 || allocated <= 7, "tap {tap} allocated {allocated} times");
            let changes = core::slice::from_raw_parts(changed.changes, changed.change_count);
            assert_eq!(changes.len(), 1, "tap {tap}");
            assert_ne!(changes[0].what & LOOM_CHANGE_CONTENT, 0, "tap {tap}");
            assert_eq!(changes[0].what & LOOM_CHANGE_STYLE, 0, "tap {tap}");
        }
        loom_view_free(view);
    }
}

const LEAVING: &str = r#"component Page {
    state shown = true
    state count = 0
    public func hide() { withAnimation(.ease(0.3)) { shown = false } }
    public func add() { count += 1 }

    VStack(alignment: .center) {
        if shown {
            Rectangle()
                .frame(width: 100, height: 20)
                .transition(.scale(from: 0.2) + .fade, .easeInOut(0.2))
                .id("card")
        }
        Text("\(count)").id("count")
    }.justify(.center)
}"#;

#[test]
fn an_input_while_an_item_leaves_wakes_the_app() {
    let woken = Cell::new(0);
    unsafe {
        let view = open(LEAVING, &woken);
        update(view, 1.0);
        assert_eq!(loom_view_send(view, 1.5, text("hide"), ptr::null(), 0), LOOM_OK);
        let hidden = update(view, 2.0);
        assert!(hidden.next > 2.0 && hidden.next < f64::INFINITY);
        let quiet = woken.get();
        assert_eq!(loom_view_send(view, 2.1, text("add"), ptr::null(), 0), LOOM_OK);
        assert_eq!(woken.get(), quiet + 1);
        loom_view_free(view);
    }
}

#[test]
fn an_update_with_nothing_to_do_allocates_nothing_on_a_page_that_animates_its_rows() {
    let woken = Cell::new(0);
    let page = r#"type PeopleItem { id: int, name: string }

component Page(people: [PeopleItem] = range(40).map(i => PeopleItem(id: i, name: "Person \(i)"))) {
    ScrollView {
        VStack(spacing: 8, alignment: .center) {
            for p in people key p.id {
                Text(p.name)
            }
        }
    }.contentAnimation(.easeOut(0.2))
}"#;
    unsafe {
        let view = open(page, &woken);
        for _ in 0..3 {
            update(view, 1.0);
        }
        for now in [2.0, 3.0, 4.0] {
            let before = allocations();
            let idle = update(view, now);
            assert_eq!(allocations() - before, 0, "at {now}");
            assert_eq!((idle.change_count, idle.removed_count, idle.next), (0, 0, f64::INFINITY), "at {now}");
        }
        loom_view_free(view);
    }
}

const REORDERED: &str = r#"type PeopleItem { id: int, name: string }

component Page {
    state people = range(40).map(i => PeopleItem(id: i, name: "Person \(i)"))

    ScrollView {
        VStack(alignment: .center) {
            for p in people key p.id {
                Text(p.name).frame(width: 200, height: 40).id("p\(p.id)")
            }
            .onMove { e =>
                people.move(
                    from: people.findIndex(item => item.id == e.key),
                    before: e.before == nil
                        ? people.count()
                        : people.findIndex(item => item.id == e.before)
                )
            }
        }
    }
}"#;

unsafe fn point(view: *mut LoomView, action: LoomPointerAction, y: f64, time: f64) {
    unsafe { press(view, action, y, time, false) }
}

unsafe fn press(view: *mut LoomView, action: LoomPointerAction, y: f64, time: f64, taken: bool) {
    let pointer = LoomPointer {
        action,
        kind: LOOM_POINTER_MOUSE,
        id: 0,
        button: LOOM_BUTTON_LEFT,
        modifiers: 0,
        clicks: 1,
        position: LoomPoint { x: 20.0, y },
        wheel: LoomPoint { x: 0.0, y: 0.0 },
        phase: 0,
        momentum: false,
        precise: false,
        taken,
        amount: 0.0,
        time,
    };
    let mut result = LoomPointerResult { flags: 0, item: 0, scroll: 0, cursor: 0 };
    assert_eq!(unsafe { loom_view_pointer(view, &pointer, &mut result) }, LOOM_OK, "{}", error());
}

#[test]
fn a_lifted_row_is_drawn_where_the_pointer_holds_it_and_idles_without_allocating() {
    let woken = Cell::new(0);
    unsafe {
        let view = open(REORDERED, &woken);
        update(view, 1.0);
        let row = loom_view_find(view, text("p1"));
        point(view, LOOM_POINTER_DOWN, 60.0, 1.0);
        update(view, 1.0);
        point(view, LOOM_POINTER_MOVE, 75.0, 1.1);
        let lifted = update(view, 1.1);
        let items = core::slice::from_raw_parts(lifted.items, lifted.item_count);
        let scroll = items.iter().find(|i| i.kind == LOOM_ITEM_SCROLL).unwrap().id;
        let item = items.iter().find(|i| i.id == row).unwrap();
        assert!(!item.lift.is_null());
        assert_eq!(((*item.lift).scroll, (*item.lift).at.y), (scroll, 55.0));
        assert_eq!(item.frame.y, 40.0, "its frame is its slot");
        for now in [2.0, 3.0] {
            update(view, now);
        }
        let before = allocations();
        let idle = update(view, 4.0);
        assert_eq!(allocations() - before, 0);
        assert_eq!((idle.change_count, idle.removed_count), (0, 0));
        point(view, LOOM_POINTER_MOVE, 76.0, 4.1);
        let before = allocations();
        let moved = update(view, 4.1);
        assert_eq!(allocations() - before, 0, "a move within its slot");
        assert_eq!(moved.change_count, 1);
        point(view, LOOM_POINTER_UP, 76.0, 4.2);
        let dropped = update(view, 4.2);
        let items = core::slice::from_raw_parts(dropped.items, dropped.item_count);
        assert!(items.iter().all(|i| i.lift.is_null()));
        loom_view_free(view);
    }
}

#[test]
fn a_press_that_the_app_took_lifts_no_row() {
    let woken = Cell::new(0);
    for taken in [false, true] {
        unsafe {
            let view = open(REORDERED, &woken);
            update(view, 1.0);
            press(view, LOOM_POINTER_DOWN, 60.0, 1.0, taken);
            point(view, LOOM_POINTER_MOVE, 75.0, 1.1);
            let moved = update(view, 1.1);
            let items = core::slice::from_raw_parts(moved.items, moved.item_count);
            assert_eq!(items.iter().any(|i| !i.lift.is_null()), !taken);
            loom_view_free(view);
        }
    }
}

unsafe fn glides(view: *mut LoomView) -> Vec<(LoomId, f64)> {
    let mut found = Vec::new();
    loop {
        let event = unsafe { loom_view_next_event(view) };
        if event.is_null() {
            return found;
        }
        let event = unsafe { &*event };
        if event.kind == LOOM_EVENT_GLIDE {
            found.push((event.item, event.to));
        }
    }
}

#[test]
fn a_glide_is_the_apps_to_play_and_its_reports_move_the_slot() {
    let woken = Cell::new(0);
    unsafe {
        let view = open(REORDERED, &woken);
        let first = update(view, 1.0);
        let items = core::slice::from_raw_parts(first.items, first.item_count);
        let scroll = items.iter().find(|i| i.kind == LOOM_ITEM_SCROLL).unwrap().id;
        let row = loom_view_find(view, text("p1"));
        point(view, LOOM_POINTER_DOWN, 60.0, 1.0);
        update(view, 1.0);
        point(view, LOOM_POINTER_MOVE, 75.0, 1.1);
        update(view, 1.1);
        point(view, LOOM_POINTER_MOVE, 399.0, 1.2);
        update(view, 1.2);
        let started = glides(view);
        assert_eq!(started.len(), 1);
        assert_eq!((started[0].0, started[0].1.round()), (scroll, 1453.0));
        for now in [2.0, 3.0] {
            update(view, now);
        }
        let before = allocations();
        let idle = update(view, 4.0);
        assert_eq!(allocations() - before, 0);
        assert_eq!(idle.next, f64::INFINITY, "the app glides without the engine");
        assert!(glides(view).is_empty());
        woken.set(0);
        assert_eq!(loom_view_scrolled(view, 4.01, scroll, 200.0, 1200.0), LOOM_OK);
        assert_eq!(woken.get(), 1, "a report wakes the app");
        let followed = update(view, 4.01);
        let items = core::slice::from_raw_parts(followed.items, followed.item_count);
        let item = items.iter().find(|i| i.id == row).unwrap();
        assert!(!item.lift.is_null());
        assert_eq!((*item.lift).at.y, 400.0 - 40.0, "still under the pointer");
        assert!(item.frame.y >= 200.0 + 400.0 - 80.0, "its slot moved with the list: {}", item.frame.y);
        assert!(glides(view).is_empty());
        point(view, LOOM_POINTER_UP, 399.0, 4.1);
        assert_eq!(glides(view), [(scroll, 0.0)]);
        loom_view_free(view);
    }
}

unsafe extern "C" fn wake_root(_: *mut c_void, _: ffi::LoomRoot) {}

#[test]
fn a_port_that_moves_every_item_allocates_no_more_for_a_longer_page_when_the_app_holds_no_frame() {
    let app = ffi::LoomApp { wake: Some(wake_root), ..unsafe { core::mem::zeroed() } };
    let environment =
        ffi::LoomEnvironment { colors: COLORS.as_ptr(), color_count: 2, ..unsafe { core::mem::zeroed() } };
    let settings = ffi::LoomRootSettings { scale: 1.0, ..unsafe { core::mem::zeroed() } };
    let allocated = |count: usize, holds: bool| unsafe {
        let page = compiled(&format!(
            "extern color card\ncomponent Page {{ VStack(spacing: 8) {{ for i in range({count}) {{ \
             Rectangle().frame(height: 10).background(.card) }} }} }}"
        ));
        let (mut context, mut root, mut port, mut update) = (ptr::null_mut(), 0, 0, ptr::null());
        assert_eq!(loom_context_create(LOOM_INTERFACE, &app, &mut context), LOOM_OK);
        assert_eq!(loom_context_environment(context, &environment), LOOM_OK);
        assert_eq!(loom_root_create(context, &settings, &mut root), LOOM_OK);
        assert_eq!(loom_port_create(context, root, page, 0, &mut port), LOOM_OK);
        let mut held = Vec::new();
        let mut last = 0;
        for round in 0..8 {
            let now = 1.0 + f64::from(round);
            assert_eq!(loom_port_resize(context, port, 400.0 + 10.0 * f64::from(round % 2), 800.0), LOOM_OK);
            let before = allocations();
            assert_eq!(loom_root_update(context, root, now, now, &mut update), LOOM_OK);
            last = allocations() - before;
            assert!((*(*update).ports).change_count >= count);
            if holds { held.push((*update).frame) } else { loom_frame_free((*update).frame) }
        }
        held.iter().for_each(|&frame| loom_frame_free(frame));
        assert_eq!(loom_context_free(context), LOOM_OK);
        loom_page_free(page);
        last
    };
    assert_eq!(allocated(10, false), allocated(200, false));
    assert!(allocated(200, true) > allocated(10, true) + 100);
}

#[test]
fn an_update_of_a_root_with_nothing_to_do_allocates_nothing() {
    let page = compiled(&rows(100));
    let app = ffi::LoomApp { wake: Some(wake_root), ..unsafe { core::mem::zeroed() } };
    let environment =
        ffi::LoomEnvironment { colors: COLORS.as_ptr(), color_count: 2, ..unsafe { core::mem::zeroed() } };
    let settings = ffi::LoomRootSettings { scale: 1.0, ..unsafe { core::mem::zeroed() } };
    let (mut context, mut root, mut update) = (ptr::null_mut(), 0, ptr::null());
    unsafe {
        assert_eq!(loom_context_create(LOOM_INTERFACE, &app, &mut context), LOOM_OK);
        assert_eq!(loom_context_environment(context, &environment), LOOM_OK);
        assert_eq!(loom_root_create(context, &settings, &mut root), LOOM_OK);
        for _ in 0..3 {
            let mut port = 0;
            assert_eq!(loom_port_create(context, root, page, 0, &mut port), LOOM_OK);
            assert_eq!(loom_port_resize(context, port, 400.0, 800.0), LOOM_OK);
        }
        for (round, now) in [1.0, 1.0, 1.0, 2.0, 3.0].into_iter().enumerate() {
            let before = allocations();
            assert_eq!(loom_root_update(context, root, now, now, &mut update), LOOM_OK);
            assert!(round == 0 || allocations() == before, "at {now}");
            loom_frame_free((*update).frame);
        }
        assert_eq!((*update).port_count, 0);
        assert_eq!(loom_context_free(context), LOOM_OK);
        loom_page_free(page);
    }
}
