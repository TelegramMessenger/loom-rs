#![cfg(windows)]

use std::path::Path;

use loom_engine::ffi::{LOOM_VALUE_BOOL, LoomValue, LoomValueAs};
use loom_windows::{Session, dwm_private_bytes};

const NOW: f64 = 1_750_000_000.0;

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
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    counters.private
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
    let before = private_bytes();
    let dwm_before = dwm_private_bytes();
    let cycles = 40;
    for _ in 0..cycles {
        session.reopen().unwrap();
    }
    let grown = private_bytes() as f64 - before as f64;
    let dwm_grown = dwm_private_bytes() as f64 - dwm_before as f64;
    println!(
        "after {cycles} views closed: {:.2} MB more here, {:.2} MB more in DWM",
        grown / 1_048_576.0,
        dwm_grown / 1_048_576.0
    );
    assert!(grown < 1_048_576.0, "{cycles} closed views left {:.2} MB behind", grown / 1_048_576.0);
    session.check_against_fresh().unwrap();
}
