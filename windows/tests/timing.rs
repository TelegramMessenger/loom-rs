#![cfg(windows)]

use loom_engine::ffi::{LOOM_VALUE_BOOL, LoomValue, LoomValueAs};
use loom_windows::{Session, next_frame, now, refresh_period, utc_at};

mod older;

const POINT: f64 = 0.1;
const SIZE: [f64; 2] = [400.0, 100.0];

fn steady() -> f64 {
    let mut last = refresh_period();
    let mut same = 0;
    for _ in 0..160 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let period = refresh_period();
        same = if (period - last).abs() < 2e-7 { same + 1 } else { 0 };
        last = period;
        if same >= 10 {
            break;
        }
    }
    last
}

fn on(value: bool) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: value } }
}

#[test]
#[ignore = "needs a compositor that is not dropping frames"]
fn the_clock_maps_each_mark_to_the_target_time_of_its_frame() {
    let page = "// converted\ncomponent Page { VStack { Rectangle().frame(width: 10, height: 10) } }";
    let mut session = Session::open(page, 100.0, 100.0, 1.0).unwrap();
    session.update(now()).unwrap();
    steady();
    assert!(session.live(1.5), "the clock did not anchor");
    let marks = session.anchor_marks(20, 0.1);
    assert_eq!(marks.len(), 20);
    let period = marks[0].value * 1000.0;
    let errors: Vec<f64> = marks.iter().map(|m| m.at * 1000.0).collect();
    println!("period {period:.4} ms, mark errors in ms: {errors:.3?}");
    let late = errors.iter().filter(|e| e.abs() > period * 0.5).count();
    let off: Vec<f64> = errors.iter().map(|e| e - (e / period).round() * period).collect();
    println!(
        "{late} of 20 marks landed in a later frame; off their frame's target time by at most {:.3} ms",
        off.iter().fold(0.0_f64, |a, b| a.max(b.abs()))
    );
    assert!(
        off.iter().all(|e| e.abs() <= 0.25),
        "marks are off their frame's target time by more than 0.25 ms: {off:.3?}"
    );
}

#[test]
fn the_time_of_day_is_that_of_the_moment_asked_for() {
    let apart = |ahead: f64| {
        let at = now() + ahead;
        utc_at(at) - at
    };
    let today = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() - now();
    for ahead in [0.0, 0.004, 0.033, 10.0] {
        let off = (0..20).map(|_| (apart(ahead) - today).abs()).fold(f64::INFINITY, f64::min);
        assert!(off < 0.001, "{} ms off, {ahead} s ahead", off * 1000.0);
    }
}

#[test]
fn the_next_frame_is_never_in_the_past() {
    for _ in 0..100 {
        let before = now();
        let next = next_frame();
        assert!(next >= before, "{} ms behind", (before - next) * 1000.0);
        assert!(next - now() < 0.2, "{} ms ahead", (next - now()) * 1000.0);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

struct Case {
    name: &'static str,
    item: &'static str,
    probe: &'static str,
    model: &'static str,
    tolerance: f64,
    seconds: f64,
    keyed: bool,
}

const CASES: [Case; 5] = [
    Case {
        name: "bezier",
        item: "Rectangle().frame(width: 20, height: 20).offset(x: on ? 100 : 0).animation(.easeInOut(0.5), for: .all)",
        probe: "v.Offset.X",
        model: "offset.x",
        tolerance: POINT,
        seconds: 0.8,
        keyed: true,
    },
    Case {
        name: "spring",
        item: "Rectangle().frame(width: 20, height: 20).offset(x: on ? 100 : 0).animation(.spring(duration: 0.5, bounce: 0.3), for: .all)",
        probe: "v.Offset.X",
        model: "offset.x",
        tolerance: POINT,
        seconds: 1.1,
        keyed: false,
    },
    Case {
        name: "key frames",
        item: "Rectangle().frame(width: 20, height: 20).keyframes(x: [0, 80, 30, 100], times: [0, 0.3, 0.6, 1], duration: 0.6, curve: .easeInOut, restart: on)",
        probe: "v.Offset.X",
        model: "offset.x",
        tolerance: POINT,
        seconds: 0.9,
        keyed: true,
    },
    Case {
        name: "width",
        item: "Rectangle().frame(width: on ? 140 : 40, height: 20).animation(.spring(duration: 0.5), for: .all)",
        probe: "v.Size.X",
        model: "width",
        tolerance: POINT,
        seconds: 1.1,
        keyed: false,
    },
    Case {
        name: "opacity",
        item: "Rectangle().frame(width: 20, height: 20).opacity(on ? 0.2 : 1).animation(.spring(duration: 0.5), for: .all)",
        probe: "v.Opacity",
        model: "opacity",
        tolerance: 0.002,
        seconds: 1.1,
        keyed: false,
    },
];

const OLD_KEY_FRAMES_WITH_CURVES: [Case; 2] = [
    Case {
        name: "curved key frames",
        item: "Rect().frame(width: 20, height: 20).keyframes(x: [0, 80, 30, 100], times: [0, 0.3, 0.6, 1], curves: [\"easeIn\", \"linear\", \"easeOut\"], duration: 0.6, restart: on)",
        probe: "v.Offset.X",
        model: "offset.x",
        tolerance: POINT,
        seconds: 0.9,
        keyed: true,
    },
    Case {
        name: "spring key frames",
        item: "Rect().frame(width: 20, height: 20).keyframes(x: [0, 300, 150], curves: [\"bouncy\", \"linear\"], duration: 0.8, restart: on)",
        probe: "v.Offset.X",
        model: "offset.x",
        tolerance: POINT,
        seconds: 1.1,
        keyed: true,
    },
];

fn page(case: &Case) -> String {
    format!("// converted\ncomponent Page(on: bool = false) {{\n    VStack {{ {} }}\n}}\n", case.item)
}

fn old_page(case: &Case) -> String {
    format!("title \"Timing\"\nstate on = false\nVStack {{\n    {}\n}}\n", case.item)
}

struct Outcome {
    period: f64,
    frames: usize,
    worst: f64,
    worst_at: f64,
    first: &'static str,
    late: usize,
    error: Option<String>,
}

fn play(case: &Case, page: &str) -> Outcome {
    let mut session = if page.starts_with("title") {
        older::open("drawing_timing", page, SIZE, 1.0).unwrap()
    } else {
        Session::open(page, SIZE[0], SIZE[1], 1.0).unwrap()
    };
    session.update(now()).unwrap();
    let period = steady();
    assert!(session.live(0.4), "{}: the clock did not anchor", case.name);
    session.set("on", &on(true)).unwrap();
    let start = next_frame();
    session.update(start).unwrap();
    let samples = session.probe(1, case.probe, case.seconds).unwrap_or_else(|e| panic!("{}: {e}", case.name));
    let rest = session.model(1, case.model, start + 100.0).unwrap();
    let last = samples.last().unwrap().value;
    let before = samples.iter().rfind(|s| s.at < start - period * 0.25).map(|s| s.value);
    let mut expect = |at: f64| session.model(1, case.model, at).unwrap() - rest + last;
    let mut outcome = Outcome {
        period: refresh_period(),
        frames: 0,
        worst: 0.0,
        worst_at: 0.0,
        first: "on time",
        late: 0,
        error: None,
    };
    for sample in samples.iter().filter(|s| s.at >= start - period * 0.25) {
        let error = (sample.value - expect(sample.at)).abs();
        if sample.at < start + period * 0.5 {
            if error > case.tolerance {
                let near = |value: f64| (sample.value - value).abs() <= case.tolerance;
                outcome.first = if near(expect(sample.at + period)) {
                    "a frame ahead"
                } else if near(expect(sample.at - period)) || before.is_some_and(near) {
                    "a frame late"
                } else {
                    outcome.error = Some(format!("the first frame shows {}, off by {error}", sample.value));
                    "off"
                };
            }
            continue;
        }
        let previous = samples.iter().take_while(|s| s.at < sample.at).last().map_or(sample.at, |s| s.at);
        if case.keyed && error > case.tolerance && sample.at - previous > period * 1.5 {
            let lagged = (sample.value - expect(previous + period)).abs();
            if lagged <= case.tolerance {
                outcome.late += 1;
                outcome.frames += 1;
                continue;
            }
        }
        if error > outcome.worst {
            outcome.worst = error;
            outcome.worst_at = sample.at - start;
        }
        outcome.frames += 1;
    }
    if outcome.frames < 20 || outcome.worst > case.tolerance {
        outcome.error.get_or_insert(format!("{} frames, worst {}", outcome.frames, outcome.worst));
    }
    outcome
}

#[test]
#[ignore = "needs a compositor that is not dropping frames"]
fn live_animations_match_the_model_from_one_frame_after_their_start() {
    let mut failures = Vec::new();
    let new = CASES.iter().map(|case| (case, page(case)));
    let old = OLD_KEY_FRAMES_WITH_CURVES.iter().map(|case| (case, old_page(case)));
    for (case, page) in new.chain(old) {
        let mut outcome = play(case, &page);
        for _ in 0..2 {
            let period = steady();
            if outcome.error.is_none() || (outcome.period - period).abs() < period * 0.01 {
                break;
            }
            outcome = play(case, &page);
        }
        println!(
            "{:<18} {:>4} frames at {:.3} ms, worst {:.5} at {:.1} ms, first frame {}, {} a frame late after a drop",
            case.name,
            outcome.frames,
            outcome.period * 1000.0,
            outcome.worst,
            outcome.worst_at * 1000.0,
            outcome.first,
            outcome.late
        );
        if let Some(error) = outcome.error {
            failures.push(format!("{}: {error}", case.name));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
