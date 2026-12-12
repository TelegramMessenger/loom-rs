use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::Value;
use loom_page::machine::{Machine, Program};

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

const PAGE: &str = r#"
title "Scalars"
state n = 7
state x = 2.5
state on = true
state rocks = map(range(12), i => [x: i * 8.0, y: i % 4 * 13.0])
state p = [x: 1.5, y: 2]

VStack(spacing: n * 2) {
    if on && n % 3 == 1 { Spacer() }
    if p.x + p.y > x { Spacer() }
    if n > 5 ? x < 3.0 : on { Spacer() }
    if p.z == null { Spacer() }
    if count(rocks, r => r.x > x) > 3 { Spacer() }
    if any(rocks, r => (p.x - r.x) * (p.x - r.x) + (p.y - r.y) * (p.y - r.y) < 16) { Spacer() }
    if sum(rocks, r => r.y) > 10 { Spacer() }
    if all(rocks, r => r.y >= 0) { Spacer() }
    Spacer().frame(width: x * 4 + 1, height: abs(-n))
}
"#;

#[test]
fn numbers_bools_and_null_allocate_nothing() {
    let libraries = Libraries::standard();
    let options = Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false };
    let document = compile(PAGE, &options).unwrap().document;
    let program = Program::prepare(&document.exprs);
    let mut machine = Machine::new(&program);
    let slots: Vec<Value> = document.state.iter().map(|s| s.initial.clone()).collect();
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
