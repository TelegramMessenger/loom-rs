#![cfg(windows)]

use loom_engine::ffi::{LOOM_VALUE_BOOL, LoomValue, LoomValueAs};
use loom_windows::{Session, SpringWay, dwm_private_bytes, set_spring_way};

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

fn grid(animation: &str) -> String {
    format!(
        r"// converted
component Page(on: bool = false) {{
    VStack(spacing: 1) {{
        for r in range(40) {{
            HStack(spacing: 1) {{
                for c in range(25) {{
                    Rectangle()
                        .frame(width: 12, height: 14)
                        .fill(#1e88e5)
                        .offset(x: on ? 6 : 0, y: on ? 3 : 0)
                        .animation({animation}, for: .all)
                }}
            }}
        }}
    }}
}}"
    )
}

fn settle() {
    std::thread::sleep(std::time::Duration::from_millis(1500));
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

#[test]
#[ignore]
fn spring_cost_on_1000_items() {
    let ways: [(&str, SpringWay, u32); 6] = [
        ("none", SpringWay::Expression, 0),
        ("keys 64", SpringWay::Keys, 64),
        ("keys 256", SpringWay::Keys, 256),
        ("keys 1024", SpringWay::Keys, 1024),
        ("keys, fitted", SpringWay::Keys, 0),
        ("expression", SpringWay::Expression, 0),
    ];
    let on = LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: true } };
    let mut rows = vec![[const { Vec::new() }; 7]; ways.len()];
    for _ in 0..3 {
        for (i, &(name, way, steps)) in ways.iter().enumerate() {
            set_spring_way(way, steps);
            let animation = if name == "none" { ".linear(0)" } else { ".spring(duration: 0.628, bounce: 0.9)" };
            let page = grid(animation);
            settle();
            let before = private_bytes();
            let dwm_before = dwm_private_bytes();
            let mut session = Session::open(&page, 360.0, 640.0, 1.5).unwrap();
            session.update(NOW).unwrap();
            session.capture().unwrap();
            let created = session.created_count();
            session.set("on", &on).unwrap();
            session.update(NOW + 1.0).unwrap();
            let row = &mut rows[i];
            row[0].push(session.apply_seconds() * 1000.0);
            row[1].push((session.created_count() - created) as f64);
            let play = session.play(3.0).unwrap();
            row[2].push((private_bytes() as f64 - before as f64) / 1_048_576.0);
            row[3].push((dwm_private_bytes() as f64 - dwm_before as f64) / 1_048_576.0);
            row[4].push(play.frames as f64);
            row[5].push(play.dwm_seconds * 1000.0 / 3.0);
            row[6].push(play.own_seconds * 1000.0 / 3.0);
        }
    }
    println!(
        "{:<12} {:>9} {:>8} {:>10} {:>8} {:>7} {:>9} {:>9}",
        "way", "apply ms", "created", "memory MB", "DWM MB", "frames", "DWM ms/s", "own ms/s"
    );
    for (i, &(name, _, _)) in ways.iter().enumerate() {
        let r = &mut rows[i];
        println!(
            "{:<12} {:>9.2} {:>8} {:>10.1} {:>8.1} {:>7} {:>9.1} {:>9.1}",
            name,
            median(&mut r[0]),
            median(&mut r[1]),
            median(&mut r[2]),
            median(&mut r[3]),
            median(&mut r[4]),
            median(&mut r[5]),
            median(&mut r[6])
        );
    }
    set_spring_way(SpringWay::Expression, 0);
}
