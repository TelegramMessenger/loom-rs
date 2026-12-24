use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::look::Theme;
use loom_page::view::{Logic, View};

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    static LIVE: Cell<isize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.with(|n| n.set(n.get() + 1));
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

const GLIDING: &str = r#"
state on = false
VStack(alignment: .leading, spacing: 0) {
    VStack(alignment: .leading, spacing: 0) {
        for i in range(1000) key i { Rect().fill("red").frame(width: 20, height: 4) }
    }.frame(width: on ? 200 : 100).animation(duration: 1)
    Spacer()
}
"#;

fn opened(right_to_left: bool) -> View {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(GLIDING, &options).unwrap().document;
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.resize(300.0, 400.0, 1.0);
    view.set_theme(Theme { right_to_left, ..Theme::default() });
    view.update(0.0);
    view.update(0.5);
    view
}

#[test]
fn a_glide_leaves_as_little_behind_from_right_to_left() {
    let [ltr, rtl] = [false, true].map(|right_to_left| {
        let mut view = opened(right_to_left);
        let before = LIVE.with(Cell::get);
        for (at, on) in [(1.0, true), (1.5, false), (1.7, true)] {
            view.set(view.slot("on").unwrap(), on.into());
            view.update(at);
        }
        for at in [5.0, 6.0, 7.0] {
            view.update(at);
        }
        LIVE.with(Cell::get) - before
    });
    println!("a glide of 1,000 children leaves {ltr} bytes, and {rtl} from right to left");
    assert!(rtl <= ltr + 8_192, "{rtl} bytes, but {ltr} from left to right");
}

#[test]
fn an_update_with_nothing_to_do_allocates_nothing_while_a_container_glides() {
    for right_to_left in [false, true] {
        let mut view = opened(right_to_left);
        view.set(view.slot("on").unwrap(), true.into());
        view.update(1.0);
        for at in [1.1, 1.2, 1.3] {
            let before = ALLOCATIONS.with(Cell::get);
            view.update(at);
            let allocations = ALLOCATIONS.with(Cell::get) - before;
            assert_eq!(allocations, 0, "at {at}, from right to left: {right_to_left}");
            assert!(view.drawing().unwrap().changes().is_empty());
        }
    }
}
