#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};

use loom_engine::ffi::{LOOM_VALUE_BOOL, LOOM_VALUE_INT, LoomValue, LoomValueAs};
use loom_windows::{Controls, Picture, Session, compare_near, dwm_private_bytes, set_removable_device};

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 640.0;
const NOW: f64 = 1_750_000_000.0;
const TOLERANCE: u8 = 2;
const MOTION_TOLERANCE: u8 = 3;
const HAIRLINE_TOLERANCE: u8 = 24;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn pages(folders: &[&str]) -> Vec<PathBuf> {
    let mut pages = Vec::new();
    for folder in folders {
        let mut found: Vec<PathBuf> = fs::read_dir(root().join("tests/drawing").join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "loom"))
            .collect();
        found.sort();
        pages.extend(found);
    }
    pages
}

fn open(source: &str, scale: f64) -> Session {
    loom_windows::image_folder(&root().join("tests/drawing/images"));
    Session::open(source, WIDTH, HEIGHT, scale).unwrap()
}

fn boolean(value: bool) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: value } }
}

fn integer(value: i64) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_INT, as_: LoomValueAs { integer: value } }
}

fn differs(session: &mut Session, name: &str, tolerance: u8) -> Option<String> {
    let drawn = session.capture().unwrap_or_else(|e| panic!("{name}: the capture failed: {e}"));
    let reference = session.reference().unwrap_or_else(|e| panic!("{name}: the reference failed: {e}"));
    let difference = compare_near(&drawn, &reference, tolerance)?;
    let folder = root().join("target/loom-windows");
    fs::create_dir_all(&folder).unwrap();
    let save = |picture: &Picture, kind: &str| picture.save_png(&folder.join(format!("{name}.{kind}.png"))).unwrap();
    save(&drawn, "drawn");
    save(&reference, "reference");
    Some(format!("{name}: {} pixels differ, by up to {}", difference.pixels, difference.largest))
}

fn stem(path: &Path) -> String {
    path.file_stem().unwrap().to_string_lossy().into_owned()
}

#[test]
fn a_lost_device_draws_every_surface_again() {
    set_removable_device(true);
    let mut failures = Vec::new();
    for page in pages(&["pages", "edges", "text"]) {
        let name = format!("lost {}", stem(&page));
        let mut session = open(&fs::read_to_string(&page).unwrap(), 1.5);
        let repaints = session.repaint_count();
        assert!(session.lose_device(), "{name}: the device was not removed");
        session.recover().unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(session.repaint_count(), repaints + 1, "{name}: the renderer did not draw again");
        session.check_against_fresh().unwrap_or_else(|e| panic!("{name}: {e}"));
        failures.extend(differs(&mut session, &name, TOLERANCE));
    }

    let source = fs::read_to_string(root().join("tests/drawing/pages/rectangles.loom")).unwrap();
    let mut session = open(&source, 1.25);
    let repaints = session.repaint_count();
    assert!(session.lose_device());
    session.set("rows", &integer(5)).unwrap();
    session.set("flip", &boolean(true)).unwrap();
    session.update(NOW).unwrap();
    session.recover().unwrap();
    assert!(session.repaint_count() > repaints, "a change after the loss did not draw again");
    session.check_against_fresh().unwrap();
    failures.extend(differs(&mut session, "lost while changing", TOLERANCE));

    let mut session = open("Segments(titles: [\"One\", \"Two\"], selected: 1).frame(width: 200)", 1.5);
    session.set_controls(Controls::default()).unwrap();
    let before = session.capture().unwrap();
    assert!(session.lose_device());
    session.recover().unwrap();
    assert!(compare_near(&session.capture().unwrap(), &before, 0).is_none(), "the titles of a control are not back");
    set_removable_device(false);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_new_scale_draws_what_a_view_opened_at_it_draws() {
    let mut failures = Vec::new();
    for page in pages(&["pages", "edges", "hairlines", "text"]) {
        let tolerance = if page.parent().is_some_and(|folder| folder.ends_with("hairlines")) {
            HAIRLINE_TOLERANCE
        } else {
            TOLERANCE
        };
        let mut session = open(&fs::read_to_string(&page).unwrap(), 1.0);
        for scale in [1.5, 2.0, 1.25, 1.0] {
            let name = format!("rescaled {}@{scale}", stem(&page));
            session.rescale(scale).unwrap_or_else(|e| panic!("{name}: {e}"));
            session.check_against_fresh().unwrap_or_else(|e| panic!("{name}: {e}"));
            failures.extend(differs(&mut session, &name, tolerance));
        }
    }
    for page in pages(&["motion"]) {
        let mut session = open(&fs::read_to_string(&page).unwrap(), 1.0);
        session.update(NOW).unwrap();
        session.set("on", &boolean(true)).unwrap();
        session.update(NOW + 1.0).unwrap();
        for (moment, scale) in [(0.06, 1.5), (0.2, 2.0), (0.45, 1.25)] {
            let name = format!("rescaled {}@{scale}+{moment}", stem(&page));
            session.seek(NOW + 1.0 + moment).unwrap();
            session.rescale(scale).unwrap_or_else(|e| panic!("{name}: {e}"));
            session.check_against_fresh().unwrap_or_else(|e| panic!("{name}: {e}"));
            failures.extend(differs(&mut session, &name, MOTION_TOLERANCE));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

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
    let mut session = open(&rows(300), 1.5);
    session.set("on", &boolean(true)).unwrap();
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

#[test]
fn items_that_moved_together_stay_where_they_are_after_the_clock_starts_again() {
    let source = r##"title "Clock"
state on = false
VStack(spacing: 8, alignment: .leading) {
    Rect().frame(width: 40, height: 40).background("#c00000").offset(x: on ? 200 : 0).animation(duration: 0.5)
    Rect().frame(width: 40, height: 40).background("#0000c0").offset(x: on ? 200 : 0).animation(duration: 0.5)
}.frame(width: 320, height: 200)
"##;
    let mut session = open(source, 1.0);
    session.update(NOW).unwrap();
    session.set("on", &boolean(true)).unwrap();
    session.update(NOW + 1.0).unwrap();
    for later in [1.2, 3.0, 70.0, 70.2, 140.0] {
        session.update(NOW + later).unwrap();
        let wrong = differs(&mut session, "clock-again", MOTION_TOLERANCE);
        assert!(wrong.is_none(), "{later} s: {}", wrong.unwrap());
    }
}

#[test]
fn a_moving_item_that_changes_does_not_show_its_start_again() {
    let source = r##"title "Change"
state on = false
state dim = false
VStack(spacing: 8, alignment: .leading) {
    Rect().frame(width: 40, height: 40).background("#c00000").opacity(dim ? 0.5 : 1).offset(x: on ? 200 : 0).animation(duration: 1, curve: "linear")
    Rect().frame(width: 40, height: 40).background("#0000c0").cornerRadius(dim ? 10 : 0).offset(x: on ? 200 : 0).animation(duration: 2, curve: "linear")
}.frame(width: 320, height: 200)
"##;
    let mut session = open(source, 1.0);
    session.update(NOW).unwrap();
    session.set("on", &boolean(true)).unwrap();
    session.update(NOW + 1.0).unwrap();
    session.update(NOW + 1.5).unwrap();
    session.set("dim", &boolean(true)).unwrap();
    session.update(NOW + 1.6).unwrap();
    let wrong = differs(&mut session, "change", MOTION_TOLERANCE);
    assert!(wrong.is_none(), "{}", wrong.unwrap());
}
