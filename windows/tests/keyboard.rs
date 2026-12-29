#![cfg(windows)]

use loom_engine::ffi::{
    LOOM_ALT, LOOM_BUTTON_LEFT, LOOM_COMMAND, LOOM_CONTROL, LOOM_FOCUS_FIRST, LOOM_FOCUS_LAST, LOOM_FOCUS_PRESSED,
    LOOM_KEY_LEAVES_BACK, LOOM_KEY_LEAVES_FORWARD, LOOM_KEY_UNUSED, LOOM_KEY_USED, LOOM_POINTER_DOWN,
    LOOM_POINTER_FOCUSES, LOOM_POINTER_MOUSE, LOOM_SHIFT, LoomPoint, LoomPointer,
};
use loom_windows::{KeyPress, Picture, Push, Session, now};

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 600.0;
const ROW: f64 = 50.0;

const BACK: u32 = 0x08;
const TAB: u32 = 0x09;
const RETURN: u32 = 0x0d;
const ESCAPE: u32 = 0x1b;
const SPACE: u32 = 0x20;
const PAGE_DOWN: u32 = 0x22;
const END: u32 = 0x23;
const HOME: u32 = 0x24;
const DOWN: u32 = 0x28;
const DELETE: u32 = 0x2e;
const APPS: u32 = 0x5d;
const F10: u32 = 0x79;

const PAGE: &str = r#"component Page {
    event one()
    event two()
    event row(n: int)

    ScrollView {
        VStack {
            HStack(spacing: 20) {
                Text("One")
                    .frame(width: 80, height: 40)
                    .background(#ff8800)
                    .cornerRadius(8)
                    .onTap { emit one() }
                Text("Two").frame(width: 80, height: 40).background(#ff8800).onTap { emit two() }
                Text {
                    Span("Read ")
                    Span("these rules").link("https://a.b")
                }
            }.justify(.center).frame(width: 360, height: 80)
            List {
                for n in range(1000) {
                    Text("")
                        .frame(width: 360, height: 50)
                        .background(n == 5 ? #ff8800 : #ffffff)
                        .onTap { emit row(n) }
                }
            }
        }
    }
}
"#;

struct Typist {
    session: Session,
    time: f64,
}

impl Typist {
    fn at(page: &str, scale: f64) -> Typist {
        Typist::at_source(&format!("// converted\n{page}"), scale)
    }

    fn at_source(source: &str, scale: f64) -> Typist {
        let mut session = Session::open(source, WIDTH, HEIGHT, scale).unwrap();
        let time = now();
        session.update(time).unwrap();
        Typist { session, time }
    }

    fn send(&mut self, key: u32, modifiers: u32, down: bool, repeats: bool) -> u32 {
        self.time = (self.time + 0.001).max(now());
        let press = KeyPress { key, scan: 0, modifiers, extended: false, down, repeats, time: self.time };
        let result = self.session.key(&press).unwrap();
        self.session.update(self.time).unwrap();
        result
    }

    fn press(&mut self, key: u32) -> u32 {
        let result = self.send(key, 0, true, false);
        self.send(key, 0, false, false);
        result
    }

    fn at_list(&self) -> f64 {
        self.session.scroll_at(self.session.scroll_index(0).unwrap()).unwrap().0
    }

    fn settles(&mut self) {
        for _ in 0..3 {
            self.session.glide(self.session.scroll_index(0).unwrap(), 0.4).unwrap();
            self.time = self.time.max(now());
            self.session.update(self.time).unwrap();
        }
    }
}

fn channels(picture: &Picture, x: f64, y: f64) -> [i32; 3] {
    let pixel = picture.pixels()[y as usize * picture.width() as usize + x as usize].to_le_bytes();
    [i32::from(pixel[2]), i32::from(pixel[1]), i32::from(pixel[0])]
}

fn is_dark(picture: &Picture, x: f64, y: f64) -> bool {
    channels(picture, x, y).iter().sum::<i32>() < 200
}

fn is_orange(picture: &Picture, x: f64, y: f64) -> bool {
    let [red, green, blue] = channels(picture, x, y);
    red > 200 && green > 100 && blue < 200
}

#[test]
fn keys_have_their_names() {
    let name = |key, modifiers| KeyPress { key, modifiers, down: true, ..KeyPress::default() }.name(0);
    let named = [
        (RETURN, "return"),
        (SPACE, "space"),
        (TAB, "tab"),
        (ESCAPE, "escape"),
        (PAGE_DOWN, "pageDown"),
        (DOWN, "down"),
        (BACK, "delete"),
        (DELETE, "forwardDelete"),
        (APPS, "menu"),
        (F10, "f10"),
        (0x70, "f1"),
        (0x7b, "f12"),
        (0x7c, ""),
        (0x10, ""),
        (0x11, ""),
        (0xa5, ""),
        (0x5b, ""),
        (0xe5, ""),
        (0xe7, ""),
        (0xad, ""),
    ];
    for (key, expected) in named {
        assert_eq!(name(key, 0), expected, "{key:#x}");
    }
    assert_eq!(name(F10, LOOM_SHIFT), "menu");
    assert_eq!(name(F10, LOOM_SHIFT | LOOM_CONTROL), "f10");
    for (digit, expected) in (u32::from(b'0')..=u32::from(b'9')).zip("0123456789".chars()) {
        assert_eq!(name(digit, LOOM_CONTROL), expected.to_string());
    }
    for (letter, expected) in (u32::from(b'A')..=u32::from(b'Z')).zip('a'..='z') {
        assert_eq!(name(letter, LOOM_CONTROL), expected.to_string());
        assert_eq!(name(letter, LOOM_SHIFT), expected.to_string());
        assert_eq!(name(letter, LOOM_ALT | LOOM_COMMAND), expected.to_string());
    }
}

unsafe extern "system" {
    fn LoadKeyboardLayoutW(name: *const u16, flags: u32) -> u64;
}

#[test]
#[ignore = "loads keyboard layouts into the session, so it runs in Windows Sandbox"]
fn keys_have_their_names_on_other_layouts() {
    const GRAPH: u32 = LOOM_CONTROL | LOOM_ALT;
    type Case = (u8, u32, u32, &'static str);
    let cases: [(&str, &[Case]); 6] = [
        ("00000409", &[(b'A', 0x1e, 0, "a"), (b'1', 0x02, LOOM_SHIFT, "!"), (0xbb, 0x0d, LOOM_SHIFT, "+")]),
        (
            "00000410",
            &[(0xba, 0x1a, 0, "è"), (0xba, 0x1a, LOOM_SHIFT, "é"), (0xba, 0x1a, GRAPH, ""), (b'A', 0x1e, GRAPH, "a")],
        ),
        (
            "00000407",
            &[
                (b'Z', 0x15, 0, "z"),
                (b'Q', 0x10, GRAPH, ""),
                (0xdd, 0x0d, 0, "´"),
                (0xdd, 0x0d, 0, "´"),
                (b'E', 0x12, 0, "e"),
            ],
        ),
        (
            "0000040c",
            &[
                (b'A', 0x10, LOOM_CONTROL, "a"),
                (b'1', 0x02, 0, "&"),
                (b'1', 0x02, LOOM_SHIFT, "1"),
                (b'1', 0x02, LOOM_CONTROL, "1"),
            ],
        ),
        (
            "00000419",
            &[
                (b'F', 0x21, LOOM_CONTROL, "f"),
                (b'F', 0x21, LOOM_SHIFT, "f"),
                (0xbc, 0x33, 0, ","),
                (0xbf, 0x35, 0, "."),
            ],
        ),
        ("00000408", &[(b'A', 0x1e, 0, "a"), (b'S', 0x1f, LOOM_CONTROL, "s")]),
    ];
    for (layout, keys) in cases {
        let wide: Vec<u16> = layout.encode_utf16().chain([0]).collect();
        let loaded = unsafe { LoadKeyboardLayoutW(wide.as_ptr(), 0x80) };
        assert_ne!(loaded, 0, "{layout}");
        for &(key, scan, modifiers, expected) in keys {
            let press = KeyPress { key: key.into(), scan, modifiers, down: true, ..KeyPress::default() };
            assert_eq!(press.name(loaded), expected, "{layout}: {key:#x} with {modifiers}");
        }
    }
}

#[test]
fn tab_goes_in_and_out() {
    let mut typist = Typist::at(PAGE, 1.0);
    assert!(typist.session.enter(LOOM_FOCUS_FIRST, typist.time).unwrap());
    typist.session.update(typist.time).unwrap();
    let first = typist.session.focused();
    assert_eq!(typist.press(RETURN), LOOM_KEY_USED);
    assert_eq!(typist.session.events(), ["one"]);
    assert_eq!(typist.press(TAB), LOOM_KEY_USED);
    assert_eq!(typist.press(SPACE), LOOM_KEY_USED);
    assert_eq!(typist.session.events(), ["two"]);
    typist.press(TAB);
    let link = typist.session.focused();
    assert_eq!(link.1, Some(1), "the link's first run");
    typist.press(RETURN);
    assert_eq!(typist.session.events(), ["link https://a.b"]);
    typist.press(TAB);
    typist.press(RETURN);
    assert_eq!(typist.session.events(), ["row 0"]);
    assert_eq!(typist.press(TAB), LOOM_KEY_LEAVES_FORWARD);
    assert_eq!(typist.session.focused().0, 0);

    assert!(typist.session.enter(LOOM_FOCUS_LAST, typist.time).unwrap());
    typist.session.update(typist.time).unwrap();
    typist.press(RETURN);
    let row = typist.session.events();
    assert!(row.len() == 1 && row[0].starts_with("row "), "{row:?}");
    for _ in 0..3 {
        assert_eq!(typist.send(TAB, LOOM_SHIFT, true, false), LOOM_KEY_USED);
    }
    assert_eq!(typist.session.focused(), first);
    assert_eq!(typist.send(TAB, LOOM_SHIFT, true, false), LOOM_KEY_LEAVES_BACK);
}

#[test]
fn a_page_with_nothing_to_focus_is_passed() {
    let mut typist = Typist::at("component Page { Text(\"nothing here\") }", 1.0);
    assert!(!typist.session.enter(LOOM_FOCUS_FIRST, typist.time).unwrap());
    assert!(!typist.session.enter(LOOM_FOCUS_LAST, typist.time).unwrap());
}

#[test]
fn a_page_hears_the_keys_that_it_names() {
    let page = r#"component Page {
    event down(name: string)

    Text("One").onKey("Escape") { emit down("escape") }.onKey("Mod+B") { emit down("b") }
}"#;
    let mut typist = Typist::at(page, 1.0);
    typist.session.keyboard(true, typist.time).unwrap();
    assert_eq!(typist.send(ESCAPE, 0, true, false), LOOM_KEY_USED);
    assert_eq!(typist.session.events(), ["down escape"]);
    assert_eq!(typist.send(u32::from(b'B'), LOOM_CONTROL, true, false), LOOM_KEY_USED);
    assert_eq!(typist.session.events(), ["down b"]);
    assert_eq!(typist.send(u32::from(b'C'), LOOM_CONTROL, true, false), LOOM_KEY_UNUSED);
    typist.session.keyboard(false, typist.time).unwrap();
    typist.send(u32::from(b'B'), LOOM_CONTROL, false, false);
    assert!(typist.session.events().is_empty());
}

#[test]
fn a_key_of_an_old_page_is_let_go_when_the_keyboard_leaves() {
    let page = r#"import ui
Text("One")
on key(name) { emit("down", name); ui.pass() }
on keyUp(name) { emit("up", name) }
"#;
    let mut typist = Typist::at_source(page, 1.0);
    typist.session.keyboard(true, typist.time).unwrap();
    assert_eq!(typist.send(ESCAPE, 0, true, false), LOOM_KEY_UNUSED);
    assert_eq!(typist.session.events(), ["down escape"]);
    assert_eq!(typist.send(u32::from(b'B'), LOOM_CONTROL, true, false), LOOM_KEY_UNUSED);
    assert_eq!(typist.session.events(), ["down b"]);
    typist.session.keyboard(false, typist.time).unwrap();
    assert_eq!(typist.session.events(), ["up escape", "up b"]);
    typist.send(u32::from(b'B'), LOOM_CONTROL, false, false);
    assert!(typist.session.events().is_empty());
}

#[test]
fn a_press_asks_for_the_keyboard() {
    let mut typist = Typist::at(PAGE, 1.0);
    let pointer = LoomPointer {
        action: LOOM_POINTER_DOWN,
        kind: LOOM_POINTER_MOUSE,
        id: 1,
        button: LOOM_BUTTON_LEFT,
        modifiers: 0,
        clicks: 0,
        position: LoomPoint { x: 60.0, y: 40.0 },
        wheel: LoomPoint { x: 0.0, y: 0.0 },
        phase: 0,
        momentum: false,
        precise: false,
        taken: false,
        amount: 0.0,
        time: typist.time,
    };
    let (result, _) = typist.session.point(&pointer).unwrap();
    assert!(result.flags & LOOM_POINTER_FOCUSES != 0);
    typist.session.update(typist.time).unwrap();
    assert_eq!(typist.session.focused().0, 0, "the press leaves the keyboard to the app");
    assert!(typist.session.enter(LOOM_FOCUS_PRESSED, typist.time).unwrap());
    typist.session.update(typist.time).unwrap();
    assert_ne!(typist.session.focused().0, 0);
    assert_eq!(typist.press(ESCAPE), LOOM_KEY_UNUSED);
    typist.session.events();
    typist.press(RETURN);
    assert!(typist.session.events().contains(&"one".to_string()));
}

#[test]
fn a_held_down_key_walks_a_thousand_rows() {
    let mut typist = Typist::at(PAGE, 1.0);
    typist.session.enter(LOOM_FOCUS_FIRST, typist.time).unwrap();
    typist.session.update(typist.time).unwrap();
    for _ in 0..3 {
        typist.press(TAB);
    }
    for n in 1..1000 {
        assert_eq!(typist.send(DOWN, 0, true, n > 1), LOOM_KEY_USED, "row {n}");
        let top = 80.0 + f64::from(n) * ROW - typist.at_list();
        assert!(top >= 0.0 && top + ROW <= HEIGHT, "row {n} is at {top}");
    }
    typist.send(DOWN, 0, false, false);
    typist.press(RETURN);
    assert_eq!(typist.session.events().last().unwrap(), "row 999");
    typist.press(HOME);
    typist.settles();
    typist.press(RETURN);
    assert_eq!(typist.session.events().last().unwrap(), "row 0");
    typist.press(END);
    typist.settles();
    typist.press(RETURN);
    assert_eq!(typist.session.events().last().unwrap(), "row 999");
}

#[test]
fn the_ring_goes_around_what_has_focus() {
    for scale in [1.0, 1.5, 2.0] {
        let mut typist = Typist::at(PAGE, scale);
        let visuals = typist.session.visual_count();
        typist.session.enter(LOOM_FOCUS_FIRST, typist.time).unwrap();
        typist.session.update(typist.time).unwrap();
        assert_eq!(typist.session.visual_count(), visuals + 1);
        typist.press(TAB);
        let picture = typist.session.capture().unwrap();
        let (middle, orange) = (25.0 * scale, |x: f64, y: f64| is_orange(&picture, x, y));
        let wide = (0..picture.width() / 2).map(f64::from);
        let spans: Vec<f64> = wide.filter(|&x| orange(x, middle) && !orange(x - 1.0, middle)).collect();
        let left = *spans.last().unwrap();
        let top = 20.0 * scale;
        let thick = (2.0 * scale).round();
        let around = thick + scale.round().max(1.0);
        let x = left + 4.0;
        for y in 0..thick as u32 {
            assert!(is_dark(&picture, x, top - around + f64::from(y)), "{scale}: {y} of the ring's top");
            assert!(is_dark(&picture, left - around + f64::from(y), middle), "{scale}: {y} of the ring's left");
        }
        assert!(
            !is_dark(&picture, x, top - around - 1.0) && !is_dark(&picture, x, top - 1.0),
            "{scale}: the ring ends"
        );

        typist.session.keyboard(false, typist.time).unwrap();
        assert_eq!(typist.session.visual_count(), visuals);
        let picture = typist.session.capture().unwrap();
        assert!(!is_dark(&picture, x, top - around), "{scale}: no ring without the keyboard");
        typist.session.keyboard(true, typist.time).unwrap();
        let picture = typist.session.capture().unwrap();
        assert!(is_dark(&picture, x, top - around), "{scale}: the ring is back where it was");
    }
}

#[test]
fn the_ring_goes_around_the_ellipsis_of_a_link() {
    let pictures = [
        r#"Span("Notifications and all Chats").link("https://a.b")"#,
        r#"Span("Notifications and all ").link("https://a.b"); Span("Chats").link("https://a.b").underline()"#,
    ]
    .map(|link| {
        let page = format!(
            r##"component Page {{
    VStack(alignment: .center) {{
        Text {{ {link}; Span(" of the sounds we have here") }}
            .lineLimit(1)
            .truncation(.middle)
            .font(size: 16)
            .frame(width: 120)
    }}.justify(.center).frame(width: 160, height: 60).background(#ffffff)
}}"##
        );
        let mut typist = Typist::at(&page, 1.0);
        let without = typist.session.capture().unwrap();
        assert!(typist.session.enter(LOOM_FOCUS_FIRST, typist.time).unwrap());
        typist.session.update(typist.time).unwrap();
        let with = typist.session.capture().unwrap();
        assert!(with.pixels() != without.pixels(), "no ring is drawn");
        with
    });
    assert!(pictures[0].pixels() == pictures[1].pixels(), "the ring of a link of two runs is another one");
}

#[test]
fn the_ring_stays_on_its_row_during_a_fling() {
    let mut typist = Typist::at(PAGE, 1.0);
    typist.session.enter(LOOM_FOCUS_FIRST, typist.time).unwrap();
    for _ in 0..3 {
        typist.press(TAB);
    }
    for _ in 0..5 {
        typist.press(DOWN);
    }
    let list = typist.session.scroll_index(0).unwrap();
    let mut seen = Vec::new();
    for velocity in [300.0, -260.0, 350.0, -300.0] {
        typist.session.scroll(list, Push::Fling(velocity), 1, 0.0, 0.05).unwrap();
        let picture = typist.session.capture().unwrap();
        let find = |is: fn(&Picture, f64, f64) -> bool| {
            (0..picture.height()).map(f64::from).skip_while(|&y| y < 81.0).find(|&y| is(&picture, 180.0, y))
        };
        let (row, ring) = (find(is_orange).unwrap(), find(is_dark).unwrap());
        assert!((-1.0..=2.0).contains(&(ring - row)), "{velocity}: the row is at {row}, its ring at {ring}");
        seen.push(row);
    }
    assert!(seen.windows(2).any(|two| two[0] != two[1]), "nothing moved: {seen:?}");
}
