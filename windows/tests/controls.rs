#![cfg(windows)]

use loom_engine::ffi::{
    LOOM_BUTTON_LEFT, LOOM_POINTER_CANCEL, LOOM_POINTER_DOWN, LOOM_POINTER_KEEPS_ACROSS, LOOM_POINTER_MOUSE,
    LOOM_POINTER_MOVE, LOOM_POINTER_TOUCH, LOOM_POINTER_UP, LOOM_POINTER_USED, LoomPoint, LoomPointer,
    LoomPointerFlags,
};
use loom_windows::{Controls, Session, now};

const WIDTH: f64 = 300.0;
const HEIGHT: f64 = 200.0;

const PAGE: &str = r##"state on = false
state level = 0.5
state tab = 0
VStack(spacing: 8, alignment: .leading) {
    Toggle(isOn: $on).onChange { emit("on", newValue) }
    Slider(value: $level).frame(width: 218).onChange { emit("level", newValue) }
    Segments(titles: ["One", "Two", "Three"], binding: $tab).frame(width: 240).onChange { emit("tab", newValue) }
    Toggle(isOn: $on).disabled(true)
    Progress(value: level).frame(width: 200)
}.padding(10).frame(width: 300, height: 200, alignment: .topLeading)
"##;

const SWITCH: f64 = 40.0;
const SLIDER: f64 = 74.0;
const SEGMENTS: f64 = 114.0;
const DISABLED: f64 = 148.0;
const PROGRESS: f64 = 167.5;

struct Hand {
    session: Session,
    kind: u32,
    time: f64,
}

impl Hand {
    fn over(source: &str, kind: u32, look: Controls) -> Hand {
        let mut session = Session::open(source, WIDTH, HEIGHT, 1.0).unwrap();
        session.set_controls(look).unwrap();
        let time = now();
        session.update(time).unwrap();
        Hand { session, kind, time }
    }

    fn mouse() -> Hand {
        Hand::over(PAGE, LOOM_POINTER_MOUSE, Controls::default())
    }

    fn send(&mut self, action: u32, x: f64, y: f64) -> LoomPointerFlags {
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
        let sent = self.session.point(&pointer).unwrap();
        self.session.update(self.time).unwrap();
        sent.0.flags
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
    let page = r##"state all = false
state some = true
VStack {
    CheckBox(value: all, mixed: some).onChange { all = newValue; some = false; emit("all", newValue) }
}.padding(10).frame(width: 300, height: 200, alignment: .topLeading)
"##;
    let mut hand = Hand::over(page, LOOM_POINTER_MOUSE, Controls::default());
    assert!(hand.blue(20.0, 93.0), "a mixed box is filled");
    assert!(!hand.blue(17.0, 100.0), "a mixed box has a dash across it");
    assert_eq!(hand.click(20.0, 100.0), ["all true"]);
    assert!(hand.blue(20.0, 93.0));
    assert!(hand.blue(17.0, 100.0), "a box that is on has a tick and no dash");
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
    let page = PAGE.replace(".padding(10)", ".padding(10).layoutDirection(.rightToLeft)");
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
    let source = r##"state turned = false
on turn() { turned = !turned }
Segments(titles: ["One", "Two", "Three"], selected: 1).frame(width: 240).padding(30)
    .frame(width: 300, height: 200, alignment: .topLeading).background("#ffffff").layoutDirection(turned ? .rightToLeft : .leftToRight)
"##;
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
    let source = r##"state turned = false
VStack(spacing: 0, alignment: .leading) {
    Slider(0.25).frame(width: 200, height: 40).onChange { emit("one", newValue) }
    Slider(0.25).frame(width: 200, height: 40).layoutDirection(turned ? .leftToRight : .rightToLeft).onChange { emit("two", newValue) }
    Text("turn").frame(width: 200, height: 40).onTap { turned = true }
    Spacer()
}.frame(width: 300, height: 200, alignment: .topLeading)
"##;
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
            "VStack {{ ComboBox(titles: [\"88!\"], selected: 0).frame(width: 240) }}\
            .frame(width: 300, height: 200, alignment: .topLeading).background(\"#ffffff\").layoutDirection(.{direction})\n"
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
    let source = r##"ScrollView {
    List(spacing: 0) {
        for n in range(50) key n {
            Slider(0.5).frame(width: 200, height: 60).onChange { emit("level", newValue) }
        }
    }
}
"##;
    let mut hand = Hand::over(source, LOOM_POINTER_TOUCH, Controls::default());
    let flags = hand.send(LOOM_POINTER_DOWN, 60.0, 90.0);
    assert!(flags & LOOM_POINTER_USED != 0 && flags & LOOM_POINTER_KEEPS_ACROSS != 0);
    hand.send(LOOM_POINTER_CANCEL, 60.0, 90.0);
    assert!(hand.session.events().is_empty());
}

#[test]
fn a_value_is_moved_by_the_page() {
    let source = r##"state level = 0
VStack(spacing: 0, alignment: .leading) {
    Progress(value: level).frame(width: 200, height: 20)
    Rectangle().fill("#2080f0").frame(width: 200 * level, height: 20)
    Text("go").frame(width: 200, height: 40).onTap { withAnimation(1) { level = 1 } }
    Spacer()
}.frame(width: 300, height: 200, alignment: .topLeading)
"##;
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
fn pictures_go_with_their_items() {
    let source = r##"state shown = true
VStack(spacing: 0, alignment: .leading) {
    Text("go").frame(width: 200, height: 40).onTap { shown = !shown }
    if shown { Segments(titles: ["One", "Two"], selected: 0) Toggle(value: true) Spinner() }
    Spacer()
}.frame(width: 300, height: 200, alignment: .topLeading)
"##;
    let mut hand = Hand::over(source, LOOM_POINTER_MOUSE, Controls::default());
    let before = hand.session.visual_count();
    hand.click(50.0, 20.0);
    assert!(hand.session.visual_count() < before);
    hand.click(50.0, 20.0);
    assert_eq!(hand.session.visual_count(), before);
}

#[test]
fn a_switch_is_pressed_where_its_row_moved_to() {
    let source = r##"state on = false
state moved = false
state turned = false
VStack(spacing: 0, alignment: .leading) {
    HStack { Toggle(isOn: $on).onChange { emit("on", newValue) } }.offset(x: moved ? 150 : 0).rotation(turned ? 90 : 0)
    Text("move").frame(width: 200, height: 40).onTap { withAnimation(0.1) { moved = true } }
    Text("turn").frame(width: 200, height: 40).onTap { withAnimation(0.1) { turned = true } }
    Spacer()
}.frame(width: 300, height: 200, alignment: .topLeading)
"##;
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

const PADDED: &str = r##"state on = false
state level = 0
state tab = 0
VStack(spacing: 0, alignment: .leading) {
    Toggle(isOn: $on).padding(top: 10, leading: 100).background("#eeeeee").onChange { emit("on", newValue) }
    Slider(value: $level).padding(h: 40, v: 8).frame(width: 298).background("#dddddd").onChange { emit("level", newValue) }
    Segments(titles: ["One", "Two"], binding: $tab).padding(leading: 100).frame(width: 300).onChange { emit("tab", newValue) }
    Spacer()
}.frame(width: 300, height: 200, alignment: .topLeading)
"##;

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
fn a_combo_box_shows_the_title_chosen() {
    let source = r##"state chosen = 0
VStack(spacing: 0, alignment: .leading) {
    ComboBox(titles: ["|", "MMMMMM"], selected: $chosen).frame(width: 240)
    Text("turn").frame(width: 200, height: 40).onTap { chosen = 1 emit("chosen", chosen) }
    Spacer()
}.frame(width: 300, height: 200, alignment: .topLeading).background("#ffffff")
"##;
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
