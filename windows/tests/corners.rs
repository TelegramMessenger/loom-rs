#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};

use loom_windows::{BoxWay, Picture, Session, dwm_private_bytes, set_box_way};

const WAYS: [BoxWay; 3] = [BoxWay::Layers, BoxWay::Shape, BoxWay::Surface];
const SCALES: [f64; 4] = [1.0, 1.25, 1.5, 2.0];
const NOW: f64 = 1_750_000_000.0;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn output() -> PathBuf {
    let folder = root().join("target/loom-windows");
    fs::create_dir_all(&folder).unwrap();
    folder
}

struct Edges {
    over_two: usize,
    over_sixteen: usize,
    largest: u8,
    total: u64,
}

fn edges(a: &Picture, b: &Picture) -> Edges {
    let mut edges = Edges { over_two: 0, over_sixteen: 0, largest: 0, total: 0 };
    for (x, y) in a.pixels().iter().zip(b.pixels()) {
        let most = x.to_le_bytes().iter().zip(y.to_le_bytes()).map(|(p, q)| p.abs_diff(q)).max().unwrap_or(0);
        edges.largest = edges.largest.max(most);
        edges.total += u64::from(most);
        edges.over_two += usize::from(most > 2);
        edges.over_sixteen += usize::from(most > 16);
    }
    edges
}

#[test]
#[ignore]
fn corner_sharpness() {
    for page in ["pages/corners", "clips/clipped"] {
        let source = fs::read_to_string(root().join(format!("tests/drawing/{page}.loom"))).unwrap();
        let name = page.rsplit('/').next().unwrap();
        println!("{page}");
        println!("{:<8} {:>5} {:>8} {:>9} {:>8} {:>8}", "way", "scale", "over 2", "over 16", "largest", "total");
        for way in WAYS {
            set_box_way(way);
            for scale in SCALES {
                let mut session = Session::open(&source, 360.0, 640.0, scale).unwrap();
                session.update(NOW).unwrap();
                let drawn = session.capture().unwrap();
                let reference = session.reference().unwrap();
                if std::env::var_os("LOOM_WINDOWS_PICTURES").is_some() {
                    drawn.save_png(&output().join(format!("{name}-{way:?}@{scale}.drawn.png"))).unwrap();
                    reference.save_png(&output().join(format!("{name}@{scale}.reference.png"))).unwrap();
                }
                let e = edges(&drawn, &reference);
                println!(
                    "{:<8} {:>5} {:>8} {:>9} {:>8} {:>8}",
                    format!("{way:?}"),
                    scale,
                    e.over_two,
                    e.over_sixteen,
                    e.largest,
                    e.total
                );
            }
        }
    }
    set_box_way(BoxWay::Surface);
}

fn rows(count: usize) -> String {
    format!(
        "title \"Rows\"\nVStack(spacing: 0) {{\n    for i in range({count}) key i {{\n        HStack(spacing: 8) {{\n            \
         Rect().frame(width: 40, height: 40).fill(\"#5c6bc0\").cornerRadius(20)\n            \
         Rect().frame(width: 200, height: 14).fill(\"#eeeeee\").cornerRadius(4)\n            \
         Rect().frame(width: 28, height: 18).fill(\"#1e88e5\").cornerRadius(9).border(\"#ffffff\", width: 1.5)\n        \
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
fn cost_on_1000_rows() {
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
        set_box_way(way);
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
    set_box_way(BoxWay::Surface);
}
