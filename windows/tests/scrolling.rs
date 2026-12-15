#![cfg(windows)]

use std::fs;
use std::path::Path;

use loom_engine::ffi::{LOOM_VALUE_INT, LoomValue, LoomValueAs};
use loom_windows::{Picture, Push, Session, compare_near, set_settles};

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 600.0;
const TOLERANCE: u8 = 2;

const ROWS: &str = r##"title "Rows"
state rows = range(1000)
on above(count) { rows = range(0 - count, 1000) }
ScrollView {
    List(spacing: 0) {
        for n in rows key n {
            HStack(spacing: 8) {
                Rect().frame(width: 24, height: 24).background(n % 2 == 0 ? "#e53935" : "#1e88e5").cornerRadius(12)
                Text("row \(n)")
            }.frame(height: 50).background(n % 3 == 0 ? "#eceff1" : "#ffffff")
        }
    }
}
"##;

fn open(source: &str, scale: f64) -> Session {
    Session::open(source, WIDTH, HEIGHT, scale).unwrap()
}

fn integer(value: i64) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_INT, as_: LoomValueAs { integer: value } }
}

fn differs(session: &mut Session, name: &str) -> Option<String> {
    let drawn = session.capture().unwrap();
    let reference = session.reference().unwrap();
    let difference = compare_near(&drawn, &reference, TOLERANCE)?;
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/loom-windows");
    fs::create_dir_all(&folder).unwrap();
    let save = |picture: &Picture, kind: &str| picture.save_png(&folder.join(format!("{name}.{kind}.png"))).unwrap();
    save(&drawn, "drawn");
    save(&reference, "reference");
    Some(format!("{name}: {} pixels differ, by up to {}", difference.pixels, difference.largest))
}

fn same(a: &Picture, b: &Picture) -> bool {
    a.pixels() == b.pixels()
}

#[test]
fn a_list_at_rest_draws_as_the_reference() {
    let mut failures = Vec::new();
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut session = open(ROWS, scale);
        let list = session.scroll_index(0).unwrap();
        let mut last = None;
        for to in [0.0, 100.0, 25_000.0, 49_400.0, 12_340.0, 0.0] {
            session.scroll_to(list, to).unwrap();
            let (at, rest) = session.scroll_at(list).unwrap();
            assert!(at == rest && (at == to || (to > 49_000.0 && at >= 49_000.0)), "{at} {rest}, not {to}");
            failures.extend(differs(&mut session, &format!("scrolled-{to}-{scale}")));
            let drawn = session.capture().unwrap();
            assert!(last.is_none_or(|before| !same(&before, &drawn)), "{to} draws as the position before it");
            last = Some(drawn);
            session.check_against_fresh().unwrap();
        }
        let thrown = session.scroll(list, Push::Fling(3_217.0), 1, 0.0, 0.3).unwrap();
        session.scroll(list, Push::Fling(0.0), 0, 0.0, 2.0).unwrap();
        let (at, rest) = session.scroll_at(list).unwrap();
        assert!(at > 500.0 && at == rest, "{at} {rest}");
        assert!((thrown.rest - at).abs() < 0.1, "said it would rest at {}, not {at}", thrown.rest);
        assert!(((at * scale).round() - at * scale).abs() < 0.05, "rests between pixels: {at} at {scale}");
        failures.extend(differs(&mut session, &format!("flung-{scale}")));
        session.reopen().unwrap();
        failures.extend(differs(&mut session, &format!("reopened-{scale}")));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_fling_never_passes_the_rows() {
    set_settles(false);
    let mut session = open(ROWS, 1.0);
    let list = session.scroll_index(0).unwrap();
    for velocity in [12_000.0, -12_000.0] {
        let moved = session.scroll(list, Push::Fling(velocity), 40, 0.1, 7.0).unwrap();
        println!("flings at {velocity}: {moved:?}");
        assert!(moved.frames > 100, "{moved:?}");
        assert!(moved.room >= -0.5, "past the rows at {velocity}: {moved:?}");
        assert!(moved.items < 400, "{moved:?}");
        assert_eq!(moved.at, if velocity > 0.0 { 49_400.0 } else { 0.0 });
    }
    let jumped = {
        session.scroll_to(list, 30_000.0).unwrap();
        session.scroll(list, Push::Fling(0.0), 0, 0.0, 0.3).unwrap()
    };
    assert!(jumped.room >= 0.0, "{jumped:?}");
    set_settles(true);
}

#[test]
fn rows_above_move_nothing() {
    let mut session = open(ROWS, 1.5);
    let list = session.scroll_index(0).unwrap();
    session.scroll_to(list, 5_000.0).unwrap();
    let before = session.capture().unwrap();
    let mut now = loom_windows::now();
    for count in [1, 20, 500] {
        session.send("above", &[integer(count)]).unwrap();
        now += 0.1;
        session.update(now).unwrap();
        session.seek(now).unwrap();
        assert_eq!(session.scroll_at(list).unwrap().0, 5_000.0);
        assert!(same(&before, &session.capture().unwrap()), "{count} rows above moved the list");
        assert!(differs(&mut session, &format!("above-{count}")).is_none());
        session.check_against_fresh().unwrap();
    }
    session.scroll_to(list, -25_000.0).unwrap();
    assert_eq!(session.scroll_at(list).unwrap().0, -25_000.0);
    assert!(differs(&mut session, "above-top").is_none());
}

#[test]
fn the_ends_bounce_unless_told_not_to() {
    for (source, bounces) in
        [(ROWS.to_string(), true), (ROWS.replace("ScrollView {", "ScrollView(elastic: false) {"), false)]
    {
        let mut session = open(&source, 1.0);
        let list = session.scroll_index(0).unwrap();
        session.scroll_to(list, 49_000.0).unwrap();
        let thrown = session.scroll(list, Push::Fling(8_000.0), 1, 0.0, 2.5).unwrap();
        println!("bounces {bounces}: {thrown:?}");
        assert_eq!(thrown.at, 49_400.0);
        if bounces {
            assert!(thrown.farthest > 49_410.0 && thrown.farthest < 49_460.0, "{thrown:?}");
        } else {
            assert!(thrown.farthest <= 49_400.01, "{thrown:?}");
        }
    }
}

#[test]
fn a_notch_goes_as_far_as_in_a_scroll_viewer() {
    let mut session = open(ROWS, 1.0);
    let list = session.scroll_index(0).unwrap();
    for (notches, times, to) in [(1.0, 1, 90.0), (1.0, 8, 810.0), (-1.0, 4, 450.0)] {
        session.scroll(list, Push::Wheel(notches), times, 0.1, 2.0).unwrap();
        let (at, _) = session.scroll_at(list).unwrap();
        assert!((at - to).abs() < 1.5, "{times} notches of {notches}: {at}, not {to}");
    }
    let both = session.scroll(list, Push::Fling(4_000.0), 1, 0.0, 3.0).unwrap();
    assert!(both.at > 1_500.0 && both.room >= 0.0, "{both:?}");
    session.scroll_to(list, 49_000.0).unwrap();
    let end = session.scroll(list, Push::Wheel(1.0), 12, 0.02, 2.0).unwrap();
    assert!((end.at - 49_400.0).abs() < 0.01, "{end:?}");
    session.scroll_to(list, 49_000.0).unwrap();
    assert!((session.scroll_at(list).unwrap().0 - 49_000.0).abs() < 0.01);
    assert!(differs(&mut session, "after-the-wheel").is_none());
}

#[test]
fn the_wheel_rests_on_whole_pixels() {
    for (height, scale) in [(637.0, 1.5), (601.0, 1.0), (533.0, 1.25)] {
        let mut session = Session::open(ROWS, WIDTH, height, scale).unwrap();
        let list = session.scroll_index(0).unwrap();
        for (notches, times) in [(1.0, 1), (1.0, 3), (-1.0, 1)] {
            session.scroll(list, Push::Wheel(notches), times, 0.1, 1.5).unwrap();
            let (at, _) = session.scroll_at(list).unwrap();
            assert!(((at * scale).round() - at * scale).abs() < 0.02, "rests between pixels: {at} at {scale}");
            assert!(differs(&mut session, &format!("wheel-{height}-{times}")).is_none());
        }
        session.resize(WIDTH, height - 100.0).unwrap();
        let before = session.scroll_at(list).unwrap().0;
        session.update(loom_windows::now()).unwrap();
        assert!((session.scroll_at(list).unwrap().0 - before).abs() < 0.01, "the resize moved the list");
        session.seek(loom_windows::now()).unwrap();
        assert!(differs(&mut session, &format!("wheel-resized-{height}")).is_none());
    }
}

const PAGES: &str = r##"title "Pages"
state page = 0
on turn(to) { page = to }
Pager(selection: $page) {
    Text("one").frame(width: 360, height: 600).background("#ffcdd2")
    Text("two").frame(width: 360, height: 600).background("#c8e6c9")
    Text("three").frame(width: 360, height: 600).background("#bbdefb")
}
"##;

#[test]
fn a_pager_rests_on_a_page() {
    let mut session = open(PAGES, 1.5);
    let pager = session.scroll_index(0).unwrap();
    for (velocity, page) in [(400.0, 0.0), (900.0, 1.0), (900.0, 2.0), (900.0, 2.0), (-900.0, 1.0)] {
        session.scroll(pager, Push::Fling(velocity), 1, 0.0, 2.0).unwrap();
        let (at, _) = session.scroll_at(pager).unwrap();
        assert!((at - page * 360.0).abs() < 0.01, "{velocity} went to {at}, not page {page}");
        assert!(differs(&mut session, &format!("page-{page}")).is_none());
    }
    session.scroll(pager, Push::Wheel(1.0), 1, 0.0, 1.5).unwrap();
    assert!((session.scroll_at(pager).unwrap().0 - 720.0).abs() < 0.01);
    session.scroll(pager, Push::Wheel(-1.0), 1, 0.0, 1.5).unwrap();
    assert!((session.scroll_at(pager).unwrap().0 - 360.0).abs() < 0.01);
}

#[test]
fn a_list_that_fits_has_no_tracker() {
    let source = ROWS.replace("range(1000)", "range(5)").replace(", 1000)", ", 5)");
    let mut session = open(&source, 1.0);
    let list = session.scroll_index(0).unwrap();
    let still = session.scroll(list, Push::Fling(5_000.0), 1, 0.0, 0.3).unwrap();
    assert_eq!((still.frames, still.at), (1, 0.0));
    let mut now = loom_windows::now();
    for (above, fits) in [(40, false), (0, true), (40, false)] {
        session.send("above", &[integer(above)]).unwrap();
        now += 0.1;
        session.update(now).unwrap();
        session.seek(now).unwrap();
        session.check_against_fresh().unwrap();
        let moved = session.scroll(list, Push::Fling(2_000.0), 1, 0.0, 1.0).unwrap();
        assert_eq!(moved.frames <= 1, fits, "{moved:?}");
        assert!(differs(&mut session, &format!("fits-{above}")).is_none());
    }
}
