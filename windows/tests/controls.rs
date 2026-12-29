#![cfg(windows)]

use loom_engine::ffi::{
    LOOM_BUTTON_LEFT, LOOM_FOCUS_FIRST, LOOM_FOCUS_PRESSED, LOOM_KEY_USED, LOOM_POINTER_CANCEL, LOOM_POINTER_DOWN,
    LOOM_POINTER_FOCUSES, LOOM_POINTER_KEEPS_ACROSS, LOOM_POINTER_MOUSE, LOOM_POINTER_MOVE, LOOM_POINTER_TOUCH,
    LOOM_POINTER_UP, LOOM_POINTER_USED, LOOM_VALUE_INT, LoomPoint, LoomPointer, LoomPointerFlags, LoomValue,
    LoomValueAs,
};
use loom_windows::{Controls, KeyPress, Session, now};

const WIDTH: f64 = 300.0;
const HEIGHT: f64 = 200.0;

const PAGE: &str = r#"component Page {
    event on(now: bool)
    event level(now: number)
    event tab(now: int)
    state on = false
    state level = 0.5
    state tab = 0

    VStack(spacing: 8) {
        Toggle($on).onChange { now => emit on(now) }
        Slider($level).frame(width: 218).onChange { now => emit level(now) }
        Segments($tab) {
            Option(0) { Text("One") }
            Option(1) { Text("Two") }
            Option(2) { Text("Three") }
        }.frame(width: 240).onChange { now => emit tab(now) }
        Toggle($on).disabled()
        Progress(level).frame(width: 200)
    }.justify(.center).padding(10).frame(width: 300, height: 200)
}"#;

const SWITCH: f64 = 40.0;
const SLIDER: f64 = 74.0;
const SEGMENTS: f64 = 114.0;
const DISABLED: f64 = 148.0;
const PROGRESS: f64 = 167.5;

fn open(page: &str, wide: f64, high: f64, scale: f64) -> Session {
    Session::open(&format!("// converted\n{page}"), wide, high, scale).unwrap()
}

struct Hand {
    session: Session,
    kind: u32,
    time: f64,
}

impl Hand {
    fn over(source: &str, kind: u32, look: Controls) -> Hand {
        let mut session = open(source, WIDTH, HEIGHT, 1.0);
        session.set_controls(look).unwrap();
        let time = now();
        session.update(time).unwrap();
        Hand { session, kind, time }
    }

    fn mouse() -> Hand {
        Hand::over(PAGE, LOOM_POINTER_MOUSE, Controls::default())
    }

    fn send(&mut self, action: u32, x: f64, y: f64) -> LoomPointerFlags {
        let flags = self.point(action, x, y);
        self.session.update(self.time).unwrap();
        flags
    }

    fn point(&mut self, action: u32, x: f64, y: f64) -> LoomPointerFlags {
        self.time = self.time.max(now());
        let pointer = LoomPointer {
            action,
            kind: self.kind,
            id: 1,
            button: LOOM_BUTTON_LEFT,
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
        };
        self.session.point(&pointer).unwrap().0.flags
    }

    fn after(&mut self, action: u32, x: f64) -> (Vec<String>, f64) {
        self.send(action, x, STEPPED);
        (self.session.events(), self.thumb(STEPPED))
    }

    fn thumb(&mut self, y: f64) -> f64 {
        let blue = self.row(y as usize);
        let knob = blue.iter().rposition(|blue| *blue).unwrap();
        let long = blue[..=knob].iter().rev().take_while(|blue| **blue).count();
        (knob + 1) as f64 - long as f64 / 2.0
    }

    fn drag(&mut self, y: f64, places: &[f64]) -> Vec<String> {
        self.send(LOOM_POINTER_DOWN, places[0], y);
        for x in places {
            self.send(LOOM_POINTER_MOVE, *x, y);
        }
        self.send(LOOM_POINTER_UP, places[places.len() - 1], y);
        self.session.events()
    }

    fn click(&mut self, x: f64, y: f64) -> Vec<String> {
        self.drag(y, &[x])
    }

    fn row(&mut self, y: usize) -> Vec<bool> {
        let picture = self.session.capture().unwrap();
        let wide = picture.width() as usize;
        let blue = |pixel: &u32| {
            let [blue, _, red, _] = pixel.to_le_bytes();
            blue > red.saturating_add(100)
        };
        picture.pixels()[y * wide..][..wide].iter().map(blue).collect()
    }

    fn blue(&mut self, x: f64, y: f64) -> bool {
        self.row(y as usize)[x as usize]
    }

    fn length(&mut self, y: usize) -> usize {
        self.row(y).into_iter().filter(|blue| *blue).count()
    }
}

#[test]
fn a_click_turns_a_switch() {
    let mut hand = Hand::mouse();
    assert!(!hand.blue(14.0, SWITCH));
    assert_eq!(hand.click(30.0, SWITCH), ["on true"]);
    assert!(hand.blue(14.0, SWITCH));
    assert_eq!(hand.click(30.0, SWITCH), ["on false"]);
    assert!(!hand.blue(14.0, SWITCH));
}

#[test]
fn a_mixed_check_box_shows_a_dash_and_a_click_turns_it_on() {
    let page = r"component Page {
    event all(now: bool)
    state all = false
    state some = true

    VStack(spacing: 8) {
        CheckBox(all, mixed: some).onChange { now =>
            all = now
            some = false
            emit all(now)
        }
    }.justify(.center).padding(10).frame(width: 300, height: 200)
}";
    let mut hand = Hand::over(page, LOOM_POINTER_MOUSE, Controls::default());
    assert!(hand.blue(20.0, 93.0), "a mixed box is filled");
    assert!(!hand.blue(17.0, 100.0), "a mixed box has a dash across it");
    assert_eq!(hand.click(20.0, 100.0), ["all true"]);
    assert!(hand.blue(20.0, 93.0));
    assert!(hand.blue(17.0, 100.0), "a box that is on has a tick and no dash");
}

#[test]
fn a_check_box_draws_its_mark_and_takes_it_away_also_inside_with_animation() {
    for change in ["on = !on", "withAnimation(.ease(0.2)) { on = !on }"] {
        let page = "component Page {
    state on = false

    VStack { CheckBox(on) }.justify(.center).onTap { CHANGE }.padding(10).frame(width: 300, height: 200)
}";
        let look = Controls { animates: true, ..Controls::default() };
        let mut hand = Hand::over(&page.replace("CHANGE", change), LOOM_POINTER_MOUSE, look);
        let drawn = |hand: &mut Hand| {
            let picture = hand.session.capture().unwrap();
            let wide = picture.width() as usize;
            (92..108).flat_map(|y| picture.pixels()[y * wide + 12..][..16].to_vec()).collect::<Vec<_>>()
        };
        let left_to_draw = [true, false].map(|on| {
            hand.session.pace(0.01).unwrap();
            hand.click(20.0, 100.0);
            assert_eq!(hand.blue(20.0, 93.0), on, "{change}");
            let begun = drawn(&mut hand);
            hand.session.pace(1.0).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(600));
            begun.iter().zip(drawn(&mut hand)).filter(|(first, last)| **first != *last).count()
        });
        assert!(left_to_draw.iter().all(|pixels| *pixels > 10), "{change}: {left_to_draw:?} pixels of the mark");
    }
}

#[test]
fn a_switch_is_dragged_past_its_middle() {
    let mut hand = Hand::mouse();
    assert!(hand.drag(SWITCH, &[20.0, 26.0]).is_empty());
    assert_eq!(hand.drag(SWITCH, &[20.0, 26.0, 34.0]), ["on true"]);
    assert!(hand.drag(SWITCH, &[40.0, 20.0, 38.0]).is_empty());
    assert!(hand.blue(14.0, SWITCH));
}

#[test]
fn a_press_that_leaves_a_switch_does_nothing() {
    let mut hand = Hand::mouse();
    assert!(hand.send(LOOM_POINTER_DOWN, 30.0, SWITCH) & LOOM_POINTER_USED != 0);
    hand.send(LOOM_POINTER_MOVE, 30.0, SWITCH + 100.0);
    hand.send(LOOM_POINTER_UP, 30.0, SWITCH + 100.0);
    assert!(hand.session.events().is_empty());
}

#[test]
fn a_slider_goes_where_it_is_pressed() {
    let mut hand = Hand::mouse();
    assert_eq!(hand.click(10.0 + 9.0 + 150.0, SLIDER), ["level 0.75"]);
    assert!(hand.blue(60.0, SLIDER));
    assert_eq!(hand.drag(SLIDER, &[10.0 + 9.0 + 150.0, 10.0 + 9.0 + 100.0, 0.0]), ["level 0.5", "level 0"]);
}

#[test]
fn a_thumb_keeps_where_it_was_grabbed() {
    let mut hand = Hand::mouse();
    assert_eq!(hand.drag(SLIDER, &[10.0 + 9.0 + 105.0, 10.0 + 9.0 + 125.0]), ["level 0.6"]);
}

#[test]
fn a_cancelled_drag_puts_a_slider_back() {
    let mut hand = Hand::mouse();
    hand.send(LOOM_POINTER_DOWN, 10.0 + 9.0 + 100.0, SLIDER);
    hand.send(LOOM_POINTER_MOVE, 10.0 + 9.0 + 200.0, SLIDER);
    hand.send(LOOM_POINTER_CANCEL, 10.0 + 9.0 + 200.0, SLIDER);
    assert_eq!(hand.session.events(), ["level 1", "level 0.5"]);
}

const STEPPED: f64 = 40.0;

const STEPPED_PAGE: &str = "component Page {
    event level(now: number)
    state level = 1.0

    VStack {
        Slider(level, max: 4, step: 1).frame(width: 218, height: 80).onChange { now =>
            CHANGE
            emit level(now)
        }
        Spacer()
    }.frame(width: 300, height: 200)
}";

fn stepped(kind: u32, change: &str) -> Hand {
    Hand::over(&STEPPED_PAGE.replace("CHANGE", change), kind, Controls::default())
}

fn step(n: f64) -> f64 {
    9.0 + 50.0 * n
}

fn is_at(thumb: f64, n: f64) -> bool {
    (thumb - step(n)).abs() <= 1.0
}

#[test]
fn a_thumb_follows_the_pointer_between_steps_and_snaps_when_let_go() {
    let mut hand = stepped(LOOM_POINTER_MOUSE, "level = now");
    let expected: [(u32, f64, &[&str], f64); 7] = [
        (LOOM_POINTER_DOWN, 1.0, &[], 1.0),
        (LOOM_POINTER_MOVE, 1.3, &[], 1.3),
        (LOOM_POINTER_MOVE, 1.45, &[], 1.45),
        (LOOM_POINTER_MOVE, 1.6, &["level 2"], 1.6),
        (LOOM_POINTER_MOVE, 2.4, &[], 2.4),
        (LOOM_POINTER_MOVE, 2.3, &[], 2.3),
        (LOOM_POINTER_UP, 2.3, &[], 2.0),
    ];
    for (action, at, events, thumb) in expected {
        let (told, stands) = hand.after(action, step(at));
        assert_eq!(told, events, "at {at}");
        assert!(is_at(stands, thumb), "the thumb is at {stands} and not at {}", step(thumb));
    }
}

#[test]
fn a_press_between_steps_brings_the_thumb_there_until_it_is_let_go() {
    let mut hand = stepped(LOOM_POINTER_MOUSE, "level = now");
    let (told, thumb) = hand.after(LOOM_POINTER_DOWN, step(2.7));
    assert_eq!(told, ["level 3"]);
    assert!(is_at(thumb, 2.7), "{thumb}");
    let (told, thumb) = hand.after(LOOM_POINTER_UP, step(2.7));
    assert!(told.is_empty() && is_at(thumb, 3.0), "{told:?} {thumb}");
}

#[test]
fn a_thumb_stops_at_the_ends_of_its_track() {
    let mut hand = stepped(LOOM_POINTER_MOUSE, "level = now");
    hand.after(LOOM_POINTER_DOWN, step(1.0));
    assert!(is_at(hand.after(LOOM_POINTER_MOVE, 290.0).1, 4.0));
    assert!(is_at(hand.after(LOOM_POINTER_MOVE, 0.0).1, 0.0));
}

#[test]
fn a_cancelled_drag_puts_the_thumb_back_on_its_step() {
    let mut hand = stepped(LOOM_POINTER_MOUSE, "level = now");
    hand.after(LOOM_POINTER_DOWN, step(1.0));
    assert!(is_at(hand.after(LOOM_POINTER_MOVE, step(1.3)).1, 1.3));
    let (told, thumb) = hand.after(LOOM_POINTER_CANCEL, step(1.3));
    assert!(told.is_empty() && is_at(thumb, 1.0), "{told:?} {thumb}");
    hand.after(LOOM_POINTER_DOWN, step(1.0));
    hand.after(LOOM_POINTER_MOVE, step(2.8));
    let (told, thumb) = hand.after(LOOM_POINTER_CANCEL, step(2.8));
    assert_eq!(told, ["level 1"]);
    assert!(is_at(thumb, 1.0), "{thumb}");
}

#[test]
fn a_cancelled_drag_gives_back_a_value_between_two_steps() {
    let mut hand = stepped(LOOM_POINTER_TOUCH, "level = now == 4 ? 2.4 : now");
    hand.drag(STEPPED, &[step(1.0), step(4.0)]);
    hand.after(LOOM_POINTER_DOWN, step(2.0));
    let (told, thumb) = hand.after(LOOM_POINTER_CANCEL, step(2.0));
    assert!(told.is_empty() && is_at(thumb, 2.4), "{told:?} {thumb}");
}

#[test]
fn a_finger_drags_a_thumb_between_steps_once_it_moves() {
    let mut hand = stepped(LOOM_POINTER_TOUCH, "level = now");
    let (told, thumb) = hand.after(LOOM_POINTER_DOWN, step(2.4));
    assert!(told.is_empty() && is_at(thumb, 1.0), "{told:?} {thumb}");
    let (told, thumb) = hand.after(LOOM_POINTER_MOVE, step(2.7));
    assert_eq!(told, ["level 3"]);
    assert!(is_at(thumb, 2.7), "{thumb}");
    assert!(is_at(hand.after(LOOM_POINTER_MOVE, step(3.3)).1, 3.3));
    let (told, thumb) = hand.after(LOOM_POINTER_UP, step(3.3));
    assert!(told.is_empty() && is_at(thumb, 3.0), "{told:?} {thumb}");
}

#[test]
fn a_thumb_let_go_stands_at_the_value_the_page_kept() {
    let mut hand = stepped(LOOM_POINTER_MOUSE, "level = min(now, 2)");
    hand.after(LOOM_POINTER_DOWN, step(1.0));
    assert!(is_at(hand.after(LOOM_POINTER_MOVE, step(3.4)).1, 3.4));
    hand.point(LOOM_POINTER_UP, step(3.4), STEPPED);
    assert!(is_at(hand.thumb(STEPPED), 2.0));
    hand.session.update(hand.time).unwrap();
    hand.point(LOOM_POINTER_DOWN, step(2.0), STEPPED);
    hand.point(LOOM_POINTER_MOVE, step(3.4), STEPPED);
    hand.point(LOOM_POINTER_UP, step(3.4), STEPPED);
    assert!(is_at(hand.thumb(STEPPED), 3.0));
    hand.session.update(hand.time).unwrap();
    assert!(is_at(hand.thumb(STEPPED), 2.0));
}

#[test]
fn a_dragged_thumb_stays_under_the_pointer_while_its_value_animates() {
    let mut hand = stepped(LOOM_POINTER_MOUSE, "withAnimation(.ease(1)) { level = now }");
    hand.after(LOOM_POINTER_DOWN, step(1.0));
    hand.after(LOOM_POINTER_MOVE, step(2.7));
    hand.session.seek(hand.time + 0.3).unwrap();
    assert!(is_at(hand.thumb(STEPPED), 2.7), "{}", hand.thumb(STEPPED));
    hand.after(LOOM_POINTER_MOVE, step(2.8));
    assert!(is_at(hand.thumb(STEPPED), 2.8), "{}", hand.thumb(STEPPED));
    hand.after(LOOM_POINTER_UP, step(2.8));
    assert!(is_at(hand.thumb(STEPPED), 3.0), "{}", hand.thumb(STEPPED));
    hand.session.seek(hand.time + 0.3).unwrap();
    assert!(is_at(hand.thumb(STEPPED), 3.0), "{}", hand.thumb(STEPPED));
}

#[test]
fn a_thumb_that_the_page_moves_is_taken_over_by_a_press() {
    let source = r#"component Page {
    state level = 1.0

    VStack {
        Slider($level, max: 4, step: 1).frame(width: 218, height: 80)
        Text("go").frame(width: 200, height: 40).onTap { withAnimation(.ease(1)) { level = 4 } }
        Spacer()
    }.frame(width: 300, height: 200)
}"#;
    let mut hand = Hand::over(source, LOOM_POINTER_MOUSE, Controls::default());
    hand.click(50.0, 100.0);
    hand.time += 0.2;
    hand.session.update(hand.time).unwrap();
    hand.point(LOOM_POINTER_DOWN, step(3.7), STEPPED);
    hand.session.seek(hand.time + 0.1).unwrap();
    assert!(is_at(hand.thumb(STEPPED), 3.7), "{}", hand.thumb(STEPPED));
    hand.after(LOOM_POINTER_MOVE, step(3.6));
    hand.session.seek(hand.time + 0.2).unwrap();
    assert!(is_at(hand.thumb(STEPPED), 3.6), "{}", hand.thumb(STEPPED));
    hand.after(LOOM_POINTER_UP, step(3.6));
    assert!(is_at(hand.thumb(STEPPED), 4.0), "{}", hand.thumb(STEPPED));
}

#[test]
fn a_thumb_is_dragged_between_steps_from_right_to_left() {
    let part = (".onChange", ".direction(.rightToLeft).onChange", 0.0);
    let page = ("height: 200)", "height: 200).direction(.rightToLeft)", WIDTH - 218.0);
    for (place, turned, left) in [part, page] {
        let source = STEPPED_PAGE.replace("CHANGE", "level = now").replace(place, turned);
        let mut hand = Hand::over(&source, LOOM_POINTER_MOUSE, Controls::default());
        let knob = |hand: &mut Hand| {
            let blue = hand.row(STEPPED as usize);
            let start = blue.iter().position(|blue| *blue).unwrap();
            start as f64 + blue[start..].iter().take_while(|blue| **blue).count() as f64 / 2.0 - left
        };
        hand.after(LOOM_POINTER_DOWN, left + step(3.0));
        let (told, _) = hand.after(LOOM_POINTER_MOVE, left + step(2.3));
        assert_eq!(told, ["level 2"], "{turned}");
        assert!(is_at(knob(&mut hand), 2.3), "{turned}");
        let (told, _) = hand.after(LOOM_POINTER_UP, left + step(2.3));
        assert!(told.is_empty() && is_at(knob(&mut hand), 2.0), "{turned}");
    }
}

#[test]
fn a_thumb_let_go_is_not_moved_by_the_animation_that_plays() {
    let delayed = STEPPED_PAGE
        .replace(".onChange", ".animation(.ease(1).delay(0.3), for: .all).onChange")
        .replace("CHANGE", "level = now");
    let eased = STEPPED_PAGE.replace("CHANGE", "withAnimation(.ease(1)) { level = now }");
    for (name, page) in [("delayed", delayed), ("eased", eased)] {
        for (last, lands) in [(2.9, 3.0), (2.3, 2.0)] {
            for updated in [true, false] {
                let case = format!("{name}, let go at {last}, updated {updated}");
                let mut hand = Hand::over(&page, LOOM_POINTER_MOUSE, Controls::default());
                hand.send(LOOM_POINTER_DOWN, step(1.0), STEPPED);
                hand.point(LOOM_POINTER_MOVE, step(2.9), STEPPED);
                if updated {
                    hand.session.update(hand.time).unwrap();
                }
                hand.point(LOOM_POINTER_UP, step(last), STEPPED);
                assert!(is_at(hand.thumb(STEPPED), lands), "{case}");
                hand.time += 0.05;
                hand.session.update(hand.time).unwrap();
                assert!(is_at(hand.thumb(STEPPED), lands), "{case}: {}", hand.thumb(STEPPED));
                hand.time += 0.1;
                hand.send(LOOM_POINTER_MOVE, step(last), 150.0);
                for later in [0.0, 0.1, 0.4, 2.0] {
                    hand.session.seek(hand.time + later).unwrap();
                    assert!(
                        is_at(hand.thumb(STEPPED), lands),
                        "{case}, {later} s after it left: {}",
                        hand.thumb(STEPPED)
                    );
                }
            }
        }
    }
}

#[test]
fn a_thumb_whose_slider_is_disabled_is_not_moved_by_the_animation_that_plays() {
    let page = STEPPED_PAGE
        .replace("state level = 1.0", "state level = 1.0\n    state off = false")
        .replace(".onChange", ".disabled(off).onChange")
        .replace("CHANGE", "withAnimation(.ease(1)) { level = now }\n            off = true");
    let mut hand = Hand::over(&page, LOOM_POINTER_MOUSE, Controls::default());
    let ring = |hand: &mut Hand| {
        let picture = hand.session.capture().unwrap();
        let wide = picture.width() as usize;
        let slider = &picture.pixels()[STEPPED as usize * wide..][..218];
        let white = |pixel: &u32| *pixel == 0xffff_ffff;
        let ends = [slider.iter().position(white), slider.iter().rposition(white)].map(Option::unwrap);
        (ends[0] + ends[1] + 1) as f64 / 2.0
    };
    hand.send(LOOM_POINTER_DOWN, step(1.0), STEPPED);
    hand.send(LOOM_POINTER_MOVE, step(2.9), STEPPED);
    hand.time += 0.1;
    hand.send(LOOM_POINTER_MOVE, step(2.8), STEPPED);
    assert!(is_at(ring(&mut hand), 3.0), "{}", ring(&mut hand));
    hand.time += 0.1;
    hand.send(LOOM_POINTER_MOVE, step(2.8), 150.0);
    for later in [0.0, 0.1, 0.4, 2.0] {
        hand.session.seek(hand.time + later).unwrap();
        assert!(is_at(ring(&mut hand), 3.0), "{later} s later: {}", ring(&mut hand));
    }
    assert_eq!(hand.session.events(), ["level 3"]);
}

#[test]
fn a_key_changes_the_value_of_a_held_thumb_and_the_thumb_goes_there_when_let_go() {
    const END: u32 = 0x23;
    const RIGHT: u32 = 0x27;
    let holding = |key: u32| {
        let mut hand = stepped(LOOM_POINTER_MOUSE, "level = now");
        hand.after(LOOM_POINTER_DOWN, step(1.0));
        hand.session.enter(LOOM_FOCUS_PRESSED, hand.time).unwrap();
        hand.after(LOOM_POINTER_MOVE, step(1.3));
        let press = KeyPress { key, down: true, time: hand.time, ..KeyPress::default() };
        assert_eq!(hand.session.key(&press).unwrap(), LOOM_KEY_USED);
        hand.session.update(hand.time).unwrap();
        hand
    };
    for (key, value) in [(RIGHT, 2.0), (END, 4.0)] {
        let mut hand = holding(key);
        assert_eq!(hand.session.events(), [format!("level {value}")]);
        assert!(is_at(hand.thumb(STEPPED), 1.3), "it stays under the pointer: {}", hand.thumb(STEPPED));
        let (told, thumb) = hand.after(LOOM_POINTER_UP, step(1.3));
        assert!(told.is_empty() && is_at(thumb, value), "{told:?} {thumb}");
    }
    let mut hand = holding(END);
    hand.session.events();
    assert_eq!(hand.after(LOOM_POINTER_MOVE, step(2.9)).0, ["level 3"]);
    let (told, thumb) = hand.after(LOOM_POINTER_UP, step(2.9));
    assert!(told.is_empty() && is_at(thumb, 3.0), "{told:?} {thumb}");
}

#[test]
fn a_thumb_let_go_glides_with_the_next_animation() {
    let source = r#"component Page {
    state level = 1.0

    VStack {
        Slider(level, max: 4, step: 1)
            .frame(width: 218, height: 80)
            .onChange { now => withAnimation(.ease(1)) { level = now } }
        Text("go").frame(width: 200, height: 40).onTap { withAnimation(.ease(1)) { level = 0 } }
        Spacer()
    }.frame(width: 300, height: 200)
}"#;
    let mut hand = Hand::over(source, LOOM_POINTER_MOUSE, Controls::default());
    hand.drag(STEPPED, &[step(1.0), step(3.9)]);
    assert!(is_at(hand.thumb(STEPPED), 4.0));
    hand.time += 2.0;
    hand.session.update(hand.time).unwrap();
    hand.click(50.0, 100.0);
    hand.session.seek(hand.time + 0.5).unwrap();
    let thumb = hand.thumb(STEPPED);
    assert!(thumb > step(0.2) && thumb < step(3.8), "{thumb}");
    hand.session.seek(hand.time + 2.0).unwrap();
    assert!(is_at(hand.thumb(STEPPED), 0.0));
}

#[test]
fn a_slider_without_a_step_shows_what_the_page_does_with_its_value() {
    let page = |change: &str| STEPPED_PAGE.replace(", step: 1", "").replace("CHANGE", change);
    let mut hand = Hand::over(&page("level = min(now, 2)"), LOOM_POINTER_MOUSE, Controls::default());
    hand.after(LOOM_POINTER_DOWN, step(1.0));
    assert!(is_at(hand.after(LOOM_POINTER_MOVE, step(1.6)).1, 1.6));
    assert!(is_at(hand.after(LOOM_POINTER_MOVE, step(3.4)).1, 2.0), "the page's value shows during the drag");
    assert!(is_at(hand.after(LOOM_POINTER_UP, step(3.4)).1, 2.0));

    let mut hand =
        Hand::over(&page("withAnimation(.ease(1)) { level = now }"), LOOM_POINTER_MOUSE, Controls::default());
    hand.drag(STEPPED, &[step(1.0), step(3.4)]);
    hand.send(LOOM_POINTER_MOVE, step(3.4), 150.0);
    hand.session.seek(hand.time + 0.3).unwrap();
    let thumb = hand.thumb(STEPPED);
    assert!(thumb > step(1.1) && thumb < step(3.3), "it glides after it is let go: {thumb}");
}

#[test]
fn a_slider_with_nowhere_to_go_keeps_its_thumb() {
    let page = STEPPED_PAGE.replace("max: 4", "min: 1, max: 1").replace("CHANGE", "level = now");
    let mut hand = Hand::over(&page, LOOM_POINTER_MOUSE, Controls::default());
    for action in [LOOM_POINTER_DOWN, LOOM_POINTER_MOVE, LOOM_POINTER_UP] {
        let (told, thumb) = hand.after(action, step(2.5));
        assert!(told.is_empty() && is_at(thumb, 0.0), "{told:?} {thumb}");
    }
}

#[test]
fn a_thumb_follows_the_pointer_when_its_step_goes_away_during_the_drag() {
    let page = STEPPED_PAGE
        .replace("state level = 1.0", "state level = 1.0\n    state pace = 1.0")
        .replace("step: 1", "step: pace")
        .replace("CHANGE", "level = now\n            pace = 0");
    let mut hand = Hand::over(&page, LOOM_POINTER_MOUSE, Controls::default());
    hand.after(LOOM_POINTER_DOWN, step(1.0));
    hand.after(LOOM_POINTER_MOVE, step(2.3));
    for at in [2.7, 3.3, 0.4] {
        let (told, thumb) = hand.after(LOOM_POINTER_MOVE, step(at));
        assert_eq!(told.len(), 1);
        assert!(is_at(thumb, at), "{thumb}");
    }
    assert!(is_at(hand.after(LOOM_POINTER_UP, step(0.4)).1, 0.4));
}

#[test]
fn a_cancelled_drag_of_a_value_past_the_end_tells_the_page_once() {
    let page = STEPPED_PAGE.replace("level = 1.0", "level = 7.0").replace("CHANGE", "");
    for page in [page.replace(", step: 1", ""), page] {
        let mut hand = Hand::over(&page, LOOM_POINTER_MOUSE, Controls::default());
        assert_eq!(hand.after(LOOM_POINTER_DOWN, step(4.0)).0, ["level 4"]);
        let (told, thumb) = hand.after(LOOM_POINTER_CANCEL, step(4.0));
        assert!(told.is_empty() && is_at(thumb, 4.0), "{told:?} {thumb}");
    }
}

#[test]
fn a_move_within_a_step_tells_the_page_nothing() {
    let mut hand = stepped(LOOM_POINTER_MOUSE, "level = now");
    hand.after(LOOM_POINTER_DOWN, step(1.0));
    hand.after(LOOM_POINTER_MOVE, step(1.1));
    for at in [1.2, 1.3, 1.4, 1.45] {
        hand.point(LOOM_POINTER_MOVE, step(at), STEPPED);
    }
    assert!(hand.session.events().is_empty());
    assert!(is_at(hand.thumb(STEPPED), 1.45));
}

fn ticked(slider: &str, look: Controls) -> Hand {
    let back = if look.dark { "#000000" } else { "#ffffff" };
    let source = "component Page {
    state level: number = 0
    state apart = 1
    state most = 4

    public func set(ticks: int, max: int) {
        apart = ticks
        most = max
    }

    VStack {
        SLIDER
        Spacer()
    }.frame(width: 300, height: 200).background(BACK)
}";
    Hand::over(&source.replace("SLIDER", slider).replace("BACK", back), LOOM_POINTER_MOUSE, look)
}

const TICKED: &str = "Slider($level, max: most, step: 1, ticks: apart).frame(width: 218)";

fn grey(hand: &mut Hand, x: usize, y: usize) -> u8 {
    let picture = hand.session.capture().unwrap();
    picture.pixels()[y * picture.width() as usize + x] as u8
}

fn ticks(hand: &mut Hand, y: usize) -> Vec<usize> {
    let picture = hand.session.capture().unwrap();
    let wide = picture.width() as usize;
    let row = &picture.pixels()[y * wide..][..wide];
    (0..wide).filter(|x| (row[*x] as u8) < 200).collect()
}

fn set_ticks(hand: &mut Hand, ticks: i64, max: i64) {
    let number = |value: i64| LoomValue { kind: LOOM_VALUE_INT, as_: LoomValueAs { integer: value } };
    hand.session.send("set", &[number(ticks), number(max)]).unwrap();
    hand.session.update(hand.time).unwrap();
}

#[test]
fn ticks_stand_above_and_below_the_track_where_winui_draws_them() {
    let mut hand = ticked(TICKED, Controls::default());
    for y in [6, 9, 22, 25] {
        assert_eq!(ticks(&mut hand, y).split_off(ticks(&mut hand, y).len() - 4), [59, 109, 159, 209], "row {y}");
    }
    let picture = hand.session.capture().unwrap();
    let inked: Vec<u32> =
        (0..32).filter(|y| picture.pixels()[(y * picture.width() + 109) as usize] as u8 != 0xff).collect();
    assert_eq!(inked, [6, 7, 8, 9, 14, 15, 16, 17, 22, 23, 24, 25]);
}

#[test]
fn a_thumb_covers_the_tick_of_its_step() {
    let mut hand = ticked(TICKED, Controls::default());
    let places: Vec<f64> = [8, 58, 108, 158, 208]
        .map(|x| {
            hand.click(f64::from(x) + 1.0, 16.0);
            hand.thumb(16.0)
        })
        .into();
    hand.click(9.0, 16.0);
    let stand = ticks(&mut hand, 24);
    assert_eq!(stand.len(), 4, "{stand:?}");
    for (n, thumb) in places.iter().enumerate().skip(1) {
        let tick = stand[n - 1] as f64 + 0.5;
        assert!((tick - thumb).abs() <= 1.0, "step {n}: the thumb is at {thumb}, its tick at {tick}");
    }
}

#[test]
fn ticks_have_the_color_of_the_track() {
    let disabled = &format!("{TICKED}.disabled()");
    for (dark, slider, shade) in
        [(false, TICKED, 141), (false, disabled, 174), (true, TICKED, 139), (true, disabled, 63)]
    {
        let mut hand = ticked(slider, Controls { dark, ..Controls::default() });
        let tick = grey(&mut hand, 109, 7);
        assert!(tick.abs_diff(shade) <= 1, "dark {dark}, {slider}: {tick} and not {shade}");
        assert_eq!(grey(&mut hand, 109, 16), tick);
    }
}

#[test]
fn ticks_are_mirrored_with_their_slider() {
    let direction = "direction(most == 5 ? .rightToLeft : .leftToRight)";
    let mut hand =
        ticked(&format!("Slider($level, max: 5, ticks: 2).frame(width: 218).{direction}"), Controls::default());
    let from_left = ticks(&mut hand, 24);
    set_ticks(&mut hand, 1, 5);
    let mut from_right: Vec<usize> = ticks(&mut hand, 24).into_iter().map(|x| 217 - x).collect();
    from_right.reverse();
    assert_eq!(from_left, [89, 169]);
    assert_eq!(from_left, from_right);
}

#[test]
fn ticks_less_than_20_points_apart_are_thinned_out() {
    let mut hand = ticked(TICKED, Controls::default());
    for (max, apart) in [(10, 20), (11, 200 * 2 / 11), (100, 20), (130, 200 * 13 / 130), (1_000_000, 20)] {
        set_ticks(&mut hand, 1, max);
        let stand = ticks(&mut hand, 24);
        let last = stand.len() - 1;
        assert!((stand[last] - stand[last - 1]).abs_diff(apart) <= 1, "{max}: {stand:?}");
        assert!(stand[last] <= 209, "{max}: {stand:?}");
    }
    set_ticks(&mut hand, 11, 10);
    assert_eq!(ticks(&mut hand, 24).last(), Some(&209), "one that is wider than the range stands at the end");
}

#[test]
fn ticks_go_from_a_min_above_its_max_as_from_one_below() {
    let mut up = ticked("Slider(0, max: 5, ticks: 2).frame(width: 218)", Controls::default());
    let mut down = ticked("Slider(5, min: 5, max: 0, ticks: 2).frame(width: 218)", Controls::default());
    assert_eq!(ticks(&mut up, 24), [89, 169]);
    assert_eq!(ticks(&mut down, 24), [89, 169]);
}

#[test]
fn ticks_too_small_to_count_are_thinned_out() {
    let mut fine = ticked(&format!("Slider(0, max: 4, ticks: {}).frame(width: 218)", 1e-310), Controls::default());
    let stand = ticks(&mut fine, 24);
    assert!(stand.len() <= 11 && stand.last() == Some(&209), "{stand:?}");
}

#[test]
fn ticks_come_and_go_with_the_page() {
    let mut hand = ticked(TICKED, Controls::default());
    let mut plain = ticked("Slider($level, max: most, step: 1).frame(width: 218)", Controls::default());
    let ticked = hand.session.capture().unwrap();
    let plain = plain.session.capture().unwrap();
    assert!(loom_windows::compare(&plain, &ticked, 0).is_some());
    set_ticks(&mut hand, 0, 4);
    assert!(loom_windows::compare(&plain, &hand.session.capture().unwrap(), 0).is_none());
    set_ticks(&mut hand, 1, 4);
    assert!(loom_windows::compare(&ticked, &hand.session.capture().unwrap(), 0).is_none());
}

#[test]
fn ticks_go_when_their_slider_changes_in_the_same_update() {
    for (changes, changed) in [
        ("frame(width: apart > 0 ? 218 : 268)", "frame(width: 268)"),
        ("frame(width: 218, height: apart > 0 ? 32 : 40)", "frame(width: 218, height: 40)"),
        (
            "frame(width: 218).direction(apart > 0 ? .leftToRight : .rightToLeft)",
            "frame(width: 218).direction(.rightToLeft)",
        ),
    ] {
        let mut hand = ticked(&format!("Slider($level, max: 4, ticks: apart).{changes}"), Controls::default());
        let mut plain = ticked(&format!("Slider($level, max: 4).{changed}"), Controls::default());
        set_ticks(&mut hand, 0, 4);
        let left = hand.session.capture().unwrap();
        assert!(loom_windows::compare(&plain.session.capture().unwrap(), &left, 0).is_none(), "{changes}");
    }
}

#[test]
fn a_thumb_is_a_circle_of_whole_pixels_at_every_scale() {
    let page = r"component Page {
    Slider(1, max: 4).frame(width: 218, height: 32).background(#ff0000)
}";
    let mut session = opened(page, 32.0, 1.0);
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 1.25] {
        session.rescale(scale).unwrap();
        let picture = session.capture().unwrap();
        let wide = picture.width() as usize;
        let line = scale.round();
        let across = (22.0 * scale).round();
        let top = ((32.0 * scale - across) / 2.0).round();
        let radius = (across - line) / 2.0;
        for (y, row) in picture.pixels().chunks(wide).enumerate() {
            let from = y as f64 - top - across / 2.0;
            if (from + 0.5).abs() < 7.0 * scale {
                continue;
            }
            let white = row.iter().map(|pixel| f64::from(pixel.to_le_bytes()[1])).sum::<f64>() / 255.0;
            let chords = (0..32).map(|part| from + (f64::from(part) + 0.5) / 32.0);
            let chord = chords.map(|from| 2.0 * (radius * radius - from * from).max(0.0).sqrt()).sum::<f64>() / 32.0;
            assert!(white <= chord + 0.1 && white >= 0.6 * chord, "{scale}, row {y}: {white:.2} of {chord:.2}");
        }
    }
}

#[test]
fn a_thumb_is_whole_on_both_sides() {
    for (scale, pad) in [(1.0, 10.0), (1.25, 11.0), (1.5, 10.0), (1.75, 13.0), (2.0, 10.0)] {
        let side = |value: i32| {
            let page = format!("component Page {{ Slider({value}, max: 4).padding(h: {pad}).background(#ff0000) }}");
            let mut session = open(&page, 218.0 + 2.0 * pad, 32.0, scale);
            session.set_controls(Controls::default()).unwrap();
            session.update(1.0).unwrap();
            session.capture().unwrap()
        };
        let (left, right) = (side(0), side(4));
        let (wide, high) = (left.width() as usize, left.height() as usize);
        let green = |pixel: u32| i32::from(pixel.to_le_bytes()[1]);
        let edge = ((pad - 2.0) * scale).ceil() as usize;
        for x in 0..((pad + 1.0) * scale) as usize {
            let columns = (0..high).map(|y| (left.pixels()[y * wide + x], right.pixels()[y * wide + wide - 1 - x]));
            let unlike = columns.map(|(left, right)| (green(left) - green(right)).abs()).max().unwrap();
            assert!(unlike < 40, "{scale}, column {x}: by {unlike}");
        }
        for (picture, x) in [(&left, edge), (&right, wide - 1 - edge)] {
            assert_ne!(picture.pixels()[high / 2 * wide + x], picture.pixels()[0], "{scale}, column {x}");
        }
    }
}

#[test]
fn a_thumb_keeps_nothing_of_the_scale_before() {
    let page = r"component Page {
    Slider(1, max: 4).frame(width: 218, height: 32).background(#ffffff)
}";
    let mut session = opened(page, 32.0, 1.0);
    for scale in [2.0, 1.25, 1.75, 1.0, 1.5] {
        session.rescale(scale).unwrap();
        let picture = session.capture().unwrap();
        let fresh = opened(page, 32.0, scale).capture().unwrap();
        assert!(picture.pixels() == fresh.pixels(), "{scale}");
        let wide = picture.width() as usize;
        let below = ((16.0 + 7.0) * scale) as usize;
        let column = picture.pixels()[below * wide..].iter().skip((59.0 * scale) as usize).step_by(wide);
        let shades: Vec<_> = column.map(|pixel| f64::from(255 - pixel.to_le_bytes()[1])).collect();
        let line = shades.iter().sum::<f64>() / shades.iter().copied().fold(0.0, f64::max);
        assert!((line - scale.round()).abs() < 0.15, "{scale}: {line:.2}, {shades:?}");
    }
}

#[test]
fn a_thumb_stands_as_high_with_any_padding() {
    for (scale, up) in [1.25, 1.5, 1.75, 2.5].into_iter().flat_map(|scale| [(scale, false), (scale, true)]) {
        let stands = [0.0, 1.0, 2.0, 3.0, 5.0, 6.0, 7.0, 10.0, 11.0].map(|pad: f64| {
            let page = format!(
                "component Page {{
    VStack {{
        Slider(1, max: 4).padding({pad}).frame(width: 218)
        Spacer()
    }}.frame(width: 218, height: 60).background(#ff0000)
}}"
            );
            let mut session = opened(&page, 60.0, scale);
            if up {
                session.round_halves_up().unwrap();
            }
            let picture = session.capture().unwrap();
            let wide = picture.width() as usize;
            let edge = (pad * scale - if up { 0.0 } else { 0.01 }).round() as usize;
            let middle = (pad + 9.0 + (218.0 - 2.0 * pad - 18.0) / 4.0) * scale;
            let across = (middle - 8.0 * scale) as usize..(middle + 8.0 * scale) as usize;
            let rows = picture.pixels().chunks(wide).skip(edge).enumerate().map(|(y, row)| {
                let white = row[across.clone()].iter().map(|pixel| f64::from(pixel.to_le_bytes()[1])).sum::<f64>();
                (white, white * y as f64)
            });
            let (white, weighed) = rows.fold((0.0, 0.0), |sum, row| (sum.0 + row.0, sum.1 + row.1));
            weighed / white
        });
        assert!(stands.iter().all(|stand| (stand - stands[0]).abs() < 0.2), "{scale}, up {up}: {stands:.2?}");
    }
}

fn opened(page: &str, high: f64, scale: f64) -> Session {
    let mut session = open(page, 218.0, high, scale);
    session.set_controls(Controls::default()).unwrap();
    session.update(1.0).unwrap();
    session
}

#[test]
fn a_switchs_knob_lies_on_the_pixels_of_xamls() {
    let xaml = [
        (
            1.0,
            [[4, 12, 4, 12], [4, 12, 4, 12], [3, 14, 3, 14], [3, 14, 3, 14], [3, 17, 3, 14], [0, 17, 3, 14]],
            [110.4, 149.6, 191.7],
        ),
        (
            1.25,
            [[4, 15, 5, 15], [5, 15, 5, 15], [3, 18, 4, 18], [3, 18, 4, 18], [4, 21, 4, 18], [0, 21, 4, 18]],
            [110.8, 161.4, 196.0],
        ),
        (
            1.5,
            [[5, 18, 6, 18], [5, 18, 6, 18], [3, 21, 5, 21], [3, 21, 5, 21], [5, 26, 5, 21], [-1, 26, 5, 21]],
            [111.0, 151.5, 198.3],
        ),
        (
            1.75,
            [[6, 21, 7, 21], [6, 21, 7, 21], [4, 25, 5, 25], [4, 25, 5, 25], [5, 30, 5, 25], [0, 30, 5, 25]],
            [111.4, 161.2, 202.0],
        ),
        (
            2.0,
            [[7, 24, 8, 24], [7, 24, 8, 24], [5, 28, 6, 28], [5, 28, 6, 28], [6, 34, 6, 28], [0, 34, 6, 28]],
            [112.5, 152.8, 194.8],
        ),
    ];
    for (case, on, mirrored) in [(0, false, false), (1, true, false), (0, false, true), (1, true, true)] {
        let direction = if mirrored { "rightToLeft" } else { "leftToRight" };
        let page = format!(
            "component Page {{
    state on = {on}
    Toggle($on).direction(.{direction}).background(#f3f3f3)
}}"
        );
        for (state, actions) in
            [vec![], vec![LOOM_POINTER_MOVE], vec![LOOM_POINTER_MOVE, LOOM_POINTER_DOWN]].iter().enumerate()
        {
            let mut session = open(&page, 40.0, 20.0, 1.0);
            session.set_controls(Controls { animates: false, ..Controls::default() }).unwrap();
            let time = now();
            session.update(time).unwrap();
            let mut hand = Hand { session, kind: LOOM_POINTER_MOUSE, time };
            for action in actions {
                hand.send(*action, 20.0, 10.0);
            }
            for (scale, places, covers) in &xaml {
                hand.session.rescale(*scale).unwrap();
                let (place, covered) = knob(&mut hand, on, mirrored);
                let what = format!("{scale}, {state}, on {on}, mirrored {mirrored}");
                assert_eq!(place, places[state * 2 + case], "{what}");
                assert!((covered - covers[state]).abs() < 1.0, "{what}: {covered:.1} of {}", covers[state]);
            }
        }
    }
}

fn knob(hand: &mut Hand, on: bool, mirrored: bool) -> ([i32; 4], f64) {
    let picture = hand.session.capture().unwrap();
    let (wide, high) = (picture.width() as usize, picture.height() as usize);
    let scale = wide as f64 / 40.0;
    let red = |x: usize, y: usize| f64::from(picture.pixels()[y * wide + x].to_le_bytes()[2]);
    let (knobs, tracks) = if on == mirrored { (10.0, 34.0) } else { (30.0, 6.0) };
    let [fill, back] = [knobs, tracks].map(|x| red((x * scale) as usize, high / 2));
    let covers = |x: usize, y: usize| (red(x, y) - back) / (fill - back);
    let knob = |x: usize, y: usize| covers(x, y) >= 0.5;
    let run = |inside: Vec<bool>| {
        let runs = inside.chunk_by(|one, next| one == next).scan(2, |at, run| {
            *at += run.len();
            Some((*at - run.len(), run.len(), run[0]))
        });
        let (from, long, _) = runs.filter(|run| run.2).max_by_key(|run| run.1).unwrap();
        (from, long)
    };
    let (left, across) = run((2..wide - 2).map(|x| knob(x, high / 2)).collect());
    let (top, down) = run((2..high - 2).map(|y| knob(left + across / 2, y)).collect());
    let left = if mirrored { wide - left - across } else { left };
    let left = left as i32 - if on { wide as i32 / 2 } else { 0 };
    let within = |x: usize, y: usize| {
        let (x, y) = ((x as f64 + 0.5) / scale, (y as f64 + 0.5) / scale);
        (x - x.clamp(10.0, 30.0)).hypot(y - 10.0) < 8.25
    };
    let inside = (0..high).flat_map(|y| (0..wide).map(move |x| (x, y))).filter(|(x, y)| within(*x, *y));
    let covered = inside.map(|(x, y)| covers(x, y)).sum::<f64>() / scale / scale;
    ([left, across as i32, top as i32, down as i32], covered)
}

#[test]
fn a_switch_turned_in_any_way_looks_like_one_that_opened_so() {
    let page = |on: bool, more: &str| {
        format!(
            "component Page {{
    state on = {on}
    public func flip() {{ on = !on }}

    Toggle($on){more}.padding(10).frame(width: 60, height: 40).background(#f3f3f3)
}}"
        )
    };
    let switch = |on: bool, more: &str, animates: bool| {
        let mut session = open(&page(on, more), 60.0, 40.0, 1.25);
        session.set_controls(Controls { animates, ..Controls::default() }).unwrap();
        let time = now();
        session.update(time).unwrap();
        Hand { session, kind: LOOM_POINTER_MOUSE, time }
    };
    let track = |hand: &mut Hand| {
        let picture = hand.session.capture().unwrap();
        let rows = picture.pixels().chunks(75).skip(15).take(20);
        rows.flat_map(|row| row[15..60].to_vec()).collect::<Vec<_>>()
    };
    let ways = ["event", "disabled", "space", "click", "hover", "cancel"];
    for (animates, on, way) in [false, true]
        .into_iter()
        .flat_map(|animates| [false, true].map(|on| (animates, on)))
        .flat_map(|(animates, on)| ways.map(|way| (animates, on, way)))
    {
        let more = if way == "disabled" { ".disabled()" } else { "" };
        let mut hand = switch(on, more, animates);
        let mut fresh = switch(on == ["hover", "cancel"].contains(&way), more, false);
        match way {
            "event" | "disabled" => {
                hand.session.send("flip", &[]).unwrap();
                hand.session.update(hand.time).unwrap();
            }
            "space" => {
                hand.session.keyboard(true, hand.time).unwrap();
                hand.session.enter(LOOM_FOCUS_FIRST, hand.time).unwrap();
                for down in [true, false] {
                    hand.session.key(&KeyPress { key: 0x20, down, time: hand.time, ..KeyPress::default() }).unwrap();
                    hand.session.update(hand.time).unwrap();
                }
            }
            "click" => {
                hand.click(30.0, 20.0);
                fresh.send(LOOM_POINTER_MOVE, 30.0, 20.0);
            }
            "hover" => {
                hand.send(LOOM_POINTER_MOVE, 30.0, 20.0);
                fresh.send(LOOM_POINTER_MOVE, 30.0, 20.0);
            }
            _ => {
                hand.kind = LOOM_POINTER_TOUCH;
                let (from, to) = if on { (40.0, 15.0) } else { (20.0, 45.0) };
                hand.send(LOOM_POINTER_DOWN, from, 20.0);
                hand.send(LOOM_POINTER_MOVE, to, 20.0);
                hand.send(LOOM_POINTER_CANCEL, to, 20.0);
            }
        }
        if animates {
            hand.session.capture().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(600));
        }
        let (turned, opened) = (track(&mut hand), track(&mut fresh));
        let unlike = |one: &u32, other: &u32| {
            one.to_le_bytes().iter().zip(other.to_le_bytes()).map(|(one, other)| one.abs_diff(other)).max().unwrap()
        };
        let most = turned.iter().zip(&opened).map(|(one, other)| unlike(one, other)).max().unwrap();
        assert!(most <= 8, "{way}, was on {on}, animates {animates}: by {most}");
    }
}

#[test]
fn a_check_mark_covers_as_much_as_xamls_and_stands_in_its_place() {
    let xaml = [
        (1.0, [(17.73, 9.98, 10.94), (9.79, 10.00, 9.97)]),
        (1.25, [(17.54, 12.57, 13.38), (9.88, 12.53, 12.43)]),
        (1.5, [(17.48, 15.04, 16.90), (9.12, 15.07, 14.93)]),
        (1.75, [(17.07, 17.63, 19.39), (10.12, 17.53, 17.43)]),
        (2.0, [(17.17, 20.15, 21.80), (10.01, 20.03, 19.90)]),
    ];
    for (mixed, scale, (covers, across, stands)) in
        xaml.iter().flat_map(|(scale, [mark, dash])| [(false, *scale, *mark), (true, *scale, *dash)])
    {
        let page = format!("component Page {{ CheckBox(true, mixed: {mixed}).frame(width: 20, height: 20) }}");
        let mut session = open(&page, 20.0, 20.0, scale);
        session.set_controls(Controls::default()).unwrap();
        session.update(1.0).unwrap();
        let picture = session.capture().unwrap();
        let wide = picture.width() as usize;
        let inside = (3.0 * scale) as usize..(17.0 * scale) as usize;
        let red = |x: usize, y: usize| f64::from(picture.pixels()[y * wide + x].to_le_bytes()[2]);
        let back = red(inside.start, inside.start);
        let white = |y: usize| inside.clone().map(|x| (red(x, y) - back) / (255.0 - back)).sum::<f64>();
        let covered = inside.clone().map(white).sum::<f64>();
        let column = |x: usize| inside.clone().map(|y| (red(x, y) - back) / (255.0 - back)).sum::<f64>();
        let lay = inside.clone().map(|x| column(x) * (x as f64 + 0.5)).sum::<f64>() / covered;
        let stood = inside.clone().map(|y| white(y) * (y as f64 + 0.5)).sum::<f64>() / covered;
        let covered = covered / scale / scale;
        assert!((covered - covers).abs() < 0.2, "{scale}, mixed {mixed}: {covered:.2} of {covers}");
        assert!((lay - across).abs() < 0.15, "{scale}, mixed {mixed}: {lay:.2} across, not {across}");
        assert!((stood - stands).abs() < 0.15, "{scale}, mixed {mixed}: at {stood:.2}, not {stands}");
    }
}

#[test]
fn ticks_are_one_pixel_wide_at_every_scale() {
    let mut hand = ticked(TICKED, Controls::default());
    for scale in [1.0, 1.25, 1.5, 2.0] {
        hand.session.rescale(scale).unwrap();
        let at = |points: f64| (points * scale).round() as usize;
        for y in [at(24.0), at(8.0)] {
            let stand = ticks(&mut hand, y);
            let ends = &stand[stand.len() - 4..];
            for (n, tick) in ends.iter().enumerate() {
                assert!(tick.abs_diff(at(9.0 - 0.5 / scale + 50.0 * (n + 1) as f64)) <= 1, "{scale}: {ends:?}");
                assert_eq!(grey(&mut hand, *tick, y).abs_diff(141).min(2), grey(&mut hand, *tick, y).abs_diff(141));
            }
        }
    }
}

#[test]
fn a_click_chooses_a_segment() {
    let mut hand = Hand::mouse();
    assert_eq!(hand.click(10.0 + 200.0, SEGMENTS), ["tab 2"]);
    assert!(hand.click(10.0 + 200.0, SEGMENTS).is_empty());
    assert!(hand.drag(SEGMENTS, &[20.0, 200.0]).is_empty());
    assert_eq!(hand.click(20.0, SEGMENTS), ["tab 0"]);
}

#[test]
fn a_disabled_switch_stays() {
    let mut hand = Hand::mouse();
    assert!(hand.click(30.0, DISABLED).is_empty());
}

#[test]
fn a_progress_bar_is_as_long_as_its_value() {
    let mut hand = Hand::mouse();
    assert!(hand.blue(100.0, PROGRESS));
    assert!(!hand.blue(120.0, PROGRESS));
}

#[test]
fn controls_are_mirrored_from_right_to_left() {
    let page = PAGE.replace(".padding(10)", ".padding(10).direction(.rightToLeft)");
    let mut hand = Hand::over(&page, LOOM_POINTER_MOUSE, Controls::default());
    assert!(hand.blue(WIDTH - 10.0 - 50.0, SLIDER));
    assert!(!hand.blue(WIDTH - 10.0 - 218.0 + 50.0, SLIDER));
    assert_eq!(hand.click(WIDTH - 10.0 - 218.0 + 9.0 + 50.0, SLIDER), ["level 0.75"]);
    assert_eq!(hand.click(WIDTH - 10.0 - 240.0 + 10.0, SEGMENTS), ["tab 2"]);
    assert_eq!(hand.click(WIDTH - 30.0, SWITCH), ["on true"]);
    assert!(hand.blue(WIDTH - 14.0, SWITCH));
    assert!(hand.blue(WIDTH - 10.0 - 100.0, PROGRESS));
    assert!(!hand.blue(WIDTH - 10.0 - 180.0, PROGRESS));
}

#[test]
fn a_segment_stays_lit_under_a_pointer_that_rests_while_it_turns() {
    let source = r#"component Page {
    state turned = false
    public func turn() { turned = !turned }

    Segments(1) {
        Option(0) { Text("One") }
        Option(1) { Text("Two") }
        Option(2) { Text("Three") }
    }
    .padding(30)
    .frame(width: 300, height: 200)
    .align(.topLeading)
    .background(#ffffff)
    .direction(turned ? .rightToLeft : .leftToRight)
}"#;
    let turned = |hand: &mut Hand| {
        hand.session.send("turn", &[]).unwrap();
        hand.session.update(hand.time).unwrap();
    };
    for x in [70.0, 230.0] {
        let mut hand = Hand::over(source, LOOM_POINTER_MOUSE, Controls::default());
        hand.send(LOOM_POINTER_MOVE, x, 46.0);
        turned(&mut hand);
        let resting = hand.session.capture().unwrap();
        hand.send(LOOM_POINTER_MOVE, x + 0.5, 46.0);
        let moved = hand.session.capture().unwrap();
        assert!(loom_windows::compare(&resting, &moved, 1).is_none(), "at {x}");
    }
}

#[test]
fn each_control_follows_the_direction_of_its_own_part() {
    let source = r#"component Page {
    event one(now: number)
    event two(now: number)
    state turned = false

    VStack {
        Slider(0.25).frame(width: 200, height: 40).onChange { now => emit one(now) }
        Slider(0.25)
            .frame(width: 200, height: 40)
            .direction(turned ? .leftToRight : .rightToLeft)
            .onChange { now => emit two(now) }
        Text("turn").frame(width: 200, height: 40).onTap { turned = true }
        Spacer()
    }.frame(width: 300, height: 200)
}"#;
    let mut hand = Hand::over(source, LOOM_POINTER_MOUSE, Controls::default());
    assert!(hand.blue(20.0, 20.0) && !hand.blue(180.0, 20.0));
    assert!(!hand.blue(20.0, 60.0) && hand.blue(180.0, 60.0));
    assert_eq!(hand.click(9.0 + 182.0 * 0.25, 60.0), ["two 0.75"]);
    hand.click(50.0, 100.0);
    assert!(hand.blue(20.0, 60.0) && !hand.blue(180.0, 60.0));
    assert_eq!(hand.click(9.0 + 182.0 * 0.75, 60.0), ["two 0.75"]);
}

#[test]
fn a_title_without_letters_reads_in_its_controls_direction() {
    let first_glyph = |direction: &str, from: usize, to: usize| {
        let source = format!(
            "component Page {{
    VStack {{ ComboBox(0) {{ Option(0) {{ Text(\"88!\") }} }}.frame(width: 240) }}
        .justify(.center)
        .frame(width: 300, height: 200)
        .background(#ffffff)
        .direction(.{direction})
}}"
        );
        let mut hand = Hand::over(&source, LOOM_POINTER_MOUSE, Controls::default());
        let picture = hand.session.capture().unwrap();
        let wide = picture.width() as usize;
        let inked = |x: &usize| (90..110).any(|y| (picture.pixels()[y * wide + x] as u8) < 160);
        let start = (from..to).find(inked).unwrap();
        (start..to).take_while(inked).count()
    };
    assert!(first_glyph("leftToRight", 6, 200) > 4, "an eight comes first");
    assert!(first_glyph("rightToLeft", 100, 294) < 4, "the exclamation mark comes first");
}

#[test]
fn a_finger_on_a_slider_still_scrolls_the_list() {
    let source = r"component Page {
    event level(now: number)

    ScrollView {
        List {
            for n in range(50) {
                Slider(0.5).frame(width: 200, height: 60).onChange { now => emit level(now) }
            }
        }
    }
}";
    let mut hand = Hand::over(source, LOOM_POINTER_TOUCH, Controls::default());
    let flags = hand.send(LOOM_POINTER_DOWN, 60.0, 90.0);
    assert!(flags & LOOM_POINTER_USED != 0 && flags & LOOM_POINTER_KEEPS_ACROSS != 0);
    hand.send(LOOM_POINTER_CANCEL, 60.0, 90.0);
    assert!(hand.session.events().is_empty());
}

#[test]
fn a_finger_on_a_slider_asks_for_the_keyboard_once_it_drags() {
    let mut hand = Hand::over(PAGE, LOOM_POINTER_TOUCH, Controls::default());
    let mut asks = |action, x| hand.send(action, x, SLIDER) & LOOM_POINTER_FOCUSES != 0;
    assert!(!asks(LOOM_POINTER_DOWN, 60.0));
    let moves = [90.0, 120.0, 150.0].map(|x| asks(LOOM_POINTER_MOVE, x));
    assert_eq!(moves.iter().filter(|asks| **asks).count(), 1, "{moves:?}");
    assert!(!asks(LOOM_POINTER_UP, 150.0));
    assert!(!hand.session.events().is_empty());
}

#[test]
fn a_value_is_moved_by_the_page() {
    let source = r#"component Page {
    state level: number = 0

    VStack {
        Progress(level).frame(width: 200, height: 20)
        Rectangle().fill(#2080f0).frame(width: 200 * level, height: 20)
        Text("go").frame(width: 200, height: 40).onTap { withAnimation(.ease(1)) { level = 1 } }
        Spacer()
    }.frame(width: 300, height: 200)
}"#;
    let mut hand = Hand::over(source, LOOM_POINTER_MOUSE, Controls::default());
    hand.click(50.0, 50.0);
    let start = hand.time;
    let lengths: Vec<(usize, usize)> = [0.25, 0.5, 0.75, 1.5]
        .map(|after| {
            hand.session.seek(start + after).unwrap();
            (hand.length(10), hand.length(30))
        })
        .into();
    assert!(lengths.windows(2).all(|two| two[0].0 < two[1].0), "{lengths:?}");
    assert!(lengths.iter().all(|(bar, plain)| bar.abs_diff(*plain) <= 1), "{lengths:?}");
    assert_eq!(lengths[3].0, 200);
}

#[test]
fn a_bar_set_when_its_animation_is_over_does_not_go_back_to_where_that_began() {
    let source = r#"component Page {
    state level = 0.1

    VStack {
        Progress(level).frame(width: 200, height: 20)
        Text("go").frame(width: 200, height: 40).onTap { withAnimation(.ease(1)) { level = 0.9 } }
        Text("set").frame(width: 200, height: 40).onTap { level = 0.5 }
        Spacer()
    }.frame(width: 300, height: 200)
}"#;
    let look = Controls { animates: true, ..Controls::default() };
    let mut hand = Hand::over(source, LOOM_POINTER_MOUSE, look);
    hand.session.pace(0.01).unwrap();
    hand.click(50.0, 40.0);
    let start = hand.time;
    hand.session.seek(start + 0.5).unwrap();
    let halfway = hand.length(10);
    assert!((101..180).contains(&halfway), "{halfway}");
    hand.time = start + 1.5;
    hand.click(50.0, 80.0);
    assert_eq!(hand.length(10), 100);
}

#[test]
fn pictures_go_with_their_items() {
    let source = r#"component Page {
    state shown = true

    VStack {
        Text("go").frame(width: 200, height: 40).onTap { shown = !shown }
        if shown {
            Segments(0) {
                Option(0) { Text("One") }
                Option(1) { Text("Two") }
            }
            Toggle(true)
            Spinner()
        }
        Spacer()
    }.frame(width: 300, height: 200)
}"#;
    let mut hand = Hand::over(source, LOOM_POINTER_MOUSE, Controls::default());
    let before = hand.session.visual_count();
    hand.click(50.0, 20.0);
    assert!(hand.session.visual_count() < before);
    hand.click(50.0, 20.0);
    assert_eq!(hand.session.visual_count(), before);
}

#[test]
fn a_switch_is_pressed_where_its_row_moved_to() {
    let source = r#"component Page {
    event on(now: bool)
    state on = false
    state moved = false
    state turned = false

    VStack {
        HStack(spacing: 8) { Toggle($on).onChange { now => emit on(now) } }
            .offset(x: moved ? 150 : 0)
            .rotation(turned ? 90 : 0)
        Text("move")
            .frame(width: 200, height: 40)
            .onTap { withAnimation(.ease(0.1)) { moved = true } }
        Text("turn")
            .frame(width: 200, height: 40)
            .onTap { withAnimation(.ease(0.1)) { turned = true } }
        Spacer()
    }.frame(width: 300, height: 200)
}"#;
    let mut hand = Hand::over(source, LOOM_POINTER_MOUSE, Controls::default());
    hand.click(50.0, 40.0);
    hand.time += 1.0;
    hand.session.update(hand.time).unwrap();
    assert_eq!(hand.click(170.0, 10.0), ["on true"]);
}

#[test]
fn a_new_scale_and_a_new_renderer_draw_the_same() {
    let mut hand = Hand::mouse();
    hand.click(30.0, SWITCH);
    let before = hand.session.capture().unwrap().pixels().to_vec();
    hand.session.rescale(1.5).unwrap();
    assert_ne!(hand.session.capture().unwrap().pixels(), before);
    hand.session.rescale(1.0).unwrap();
    assert_eq!(hand.session.capture().unwrap().pixels(), before);
    hand.session.reopen().unwrap();
    assert_eq!(hand.session.capture().unwrap().pixels(), before);
}

const PADDED: &str = r#"component Page {
    event on(now: bool)
    event level(now: number)
    event tab(now: int)
    state on = false
    state level: number = 0
    state tab = 0

    VStack {
        Toggle($on).padding(top: 10, leading: 100).background(#eee).onChange { now => emit on(now) }
        Slider($level)
            .padding(h: 40, v: 8)
            .frame(width: 298)
            .background(#ddd)
            .onChange { now => emit level(now) }
        Segments($tab) {
            Option(0) { Text("One") }
            Option(1) { Text("Two") }
        }.padding(leading: 100).frame(width: 300).onChange { now => emit tab(now) }
        Spacer()
    }.frame(width: 300, height: 200)
}"#;

#[test]
fn a_control_goes_inside_its_padding() {
    let mut hand = Hand::over(PADDED, LOOM_POINTER_MOUSE, Controls::default());
    assert_eq!(hand.click(120.0, 20.0), ["on true"]);
    assert!(hand.blue(104.0, 20.0));
    assert!(!hand.blue(60.0, 20.0));
    assert_eq!(hand.click(40.0 + 9.0 + 100.0, 54.0), ["level 0.5"]);
    assert!(hand.blue(45.0, 54.0) && !hand.blue(30.0, 54.0));
    assert_eq!(hand.click(250.0, 86.0), ["tab 1"]);
    assert_eq!(hand.click(150.0, 86.0), ["tab 0"]);
}

#[test]
fn a_title_is_in_the_theme_s_font_as_a_text_is() {
    let source = r#"component Page {
    VStack {
        HStack {
            ComboBox(0) { Option(0) { Text("iiiiiiiiiiiiiiiiiiii") } }
            Rectangle().fill(#ff0000).frame(width: 8, height: 32)
        }
        Text("iiiiiiiiiiiiiiiiiiii")
            .foreground(#000)
            .padding(leading: 12)
            .frame(width: 300, height: 40)
        Spacer()
    }.frame(width: 300, height: 200).background(#ffffff)
}"#;
    let mut session = Hand::over(source, LOOM_POINTER_MOUSE, Controls::default()).session;
    let look = |session: &mut Session| {
        session.update(now()).unwrap();
        let picture = session.capture().unwrap();
        let at = |x: u32, y: u32| picture.pixels()[(y * picture.width() + x) as usize] & 0xffffff;
        let is_red = |x: &u32| at(*x, 16) == 0xff0000;
        let end = (0..300).find(is_red).unwrap();
        let ink = |from: u32, to: u32| {
            let inked = |x: &u32| (from + 8..to - 8).any(|y| (at(*x, y) & 0xff) < 160);
            let first = (4..end - 40).find(inked).unwrap();
            (4..end - 40).rev().find(inked).unwrap() - first
        };
        (end, ink(0, 32), ink(32, 72))
    };
    let plain = look(&mut session);
    session.set_body_font("Courier New", 14.0).unwrap();
    let (end, title, text) = look(&mut session);
    assert!(title.abs_diff(text) <= 1, "the title is {title} wide, the text {text}");
    assert!(title > plain.1 + 40, "{title} against {} in the app's own font", plain.1);
    assert_eq!(end - plain.0, title - plain.1, "the box grows with it");
    session.set_body_font("", 14.0).unwrap();
    let back = look(&mut session);
    assert_eq!((back.0, back.1), (plain.0, plain.1));
}

#[test]
fn a_combo_box_shows_the_title_chosen() {
    let source = r#"component Page {
    event chosen(chosen: int)
    state chosen = 0

    VStack {
        ComboBox(chosen) {
            Option(0) { Text("|") }
            Option(1) { Text("MMMMMM") }
        }.frame(width: 240)
        Text("turn").frame(width: 200, height: 40).onTap {
            chosen = 1
            emit chosen(chosen)
        }
        Spacer()
    }.frame(width: 300, height: 200).background(#ffffff)
}"#;
    let mut hand = Hand::over(source, LOOM_POINTER_MOUSE, Controls::default());
    let inked = |hand: &mut Hand| {
        let picture = hand.session.capture().unwrap();
        (10..100)
            .filter(|x| (6..26).any(|y| (picture.pixels()[(y * picture.width() + x) as usize] as u8) < 160))
            .count()
    };
    assert!(inked(&mut hand) < 5);
    assert_eq!(hand.click(20.0, 52.0), ["chosen 1"]);
    assert!(inked(&mut hand) > 30, "{}", inked(&mut hand));
}
