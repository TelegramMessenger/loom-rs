#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};

use loom_windows::{PathWay, Picture, Session, compare_near, dwm_private_bytes, image_folder, set_path_way};

const WAYS: [PathWay; 2] = [PathWay::Shape, PathWay::Surface];
const SCALES: [f64; 4] = [1.0, 1.25, 1.5, 2.0];
const NOW: f64 = 1_750_000_000.0;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn plain(a: &Picture, b: &Picture) -> (usize, usize, u8) {
    let mut out = (0, 0, 0);
    for (x, y) in a.pixels().iter().zip(b.pixels()) {
        let most = x.to_le_bytes().iter().zip(y.to_le_bytes()).map(|(p, q)| p.abs_diff(q)).max().unwrap_or(0);
        out.0 += usize::from(most > 2);
        out.1 += usize::from(most > 16);
        out.2 = out.2.max(most);
    }
    out
}

#[test]
#[ignore]
fn path_sharpness() {
    image_folder(&root().join("tests/drawing/images"));
    for page in ["edges/paths", "hairlines/hairlines"] {
        let source = fs::read_to_string(root().join(format!("tests/drawing/{page}.loom"))).unwrap();
        println!("{page}");
        println!(
            "{:<8} {:>5} {:>8} {:>9} {:>8} {:>13}",
            "way", "scale", "over 2", "over 16", "largest", "largest near"
        );
        for way in WAYS {
            set_path_way(way);
            for scale in SCALES {
                let mut session = Session::open(&source, 360.0, 640.0, scale).unwrap();
                session.update(NOW).unwrap();
                let drawn = session.capture().unwrap();
                let reference = session.reference().unwrap();
                let (over_two, over_sixteen, largest) = plain(&drawn, &reference);
                let near = compare_near(&drawn, &reference, 0).map_or(0, |d| d.largest);
                println!(
                    "{:<8} {:>5} {:>8} {:>9} {:>8} {:>13}",
                    format!("{way:?}"),
                    scale,
                    over_two,
                    over_sixteen,
                    largest,
                    near
                );
            }
        }
    }
    set_path_way(PathWay::Shape);
}

fn rows(count: usize) -> String {
    let unique = std::env::var_os("LOOM_WINDOWS_UNIQUE").is_some();
    let (star, curve, check) = if unique {
        (
            "24 + i % 40, height: 24 + i / 40 % 25",
            "120 + i % 97, height: 14 + i / 97 % 11",
            "14 + i % 30, height: 11 + i / 30 % 34",
        )
    } else {
        ("24, height: 24", "120, height: 14", "14, height: 11")
    };
    format!(
        "title \"Rows\"\nVStack(spacing: 0) {{\n    for i in range({count}) key i {{\n        HStack(spacing: 8) {{\n            \
         Rect(\"M20 0 L26 14 L40 14 L29 23 L33 38 L20 29 L7 38 L11 23 L0 14 L14 14 Z\").frame(width: {star}).fill(\"#fdd835\")\n            \
         Rect(\"M0 10 C10 0 30 0 40 10 S70 20 80 10\").frame(width: {curve}).border(\"#1e88e5\", width: 2)\n            \
         Rect(\"M0 6 L5 11 L14 0\").frame(width: {check}).border(\"#43a047\", width: 2).lineCap(\"round\").lineJoin(\"round\")\n        \
         }}.padding(6)\n    }}\n}}\n"
    )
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

#[test]
#[ignore]
fn path_cost_on_1000_rows() {
    let page = rows(1000);
    let empty = rows(1);
    let median = |values: &mut Vec<f64>| {
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    };
    let only = std::env::var("LOOM_WINDOWS_WAY").ok();
    println!("{:<8} {:>9} {:>9} {:>9} {:>9}", "way", "apply ms", "visuals", "created", "surfaces");
    for way in WAYS {
        if only.as_ref().is_some_and(|name| *name != format!("{way:?}")) {
            continue;
        }
        set_path_way(way);
        let mut warm = Session::open(&empty, 360.0, 640.0, 1.5).unwrap();
        warm.capture().unwrap();
        let mut apply = Vec::new();
        let mut counts = (0, 0, 0);
        for _ in 0..7 {
            let session = Session::open(&page, 360.0, 640.0, 1.5).unwrap();
            apply.push(session.apply_seconds() * 1000.0);
            counts = (session.visual_count(), session.created_count(), session.surface_count());
        }
        println!(
            "{:<8} {:>9.2} {:>9} {:>9} {:>9}",
            format!("{way:?}"),
            median(&mut apply),
            counts.0,
            counts.1,
            counts.2
        );
        if only.is_some() {
            let before = private_bytes();
            let dwm_before = dwm_private_bytes();
            let mut session = Session::open(&page, 360.0, 640.0, 1.5).unwrap();
            let after = private_bytes();
            session.capture().unwrap();
            let dwm_after = dwm_private_bytes();
            println!(
                "memory {:.1} MB, DWM {:.1} MB",
                (after as f64 - before as f64) / 1_048_576.0,
                (dwm_after as f64 - dwm_before as f64) / 1_048_576.0
            );
        }
    }
    set_path_way(PathWay::Shape);
}
