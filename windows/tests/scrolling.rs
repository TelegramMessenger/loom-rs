#![cfg(windows)]

use std::fs;
use std::path::Path;

use loom_engine::ffi::{
    LOOM_BUTTON_LEFT, LOOM_CURVE_BEZIER, LOOM_POINTER_DOWN, LOOM_POINTER_MOUSE, LOOM_POINTER_UP, LOOM_VALUE_INT,
    LOOM_VALUE_NUMBER, LoomCurve, LoomPoint, LoomPointer, LoomValue, LoomValueAs,
};
use loom_engine::loom_curve_at;
use loom_page::curve::Curve;
use loom_windows::{Bars, Picture, Push, Sample, Session, compare_near, set_settles, software_adapter};

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 600.0;
const TOLERANCE: u8 = 2;
const SOFTWARE_ARROW_MARGIN: u8 = 4;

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
        let moved = session.scroll(list, Push::Fling(velocity), 50, 0.1, 7.0).unwrap();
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

const HEADERS: &str = r##"title "Headers"
state rows = range(1000)
state top = 0
on above(count) { rows = range(0 - count, 1000) }
on taller(by) { top = by }
ScrollView {
    VStack(spacing: 0) {
        Rect().frame(width: 360, height: 70 + top).background("#ffe082")
        List(spacing: 0) {
            for n in rows key n {
                if n % 10 == 0 {
                    Text("head \(n)").frame(width: 360, height: 30).background(n % 20 == 0 ? "#b71c1c" : "#0d47a1").sticky()
                } else {
                    Text("row \(n)").frame(width: 360, height: 50).background(n % 2 == 0 ? "#eceff1" : "#ffffff")
                }
            }
        }.padding(top: 12)
        Rect().frame(width: 360, height: 900).background("#a5d6a7")
    }
}INSET
"##;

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
fn a_fixed_header_is_never_pushed_away() {
    let mut session = open(&headers(0.0).replace(".sticky()", ".sticky(n == 10 ? \"fixed\" : false)"), 1.5);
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
    let (mut pushed, mut last, mut fastest) = (0, 0.0, 0.0_f64);
    for k in 0..40 {
        if k % 8 == 0 {
            last = 5_000.0 + 4_321.0 * f64::from(k / 8);
            session.scroll_to(list, last).unwrap();
        }
        let velocity = if k % 8 < 4 { 2_000.0 } else { -2_000.0 };
        let mut moving = session.scroll(list, Push::Fling(velocity), 1, 0.0, 0.05).unwrap();
        for _ in 0..20 {
            if moving.at != last {
                break;
            }
            moving = session.scroll(list, Push::Fling(0.0), 0, 0.0, 0.01).unwrap();
        }
        assert!(moving.at != last, "{moving:?}");
        fastest = fastest.max((moving.at - last).abs());
        last = moving.at;
        let drawn = session.capture().unwrap();
        let column: Vec<u32> =
            (0..70).map(|y| drawn.pixels()[(y * drawn.width() + 300) as usize] & 0xff_ffff).collect();
        let seen = || format!("capture {k}, near {}: {:06x?}", moving.at, &column[..34]);
        let edge = usize::from(!HEADS.contains(&column[0]));
        assert!(edge == 0 || blends(column[0]) && HEADS.contains(&column[1]), "no header at the edge, {}", seen());
        let height = column[edge..].iter().take_while(|&&pixel| pixel == column[edge]).count();
        if edge + height < 30 {
            pushed += 1;
            let next = column[edge + height..].iter().position(|pixel| HEADS.contains(pixel));
            assert!(next.is_some_and(|gap| gap <= 1), "a header is cut, {}", seen());
            assert!(next == Some(0) || blends(column[edge + height]), "there is a gap, {}", seen());
        }
    }
    println!("{pushed} of 40 captures had a header pushed away, up to {fastest} px between two");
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
    let ground = if dark { "#000000" } else { "#ffffff" };
    let (w, h) = if across { (extent, height) } else { (width, extent) };
    let axis = if across { "(.horizontal)" } else { "" };
    let source = format!(
        "title \"List\"\nScrollView{axis} {{ Rect().frame(width: {w}, height: {h}).background(\"{ground}\") }}\n"
    );
    let mut session = Session::open(&source, f64::from(width), f64::from(height), 1.5).unwrap();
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
        session.play(if state == "wide" { 0.5 } else { 0.05 }).unwrap();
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

fn bar_of(session: &mut Session) -> (Option<(u32, u32)>, bool) {
    let drawn = session.capture().unwrap();
    let (w, h) = (drawn.width(), drawn.height());
    let pixel = |x: u32, y: u32| drawn.pixels()[(y * w + x) as usize] as u8;
    let dark = |y: &u32| pixel(w - 7, *y) < 200;
    let thumb = (27..h - 27).find(dark).zip((27..h - 27).rev().find(dark));
    (thumb, pixel(w - 15, h - 40) != 255)
}

#[test]
fn the_bar_comes_widens_and_goes() {
    let mut session = list_of(360, 600, 950, false, false);
    let list = session.scroll_index(0).unwrap();
    assert_eq!(bar_of(&mut session), (None, false), "before anything");
    session.scroll_to(list, 100.0).unwrap();
    assert!(bar_of(&mut session).0.is_some(), "after a jump");
    session.play(0.5).unwrap();
    assert!(bar_of(&mut session).0.is_some(), "half a second after a jump");
    session.play(1.4).unwrap();
    assert_eq!(bar_of(&mut session), (None, false), "1.9 s after a jump");

    session.hover(list, 100.0, 100.0).unwrap();
    session.play(2.5).unwrap();
    assert!(matches!(bar_of(&mut session), (Some(_), false)), "2.5 s after the mouse moved");
    session.play(0.9).unwrap();
    assert_eq!(bar_of(&mut session), (None, false), "3.4 s after the mouse moved");

    session.hover(list, 354.0, 300.0).unwrap();
    session.play(0.2).unwrap();
    assert!(matches!(bar_of(&mut session), (Some(_), false)), "0.2 s over the bar");
    session.play(0.4).unwrap();
    assert!(matches!(bar_of(&mut session), (Some(_), true)), "0.6 s over the bar");
    session.play(3.5).unwrap();
    assert!(matches!(bar_of(&mut session), (Some(_), true)), "still over the bar");
    session.leave(list).unwrap();
    session.play(0.7).unwrap();
    assert!(matches!(bar_of(&mut session), (Some(_), false)), "0.7 s after it left");
    session.play(1.6).unwrap();
    assert_eq!(bar_of(&mut session), (None, false), "2.3 s after it left");

    session.hover(list, 354.0, 300.0).unwrap();
    session.play(0.2).unwrap();
    session.hover(list, 100.0, 300.0).unwrap();
    session.play(0.6).unwrap();
    assert!(matches!(bar_of(&mut session), (Some(_), false)), "left before it widened");

    session.set_bars(Some(Bars { dark: false, always: true, animates: true })).unwrap();
    session.play(4.0).unwrap();
    assert!(matches!(bar_of(&mut session), (Some(_), true)), "always there");
    session.reopen().unwrap();
    assert!(matches!(bar_of(&mut session), (Some(_), true)), "after the renderer is made again");
    session.check_against_fresh().unwrap();
    session.set_bars(None).unwrap();
    assert_eq!(bar_of(&mut session), (None, false), "no bars");
}

#[test]
fn the_bar_follows_a_fling() {
    let mut session = list_of(360, 600, 5_000, false, false);
    let list = session.scroll_index(0).unwrap();
    session.hover(list, 100.0, 100.0).unwrap();
    let top = |at: f64| {
        let room = 598.0 - 24.0;
        let thumb = (room * 600.0 / 5_000.0 * 1.5_f64).round() / 1.5;
        (1.0 + 12.0 + 3.0 + at.min(4_400.0) / 4_400.0 * (room - thumb)) * 1.5
    };
    let mut last = 0;
    for _ in 0..20 {
        let before = session.scroll(list, Push::Fling(1_500.0), 1, 0.0, 0.05).unwrap().at;
        let (thumb, _) = bar_of(&mut session);
        let (after, _) = session.scroll_at(list).unwrap();
        let first = thumb.expect("the bar is there while the list moves").0;
        let (from, to) = (top(before.min(after)).max(27.0) - 2.0, top(before.max(after)) + 3.0);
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
        let moving = session.scroll(list, push, 1, 0.0, 0.1).unwrap();
        assert!(moving.rest > moving.at, "{moving:?}");
        assert!(bar_of(&mut session).0.is_some(), "{push:?}");
        let (at, _) = session.scroll_at(list).unwrap();
        session.scroll_to(list, at).unwrap();
        session.play(3.4).unwrap();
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

    let source =
        "ScrollView { Rect().frame(width: 360, height: 5000).background(\"#ffffff\") }.scrollIndicators(false)";
    let mut hidden = Session::open(&format!("title \"List\"\n{source}\n"), 360.0, 600.0, 1.5).unwrap();
    hidden.set_bars(Some(Bars { always: true, ..Bars::default() })).unwrap();
    let list = hidden.scroll_index(0).unwrap();
    let visuals = hidden.visual_count();
    hidden.hover(list, 100.0, 100.0).unwrap();
    hidden.scroll_to(list, 500.0).unwrap();
    assert_eq!((bar_of(&mut hidden).0, hidden.visual_count()), (None, visuals));
}

const GLIDES: &str = r##"title "Glides"
import scroll
on jump(n) { scroll.to("rows", n, "top") }
on leap(to) { scroll.toOffset("rows", to) }
ScrollView {
    List(spacing: 0) {
        for n in range(1000) key n {
            Text("row \(n)").frame(height: 50).background(n % 3 == 0 ? "#eceff1" : "#ffffff")
        }
    }
}.id("rows")
"##;

const STRIP: &str = r##"title "Strip"
import scroll
on leap(to) { scroll.toOffset("strip", to) }
ScrollView(.horizontal) {
    HStack(spacing: 0) {
        for n in range(40) key n {
            Text("\(n)").frame(width: 60, height: 60).background(n % 3 == 0 ? "#eceff1" : "#ffffff")
        }
    }
}.id("strip")
"##;

const TURNED: &str = r##"title "Turned"
state page = 0
on turn(to) { page = to }
Pager(selection: $page) {
    for n in range(12) key n {
        Text("\(n)").frame(width: 360, height: 600).background(n % 2 == 0 ? "#ffcdd2" : "#c8e6c9")
    }
}
"##;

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
    (0..=4000).map(|i| error(start - 0.02 + f64::from(i) * 1e-5)).fold(f64::INFINITY, f64::min)
}

fn lively(source: &str, scale: f64) -> (Session, u32) {
    let mut session = open(source, scale);
    session.update(loom_windows::now()).unwrap();
    assert!(session.live(1.0), "the clock did not anchor");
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
        let (moved, samples) = session.glide(list, 0.8).unwrap();
        let worst = off(&samples, from, to, 0.35, &EASE);
        println!("to {to}: off by {worst:.4}, {moved:?}");
        assert!(worst < 0.1, "off by {worst} on the way to {to}");
        assert!(moved.at == to && moved.rest == to && moved.room >= 0.0, "{moved:?}");
    }
    leap(&mut session, 0.0);
    let (top, _) = session.glide(list, 0.8).unwrap();
    assert!(top.at == 0.0 && top.rest == 0.0, "{top:?}");
    session.send("jump", &[integer(700)]).unwrap();
    let (moved, samples) = session.glide(list, 0.8).unwrap();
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
            let (moved, samples) = session.glide(list, 0.8).unwrap();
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

#[test]
fn a_move_gives_way() {
    let (mut session, list) = lively(GLIDES, 1.0);
    leap(&mut session, 500.0);
    let (half, _) = session.glide(list, 0.1).unwrap();
    assert!(half.at > 50.0 && half.at < 499.0 && half.rest == 500.0, "{half:?}");
    leap(&mut session, 100.0);
    let (back, samples) = session.glide(list, 0.8).unwrap();
    assert!(samples.windows(2).all(|w| (w[1].value - w[0].value).abs() < 60.0), "the second move jumped");
    assert_eq!((back.at, back.rest), (100.0, 100.0));

    leap(&mut session, 600.0);
    session.glide(list, 0.08).unwrap();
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
        amount: 0.0,
        time: loom_windows::now(),
    };
    session.point(&hand).unwrap();
    let (stopped, _) = session.glide(list, 0.5).unwrap();
    assert!(stopped.at < 599.0 && stopped.at == stopped.rest, "{stopped:?}");
    assert!((stopped.at - stopped.at.round()).abs() < 0.01, "{stopped:?}");
    hand.action = LOOM_POINTER_UP;
    session.point(&hand).unwrap();

    leap(&mut session, 100.0);
    session.glide(list, 0.8).unwrap();
    leap(&mut session, 700.0);
    session.glide(list, 0.05).unwrap();
    let turned = session.scroll(list, Push::Wheel(1.0), 1, 0.0, 1.5).unwrap();
    assert!((turned.at - 790.0).abs() < 1.5 && (turned.at - turned.at.round()).abs() < 0.01, "{turned:?}");

    session.set_bars(Some(Bars { animates: false, ..Bars::default() })).unwrap();
    leap(&mut session, 200.0);
    let (jumped, samples) = session.glide(list, 0.3).unwrap();
    assert!((jumped.at - 200.0).abs() < 0.01, "{jumped:?}");
    let still = |s: &Sample| (s.value - 200.0).abs() < 0.01 || (s.value - turned.at).abs() < 0.01;
    assert!(samples.iter().all(still), "it moved without animations");
}

#[test]
fn a_move_finds_a_row_of_unknown_height() {
    let source = GLIDES.replace("height: 50", "width: 360, height: 40 + n % 7 * 13 + (n > 500 ? 60 : 0)");
    for target in [700, 20, 970] {
        let found = source.replace("n % 3 == 0 ? \"#eceff1\"", &format!("n == {target} ? \"#1e88e5\""));
        let (mut session, list) = lively(&found, 1.0);
        session.send("jump", &[integer(target)]).unwrap();
        let (moved, _) = session.glide(list, 1.0).unwrap();
        println!("{target}: {moved:?}");
        assert!(moved.room >= 0.0 && moved.at == moved.rest, "{moved:?}");
        let drawn = session.capture().unwrap();
        let blue = drawn.pixels()[(2 * drawn.width() + 180) as usize] & 0xff_ffff;
        assert_eq!(blue, 0x1e_88e5, "row {target} isn't at the top");
        assert!(differs(&mut session, &format!("row-{target}")).is_none());
    }
}
