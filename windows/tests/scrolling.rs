#![cfg(windows)]

use std::fs;
use std::path::Path;

use loom_engine::ffi::{
    LOOM_BUTTON_LEFT, LOOM_CURVE_BEZIER, LOOM_POINTER_DOWN, LOOM_POINTER_MOUSE, LOOM_POINTER_UP, LOOM_VALUE_INT,
    LOOM_VALUE_NUMBER, LoomCurve, LoomPoint, LoomPointer, LoomValue, LoomValueAs,
};
use loom_engine::loom_curve_at;
use loom_page::curve::Curve;
use loom_windows::{
    Bars, Picture, Push, Sample, Scrolling, Session, Until, compare_near, set_settles, software_adapter,
};

mod older;

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 600.0;
const TOLERANCE: u8 = 2;
const SOFTWARE_ARROW_MARGIN: u8 = 4;
const AGAIN: u32 = u32::MAX;
const TRIES: usize = 10;

const ROWS: &str = r#"component Page {
    state rows = range(1000)
    public func above(count: int) { rows = range(0 - count, 1000) }

    ScrollView {
        List {
            for n in rows {
                HStack(spacing: 8) {
                    Rectangle().frame(width: 24, height: 24).fill(n % 2 == 0 ? #e53935 : #1e88e5).cornerRadius(12)
                    Text("row \(n)")
                }.justify(.center).frame(height: 50).background(n % 3 == 0 ? #eceff1 : #ffffff)
            }
        }
    }
}
"#;

fn open(source: &str, scale: f64) -> Session {
    open_at(source, WIDTH, HEIGHT, scale)
}

fn open_at(page: &str, width: f64, height: f64, scale: f64) -> Session {
    Session::open(&format!("// converted\n{page}"), width, height, scale).unwrap()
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

fn push_and_rest(session: &mut Session, list: u32, push: Push, times: u32, gap: f64) -> Scrolling {
    session.scroll_until(list, push, times, gap, Until::Rest).unwrap()
}

fn rested(session: &mut Session, list: u32) -> Scrolling {
    push_and_rest(session, list, Push::Fling(0.0), 0, 0.0)
}

fn push_and_move(session: &mut Session, list: u32, push: Push) -> Scrolling {
    session.scroll_until(list, push, AGAIN, 0.0, Until::Moving).unwrap()
}

fn drawn_at(session: &mut Session, list: u32) -> f64 {
    session.pace(0.0).unwrap();
    session.scroll_at(list).unwrap().0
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
        let thrown = push_and_move(&mut session, list, Push::Fling(3_217.0));
        let Scrolling { at, rest, .. } = rested(&mut session, list);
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
    for (velocity, start, end) in [(12_000.0, 0.0, 49_400.0), (-12_000.0, 49_400.0, 0.0)] {
        let judged = (0..TRIES).any(|_| {
            session.scroll_to(list, start).unwrap();
            let moved = session.scroll_until(list, Push::Fling(velocity), AGAIN, 0.1, Until::RestAt(end)).unwrap();
            println!("flings at {velocity}: {moved:?}");
            assert!(moved.late <= 1, "the engine isn't told where the list is: {moved:?}");
            assert!(moved.promised >= -0.5, "past the rows at {velocity}: {moved:?}");
            assert!(moved.ahead.is_finite() && moved.ahead >= 2.0 * HEIGHT - 0.5, "too few rows ahead: {moved:?}");
            assert!(moved.spare.is_finite() && moved.spare >= -0.5, "too few rows on the way: {moved:?}");
            assert!(moved.items < 400, "{moved:?}");
            assert_eq!(moved.at, end);
            moved.judged > 0
        });
        assert!(judged, "no rows of a moving list were judged in {TRIES} tries at {velocity}");
    }
    session.scroll_to(list, 30_000.0).unwrap();
    let jumped = rested(&mut session, list);
    assert!(jumped.room.is_finite() && jumped.room >= 0.0, "{jumped:?}");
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
    const SHORTEST_BOUNCE: f64 = 0.25;
    for (source, bounces) in
        [(ROWS.to_string(), true), (ROWS.replace("\n    }\n}", "\n    }.elastic(false)\n}"), false)]
    {
        let mut session = open(&source, 1.0);
        let list = session.scroll_index(0).unwrap();
        let bounce = (0..TRIES).find(|_| {
            session.scroll_to(list, 49_000.0).unwrap();
            let (thrown, samples) = session.fling_until(list, 8_000.0, Until::Rest).unwrap();
            let there = |s: &Sample| s.value >= 49_399.5;
            let stood = samples.windows(8).position(|s| {
                there(&s[0]) && s.iter().all(|k| k.value == s[0].value) && s[7].at - s[0].at < SHORTEST_BOUNCE
            });
            let until_it_stood = samples[..stood.map_or(samples.len(), |k| k + 1)].windows(2);
            let skipped = until_it_stood.filter(|s| there(&s[1])).map(|s| s[1].at - s[0].at).fold(0.0, f64::max);
            println!("bounces {bounces}, {skipped} s skipped: {thrown:?}");
            assert_eq!(thrown.at, 49_400.0);
            assert!(thrown.farthest <= if bounces { 49_460.0 } else { 49_400.0 }, "{thrown:?}");
            let seen = !bounces || thrown.farthest > 49_410.0;
            assert!(seen || skipped > SHORTEST_BOUNCE, "it didn't bounce, {skipped} s skipped: {thrown:?}");
            seen
        });
        assert!(bounce.is_some(), "the compositor skipped each of {TRIES} bounces");
    }
}

#[test]
fn a_list_at_its_end_is_told_no_place_past_it() {
    let source = ROWS.replace("height: 50", "height: 40");
    for scale in [1.25, 1.5, 1.75] {
        let end = |height: f64| 40_000.0 - height;
        let height = (0..)
            .map(|k| ((HEIGHT * scale).round() + f64::from(k)) / scale)
            .find(|&height| f64::from(end(height) as f32) > end(height) + 1e-4)
            .unwrap();
        let end = end(height);
        let mut session = open_at(&source, WIDTH, height, scale);
        let list = session.scroll_index(0).unwrap();
        for (push, times) in [(Push::Fling(8_000.0), 1), (Push::Wheel(1.0), 12)] {
            session.scroll_to(list, end - 400.0).unwrap();
            let at = push_and_rest(&mut session, list, push, times, 0.02).at;
            println!("{push:?} at {scale}: {at}, {:e} past {end}", at - end);
            assert!((end - 0.01..=end + 1e-6).contains(&at), "{push:?} at {scale}: told {at}, not {end}");
        }
    }
}

#[test]
fn a_notch_goes_as_far_as_in_a_scroll_viewer() {
    let mut session = open(ROWS, 1.0);
    let list = session.scroll_index(0).unwrap();
    for (notches, times, to) in [(1.0, 1, 90.0), (1.0, 8, 810.0), (-1.0, 4, 450.0)] {
        let at = push_and_rest(&mut session, list, Push::Wheel(notches), times, 0.1).at;
        assert!((at - to).abs() < 1.5, "{times} notches of {notches}: {at}, not {to}");
    }
    let judged = (0..TRIES).any(|_| {
        session.scroll_to(list, 450.0).unwrap();
        let both = push_and_rest(&mut session, list, Push::Fling(4_000.0), 1, 0.0);
        println!("a fling after notches: {both:?}");
        assert!(both.at > 1_500.0 && both.spare.is_finite() && both.spare >= -0.5, "{both:?}");
        assert!(both.promised > -0.01, "past the rows: {both:?}");
        both.judged > 0
    });
    assert!(judged, "no rows of a moving list were judged in {TRIES} tries");
    session.scroll_to(list, 49_000.0).unwrap();
    let end = push_and_rest(&mut session, list, Push::Wheel(1.0), 12, 0.02);
    assert!((end.at - 49_400.0).abs() < 0.01, "{end:?}");
    session.scroll_to(list, 49_000.0).unwrap();
    assert!((session.scroll_at(list).unwrap().0 - 49_000.0).abs() < 0.01);
    assert!(differs(&mut session, "after-the-wheel").is_none());
}

#[test]
fn notches_go_as_far_together_as_one_by_one() {
    const FAR: f64 = 100.0;
    const ON_THE_WAY: f64 = 1.4;
    const START: f64 = 25_000.0;
    let mut session = open(ROWS, 1.0);
    let list = session.scroll_index(0).unwrap();
    let mut failures = Vec::new();
    for (first, then) in [
        (0.0, &[1.0, 1.0][..]),
        (0.0, &[1.0; 8]),
        (0.0, &[-1.0; 3]),
        (0.0, &[1.0, -1.0]),
        (0.0, &[1.0, -1.0, -1.0]),
        (0.0, &[-1.0, 1.0, 1.0]),
        (0.0, &[1.0, -2.0]),
        (FAR, &[1.0]),
        (FAR, &[-1.0]),
        (FAR, &[-FAR - 2.0]),
        (-FAR, &[FAR + 1.0]),
        (FAR, &[-FAR - 5.0, FAR + 7.0]),
    ] {
        let met = (0..TRIES).find_map(|_| {
            session.scroll_to(list, START).unwrap();
            let (rest, apart) = session.notches(list, first, then).unwrap();
            let by = rested(&mut session, list).at - START;
            println!("{first} then {then:?}: {by}, {apart} s apart");
            (apart < ON_THE_WAY).then_some((rest - START, by))
        });
        let (rest, by) = met.expect("the later notches never reached the list on its way");
        let due = 90.0 * (first + then.iter().sum::<f64>());
        if (rest - 90.0 * first).abs() >= 1.5 || (by - due).abs() >= 1.5 {
            failures.push(format!("{first} notches to {rest}, then {then:?}: {by}, not {due}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_notch_goes_as_far_after_a_jump() {
    let mut session = open(ROWS, 1.0);
    let list = session.scroll_index(0).unwrap();
    for notches in [1.0, -1.0] {
        session.scroll_to(list, 25_000.0).unwrap();
        push_and_move(&mut session, list, Push::Wheel(100.0 * notches));
        session.notches(list, 0.0, &[notches]).unwrap();
        let from = session.halt(list).unwrap();
        session.notches(list, 0.0, &[notches]).unwrap();
        let by = rested(&mut session, list).at - from;
        assert!((by - 90.0 * notches).abs() < 1.5, "{notches} notch after a jump: {by}");
    }
}

#[test]
fn the_wheel_rests_on_whole_pixels() {
    for (height, scale) in [(637.0, 1.5), (601.0, 1.0), (533.0, 1.25)] {
        let mut session = open_at(ROWS, WIDTH, height, scale);
        let list = session.scroll_index(0).unwrap();
        for (notches, times) in [(1.0, 1), (1.0, 3), (-1.0, 1)] {
            let at = push_and_rest(&mut session, list, Push::Wheel(notches), times, 0.1).at;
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

const PAGES: &str = r#"component Page {
    state page = 0
    public func turn(to: int) { page = to }

    Pager($page) {
        Text("one").frame(width: 360, height: 600).background(#ffcdd2)
        Text("two").frame(width: 360, height: 600).background(#c8e6c9)
        Text("three").frame(width: 360, height: 600).background(#bbdefb)
    }
}
"#;

#[test]
fn a_pager_rests_on_a_page() {
    let mut session = open(PAGES, 1.5);
    let pager = session.scroll_index(0).unwrap();
    for (velocity, page) in [(400.0, 0.0), (900.0, 1.0), (900.0, 2.0), (900.0, 2.0), (-900.0, 1.0)] {
        let at = push_and_rest(&mut session, pager, Push::Fling(velocity), 1, 0.0).at;
        assert!((at - page * 360.0).abs() < 0.01, "{velocity} went to {at}, not page {page}");
        assert!(differs(&mut session, &format!("page-{page}")).is_none());
    }
    for (notches, to) in [(1.0, 720.0), (-1.0, 360.0)] {
        let at = push_and_rest(&mut session, pager, Push::Wheel(notches), 1, 0.0).at;
        assert!((at - to).abs() < 0.01, "{notches} went to {at}, not {to}");
    }
}

#[test]
fn a_list_that_fits_has_no_tracker() {
    let source = ROWS.replace("range(1000)", "range(5)").replace(", 1000)", ", 5)");
    let mut session = open(&source, 1.0);
    let list = session.scroll_index(0).unwrap();
    let still = push_and_rest(&mut session, list, Push::Fling(5_000.0), 1, 0.0);
    assert_eq!((still.frames, still.at), (1, 0.0));
    let mut now = loom_windows::now();
    for (above, fits) in [(40, false), (0, true), (40, false)] {
        session.send("above", &[integer(above)]).unwrap();
        now += 0.1;
        session.update(now).unwrap();
        session.seek(now).unwrap();
        session.check_against_fresh().unwrap();
        let moved = push_and_rest(&mut session, list, Push::Fling(2_000.0), 1, 0.0);
        assert_eq!(moved.frames <= 1, fits, "{moved:?}");
        assert!(differs(&mut session, &format!("fits-{above}")).is_none());
    }
}

#[test]
fn a_list_cut_to_a_few_rows_shows_them() {
    let source = ROWS.replace(
        "public func above",
        "public func only(first: int, last: int) { rows = range(first, last) }\n    public func above",
    );
    for scale in [1.0, 1.5] {
        for (place, all, few) in [(5_000.0, (0, 1000), (100, 103)), (-950.0, (-20, 1000), (-19, -16))] {
            let mut session = open(&source, scale);
            let list = session.scroll_index(0).unwrap();
            let mut now = loom_windows::now();
            let mut show = |session: &mut Session, (first, last)| {
                session.send("only", &[integer(first), integer(last)]).unwrap();
                now += 0.1;
                session.update(now).unwrap();
                session.seek(now).unwrap();
            };
            session.scroll_to(list, 1_000.0).unwrap();
            show(&mut session, all);
            session.scroll_to(list, place).unwrap();
            for rows in [few, all] {
                show(&mut session, rows);
                assert_eq!(session.scroll_at(list).unwrap(), (place, place), "{rows:?} at {scale}");
                assert_eq!(differs(&mut session, &format!("cut-{place}-{}-{scale}", rows.1)), None);
            }
        }
    }
}

const SIDES: &str = r#"component Page {
    state wide = 360
    public func widen(to: int) { wide = to }

    VStack(alignment: .center) {
        ScrollView(.horizontal) {
            HStack {
                for n in range(40) {
                    Text("\(n)").frame(width: 60, height: 60).background(n % 3 == 0 ? #eceff1 : #ffcdd2)
                }
            }
        }.frame(width: wide, height: 60)
    }.justify(.center).direction(.leftToRight)
}
"#;

#[test]
fn a_strip_without_width_keeps_its_place() {
    for (direction, away) in [("leftToRight", 1_000.0), ("rightToLeft", -1_000.0)] {
        for first in [0, 360] {
            let source = SIDES.replace("wide = 360", &format!("wide = {first}")).replace("leftToRight", direction);
            let mut session = open(&source, 1.0);
            let mut now = loom_windows::now();
            for place in [0.0, away] {
                if place != 0.0 {
                    let strip = session.scroll_index(0).unwrap();
                    session.scroll_to(strip, place).unwrap();
                }
                for wide in [360, 0, 360] {
                    session.send("widen", &[integer(wide)]).unwrap();
                    now += 0.1;
                    session.update(now).unwrap();
                    session.seek(now).unwrap();
                    if wide > 0 {
                        let strip = session.scroll_index(0).unwrap();
                        let name = format!("strip-{direction}-{first}-{place}");
                        assert_eq!(session.scroll_at(strip).unwrap(), (place, place), "{name}");
                        assert_eq!(differs(&mut session, &name), None);
                    }
                }
            }
        }
    }
}

const HEADERS: &str = r#"component Page {
    state rows = range(1000)
    state top = 0
    public func above(count: int) { rows = range(0 - count, 1000) }
    public func taller(by: int) { top = by }

    ScrollView {
        VStack {
            Rectangle().frame(width: 360, height: 70 + top).fill(#ffe082)
            List {
                for n in rows {
                    if n % 10 == 0 {
                        Text("head \(n)")
                            .frame(width: 360, height: 30)
                            .background(n % 20 == 0 ? #b71c1c : #0d47a1)
                            .sticky()
                    } else {
                        Text("row \(n)").frame(width: 360, height: 50).background(n % 2 == 0 ? #eceff1 : #ffffff)
                    }
                }
            }.padding(top: 12)
            Rectangle().frame(width: 360, height: 900).fill(#a5d6a7)
        }
    }INSET
}
"#;

fn headers(inset: f64) -> String {
    HEADERS.replace("INSET", &if inset > 0.0 { format!(".contentInsets(top: {inset})") } else { String::new() })
}

#[test]
fn headers_stay_where_the_reference_has_them() {
    let mut failures = Vec::new();
    for (scale, inset) in [(1.0, 0.0), (1.25, 0.0), (1.5, 20.0), (2.0, 0.0)] {
        let mut session = open(&headers(inset), scale);
        let list = session.scroll_index(0).unwrap();
        for to in [0.0, 60.0, 82.0, 100.0, 540.0, 552.0, 562.0, 570.0, 25_000.0, 47_990.0, 48_100.0, 48_400.0, 300.0] {
            session.scroll_to(list, to).unwrap();
            failures.extend(differs(&mut session, &format!("headers-{to}-{scale}-{inset}")));
            session.check_against_fresh().unwrap();
        }
        let mut now = loom_windows::now();
        for (event, by) in [("taller", 33), ("above", 25), ("taller", 0), ("above", 0)] {
            session.send(event, &[integer(by)]).unwrap();
            now += 0.1;
            session.update(now).unwrap();
            session.seek(now).unwrap();
            failures.extend(differs(&mut session, &format!("headers-{event}-{by}-{scale}-{inset}")));
            session.check_against_fresh().unwrap();
        }
        session.reopen().unwrap();
        failures.extend(differs(&mut session, &format!("headers-reopened-{scale}-{inset}")));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_fixed_header_of_an_old_page_is_never_pushed_away() {
    let page = r##"ScrollView {
    VStack(spacing: 0) {
        Rect().frame(width: 360, height: 70).background("#ffe082")
        List(spacing: 0) {
            for n in range(1000) key n {
                if n % 10 == 0 {
                    Text("head \(n)").frame(width: 360, height: 30).background(n % 20 == 0 ? "#b71c1c" : "#0d47a1")
                        .sticky(n == 10 ? "fixed" : false)
                } else {
                    Text("row \(n)").frame(width: 360, height: 50).background(n % 2 == 0 ? "#eceff1" : "#ffffff")
                }
            }
        }.padding(top: 12)
        Rect().frame(width: 360, height: 900).background("#a5d6a7")
    }
}
"##;
    let mut session = older::open("drawing_scrolling", page, [WIDTH, HEIGHT], 1.5).unwrap();
    let list = session.scroll_index(0).unwrap();
    let mut failures = Vec::new();
    for to in [0.0, 500.0, 600.0, 1_100.0, 20_000.0] {
        session.scroll_to(list, to).unwrap();
        failures.extend(differs(&mut session, &format!("fixed-{to}")));
        session.check_against_fresh().unwrap();
        let drawn = session.capture().unwrap();
        let top = drawn.pixels()[(10 * drawn.width() + 500) as usize] & 0xff_ffff;
        assert_eq!(top == 0x0d_47a1, to >= 600.0, "{top:x} at {to}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn headers_stay_while_the_list_moves() {
    const HEADS: [u32; 2] = [0xb7_1c1c, 0x0d_47a1];
    const WITHIN_THE_ROWS: f64 = 1_500.0;
    const NEARLY_THERE: f64 = 300.0;
    const TO_ROWS_BUILT_ON_THE_WAY: f64 = 3_000.0;
    const MOST_FLINGS: u32 = 100;
    const MOST_TURNS_AT_ONE_PLACE: u32 = 50;
    let mut session = open(&headers(0.0), 1.0);
    let list = session.scroll_index(0).unwrap();
    let blends = |pixel: u32| {
        (0..3).all(|i| {
            let part = |color: u32| (color >> (8 * i)) & 0xff;
            let (a, b) = (part(HEADS[0]), part(HEADS[1]));
            let through = (255 - a.max(b)).div_ceil(4);
            (a.min(b)..=a.max(b) + through).contains(&part(pixel))
        })
    };
    let header = |n: u32| 82.0 + 480.0 * f64::from(n);
    let mut rides = Vec::new();
    for n in (10..=46).step_by(9) {
        rides.push((header(n) - 130.0, WITHIN_THE_ROWS, 0.0));
        rides.push((header(n) + 100.0, -WITHIN_THE_ROWS, 0.0));
    }
    rides.push((20_000.0, WITHIN_THE_ROWS, TO_ROWS_BUILT_ON_THE_WAY));
    rides.push((20_000.0, -WITHIN_THE_ROWS, TO_ROWS_BUILT_ON_THE_WAY));
    let (mut total, mut pushed, mut longest, mut fastest) = (0, 0, 0, 0.0_f64);
    for (start, velocity, far) in rides {
        session.scroll_to(list, start).unwrap();
        let (mut last, mut captures, mut flings, mut turns) = (start, 0, 0, 0);
        while captures < 4 || (last - start).abs() < far {
            let (at, rest) = session.scroll_at(list).unwrap();
            if (rest - at).abs() < NEARLY_THERE {
                flings += 1;
                assert!(flings <= MOST_FLINGS, "only {captures} captures of {MOST_FLINGS} flings had the list moving");
                last = push_and_move(&mut session, list, Push::Fling(velocity)).at;
            }
            let drawn = session.capture().unwrap();
            let at = drawn_at(&mut session, list);
            let column: Vec<u32> =
                (0..70).map(|y| drawn.pixels()[(y * drawn.width() + 300) as usize] & 0xff_ffff).collect();
            let seen = || format!("capture {captures} from {start}, from {last} to {at}: {:06x?}", &column[..34]);
            let edge = usize::from(!HEADS.contains(&column[0]));
            assert!(edge == 0 || blends(column[0]) && HEADS.contains(&column[1]), "no header at the edge, {}", seen());
            let height = column[edge..].iter().take_while(|&&pixel| pixel == column[edge]).count();
            if edge + height < 30 {
                pushed += 1;
                let next = column[edge + height..].iter().position(|pixel| HEADS.contains(pixel));
                assert!(next.is_some_and(|gap| gap <= 1), "a header is cut, {}", seen());
                assert!(next == Some(0) || blends(column[edge + height]), "there is a gap, {}", seen());
            }
            let heard = session.hear().unwrap();
            assert!(heard || at == last, "the engine isn't told that the list moved, {}", seen());
            turns = if at == last { turns + 1 } else { 0 };
            assert!(turns < MOST_TURNS_AT_ONE_PLACE, "the list stays where it is, on the way to {rest}, {}", seen());
            longest = longest.max(turns);
            captures += u32::from(at != last);
            fastest = fastest.max((at - last).abs());
            last = at;
        }
        total += captures;
    }
    println!("{pushed} of {total} captures had a header pushed away, up to {fastest} px between two");
    println!("the list was at one place for up to {longest} turns");
}

struct Pixels {
    name: String,
    rows: Vec<Vec<u8>>,
}

fn winui_bars() -> Vec<Pixels> {
    let mut bars: Vec<Pixels> = Vec::new();
    for line in include_str!("bars.txt").lines() {
        if let Some((count, row)) = line.split_once(" x ") {
            let row: Vec<u8> = row.split(' ').map(|v| v.parse().unwrap()).collect();
            let rows = &mut bars.last_mut().unwrap().rows;
            rows.extend(std::iter::repeat_n(row, count.parse().unwrap()));
        } else {
            bars.push(Pixels { name: line.split(' ').next().unwrap().to_owned(), rows: Vec::new() });
        }
    }
    bars
}

fn list_of(width: u32, height: u32, extent: u32, across: bool, dark: bool) -> Session {
    let ground = if dark { "black" } else { "white" };
    let (w, h) = if across { (extent, height) } else { (width, extent) };
    let axis = if across { "(.horizontal)" } else { "" };
    let page = format!(
        "component Page {{ ScrollView{axis} {{ Rectangle().frame(width: {w}, height: {h}).fill(.{ground}) }} }}"
    );
    let mut session = open_at(&page, f64::from(width), f64::from(height), 1.5);
    session.set_bars(Some(Bars { dark, always: false, animates: false })).unwrap();
    session
}

#[test]
fn the_bar_looks_like_winui() {
    let mut failures = Vec::new();
    let software = if software_adapter() { SOFTWARE_ARROW_MARGIN } else { 0 };
    for expected in winui_bars() {
        let (list, state) = expected.name.rsplit_once('-').unwrap();
        let (width, height, extent, at) = match list {
            "long-12340" => (360, 600, 50_000, 12_340.0),
            "long-end" => (360, 600, 50_000, 49_400.0),
            "short-0" => (360, 600, 950, 0.0),
            "short-123" | "dark-123" => (360, 600, 950, 123.0),
            "short-end" => (360, 600, 950, 350.0),
            "odd-200" => (333, 467, 1_234, 200.0),
            "small-40" => (200, 64, 400, 40.0),
            "tiny-40" => (200, 50, 400, 40.0),
            "across-123" => (360, 100, 950, 123.0),
            _ => panic!("{list}"),
        };
        let across = list == "across-123";
        let mut session = list_of(width, height, extent, across, list == "dark-123");
        let index = session.scroll_index(0).unwrap();
        session.pace(0.0).unwrap();
        if at == 0.0 {
            session.scroll_to(index, 1.0).unwrap();
        }
        session.scroll_to(index, at).unwrap();
        let (x, y) = if across { (6.0, f64::from(height) - 6.0) } else { (f64::from(width) - 6.0, 6.0) };
        match state {
            "touch" => {}
            "line" => session.hover(index, 20.0, 20.0).unwrap(),
            _ => session.hover(index, x, y).unwrap(),
        }
        if state == "wide" {
            session.pass(0.5).unwrap();
        }
        let drawn = session.capture().unwrap();
        let mut worst = (0, 0, 0);
        for (i, row) in expected.rows.iter().enumerate() {
            for (j, &value) in row.iter().enumerate() {
                let (x, y) = if across {
                    (i as u32, drawn.height() - 20 + j as u32)
                } else {
                    (drawn.width() - 20 + j as u32, i as u32)
                };
                let pixel = drawn.pixels()[(y * drawn.width() + x) as usize] as u8;
                let arrow = i < 26 || i + 26 >= expected.rows.len();
                let smoothed = if state == "touch" {
                    0
                } else if state == "wide" && arrow {
                    45 + software
                } else {
                    10
                };
                let off = pixel.abs_diff(value).saturating_sub(smoothed);
                if off > worst.0 {
                    worst = (off, i, j);
                }
            }
        }
        if worst.0 > 0 {
            failures.push(format!("{} differs by {} at row {} column {}", expected.name, worst.0, worst.1, worst.2));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_bar_is_on_the_left_in_a_list_from_right_to_left() {
    const LOOKS: [&str; 4] = ["touch", "line", "hover", "wide"];
    let draw = |direction: &str, look: &str, scale: f64| {
        let page = format!(
            "component Page {{
    ScrollView {{ Rectangle().frame(width: 360, height: 950).fill(.white) }}.direction(.{direction})
}}"
        );
        let mut session = open_at(&page, 360.0, 600.0, scale);
        session.set_bars(Some(Bars { dark: false, always: false, animates: false })).unwrap();
        let index = session.scroll_index(0).unwrap();
        session.pace(0.0).unwrap();
        session.scroll_to(index, 123.0).unwrap();
        let bar = if direction == "rightToLeft" { 6.0 } else { 354.0 };
        match look {
            "touch" => {}
            "line" => session.hover(index, 100.0, 20.0).unwrap(),
            _ => session.hover(index, bar, 6.0).unwrap(),
        }
        if look == "wide" {
            session.pass(0.5).unwrap();
        }
        session.capture().unwrap()
    };
    for scale in [1.0, 1.25, 1.5] {
        for look in LOOKS {
            let (left, right) = (draw("rightToLeft", look, scale), draw("leftToRight", look, scale));
            let wide = right.width() as usize;
            let mut inked = 0;
            for (y, (a, b)) in left.pixels().chunks(wide).zip(right.pixels().chunks(wide)).enumerate() {
                for (x, (&a, &b)) in a.iter().zip(b.iter().rev()).enumerate() {
                    let (a, b) = (a as u8, b as u8);
                    assert!(a.abs_diff(b) < 60, "{look} at {scale}, {x} {y}: {a} and {b}");
                    inked += usize::from(a < 200);
                }
            }
            assert!(inked > 100, "{look} at {scale}: no bar");
        }
    }
}

fn bar_of(session: &mut Session) -> (Option<(u32, u32)>, bool) {
    let drawn = session.capture().unwrap();
    let (w, h) = (drawn.width(), drawn.height());
    let pixel = |x: u32, y: u32| drawn.pixels()[(y * w + x) as usize] as u8;
    let dark = |y: &u32| pixel(w - 7, *y) < 200;
    let thumb = (27..h - 27).find(dark).zip((27..h - 27).rev().find(dark));
    (thumb, pixel(w - 15, h - 40) != 255)
}

const THIN: (bool, bool) = (true, false);
const WIDE: (bool, bool) = (true, true);
const GONE: (bool, bool) = (false, false);
const TURNING: f64 = 0.02;

fn bar_goes_through(session: &mut Session, what: &str, looks: &[f64], stages: &[((bool, bool), f64)]) {
    let began = session.pace(0.0).unwrap();
    let mut at = 0.0;
    for &look in looks {
        if look > at {
            at = session.pass(look - at).unwrap() - began;
        }
        let (thumb, track) = bar_of(session);
        let mut from = 0.0;
        for &(stage, until) in stages {
            let within = at >= from && at < until - TURNING;
            assert!(!within || (thumb.is_some(), track) == stage, "{what}, {at} s later: {thumb:?} {track}");
            from = until + TURNING;
        }
    }
}

#[test]
fn the_bar_comes_widens_and_goes() {
    const ALWAYS: f64 = f64::INFINITY;
    let mut session = list_of(360, 600, 950, false, false);
    let list = session.scroll_index(0).unwrap();
    session.pace(0.0).unwrap();
    assert_eq!(bar_of(&mut session), (None, false), "before anything");
    session.scroll_to(list, 100.0).unwrap();
    bar_goes_through(&mut session, "a jump", &[0.0, 0.5, 1.9], &[(THIN, 1.5), (GONE, ALWAYS)]);

    session.hover(list, 100.0, 100.0).unwrap();
    bar_goes_through(&mut session, "the mouse moved", &[0.0, 2.5, 3.4], &[(THIN, 3.0), (GONE, ALWAYS)]);

    session.hover(list, 354.0, 300.0).unwrap();
    bar_goes_through(&mut session, "the mouse is over the bar", &[0.0, 0.2, 0.6, 4.1], &[(THIN, 0.4), (WIDE, ALWAYS)]);
    session.leave(list).unwrap();
    let stages = [(WIDE, 0.5), (THIN, 2.0), (GONE, ALWAYS)];
    bar_goes_through(&mut session, "the mouse left the bar", &[0.0, 0.3, 0.7, 2.3], &stages);

    session.hover(list, 354.0, 300.0).unwrap();
    session.pass(0.2).unwrap();
    session.hover(list, 100.0, 300.0).unwrap();
    bar_goes_through(&mut session, "the mouse left before it widened", &[0.6], &[(THIN, 3.0), (GONE, ALWAYS)]);

    session.set_bars(Some(Bars { dark: false, always: true, animates: true })).unwrap();
    bar_goes_through(&mut session, "always there", &[0.0, 4.0], &[(WIDE, ALWAYS)]);
    session.reopen().unwrap();
    assert!(matches!(bar_of(&mut session), (Some(_), true)), "after the renderer is made again");
    session.check_against_fresh().unwrap();
    session.set_bars(None).unwrap();
    assert_eq!(bar_of(&mut session), (None, false), "no bars");
}

#[test]
fn the_bar_follows_a_fling() {
    let mut session = list_of(360, 600, 11_000, false, false);
    let list = session.scroll_index(0).unwrap();
    session.hover(list, 100.0, 100.0).unwrap();
    let top = |at: f64| {
        let room = 598.0 - 24.0;
        let thumb = (room * 600.0 / 11_000.0 * 1.5_f64).round() / 1.5;
        (1.0 + 12.0 + 3.0 + at / 10_400.0 * (room - thumb)) * 1.5
    };
    let mut last = 0;
    for _ in 0..20 {
        let past = Until::Past(drawn_at(&mut session, list) + 300.0);
        let before = session.scroll_until(list, Push::Fling(1_000.0), 1, 0.0, past).unwrap().at;
        let (thumb, _) = bar_of(&mut session);
        let after = drawn_at(&mut session, list);
        let first = thumb.expect("the bar is there while the list moves").0;
        let (from, to) = (top(before).max(27.0) - 2.0, top(after) + 3.0);
        assert!((from..=to).contains(&f64::from(first)), "the thumb is at {first}, not from {from} to {to}");
        assert!(first >= last);
        last = first;
    }
    assert!(last > 100, "{last}");
}

#[test]
fn the_bar_goes_when_a_jump_stops_the_list_in_place() {
    for push in [Push::Fling(600.0), Push::Wheel(6.0)] {
        let mut session = list_of(360, 600, 5_000, false, false);
        let list = session.scroll_index(0).unwrap();
        session.pace(0.0).unwrap();
        push_and_move(&mut session, list, push);
        assert!(bar_of(&mut session).0.is_some(), "{push:?}");
        let moving = push_and_move(&mut session, list, push);
        session.scroll_to(list, moving.at).unwrap();
        let (at, rest) = session.scroll_at(list).unwrap();
        assert!((at - moving.at).abs() < 1.0 / 1.5 && at == rest, "{push:?} went on to {at} from {}", moving.at);
        assert!(bar_of(&mut session).0.is_some(), "{push:?}");
        session.pass(3.4).unwrap();
        assert_eq!(bar_of(&mut session), (None, false), "{push:?}");
    }
}

#[test]
fn a_list_without_a_bar_has_none() {
    let mut short = list_of(360, 600, 600, false, false);
    let list = short.scroll_index(0).unwrap();
    let visuals = short.visual_count();
    short.hover(list, 100.0, 100.0).unwrap();
    assert_eq!((bar_of(&mut short).0, short.visual_count()), (None, visuals));

    let page = "component Page {
    ScrollView { Rectangle().frame(width: 360, height: 5000).fill(.white) }.scrollBar(.hidden)
}";
    let mut hidden = open_at(page, 360.0, 600.0, 1.5);
    hidden.set_bars(Some(Bars { always: true, ..Bars::default() })).unwrap();
    let list = hidden.scroll_index(0).unwrap();
    let visuals = hidden.visual_count();
    hidden.hover(list, 100.0, 100.0).unwrap();
    hidden.scroll_to(list, 500.0).unwrap();
    assert_eq!((bar_of(&mut hidden).0, hidden.visual_count()), (None, visuals));
}

const GLIDES: &str = r#"component Page {
    public func jump(n: int) { scroll.to("rows", row: n, .start) }
    public func leap(to: number) { scroll.to("rows", offset: to) }

    ScrollView {
        List {
            for n in range(1000) {
                Text("row \(n)").frame(height: 50).background(n % 3 == 0 ? #eceff1 : #ffffff)
            }
        }
    }.id("rows")
}
"#;

const STRIP: &str = r#"component Page {
    public func leap(to: number) { scroll.to("strip", offset: to) }

    ScrollView(.horizontal) {
        HStack {
            for n in range(40) {
                Text("\(n)").frame(width: 60, height: 60).background(n % 3 == 0 ? #eceff1 : #ffffff)
            }
        }
    }.id("strip")
}
"#;

const TURNED: &str = r#"component Page {
    state page = 0
    public func turn(to: int) { page = to }

    Pager($page) {
        for n in range(12) {
            Text("\(n)").frame(width: 360, height: 600).background(n % 2 == 0 ? #ffcdd2 : #c8e6c9)
        }
    }
}
"#;

const TICK: f64 = 0.0005;
const EASE: LoomCurve = LoomCurve { kind: LOOM_CURVE_BEZIER, values: [0.5, 1.0 + 0.4 / 3.0, 1.0, 1.0] };

fn off(samples: &[Sample], from: f64, to: f64, seconds: f64, curve: &LoomCurve) -> f64 {
    let first = samples.iter().rposition(|s| (s.value - from).abs() < 0.001).map_or(0, |i| i + 1);
    let start = samples[first.saturating_sub(1)].at;
    let error = |t0: f64| {
        samples[first..]
            .iter()
            .map(|s| {
                let model = |at: f64| from + (to - from) * unsafe { loom_curve_at(curve, (at - t0) / seconds) };
                let (a, b) = (model(s.at - TICK), model(s.at + TICK));
                (a.min(b) - s.value).max(s.value - a.max(b)).max(0.0)
            })
            .fold(0.0, f64::max)
    };
    (0..=400).map(|i| error(start - 0.002 + f64::from(i) * 1e-5)).fold(f64::INFINITY, f64::min)
}

fn lively(source: &str, scale: f64) -> (Session, u32) {
    let mut session = open(source, scale);
    session.update(loom_windows::now()).unwrap();
    assert!(session.live(0.0), "the clock did not anchor");
    let list = session.scroll_index(0).unwrap();
    (session, list)
}

fn leap(session: &mut Session, to: f64) {
    session.send("leap", &[LoomValue { kind: LOOM_VALUE_NUMBER, as_: LoomValueAs { number: to } }]).unwrap();
}

#[test]
fn a_page_scrolls_its_list_along_the_curve() {
    let (mut session, list) = lively(GLIDES, 1.0);
    for (to, from) in [(400.0, 0.0), (30_000.0, 29_400.0), (29_900.0, 30_000.0), (200.0, 800.0)] {
        leap(&mut session, to);
        let (moved, samples) = session.glide_until(list, 1.0, Until::Rest).unwrap();
        let worst = off(&samples, from, to, 0.35, &EASE);
        println!("to {to}: off by {worst:.4}, {moved:?}");
        assert!(worst < 0.1, "off by {worst} on the way to {to}");
        assert!(moved.at == to && moved.rest == to && moved.room >= 0.0, "{moved:?}");
    }
    leap(&mut session, 0.0);
    let (top, _) = session.glide_until(list, 1.0, Until::Rest).unwrap();
    assert!(top.at == 0.0 && top.rest == 0.0, "{top:?}");
    session.send("jump", &[integer(700)]).unwrap();
    let (moved, samples) = session.glide_until(list, 1.0, Until::Rest).unwrap();
    println!("to a row: {moved:?}");
    assert!(moved.at == 35_000.0 && moved.room >= 0.0, "{moved:?}");
    assert!(samples.iter().all(|s| s.value == 0.0 || (34_400.0..=35_003.0).contains(&s.value)));
    assert!(differs(&mut session, "glided").is_none());
}

#[test]
fn a_strip_and_a_pager_spring() {
    let spring = LoomCurve::from(Curve::spring(3.0, 1000.0, 500.0).shape);
    for (source, event, targets, length, seconds) in
        [(STRIP, "leap", [200.0, 1_500.0, 2_040.0], 0.0, 0.35), (TURNED, "turn", [1.0, 5.0, 11.0], 360.0, 0.4)]
    {
        let (mut session, list) = lively(source, 1.5);
        let mut at: f64 = 0.0;
        for target in targets {
            let to = if length > 0.0 { target * length } else { target };
            let value = if length > 0.0 {
                integer(target as i64)
            } else {
                LoomValue { kind: LOOM_VALUE_NUMBER, as_: LoomValueAs { number: target } }
            };
            session.send(event, &[value]).unwrap();
            let (moved, samples) = session.glide_until(list, 1.0, Until::Rest).unwrap();
            let from = at.max(to - WIDTH);
            let worst = off(&samples, from, to, seconds, &spring);
            println!("{event} {target}: off by {worst:.4}, {moved:?}");
            assert!(worst < 0.1, "off by {worst} on the way to {to}");
            assert!((moved.at - to).abs() < 0.01 && moved.room >= 0.0, "{moved:?}");
            assert!(moved.farthest <= to + 0.01, "{moved:?}");
            at = to;
        }
    }
}

fn held_on_the_way(session: &mut Session, list: u32, to: f64, past: f64) -> f64 {
    const SLOW: f64 = 0.25;
    const NEARLY_ALL_OF_IT: f64 = 0.3;
    const STILL_CAUGHT: f64 = 4.0;
    let from = drawn_at(session, list);
    for _ in 0..TRIES {
        leap(session, to);
        let (moved, samples) = session.glide_until(list, SLOW, Until::Past(past)).unwrap();
        let at = drawn_at(session, list);
        let drawn = samples.iter().any(|s| s.value > from + 1.0 && s.value < to - 1.0);
        let skipped = samples
            .windows(2)
            .any(|s| s[0].value <= from + 1.0 && s[1].value >= to - 1.0 && s[1].at - s[0].at > NEARLY_ALL_OF_IT);
        assert!(drawn || skipped, "it jumped to {at}: {moved:?}");
        if to - at >= STILL_CAUGHT {
            assert!(at > past && session.scroll_at(list).unwrap().1 == to, "held at {at}: {moved:?}");
            return at;
        }
        println!("held at {at} on the way to {to}, too late to judge, {} frames drawn: {moved:?}", samples.len());
        leap(session, from);
        session.glide_until(list, 1.0, Until::Rest).unwrap();
    }
    panic!("the list was nearly at {to} each of the {TRIES} times it was held");
}

#[test]
fn a_move_gives_way() {
    let (mut session, list) = lively(GLIDES, 1.0);
    let half = held_on_the_way(&mut session, list, 500.0, 50.0);
    leap(&mut session, 100.0);
    let (back, samples) = session.glide_until(list, 1.0, Until::Rest).unwrap();
    let worst = off(&samples, half, 100.0, 0.35, &EASE);
    assert!(worst < 0.1, "off by {worst} on the way back from {half}");
    assert_eq!((back.at, back.rest), (100.0, 100.0));

    let half = held_on_the_way(&mut session, list, 600.0, 150.0);
    let mut hand = LoomPointer {
        action: LOOM_POINTER_DOWN,
        kind: LOOM_POINTER_MOUSE,
        id: 1,
        button: LOOM_BUTTON_LEFT,
        modifiers: 0,
        clicks: 0,
        position: LoomPoint { x: 100.0, y: 100.0 },
        wheel: LoomPoint { x: 0.0, y: 0.0 },
        phase: 0,
        momentum: false,
        precise: false,
        taken: false,
        amount: 0.0,
        time: loom_windows::now(),
    };
    session.point(&hand).unwrap();
    let (stopped, _) = session.glide_until(list, 1.0, Until::Rest).unwrap();
    assert!((stopped.at - half).abs() < 1.0 && stopped.at == stopped.rest, "held at {half}: {stopped:?}");
    assert!((stopped.at - stopped.at.round()).abs() < 0.01, "{stopped:?}");
    hand.action = LOOM_POINTER_UP;
    session.point(&hand).unwrap();

    leap(&mut session, 100.0);
    session.glide_until(list, 1.0, Until::Rest).unwrap();
    held_on_the_way(&mut session, list, 700.0, 150.0);
    push_and_move(&mut session, list, Push::Wheel(1.0));
    session.pace(1.0).unwrap();
    let turned = rested(&mut session, list);
    assert!((turned.at - 790.0).abs() < 1.5 && (turned.at - turned.at.round()).abs() < 0.01, "{turned:?}");

    session.set_bars(Some(Bars { animates: false, ..Bars::default() })).unwrap();
    leap(&mut session, 200.0);
    let (jumped, samples) = session.glide_until(list, 1.0, Until::Rest).unwrap();
    assert!((jumped.at - 200.0).abs() < 0.01, "{jumped:?}");
    let still = |s: &Sample| (s.value - 200.0).abs() < 0.01 || (s.value - turned.at).abs() < 0.01;
    assert!(samples.iter().all(still), "it moved without animations");
}

#[test]
fn a_move_finds_a_row_of_unknown_height() {
    let source = GLIDES.replace("height: 50", "width: 360, height: 40 + n % 7 * 13 + (n > 500 ? 60 : 0)");
    for target in [700, 20, 970] {
        let found = source.replace("n % 3 == 0 ? #eceff1", &format!("n == {target} ? #1e88e5"));
        let (mut session, list) = lively(&found, 1.0);
        session.send("jump", &[integer(target)]).unwrap();
        let (moved, _) = session.glide_until(list, 1.0, Until::Rest).unwrap();
        println!("{target}: {moved:?}");
        assert!(moved.room >= 0.0 && moved.at == moved.rest, "{moved:?}");
        let drawn = session.capture().unwrap();
        let blue = drawn.pixels()[(2 * drawn.width() + 180) as usize] & 0xff_ffff;
        assert_eq!(blue, 0x1e_88e5, "row {target} isn't at the top");
        assert!(differs(&mut session, &format!("row-{target}")).is_none());
    }
}
