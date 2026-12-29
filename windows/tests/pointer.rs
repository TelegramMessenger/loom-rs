#![cfg(windows)]

use loom_engine::ffi::{
    LOOM_BUTTON_LEFT, LOOM_BUTTON_RIGHT, LOOM_CURSOR_ARROW, LOOM_CURSOR_HAND, LOOM_POINTER_CANCEL, LOOM_POINTER_DOWN,
    LOOM_POINTER_KEEPS, LOOM_POINTER_KEEPS_ACROSS, LOOM_POINTER_LEAVE, LOOM_POINTER_MOUSE, LOOM_POINTER_MOVE,
    LOOM_POINTER_PEN, LOOM_POINTER_TOUCH, LOOM_POINTER_UP, LOOM_POINTER_USED, LOOM_POINTER_WHEEL, LOOM_VALUE_BOOL,
    LoomPoint, LoomPointer, LoomPointerResult, LoomValue, LoomValueAs,
};
use loom_windows::{Bars, Push, Sample, Scrolling, Session, Touch, Until, now, pump, set_settles};

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 600.0;
const BAR: f64 = WIDTH - 7.0;

const ROWS: &str = r#"component Page {
    event tap(n: int)
    event over(n: int)
    event out(n: int)

    ScrollView {
        List {
            for n in range(100) {
                Text("row \(n)")
                    .frame(width: 360, height: 50)
                    .onTap { emit tap(n) }
                    .onHover { e => if e.inside { emit over(n) } else { emit out(n) } }
            }
        }
    }
}
"#;

fn rows_in(before: &str, after: &str) -> String {
    ROWS.replacen("    ScrollView {", &format!("    {before}ScrollView {{"), 1).replacen(
        "\n    }\n}",
        &format!("\n    }}{after}\n}}"),
        1,
    )
}

struct Hand {
    session: Session,
    kind: u32,
    time: f64,
}

impl Hand {
    fn over(source: &str, kind: u32) -> Hand {
        Hand::scaled(source, kind, 1.0)
    }

    fn scaled(source: &str, kind: u32, scale: f64) -> Hand {
        let mut session = Session::open(&format!("// converted\n{source}"), WIDTH, HEIGHT, scale).unwrap();
        session.set_bars(Some(Bars { dark: false, always: false, animates: true })).unwrap();
        let time = now();
        session.update(time).unwrap();
        Hand { session, kind, time }
    }

    fn mouse(source: &str) -> Hand {
        Hand::over(source, LOOM_POINTER_MOUSE)
    }

    fn pointer(&mut self, action: u32, button: u32, x: f64, y: f64) -> LoomPointer {
        self.time = self.time.max(now());
        LoomPointer {
            action,
            kind: self.kind,
            id: 1,
            button,
            modifiers: 0,
            clicks: 0,
            position: LoomPoint { x, y },
            wheel: LoomPoint { x: 0.0, y: 0.0 },
            phase: 0,
            momentum: false,
            precise: false,
            taken: false,
            amount: 0.0,
            time: self.time,
        }
    }

    fn wheel(&mut self, x: f64, y: f64, lines: f64) {
        let wheel = LoomPoint { x: 0.0, y: lines };
        let pointer = LoomPointer { wheel, ..self.pointer(LOOM_POINTER_WHEEL, LOOM_BUTTON_LEFT, x, y) };
        self.session.wheel(&pointer).unwrap();
    }

    fn send(&mut self, action: u32, button: u32, x: f64, y: f64) -> (LoomPointerResult, [u64; 2]) {
        let pointer = self.pointer(action, button, x, y);
        let sent = self.session.point(&pointer).unwrap();
        self.session.update(self.time).unwrap();
        sent
    }

    fn moves(&mut self, x: f64, y: f64) {
        self.send(LOOM_POINTER_MOVE, LOOM_BUTTON_LEFT, x, y);
    }

    fn down(&mut self, x: f64, y: f64) -> (LoomPointerResult, [u64; 2]) {
        self.send(LOOM_POINTER_DOWN, LOOM_BUTTON_LEFT, x, y)
    }

    fn up(&mut self, x: f64, y: f64) {
        self.send(LOOM_POINTER_UP, LOOM_BUTTON_LEFT, x, y);
    }

    fn glides_on(&mut self, rate: f64) -> (Scrolling, Vec<Sample>) {
        let list = self.session.scroll_index(0).unwrap();
        self.session.pace(0.0).unwrap();
        let past = self.at(0) + 1_000.0;
        self.session.glide_until(list, rate, Until::Past(past)).unwrap()
    }

    fn stops_the_clock(&mut self) -> (f64, f64) {
        let clock = self.session.pace(0.0).unwrap();
        while self.session.hear().unwrap() {}
        (clock, self.at(0))
    }

    fn drops_on_the_way(&mut self, x: f64, y: f64) -> f64 {
        let (_, at) = self.stops_the_clock();
        self.up(x, y);
        at
    }

    fn click(&mut self, x: f64, y: f64) -> Vec<String> {
        self.down(x, y);
        self.up(x, y);
        self.session.events()
    }

    fn passes(&mut self, seconds: f64) {
        self.time += seconds;
        self.session.update(self.time).unwrap();
    }

    fn at(&self, nth: u32) -> f64 {
        self.session.scroll_at(self.session.scroll_index(nth).unwrap()).unwrap().0
    }

    fn touch(&self, nth: u32) -> Touch {
        self.session.scroll_touch(self.session.scroll_index(nth).unwrap()).unwrap()
    }

    fn list(&self, nth: u32) -> u64 {
        self.session.item_id(self.session.scroll_index(nth).unwrap())
    }

    fn hears_until(&mut self, at: f64) {
        self.goes_on(0.0, at, |_| {});
    }

    fn goes_on(&mut self, from: f64, points: f64, mut each_time: impl FnMut(&mut Hand)) {
        let begun = now();
        loop {
            pump();
            self.session.hear().unwrap();
            if (self.at(0) - from) * points.signum() >= points.abs() {
                return;
            }
            assert!(now() - begun < SURELY, "heard of {}, not of {}", self.at(0), from + points);
            each_time(self);
        }
    }

    fn speed_over(&mut self, points: f64, refreshes: f64, mut each_time: impl FnMut(&mut Hand)) -> f64 {
        self.goes_on(self.at(0), 50.0 * points.signum(), &mut each_time);
        let (begun, from) = self.stops_the_clock();
        self.session.pace(refreshes).unwrap();
        self.goes_on(from, points, &mut each_time);
        let (ended, to) = self.stops_the_clock();
        self.session.pace(1.0).unwrap();
        println!(
            "{refreshes} refreshes a frame: {:.0} points in {:.3} s of the compositor's clock",
            to - from,
            ended - begun
        );
        (to - from) / (ended - begun)
    }

    fn stirs(&mut self) -> u32 {
        let mut stirred = 0;
        for _ in 0..60 {
            pump();
            stirred += u32::from(self.session.hear().unwrap());
            self.time = self.time.max(now());
            if self.session.next() <= self.time {
                stirred += 1;
                self.passes(0.0);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        stirred
    }

    fn hears_nothing_for(&self, seconds: f64) {
        std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
    }

    fn is_told_where_its_list_is(&mut self, first_row: f64, when: &str) {
        let list = self.session.scroll_index(0).unwrap();
        let (rested, samples) = self.session.glide_until(list, 1.0, Until::Rest).unwrap();
        let (told, shown) = (self.at(0), samples.last().unwrap().value);
        assert!((told - shown).abs() < 0.5, "{when}: told {told}, shown at {shown}, {rested:?}");
        self.passes(0.6);
        self.session.events();
        let place = ((shown + 75.0) / 50.0).floor();
        let row = place + first_row;
        let events = self.click(100.0, (place + 0.5) * 50.0 - shown);
        println!("{when}: told {told}, shown at {shown}: {events:?}");
        assert!(events.contains(&format!("tap {row}")), "{when}: {events:?}, not row {row}");
    }
}

#[test]
fn presses_reach_the_page() {
    let mut hand = Hand::mouse(
        r#"component Page {
    event tap()
    event double()
    event other()
    event long()
    event menu()

    VStack(alignment: .center) {
        Rectangle().frame(width: 100, height: 50).onTap { emit tap() }.onDoubleTap { emit double() }
        Rectangle()
            .frame(width: 100, height: 50)
            .onTap { emit other() }
            .onLongPress { emit long() }
            .onMenu { emit menu() }
            .cursor(.hand)
            .tooltip("What it is")
        Spacer()
    }.frame(width: 360, height: 600)
}"#,
    );
    let x = WIDTH / 2.0;
    const AHEAD_OF_THE_CLOCK: f64 = 60.0;
    hand.passes(AHEAD_OF_THE_CLOCK);
    let first = hand.click(x, 25.0);
    hand.passes(0.3);
    let second = hand.click(x, 25.0);
    assert_eq!((first.len(), second.contains(&"double".to_string())), (1, true), "{first:?} {second:?}");
    hand.passes(1.0);
    hand.session.events();
    assert_eq!(hand.click(x, 25.0), ["tap"], "a second later");
    hand.passes(1.0);
    hand.click(x, 25.0);
    hand.passes(1.0);
    hand.session.events();
    assert_eq!(hand.click(x + 10.0, 25.0), ["tap"]);
    assert_eq!(hand.click(x, 25.0), ["tap"], "too far for a double click");

    assert_eq!((hand.session.cursor(), hand.session.tooltip()), (LOOM_CURSOR_ARROW, String::new()));
    hand.moves(x, 75.0);
    assert_eq!((hand.session.cursor(), hand.session.tooltip().as_str()), (LOOM_CURSOR_HAND, "What it is"));
    hand.send(LOOM_POINTER_DOWN, LOOM_BUTTON_RIGHT, x, 75.0);
    hand.send(LOOM_POINTER_UP, LOOM_BUTTON_RIGHT, x, 75.0);
    assert_eq!(hand.session.events(), ["menu"]);
    hand.down(x, 75.0);
    hand.passes(1.0);
    hand.up(x, 75.0);
    assert_eq!(hand.session.events(), ["long"]);
    hand.send(LOOM_POINTER_LEAVE, LOOM_BUTTON_LEFT, -1.0, 85.0);
    assert_eq!((hand.session.cursor(), hand.session.tooltip()), (LOOM_CURSOR_ARROW, String::new()));
}

#[test]
fn the_arrows_and_the_track_scroll() {
    let mut hand = Hand::mouse(ROWS);
    hand.moves(BAR, 300.0);
    for (y, by) in
        [(HEIGHT - 6.0, 16.0), (HEIGHT - 6.0, 16.0), (6.0, -16.0), (400.0, 600.0), (400.0, 600.0), (14.0, -600.0)]
    {
        let before = hand.at(0);
        let (result, _) = hand.down(BAR, y);
        assert_eq!(result.flags, LOOM_POINTER_USED);
        hand.up(BAR, y);
        assert_eq!(hand.at(0) - before, by, "pressed at {y}");
    }
    hand.down(BAR, HEIGHT - 6.0);
    let start = hand.at(0);
    let pressed = hand.time;
    assert!((hand.session.tick(pressed) - pressed - 0.5).abs() < 0.001);
    hand.session.tick(pressed + 0.4);
    assert_eq!(hand.at(0), start, "before it repeats");
    for i in 0..10 {
        hand.session.tick(pressed + 0.501 + f64::from(i) * 0.051);
    }
    assert_eq!(hand.at(0) - start, 160.0);
    hand.moves(BAR, 300.0);
    hand.session.tick(pressed + 2.0);
    assert_eq!(hand.at(0) - start, 160.0, "held, but not over the arrow");
    hand.up(BAR, 300.0);
    assert_eq!(hand.session.tick(pressed + 3.0), f64::INFINITY);
    assert!(hand.session.events().iter().all(|e| !e.starts_with("tap")));
}

#[test]
fn the_track_stops_at_the_pointer() {
    let mut hand = Hand::mouse(ROWS);
    hand.moves(BAR, 300.0);
    hand.down(BAR, 400.0);
    let pressed = hand.time;
    for i in 0..20 {
        hand.session.tick(pressed + 0.501 + f64::from(i) * 0.051);
    }
    let at = hand.at(0);
    assert!(at > 1_800.0 && at < 4_400.0, "{at}");
    hand.up(BAR, 400.0);
    hand.down(BAR, 400.0);
    hand.moves(BAR, 420.0);
    assert_ne!(hand.at(0), at, "the thumb is under the pointer");
}

#[test]
fn the_thumb_follows_the_pointer() {
    let mut hand = Hand::mouse(ROWS);
    hand.moves(BAR, 300.0);
    hand.down(BAR, 30.0);
    assert_eq!(hand.at(0), 0.0);
    let room = 598.0 - 24.0 - 69.0;
    for (x, y) in [(BAR, 130.0), (BAR, 30.5), (-400.0, 280.0), (BAR, 5_000.0), (BAR, -100.0), (BAR, 330.0)] {
        hand.moves(x, y);
        let to = ((y - 30.0) / room * 4_400.0).clamp(0.0, 4_400.0);
        assert!((hand.at(0) - to).abs() < 1.0, "{} at {y}, not {to}", hand.at(0));
        assert_eq!(hand.at(0).fract(), 0.0);
    }
    hand.up(BAR, 330.0);
    hand.moves(BAR, 100.0);
    assert!((hand.at(0) - 300.0 / room * 4_400.0).abs() < 1.0, "let go");
    let events = hand.session.events();
    assert!(events.iter().all(|e| !e.starts_with("tap") && !e.starts_with("over")), "{events:?}");
}

#[test]
fn the_row_under_the_bar_is_not_under_the_pointer() {
    let mut hand = Hand::mouse(ROWS);
    hand.moves(100.0, 125.0);
    assert_eq!(hand.session.events(), ["over 2"]);
    hand.moves(BAR, 125.0);
    assert_eq!(hand.session.events(), ["out 2"]);
    hand.moves(100.0, 175.0);
    assert_eq!(hand.session.events(), ["over 3"]);
    hand.down(100.0, 175.0);
    hand.moves(BAR, 175.0);
    hand.up(BAR, 175.0);
    assert!(hand.session.events().contains(&"tap 3".to_string()), "a press that began on the row stays with it");
    hand.session.set_bars(None).unwrap();
    hand.moves(BAR, 125.0);
    assert!(hand.session.events().contains(&"over 2".to_string()), "no bar");
}

fn compositor_answers_in(session: &mut Session) -> f64 {
    let asked = now();
    session.pace(1.0).unwrap();
    now() - asked
}

#[test]
fn a_press_stops_a_moving_list() {
    const TRIES: usize = 10;
    const FAST: f64 = 12_000.0;
    const TOO_LATE: f64 = 100.0;
    const MOST_OF_THE_WAY_LEFT: f64 = 0.9;
    const SLOW: f64 = 0.25;
    const SHORT_WHEN_SLOW: f64 = 10.0;
    let mut hand = Hand::mouse(&ROWS.replace("range(100)", "range(1000)"));
    let list = hand.session.scroll_index(0).unwrap();
    let (mut late, mut slow) = (0, 0);
    let stopped = (0..TRIES).find_map(|_| {
        hand.session.scroll_to(list, 0.0).unwrap();
        let before = compositor_answers_in(&mut hand.session);
        let flung = hand.session.scroll_until(list, Push::Fling(FAST), u32::MAX, 0.0, Until::Moving).unwrap();
        if flung.at <= 100.0 {
            hand.session.scroll_until(list, Push::Fling(0.0), 0, 0.0, Until::Past(100.0)).unwrap();
        }
        hand.session.events();
        let (moving, resting) = hand.session.scroll_at(list).unwrap();
        if moving >= resting - TOO_LATE {
            late += 1;
            return None;
        }
        assert_eq!(hand.down(100.0, 300.0).1, [0, 0], "a list takes no mouse");
        hand.up(100.0, 300.0);
        let unseen = hand.session.scroll_until(list, Push::Fling(0.0), 0, 0.0, Until::Rest).unwrap().unseen;
        let (at, rest) = hand.session.scroll_at(list).unwrap();
        let after = compositor_answers_in(&mut hand.session);
        println!("pressed at {moving}, stopped at {at}, on the way to {resting}");
        println!("the compositor answered in {before:.3} s and {after:.3} s, and drew nothing for {unseen:.3} s");
        assert!(moving > 100.0 && at >= moving.round() && at == rest, "{moving} {at} {rest}, not {resting}");
        assert!((at - at.round()).abs() < 0.01, "between pixels: {at}");
        assert!(hand.session.events().iter().all(|e| !e.starts_with("tap")));
        if before.max(after).max(unseen) > SLOW {
            slow += 1;
            return (at < resting - SHORT_WHEN_SLOW).then_some(at);
        }
        let went_on = (at - moving) / (resting - moving);
        assert!(went_on < MOST_OF_THE_WAY_LEFT, "pressed at {moving}, it went on to {at} of {resting}");
        Some(at)
    });
    let at = stopped.unwrap_or_else(|| {
        panic!("of {TRIES} tries, {late} came too late to press, and in {slow} the compositor was slow and the list went on")
    });
    hand.passes(0.01);
    let row = ((at + 300.0) / 50.0).floor();
    assert!(hand.click(100.0, 300.0).contains(&format!("tap {row}")), "the next press taps");
}

#[test]
fn a_finger_goes_to_the_list_it_scrolls() {
    let source = "component Page {
    event strip(n: int)
    event drag(dx: number)
    event tap()

    ScrollView {
        VStack {
            ScrollView(.horizontal) {
                HStack {
                    for n in range(20) { Rectangle().frame(width: 100, height: 100).onTap { emit strip(n) } }
                }
            }.frame(width: 360, height: 100)
            ScrollView(.horizontal) { Rectangle().frame(width: 100, height: 100) }.frame(width: 360, height: 100)
            Rectangle().frame(width: 360, height: 100).onDrag { e => emit drag(e.dx) }
            Rectangle().frame(width: 360, height: 2000).onTap { emit tap() }
        }
    }
}";
    let mut hand = Hand::over(source, LOOM_POINTER_TOUCH);
    let (outer, strip) = (hand.list(0), hand.list(1));
    for (y, flags, to) in
        [(50.0, 0, [strip, outer]), (150.0, 0, [outer, 0]), (250.0, LOOM_POINTER_KEEPS, [0, 0]), (400.0, 0, [outer, 0])]
    {
        let (result, redirected) = hand.down(50.0, y);
        assert_eq!((result.flags & LOOM_POINTER_KEEPS, redirected), (flags, to), "touched at {y}");
        hand.send(LOOM_POINTER_CANCEL, LOOM_BUTTON_LEFT, 50.0, y);
        assert_eq!(hand.session.events(), Vec::<String>::new(), "the list took it at {y}");
    }
    assert_eq!(hand.click(50.0, 400.0), ["tap"], "not moved");
    hand.down(50.0, 250.0);
    hand.moves(80.0, 250.0);
    hand.up(80.0, 250.0);
    assert!(hand.session.events().contains(&"drag 30".to_string()));
}

#[test]
fn a_row_that_swipes_keeps_the_finger_across() {
    let source = ROWS.replace(
        ".onTap",
        r#".reveal(trailing: [RevealAction(id: "pin", title: "Pin")]).onReveal { emit tap(n) }.onTap"#,
    );
    let mut hand = Hand::over(&source, LOOM_POINTER_TOUCH);
    let (result, redirected) = hand.down(50.0, 100.0);
    assert_eq!(result.flags & LOOM_POINTER_KEEPS_ACROSS, LOOM_POINTER_KEEPS_ACROSS);
    assert_eq!(redirected, [hand.list(0), 0], "it still scrolls down");
}

const TAKEN: Touch = Touch { on: true, listed: true };
const LET_GO: Touch = Touch { on: false, listed: false };
const LET_GO_LATE: Touch = Touch { on: false, listed: true };

fn movable() -> String {
    ROWS.replacen("event tap(n: int)", "event tap(n: int)\n    event moved(from: int, to: int)", 1).replacen(
        "\n            }\n",
        "
            }.onMove { e =>
                let before = e.before ?? 100
                emit moved(e.key, before > e.key ? before - 1 : before)
            }
",
        1,
    )
}

#[test]
fn a_list_lets_go_of_a_finger_or_a_pen_that_lifts_a_row_until_it_is_up() {
    for kind in [LOOM_POINTER_TOUCH, LOOM_POINTER_PEN] {
        for ends in [LOOM_POINTER_UP, LOOM_POINTER_CANCEL] {
            let mut hand = Hand::over(&movable(), kind);
            assert_eq!(hand.down(50.0, 125.0).1, [hand.list(0), 0], "{kind} scrolls the list");
            hand.passes(0.2);
            assert_eq!(hand.touch(0), TAKEN, "{kind} still scrolls before the hold");
            hand.passes(0.2);
            assert_eq!(hand.touch(0), LET_GO, "{kind} holds a row");
            hand.moves(50.0, 185.0);
            assert_eq!(hand.touch(0), LET_GO, "{kind} moves the row");
            let end = hand.pointer(ends, LOOM_BUTTON_LEFT, 50.0, 185.0);
            hand.session.point(&end).unwrap();
            assert_eq!(hand.touch(0), TAKEN, "{kind} is done with {ends}, before any update");
            hand.passes(0.0);
            assert_eq!(hand.touch(0), TAKEN, "{kind} is done with {ends}");
            let moved = hand.session.events().contains(&"moved 2 3".to_string());
            assert_eq!(moved, ends == LOOM_POINTER_UP, "{kind} ended with {ends}");
        }
    }
}

#[test]
fn a_list_that_hears_late_of_a_hold_is_only_turned_off() {
    let mut hand = Hand::over(&movable(), LOOM_POINTER_TOUCH);
    for late in [0.47, 0.6] {
        hand.down(50.0, 125.0);
        hand.passes(late);
        assert_eq!(hand.touch(0), LET_GO_LATE, "{late} s");
        hand.up(50.0, 125.0);
        assert_eq!(hand.touch(0), TAKEN, "{late} s");
    }
}

#[test]
fn a_list_goes_by_the_finger_that_rests_on_it_longest() {
    let source = "component Page {
    event menu()

    ScrollView {
        List {
            for n in range(100) {
                if n == 2 {
                    Rectangle().frame(width: 360, height: 50).onMenu { emit menu() }
                } else {
                    Rectangle().frame(width: 360, height: 50)
                }
            }
        }
    }
}";
    for (rests, let_go) in [(0.0, LET_GO), (0.2, LET_GO_LATE), (0.7, LET_GO_LATE)] {
        let mut hand = Hand::over(source, LOOM_POINTER_TOUCH);
        let resting = LoomPointer { id: 2, ..hand.pointer(LOOM_POINTER_DOWN, LOOM_BUTTON_LEFT, 50.0, 375.0) };
        hand.session.point(&resting).unwrap();
        let holding = LoomPointer {
            time: resting.time + rests,
            ..hand.pointer(LOOM_POINTER_DOWN, LOOM_BUTTON_LEFT, 50.0, 125.0)
        };
        hand.session.point(&holding).unwrap();
        hand.time = holding.time;
        hand.passes(0.4);
        assert_eq!(hand.session.events(), ["menu"], "after {rests} s");
        assert_eq!(hand.touch(0), let_go, "after {rests} s");
        hand.up(50.0, 125.0);
        assert_eq!(hand.touch(0), TAKEN, "after {rests} s");
    }
}

#[test]
fn a_list_that_scrolls_again_during_a_hold_leaves_the_finger_alone() {
    let mut hand = Hand::over(&movable(), LOOM_POINTER_TOUCH);
    hand.down(50.0, 125.0);
    hand.passes(0.4);
    let list = hand.session.scroll_index(0).unwrap();
    hand.session.resize(WIDTH, 6_000.0).unwrap();
    hand.passes(0.0);
    assert_eq!(hand.session.scroll_touch(list), None, "all its rows are on the page");
    hand.session.resize(WIDTH, HEIGHT).unwrap();
    hand.passes(0.0);
    assert_eq!(hand.touch(0), LET_GO);
    hand.up(50.0, 125.0);
    assert_eq!(hand.touch(0), TAKEN);
}

#[test]
fn a_page_that_leaves_gives_the_list_its_finger_back() {
    for kind in [LOOM_POINTER_TOUCH, LOOM_POINTER_PEN] {
        let mut hand = Hand::over(&movable(), kind);
        hand.down(50.0, 125.0);
        hand.passes(0.4);
        hand.moves(50.0, 185.0);
        assert_eq!(hand.touch(0), LET_GO);
        assert!(hand.session.kept(), "{kind}");
        assert!(hand.session.cancel(now()));
        assert!(!hand.session.kept(), "{kind}");
        assert_eq!(hand.touch(0), TAKEN, "{kind}");
        assert!(!hand.session.cancel(now()), "nothing is pressed any more");
        hand.up(50.0, 185.0);
        hand.passes(0.4);
        assert_eq!(hand.touch(0), TAKEN, "{kind}");
        let events = hand.session.events();
        assert!(events.iter().all(|e| !e.starts_with("moved")), "{kind}: {events:?}");
    }
}

#[test]
fn a_finger_on_a_page_that_leaves_leaves_the_bar_to_the_mouse() {
    let mut hand = Hand::over(ROWS, LOOM_POINTER_TOUCH);
    hand.down(50.0, 125.0);
    assert!(hand.session.cancel(now()));
    hand.passes(0.1);
    hand.kind = LOOM_POINTER_MOUSE;
    hand.moves(BAR, HEIGHT - 6.0);
    hand.down(BAR, HEIGHT - 6.0);
    hand.up(BAR, HEIGHT - 6.0);
    hand.passes(0.0);
    assert!(hand.at(0) > 0.0);
    let events = hand.session.events();
    assert!(events.iter().all(|e| !e.starts_with("tap")), "{events:?}");
}

#[test]
fn a_pen_that_hovers_after_a_tap_stays_over_its_row() {
    let mut hand = Hand::over(ROWS, LOOM_POINTER_PEN);
    assert!(hand.click(50.0, 125.0).contains(&"tap 2".to_string()));
    hand.moves(50.0, 125.0);
    assert_eq!(hand.session.events(), ["over 2"]);
    hand.send(LOOM_POINTER_CANCEL, LOOM_BUTTON_LEFT, 50.0, 125.0);
    let events = hand.session.events();
    assert!(events.is_empty(), "its capture ended, not the hover: {events:?}");
}

#[test]
fn a_finger_that_moves_before_the_hold_scrolls_the_list() {
    let mut hand = Hand::over(&movable(), LOOM_POINTER_TOUCH);
    hand.down(50.0, 125.0);
    hand.moves(50.0, 105.0);
    hand.passes(1.0);
    assert_eq!(hand.touch(0), TAKEN);
}

#[test]
fn a_row_that_goes_back_keeps_its_finger_off_the_list() {
    let mut hand = Hand::over(&movable(), LOOM_POINTER_TOUCH);
    hand.down(50.0, 125.0);
    hand.passes(0.4);
    hand.moves(50.0, 185.0);
    let second = LoomPointer { id: 2, ..hand.pointer(LOOM_POINTER_DOWN, LOOM_BUTTON_LEFT, 50.0, 400.0) };
    hand.session.point(&second).unwrap();
    hand.passes(0.0);
    assert_eq!(hand.touch(0), LET_GO, "a second finger puts the row back");
    hand.session.point(&LoomPointer { action: LOOM_POINTER_UP, ..second }).unwrap();
    hand.passes(0.0);
    assert_eq!(hand.touch(0), LET_GO, "the first is still down");
    hand.up(50.0, 185.0);
    assert_eq!(hand.touch(0), TAKEN);
}

#[test]
fn a_menu_opened_by_a_hold_keeps_its_finger_off_every_list_it_was_given_to() {
    let source = "component Page {
    event menu(n: int)

    ScrollView {
        VStack {
            ScrollView(.horizontal) {
                HStack {
                    for n in range(20) { Rectangle().frame(width: 100, height: 100).onMenu { emit menu(n) } }
                }
            }.frame(width: 360, height: 100)
            Rectangle().frame(width: 360, height: 2000)
        }
    }
}";
    let mut hand = Hand::over(source, LOOM_POINTER_TOUCH);
    assert_eq!(hand.down(50.0, 50.0).1, [hand.list(1), hand.list(0)]);
    hand.passes(0.4);
    assert!(hand.session.events().contains(&"menu 0".to_string()));
    assert_eq!([hand.touch(0), hand.touch(1)], [LET_GO, LET_GO]);
    hand.up(50.0, 50.0);
    assert_eq!([hand.touch(0), hand.touch(1)], [TAKEN, TAKEN]);
}

#[test]
fn a_pen_is_given_to_the_list_and_a_mouse_to_none() {
    let mut hand = Hand::over(ROWS, LOOM_POINTER_PEN);
    assert_eq!(hand.down(50.0, 125.0).1, [hand.list(0), 0]);
    let mut hand = Hand::over(ROWS, LOOM_POINTER_PEN);
    assert_eq!(hand.send(LOOM_POINTER_DOWN, LOOM_BUTTON_RIGHT, 50.0, 125.0).1, [0, 0], "the button of a pen");
    let mut hand = Hand::mouse(ROWS);
    assert_eq!(hand.down(50.0, 125.0).1, [0, 0]);
}

#[test]
fn a_press_gives_what_waits_one_frame_before_it_becomes_a_hold() {
    let mut hand = Hand::over(&movable(), LOOM_POINTER_TOUCH);
    let down = hand.pointer(LOOM_POINTER_DOWN, LOOM_BUTTON_LEFT, 50.0, 125.0);
    hand.session.point(&down).unwrap();
    let asked = [-0.01, 0.0, 0.01].map(|after| hand.session.ripens(down.time + after));
    assert_eq!(asked, [false, true, false]);
    let second = LoomPointer { id: 2, time: down.time + 0.05, ..down };
    hand.session.point(&second).unwrap();
    hand.session.point(&LoomPointer { action: LOOM_POINTER_UP, ..second }).unwrap();
    assert!(!hand.session.ripens(second.time), "it is up again");
}

#[test]
fn a_finger_never_presses_the_bar() {
    let mut hand = Hand::over(ROWS, LOOM_POINTER_TOUCH);
    assert!(hand.click(BAR, 125.0).contains(&"tap 2".to_string()));
    assert_eq!(hand.at(0), 0.0);
}

#[test]
fn a_bar_is_pressed_where_it_is_drawn() {
    let source = rows_in("VStack { ", ".frame(width: 360, height: 600).scale(0.5).rotation(90) }");
    let mut hand = Hand::mouse(&source);
    let (x, y) = (WIDTH / 2.0, HEIGHT / 2.0);
    let on_bar = |along: f64| (x - (along - HEIGHT / 2.0) / 2.0, y + (BAR - WIDTH / 2.0) / 2.0);
    let (ax, ay) = on_bar(HEIGHT - 6.0);
    hand.moves(ax, ay);
    hand.down(ax, ay);
    hand.up(ax, ay);
    assert_eq!(hand.at(0), 16.0);
    assert!(hand.session.events().iter().all(|e| !e.starts_with("tap")));
}

fn use_the_bar(hand: &mut Hand, bar: f64, page: &str) {
    let other_side = WIDTH - bar;
    hand.moves(other_side, 125.0);
    assert!(hand.session.events().contains(&"over 2".to_string()), "{page}: no bar on the other side");
    hand.moves(bar, 125.0);
    assert!(hand.session.events().contains(&"out 2".to_string()), "{page}: the bar is over the row");
    for (y, to) in [(HEIGHT - 6.0, 16.0), (400.0, 616.0), (14.0, 16.0), (6.0, 0.0)] {
        hand.down(bar, y);
        hand.up(bar, y);
        assert_eq!(hand.at(0), to, "{page}: pressed at {y}");
    }
    hand.down(bar, 30.0);
    for y in [130.0, 330.0, 30.0] {
        hand.moves(bar, y);
        let to = (y - 30.0) / (598.0 - 24.0 - 69.0) * 4_400.0;
        assert!((hand.at(0) - to).abs() < 1.0, "{page}: {} at {y}, not {to}", hand.at(0));
    }
    hand.up(bar, 30.0);
    assert!(hand.session.events().iter().all(|e| !e.starts_with("tap")), "{page}");
}

#[test]
fn a_bar_is_used_on_the_side_of_its_own_list() {
    let list = |page: &str, list: &str| {
        rows_in("VStack { ", &format!(".frame(width: 360, height: 600).direction(.{list}) }}.direction(.{page})"))
    };
    for (page, own, bar) in [
        ("rightToLeft", "rightToLeft", WIDTH - BAR),
        ("leftToRight", "rightToLeft", WIDTH - BAR),
        ("rightToLeft", "leftToRight", BAR),
    ] {
        use_the_bar(&mut Hand::mouse(&list(page, own)), bar, &format!("{own} in {page}"));
    }
}

#[test]
fn a_bar_changes_sides_with_the_direction() {
    let page = rows_in("", ".direction(turned ? .rightToLeft : .leftToRight)").replacen(
        "component Page",
        "component Page(turned: bool = false)",
        1,
    );
    let mut hand = Hand::mouse(&page);
    for (turned, bar) in [(false, BAR), (true, WIDTH - BAR), (false, BAR)] {
        let value = LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: turned } };
        hand.session.set("turned", &value).unwrap();
        hand.session.update(hand.time).unwrap();
        use_the_bar(&mut hand, bar, &format!("turned {turned}"));
    }
}

#[test]
fn the_page_may_take_the_wheel() {
    let mut hand = Hand::mouse(ROWS);
    let list = hand.session.scroll_index(0).unwrap();
    let mut wheel = LoomPointer {
        action: LOOM_POINTER_WHEEL,
        kind: LOOM_POINTER_MOUSE,
        id: 1,
        button: LOOM_BUTTON_LEFT,
        modifiers: 0,
        clicks: 0,
        position: LoomPoint { x: 100.0, y: 100.0 },
        wheel: LoomPoint { x: 0.0, y: 1.0 },
        phase: 0,
        momentum: false,
        precise: false,
        taken: false,
        amount: 0.0,
        time: hand.time,
    };
    hand.session.wheel(&wheel).unwrap();
    hand.session.scroll_until(list, Push::Fling(0.0), 0, 0.0, Until::Rest).unwrap();
    assert!((hand.at(0) - 90.0).abs() < 1.0, "{}", hand.at(0));
    wheel.wheel.y = -1.0;
    wheel.time = now();
    hand.session.wheel(&wheel).unwrap();
    hand.session.scroll_until(list, Push::Fling(0.0), 0, 0.0, Until::Rest).unwrap();
    assert!(hand.at(0).abs() < 1.0, "{}", hand.at(0));
}

#[test]
fn a_thousand_moves() {
    let mut hand = Hand::mouse(ROWS);
    let start = std::time::Instant::now();
    for i in 0..1_000 {
        hand.moves(100.0, f64::from(i % 600));
    }
    println!("{:.1} us for each move, its update included", start.elapsed().as_secs_f64() * 1_000.0);
}

#[test]
fn a_notch_goes_as_far_after_a_press_stops_the_list() {
    const NOTCH: f64 = 0.15 * HEIGHT;
    const LEFT_TO_GO: f64 = 8.0;
    let mut hand = Hand::mouse(ROWS);
    let list = hand.session.scroll_index(0).unwrap();
    for notches in [1.0, -1.0] {
        hand.session.scroll_to(list, 2_000.0).unwrap();
        let moving = hand.session.scroll_until(list, Push::Wheel(1.0), u32::MAX, 0.0, Until::Moving).unwrap();
        let nearly = moving.rest - LEFT_TO_GO;
        if moving.at <= nearly {
            hand.session.scroll_until(list, Push::Wheel(0.0), 0, 0.0, Until::Past(nearly)).unwrap();
        }
        hand.session.notches(list, 0.0, &[notches]).unwrap();
        pump();
        let from = hand.at(0);
        hand.down(100.0, 75.0);
        hand.up(100.0, 75.0);
        hand.session.notches(list, 0.0, &[notches]).unwrap();
        let rested = hand.session.scroll_until(list, Push::Wheel(0.0), 0, 0.0, Until::Rest).unwrap();
        let by = (rested.at - from) * notches;
        assert!(by > NOTCH - LEFT_TO_GO - 1.0, "{notches} notch after a press: {by}");
    }
}

const MOVABLE: &str = r#"component Page {
    event tap(n: int)
    event moved(from: int, to: int)
    state rows = range(1000)

    ScrollView {
        List {
            for n in rows {
                Text("row \(n)").frame(width: 360, height: 50).onTap { emit tap(n) }
            }.onMove { e =>
                let from = rows.findIndex(n => n == e.key)
                let before = e.before == nil ? rows.count() : rows.findIndex(n => n == e.before)
                emit moved(from, before > from ? before - 1 : before)
                rows.move(from: from, before: before)
            }
        }
    }
}
"#;

const TICK: f64 = 0.0005;

const HELD_AT_THE_EDGE: f64 = 1500.0 * (63.0 / 64.0) * (63.0 / 64.0);

fn off_a_line(samples: &[Sample], speed: f64) -> f64 {
    let starts = || samples.iter().map(|s| s.value - speed * s.at);
    let (least, most) = (starts().fold(f64::INFINITY, f64::min), starts().fold(f64::NEG_INFINITY, f64::max));
    ((most - least) / 2.0 - speed.abs() * TICK).max(0.0)
}

#[test]
fn a_row_held_at_the_end_of_a_list_glides_it_on_the_compositor() {
    const ENOUGH: usize = 10;
    const SLOW: f64 = 0.25;
    let mut hand = Hand::mouse(MOVABLE);
    let list = hand.session.scroll_index(0).unwrap();
    hand.down(100.0, 75.0);
    hand.moves(100.0, 85.0);
    hand.moves(100.0, HEIGHT - 1.0);
    let speed = 1500.0 * (63.0f64 / 64.0).powi(2);
    let (mut updates, mut frames, mut moving) = (0, 0, Vec::new());
    while moving.len() < ENOUGH {
        let (glided, samples) = hand.glides_on(SLOW);
        updates += glided.updates;
        frames += samples.len() as u64;
        moving.extend(samples.into_iter().filter(|s| s.value > 0.0));
    }
    let worst = off_a_line(&moving, speed);
    println!("off by {worst:.4} over {} frames, up to {}", moving.len(), hand.at(0));
    assert!(worst < 0.5, "off by {worst} from {speed} a second: {moving:?}");
    assert!(updates < 3 * frames / 2, "{updates} updates over {frames} frames");

    let dropped = hand.drops_on_the_way(100.0, HEIGHT - 1.0);
    let (rested, _) = hand.session.glide_until(list, 1.0, Until::Rest).unwrap();
    assert!((rested.at - dropped).abs() < 1.0 && rested.at == rested.rest, "dropped at {dropped}: {rested:?}");
    let centre = dropped + HEIGHT - 25.0;
    let last_middle_passed = ((centre - 25.0) / 50.0).floor();
    let events = hand.session.events();
    let landed = events.iter().find_map(|e| e.strip_prefix("moved 1 ")).and_then(|to| to.parse::<f64>().ok());
    assert_eq!(landed, Some(last_middle_passed), "dropped at {dropped}: {events:?}");
}

const UNEVEN: &str = r#"component Page {
    event tap(n: int)
    event moved(from: int, to: int)
    state rows = range(1000)

    ScrollView {
        VStack {
            Rectangle().frame(width: 360, height: 200)
            List {
                for n in rows {
                    if n % 10 == 0 {
                        Text("section \(n / 10)").frame(width: 360, height: 32).onTap { emit tap(n) }
                    } else {
                        Text("row \(n)").frame(width: 360, height: 48).onTap { emit tap(n) }
                    }
                }.onMove { e =>
                    let from = rows.findIndex(n => n == e.key)
                    let before = e.before == nil ? rows.count() : rows.findIndex(n => n == e.before)
                    emit moved(from, before > from ? before - 1 : before)
                    rows.move(from: from, before: before)
                }
            }
        }
    }
}
"#;

#[test]
fn a_glide_stopped_while_its_list_grows_comes_to_rest() {
    for _ in 0..3 {
        let mut hand = Hand::mouse(UNEVEN);
        let list = hand.session.scroll_index(0).unwrap();
        hand.down(100.0, 300.0);
        hand.moves(100.0, 310.0);
        hand.moves(100.0, HEIGHT - 4.0);
        hand.glides_on(1.0);
        let dropped = hand.drops_on_the_way(100.0, HEIGHT - 4.0);
        let (rested, _) = hand.session.glide_until(list, 1.0, Until::Rest).unwrap();
        assert!((rested.at - dropped).abs() < 1.0, "dropped at {dropped}: {rested:?}");
        hand.passes(0.3);
        hand.session.events();
        let (at, rest) = hand.session.scroll_at(list).unwrap();
        assert!(at > 600.0 && (rest - at).abs() < 1.0, "at {at}, resting at {rest}");
        let tapped = hand.click(100.0, 400.0);
        assert!(tapped.len() == 1 && tapped[0].starts_with("tap "), "{tapped:?}");
    }
}

#[test]
fn a_glide_stops_where_its_list_ends_not_where_the_page_does() {
    let source = r#"component Page {
    event tap(n: int)
    event after()
    state rows = range(30)

    ScrollView {
        VStack {
            List {
                for n in rows {
                    Text("row \(n)").frame(width: 360, height: 50).onTap { emit tap(n) }
                }.onMove { e =>
                    rows.move(
                        from: rows.findIndex(n => n == e.key),
                        before: e.before == nil ? rows.count() : rows.findIndex(n => n == e.before)
                    )
                }
            }
            Rectangle().frame(width: 360, height: 600).onTap { emit after() }
        }
    }
}
"#;
    let mut hand = Hand::mouse(source);
    let list = hand.session.scroll_index(0).unwrap();
    hand.down(100.0, 75.0);
    hand.moves(100.0, 85.0);
    hand.moves(100.0, HEIGHT - 1.0);
    let (_, samples) = hand.session.glide_until(list, 1.0, Until::Rest).unwrap();
    let end = 30.0 * 50.0 - HEIGHT;
    let furthest = samples.iter().map(|s| s.value).fold(0.0, f64::max);
    assert!(furthest <= end + 0.5 && furthest > end - 0.5, "{furthest}, where the list ends at {end}");
    hand.up(100.0, HEIGHT - 1.0);
    hand.passes(0.6);
    hand.session.events();
    assert_eq!(hand.click(100.0, HEIGHT - 10.0), ["tap 1"], "the row it carried, last");
}

fn gliding(source: &str) -> (Hand, u32, f64) {
    let mut hand = Hand::mouse(source);
    let list = hand.session.scroll_index(0).unwrap();
    hand.down(100.0, 75.0);
    hand.moves(100.0, 85.0);
    hand.session.pace(0.0).unwrap();
    hand.moves(100.0, HEIGHT - 1.0);
    let (glided, _) = hand.glides_on(1.0);
    (hand, list, glided.at)
}

const REFRESHES_A_FRAME: [f64; 6] = [1.0, 2.0, 3.0, 4.0, 6.0, 10.0];

#[test]
fn a_list_glides_as_fast_and_is_heard_while_the_hand_moves_on() {
    const LEAST: f64 = 1500.0 * (40.0 / 64.0) * (40.0 / 64.0);
    for refreshes in REFRESHES_A_FRAME {
        let mut hand = Hand::mouse(MOVABLE);
        hand.down(100.0, 75.0);
        hand.moves(100.0, 85.0);
        set_settles(false);
        let mut near = false;
        let speed = hand.speed_over(600.0, refreshes, |hand| {
            near = !near;
            hand.moves(100.0, HEIGHT - if near { 20.0 } else { 24.0 });
            std::thread::sleep(std::time::Duration::from_millis(3));
        });
        set_settles(true);
        assert!(speed > 0.9 * LEAST, "{refreshes} refreshes a frame: {speed} points a second, not {LEAST} at least");
        hand.up(100.0, HEIGHT - 20.0);
    }
}

#[test]
fn a_notch_of_the_wheel_does_not_slow_a_glide_while_the_hand_moves_on() {
    const FURTHER_OFF: f64 = 1500.0 * (59.0 / 64.0) * (59.0 / 64.0);
    for lines in [3.0, -3.0] {
        let mut hand = Hand::mouse(MOVABLE);
        hand.down(100.0, 75.0);
        hand.moves(100.0, 85.0);
        set_settles(false);
        hand.moves(100.0, HEIGHT - 1.0);
        let (mut near, mut turned) = (true, false);
        let speed = hand.speed_over(3_000.0, 1.0, |hand| {
            if !turned && hand.at(0) > 500.0 {
                turned = true;
                hand.wheel(100.0, HEIGHT - 1.0, lines);
            }
            near = !near;
            hand.moves(100.0, HEIGHT - if near { 1.0 } else { 5.0 });
            std::thread::sleep(std::time::Duration::from_millis(3));
        });
        set_settles(true);
        assert!(speed > 0.9 * FURTHER_OFF && speed < 1.1 * HELD_AT_THE_EDGE, "{lines} lines: {speed} points a second");
        hand.up(100.0, HEIGHT - 1.0);
    }
}

#[test]
fn a_late_press_that_stops_the_wheel_knows_where_the_list_is() {
    for from in [30.0, 60.0, 90.0] {
        let mut hand = Hand::mouse(ROWS);
        let list = hand.session.scroll_index(0).unwrap();
        set_settles(false);
        hand.session.scroll_until(list, Push::Wheel(6.0), 1, 0.0, Until::Moving).unwrap();
        hand.hears_until(from);
        hand.hears_nothing_for(LATE);
        hand.click(100.0, 75.0);
        let pressed = now();
        while now() - pressed < 0.1 {
            pump();
            hand.session.hear().unwrap();
            let (at, rest) = hand.session.scroll_at(list).unwrap();
            assert!((rest - at).abs() < 0.5, "at {at}, and said to rest at {rest}");
        }
        set_settles(true);
        hand.is_told_where_its_list_is(0.0, &format!("pressed after {from}"));
    }
}

#[test]
fn a_late_drop_or_move_at_the_end_knows_where_the_list_is() {
    let end = 60.0 * 50.0 - HEIGHT;
    for drops in [true, false] {
        for short in [60.0, 40.0] {
            let (mut hand, _, _) = gliding(&MOVABLE.replace("range(1000)", "range(60)"));
            hand.session.pace(1.0).unwrap();
            set_settles(false);
            hand.hears_until(end - short);
            hand.hears_nothing_for(LATE);
            if drops {
                hand.up(100.0, HEIGHT - 1.0);
            } else {
                hand.moves(100.0, HEIGHT - 9.0);
            }
            set_settles(true);
            let list = hand.session.scroll_index(0).unwrap();
            hand.session.glide_until(list, 1.0, Until::Rest).unwrap();
            assert!((hand.at(0) - end).abs() < 0.5, "drops {drops}, {short} short: told {}, not {end}", hand.at(0));
            hand.up(100.0, HEIGHT - 9.0);
            hand.is_told_where_its_list_is(1.0, &format!("drops {drops}, {short} short"));
        }
    }
}

fn that_jumps(page: &str, to: f64) -> String {
    let jump = format!("component Page {{\n    public func jump() {{ scroll.to(\"list\", offset: {to:.1}) }}\n");
    page.replacen("component Page {\n", &jump, 1).replacen("\n    }\n}", "\n    }.id(\"list\")\n}", 1)
}

#[test]
fn a_press_on_a_scroll_of_the_page_not_heard_of_yet_knows_where_the_list_is() {
    const TO: f64 = 3_000.0;
    let source = that_jumps(ROWS, TO);
    let pushes = [(Push::Wheel(6.0), 0.0), (Push::Fling(3_000.0), 0.0), (Push::Fling(3_000.0), 1.0)];
    for (push, unheard) in pushes {
        let mut hand = Hand::mouse(&source);
        let list = hand.session.scroll_index(0).unwrap();
        set_settles(false);
        hand.session.scroll_until(list, push, 1, 0.0, Until::Moving).unwrap();
        hand.hears_until(30.0);
        hand.session.send("jump", &[]).unwrap();
        hand.passes(0.0);
        pump();
        hand.hears_nothing_for(unheard);
        hand.click(100.0, 75.0);
        let pressed = now();
        while now() - pressed < 0.3 {
            pump();
            hand.session.hear().unwrap();
            assert!(hand.at(0) >= TO - HEIGHT - 1.0, "back at {}, from before the jump", hand.at(0));
        }
        set_settles(true);
        hand.is_told_where_its_list_is(0.0, &format!("{push:?}, nothing heard for {unheard} s"));
    }
}

#[test]
fn a_glide_far_down_a_long_list_starts_at_once_however_slowly_the_hand_came() {
    const FROM: f64 = 900_000.0;
    let mut hand = Hand::mouse(&MOVABLE.replace("range(1000)", "range(20000)"));
    let list = hand.session.scroll_index(0).unwrap();
    hand.session.scroll_to(list, FROM).unwrap();
    hand.down(100.0, 75.0);
    hand.moves(100.0, 85.0);
    set_settles(false);
    hand.moves(100.0, HEIGHT - 63.9);
    let (begun, from) = hand.stops_the_clock();
    hand.moves(100.0, HEIGHT - 1.0);
    hand.session.pace(1.0).unwrap();
    hand.hears_until(from + 10.0);
    let (ended, to) = hand.stops_the_clock();
    hand.session.pace(1.0).unwrap();
    set_settles(true);
    let late = ended - begun - (to - from) / HELD_AT_THE_EDGE;
    println!("{:.0} points, {:.0} ms late", to - from, late * 1000.0);
    assert!(late < 1.0, "{late} s late");
    hand.up(100.0, HEIGHT - 1.0);
}

const LATE: f64 = 0.05;

const SURELY: f64 = 60.0;

const FURTHER: f64 = 500.0;

#[test]
fn a_scroll_of_the_page_plays_to_its_end_and_the_list_glides_on() {
    const TO: f64 = 20_000.0;
    let (mut hand, list, _) = gliding(&that_jumps(MOVABLE, TO));
    hand.session.pace(0.0).unwrap();
    hand.session.send("jump", &[]).unwrap();
    hand.passes(0.0);
    let (reached, _) = hand.session.glide_until(list, 1.0, Until::Past(TO)).unwrap();
    assert!(reached.at >= TO, "{reached:?}");
    hand.glides_on(1.0);
    hand.up(100.0, HEIGHT - 1.0);
}

#[test]
fn a_list_glides_to_its_end_whatever_the_wheel_adds() {
    const ROWS: f64 = 60.0;
    let end = ROWS * 50.0 - HEIGHT;
    for lines in [1.0, -1.0] {
        let (mut hand, list, _) = gliding(&MOVABLE.replace("range(1000)", "range(60)"));
        hand.wheel(100.0, HEIGHT - 1.0, lines);
        let (rested, _) = hand.session.glide_until(list, 1.0, Until::RestAt(end)).unwrap();
        assert!((rested.at - end).abs() < 0.5, "{lines}: {rested:?}");
        hand.up(100.0, HEIGHT - 1.0);
    }
}

#[test]
fn a_glide_that_the_wheel_took_part_in_leaves_the_page_at_rest() {
    const ROWS: f64 = 100.0;
    let end = ROWS * 50.0 - HEIGHT;
    for lines in [3.0, -3.0] {
        let (mut hand, _, at) = gliding(&MOVABLE.replace("range(1000)", "range(100)"));
        assert!(at < end - FURTHER, "{lines}: at {at} already");
        hand.session.pace(1.0).unwrap();
        set_settles(false);
        hand.wheel(100.0, HEIGHT - 1.0, lines);
        let begun = now();
        while hand.stirs() + hand.stirs() > 0 {
            assert!(now() - begun < SURELY, "{lines}: still moving at {} of {end}", hand.at(0));
        }
        set_settles(true);
        assert!((hand.at(0) - end).abs() < 0.5, "{lines}: at {}, not {end}", hand.at(0));
        hand.up(100.0, HEIGHT - 1.0);
    }
}

#[test]
fn a_list_that_gets_another_size_glides_on_to_its_new_end() {
    const ROWS: f64 = 100.0;
    for height in [HEIGHT - 150.0, HEIGHT + 20.0] {
        let end = ROWS * 50.0 - height;
        let (mut hand, list, at) = gliding(&MOVABLE.replace("range(1000)", "range(100)"));
        assert!(at < end - FURTHER, "{height}: at {at} already");
        hand.session.resize(WIDTH, height).unwrap();
        hand.passes(0.0);
        let (rested, _) = hand.session.glide_until(list, 1.0, Until::RestAt(end)).unwrap();
        assert!((rested.at - end).abs() < 0.5, "{height}: {rested:?}, not {end}");
        hand.up(100.0, HEIGHT - 1.0);
    }
}

#[test]
fn a_list_glides_as_fast_while_its_height_changes_and_after_it_did_with_a_notch() {
    for (lines, changes) in [(0.0, usize::MAX), (3.0, 1)] {
        let mut hand = Hand::mouse(MOVABLE);
        hand.down(100.0, 75.0);
        hand.moves(100.0, 85.0);
        hand.moves(100.0, HEIGHT - 1.0);
        set_settles(false);
        hand.wheel(100.0, HEIGHT - 1.0, lines);
        let mut changed = 0;
        let speed = hand.speed_over(3_000.0, 1.0, |hand| {
            if changed < changes && hand.at(0) > 1_000.0 {
                changed += 1;
                hand.session.resize(WIDTH, HEIGHT - if changed % 2 == 1 { 100.0 } else { 90.0 }).unwrap();
            }
            hand.passes(0.0);
            std::thread::sleep(std::time::Duration::from_millis(3));
        });
        set_settles(true);
        let fast = speed > 0.9 * HELD_AT_THE_EDGE && speed < 1.25 * HELD_AT_THE_EDGE;
        assert!(changed > 0 && fast, "{lines} lines: {speed} points a second");
        hand.up(100.0, HEIGHT - 1.0);
        hand.is_told_where_its_list_is(1.0, &format!("{lines} lines"));
    }
}

#[test]
fn a_list_glides_on_at_its_speed_when_the_hand_goes_to_its_other_end() {
    let mut hand = Hand::mouse(MOVABLE);
    hand.down(100.0, 75.0);
    hand.moves(100.0, 85.0);
    set_settles(false);
    for (y, points) in [(HEIGHT - 1.0, 5_000.0), (1.0, -1_000.0)] {
        hand.moves(100.0, y);
        let speed = hand.speed_over(points, 3.0, |hand| {
            hand.passes(0.0);
            std::thread::sleep(std::time::Duration::from_millis(3));
        });
        let off = (speed * points.signum() - HELD_AT_THE_EDGE).abs();
        assert!(off < 0.1 * HELD_AT_THE_EDGE, "to {y}: {speed} points a second");
    }
    set_settles(true);
    hand.up(100.0, 1.0);
}

#[test]
fn a_list_of_uneven_rows_glides_up_at_its_speed_while_its_start_moves() {
    for refreshes in REFRESHES_A_FRAME {
        let mut hand = Hand::mouse(UNEVEN);
        let list = hand.session.scroll_index(0).unwrap();
        hand.session.scroll_to(list, 20_000.0).unwrap();
        hand.passes(0.0);
        hand.down(100.0, 300.0);
        hand.moves(100.0, 290.0);
        hand.moves(100.0, 1.0);
        set_settles(false);
        let speed = -hand.speed_over(-2_000.0, refreshes, |hand| {
            hand.passes(0.0);
            std::thread::sleep(std::time::Duration::from_millis(3));
        });
        set_settles(true);
        assert!(speed > 0.9 * HELD_AT_THE_EDGE, "{refreshes} refreshes a frame: {speed} points a second");
        hand.up(100.0, 1.0);
    }
}

#[test]
fn a_list_that_has_grown_in_front_glides_to_its_new_start() {
    let source = MOVABLE.replace("state rows", "public func grow() { rows = range(-10, 1000) }\n    state rows");
    let mut hand = Hand::mouse(&source);
    let list = hand.session.scroll_index(0).unwrap();
    hand.session.scroll_to(list, 1_000.0).unwrap();
    hand.passes(0.0);
    hand.session.send("grow", &[]).unwrap();
    hand.passes(0.0);
    assert_eq!(hand.at(0), 1_000.0, "the rows in front move nothing");
    hand.down(100.0, 275.0);
    hand.moves(100.0, 265.0);
    hand.moves(100.0, 1.0);
    let start = -10.0 * 50.0;
    let (rested, _) = hand.session.glide_until(list, 1.0, Until::RestAt(start)).unwrap();
    assert!((rested.at - start).abs() < 0.5, "{rested:?}, not {start}");
    hand.session.events();
    hand.up(100.0, 1.0);
    assert_eq!(hand.session.events(), ["moved 35 0"]);
}

#[test]
fn a_row_held_at_an_uneven_end_leaves_the_page_at_rest() {
    let source = MOVABLE
        .replace("ScrollView {", "ScrollView(anchor: .end) {")
        .replace("range(1000)", "range(333)")
        .replace("height: 50", "height: 50.4");
    let mut hand = Hand::scaled(&source, LOOM_POINTER_MOUSE, 1.25);
    hand.passes(0.1);
    let end = 333.0 * 50.4 - HEIGHT;
    assert!((hand.at(0) - end).abs() < 0.01, "{} is not {end}", hand.at(0));
    hand.down(100.0, HEIGHT - 75.0);
    hand.moves(100.0, HEIGHT - 65.0);
    hand.moves(100.0, HEIGHT - 5.0);
    set_settles(false);
    let begun = now();
    while hand.stirs() + hand.stirs() > 0 {
        assert!(now() - begun < SURELY, "still moving at {} of {end}", hand.at(0));
    }
    set_settles(true);
    println!("quiet after {:.1} s, at {} of {end}", now() - begun, hand.at(0));
    hand.up(100.0, HEIGHT - 5.0);
}

#[test]
fn a_page_that_leaves_lets_go_of_what_is_pressed() {
    let (mut hand, list, _) = gliding(MOVABLE);
    assert!(hand.session.cancel(now()));
    hand.passes(0.0);
    let (rested, _) = hand.session.glide_until(list, 1.0, Until::Rest).unwrap();
    assert_eq!(rested.at, rested.rest);
    assert!(!hand.session.cancel(now()), "nothing is pressed any more");
    hand.passes(0.6);
    let events = hand.session.events();
    assert!(events.iter().all(|e| !e.starts_with("moved")), "{events:?}");
    assert_eq!(hand.click(100.0, 300.0).len(), 1);
    assert!(!hand.session.cancel(now()), "a click is over");
}

#[test]
fn a_cancelled_pointer_stops_the_glide_and_moves_nothing() {
    let (mut hand, list, _) = gliding(MOVABLE);
    hand.session.pace(0.0).unwrap();
    while hand.session.hear().unwrap() {}
    let at = hand.at(0);
    hand.send(LOOM_POINTER_CANCEL, LOOM_BUTTON_LEFT, 100.0, HEIGHT - 1.0);
    let (rested, _) = hand.session.glide_until(list, 1.0, Until::Rest).unwrap();
    assert!((rested.at - at).abs() < 1.0 && rested.at == rested.rest, "cancelled at {at}: {rested:?}");
    let events = hand.session.events();
    assert!(events.iter().all(|e| !e.starts_with("moved")), "{events:?}");
}
