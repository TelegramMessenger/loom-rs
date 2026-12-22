#![cfg(windows)]

use std::path::Path;

use loom_engine::ffi::{LOOM_VALUE_BOOL, LoomValue, LoomValueAs};
use loom_windows::{Session, dwm_private_bytes};

const NOW: f64 = 1_750_000_000.0;
const MB: f64 = 1_048_576.0;
const VIEWS_APART: usize = 40;
const AVERAGED_VIEWS: usize = 20;
const ROUNDS: usize = 3;
const PROCESS_LIMIT: f64 = 0.7 * MB;
const HEAP_LIMIT: f64 = 0.1 * MB;

fn private_bytes() -> usize {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged: usize,
        quota_paged: usize,
        quota_peak_nonpaged: usize,
        quota_nonpaged: usize,
        pagefile: usize,
        peak_pagefile: usize,
        private: usize,
    }
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, size: u32) -> i32;
    }
    let mut counters = Counters { cb: size_of::<Counters>() as u32, ..Default::default() };
    assert_ne!(unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) }, 0);
    counters.private
}

fn heap_bytes_in_use() -> usize {
    #[repr(C)]
    #[derive(Default)]
    struct Summary {
        cb: u32,
        allocated: usize,
        committed: usize,
        reserved: usize,
        max_reserve: usize,
    }
    unsafe extern "system" {
        fn GetProcessHeap() -> isize;
        fn HeapSummary(heap: isize, flags: u32, summary: *mut Summary) -> i32;
    }
    let mut summary = Summary { cb: size_of::<Summary>() as u32, ..Default::default() };
    assert_ne!(unsafe { HeapSummary(GetProcessHeap(), 0, &mut summary) }, 0);
    summary.allocated
}

struct Memory {
    process: f64,
    heap: f64,
}

fn average(session: &mut Session) -> Memory {
    let mut memory = Memory { process: 0.0, heap: 0.0 };
    for _ in 0..AVERAGED_VIEWS {
        session.reopen().unwrap();
        memory.process += private_bytes() as f64 / AVERAGED_VIEWS as f64;
        memory.heap += heap_bytes_in_use() as f64 / AVERAGED_VIEWS as f64;
    }
    memory
}

fn growth(session: &mut Session) -> Memory {
    let before = average(session);
    for _ in AVERAGED_VIEWS..VIEWS_APART {
        session.reopen().unwrap();
    }
    let after = average(session);
    Memory { process: after.process - before.process, heap: after.heap - before.heap }
}

fn rows(count: usize) -> String {
    let mut source = String::from("title \"Rows\"\nstate on = false\nScroll {\n    VStack(spacing: 2) {\n");
    for i in 0..count {
        source += &format!(
            "        HStack(spacing: 4) {{\n            \
             Rect().frame(width: 24, height: 24).background(\"#{:06x}\").cornerRadius(12).shadow(radius: 3)\n            \
             Rect().frame(width: on ? 160 : 120, height: 12).gradient(colors: [\"#ff0000\", \"#0000ff\"], angle: {}).animation(.smooth)\n            \
             Image(\"icon\").frame(width: 16, height: 16).foreground(on ? \"#e53935\" : \"#1e88e5\").animation(0.3)\n            \
             Rect(\"M0 0 L12 0 L6 10 Z\").frame(width: 12, height: 10).fill(\"#6d4c41\").border(\"#000000\", width: 1)\n            \
             Rect().frame(width: 40, height: 16).background(\"#ffffff\").border(\"#43a047\", width: on ? 3 : 1).cornerRadius(4).animation(.bouncy)\n            \
             Text(on ? \"Row {i}, on\" : \"Row {i}\").foreground(on ? \"#e53935\" : \"#1e88e5\")\n        \
             }}\n",
            (i as u64).wrapping_mul(2_654_435_761) & 0xffffff,
            i % 90
        );
    }
    source += "    }\n}\n";
    source
}

#[test]
fn a_closed_view_frees_what_it_held() {
    loom_windows::image_folder(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/drawing/images"));
    let mut session = Session::open(&rows(300), 360.0, 640.0, 1.5).unwrap();
    session.set("on", &LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: true } }).unwrap();
    session.update(NOW).unwrap();
    session.seek(NOW + 0.1).unwrap();
    for _ in 0..5 {
        session.reopen().unwrap();
    }
    session.capture().unwrap();
    for _ in 0..10 {
        session.reopen().unwrap();
    }
    let dwm_before = dwm_private_bytes() as f64;
    let mut smallest_heap = f64::MAX;
    let (mut rounds, mut quiet, mut grew) = (0, 0, 0);
    while rounds < ROUNDS && ((quiet < 2 && grew < 2) || smallest_heap >= HEAP_LIMIT) {
        rounds += 1;
        let grown = growth(&mut session);
        println!(
            "round {rounds}, after {VIEWS_APART} closed views: {:.3} MB more in the process, {:.3} MB more in use on its heap",
            grown.process / MB,
            grown.heap / MB
        );
        if grown.process < PROCESS_LIMIT {
            quiet += 1;
        } else {
            grew += 1;
        }
        smallest_heap = smallest_heap.min(grown.heap);
    }
    println!(
        "{rounds} of at most {ROUNDS} rounds, {:.2} MB more in DWM after {} closed views",
        (dwm_private_bytes() as f64 - dwm_before) / MB,
        rounds * (VIEWS_APART + AVERAGED_VIEWS)
    );
    assert!(
        grew < 2,
        "in {grew} of {rounds} rounds, {VIEWS_APART} closed views left {:.1} MB or more of the process's memory behind",
        PROCESS_LIMIT / MB
    );
    assert!(
        smallest_heap < HEAP_LIMIT,
        "in every round, {VIEWS_APART} closed views left {:.3} MB or more in use on the heap",
        smallest_heap / MB
    );
    session.check_against_fresh().unwrap();
}
