use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use loom_page::pointer::{
    CANCEL, DOWN, FOCUSES, MAGNIFY, MOUSE, MOVE, PHASE_BEGAN, PHASE_CHANGED, PHASE_ENDED, Pointer, ROTATE, TOUCH, UP,
};
use loom_page::view::{To, WHOLE};
use loom_page::{Value, json};

use crate::page::Page;
use crate::spoken::{Random, setting};

const FINGER: u32 = 7;
const OTHERS: [u32; 4] = [MOVE, DOWN, UP, CANCEL];

fn random_rows(random: &mut Random) -> String {
    let mut some = |of: usize, text: &'static str| if random.below(of) == 0 { text } else { "" };
    let handle = some(4, "Rectangle().frame(width: 40, height: 40).moveHandle().id(\"handle\\(r)\")");
    let drag = some(5, ".onDrag { log.append(\"drag\") }");
    let tap = some(2, ".onTap { log.append(\"tap\") }");
    let long = some(4, ".onLongPress { log.append(\"held\") }");
    let menu = some(3, ".onMenu { log.append(\"held\") }");
    let around = some(2, ".onMenu { log.append(\"held\"); if changes { rows = [3, 4, 5] } }");
    let changes = some(2, "!");
    let moves = [".onMove { e => move(e.key, e.before) }", ".onMove { }"][random.below(2)];
    let (list, end) = [("", ""), ("ScrollView { List {", "} }.frame(width: 200, height: 200)")][random.below(2)];
    format!(
        r#"
component Page {{
state rows = [1, 2, 3, 4]
state locked = 0
state level = 0.5
state log: [string] = []
state changes = {changes}false
func move(key: int, before: int?) {{
    let end = before == nil ? rows.count() : rows.findIndex(r => r == before)
    rows.move(from: rows.findIndex(r => r == key), before: end)
}}
VStack(alignment: .center) {{
    Button("Top").onTap {{ }}.frame(width: 200, height: 40).id("top")
    {list}
    for r in rows {{
        HStack(spacing: 8) {{
            {handle}
            Text("row \(r)"){drag}
            if r == 4 {{ Slider($level).frame(width: 60, height: 20).id("slider") }}
        }}.justify(.center).frame(width: 200, height: 40){tap}{long}{menu}.id("row\(r)").movable(r != locked)
    }}{moves}
    {end}
}}.justify(.center){around}
}}
"#
    )
}

struct Held {
    page: Page,
    said: Vec<String>,
    lifted: bool,
}

impl Held {
    fn set(&mut self, name: &str, to: &str) {
        self.said.push(format!("{name} {to}"));
        let slot = self.page.view.slot(name).unwrap();
        self.page.view.set(slot, json::read(to.as_bytes(), 100, 8, false).unwrap());
        self.page.update();
    }

    fn wait(&mut self, seconds: f64) {
        self.said.push(format!("wait {seconds}"));
        self.page.now += seconds;
        self.page.view.advance(self.page.now);
        self.page.update();
    }

    fn point(&mut self, kind: u32, id: u32, action: u32, (x, y): (f64, f64)) {
        self.said.push(format!("pointer {id} does {action} at {y}"));
        self.page.now += 0.01;
        let p = Pointer { kind, id, action, clicks: 1, x, y, time: self.page.now, ..Pointer::default() };
        let flags = self.page.view.pointer(&p).flags;
        let asks = flags & FOCUSES != 0;
        assert!(!asks || (action == DOWN) == (kind != TOUCH), "a finger asks for the keyboard with its tap");
        assert!(!asks || id != FINGER || !self.holds(), "a finger that held something asks for it");
        self.page.give_keyboard(flags);
        self.page.update();
    }

    fn pinch(&mut self, action: u32) {
        for phase in [PHASE_BEGAN, PHASE_CHANGED, PHASE_ENDED] {
            self.said.push(format!("gesture {action} in phase {phase}"));
            self.page.now += 0.01;
            let p = Pointer { action, phase, x: 100.0, y: 100.0, time: self.page.now, ..Pointer::default() };
            assert_eq!(self.page.view.pointer(&p).flags & FOCUSES, 0);
            self.page.update();
        }
    }

    fn change_the_slider(&mut self, to: f64) {
        let drawing = self.page.view.drawing().unwrap();
        if drawing.entries().iter().any(|e| &*drawing.look(e).name == "slider") {
            self.said.push(format!("the slider is {to}"));
            let id = self.page.id("slider");
            self.page.view.changed(id, Value::Double(to), true).unwrap();
            self.page.update();
        }
    }

    fn holds(&mut self) -> bool {
        self.lifted |= self.page.view.items().dragged().is_some();
        let log = self.page.get("log");
        self.lifted || log.contains("held") && !log.contains("drag")
    }

    fn middle(&mut self, name: &str) -> Option<(f64, f64)> {
        let drawing = self.page.view.drawing().unwrap();
        let id = drawing.entries().iter().find(|e| &*drawing.look(e).name == name)?.id;
        let c = self.page.view.corners(id, self.page.now)?;
        Some(((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0))
    }

    fn hold(&mut self, random: &mut Random) -> bool {
        self.set("log", "[]");
        self.set("rows", "[1, 2, 3, 4]");
        self.set("locked", ["0", "1", "2"][random.below(3)]);
        self.wait(2.0);
        self.lifted = false;
        self.page.view.focus(To::Item(self.page.id("top"), WHOLE));
        self.page.update();
        let on = ["row1", "row2", "row4", "handle1", "handle2"][random.below(5)];
        let Some((x, y)) = self.middle(on) else { return false };
        self.point(TOUCH, FINGER, DOWN, (x, y));
        let (mut at, mut another, mut pinched) = (y, false, false);
        for _ in 0..random.below(8) {
            let focus = self.page.focus();
            let mut moves_it = false;
            match random.below(10) {
                0..=2 => self.wait([0.05, 0.2, 0.36, 0.8][random.below(4)]),
                3 | 4 => {
                    at = y + [3.0, -4.0, 30.0, -45.0, 90.0][random.below(5)];
                    self.point(TOUCH, FINGER, MOVE, (x, at));
                    moves_it = true;
                }
                5 => {
                    let action = OTHERS[random.below(OTHERS.len())];
                    let (kind, id) = [(MOUSE, 1), (TOUCH, 8)][random.below(2)];
                    let place = [(150.0, 20.0), (100.0, 100.0)][random.below(2)];
                    self.point(kind, id, action, place);
                    if action == DOWN {
                        self.point(kind, id, UP, place);
                        another = true;
                    }
                    continue;
                }
                6 => {
                    self.set("rows", ["[2, 1, 3, 4]", "[1, 3, 4]", "[2, 3, 4, 5]", "[]"][random.below(4)]);
                    continue;
                }
                9 => {
                    pinched |= !self.holds();
                    self.pinch([MAGNIFY, ROTATE][random.below(2)]);
                }
                7 if self.lifted => {
                    self.said.push("escape".into());
                    self.page.key("escape");
                    continue;
                }
                7 if focus == "top" => self.set("locked", ["0", "1", "2"][random.below(3)]),
                _ => {
                    self.change_the_slider(0.7);
                    moves_it = on == "row4";
                }
            }
            assert!(!pinched || on.starts_with("handle") || !self.holds());
            if self.holds() || another || !moves_it {
                assert_eq!(self.page.focus(), focus);
            }
        }
        let (focus, held) = (self.page.focus(), self.holds());
        let last = if random.below(4) == 0 { CANCEL } else { UP };
        self.point(TOUCH, FINGER, last, (x, at));
        if held || another || last == CANCEL {
            assert_eq!(self.page.focus(), focus);
        }
        self.wait(1.0);
        let focus = self.page.focus();
        self.change_the_slider(0.3);
        assert_eq!(self.page.focus(), focus);
        held
    }
}

#[test]
fn a_finger_that_held_something_leaves_the_focus_on_random_pages() {
    let (first, rounds) = (setting("LOOM_HELD_SEED", 1), setting("LOOM_HELD_ROUNDS", 150));
    let mut held = 0;
    for seed in first..first + rounds {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let source = random_rows(&mut random);
        let page = Page::open(&source, (300.0, 400.0));
        let mut round = Held { page, said: Vec::new(), lifted: false };
        let result = catch_unwind(AssertUnwindSafe(|| (0..5).filter(|_| round.hold(&mut random)).count()));
        match result {
            Ok(n) => held += n,
            Err(e) => {
                println!("seed {seed}{source}{}", round.said.join("\n"));
                resume_unwind(e);
            }
        }
    }
    assert!(held as u64 >= rounds / 2, "{held} held");
}
