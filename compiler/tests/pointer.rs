use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::next;
use loom_page::drawing::{
    Content, ControlKind, IS_DISABLED, IS_HOVERED, IS_LANDING, IS_PRESSED, IS_REVEALED, Look, RUN_LINK, RUN_SPOILER,
    RUN_STARTS_LINK, Text,
};
use loom_page::host::{Format, Host};
use loom_page::items::NO_ITEM;
use loom_page::layout::{Rect, TextSize};
use loom_page::look::{Edge, EdgeGradient, Font, NamedFont, Theme};
use loom_page::motion::BACKGROUND;
use loom_page::pointer::{
    CANCEL, CONTROL, CURSOR_HAND, DOWN, KEEPS, KEEPS_ACROSS, KEEPS_DOWN, LEAVE, LEFT, MAGNIFY, MOUSE, MOVE, PEN,
    PHASE_BEGAN, PHASE_CANCELLED, PHASE_CHANGED, PHASE_ENDED, Pointer, PointerResult, RIGHT, ROTATE, SHIFT, TOUCH, UP,
    USED, WHEEL,
};
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, Record, Value};

struct Measurer;

impl Host for Measurer {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, _: &[Value]) -> Value {
        Value::Null
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, text: &Text, _: f64) -> TextSize {
        let length: usize = text.runs.iter().map(|r| r.text.chars().count()).sum();
        TextSize { width: length as f64 * 8.0, height: 19.2, baseline: 16.0, last_baseline: 16.0, lines: 1 }
    }

    fn measure(&mut self, look: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        matches!(look.content, Content::Image { .. }).then_some((20.0, 20.0))
    }

    fn text_at(&mut self, text: &Text, _: Rect, _: (f64, f64), point: (f64, f64)) -> Option<u32> {
        let mut end = 0.0;
        for (k, run) in text.runs.iter().enumerate() {
            end += run.text.chars().count() as f64 * 8.0;
            if point.0 < end {
                return Some(k as u32);
            }
        }
        None
    }
}

fn test_theme() -> Theme {
    let mut theme = Theme::default();
    let body = Font { family: "".into(), size: 16.0, weight: 400, flags: 0 };
    theme.fonts.insert("body".into(), NamedFont { font: body, line_height: 0.0 });
    theme.colors.insert("text".into(), 0xff00_0000);
    theme.colors.insert("red".into(), 0xffff_0000);
    theme
}

const FINGER: u32 = 4;

fn document(source: &str) -> Document {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

fn in_page(members: &str) -> String {
    format!("type Row {{ id: int }}\n\ncomponent Page {{\n{members}\n}}")
}

fn with_root(page: &str, modifier: &str) -> String {
    format!("{}{modifier}\n}}", page.strip_suffix("\n}").unwrap())
}

struct Page {
    view: View,
    now: f64,
    events: Vec<Event>,
    scrolled: Vec<(u64, f64)>,
    gliding: Vec<(u64, f64, f64)>,
}

impl Page {
    fn open(source: &str) -> Page {
        let document = document(source);
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(Measurer));
        view.set_theme(test_theme());
        view.resize(400.0, 600.0, 1.0);
        let mut page = Page { view, now: 10.0, events: Vec::new(), scrolled: Vec::new(), gliding: Vec::new() };
        page.update();
        page
    }

    fn gestures(&mut self, hold_time: f64, drag_distance: f64) {
        self.view.set_theme(Theme { hold_time, drag_distance, ..test_theme() });
        self.update();
    }

    fn update(&mut self) {
        for _ in 0..4 {
            self.view.update(self.now);
            if !self.view.needs_update() {
                break;
            }
        }
        while let Some(event) = self.view.next_event() {
            if let Event::Glide { id, speed, until } = event {
                self.gliding.retain(|&(list, ..)| list != id);
                if speed != 0.0 {
                    self.gliding.push((id, speed, until));
                }
            }
            self.events.push(event);
        }
    }

    fn glides(&mut self) -> Vec<(u64, f64)> {
        let glides = self.events.iter().filter_map(|e| match *e {
            Event::Glide { id, speed, .. } => Some((id, speed)),
            _ => None,
        });
        let glides = glides.collect();
        self.events.clear();
        glides
    }

    fn scroll(&mut self, list: u64, at: f64) {
        self.scrolled.retain(|&(id, _)| id != list);
        self.scrolled.push((list, at));
        assert!(self.view.scrolled(list, at, at));
        self.update();
    }

    fn glide(&mut self, seconds: f64) {
        const FRAME: f64 = 1.0 / 60.0;
        for _ in 0..(seconds / FRAME).round() as u32 {
            self.now += FRAME;
            for (id, speed, until) in self.gliding.clone() {
                let item = self.view.drawing().unwrap().entries().iter().find(|e| e.id == id).unwrap().item;
                let ends = self.view.layout().unwrap().extent(item).unwrap();
                let from = self.scrolled.iter().find(|s| s.0 == id).map_or(0.0, |s| s.1);
                let to = from + speed * FRAME;
                let at = if speed < 0.0 { to.max(until) } else { to.min(until) }.clamp(ends.min, ends.max);
                let rest = until.clamp(ends.min, ends.max);
                self.scrolled.retain(|s| s.0 != id);
                self.scrolled.push((id, at));
                assert!(self.view.scrolled(id, at, rest));
            }
            self.update();
        }
    }

    fn at(&self, list: u64) -> f64 {
        self.scrolled.iter().find(|s| s.0 == list).map_or(0.0, |s| s.1)
    }

    fn wait(&mut self, seconds: f64) {
        self.now += seconds;
        self.update();
    }

    fn get(&self, name: &str) -> Value {
        self.view.slots()[self.view.slot(name).unwrap_or_else(|| panic!("no state {name}"))].clone()
    }

    fn int(&self, name: &str) -> i64 {
        self.get(name).as_int().unwrap_or_else(|| panic!("{name} is {:?}", self.get(name)))
    }

    fn entry(&self, name: &str) -> (u32, u64) {
        let drawing = self.view.drawing().unwrap();
        let e =
            drawing.entries().iter().find(|e| &*drawing.look(e).name == name).unwrap_or_else(|| panic!("no {name}"));
        (e.item, e.id)
    }

    fn look(&self, name: &str) -> Look {
        let (item, _) = self.entry(name);
        self.view.drawing().unwrap().look_of(item).unwrap().clone()
    }

    fn center(&mut self, name: &str) -> (f64, f64) {
        let (_, id) = self.entry(name);
        let c = self.view.corners(id, f64::INFINITY).unwrap_or_else(|| panic!("no corners for {name}"));
        ((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0)
    }

    fn send(&mut self, action: u32, button: u32, at: (f64, f64)) -> PointerResult {
        let r = self.send_ahead(action, button, at);
        self.update();
        r
    }

    fn send_ahead(&mut self, action: u32, button: u32, at: (f64, f64)) -> PointerResult {
        self.now += 0.01;
        let p =
            Pointer { action, kind: MOUSE, button, clicks: 1, x: at.0, y: at.1, time: self.now, ..Pointer::default() };
        self.view.pointer(&p)
    }

    fn contact(&mut self, action: u32, kind: u32, id: u32, at: (f64, f64)) -> PointerResult {
        self.now += 0.01;
        let p = Pointer { action, kind, id, clicks: 1, x: at.0, y: at.1, time: self.now, ..Pointer::default() };
        let r = self.view.pointer(&p);
        self.update();
        r
    }

    fn finger(&mut self, action: u32, at: (f64, f64)) -> PointerResult {
        self.contact(action, TOUCH, FINGER, at)
    }

    fn kept(&self) -> Option<u32> {
        self.view.pointing().kept()
    }

    fn escape(&mut self) {
        let key =
            loom_page::keys::Key { name: "escape", modifiers: 0, field: 0, down: true, repeats: false, sends: false };
        self.view.key(&key).unwrap();
        self.update();
    }

    fn reload(&mut self, source: &str) {
        let document = document(source);
        self.view.reload(Arc::new(Logic::prepare(&document)), document, Box::new(Measurer));
        self.update();
    }

    fn give(&mut self, name: &str, value: Value, updated: bool) {
        let slot = self.view.slot(name).unwrap();
        self.view.set(slot, value);
        if updated {
            self.update();
        }
    }

    fn click(&mut self, at: (f64, f64)) {
        self.send(DOWN, LEFT, at);
        self.send(UP, LEFT, at);
    }

    fn wheel(&mut self, at: (f64, f64), dx: f64, dy: f64, modifiers: u32, phase: u32) -> PointerResult {
        self.now += 0.01;
        let p = Pointer {
            action: WHEEL,
            x: at.0,
            y: at.1,
            dx,
            dy,
            modifiers,
            phase,
            precise: phase != 0,
            time: self.now,
            ..Pointer::default()
        };
        let r = self.view.pointer(&p);
        self.update();
        r
    }
}

#[test]
fn a_tap_runs_on_release_over_the_view() {
    let mut page = Page::open(
        r#"component Page {
    state n = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 50).id("a").onTap { n = n + 1 }
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    let r = page.send(DOWN, LEFT, at);
    assert_eq!(r.flags & USED, USED);
    assert_eq!(page.int("n"), 0);
    page.send(UP, LEFT, at);
    assert_eq!(page.int("n"), 1);
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0 + 200.0, at.1));
    page.send(UP, LEFT, (at.0 + 200.0, at.1));
    assert_eq!(page.int("n"), 1, "released away from it");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0 + 200.0, at.1));
    page.send(MOVE, LEFT, at);
    page.send(UP, LEFT, at);
    assert_eq!(page.int("n"), 2, "back over it");
    page.send(DOWN, LEFT, (at.0 + 200.0, at.1));
    page.send(UP, LEFT, at);
    assert_eq!(page.int("n"), 2, "pressed elsewhere");
}

#[test]
fn what_is_drawn_above_without_a_handler_does_not_block() {
    let mut page = Page::open(
        r#"component Page(m: int = 0) {
    state n = 0

    ZStack {
        Rectangle().frame(width: 100, height: 50).id("under").onTap { n = n + 1 }
        Rectangle().frame(width: 100, height: 50).id("over")
    }
}"#,
    );
    let at = page.center("over");
    page.click(at);
    assert_eq!(page.int("n"), 1);
    let _ = page.int("m");
}

#[test]
fn the_deepest_tap_wins() {
    let mut page = Page::open(
        r#"component Page {
    state outer = 0
    state inner = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 50, height: 30).id("inner").onTap { inner = inner + 1 }
    }.justify(.center).padding(20).id("outer").onTap { outer = outer + 1 }
}"#,
    );
    let inner = page.center("inner");
    page.click(inner);
    assert_eq!((page.int("outer"), page.int("inner")), (0, 1));
    let corner = page.view.corners(page.entry("outer").1, f64::INFINITY).unwrap()[0];
    page.click((corner.0 + 5.0, corner.1 + 5.0));
    assert_eq!((page.int("outer"), page.int("inner")), (1, 1));
}

#[test]
fn disabled_turns_off_what_is_inside_too() {
    let mut page = Page::open(
        r#"component Page(off: bool = true) {
    state n = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 50).id("a").onTap { n = n + 1 }
    }.justify(.center).disabled(off).id("box")
}"#,
    );
    assert_ne!(page.look("a").flags & IS_DISABLED, 0);
    let at = page.center("a");
    page.click(at);
    assert_eq!(page.int("n"), 0);
    let slot = page.view.slot("off").unwrap();
    page.view.set(slot, Value::Bool(false));
    page.update();
    assert_eq!(page.look("a").flags & IS_DISABLED, 0);
    page.click(at);
    assert_eq!(page.int("n"), 1);
}

#[test]
fn a_disabled_view_with_on_tap_does_not_tap() {
    let mut page = Page::open(
        r#"component Page {
    state n = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 50).id("a").onTap { n = n + 1 }.disabled()
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    page.click(at);
    assert_eq!(page.int("n"), 0);
}

#[test]
fn a_long_press_fires_once_and_then_does_not_tap() {
    let mut page = Page::open(
        r#"component Page {
    state taps = 0
    state held = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .onTap { taps = taps + 1 }
            .onLongPress { held = held + 1 }
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    page.send(DOWN, LEFT, at);
    page.wait(0.2);
    assert_eq!(page.int("held"), 0);
    page.wait(0.2);
    assert_eq!(page.int("held"), 1);
    page.send(UP, LEFT, at);
    assert_eq!((page.int("taps"), page.int("held")), (0, 1));
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0 + 3.0, at.1));
    page.send(MOVE, LEFT, at);
    page.wait(0.5);
    page.send(UP, LEFT, at);
    assert_eq!((page.int("taps"), page.int("held")), (1, 1), "moved away and back");
}

#[test]
fn the_app_sets_how_long_a_hold_takes() {
    let mut page = Page::open(
        r#"component Page {
    state taps = 0
    state held = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .onTap { taps = taps + 1 }
            .onLongPress { held = held + 1 }
    }.justify(.center)
}"#,
    );
    page.gestures(0.5, 0.0);
    let at = page.center("a");
    page.send(DOWN, LEFT, at);
    page.wait(0.4);
    assert_eq!(page.int("held"), 0, "the engine's 0.35 s passed, the app's 0.5 s didn't");
    page.wait(0.15);
    assert_eq!(page.int("held"), 1);
    page.send(UP, LEFT, at);
    assert_eq!((page.int("taps"), page.int("held")), (0, 1));
    page.gestures(0.0, 0.0);
    page.send(DOWN, LEFT, at);
    page.wait(0.4);
    assert_eq!(page.int("held"), 2, "0 brings the engine's own back");
}

#[test]
fn the_app_sets_how_far_a_press_moves_to_drag() {
    let mut page = Page::open(
        r#"component Page {
    state taps = 0
    state moved = 0.0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .onTap { taps = taps + 1 }
            .onDrag { e => moved = e.dx }
    }.justify(.center)
}"#,
    );
    page.gestures(0.0, 10.0);
    let at = page.center("a");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0 + 6.0, at.1));
    assert_eq!(page.int("moved"), 0, "past the engine's 3 points, short of the app's 10");
    page.send(UP, LEFT, (at.0 + 6.0, at.1));
    assert_eq!(page.int("taps"), 1, "so it is still a tap");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0 + 12.0, at.1));
    assert_eq!(page.int("moved"), 12);
    page.send(UP, LEFT, (at.0 + 12.0, at.1));
    assert_eq!(page.int("taps"), 1, "a drag never taps");
}

#[test]
fn a_double_click_runs_both() {
    let mut page = Page::open(
        r#"component Page(x: int = -1) {
    state taps = 0
    state doubles = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .onTap { taps = taps + 1 }
            .onDoubleTap { doubles = doubles + 1 }
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    page.click(at);
    page.now += 0.01;
    let p = Pointer { action: DOWN, button: LEFT, clicks: 2, x: at.0, y: at.1, time: page.now, ..Pointer::default() };
    page.view.pointer(&p);
    let p = Pointer { action: UP, ..p };
    page.view.pointer(&p);
    page.update();
    assert_eq!((page.int("taps"), page.int("doubles")), (2, 1));
    assert_eq!(page.int("x"), -1, "a state named x keeps its meaning");
}

#[test]
fn a_tap_reads_where_it_landed() {
    let mut page = Page::open(
        r#"component Page {
    state px: number = -1
    state py: number = -1
    state rx: number = -1

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 50).id("a").onTap { e =>
            px = e.x
            py = e.y
            rx = e.inPage.x
        }
    }.justify(.center)
}"#,
    );
    let (_, id) = page.entry("a");
    let c = page.view.corners(id, f64::INFINITY).unwrap()[0];
    page.click((c.0 + 10.0, c.1 + 20.0));
    assert_eq!((page.int("px"), page.int("py"), page.int("rx")), (10, 20, (c.0 + 10.0) as i64));
}

#[test]
fn a_tap_and_a_menu_read_the_keys_held() {
    let mut page = Page::open(
        r#"component Page {
    state tapped = ""
    state opened = ""
    state plain = 0

    VStack {
        Rectangle().frame(width: 100, height: 50).id("a")
            .onTap { e => tapped = "\(e.keys.shift) \(e.keys.mod) \(e.keys.alt)" }
            .onMenu { e => opened = "\(e.keys.shift) \(e.keys.mod) \(e.keys.alt)" }
        Rectangle().frame(width: 100, height: 50).id("b").onTap { plain = plain + 1 }
    }
}"#,
    );
    let at = page.center("a");
    for (action, button, modifiers) in
        [(DOWN, LEFT, 0), (UP, LEFT, CONTROL | SHIFT), (DOWN, RIGHT, 0), (UP, RIGHT, CONTROL)]
    {
        page.now += 0.01;
        let p = Pointer {
            action,
            kind: MOUSE,
            button,
            modifiers,
            clicks: 1,
            x: at.0,
            y: at.1,
            time: page.now,
            ..Pointer::default()
        };
        page.view.pointer(&p);
        page.update();
    }
    assert_eq!(page.get("tapped"), Value::String("true true false".into()), "the keys held at the release");
    assert_eq!(page.get("opened"), Value::String("false true false".into()));
    let b = page.center("b");
    page.click(b);
    assert_eq!(page.int("plain"), 1, "a tap that reads no keys still runs");
}

#[test]
fn a_drag_follows_and_never_taps() {
    let mut page = Page::open(
        r#"component Page {
    state taps = 0
    state moved = 0.0
    state done = false

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 50).id("a").onTap { taps = taps + 1 }.onDrag { e =>
            moved = e.dx
            done = e.ended
        }
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0 + 2.0, at.1));
    assert_eq!(page.int("moved"), 0, "under the threshold");
    let r = page.send(MOVE, LEFT, (at.0 + 30.0, at.1));
    assert_eq!(r.flags & (USED | KEEPS), USED | KEEPS);
    assert_eq!(page.int("moved"), 30);
    assert_eq!(page.get("done"), Value::Bool(false));
    page.send(UP, LEFT, (at.0 + 40.0, at.1));
    assert_eq!(page.int("moved"), 40);
    assert_eq!(page.get("done"), Value::Bool(true));
    assert_eq!(page.int("taps"), 0);
}

#[test]
fn on_press_hears_down_and_up() {
    let mut page = Page::open(
        r#"component Page {
    state down = false
    state count = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 50).id("a").onPress { e =>
            down = e.down
            count = count + 1
        }
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    page.send(DOWN, LEFT, at);
    assert_eq!((page.get("down"), page.int("count")), (Value::Bool(true), 1));
    page.send(UP, LEFT, (at.0 + 300.0, at.1));
    assert_eq!((page.get("down"), page.int("count")), (Value::Bool(false), 2));
}

#[test]
fn every_hovered_view_hears_it_and_a_removed_one_hears_it_left() {
    let mut page = Page::open(
        r#"component Page(shown: bool = true) {
    state outer = false
    state inner = false

    VStack(spacing: 8, alignment: .center) {
        if shown {
            Rectangle().frame(width: 50, height: 30).id("inner").onHover { e => inner = e.inside }
        }
    }.justify(.center).frame(width: 200, height: 200).id("outer").onHover { e => outer = e.inside }
}"#,
    );
    let at = page.center("inner");
    page.send(MOVE, LEFT, at);
    assert_eq!((page.get("outer"), page.get("inner")), (Value::Bool(true), Value::Bool(true)));
    let slot = page.view.slot("shown").unwrap();
    page.view.set(slot, Value::Bool(false));
    page.update();
    assert_eq!((page.get("outer"), page.get("inner")), (Value::Bool(true), Value::Bool(false)));
    page.send(LEAVE, LEFT, (0.0, 0.0));
    assert_eq!(page.get("outer"), Value::Bool(false));
}

#[test]
fn hover_and_press_change_the_look() {
    let mut page = Page::open(
        r#"extern color red

component Page {
    state n = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .background(.clear, hover: .red)
            .scale(1, press: 0.9)
            .onTap { n = n + 1 }
        Rectangle().frame(width: 100, height: 50).id("b").onTap { n = n + 1 }
    }.justify(.center)
}"#,
    );
    let a = page.center("a");
    page.send(MOVE, LEFT, a);
    let look = page.look("a");
    assert_ne!(look.flags & IS_HOVERED, 0);
    assert_ne!(look.style.as_ref().unwrap().background, 0);
    page.send(DOWN, LEFT, a);
    let look = page.look("a");
    assert_ne!(look.flags & IS_PRESSED, 0);
    assert_eq!(look.style.as_ref().unwrap().grow, (0.9, 0.9));
    page.send(UP, LEFT, a);
    assert_eq!(page.look("a").flags & IS_PRESSED, 0);
    let b = page.center("b");
    page.send(DOWN, LEFT, b);
    assert_eq!(page.look("b").style.as_ref().unwrap().fade, 0.6);
    assert_eq!(page.look("a").flags & IS_HOVERED, 0);
    page.send(UP, LEFT, b);
    assert!(page.look("b").style.as_ref().is_none_or(|s| s.fade == 1.0));
}

#[test]
fn a_border_has_a_hover_and_a_press_version() {
    let mut page = Page::open(
        r#"extern color edge, red

component Page {
    state n = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .background(#101010, hover: #202020)
            .border(#00f, hover: .edge, press: .red)
            .animation(.ease(0.5), for: .color)
            .onTap { n = n + 1 }
        Rectangle().frame(width: 100, height: 50).id("b").border(#00f, hover: .edge.opacity(0.5))
        Rectangle().frame(width: 100, height: 50).id("c").fill(.edge).onTap { n = n + 1 }
    }.justify(.center)
}"#,
    );
    let mut theme = test_theme();
    let stops = vec![(0.33, 0xff11_1111), (1.0, 0xff22_2222)];
    let edge = EdgeGradient { from: Edge::Bottom, length: 3.0, share: false, stops };
    theme.colors.insert("edge".into(), 0xff22_2222);
    theme.gradients.insert("edge".into(), edge.clone().into());
    page.view.set_theme(theme);
    page.update();
    let border = |page: &Page, name: &str| {
        let border = page.look(name).style.unwrap().border.unwrap();
        (border.color, border.gradient.as_deref().cloned())
    };
    let playing = |page: &Page, name: &str| -> Vec<u32> {
        page.view.animations().runs(page.entry(name).0).iter().map(|r| r.property).collect()
    };
    assert_eq!(page.look("c").style.unwrap().background, 0xff22_2222, "anything but a border has the one color");
    assert_eq!(border(&page, "a"), (0xff00_00ff, None));
    let a = page.center("a");
    page.send(MOVE, LEFT, a);
    assert_eq!(border(&page, "a"), (0xff22_2222, Some(edge)));
    assert_eq!(playing(&page, "a"), [BACKGROUND], "the border switches at once");
    page.send(DOWN, LEFT, a);
    assert_eq!(border(&page, "a"), (0xffff_0000, None));
    assert_eq!(page.look("a").style.unwrap().fade, 1.0);
    page.send(UP, LEFT, a);
    let b = page.center("b");
    page.send(MOVE, LEFT, b);
    assert_eq!(border(&page, "a"), (0xff00_00ff, None));
    assert_eq!(playing(&page, "a"), [BACKGROUND]);
    let (color, gradient) = border(&page, "b");
    assert_eq!(color, 0x8022_2222);
    assert_eq!(gradient.unwrap().stops, [(0.33, 0x8011_1111), (1.0, 0x8022_2222)]);
}

#[test]
fn a_hover_and_a_press_color_bring_their_own_material() {
    let mut page = Page::open(
        r#"extern color header, menu, red

component Page {
    state n = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .background(.header, hover: .red, press: .menu)
            .onTap { n = n + 1 }
    }.justify(.center)
}"#,
    );
    let mut theme = test_theme();
    theme.colors.insert("header".into(), 0xff20_2020);
    theme.colors.insert("menu".into(), 0xff30_3030);
    theme.materials.insert("header".into(), "acrylic".into());
    theme.materials.insert("menu".into(), "smoke".into());
    page.view.set_theme(theme);
    page.update();
    let drawn = |page: &Page| {
        let style = page.look("a").style.unwrap();
        (style.background, style.material.to_string())
    };
    assert_eq!(drawn(&page), (0xff20_2020, "acrylic".into()));
    let a = page.center("a");
    page.send(MOVE, LEFT, a);
    assert_eq!(drawn(&page), (0xffff_0000, String::new()), "a hover color without a material draws its color");
    page.send(DOWN, LEFT, a);
    assert_eq!(drawn(&page), (0xff30_3030, "smoke".into()));
    page.send(UP, LEFT, a);
    assert_eq!(drawn(&page), (0xffff_0000, String::new()));
}

#[test]
fn a_hover_color_fades_from_clear_in_its_own_color() {
    let mut page = Page::open(
        r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .background(.clear, hover: #369)
            .animation(.ease(0.5), for: .color)
            .onTap { }
        Rectangle().frame(width: 100, height: 50).id("b")
    }.justify(.center)
}"#,
    );
    let keys = |page: &Page| -> Vec<([f64; 4], [f64; 4])> {
        page.view.animations().runs(page.entry("a").0).iter().map(|r| r.keys()).collect()
    };
    let shade = [0x33, 0x66, 0x99].map(|v| f64::from(v) / 255.0);
    let a = page.center("a");
    page.send(MOVE, LEFT, a);
    assert_eq!(keys(&page), [([0.0, shade[0], shade[1], shade[2]], [1.0, shade[0], shade[1], shade[2]])]);
    let b = page.center("b");
    page.send(MOVE, LEFT, b);
    let (from, to) = keys(&page)[0];
    assert_eq!((to[0], &to[1..]), (0.0, &shade[..]), "a fade back to clear keeps the color it fades");
    assert_eq!(&from[1..], &shade[..]);
}

#[test]
fn the_app_can_keep_the_hover_on_what_is_pressed() {
    let source = r#"extern color red

component Page {
    state n = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .background(.clear, hover: .red)
            .onTap { n = n + 1 }
        Rectangle()
            .frame(width: 100, height: 50)
            .id("b")
            .background(.clear, hover: .red)
            .onTap { n = n + 1 }
    }.justify(.center)
}"#;
    let hovered = |page: &Page, name: &str| page.look(name).flags & IS_HOVERED != 0;
    for keeps in [false, true] {
        let mut page = Page::open(source);
        page.view.set_theme(Theme { hover_keeps_press: keeps, ..test_theme() });
        page.update();
        let (a, b) = (page.center("a"), page.center("b"));
        page.send(MOVE, LEFT, a);
        page.send(DOWN, LEFT, a);
        page.send(MOVE, LEFT, b);
        assert_eq!((hovered(&page, "a"), hovered(&page, "b")), (keeps, !keeps), "keeps {keeps}");
        page.send(UP, LEFT, b);
        page.send(MOVE, LEFT, b);
        assert_eq!((hovered(&page, "a"), hovered(&page, "b")), (false, true), "after the release, keeps {keeps}");
    }
}

#[test]
fn the_app_can_keep_the_parents_of_what_is_hovered_hovered() {
    let source = r#"extern color red

component Page {
    state n = 0
    state on = true

    VStack(spacing: 8, alignment: .center) {
        HStack {
            Rectangle().frame(width: 140, height: 40).id("text")
            ZStack { ZStack { Toggle($on).id("switch") }.frame(width: 50, height: 30).id("plain") }
                .frame(width: 60, height: 40)
                .id("part")
                .background(.clear, hover: .red)
                .onTap { n = n + 1 }
        }.id("row").background(.clear, hover: .red).onTap { n = n + 1 }
        Rectangle().frame(width: 200, height: 40).id("below")
    }.justify(.center)
}"#;
    let hovered = |page: &Page| {
        ["row", "text", "part", "plain", "switch"]
            .into_iter()
            .filter(|name| page.look(name).flags & IS_HOVERED != 0)
            .collect::<Vec<_>>()
    };
    for parents in [false, true] {
        let mut page = Page::open(source);
        page.view.set_theme(Theme { hover_includes_parents: parents, ..test_theme() });
        page.update();
        let (text, switch, below) = (page.center("text"), page.center("switch"), page.center("below"));
        let (_, part) = page.entry("part");
        let corner = page.view.corners(part, f64::INFINITY).unwrap()[0];
        let part = (corner.0 + 2.0, corner.1 + 2.0);

        page.send(MOVE, LEFT, text);
        assert_eq!(hovered(&page), ["row"], "on the row, parents {parents}");
        page.send(MOVE, LEFT, part);
        let expected: &[&str] = if parents { &["row", "part"] } else { &["part"] };
        assert_eq!(hovered(&page), expected, "on the part, parents {parents}");
        page.send(MOVE, LEFT, switch);
        let expected: &[&str] = if parents { &["row", "part", "switch"] } else { &["switch"] };
        assert_eq!(hovered(&page), expected, "on the switch, parents {parents}");
        page.send(MOVE, LEFT, below);
        assert!(hovered(&page).is_empty(), "away, parents {parents}");
    }
}

#[test]
fn a_menu_opens_when_the_right_button_is_released() {
    let mut page = Page::open(
        r#"component Page {
    state n = 0
    state mx: number = -1

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .onTap { n = n + 1 }
            .onMenu { e => mx = e.x }
    }.justify(.center)
}"#,
    );
    let (_, id) = page.entry("a");
    let c = page.view.corners(id, f64::INFINITY).unwrap()[0];
    page.send(DOWN, RIGHT, (c.0 + 7.0, c.1 + 5.0));
    assert_eq!(page.int("mx"), -1, "the press");
    let r = page.send(UP, RIGHT, (c.0 + 9.0, c.1 + 5.0));
    assert_eq!(r.flags & USED, USED);
    assert_eq!((page.int("n"), page.int("mx")), (0, 9));
    page.send(UP, RIGHT, (c.0 + 7.0, c.1 + 5.0));
    assert_eq!(page.int("mx"), 9, "a release without its press");
    page.send(DOWN, RIGHT, (c.0 + 7.0, c.1 + 5.0));
    page.send(CANCEL, RIGHT, (c.0 + 7.0, c.1 + 5.0));
    page.send(UP, RIGHT, (c.0 + 7.0, c.1 + 5.0));
    assert_eq!(page.int("mx"), 9, "a cancelled press");
}

#[test]
fn a_touch_or_pen_held_still_opens_the_menu_where_it_is_held() {
    let mut page = Page::open(
        r#"extern color red

component Page {
    state n = 0
    state mx: number = -1
    state my: number = -1
    state down = false
    state presses = 0
    state menus = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .background(.clear, press: .red)
            .id("a")
            .onTap { n = n + 1 }
            .onPress { e =>
                down = e.down
                presses = presses + 1
            }
            .onMenu { e =>
                mx = e.x
                my = e.y
                menus = menus + 1
            }
    }.justify(.center)
}"#,
    );
    let (_, id) = page.entry("a");
    let c = page.view.corners(id, f64::INFINITY).unwrap()[0];
    let at = (c.0 + 7.0, c.1 + 5.0);
    for (k, kind) in [TOUCH, PEN].into_iter().enumerate() {
        page.contact(DOWN, kind, FINGER, at);
        page.contact(MOVE, kind, FINGER, (at.0 + 2.0, at.1 - 2.0));
        page.wait(0.2);
        assert_eq!(page.int("menus"), k as i64, "{kind}: before the hold time");
        assert_ne!(page.look("a").flags & IS_PRESSED, 0, "{kind}: pressed while it waits");
        page.wait(0.2);
        assert_eq!(
            (page.int("menus"), page.int("mx"), page.int("my")),
            (k as i64 + 1, 7, 5),
            "{kind}: where it went down"
        );
        assert_eq!(page.look("a").flags & IS_PRESSED, 0, "{kind}: the press ends with the hold");
        assert_eq!((page.get("down"), page.int("presses")), (Value::Bool(false), 2 * k as i64 + 2), "{kind}");
        page.contact(MOVE, kind, FINGER, (at.0 + 1.0, at.1));
        assert_eq!(page.look("a").flags & IS_PRESSED, 0, "{kind}: nor does it come back as the finger moves");
        let r = page.contact(UP, kind, FINGER, (at.0 + 2.0, at.1 - 2.0));
        assert_eq!(r.flags & USED, USED, "{kind}");
        assert_eq!(
            (page.int("n"), page.int("presses")),
            (0, 2 * k as i64 + 2),
            "{kind}: the release neither taps nor presses"
        );
    }
}

#[test]
fn the_app_sets_how_long_a_touch_holds_for_a_menu() {
    let mut page = Page::open(
        r#"component Page {
    state n = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 50).id("a").onMenu { n = n + 1 }
    }.justify(.center)
}"#,
    );
    page.gestures(0.5, 0.0);
    let at = page.center("a");
    let r = page.finger(DOWN, at);
    assert_eq!(r.flags & (USED | KEEPS | KEEPS_ACROSS | KEEPS_DOWN), USED, "the app may still scroll with it");
    page.wait(0.4);
    assert_eq!(page.int("n"), 0, "the engine's 0.35 s passed, the app's 0.5 s didn't");
    page.wait(0.15);
    assert_eq!(page.int("n"), 1);
    page.wait(1.0);
    page.finger(UP, at);
    assert_eq!(page.int("n"), 1, "once");
}

#[test]
fn a_touch_that_moves_past_the_slop_or_is_cancelled_does_not_hold() {
    let mut page = Page::open(
        r#"component Page {
    state n = 0
    state menus = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .onTap { n = n + 1 }
            .onMenu { menus = menus + 1 }
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    page.finger(DOWN, at);
    page.finger(MOVE, (at.0, at.1 + 11.0));
    page.finger(MOVE, at);
    page.wait(0.5);
    assert_eq!(page.int("menus"), 0, "moved 11 points and back");
    page.finger(UP, at);
    assert_eq!(page.int("n"), 1, "so it is a tap, as before");
    page.finger(DOWN, at);
    page.finger(CANCEL, at);
    page.wait(0.5);
    assert_eq!((page.int("n"), page.int("menus")), (1, 0), "the app took it to scroll");
}

#[test]
fn a_mouse_held_still_is_a_press_and_not_a_menu() {
    let mut page = Page::open(
        r#"component Page {
    state n = 0
    state menus = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .onTap { n = n + 1 }
            .onMenu { menus = menus + 1 }
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    page.send(DOWN, LEFT, at);
    page.wait(1.0);
    assert_eq!(page.int("menus"), 0);
    page.send(UP, LEFT, at);
    assert_eq!((page.int("n"), page.int("menus")), (1, 0));
}

#[test]
fn a_touch_hold_without_on_menu_does_what_it_did() {
    let mut page = Page::open(
        r#"component Page {
    state n = 0
    state held = 0
    state menus = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 50).id("tap").onTap { n = n + 1 }
        Rectangle()
            .frame(width: 100, height: 50)
            .id("long")
            .onTap { n = n + 1 }
            .onLongPress { held = held + 1 }
        Rectangle()
            .frame(width: 100, height: 50)
            .id("both")
            .onLongPress { held = held + 1 }
            .onMenu { menus = menus + 1 }
        VStack(spacing: 8, alignment: .center) {
            Rectangle().frame(width: 100, height: 50).id("inner").onMenu { menus = menus + 1 }
        }.onLongPress { held = held + 1 }
    }.justify(.center)
}"#,
    );
    let at = page.center("tap");
    page.finger(DOWN, at);
    page.wait(1.0);
    page.finger(UP, at);
    assert_eq!((page.int("n"), page.int("held"), page.int("menus")), (1, 0, 0), "a tap however long");
    let at = page.center("long");
    page.finger(DOWN, at);
    page.wait(0.4);
    page.finger(UP, at);
    assert_eq!((page.int("n"), page.int("held"), page.int("menus")), (1, 1, 0), "a long press");
    let at = page.center("both");
    page.finger(DOWN, at);
    page.wait(0.4);
    page.finger(UP, at);
    assert_eq!((page.int("held"), page.int("menus")), (2, 0), "its own long press comes first");
    let at = page.center("inner");
    page.finger(DOWN, at);
    page.wait(0.4);
    page.finger(UP, at);
    assert_eq!((page.int("held"), page.int("menus")), (2, 1), "the nearer menu comes first");
}

#[test]
fn a_touch_on_a_control_or_field_in_a_row_with_a_menu_stays_the_control_s() {
    let mut page = Page::open(
        r#"component Page {
    state on = false
    state name = ""
    state menus = 0

    VStack(spacing: 8, alignment: .center) {
        Toggle($on).id("toggle")
        TextField($name, placeholder: "Name").id("field")
    }.justify(.center).onMenu { menus = menus + 1 }
}"#,
    );
    for name in ["toggle", "field"] {
        let at = page.center(name);
        page.finger(DOWN, at);
        page.wait(1.0);
        page.finger(UP, at);
        assert_eq!(page.int("menus"), 0, "{name}");
    }
    let at = page.center("toggle");
    page.send(DOWN, RIGHT, at);
    page.send(UP, RIGHT, at);
    assert_eq!(page.int("menus"), 1, "the right button still opens it");
}

#[test]
fn the_wheel_scrolls_along_its_axis() {
    let mut page = Page::open(
        r#"component Page(rows: [int] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]) {
    ScrollView {
        VStack(spacing: 8, alignment: .center) {
            ScrollView(.horizontal) {
                HStack(spacing: 8) {
                    for r in rows {
                        Rectangle().frame(width: 100, height: 60)
                    }
                }
            }.id("strip")
            for r in rows {
                Rectangle().frame(height: 60)
            }
        }
    }.id("page")
}"#,
    );
    let strip = page.entry("strip").1;
    let outer = page.entry("page").1;
    let at = page.center("strip");
    assert_eq!(page.wheel(at, 0.0, 3.0, 0, 0).scroll, outer);
    assert_eq!(page.wheel(at, 3.0, 0.0, 0, 0).scroll, strip);
    assert_eq!(page.wheel(at, 0.0, 3.0, SHIFT, 0).scroll, strip);
}

#[test]
fn on_scroll_keeps_its_gesture() {
    let mut page = Page::open(
        r#"component Page {
    state total: number = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 50).id("a").onScroll { e => total = total + e.dy }
        Rectangle().frame(width: 100, height: 50).id("b")
    }.justify(.center)
}"#,
    );
    let a = page.center("a");
    let b = page.center("b");
    assert_eq!(page.wheel(a, 0.0, 2.0, 0, PHASE_BEGAN).flags & USED, USED);
    page.wheel(b, 0.0, 3.0, 0, PHASE_CHANGED);
    page.wheel(b, 0.0, 0.0, 0, PHASE_ENDED);
    assert_eq!(page.int("total"), 5);
    assert_eq!(page.wheel(b, 0.0, 4.0, 0, PHASE_BEGAN).flags & USED, 0);
    assert_eq!(page.int("total"), 5);
}

#[test]
fn hits_follow_offsets_scales_and_scrolling() {
    let mut page = Page::open(
        r#"component Page {
    state n = 0
    state m = 0

    ScrollView {
        VStack(alignment: .center) {
            Rectangle().frame(height: 500)
            Rectangle().frame(width: 100, height: 50).offset(x: 40).id("moved").onTap { n = n + 1 }
            Rectangle().frame(width: 100, height: 100).scale(0.5).id("small").onTap { m = m + 1 }
            Rectangle().frame(height: 500)
        }
    }.id("page")
}"#,
    );
    let moved = page.center("moved");
    let small = page.center("small");
    page.click(moved);
    assert_eq!(page.int("n"), 1);
    let (_, id) = page.entry("small");
    let c = page.view.corners(id, f64::INFINITY).unwrap();
    assert_eq!(c[2].0 - c[0].0, 50.0);
    page.click((small.0 + 40.0, small.1));
    assert_eq!(page.int("m"), 0, "outside the scaled view");
    page.click(small);
    assert_eq!(page.int("m"), 1);
    let scroll = page.entry("page").1;
    assert!(page.view.scrolled(scroll, 300.0, 300.0));
    page.update();
    let after = page.center("moved");
    assert_eq!(after.1, moved.1 - 300.0);
    page.click(after);
    assert_eq!(page.int("n"), 2);
}

#[test]
fn cursor_and_tooltip_come_from_the_deepest() {
    let mut page = Page::open(
        r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 50).id("a").cursor(.hand).tooltip("Hello")
    }.justify(.center).cursor(.text)
}"#,
    );
    let at = page.center("a");
    page.send(MOVE, LEFT, at);
    assert_eq!(page.view.pointing().cursor(), CURSOR_HAND);
    assert_eq!(page.view.pointing().tooltip().map(|t| &*t.1), Some("Hello"));
    page.send(LEAVE, LEFT, at);
    assert!(page.view.pointing().tooltip().is_none());
}

#[test]
fn a_row_with_swipe_actions_takes_a_sideways_swipe_and_runs_the_one_chosen() {
    let mut page = Page::open(
        r#"extern color red

component Page {
    state ran = ""

    List {
        for r in [1, 2, 3] {
            HStack { Text("row \(r)") }.justify(.center).frame(height: 50).id("row\(r)")
                .reveal(
                    leading: [RevealAction(id: "pin", title: "Pin", color: .red)],
                    trailing: [RevealAction(id: "archive", title: "Archive", fill: true)],
                    edge: 30
                )
                .onReveal { action => ran = "\(r) \(action)" }
        }
    }
}"#,
    );
    let swipe = page.look("row2").swipe.unwrap();
    assert_eq!((swipe.leading.len(), swipe.trailing.len(), swipe.edge), (1, 1, 30.0));
    assert_eq!((&*swipe.leading[0].id, swipe.leading[0].color, swipe.trailing[0].fill), ("pin", 0xffff_0000, true));
    let (_, row) = page.entry("row2");
    let c = page.view.corners(row, f64::INFINITY).unwrap();
    let near = (c[0].0 + 10.0, (c[0].1 + c[2].1) / 2.0);
    let middle = page.center("row2");
    let r = page.wheel(near, 5.0, 0.0, 0, PHASE_BEGAN);
    assert_eq!((r.item, r.flags & USED), (row, USED));
    let r = page.wheel(middle, 5.0, 0.0, 0, PHASE_BEGAN);
    assert_ne!(r.item, row, "farther in than the edge");
    assert_eq!(page.wheel(near, 0.0, 5.0, 0, PHASE_BEGAN).flags & USED, 0, "a vertical wheel scrolls");
    page.view.changed(row, Value::string("archive"), true).unwrap();
    page.update();
    assert_eq!(page.get("ran"), Value::string("2 archive"));
    assert!(page.view.changed(row, Value::string("delete"), true).is_err());
    assert!(page.view.changed(row, Value::Int(1), true).is_err());
}

#[test]
fn only_what_runs_its_swipe_actions_has_them() {
    let mut page = Page::open(
        r#"component Page {
    state on = false
    state name = ""
    state ran = ""

    VStack(spacing: 8, alignment: .center) {
        Toggle($on)
            .id("toggle")
            .onReveal { action => ran = action }
            .reveal(trailing: [RevealAction(id: "pin", title: "Pin")])
        TextField($name, placeholder: "Name")
            .id("field")
            .onReveal { action => ran = action }
            .reveal(trailing: [RevealAction(id: "pin", title: "Pin")])
        Text("Plain").id("plain").reveal(trailing: [RevealAction(id: "pin", title: "Pin")])
    }.justify(.center)
}"#,
    );
    assert!(page.look("toggle").swipe.is_some());
    assert!(page.look("field").swipe.is_none() && page.look("plain").swipe.is_none());
    let (toggle, field) = (page.entry("toggle").1, page.entry("field").1);
    page.view.changed(toggle, Value::Bool(true), true).unwrap();
    page.view.changed(toggle, Value::string("pin"), true).unwrap();
    page.view.changed(field, Value::string("pin"), false).unwrap();
    page.update();
    assert_eq!((page.get("on"), page.get("ran")), (Value::Bool(true), Value::string("pin")));
    assert_eq!(page.get("name"), Value::string("pin"));
}

#[test]
fn the_app_changes_controls_and_fields() {
    let mut page = Page::open(
        r#"component Page {
    state on = false
    state level = 0.5
    state name = ""
    state changes = 0
    state sent = 0

    VStack(spacing: 8, alignment: .center) {
        Toggle($on).id("toggle").onChange { changes = changes + 1 }
        Slider($level).id("slider")
        TextField($name, placeholder: "Name").id("name").onSubmit { sent = sent + 1 }
        Text("plain").id("plain")
    }.justify(.center)
}"#,
    );
    let toggle = page.entry("toggle").1;
    page.view.changed(toggle, Value::Bool(true), true).unwrap();
    page.view.changed(toggle, Value::Bool(true), true).unwrap();
    assert_eq!((page.get("on"), page.int("changes")), (Value::Bool(true), 1));
    assert!(page.view.changed(toggle, Value::Int(1), true).is_err());
    let slider = page.entry("slider").1;
    page.view.changed(slider, Value::Double(7.0), false).unwrap();
    assert_eq!(page.get("level"), Value::Double(1.0));
    let name = page.entry("name").1;
    page.view.changed(name, Value::string("Ann"), false).unwrap();
    assert_eq!((page.get("name"), page.int("sent")), (Value::string("Ann"), 0));
    page.view.changed(name, Value::string("Anna"), true).unwrap();
    assert_eq!((page.get("name"), page.int("sent")), (Value::string("Anna"), 1));
    assert!(page.view.changed(page.entry("plain").1, Value::string("x"), true).is_err());
    assert!(page.view.changed(123_456, Value::Bool(true), true).is_err());
}

#[test]
fn a_field_s_limit_never_cuts_inside_a_character() {
    let mut page = Page::open(
        r#"component Page {
    state name = ""

    TextField($name, placeholder: "Name").id("name").limit(3)
}"#,
    );
    let name = page.entry("name").1;
    for (typed, kept) in [
        ("abcd", "abc"),
        ("a\u{1f44d}\u{1f3fd}cd", "a\u{1f44d}\u{1f3fd}"),
        ("ab\u{1f44d}\u{1f3fd}cd", "ab"),
        ("e\u{301}fg", "e\u{301}f"),
        ("\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}", ""),
        ("\u{1f468}\u{200d}\u{1f469}", "\u{1f468}\u{200d}\u{1f469}"),
    ] {
        page.view.changed(name, Value::string(typed), false).unwrap();
        assert_eq!(page.get("name"), Value::string(kept), "{typed}");
    }
}

#[test]
fn a_link_of_several_runs_is_one_link() {
    let mut page = Page::open(
        r#"component Page {
    state opened: [string] = []

    VStack(spacing: 8) {
        Text {
            Span("Read the ").link("https://a.b")
            Span("rules").link("https://a.b")
            Span("more").link("https://c.d")
        }.id("text").onLink { url => opened.append(url) }
    }.justify(.center)
}"#,
    );
    let id = page.entry("text").1;
    let (x, y) = page.view.corners(id, f64::INFINITY).unwrap()[0];
    let (first, second) = ((x + 4.0, y + 5.0), (x + 76.0, y + 5.0));
    let other = (x + 116.0, y + 5.0);
    for (from, to) in [(first, second), (second, first), (first, other), (other, other)] {
        page.send(DOWN, LEFT, from);
        page.send(UP, LEFT, to);
    }
    let opened = ["https://a.b", "https://a.b", "https://c.d"].map(Value::string);
    assert_eq!(page.get("opened"), Value::list(opened.to_vec()));
}

#[test]
fn a_tap_on_a_spoiler_reveals_the_text_and_goes_no_further() {
    let mut page = Page::open(
        r#"component Page {
    state tapped = 0

    VStack(spacing: 8) {
        HStack(spacing: 8) {
            Text {
                Span("mail ")
                Span("hidden").spoiler()
                Span(" here").spoiler()
            }.id("text")
        }.onTap { tapped += 1 }
        HStack(spacing: 8) {
            Text {
                Span("mail ")
                Span("hidden").spoiler()
            }.revealsSpoilers(false).id("kept")
        }.onTap { tapped += 1 }
    }.justify(.center)
}"#,
    );
    let hidden = |page: &Page, name: &str| {
        let Content::Text(t) = page.look(name).content else { panic!("not a text") };
        t.runs.iter().map(|r| r.flags & RUN_SPOILER != 0).collect::<Vec<_>>()
    };
    assert_eq!(hidden(&page, "text"), [false, true, true]);
    let id = page.entry("text").1;
    let (x, y) = page.view.corners(id, f64::INFINITY).unwrap()[0];
    page.click((x + 4.0, y + 5.0));
    assert_eq!((hidden(&page, "text"), page.int("tapped")), (vec![false, true, true], 1));
    page.send(MOVE, LEFT, (x + 52.0, y + 5.0));
    assert_eq!(page.view.pointing().cursor(), CURSOR_HAND);
    page.click((x + 52.0, y + 5.0));
    assert_eq!((hidden(&page, "text"), page.int("tapped")), (vec![false, false, false], 1));
    page.click((x + 52.0, y + 5.0));
    assert_eq!(page.int("tapped"), 2, "a revealed spoiler is text like any other");
    let drawing = page.view.drawing().unwrap();
    let revealed = drawing.entries().iter().filter(|e| drawing.look(e).flags & IS_REVEALED != 0).count();
    assert_eq!(revealed, 0, "the app's flags have no revealed bit");
    let id = page.entry("kept").1;
    let (x, y) = page.view.corners(id, f64::INFINITY).unwrap()[0];
    page.click((x + 52.0, y + 5.0));
    assert_eq!((hidden(&page, "kept"), page.int("tapped")), (vec![false, true], 3));
}

#[test]
fn a_revealed_spoiler_leaves_no_hover_look_once_the_pointer_goes() {
    let mut page = Page::open(
        r#"component Page {
    VStack(spacing: 8) {
        Text {
            Span("mail ")
            Span("hidden").spoiler()
        }.id("text").background(#101010, hover: #202020).border(#00f, hover: #0f0)
        Rectangle().frame(width: 100, height: 50).id("away")
    }.justify(.center)
}"#,
    );
    let look = |page: &Page| {
        let style = page.look("text").style.unwrap();
        (style.background, style.border.unwrap().color)
    };
    assert_eq!(look(&page), (0xff10_1010, 0xff00_00ff));
    let id = page.entry("text").1;
    let (x, y) = page.view.corners(id, f64::INFINITY).unwrap()[0];
    page.click((x + 52.0, y + 5.0));
    assert_eq!(look(&page), (0xff20_2020, 0xff00_ff00));
    let away = page.center("away");
    page.send(MOVE, LEFT, away);
    assert_eq!(look(&page), (0xff10_1010, 0xff00_00ff), "revealed is not hovered");
}

#[test]
fn a_link_in_text_runs_on_link_or_the_app_hears_it() {
    let mut page = Page::open(
        r#"component Page {
    state opened = ""
    state tapped = 0

    VStack(spacing: 8) {
        Text {
            Span("go to ")
            Span("site").link("https://a.b")
        }.id("handled").onLink { url => opened = url }.onTap { tapped = tapped + 1 }
        Text {
            Span("see ")
            Span("this").link("https://c.d")
        }.id("page")
    }.justify(.center)
}"#,
    );
    let corner = |page: &mut Page, name: &str| {
        let id = page.entry(name).1;
        page.view.corners(id, f64::INFINITY).unwrap()[0]
    };
    let (x, y) = corner(&mut page, "handled");
    page.click((x + 52.0, y + 5.0));
    assert_eq!((page.get("opened"), page.int("tapped")), (Value::string("https://a.b"), 0));
    page.click((x + 4.0, y + 5.0));
    assert_eq!((page.get("opened"), page.int("tapped")), (Value::string("https://a.b"), 1));
    page.send(DOWN, LEFT, (x + 52.0, y + 5.0));
    page.send(UP, LEFT, (x + 4.0, y + 5.0));
    assert_eq!(
        (page.get("opened"), page.int("tapped")),
        (Value::string("https://a.b"), 1),
        "a press that leaves the link runs nothing"
    );
    let (x, y) = corner(&mut page, "page");
    page.send(MOVE, LEFT, (x + 40.0, y + 5.0));
    assert_eq!(page.view.pointing().cursor(), CURSOR_HAND);
    let at = |action| Pointer { action, kind: MOUSE, clicks: 1, x: x + 40.0, y: y + 5.0, ..Pointer::default() };
    page.view.pointer(&at(DOWN));
    page.view.pointer(&at(UP));
    let mut sent = None;
    while let Some(event) = page.view.next_event() {
        if let Event::Named { name, args } = event
            && &*name == "link"
        {
            sent = Some(args);
        }
    }
    assert_eq!(sent, Some(vec![Value::string("https://c.d")]));
}

#[test]
fn a_span_whose_link_is_empty_is_no_link() {
    let mut page = Page::open(
        r#"component Page(
    parts: [Span] = [
        Span(text: "go to ", weight: 400, link: ""),
        Span(text: "site", weight: 400, link: "https://a.b")
    ],
    none: [Span] = [Span(text: "nothing here", weight: 400, link: "")]
) {
    state opened: [string] = []
    state tapped = 0

    VStack(spacing: 8) {
        Text(spans: parts)
            .id("parts")
            .onLink { url => opened.append(url) }
            .onTap { tapped = tapped + 1 }
        Text(spans: none).id("none").onLink { url => opened.append(url) }
        Text {
            Span("plain").link("")
            Span(" link").link("https://c.d")
        }.id("spans").onLink { url => opened.append(url) }
    }.justify(.center)
}"#,
    );
    let mut theme = test_theme();
    theme.colors.insert("link".into(), 0xff00_00ff);
    page.view.set_theme(theme);
    page.update();
    let flags = |page: &Page, name: &str| {
        let Content::Text(t) = page.look(name).content else { panic!("not a text") };
        t.runs.iter().map(|r| (r.flags & (RUN_LINK | RUN_STARTS_LINK), r.link.to_string())).collect::<Vec<_>>()
    };
    let link = RUN_LINK | RUN_STARTS_LINK;
    assert_eq!(flags(&page, "parts"), [(0, String::new()), (link, "https://a.b".into())]);
    assert_eq!(flags(&page, "none"), [(0, String::new())]);
    assert_eq!(flags(&page, "spans"), [(0, String::new()), (link, "https://c.d".into())]);
    let Content::Text(t) = page.look("parts").content else { panic!("not a text") };
    assert_ne!(t.runs[0].color, t.runs[1].color, "an empty link is drawn as text");
    for name in ["parts", "none", "spans"] {
        let id = page.entry(name).1;
        let (x, y) = page.view.corners(id, f64::INFINITY).unwrap()[0];
        page.send(MOVE, LEFT, (x + 4.0, y + 5.0));
        assert_ne!(page.view.pointing().cursor(), CURSOR_HAND, "{name}");
        page.click((x + 4.0, y + 5.0));
    }
    assert_eq!((page.get("opened"), page.int("tapped")), (Value::list(Vec::new()), 1));
    for (name, x_in) in [("parts", 52.0), ("spans", 52.0)] {
        let id = page.entry(name).1;
        let (x, y) = page.view.corners(id, f64::INFINITY).unwrap()[0];
        page.send(MOVE, LEFT, (x + x_in, y + 5.0));
        assert_eq!(page.view.pointing().cursor(), CURSOR_HAND, "{name}");
        page.click((x + x_in, y + 5.0));
    }
    let opened = ["https://a.b", "https://c.d"].map(Value::string);
    assert_eq!((page.get("opened"), page.int("tapped")), (Value::list(opened.to_vec()), 1));
}

#[test]
fn a_pinch_and_a_turn_go_to_the_view_under_them_until_they_end() {
    let mut page = Page::open(
        r#"component Page {
    state zoom = 1.0
    state angle = 0.0
    state ends = 0

    VStack {
        Rectangle().frame(width: 200, height: 100).id("photo")
            .onPinch { e =>
                zoom = zoom * e.scale
                if e.ended { ends = ends + 1 }
            }
            .onRotate { e => angle = angle + e.degrees }
        Rectangle().frame(width: 200, height: 100).id("other")
    }
}"#,
    );
    let photo = page.center("photo");
    let other = page.center("other");
    let gesture = |page: &mut Page, action, at: (f64, f64), amount, phase| {
        let p = Pointer { action, x: at.0, y: at.1, amount, phase, ..Pointer::default() };
        let r = page.view.pointer(&p);
        page.update();
        r
    };
    assert_eq!(gesture(&mut page, MAGNIFY, photo, 0.5, PHASE_BEGAN).flags & USED, USED);
    gesture(&mut page, MAGNIFY, other, 1.0, PHASE_CHANGED);
    gesture(&mut page, MAGNIFY, other, 0.0, PHASE_ENDED);
    assert_eq!((page.get("zoom"), page.int("ends")), (Value::Double(3.0), 1));
    assert_eq!(gesture(&mut page, MAGNIFY, other, 0.5, PHASE_BEGAN).flags & USED, 0);
    gesture(&mut page, MAGNIFY, other, 0.0, PHASE_ENDED);
    gesture(&mut page, MAGNIFY, photo, 0.0, PHASE_CANCELLED);
    assert_eq!((page.get("zoom"), page.int("ends")), (Value::Double(3.0), 1));
    gesture(&mut page, ROTATE, photo, 15.0, PHASE_BEGAN);
    gesture(&mut page, ROTATE, photo, -5.0, PHASE_CHANGED);
    assert_eq!(page.get("angle").as_double(), Some(10.0));
}

#[test]
fn an_item_made_after_rows_since_freed_takes_a_tap() {
    let mut page = Page::open(
        r#"component Page(rows: [int] = range(30).map(i => i), shown: bool = false) {
    state n = 0

    VStack(spacing: 8, alignment: .center) {
        for r in rows {
            Rectangle().frame(width: 10, height: 1)
        }
        if shown { Rectangle().frame(width: 100, height: 50).id("b").onTap { n = n + 1 } }
    }.justify(.center)
}"#,
    );
    let (shown, rows) = (page.view.slot("shown").unwrap(), page.view.slot("rows").unwrap());
    page.view.set(shown, Value::Bool(true));
    page.update();
    page.view.set(rows, Value::list(Vec::new()));
    page.update();
    let at = page.center("b");
    page.click(at);
    assert_eq!(page.int("n"), 1);
}

#[test]
fn a_touch_that_ends_leaves_nothing_hovered() {
    let mut page = Page::open(
        r#"extern color red, text

component Page {
    state on = false

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .background(.red, hover: .text)
            .id("a")
            .onHover { e => on = e.inside }
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    for end in [UP, CANCEL] {
        for action in [DOWN, end] {
            page.now += 0.01;
            let p = Pointer { action, kind: TOUCH, id: 3, x: at.0, y: at.1, time: page.now, ..Pointer::default() };
            page.view.pointer(&p);
            page.update();
        }
        assert_eq!(page.get("on"), Value::Bool(false), "{end}");
        assert_eq!(page.look("a").flags & IS_HOVERED, 0, "{end}");
    }
}

#[test]
fn asking_what_is_under_a_point_hovers_nothing() {
    let mut page = Page::open(
        r#"extern color red, text

component Page {
    state on = false

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .background(.red, hover: .text)
            .id("a")
            .onHover { e => on = e.inside }
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    let (_, id) = page.entry("a");
    assert_eq!(page.view.item_at(at.0, at.1, page.now), id);
    page.wait(0.1);
    assert_eq!(page.get("on"), Value::Bool(false));
    assert_eq!(page.look("a").flags & IS_HOVERED, 0);
}

#[test]
fn only_the_up_of_the_pointer_and_button_that_pressed_ends_a_press() {
    let mut page = Page::open(
        r#"component Page {
    state n = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 50).id("a").onTap { n = n + 1 }
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    page.send(DOWN, LEFT, at);
    page.send(UP, RIGHT, at);
    assert_eq!(page.int("n"), 0, "the right button's up");
    page.send(UP, LEFT, at);
    assert_eq!(page.int("n"), 1);
    let touch = |page: &mut Page, action, id| {
        page.now += 0.01;
        let p = Pointer { action, kind: TOUCH, id, x: at.0, y: at.1, time: page.now, ..Pointer::default() };
        page.view.pointer(&p);
        page.update();
    };
    touch(&mut page, DOWN, 1);
    touch(&mut page, UP, 2);
    assert_eq!(page.int("n"), 1, "another finger's up");
    touch(&mut page, UP, 1);
    assert_eq!(page.int("n"), 2);
}

#[test]
fn a_pinch_that_left_its_view_reads_where_it_is_on_it() {
    let mut page = Page::open(
        r#"component Page(shown: bool = false) {
    state px = 0.0
    state py = 0.0

    VStack(alignment: .center) {
        if shown {
            Rectangle().frame(width: 200, height: 100).id("photo").onPinch { e =>
                px = e.x
                py = e.y
            }
        }
        Rectangle().frame(width: 200, height: 100).id("other")
        Text("a")
        Text("b")
        Text("c")
    }.justify(.center)
}"#,
    );
    let shown = page.view.slot("shown").unwrap();
    page.view.set(shown, Value::Bool(true));
    page.update();
    let photo = page.center("photo");
    let other = page.center("other");
    for (at, phase) in [(photo, PHASE_BEGAN), (other, PHASE_CHANGED)] {
        let p = Pointer { action: MAGNIFY, x: at.0, y: at.1, amount: 0.1, phase, ..Pointer::default() };
        page.view.pointer(&p);
        page.update();
    }
    assert_eq!((page.get("px"), page.get("py")), (Value::Int(100), Value::Int(150)));
}

#[test]
fn what_a_handler_changes_at_the_end_of_an_update_asks_for_the_next_one() {
    let mut page = Page::open(
        r#"extern color red

component Page {
    state shown = true
    state hovered = 0
    public func hide() { shown = false }

    VStack(alignment: .center) {
        if shown { Rectangle().frame(width: 100, height: 50).id("a") }
        Rectangle()
            .frame(width: 100, height: 50)
            .fill(.red)
            .id("b")
            .onHover { hovered = hovered + 1 }
        Text("\(hovered)").id("t")
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    page.send(MOVE, 0, at);
    assert_eq!(page.int("hovered"), 0);
    assert!(page.view.next() > page.now);
    page.view.send("hide", &[]);
    page.now += 0.01;
    page.view.update(page.now);
    assert_eq!(page.int("hovered"), 1);
    assert!(page.view.next() <= page.now);
    page.view.update(page.now);
    assert!(page.view.next() > page.now);
    assert!(!page.view.needs_update());
}

#[test]
fn a_header_that_stays_is_above_the_rows() {
    let mut page = Page::open(
        r#"component Page {
    state tapped = ""

    ScrollView {
        List {
            for n in range(60) {
                if n % 20 == 0 {
                    Text("head")
                        .frame(width: 400, height: 30)
                        .id("h\(n)")
                        .sticky()
                        .onTap { tapped = "h\(n)" }
                } else {
                    Text("row").frame(width: 400, height: 50).id("r\(n)").onTap { tapped = "r\(n)" }
                }
            }
        }
    }.id("page")
}"#,
    );
    let scroll = page.entry("page").1;
    for (to, y, over) in [(0.0, 10.0, "h0"), (200.0, 10.0, "h0"), (200.0, 40.0, "r5"), (1000.0, 10.0, "h20")] {
        assert!(page.view.scrolled(scroll, to, to));
        page.update();
        page.click((50.0, y));
        assert_eq!(page.get("tapped").as_str(), Some(over), "{y} down, scrolled to {to}");
    }
}

#[test]
fn a_control_that_only_shows_leaves_the_press_to_its_row() {
    let mut page = Page::open(
        r#"component Page {
    state on = false
    state own = true
    state heard = 0

    VStack(spacing: 8, alignment: .center) {
        HStack(spacing: 8) { Toggle(on).id("shown") }.id("row").onTap { on = !on }
        HStack(spacing: 8) { Toggle($own).id("bound") }.onTap { heard = heard + 1 }
        HStack(spacing: 8) { Toggle(own).onChange { heard = heard + 10 }.id("listens") }
            .onTap { heard = heard + 1 }
    }.justify(.center)
}"#,
    );
    let at = page.center("shown");
    page.send(MOVE, 0, at);
    assert_ne!(page.look("row").flags & IS_HOVERED, 0);
    assert_eq!(page.look("shown").flags & IS_HOVERED, 0);
    let row = page.entry("row").1;
    assert_eq!(page.send(DOWN, LEFT, at).item, row);
    page.send(UP, LEFT, at);
    assert!(matches!(page.get("on"), Value::Bool(true)));

    for name in ["bound", "listens"] {
        let at = page.center(name);
        let id = page.entry(name).1;
        assert_eq!(page.send(DOWN, LEFT, at).item, id);
        page.send(UP, LEFT, at);
    }
    assert_eq!(page.int("heard"), 0);
}

#[test]
fn a_mixed_check_box_takes_the_value_it_is_turned_to() {
    let mut page = Page::open(
        r#"component Page {
    state all = false
    state some = true

    CheckBox(all, mixed: some).id("box").onChange { now =>
        all = now
        some = false
    }
}"#,
    );
    let shown = |page: &Page| match page.look("box").content {
        Content::Control(c) => (c.value, c.mixed),
        _ => panic!("box is no control"),
    };
    assert_eq!(shown(&page), (0.0, true));
    let id = page.entry("box").1;
    page.view.changed(id, Value::Bool(true), true).unwrap();
    page.update();
    assert_eq!((page.get("all"), page.get("some")), (Value::Bool(true), Value::Bool(false)));
    assert_eq!(shown(&page), (1.0, false));
}

#[test]
fn only_the_page_turns_a_radio_button_off() {
    let mut page = Page::open(
        r#"component Page {
    state box = false
    state one = false
    state changes = 0

    VStack(spacing: 8, alignment: .center) {
        CheckBox($box).id("box").onChange { changes = changes + 1 }
        RadioButton($one, true).id("one").onChange { changes = changes + 10 }
        HStack(spacing: 8) { RadioButton(one, true).id("shown") }.id("row").onTap { one = !one }
        Button("off").onTap { one = false }.id("off")
    }.justify(.center)
}"#,
    );
    let kind = |page: &Page, name: &str| match page.look(name).content {
        Content::Control(c) => c.kind,
        _ => panic!("{name} is no control"),
    };
    assert_eq!(kind(&page, "box"), ControlKind::CheckBox);
    assert_eq!(kind(&page, "one"), ControlKind::RadioButton);

    let mut change = |name: &str, on: bool| {
        let id = page.entry(name).1;
        page.view.changed(id, Value::Bool(on), true).unwrap();
        page.update();
        (page.get("box"), page.get("one"), page.int("changes"))
    };
    let (yes, no) = (Value::Bool(true), Value::Bool(false));
    assert_eq!(change("box", true), (yes.clone(), no.clone(), 1));
    assert_eq!(change("box", false), (no.clone(), no.clone(), 2));
    assert_eq!(change("one", true), (no.clone(), yes.clone(), 12));
    assert_eq!(change("one", true), (no.clone(), yes.clone(), 12));
    assert_eq!(change("one", false), (no.clone(), yes, 12));

    let off = page.center("off");
    page.click(off);
    assert_eq!(page.get("one"), no);
    let shown = page.center("shown");
    page.click(shown);
    assert_eq!(page.get("one"), Value::Bool(true));
}

const REORDER: &str = r##"type Row { id: int }

component Page {
    state rows = [Row(id: 1), Row(id: 2), Row(id: 3), Row(id: 4), Row(id: 5)]
    state ran: [[int]] = []
    state taps = 0
    func place(id: int?) -> int = id == nil ? rows.count() : rows.findIndex(row => row.id == id)

    VStack(spacing: 0) {
        for r in rows key r.id {
            Text("row \(r.id)").frame(width: 200, height: 40).movable(r.id != 5)
                .id("row-\(r.id)").onTap { taps = taps + 1 }
        }.onMove { e =>
            let from = place(e.key)
            let before = place(e.before)
            ran.append([from, before > from ? before - 1 : before])
            rows.move(from: from, before: before)
        }
        Text("after").frame(width: 200, height: 40).id("after")
    }
}"##;

fn order(page: &Page) -> String {
    let rows = page.get("rows");
    let ids: Vec<String> =
        rows.as_list().unwrap().iter().map(|r| r.as_record().unwrap().get("id").unwrap().text()).collect();
    ids.join(" ")
}

fn ran(page: &Page) -> String {
    page.get("ran").text()
}

#[test]
fn a_row_lifts_after_the_drag_distance_and_lands_in_the_slot_its_centre_reached() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-1");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 2.0));
    assert!(!is_lifted(&page, "row-1"), "not past the drag distance");
    page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
    assert!(is_lifted(&page, "row-1"));
    assert!(!is_lifted(&page, "row-2"));
    assert!(page.look("row-1").style.as_deref().and_then(|s| s.shadow.as_deref()).is_some());
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    page.send(UP, LEFT, (at.0, at.1 + 50.0));
    assert_eq!(ran(&page), "[[0, 1]]");
    assert_eq!(order(&page), "2 1 3 4 5");
    assert_eq!(page.int("taps"), 0, "the press doesn't tap");
    assert!(!is_lifted(&page, "row-1"));
    page.wait(1.0);
    assert!(page.look("row-1").style.as_deref().and_then(|s| s.shadow.as_deref()).is_none());
}

#[test]
fn a_row_that_the_mouse_lifts_with_a_jump_glides_to_it() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-1");
    let id = page.entry("row-1").1;
    let top = |page: &mut Page| page.view.corners(id, page.now).unwrap()[0].1;
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    let lifted = top(&mut page);
    page.wait(1.0);
    let rested = top(&mut page);
    assert!((rested - lifted - 50.0).abs() < 1.0, "from {lifted} to {rested}");
}

#[test]
fn a_row_dragged_up_passes_each_middle_it_crosses() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-4");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 - 30.0));
    page.send(MOVE, LEFT, (at.0, at.1 - 110.0));
    page.send(UP, LEFT, (at.0, at.1 - 110.0));
    assert_eq!(ran(&page), "[[3, 1]]");
    assert_eq!(order(&page), "1 4 2 3 5");
}

#[test]
fn a_row_doesnt_pass_a_row_that_cant_move() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-3");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 400.0));
    page.send(UP, LEFT, (at.0, at.1 + 400.0));
    assert_eq!(ran(&page), "[[2, 3]]");
    assert_eq!(order(&page), "1 2 4 3 5");
}

#[test]
fn a_row_chosen_by_an_if_lifts_and_moves() {
    let mut page = Page::open(
        r#"component Page {
    state rows = [1, 2, 3, 4]
    state ran: [[int]] = []

    VStack(alignment: .center) {
        for r in rows {
            if r % 2 == 0 {
                Text("even \(r)").frame(width: 200, height: 40).id("row-\(r)")
            } else {
                Text("odd \(r)").frame(width: 200, height: 40).id("row-\(r)")
            }
        }.onMove { e =>
            let from = rows.findIndex(item => item == e.key)
            let next = rows.findIndex(item => item == e.before)
            let to = next < 0 ? rows.count() - 1 : next > from ? next - 1 : next
            ran.append([from, to])
            rows.move(
                from: rows.findIndex(item => item == e.key),
                before: e.before == nil ? rows.count() : rows.findIndex(item => item == e.before)
            )
        }
    }.justify(.center)
}"#,
    );
    let at = page.center("row-2");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
    assert!(page.look("row-2").style.as_deref().and_then(|s| s.shadow.as_deref()).is_some());
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    page.send(UP, LEFT, (at.0, at.1 + 50.0));
    assert_eq!(page.get("ran").text(), "[[1, 2]]");
}

#[test]
fn a_row_that_cant_move_doesnt_lift() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-5");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 - 100.0));
    assert!(!is_lifted(&page, "row-5"));
    page.send(UP, LEFT, (at.0, at.1 - 100.0));
    assert_eq!(ran(&page), "[]");
}

#[test]
fn a_press_that_an_element_of_the_app_takes_lifts_no_row() {
    for taken in [false, true] {
        let mut page = Page::open(REORDER);
        let (x, y) = page.center("row-1");
        for (action, y) in [(DOWN, y), (MOVE, y + 10.0), (MOVE, y + 60.0), (UP, y + 60.0)] {
            page.now += 0.01;
            let taken = taken && action == DOWN;
            let p = Pointer {
                action,
                kind: MOUSE,
                button: LEFT,
                clicks: 1,
                x,
                y,
                taken,
                time: page.now,
                ..Pointer::default()
            };
            page.view.pointer(&p);
            page.update();
        }
        assert_eq!(ran(&page), if taken { "[]" } else { "[[0, 1]]" }, "taken: {taken}");
        assert_eq!(page.int("taps"), 0);
    }
}

#[test]
fn rows_that_go_away_while_one_is_held_come_back_unlifted() {
    let source =
        REORDER.replacen("VStack(spacing: 0) {", "state shown = true\nVStack(spacing: 0) {\n    if shown {", 1);
    let mut page = Page::open(&source.replacen("    Text(\"after\")", "    }\n    Text(\"after\")", 1));
    let at = page.center("row-1");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    assert!(is_lifted(&page, "row-1"));
    let slot = page.view.slot("shown").unwrap();
    page.view.set(slot, Value::Bool(false));
    page.view.update(page.now);
    page.send(UP, LEFT, (at.0, at.1 + 50.0));
    assert_eq!(ran(&page), "[]");
    page.wait(1.0);
    page.view.set(slot, Value::Bool(true));
    page.update();
    assert!(!is_lifted(&page, "row-1"));
    page.wait(1.0);
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    page.give("shown", Value::Bool(false), false);
    page.send(UP, LEFT, (at.0, at.1 + 50.0));
    assert_eq!(ran(&page), "[]", "hidden since the last update");
}

fn numbered(ids: &[i64]) -> Value {
    let row = |&id: &i64| Value::Record(Record::from_pairs([(Rc::from("id"), Value::Int(id))]));
    Value::list(ids.iter().map(row).collect())
}

const THROUGH: [(&str, &str); 5] = [
    ("", "rows"),
    ("let shown = rows", "shown"),
    ("let shown = rows.filter(r => r.id > 0)", "shown"),
    ("for g in [Group(id: 1, rows: rows)] key g.id", "g.rows"),
    (
        "for g in rows.count() > 5 ? [Group(id: 2, rows: []), Group(id: 1, rows: rows)] : [Group(id: 1, rows: rows)] key g.id",
        "g.rows",
    ),
];

#[test]
fn rows_added_since_the_last_update_count_wherever_the_list_comes_from() {
    for (before, list) in THROUGH {
        let (open, close) = if before.starts_with("for") { ("{", "}") } else { ("", "") };
        let source = format!(
            r#"type Row {{ id: int }}
type Group {{ id: int, rows: [Row] }}

component Page {{
    state rows = [Row(id: 1), Row(id: 2), Row(id: 3), Row(id: 4), Row(id: 5)]
    state ran: [[int]] = []
    func place(id: int?) -> int = id == nil ? rows.count() : rows.findIndex(row => row.id == id)

    VStack(spacing: 0) {{
        {before} {open}
            for r in {list} key r.id {{
                Text("row \(r.id)").frame(width: 200, height: 40).id("row-\(r.id)")
            }}.onMove {{ e =>
                let from = place(e.key)
                let before = place(e.before)
                ran.append([from, before > from ? before - 1 : before, e.key])
                rows.move(from: from, before: before)
            }}
        {close}
    }}
}}"#
        );
        for updated in [true, false] {
            let more = numbered(&[9, 1, 2, 3, 4, 5]);
            let mut page = Page::open(&source);
            let at = page.center("row-2");
            page.send(DOWN, LEFT, at);
            page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
            page.give("rows", more.clone(), updated);
            page.send(UP, LEFT, (at.0, at.1 + 50.0));
            assert_eq!(
                (&*ran(&page), &*order(&page)),
                ("[[2, 3, 2]]", "9 1 3 2 4 5"),
                "{list}, at the drop, {updated}"
            );

            let mut page = Page::open(&source);
            page.send(DOWN, LEFT, at);
            page.give("rows", more.clone(), updated);
            for y in [10.0, 50.0] {
                page.send_ahead(MOVE, LEFT, (at.0, at.1 + y));
            }
            page.send(UP, LEFT, (at.0, at.1 + 50.0));
            assert_eq!(
                (&*ran(&page), &*order(&page)),
                ("[[2, 3, 2]]", "9 1 3 2 4 5"),
                "{list}, at the lift, {updated}"
            );

            let mut page = Page::open(&source);
            page.give("rows", more, updated);
            assert_eq!(page.view.move_row("row-2", 4), Ok(()));
            page.update();
            assert_eq!((&*ran(&page), &*order(&page)), ("[[2, 4, 2]]", "9 1 3 4 2 5"), "{list}, moved, {updated}");
        }
    }
}

#[test]
fn a_row_that_the_page_fixes_pushes_the_slot_back() {
    for (before, locked) in [("", "locked"), ("let closed = locked", "closed")] {
        let source = REORDER
            .replacen(
                "VStack(spacing: 0) {",
                &format!("state locked = 0\n    VStack(spacing: 0) {{\n        {before}"),
                1,
            )
            .replacen(".movable(r.id != 5)", &format!(".movable(r.id != {locked})"), 1);
        for updated in [true, false] {
            for (row, by, fixed, slot, ran_with) in [
                ("row-1", 130.0, 2, 0, "[]"),
                ("row-1", 130.0, 3, 1, "[[0, 1]]"),
                ("row-1", 130.0, 5, 3, "[[0, 3]]"),
                ("row-1", 130.0, 1, 0, "[]"),
                ("row-5", -130.0, 3, 3, "[[4, 3]]"),
                ("row-5", -130.0, 5, 4, "[]"),
            ] {
                let mut page = Page::open(&source);
                let at = page.center(row);
                let to = (at.0, at.1 + by);
                page.send(DOWN, LEFT, at);
                page.send(MOVE, LEFT, to);
                page.give("locked", Value::Int(fixed), updated);
                if updated {
                    assert_eq!(page.view.items().order().map(|o| o.to), Some(slot), "{row}, {fixed} fixed by {locked}");
                    page.send(MOVE, LEFT, (to.0 + 1.0, to.1));
                    assert_eq!(page.view.items().order().map(|o| o.to), Some(slot), "{row}, {fixed} fixed by {locked}");
                }
                page.send(UP, LEFT, to);
                assert_eq!(ran(&page), ran_with, "{row}, {fixed} fixed by {locked}, updated {updated}");
            }
        }
        let mut page = Page::open(&source);
        let at = page.center("row-1");
        page.send(DOWN, LEFT, at);
        page.send(MOVE, LEFT, (at.0, at.1 + 130.0));
        page.give("locked", Value::Int(3), true);
        page.give("locked", Value::Int(0), true);
        page.send(UP, LEFT, (at.0, at.1 + 130.0));
        assert_eq!(ran(&page), "[[0, 3]]", "free again before the drop");
    }
}

#[test]
fn a_disabled_list_lifts_no_row() {
    let source =
        with_root(&REORDER.replacen("state taps = 0", "state taps = 0\nstate off = true", 1), ".disabled(off)");
    let mut page = Page::open(&source);
    let at = page.center("row-1");
    let drag = |page: &mut Page| {
        page.send(DOWN, LEFT, at);
        page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
        page.send(UP, LEFT, (at.0, at.1 + 50.0));
    };
    drag(&mut page);
    assert_eq!(ran(&page), "[]");
    page.give("off", Value::Bool(false), true);
    drag(&mut page);
    assert_eq!(ran(&page), "[[0, 1]]");
    let mut page = Page::open(&REORDER.replacen(".onTap", ".disabled(true).onTap", 1));
    drag(&mut page);
    assert_eq!((&*ran(&page), page.int("taps")), ("[[0, 1]]", 0), "movable(false) keeps a row in place, not disabled");
}

#[test]
fn rows_that_draw_nothing_are_passed_with_the_row_beyond_them() {
    for (open, close) in [("VStack(spacing: 0) {", "}"), ("List(spacing: 0) {", "}")] {
        for (empty, row, by, ran_with) in [
            ("r.id == 2", "row-1", &[30.0][..], "[]"),
            ("r.id == 2", "row-1", &[50.0], "[[0, 2]]"),
            ("r.id == 2", "row-1", &[100.0], "[[0, 3]]"),
            ("r.id == 2", "row-1", &[100.0, 0.0], "[]"),
            ("r.id == 2", "row-3", &[-50.0], "[[2, 0]]"),
            ("r.id == 2", "row-3", &[-50.0, 0.0], "[]"),
            ("r.id == 2 || r.id == 3", "row-5", &[-90.0], "[[4, 0]]"),
            ("r.id == 5", "row-1", &[400.0], "[[0, 3]]"),
            ("r.id == 1", "row-5", &[-400.0], "[[4, 1]]"),
        ] {
            let mut page = Page::open(&in_page(&format!(
                r#"    state rows = [Row(id: 1), Row(id: 2), Row(id: 3), Row(id: 4), Row(id: 5)]
    state ran: [[int]] = []

    {open}
        for r in rows key r.id {{
            if !({empty}) {{ Text("row \(r.id)").frame(width: 200, height: 40).id("row-\(r.id)") }}
            if r.id < 0 {{ Text("never") }}
        }}.onMove {{ e =>
            let from = rows.findIndex(row => row.id == e.key)
            let before = e.before == nil ? rows.count() : rows.findIndex(row => row.id == e.before)
            ran.append([from, before > from ? before - 1 : before])
        }}
    {close}"#
            )));
            let at = page.center(row);
            page.send(DOWN, LEFT, at);
            for by in by {
                page.send(MOVE, LEFT, (at.0, at.1 + by));
            }
            page.send(UP, LEFT, (at.0, at.1 + by[by.len() - 1]));
            assert_eq!(ran(&page), ran_with, "{row} by {by:?} in {open}, empty where {empty}");
        }
    }
}

#[test]
fn rows_directly_in_a_scroll_view_glide_and_reach_every_place() {
    let source = GLIDING.replacen("        VStack(spacing: 0) {\n", "", 1).replacen(
        "            }\n        }\n    }.id",
        "            }\n    }.id",
        1,
    );
    let (mut page, list, from) = lifted_over(&source, 0.0, "row-2");
    page.send(MOVE, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(speeds(&mut page, list), [375], "unscrolled");
    page.send(UP, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(ran(&page), "[[2, 13]]");
    let (mut page, _, from) = lifted_over(&source, 4_000.0, "row-102");
    page.send(MOVE, LEFT, (from.0, from.1 + 200.0));
    page.send(UP, LEFT, (from.0, from.1 + 200.0));
    assert_eq!(ran(&page), "[[102, 107]]", "scrolled");
}

#[test]
fn a_press_on_a_row_that_cant_move_is_not_used() {
    let mut page = Page::open(&REORDER.replace(".onTap { taps = taps + 1 }", ""));
    for (row, used) in [("row-4", USED), ("row-5", 0)] {
        let at = page.center(row);
        assert_eq!(page.send(DOWN, LEFT, at).flags & USED, used, "{row}");
        page.send(UP, LEFT, at);
    }
}

#[test]
fn a_row_fixed_behind_a_let_neither_lifts_nor_is_passed() {
    let source = REORDER.replacen("Text(\"row", "let last = r.id == 5\n            Text(\"row", 1);
    let mut page = Page::open(&source.replacen(".movable(r.id != 5)", ".movable(!last)", 1));
    let at = page.center("row-5");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 - 100.0));
    page.send(UP, LEFT, (at.0, at.1 - 100.0));
    assert_eq!(ran(&page), "[]");
    let at = page.center("row-3");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 400.0));
    page.send(UP, LEFT, (at.0, at.1 + 400.0));
    assert_eq!(ran(&page), "[[2, 3]]");
}

#[test]
fn a_held_row_stays_under_the_pointer_when_its_list_moves() {
    let around = "state above = 0\nVStack(spacing: 0) {\n    Rectangle().frame(width: 200, height: above)\n    VStack(spacing: 0) {";
    let mut page =
        Page::open(&with_root(&REORDER.replacen("VStack(spacing: 0) {", around, 1), "\n    }.justify(.center)"));
    let at = page.center("row-4");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
    let held = |page: &mut Page| {
        let (row, top) = (page.entry("row-4").0, page.center("row-1").1 - 20.0);
        (top, top + page.view.layout().unwrap().lift(row).unwrap().y)
    };
    let (top, place) = held(&mut page);
    let slot = page.view.slot("above").unwrap();
    page.view.set(slot, Value::Int(160));
    page.update();
    page.wait(1.0);
    assert_eq!(held(&mut page), (top + 80.0, place));
    page.send(UP, LEFT, (at.0, at.1 + 10.0));
    assert_eq!(ran(&page), "[[3, 2]]");
}

#[test]
fn a_drop_where_it_started_runs_nothing() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-2");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 15.0));
    page.send(MOVE, LEFT, (at.0, at.1 + 2.0));
    page.send(UP, LEFT, (at.0, at.1 + 2.0));
    assert_eq!(ran(&page), "[]");
    assert_eq!(page.int("taps"), 0);
    assert!(!is_lifted(&page, "row-2"));
}

#[test]
fn a_drop_outside_the_list_lands_in_the_slot_it_reached() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-1");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0 + 500.0, at.1 + 1000.0));
    page.send(UP, LEFT, (at.0 + 500.0, at.1 + 1000.0));
    assert_eq!(ran(&page), "[[0, 3]]");
    assert_eq!(order(&page), "2 3 4 1 5");
}

#[test]
fn escape_cancels_a_drag_and_the_row_goes_back() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-1");
    let home = page.view.layout().unwrap().exact_frame(page.entry("row-1").0);
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 90.0));
    assert_ne!(page.view.layout().unwrap().exact_frame(page.entry("row-1").0), home);
    let key = loom_page::keys::Key { name: "escape", modifiers: 0, field: 0, down: true, repeats: false, sends: false };
    assert_eq!(page.view.key(&key), Ok(loom_page::keys::Taken::Used));
    page.update();
    assert!(!is_lifted(&page, "row-1"));
    page.send(MOVE, LEFT, (at.0, at.1 + 120.0));
    page.send(UP, LEFT, (at.0, at.1 + 120.0));
    assert_eq!(ran(&page), "[]");
    assert_eq!(order(&page), "1 2 3 4 5");
    assert_eq!(page.int("taps"), 0);
    page.wait(1.0);
    assert_eq!(page.view.layout().unwrap().exact_frame(page.entry("row-1").0), home);
}

#[test]
fn a_cancelled_pointer_cancels_a_drag() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-1");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 90.0));
    page.send(CANCEL, LEFT, (at.0, at.1 + 90.0));
    assert!(!is_lifted(&page, "row-1"));
    assert_eq!(ran(&page), "[]");
}

#[test]
fn another_pointers_press_cancels_a_drag() {
    let mut page = Page::open(REORDER);
    let (at, another) = (page.center("row-1"), page.center("row-4"));
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 90.0));
    page.now += 0.01;
    let other =
        Pointer { action: DOWN, kind: TOUCH, id: 7, x: another.0, y: another.1, time: page.now, ..Pointer::default() };
    page.view.pointer(&other);
    page.update();
    assert!(!is_lifted(&page, "row-1"));
    page.send(UP, LEFT, (at.0, at.1 + 90.0));
    assert_eq!(ran(&page), "[]");
}

#[test]
fn a_press_that_has_run_its_long_press_lifts_no_row() {
    let mut page = Page::open(
        r#"component Page(rows: [int] = [1, 2, 3]) {
    state ran: [[int]] = []
    state held = 0

    VStack(alignment: .center) {
        for r in rows {
            Text("row \(r)")
                .frame(width: 100, height: 40)
                .id("row-\(r)")
                .onLongPress { held = held + 1 }
        }.onMove { e =>
            let from = rows.findIndex(item => item == e.key)
            let next = rows.findIndex(item => item == e.before)
            let to = next < 0 ? rows.count() - 1 : next > from ? next - 1 : next
            ran.append([from, to])
        }
    }.justify(.center)
}"#,
    );
    let at = page.center("row-1");
    for (waits, held, moved) in [(0.4, 1, "[]"), (0.2, 1, "[[0, 1]]")] {
        page.send(DOWN, LEFT, at);
        page.wait(waits);
        page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
        page.wait(0.5);
        page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
        assert_eq!(page.view.items().order().is_some(), waits < 0.35, "moved after {waits} s");
        page.send(UP, LEFT, (at.0, at.1 + 50.0));
        assert_eq!((page.int("held"), ran(&page).as_str()), (held, moved), "moved after {waits} s");
    }
}

#[test]
fn a_drag_inside_a_row_wins_over_lifting_it() {
    let mut page = Page::open(
        r#"component Page(rows: [int] = [1, 2, 3]) {
    state ran: [[int]] = []
    state dragged = 0

    VStack(alignment: .center) {
        for r in rows {
            HStack(spacing: 8) {
                Rectangle()
                    .frame(width: 40, height: 40)
                    .id("knob-\(r)")
                    .onDrag { dragged = dragged + 1 }
                Text("row \(r)").frame(width: 100, height: 40).id("row-\(r)")
            }
        }.onMove { e =>
            let from = rows.findIndex(item => item == e.key)
            let next = rows.findIndex(item => item == e.before)
            let to = next < 0 ? rows.count() - 1 : next > from ? next - 1 : next
            ran.append([from, to])
        }
    }.justify(.center)
}"#,
    );
    let at = page.center("knob-1");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    page.send(UP, LEFT, (at.0, at.1 + 50.0));
    assert_eq!(ran(&page), "[]");
    assert!(page.int("dragged") > 0);
    let at = page.center("row-1");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    page.send(UP, LEFT, (at.0, at.1 + 50.0));
    assert_eq!(ran(&page), "[[0, 1]]");
}

#[test]
fn a_row_dragged_in_a_long_scrolled_list_lands_where_its_centre_reached() {
    let mut page = Page::open(
        r#"component Page {
    state rows = range(1000)
    state ran: [[int]] = []

    ScrollView {
        VStack(alignment: .center) {
            for r in rows {
                Text("row \(r)").frame(width: 200, height: 40).id("row-\(r)")
            }.onMove { e =>
                let from = rows.findIndex(item => item == e.key)
                let next = rows.findIndex(item => item == e.before)
                let to = next < 0 ? rows.count() - 1 : next > from ? next - 1 : next
                ran.append([from, to])
                rows.move(
                    from: rows.findIndex(item => item == e.key),
                    before: e.before == nil
                        ? rows.count()
                        : rows.findIndex(item => item == e.before)
                )
            }
        }
    }.id("scroll")
}"#,
    );
    let scroll = page.entry("scroll").1;
    page.view.scrolled(scroll, 400.0, 400.0);
    page.update();
    let at = page.center("row-12");
    page.send(DOWN, LEFT, at);
    for k in 1..=10 {
        page.send(MOVE, LEFT, (at.0, at.1 + 10.0 * f64::from(k)));
    }
    let (item, _) = page.entry("row-12");
    let lift = page.view.layout().unwrap().lift(item).expect("lifted");
    assert_eq!((lift.scroll, lift.y), (scroll, at.1 + 100.0 - 20.0));
    page.view.scrolled(scroll, 440.0, 440.0);
    page.update();
    let lift = page.view.layout().unwrap().lift(item).expect("still lifted");
    assert_eq!(lift.y, at.1 + 100.0 - 20.0, "stays under the pointer while the list scrolls");
    page.send(UP, LEFT, (at.0, at.1 + 100.0));
    assert_eq!(ran(&page), "[[12, 15]]");
    assert!(page.view.layout().unwrap().lift(item).is_none());
    let rows = page.get("rows");
    let first: Vec<String> = rows.as_list().unwrap()[10..16].iter().map(Value::text).collect();
    assert_eq!(first.join(" "), "10 11 13 14 15 12");
}

fn playing(page: &Page, name: &str) -> Vec<u32> {
    let mut properties: Vec<u32> = page.view.animations().runs(page.entry(name).0).iter().map(|r| r.property).collect();
    properties.sort_unstable();
    properties
}

#[test]
fn a_lifted_row_follows_the_pointer_while_the_rest_slide_and_it_lands_in_its_slot() {
    use loom_page::motion::{FRAME, SHADOW};
    let mut page = Page::open(REORDER);
    let at = page.center("row-1");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
    assert!(playing(&page, "row-1").contains(&SHADOW), "the shadow fades in");
    assert!(!playing(&page, "row-1").contains(&FRAME));
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    assert!(!playing(&page, "row-1").contains(&FRAME), "the lifted row doesn't slide to its slot");
    assert!(playing(&page, "row-2").contains(&FRAME), "the row it passed slides");
    let (item, _) = page.entry("row-1");
    let drawn = page.view.layout().unwrap().lift(item).unwrap();
    page.send(UP, LEFT, (at.0, at.1 + 50.0));
    let runs = page.view.animations().runs(item);
    let landing = runs.iter().find(|r| r.property == FRAME).expect("it lands");
    let slot = page.view.layout().unwrap().exact_frame(item);
    assert_eq!(landing.keys().0[1], drawn.y - slot.y, "from where it was drawn");
    assert!(playing(&page, "row-1").contains(&SHADOW), "the shadow fades out");
    page.wait(1.0);
    assert!(playing(&page, "row-1").is_empty());
}

#[test]
fn with_less_motion_a_lifted_row_lands_at_once_and_its_shadow_still_shows() {
    use loom_page::motion::{FRAME, SHADOW};
    let mut page = Page::open(REORDER);
    page.view.set_theme(Theme { less_motion: true, ..test_theme() });
    page.update();
    let at = page.center("row-1");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    assert!(page.look("row-1").style.as_deref().and_then(|s| s.shadow.as_deref()).is_some());
    assert!(!playing(&page, "row-2").contains(&FRAME));
    page.send(UP, LEFT, (at.0, at.1 + 50.0));
    assert!(!playing(&page, "row-1").contains(&FRAME));
    assert!(playing(&page, "row-1").contains(&SHADOW), "{:?}", playing(&page, "row-1"));
}

const TINTED: &str = r##"component Page {
    state rows = range(4)
    func place(key: int?) -> int = key == nil ? rows.count() : rows.findIndex(row => row == key)

    VStack(spacing: 0) {
        VStack(spacing: 0) {
            for r in rows {
                HStack { Text("row \(r)") }.frame(width: 200, height: 40).id("row-\(r)")
                    .background([.clear, #ffffff80, #336699, #ffffff80][r])
                    .border(#00000080, r == 3 ? 2 : 0, background: .inner)
            }.onMove { e => rows.move(from: place(e.key), before: place(e.before)) }
        }.background(#ffffff80).cornerRadius(6).clip()
    }
}"##;

fn style(page: &Page, name: &str) -> loom_page::drawing::Style {
    page.look(name).style.as_deref().cloned().unwrap_or_default()
}

fn drag(page: &mut Page, name: &str) -> (f64, f64) {
    let at = page.center(name);
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
    at
}

#[test]
fn a_lifted_row_is_solid_in_the_colors_behind_it_until_it_has_landed() {
    use loom_page::motion::{BACKGROUND, BORDER_COLOR, SHADOW};
    for (row, held, border) in [
        ("row-0", 0xff90_9090, None),
        ("row-1", 0xffc8_c8c8, None),
        ("row-2", 0xff33_6699, None),
        ("row-3", 0xffc8_c8c8, Some(0xff48_4848)),
    ] {
        let mut page = Page::open(TINTED);
        let mut theme = test_theme();
        theme.colors.insert("background".into(), 0xff20_2020);
        page.view.set_theme(theme);
        page.update();
        let rest = style(&page, row);
        let at = drag(&mut page, row);
        let lifted = style(&page, row);
        assert_eq!(lifted.background, held, "{row}: {:08x}", lifted.background);
        if let Some(border) = border {
            let color = lifted.border.as_ref().unwrap().color;
            assert_eq!(color, border, "{row}: {color:08x}");
        }
        let is_colored = |page: &Page| playing(page, row).iter().any(|p| [BACKGROUND, BORDER_COLOR].contains(p));
        assert!(!is_colored(&page), "{row}: the colors don't animate");
        page.wait(1.0);
        page.send(UP, LEFT, (at.0, at.1 + 10.0));
        let landing = style(&page, row);
        assert_eq!((landing.background, landing.shadow), (held, None), "{row}");
        assert!(playing(&page, row).contains(&SHADOW) && !is_colored(&page), "{row}");
        let due = page.view.next();
        assert!((due - page.now - 0.25).abs() < 1e-9, "{row}: {}", due - page.now);
        page.wait(0.25);
        assert_eq!(style(&page, row), rest, "{row}");
        assert!(playing(&page, row).is_empty(), "{row}");
        assert_eq!(page.view.next(), f64::INFINITY, "{row}");
    }
}

#[test]
fn a_lifted_row_lies_on_the_average_of_a_gradient_around_its_list() {
    for (row, around, behind, held) in [
        (".background(#ffffff0d)", ".background(.linear([#102040, #305080]))", Some(0xfff3_f3f3), 0xff2b_4268),
        (".background(#ffffff0d)", ".background(.linear([#102040, #305080]))", None, 0xff2b_4268),
        ("", ".background(.linear([#ff000080, #00000000])) }.background(#204060)", None, 0xff58_3048),
        ("", ".background(.linear([#ff000000, #00000000])) }.background(#204060)", None, 0xff20_4060),
        ("", ".background(.linear([#ff000080, #00000000]))", None, 0x40ff_0000),
        ("", ".background(.linear([#00000008, #00000000]))", Some(0xb3ff_ffff), 0xb3ff_ffff),
    ] {
        let open = if around.contains(" }") { "VStack {" } else { "" };
        let mut page = Page::open(&in_page(&format!(
            r##"state moved: [int] = []
{open} VStack(spacing: 0) {{
    for r in range(4) {{
        HStack {{ Text("row \(r)") }}.frame(width: 200, height: 40).id("row-\(r)"){row}
    }}.onMove {{ e => moved.append(e.key) }}
}}{around}"##
        )));
        let mut theme = test_theme();
        theme.colors.extend(behind.map(|color| ("background".into(), color)));
        page.view.set_theme(theme);
        page.update();
        drag(&mut page, "row-1");
        let background = style(&page, "row-1").background;
        assert_eq!(background, held, "{row:?} in {around}: {background:08x}");
    }
}

#[test]
fn a_lifted_row_keeps_its_translucent_colors_when_the_app_gives_none_for_behind_the_page() {
    use loom_page::motion::BACKGROUND;
    let mut page = Page::open(TINTED);
    let at = drag(&mut page, "row-1");
    assert_eq!(style(&page, "row-1").background, 0x80ff_ffff);
    page.send(UP, LEFT, (at.0, at.1 + 10.0));
    page.wait(1.0);
    let at = drag(&mut page, "row-0");
    assert_eq!(style(&page, "row-0").background, 0x80ff_ffff, "the nearest one around the list");
    assert!(playing(&page, "row-0").contains(&BACKGROUND));
    page.send(UP, LEFT, (at.0, at.1 + 10.0));
    assert_eq!(style(&page, "row-0").background, 0);
}

#[test]
fn a_row_lifted_while_it_or_another_lands_is_solid() {
    let mut page = Page::open(TINTED);
    let mut theme = test_theme();
    theme.colors.insert("background".into(), 0xff20_2020);
    page.view.set_theme(theme);
    page.update();
    for next in ["row-1", "row-0"] {
        let at = drag(&mut page, "row-1");
        page.send(UP, LEFT, (at.0, at.1 + 10.0));
        page.wait(0.1);
        let at = drag(&mut page, next);
        let lifted = style(&page, next);
        assert!(lifted.background >> 24 == 255 && lifted.shadow.is_some(), "{next}: {:08x}", lifted.background);
        assert_eq!(style(&page, "row-1").background >> 24 == 255, next == "row-1", "after {next}");
        page.wait(1.0);
        assert!(style(&page, next).shadow.is_some(), "{next} is still held");
        page.send(UP, LEFT, (at.0, at.1 + 10.0));
        page.wait(1.0);
        assert_eq!(style(&page, "row-0").background, 0);
        assert_eq!(style(&page, "row-1").background, 0x80ff_ffff);
    }
}

#[test]
fn a_held_and_a_landing_row_follow_the_colors_behind_them() {
    let mut page = Page::open(TINTED);
    let paint = |page: &mut Page, color: u32| {
        let mut theme = test_theme();
        theme.colors.insert("background".into(), color);
        page.view.set_theme(theme);
        page.update();
        style(page, "row-1").background
    };
    let at = drag(&mut page, "row-1");
    assert_eq!(paint(&mut page, 0xff20_2020), 0xffc8_c8c8);
    assert_eq!(paint(&mut page, 0xffff_ffff), 0xffff_ffff);
    page.send(UP, LEFT, (at.0, at.1 + 10.0));
    page.wait(0.1);
    assert_eq!(paint(&mut page, 0xff20_2020), 0xffc8_c8c8);
    page.wait(0.15);
    assert_eq!(style(&page, "row-1").background, 0x80ff_ffff);
}

#[test]
fn with_less_motion_a_dropped_row_gets_its_own_colors_back_at_once() {
    let mut page = Page::open(TINTED);
    let mut theme = Theme { less_motion: true, ..test_theme() };
    theme.colors.insert("background".into(), 0xff20_2020);
    page.view.set_theme(theme);
    page.update();
    let at = drag(&mut page, "row-1");
    assert_eq!(style(&page, "row-1").background, 0xffc8_c8c8);
    page.send(UP, LEFT, (at.0, at.1 + 10.0));
    assert_eq!(style(&page, "row-1").background, 0x80ff_ffff);
}

fn landing(page: &Page) -> Vec<String> {
    let drawing = page.view.drawing().unwrap();
    let looks = drawing.entries().iter().map(|e| drawing.look(e));
    looks.filter(|l| l.flags & IS_LANDING != 0).map(|l| l.name.to_string()).collect()
}

#[test]
fn a_dropped_row_is_marked_until_it_has_landed() {
    let several = REORDER.replace(
        "        }.onMove { e =>\n            let from",
        "        Divider().id(\"line-\\(r.id)\")\n        HStack { Text(\"more\").id(\"inner-\\(r.id)\") }.frame(height: 20).id(\"more-\\(r.id)\")\n        }.onMove { e =>\n            let from",
    );
    for (source, marked) in [(REORDER, vec!["row-1"]), (&several, vec!["row-1", "line-1", "more-1"])] {
        for ends in ["dropped", "escape", "cancelled"] {
            let mut page = Page::open(source);
            let at = page.center("row-1");
            page.send(DOWN, LEFT, at);
            page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
            page.send(MOVE, LEFT, (at.0, at.1 + 90.0));
            page.wait(1.0);
            assert!(landing(&page).is_empty(), "{ends}: still held");
            match ends {
                "dropped" => drop(page.send(UP, LEFT, (at.0, at.1 + 90.0))),
                "escape" => page.escape(),
                _ => drop(page.send(CANCEL, LEFT, (at.0, at.1 + 90.0))),
            };
            page.update();
            assert_eq!(landing(&page), marked, "{ends}");
            page.wait(0.2);
            assert_eq!(landing(&page), marked, "{ends}: on its way");
            assert!((page.view.next() - page.now - 0.05).abs() < 1e-9, "{ends}");
            page.wait(0.05);
            assert!(landing(&page).is_empty(), "{ends}: it is there");
            assert_eq!(page.view.next(), f64::INFINITY, "{ends}");
        }
    }
}

#[test]
fn with_less_motion_a_dropped_row_is_not_marked() {
    let mut page = Page::open(REORDER);
    page.view.set_theme(Theme { less_motion: true, ..test_theme() });
    page.update();
    let at = drag(&mut page, "row-1");
    page.send(UP, LEFT, (at.0, at.1 + 10.0));
    assert!(landing(&page).is_empty());
}

#[test]
fn a_row_lifted_while_another_lands_leaves_only_itself_on_top() {
    let mut page = Page::open(REORDER);
    let at = drag(&mut page, "row-1");
    page.send(UP, LEFT, (at.0, at.1 + 10.0));
    assert_eq!(landing(&page), ["row-1"]);
    page.wait(0.1);
    let at = drag(&mut page, "row-3");
    assert!(landing(&page).is_empty());
    page.send(UP, LEFT, (at.0, at.1 + 10.0));
    assert_eq!(landing(&page), ["row-3"]);
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}

struct Rows {
    source: String,
    colors: [&'static str; 3],
    behind: Option<u32>,
}

const COLORS: [&str; 5] = ["", "#ffffff80", "#336699", "#20c04040", "#10101008"];

impl Rows {
    fn random(random: &mut Random) -> Rows {
        let mut some = |of: usize, text: &'static str| if random.below(of) == 0 { text } else { "" };
        let border = some(3, ".border(#00000080, 2, background: .inner)");
        let rounded = some(3, ".cornerRadius(5).clip()");
        let line = some(3, "Divider()");
        let more = some(3, "Text(\"more\").frame(height: 20).id(\"more-\\(r)\").background(row ?? .clear)");
        let clips = some(2, ".cornerRadius(8).clip()");
        let head = some(3, "Text(\"head\").frame(width: 200, height: 20).id(\"head\").sticky()");
        let behind = [some(5, ".glass"), "row ?? .clear"].into_iter().find(|b| !b.is_empty()).unwrap();
        let shade = some(4, ".background(.linear([#ff800080, #10204000]))");
        let sky = some(4, ".background(.linear([#102040, #305080]))");
        let lists = [("VStack(spacing: 0) {", "}"), ("ScrollView { VStack(spacing: 0) {", "} }.frame(height: 160)")];
        let (list, end) = [lists[0], lists[1], ("List {", "}.frame(height: 160)")][random.below(3)];
        let source = String::from("extern color glass\n\n")
            + &in_page(&format!(
                r##"
state rows = [1, 2, 3, 4, 5]
state outer: color? = nil
state inner: color? = nil
state row: color? = nil
state words = "row"
VStack {{ VStack {{
    VStack {{ VStack {{
        {list}
        {head}
        for r in rows {{
            HStack {{ Text("\(words) \(r)") }}.frame(width: 200, height: 40).id("row-\(r)").background({behind}){border}{rounded}
            {line}
            {more}
        }}.onMove {{ e =>
            let before = e.before == nil ? rows.count() : rows.findIndex(r => r == e.before)
            rows.move(from: rows.findIndex(r => r == e.key), before: before)
        }}
        {end}
    }}{shade} }}.background(inner ?? .clear){clips}
}}{sky} }}.background(outer ?? .clear)"##
            ));
        let mut rows = Rows { source, colors: [""; 3], behind: None };
        for _ in 0..4 {
            rows.change(random);
        }
        rows
    }

    fn change(&mut self, random: &mut Random) {
        match random.below(4) {
            3 => self.behind = [None, Some(0xff20_2020), Some(0xfff3_f3f3)][random.below(3)],
            k => self.colors[k] = COLORS[random.below(COLORS.len())],
        }
    }

    fn set(&self, page: &mut Page) {
        for (name, to) in ["outer", "inner", "row"].into_iter().zip(self.colors) {
            page.view.set(page.view.slot(name).unwrap(), Value::string(to));
        }
        let mut theme = test_theme();
        theme.colors.insert("glass".into(), 0x4080_ff80);
        theme.colors.extend(self.behind.map(|color| ("background".into(), color)));
        page.view.set_theme(theme);
        page.update();
    }

    fn open(&self) -> Page {
        let mut page = Page::open(&self.source);
        self.set(&mut page);
        page
    }
}

type Drawn = (String, u32, Option<Box<loom_page::drawing::Style>>, Option<loom_page::layout::Lift>);

fn drawn(page: &Page) -> Vec<Drawn> {
    let (drawing, layout) = (page.view.drawing().unwrap(), page.view.layout().unwrap());
    let entries = drawing.entries().iter().map(|e| (e, drawing.look(e)));
    entries.map(|(e, l)| (l.name.to_string(), l.flags, l.style.clone(), layout.lift(e.item))).collect()
}

#[test]
fn a_held_and_a_landing_row_look_as_on_a_page_that_opened_with_the_same_colors() {
    let number = |name, otherwise: u64| std::env::var(name).map_or(otherwise, |v| v.parse().unwrap());
    let (first, rounds) = (number("LOOM_LANDED_SEED", 1), number("LOOM_LANDED_ROUNDS", 300));
    let mut landed = 0;
    for seed in first..first + rounds {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut rows = Rows::random(&mut random);
        let mut changed = rows.open();
        let at = changed.center("row-2");
        let by = [10.0, 45.0, -30.0][random.below(3)];
        let hold = |page: &mut Page| {
            page.send(DOWN, LEFT, at);
            page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
            page.send(MOVE, LEFT, (at.0, at.1 + by));
        };
        let seen = |changed: &Page, anew: &Page, when: &str, rows: &Rows| {
            let (a, b) = (drawn(changed), drawn(anew));
            assert_eq!(a, b, "seed {seed}, {when}, {:?} on {:?}{}", rows.colors, rows.behind, rows.source);
        };
        hold(&mut changed);
        for _ in 0..random.below(3) {
            rows.change(&mut random);
            rows.set(&mut changed);
            let mut anew = rows.open();
            hold(&mut anew);
            seen(&changed, &anew, "held", &rows);
        }
        changed.send(UP, LEFT, (at.0, at.1 + by));
        landed += landing(&changed).len();
        for _ in 0..random.below(3) {
            changed.wait(0.05);
            rows.change(&mut random);
            rows.set(&mut changed);
            let mut anew = rows.open();
            hold(&mut anew);
            anew.send(UP, LEFT, (at.0, at.1 + by));
            anew.wait(0.05);
            seen(&changed, &anew, "landing", &rows);
        }
        changed.wait(1.0);
        let mut anew = rows.open();
        hold(&mut anew);
        anew.send(UP, LEFT, (at.0, at.1 + by));
        anew.wait(1.0);
        seen(&changed, &anew, "landed", &rows);
        assert!(landing(&changed).is_empty(), "seed {seed}");
    }
    assert!(landed as u64 >= rounds, "{landed} landed");
}

#[test]
fn a_lifted_row_takes_a_slot_for_each_row_the_list_scrolls_under_it() {
    let mut page = Page::open(
        r#"component Page(rows: [int] = range(1000)) {
    state ran: [[int]] = []

    ScrollView {
        VStack(alignment: .center) {
            for r in rows {
                Text("row \(r)").frame(width: 200, height: 40).id("row-\(r)")
            }.onMove { e =>
                let from = rows.findIndex(item => item == e.key)
                let next = rows.findIndex(item => item == e.before)
                let to = next < 0 ? rows.count() - 1 : next > from ? next - 1 : next
                ran.append([from, to])
            }
        }
    }.id("scroll")
}"#,
    );
    let scroll = page.entry("scroll").1;
    page.view.scrolled(scroll, 400.0, 400.0);
    page.update();
    let at = page.center("row-10");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 5.0));
    for k in 1..=15 {
        page.view.scrolled(scroll, 400.0 + 40.0 * f64::from(k), 400.0 + 40.0 * f64::from(k));
        page.update();
    }
    page.send(UP, LEFT, (at.0, at.1 + 5.0));
    assert_eq!(ran(&page), "[[10, 25]]");
}

const GLIDING: &str = r##"component Page {
    event moved()
    state rows = range(1000)
    state ran: [[int]] = []
    func place(key: int?) -> int = key == nil ? rows.count() : rows.findIndex(row => row == key)

    ScrollView {
        VStack(spacing: 0) {
            for r in rows {
                Text("row \(r)").frame(width: 200, height: 40).id("row-\(r)")
            }.onMove { e =>
                let from = place(e.key)
                let before = place(e.before)
                ran.append([from, before > from ? before - 1 : before])
                emit moved()
                rows.move(from: from, before: before)
            }
        }
    }.id("scroll")
}"##;

fn speeds(page: &mut Page, list: u64) -> Vec<i64> {
    let glides = page.glides().into_iter();
    let mut speeds: Vec<i64> =
        glides.map(|(id, speed)| if id == list { speed.round() as i64 } else { i64::MIN }).collect();
    speeds.dedup();
    speeds
}

fn lifted_over(source: &str, at: f64, row: &str) -> (Page, u64, (f64, f64)) {
    let mut page = Page::open(source);
    let list = page.entry("scroll").1;
    page.scroll(list, at);
    let from = page.center(row);
    page.send(DOWN, LEFT, from);
    page.send(MOVE, LEFT, (from.0, from.1 + 10.0));
    page.glides();
    (page, list, from)
}

#[test]
fn a_row_held_near_the_end_of_a_list_glides_it_faster_the_deeper_it_goes() {
    let (mut page, list, from) = lifted_over(GLIDING, 400.0, "row-12");
    page.send(MOVE, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(speeds(&mut page, list), [375], "half way into the zone, a quarter of the speed");
    page.send(MOVE, LEFT, (from.0, 600.0 - 30.0));
    assert_eq!(speeds(&mut page, list), [423]);
    page.send(MOVE, LEFT, (from.0, 600.0 - 29.0));
    assert_eq!(speeds(&mut page, list), [] as [i64; 0], "less than a tenth faster");
    page.send(MOVE, LEFT, (from.0, 700.0));
    assert_eq!(speeds(&mut page, list), [1500], "at most 1,500 a second, past the edge too");
    page.send(MOVE, LEFT, (from.0, 900.0));
    assert_eq!(speeds(&mut page, list), [] as [i64; 0]);
    page.send(MOVE, LEFT, (from.0, 300.0));
    assert_eq!(speeds(&mut page, list), [0], "out of the zone, it stops");
    page.send(MOVE, LEFT, (from.0, 64.0 - 48.0));
    assert_eq!(speeds(&mut page, list), [-844], "towards the start");
    page.send(UP, LEFT, (from.0, 300.0));
    assert_eq!(speeds(&mut page, list), [0]);
}

#[test]
fn the_zone_is_a_fifth_of_a_short_list() {
    let mut page = Page::open(GLIDING);
    page.view.resize(400.0, 200.0, 1.0);
    let list = page.entry("scroll").1;
    page.scroll(list, 400.0);
    let from = page.center("row-11");
    page.send(DOWN, LEFT, from);
    page.send(MOVE, LEFT, (from.0, from.1 + 10.0));
    page.glides();
    page.send(MOVE, LEFT, (from.0, 200.0 - 20.0));
    assert_eq!(speeds(&mut page, list), [375], "a zone of 40");
    page.send(MOVE, LEFT, (from.0, 200.0 - 41.0));
    assert_eq!(speeds(&mut page, list), [0]);
}

#[test]
fn a_list_at_its_start_or_end_does_not_glide_past_it() {
    let (mut page, list, from) = lifted_over(GLIDING, 0.0, "row-3");
    page.send(MOVE, LEFT, (from.0, 2.0));
    assert_eq!(speeds(&mut page, list), [] as [i64; 0], "nothing above the start");
    page.send(UP, LEFT, (from.0, 2.0));
    let (mut page, list, from) = lifted_over(GLIDING, 40_000.0 - 600.0, "row-995");
    page.send(MOVE, LEFT, (from.0, 599.0));
    assert_eq!(speeds(&mut page, list), [] as [i64; 0], "nothing below the end");
    page.send(MOVE, LEFT, (from.0, 1.0));
    assert!(speeds(&mut page, list)[0] < -1400);
    page.send(UP, LEFT, (from.0, 1.0));
}

#[test]
fn a_row_lifted_out_of_a_list_that_does_not_scroll_never_glides() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-1");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
    page.send(MOVE, LEFT, (at.0, 599.0));
    page.send(MOVE, LEFT, (at.0, 1.0));
    page.send(UP, LEFT, (at.0, 1.0));
    assert_eq!(page.glides(), []);
}

#[test]
fn the_glide_stops_before_the_drop() {
    for up in [599.0, 600.0 - 32.0, 32.0] {
        let (mut page, list, from) = lifted_over(GLIDING, 400.0, "row-12");
        page.send(MOVE, LEFT, (from.0, 599.0));
        page.glide(0.5);
        page.events.clear();
        page.send(UP, LEFT, (from.0, up));
        let said: Vec<String> = page
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Glide { id, speed, .. } => Some(format!("glide {} {speed}", *id == list)),
                Event::Named { name, .. } => Some(name.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(said, ["glide true 0", "moved"], "dropped at {up}");
    }
}

#[test]
fn a_list_that_gets_shorter_during_a_drag_keeps_the_drag_only_with_its_row() {
    for around in ["List(spacing: 0) {", "ScrollView { VStack(spacing: 0) {"] {
        let cases: [(&[i64], bool, &str, &[i64]); 5] = [
            (&[1, 2], false, "[]", &[1, 2]),
            (&[1, 2, 3, 5], false, "[]", &[1, 2, 3, 5]),
            (&[], false, "[]", &[]),
            (&[3, 4], true, "[[1, 0]]", &[4, 3]),
            (&[4], true, "[]", &[4]),
        ];
        for (given, stays, moves, ends) in cases {
            for moved in [false, true] {
                let mut page = Page::open(&in_page(&format!(
                    r#"    state rows = [1, 2, 3, 4, 5]
    state ran: [[int]] = []
    state taps = 0
    func place(key: int?) -> int = key == nil ? rows.count() : rows.findIndex(row => row == key)

    {around}
        for r in rows {{
            Text("row \(r)").frame(width: 200, height: 40).onTap {{ taps = taps + 1 }}.id("row-\(r)")
        }}{MOVES}
    {}"#,
                    "} ".repeat(around.matches('{').count())
                )));
                let at = page.center("row-4");
                page.send(DOWN, LEFT, at);
                page.send(MOVE, LEFT, (at.0, at.1 - 10.0));
                assert!(page.view.items().dragged().is_some());
                if moved {
                    page.send_ahead(MOVE, LEFT, (at.0, 2.0));
                } else {
                    page.send(MOVE, LEFT, (at.0, 2.0));
                }
                page.give("rows", Value::list(given.iter().copied().map(Value::Int).collect()), true);
                let name = format!("{around} {given:?}, moved ahead {moved}");
                assert_eq!(page.view.items().dragged().is_some(), stays, "{name}");
                page.send(UP, LEFT, (at.0, 2.0));
                page.wait(1.0);
                let mut shown: Vec<i64> = (1..=5).filter(|r| given.contains(r)).collect();
                shown.sort_by_key(|r| page.center(&format!("row-{r}")).1 as i64);
                assert_eq!((&*ran(&page), &shown[..], page.int("taps")), (moves, ends, 0), "{name}");
                assert_eq!(page.view.items().order(), None, "{name}");
            }
        }
    }
}

#[test]
fn a_held_row_that_goes_away_stops_the_glide() {
    let (mut page, list, from) = lifted_over(GLIDING, 400.0, "row-12");
    page.send(MOVE, LEFT, (from.0, 599.0));
    page.glide(0.2);
    page.glides();
    page.give("rows", Value::list((0..1000).filter(|&r| r != 12).map(Value::Int).collect()), true);
    assert_eq!(speeds(&mut page, list), [0]);
    assert_eq!(ran(&page), "[]");
}

#[test]
fn a_glide_in_a_list_that_keeps_to_its_end_does_not_jump_there() {
    let kept = GLIDING.replace("ScrollView {", "ScrollView(anchor: .end) {");
    for (start, row, hand, rows) in [(400.0, "row-12", 599.0, 1010), (39_400.0, "row-990", 1.0, 994)] {
        let (mut page, list, from) = lifted_over(&kept, start, row);
        page.send(MOVE, LEFT, (from.0, hand));
        page.glide(0.1);
        let before = page.at(list);
        assert!((100.0..200.0).contains(&(before - start).abs()), "glided from {start} to {before}");
        page.events.clear();
        page.give("rows", Value::list((0..rows).map(Value::Int).collect()), true);
        let sent = page.events.iter().any(|e| matches!(e, Event::Scroll { .. }));
        assert!(!sent, "with {rows} rows the list left its glide at {before}");
        page.send(UP, LEFT, (from.0, hand));
    }
}

#[test]
fn a_row_held_at_the_end_of_a_list_lets_it_rest() {
    let kept = GLIDING.replace("ScrollView {", "ScrollView(anchor: .end) {");
    let end = 40_000.0 - 600.0;
    let (mut page, list, _) = lifted_over(&kept, end, "row-990");
    page.scroll(list, f64::from_bits(end.to_bits() + 1));
    let sent = page.events.iter().find(|e| matches!(e, Event::Scroll { .. }));
    assert!(sent.is_none(), "{sent:?} for a list a rounding away from its end");
}

fn kept_at_its_end(content: &str) -> (Page, u64) {
    let mut page = Page::open(&in_page(&format!(
        "state more = 0.0\nScrollView(anchor: .end) {{ VStack(spacing: 0) {{ {content} }} }}.id(\"scroll\")"
    )));
    page.view.resize(400.0, 600.0, 1.25);
    page.update();
    let list = page.entry("scroll").1;
    page.scroll(list, 0.0);
    (page, list)
}

fn sent_to(page: &mut Page, act: impl FnOnce(&mut Page)) -> Option<f64> {
    page.events.clear();
    act(page);
    page.events.iter().find_map(|e| if let Event::Scroll { to, .. } = e { Some(*to) } else { None })
}

#[test]
fn a_list_rests_at_its_end_rounded_to_a_32_bit_float_and_no_further_away() {
    let (mut page, list) = kept_at_its_end("for r in range(333) { Rectangle().frame(width: 200, height: 50.4) }");
    let end = 333.0 * 50.4 - 600.0;
    page.scroll(list, end);
    let rounded = end as f32;
    assert_ne!(f64::from(rounded), end);
    assert_eq!(sent_to(&mut page, |p| p.scroll(list, f64::from(rounded))), None, "at {rounded} of {end}");
    for away in [rounded.to_bits() - 3, rounded.to_bits() + 3] {
        let away = f32::from_bits(away);
        assert_eq!(sent_to(&mut page, |p| p.scroll(list, f64::from(away))), Some(end), "at {away}");
    }
}

#[test]
fn a_list_that_grows_by_less_than_a_32_bit_float_can_tell_goes_to_its_end_with_the_next_change() {
    let content = "for r in range(4) { Rectangle().frame(width: 200, height: 10000000) } Rectangle().frame(width: 200, height: more)";
    let (mut page, list) = kept_at_its_end(content);
    let end = 40_000_000.0 - 600.0;
    page.scroll(list, end);
    let more = page.view.slot("more").unwrap();
    let mut grows = |by: f64| {
        sent_to(&mut page, |p| {
            p.view.set(more, Value::Double(by));
            p.update();
        })
    };
    assert_eq!((end as f32, grows(1.6)), ((end + 1.6) as f32, None));
    assert_eq!(grows(8.0), Some(end + 8.0));
}

#[test]
fn escape_stops_the_glide_with_the_drag() {
    let (mut page, list, from) = lifted_over(GLIDING, 400.0, "row-12");
    page.send(MOVE, LEFT, (from.0, 599.0));
    page.glide(0.2);
    page.glides();
    let key = loom_page::keys::Key { name: "escape", modifiers: 0, field: 0, down: true, repeats: false, sends: false };
    assert_eq!(page.view.key(&key), Ok(loom_page::keys::Taken::Used));
    page.update();
    assert_eq!(speeds(&mut page, list), [0]);
    assert_eq!(ran(&page), "[]");
}

#[test]
fn a_cancelled_pointer_stops_the_glide() {
    let (mut page, list, from) = lifted_over(GLIDING, 400.0, "row-12");
    page.send(MOVE, LEFT, (from.0, 1.0));
    assert!(speeds(&mut page, list)[0] < -1400);
    page.send(CANCEL, LEFT, (from.0, 1.0));
    assert_eq!(speeds(&mut page, list), [0]);
}

#[test]
fn the_slot_follows_the_glide_to_where_a_scroll_would_take_it() {
    let (mut page, list, from) = lifted_over(GLIDING, 400.0, "row-12");
    page.send(MOVE, LEFT, (from.0, 599.0));
    page.glide(1.0);
    let reached = page.at(list);
    assert!(reached > 1700.0, "it moved, to {reached}");
    let (item, _) = page.entry("row-12");
    let lift = page.view.layout().unwrap().lift(item).expect("still lifted");
    assert_eq!((lift.scroll, lift.y), (list, 600.0 - 40.0), "held at the end of the list, under the pointer");
    page.send(UP, LEFT, (from.0, 599.0));
    let glided = ran(&page);

    let (mut page, list, from) = lifted_over(GLIDING, 400.0, "row-12");
    page.send(MOVE, LEFT, (from.0, 599.0));
    page.glides();
    page.scroll(list, reached);
    page.send(UP, LEFT, (from.0, 599.0));
    assert_eq!(glided, ran(&page));
    let to: i64 = glided.trim_matches(['[', ']']).split(", ").nth(1).unwrap().parse().unwrap();
    assert_eq!(to, ((reached + 600.0) / 40.0) as i64 - 1);
}

#[test]
fn a_glide_builds_the_rows_it_reaches() {
    let (mut page, list, from) = lifted_over(GLIDING, 400.0, "row-12");
    page.send(MOVE, LEFT, (from.0, 700.0));
    page.glide(2.0);
    assert_eq!(speeds(&mut page, list), [1500], "one glide for all of it");
    let reached = page.at(list);
    assert!(reached > 3000.0, "{reached}");
    let last = ((reached + 600.0) / 40.0) as i64 - 1;
    let name = format!("row-{last}");
    assert!(
        page.view.drawing().unwrap().entries().iter().any(|e| page
            .view
            .items()
            .value_of(page.view.document(), e.item, loom_page::PropKey::Id)
            .is_some_and(|v| v.text() == name)),
        "{name} is built"
    );
    page.send(UP, LEFT, (from.0, 700.0));
}

#[test]
fn a_reload_while_gliding_stops_it() {
    let (mut page, list, from) = lifted_over(GLIDING, 400.0, "row-12");
    page.send(MOVE, LEFT, (from.0, 599.0));
    page.glides();
    page.reload(GLIDING);
    assert_eq!(speeds(&mut page, list), [0]);
}

#[test]
fn a_list_that_goes_away_stops_its_glide() {
    let source = GLIDING.replacen("ScrollView {", "state shown = true\nScrollView {\nif shown {", 1).replacen(
        "}.id(\"scroll\")",
        "}\n}.id(\"scroll\")",
        1,
    );
    let (mut page, list, from) = lifted_over(&source, 400.0, "row-12");
    page.send(MOVE, LEFT, (from.0, 599.0));
    assert_eq!(speeds(&mut page, list), [1453]);
    let slot = page.view.slot("shown").unwrap();
    page.view.set(slot, Value::Bool(false));
    page.update();
    page.wait(1.0);
    assert_eq!(speeds(&mut page, list), [0], "once its rows have left");
    page.send(UP, LEFT, (from.0, 599.0));
    assert_eq!(ran(&page), "[]");
}

#[test]
fn the_zones_are_at_the_ends_of_the_list_where_it_is_on_the_page() {
    let below = GLIDING
        .replacen("ScrollView {", "VStack(spacing: 0) {\nRectangle().frame(height: 100)\nScrollView {", 1)
        .replacen("}.id(\"scroll\")", "}.id(\"scroll\").frame(height: 500)\n}", 1);
    let (mut page, list, from) = lifted_over(&below, 400.0, "row-12");
    let corners = page.view.corners(list, f64::INFINITY).unwrap();
    let top = corners[0].1;
    assert_eq!((top, corners[2].1), (100.0, 600.0));
    page.send(MOVE, LEFT, (from.0, top + 64.0 - 32.0));
    assert_eq!(speeds(&mut page, list), [-375]);
    page.send(MOVE, LEFT, (from.0, top + 64.0 + 1.0));
    assert_eq!(speeds(&mut page, list), [0]);
    page.send(MOVE, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(speeds(&mut page, list), [375]);
    page.send(UP, LEFT, (from.0, 600.0 - 32.0));
}

#[test]
fn a_row_lifted_with_the_pointer_off_its_list_still_finds_the_zones() {
    let below = GLIDING
        .replacen("ScrollView {", "VStack(spacing: 0) {\nRectangle().frame(height: 100)\nScrollView {", 1)
        .replacen("}.id(\"scroll\")", "}.id(\"scroll\").frame(height: 500)\n}", 1);
    let mut page = Page::open(&below);
    let list = page.entry("scroll").1;
    page.scroll(list, 400.0);
    let from = (100.0, 102.0);
    page.send(DOWN, LEFT, from);
    page.send(MOVE, LEFT, (from.0, 96.0));
    page.glides();
    page.send(MOVE, LEFT, (from.0, 100.0 + 64.0 - 32.0));
    assert_eq!(speeds(&mut page, list), [-375]);
    page.send(MOVE, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(speeds(&mut page, list), [375]);
    page.send(UP, LEFT, (from.0, 600.0 - 32.0));
}

#[test]
fn the_glide_stops_where_the_slot_can_go_no_further() {
    let fenced = GLIDING.replace(".id(\"row-\\(r)\")", ".id(\"row-\\(r)\").movable(r != 20)");
    let (mut page, list, from) = lifted_over(&fenced, 0.0, "row-2");
    page.send(MOVE, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(speeds(&mut page, list), [375]);
    page.glide(2.0);
    assert_eq!(speeds(&mut page, list), [0], "row 20 can't move");
    let stopped = page.at(list);
    page.glide(1.0);
    assert_eq!(page.at(list), stopped);
    page.send(MOVE, LEFT, (from.0, 64.0 - 32.0));
    assert_eq!(speeds(&mut page, list), [-375], "the other way it can");
    page.send(MOVE, LEFT, (from.0, 600.0 - 32.0));
    page.glide(0.5);
    page.glides();
    page.send(UP, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(ran(&page), "[[2, 19]]");
}

#[test]
fn a_glide_stops_when_the_row_ahead_of_the_slot_becomes_fixed() {
    let fenced = GLIDING
        .replace("state ran: [[int]] = []", "state ran: [[int]] = []\nstate fence = 1000")
        .replace(".id(\"row-\\(r)\")", ".id(\"row-\\(r)\").movable(r <= fence || r == 2)");
    let (mut page, list, from) = lifted_over(&fenced, 0.0, "row-2");
    page.send(MOVE, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(speeds(&mut page, list), [375]);
    page.glide(0.5);
    page.glides();
    let fence = page.view.slot("fence").unwrap();
    page.view.set(fence, Value::Int(0));
    page.glide(0.1);
    assert_eq!(speeds(&mut page, list), [0], "every row ahead is fixed now");
    page.send(UP, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(ran(&page), "[]", "so is every row that it passed");
}

#[test]
fn a_glide_stops_at_its_loops_last_place_with_other_rows_beyond() {
    let others = "            for o in range(1000) { Text(\"other\").frame(width: 200, height: 40) }\n";
    let few = GLIDING.replacen("range(1000)", "range(30)", 1);
    let below = few.replacen(
        "            }\n        }\n    }.id",
        &format!("            }}\n{others}        }}\n    }}.id"),
        1,
    );
    let (mut page, list, from) = lifted_over(&below, 0.0, "row-1");
    page.send(MOVE, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(speeds(&mut page, list), [375]);
    page.glide(6.0);
    assert_eq!(speeds(&mut page, list), [0]);
    let end = page.at(list) + 600.0;
    assert!((1_200.0..1_260.0).contains(&end), "the last of 30 rows ends at 1200, the list shows {end}");
    page.send(UP, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(ran(&page), "[[1, 29]]");

    let above = few.replacen("            for r in", &format!("{others}            for r in"), 1);
    let (mut page, list, from) = lifted_over(&above, 40_600.0, "row-20");
    page.send(MOVE, LEFT, (from.0, 32.0));
    assert_eq!(speeds(&mut page, list), [-375]);
    page.glide(6.0);
    assert_eq!(speeds(&mut page, list), [0]);
    let start = page.at(list);
    assert!((39_940.0..=40_000.0).contains(&start), "the first of 30 rows starts at 40000, the list shows {start}");
    page.send(UP, LEFT, (from.0, 32.0));
    assert_eq!(ran(&page), "[[20, 0]]");
}

#[test]
fn a_glide_goes_on_once_the_row_ahead_of_the_slot_is_free() {
    let fenced = GLIDING
        .replace("state ran: [[int]] = []", "state ran: [[int]] = []\nstate fence = 40")
        .replace(".id(\"row-\\(r)\")", ".id(\"row-\\(r)\").movable(r != fence)");
    let (mut page, list, from) = lifted_over(&fenced, 0.0, "row-2");
    page.send(MOVE, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(speeds(&mut page, list), [375]);
    page.glide(6.0);
    assert_eq!(speeds(&mut page, list), [0]);
    assert_eq!(page.view.items().order().unwrap().to, 39);
    let fence = page.view.slot("fence").unwrap();
    page.view.set(fence, Value::Int(1000));
    page.glide(0.1);
    assert_eq!(speeds(&mut page, list), [375], "row 40 lets it pass now");
}

const FENCED: &str = r##"component Page {
    state rows = range(30)
    func place(key: int?) -> int = key == nil ? rows.count() : rows.findIndex(row => row == key)

    ScrollView {
        VStack(spacing: 0) {
            Rectangle().frame(width: 200, height: 100)
            VStack(spacing: 0) {
                for r in rows { Text("row \(r)").frame(width: 200, height: 40).id("row-\(r)") }
                    .onMove { e => rows.move(from: place(e.key), before: place(e.before)) }
            }
            Rectangle().frame(width: 200, height: 300)
        }
    }.id("scroll")
}"##;

fn untils(page: &mut Page) -> Vec<(i64, i64)> {
    let events = std::mem::take(&mut page.events);
    let glides = events.iter().filter_map(|e| match *e {
        Event::Glide { speed, until, .. } => Some((speed.round() as i64, until.round() as i64)),
        _ => None,
    });
    glides.collect()
}

#[test]
fn a_glide_stops_where_the_end_of_its_list_comes_into_sight() {
    let (mut page, list, from) = lifted_over(FENCED, 0.0, "row-1");
    page.send(MOVE, LEFT, (from.0, 600.0 - 32.0));
    assert_eq!(untils(&mut page), [(375, 1300 - 600)], "not at the end of what scrolls, 1000 further");
    page.glide(3.0);
    assert_eq!(page.at(list), 700.0);
    assert_eq!(untils(&mut page), [(0, 0)]);
    page.send(MOVE, LEFT, (from.0, 32.0));
    assert_eq!(untils(&mut page), [(-375, 100)], "where the start comes into sight, below the rect above");
    page.glide(3.0);
    assert_eq!(page.at(list), 100.0);
    assert_eq!(untils(&mut page), [(0, 0)]);
    page.send(UP, LEFT, (from.0, 32.0));
}

fn told(page: &mut Page, list: u64, at: f64, rest: f64) -> Vec<i64> {
    page.scrolled.retain(|s| s.0 != list);
    page.scrolled.push((list, at));
    assert!(page.view.scrolled(list, at, rest));
    page.update();
    speeds(page, list)
}

#[test]
fn a_page_that_scrolls_a_gliding_list_gets_another_glide_once_it_rests() {
    let source = GLIDING.replacen(
        "state ran: [[int]] = []",
        "state ran: [[int]] = []\npublic func jump() { scroll.to(\"scroll\", offset: 8000.0) }",
        1,
    );
    let (mut page, list, from) = lifted_over(&source, 400.0, "row-12");
    page.send(MOVE, LEFT, (from.0, 599.0));
    assert_eq!(speeds(&mut page, list), [1453]);
    page.glide(0.5);
    page.view.send("jump", &[]);
    page.update();
    assert!(matches!(page.events[..], [Event::Scroll { id, to: 8000.0, .. }] if id == list), "{:?}", page.events);
    page.glides();
    page.gliding.clear();
    assert_eq!(told(&mut page, list, 3000.0, 8000.0), [] as [i64; 0], "it still scrolls");
    page.send(MOVE, LEFT, (from.0, 580.0));
    assert_eq!(speeds(&mut page, list), [] as [i64; 0], "a move of the pointer doesn't end the scroll");
    assert_eq!(told(&mut page, list, 8000.0, 8000.0), [709], "it rests, and the row is still near the end");
    page.glide(1.0);
    assert!(page.at(list) > 8600.0, "{}", page.at(list));
    page.send(UP, LEFT, (from.0, 580.0));
}

#[test]
fn a_wheel_notch_that_ends_a_glide_is_followed_by_another_glide() {
    let (mut page, list, from) = lifted_over(GLIDING, 400.0, "row-12");
    page.send(MOVE, LEFT, (from.0, 599.0));
    page.glide(0.5);
    page.glides();
    page.gliding.clear();
    let at = page.at(list);
    assert_eq!(told(&mut page, list, at + 20.0, at + 120.0), [] as [i64; 0]);
    assert_eq!(told(&mut page, list, at + 120.0, at + 120.0), [1453]);
    page.send(MOVE, LEFT, (from.0, 300.0));
    page.glides();
    assert_eq!(told(&mut page, list, at, at), [] as [i64; 0], "the row is no longer near the end");
    page.send(UP, LEFT, (from.0, 300.0));
}

#[test]
fn a_row_glides_to_the_first_place_whatever_changed_above_it() {
    for in_front in [0, 10] {
        let (mut page, list, from) = lifted_over(GLIDING, 400.0, "row-12");
        let rows: Vec<Value> = (-in_front..1000).map(Value::Int).collect();
        page.give("rows", Value::list(rows), true);
        page.send(MOVE, LEFT, (from.0, 2.0));
        page.glide(3.0);
        let begun = page.glides().len();
        page.glide(1.0);
        assert_eq!(page.glides(), [], "{in_front} in front: it has reached the start");
        assert!(begun < 10, "{in_front} in front: {begun} glides");
        let item = page.entry("scroll").0;
        assert_eq!(page.at(list), page.view.layout().unwrap().extent(item).unwrap().min, "{in_front} in front");
        page.send(UP, LEFT, (from.0, 2.0));
        assert_eq!(ran(&page), format!("[[{}, 0]]", 12 + in_front));
    }
}

#[test]
fn a_row_reaches_the_first_and_the_last_place() {
    let short = GLIDING.replace("range(1000)", "range(5)");
    let mut page = Page::open(&short);
    let from = page.center("row-0");
    page.send(DOWN, LEFT, from);
    page.send(MOVE, LEFT, (from.0, from.1 + 10.0));
    page.send(MOVE, LEFT, (from.0, 590.0));
    page.send(UP, LEFT, (from.0, 590.0));
    page.wait(1.0);
    let from = page.center("row-0");
    page.send(DOWN, LEFT, from);
    page.send(MOVE, LEFT, (from.0, from.1 - 10.0));
    page.send(MOVE, LEFT, (from.0, 1.0));
    page.send(UP, LEFT, (from.0, 1.0));
    assert_eq!(ran(&page), "[[0, 4], [4, 0]]");
}

const HEIGHTS: &str = r##"component Page {
    state heights: [int] = []
    state still = -1
    state ran: [[int]] = []

    ScrollView {
        STACK(spacing: 0) {
            HEAD
            for r in range(heights.count()) {
                Text("row").frame(width: 200, height: heights[r]).movable(r != still).id("row-\(r)")
            }.onMove { e =>
                let before = e.before ?? heights.count()
                ran.append([e.key, before > e.key ? before - 1 : before])
            }
        }
    }.id("scroll")
}"##;

fn heights(stack: &str, head: &str, heights: &[i64], still: i64) -> Page {
    let source = HEIGHTS.replace("STACK", stack).replace("HEAD", head);
    let mut page = Page::open(&source);
    page.give("still", Value::Int(still), false);
    page.give("heights", Value::list(heights.iter().copied().map(Value::Int).collect()), true);
    page
}

fn slots_at(page: &mut Page, row: &str, by: &[f64]) -> Vec<u64> {
    let from = page.center(row);
    page.send(DOWN, LEFT, from);
    let slot = |by: &f64| {
        page.send(MOVE, LEFT, (from.0, from.1 + by));
        page.view.items().order().unwrap().to
    };
    by.iter().map(slot).collect()
}

fn dropped(mut page: Page, row: &str, by: f64) -> String {
    let from = page.center(row);
    page.send(DOWN, LEFT, from);
    page.send(MOVE, LEFT, (from.0, from.1 + by / 2.0));
    page.send(MOVE, LEFT, (from.0, from.1 + by));
    page.send(UP, LEFT, (from.0, from.1 + by));
    ran(&page)
}

const ONE_TALL: [i64; 5] = [40, 40, 100, 40, 40];

#[test]
fn a_tall_row_takes_the_first_and_the_last_place_among_low_ones() {
    for stack in ["VStack", "List"] {
        for head in ["", r#"Text("head").frame(height: 10)"#] {
            assert_eq!(dropped(heights(stack, head, &ONE_TALL, -1), "row-2", -300.0), "[[2, 0]]", "{stack}, {head}");
        }
        assert_eq!(dropped(heights(stack, "", &ONE_TALL, -1), "row-2", 300.0), "[[2, 4]]", "{stack}");
    }
}

#[test]
fn a_tall_row_gets_next_to_a_low_row_that_cant_move() {
    for stack in ["VStack", "List"] {
        let drop = |rows: &[i64], still, row, by| dropped(heights(stack, "", rows, still), row, by);
        assert_eq!(drop(&[10, 40, 100, 40, 10], 0, "row-2", -300.0), "[[2, 1]]", "{stack}");
        assert_eq!(drop(&[10, 40, 100, 40, 10], 4, "row-2", 300.0), "[[2, 3]]", "{stack}");
        assert_eq!(drop(&[40, 10, 40, 100, 40], 1, "row-3", -300.0), "[[3, 2]]", "{stack}");
        assert_eq!(drop(&[40, 100, 40, 10, 40], 3, "row-1", 300.0), "[[1, 2]]", "{stack}");
    }
}

#[test]
fn a_tall_row_takes_the_last_place_where_it_touches_the_end_and_goes_back_as_any_row() {
    let by = [-20.0, -79.0, -80.0, -79.0, -11.0, -9.0, 0.0, 79.0, 80.0, 79.0, 11.0, 9.0];
    let slots = slots_at(&mut heights("VStack", "", &ONE_TALL, -1), "row-2", &by);
    assert_eq!(slots, [2, 1, 0, 0, 0, 1, 1, 3, 4, 4, 4, 3]);
}

#[test]
fn a_row_held_still_asks_for_no_more_updates() {
    let halves = (-1000..=1000).step_by(7).chain((-1000..=1000).rev().step_by(11));
    let by: Vec<f64> = halves.map(|half| f64::from(half) / 2.0).collect();
    for (stack, measures) in [("VStack", false), ("List", false), ("VStack", true), ("List", true)] {
        for rows in [&ONE_TALL[..], &[40; 5], &[10, 200, 20, 90, 40]] {
            for row in 0..rows.len() {
                let mut page = heights(stack, "", rows, -1);
                let name = format!("row-{row}");
                let from = page.center(&name);
                page.send(DOWN, LEFT, from);
                for by in &by {
                    page.send_ahead(MOVE, LEFT, (from.0, from.1 + by));
                    if measures {
                        page.view.measure(page.now);
                    }
                    page.view.update(page.now);
                    assert!(!page.view.needs_update(), "{stack} of {rows:?}, {name} held at {by}, {measures}");
                }
            }
        }
    }
}

#[test]
fn a_row_that_misses_the_end_of_its_list_by_rounding_touches_it() {
    let by = [-20.0, -80.0 + 1e-3, -80.0 + 1e-9, 0.0, 80.0 - 1e-3, 80.0 - 1e-9];
    for stack in ["VStack", "List"] {
        assert_eq!(slots_at(&mut heights(stack, "", &ONE_TALL, -1), "row-2", &by), [2, 1, 0, 1, 3, 4], "{stack}");
    }
}

#[test]
fn a_tall_row_that_starts_in_the_first_or_last_place_stays_until_its_centre_passes_a_row() {
    let first = slots_at(&mut heights("VStack", "", &[100, 40, 40], -1), "row-0", &[-5.0, 1.0, 69.0, 71.0]);
    assert_eq!(first, [0, 0, 0, 1]);
    let last = slots_at(&mut heights("VStack", "", &[40, 40, 100], -1), "row-2", &[5.0, -1.0, -69.0, -71.0]);
    assert_eq!(last, [2, 2, 2, 1]);
}

#[test]
fn rows_of_one_height_and_low_rows_pass_the_ones_beside_them_as_their_centre_does() {
    let by = [-39.0, -41.0, -79.0, -80.0, -79.0, -41.0, -39.0];
    assert_eq!(slots_at(&mut heights("VStack", "", &[40; 5], -1), "row-2", &by), [2, 1, 1, 0, 0, 0, 1]);
    let by = [-5.0, -69.0, -71.0, -100.0, -31.0, -29.0, 0.0, 119.0, 121.0];
    let slots = slots_at(&mut heights("VStack", "", &[100, 40, 40, 40, 40], -1), "row-1", &by);
    assert_eq!(slots, [1, 1, 0, 0, 0, 1, 1, 3, 4]);
}

#[test]
fn a_tall_row_at_the_edge_of_the_screen_takes_the_last_place_only_once_its_list_has_glided_there() {
    let mut rows = [40; 30];
    rows[4] = 100;
    for (y, to) in [(2.0, 0), (598.0, 29)] {
        let mut page = heights("List", "", &rows, -1);
        let list = page.entry("scroll").1;
        page.scroll(list, 110.0);
        let from = page.center("row-4");
        let from = (from.0, from.1 + 45.0);
        page.send(DOWN, LEFT, from);
        page.send(MOVE, LEFT, (from.0, from.1 - 55.0));
        assert_eq!(page.view.items().order().unwrap().to, 4, "it touches the edge of the screen");
        assert_eq!(page.glides(), []);
        page.send(MOVE, LEFT, (from.0, y));
        page.glide(3.0);
        page.send(UP, LEFT, (from.0, y));
        assert_eq!(ran(&page), format!("[[4, {to}]]"));
    }
}

fn surrounded(stack: &str, row: &str, heights: &[i64]) -> Page {
    let source = HEIGHTS
        .replace(r#"Text("row")"#, row)
        .replace("HEAD", "")
        .replace(
            "    STACK(",
            "    VStack(spacing: 0) {\n            Rectangle().frame(width: 200, height: 130)\n        STACK(",
        )
        .replace(
            "\n    }.id(\"scroll\")",
            "\n        Rectangle().frame(width: 200, height: 170)\n        }\n    }.id(\"scroll\")",
        )
        .replace("STACK", stack);
    let mut page = Page::open(&source);
    page.give("heights", Value::list(heights.iter().copied().map(Value::Int).collect()), true);
    page
}

#[test]
fn a_slot_that_jumps_past_many_rows_leaves_the_list_where_it_is() {
    let rows = ["Text(\"row\")", r#"VStack { for k in range(2) { Text("part").frame(height: 20) } }"#];
    for (stack, row) in ["VStack", "List"].into_iter().flat_map(|stack| rows.map(|row| (stack, row))) {
        let mut page = surrounded(stack, row, &[40; 60]);
        let (item, list) = page.entry("scroll");
        page.scroll(list, 130.0);
        let ends = page.view.layout().unwrap().extent(item).unwrap();
        let from = page.center("row-7");
        page.send(DOWN, LEFT, from);
        for (y, to) in [(310.0, 7), (0.0, 0), (590.0, 14), (0.0, 0), (310.0, 7), (590.0, 14), (310.0, 8)] {
            page.send(MOVE, LEFT, (from.0, y));
            assert_eq!(page.view.items().order().unwrap().to, to, "{stack} of {row}, held at {y}");
            assert_eq!(page.view.layout().unwrap().extent(item).unwrap(), ends, "{stack} of {row}, held at {y}");
        }
    }
}

#[test]
fn a_tall_row_held_at_either_end_comes_to_rest_in_the_end_place() {
    let mut rows = [40; 30];
    rows[15] = 180;
    for (stack, high) in [("VStack", 600.0), ("VStack", 200.0), ("List", 600.0), ("List", 200.0)] {
        for (y, to) in [(-50.0, 0), (3.0, 0), (high - 3.0, 29), (high + 50.0, 29)] {
            let at = format!("{stack}, {high} high, held at {y}");
            let mut page = surrounded(stack, "Text(\"row\")", &rows);
            page.view.resize(400.0, high, 1.0);
            page.update();
            let list = page.entry("scroll").1;
            page.scroll(list, 130.0 + 15.0 * 40.0 - 10.0);
            let from = page.center("row-15");
            page.send(DOWN, LEFT, from);
            page.send(MOVE, LEFT, (from.0, y));
            page.glide(3.0);
            page.glides();
            let rest = page.at(list);
            page.glide(0.5);
            assert_eq!(page.glides(), [], "{at}");
            assert!(!page.view.needs_update(), "{at}");
            assert_eq!(page.at(list), rest, "{at}");
            page.send(UP, LEFT, (from.0, y));
            assert_eq!(ran(&page), format!("[[15, {to}]]"), "{at}");
        }
    }
}

const ROW_BY_ROW: [(&str, bool); 9] = [
    ("VStack(spacing: 0) { ROWS }", true),
    ("ScrollView { ROWS }", true),
    ("List(spacing: 0) { ROWS }", true),
    ("ScrollView(.horizontal) { HStack(spacing: 0) { VStack(spacing: 0) { ROWS } } }", true),
    ("HStack(spacing: 0) { ROWS }", false),
    ("ScrollView { VStack(spacing: 0) { HStack(spacing: 0) { ROWS } } }", false),
    ("List(.horizontal, spacing: 0) { ROWS }", false),
    ("List(columns: 3, spacing: 0) { ROWS }", false),
    ("Wrap(spacing: 0) { ROWS }", false),
];

fn laid_out(around: &str, moves: &str) -> Page {
    let rows = format!(
        r#"for r in rows {{
            Text("row \(r)").frame(width: 60, height: 40).id("row-\(r)").onTap {{ taps += 1 }}
        }}{moves}"#
    );
    let place = "func place(key: int?) -> int = key == nil ? rows.count() : rows.findIndex(row => row == key)";
    Page::open(&in_page(&format!(
        "state rows = range(12)\nstate ran: [[int]] = []\nstate taps = 0\n{place}\n{}",
        around.replace("ROWS", &rows)
    )))
}

const MOVES: &str = r##".onMove { e =>
            let from = place(e.key)
            let before = place(e.before)
            ran.append([from, before > from ? before - 1 : before])
            rows.move(from: from, before: before)
        }"##;

#[test]
fn a_row_lifts_only_where_the_rows_go_down() {
    for (around, down) in ROW_BY_ROW {
        let mut page = laid_out(around, MOVES);
        let at = page.center("row-1");
        page.send(DOWN, LEFT, at);
        page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
        page.send(MOVE, LEFT, (at.0, at.1 + 40.0));
        page.send(UP, LEFT, (at.0, at.1 + 40.0));
        assert_eq!(ran(&page), if down { "[[1, 2]]" } else { "[]" }, "{around}");
    }
}

#[test]
fn where_no_row_lifts_a_press_does_what_it_does_without_on_move() {
    for (around, _) in ROW_BY_ROW.into_iter().filter(|&(_, down)| !down) {
        for kind in [MOUSE, TOUCH] {
            for (by, waits) in
                [((0.0, 0.0), 0.01), ((2.0, 1.0), 0.01), ((30.0, 0.0), 0.01), ((0.0, 60.0), 0.01), ((0.0, 60.0), 0.5)]
            {
                let [with, without] = [MOVES, ""].map(|moves| {
                    let mut page = laid_out(around, moves);
                    let (x, y) = page.center("row-1");
                    let answers = [(DOWN, 0.0), (MOVE, 0.5), (MOVE, 1.0), (UP, 1.0)].map(|(action, part)| {
                        page.wait(waits);
                        let p = Pointer {
                            action,
                            kind,
                            id: 3,
                            button: LEFT,
                            clicks: 1,
                            x: x + by.0 * part,
                            y: y + by.1 * part,
                            time: page.now,
                            ..Pointer::default()
                        };
                        let r = page.view.pointer(&p);
                        page.update();
                        (r.flags, r.item != 0, r.scroll != 0, page.look("row-1").flags, page.kept())
                    });
                    (answers, page.int("taps"))
                });
                assert_eq!(with, without, "{around} {kind} {by:?} {waits}");
            }
        }
    }
}

#[test]
fn a_row_moves_without_a_drag_in_any_container() {
    for (around, _) in ROW_BY_ROW {
        let mut page = laid_out(around, MOVES);
        page.view.move_row("row-1", 4).unwrap();
        page.wait(1.0);
        assert_eq!(ran(&page), "[[1, 4]]", "{around}");
        assert_eq!(page.get("rows").text(), "[0, 2, 3, 4, 1, 5, 6, 7, 8, 9, 10, 11]", "{around}");
    }
}

#[test]
fn a_press_on_a_line_of_chips_lifts_the_row_they_are_in() {
    let mut page = Page::open(
        r#"component Page(rows: [int] = range(4), chips: [int] = range(4)) {
    state ran: [[int]] = []
    state chosen: [[int]] = []

    VStack(alignment: .center) {
        for r in rows {
            HStack {
                for c in chips {
                    Rectangle().frame(width: 40, height: 40).id("chip-\(r)-\(c)")
                }.onMove { e =>
                    let from = chips.findIndex(item => item == e.key)
                    let next = chips.findIndex(item => item == e.before)
                    let to = next < 0 ? chips.count() - 1 : next > from ? next - 1 : next
                    chosen.append([from, to])
                }
            }
        }.onMove { e =>
            let from = rows.findIndex(item => item == e.key)
            let next = rows.findIndex(item => item == e.before)
            let to = next < 0 ? rows.count() - 1 : next > from ? next - 1 : next
            ran.append([from, to])
        }
    }.justify(.center)
}"#,
    );
    let at = page.center("chip-1-2");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
    page.send(MOVE, LEFT, (at.0, at.1 + 40.0));
    page.send(UP, LEFT, (at.0, at.1 + 40.0));
    assert_eq!((ran(&page), page.get("chosen").text()), ("[[1, 2]]".to_string(), "[]".to_string()));
}

#[test]
fn what_is_under_the_pointer_when_a_drag_ends_is_hovered() {
    let source = REORDER.replacen("state taps = 0", "state taps = 0\nstate over = 0", 1).replacen(
        ".onTap { taps = taps + 1 }",
        ".onHover { e => over = e.inside ? r.id : (over == r.id ? 0 : over) }",
        1,
    );
    let mut page = Page::open(&source);
    let at = page.center("row-1");
    page.send(MOVE, LEFT, at);
    assert_eq!(page.int("over"), 1);
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
    page.send(MOVE, LEFT, (at.0 + 190.0, at.1 + 50.0));
    page.send(UP, LEFT, (at.0 + 190.0, at.1 + 50.0));
    page.wait(1.0);
    assert_eq!(page.int("over"), 0, "dropped beside the rows");

    let at = page.center("row-2");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 10.0));
    let third = page.center("row-3");
    page.send(MOVE, LEFT, third);
    let key = loom_page::keys::Key { name: "escape", modifiers: 0, field: 0, down: true, repeats: false, sends: false };
    page.view.key(&key).unwrap();
    page.update();
    page.wait(1.0);
    assert_eq!(page.int("over"), 3, "back in its place, with another row under the pointer");
}

fn is_lifted(page: &Page, row: &str) -> bool {
    let (items, shown) = (page.view.items(), page.entry(row).0);
    let Some((_, held)) = items.dragged() else { return false };
    let around = |&item: &u32| Some(items.parent(item)).filter(|&at| at != NO_ITEM);
    std::iter::successors(Some(shown), around).any(|item| item == held)
}

fn glides_a(row: &str) -> String {
    GLIDING.replacen("Text(\"row \\(r)\")", row, 1)
}

#[test]
fn a_finger_or_a_pen_lifts_a_row_once_it_has_held_it_still() {
    for kind in [TOUCH, PEN] {
        let mut page = Page::open(REORDER);
        let at = page.center("row-1");
        let r = page.contact(DOWN, kind, FINGER, at);
        assert_eq!(r.flags & (USED | KEEPS | KEEPS_ACROSS | KEEPS_DOWN), USED, "the app may still scroll with it");
        let pressed = page.now;
        page.contact(MOVE, kind, FINGER, (at.0 + 1.0, at.1 + 2.0));
        assert_eq!(page.view.next(), pressed + 0.35, "the page asks for the hold");
        page.now = pressed + 0.34;
        page.update();
        assert_eq!((is_lifted(&page, "row-1"), page.kept()), (false, None), "{kind}: before the hold time");
        page.now = pressed + 0.35;
        page.view.update(page.now);
        assert_eq!(page.kept(), Some(FINGER), "{kind}: in the update that finds the hold");
        page.update();
        assert!(is_lifted(&page, "row-1"), "{kind}: it lifts before the finger moves");
        assert!(page.look("row-1").style.as_deref().and_then(|s| s.shadow.as_deref()).is_some());
        assert_eq!(page.view.next(), f64::INFINITY);
        let r = page.contact(MOVE, kind, FINGER, (at.0, at.1 + 50.0));
        assert_eq!(r.flags & (USED | KEEPS), USED | KEEPS, "{kind}");
        assert_eq!(page.view.items().order().map(|o| (o.from, o.to)), Some((0, 1)), "{kind}");
        page.contact(UP, kind, FINGER, (at.0, at.1 + 50.0));
        assert_eq!((&*ran(&page), &*order(&page), page.int("taps")), ("[[0, 1]]", "2 1 3 4 5", 0), "{kind}");
        assert_eq!((is_lifted(&page, "row-1"), page.kept()), (false, None), "{kind}");
    }
}

#[test]
fn the_app_sets_how_long_a_finger_holds_a_row() {
    let mut page = Page::open(REORDER);
    page.gestures(0.6, 20.0);
    let at = page.center("row-1");
    page.finger(DOWN, at);
    page.wait(0.5);
    assert_eq!((is_lifted(&page, "row-1"), page.kept()), (false, None), "the engine's 0.35 s passed, the app's didn't");
    page.wait(0.1);
    assert_eq!((is_lifted(&page, "row-1"), page.kept()), (true, Some(FINGER)), "the drag distance plays no part");
}

#[test]
fn a_finger_that_moves_before_the_hold_scrolls_as_it_does_without_on_move() {
    let list = |moves: bool| if moves { GLIDING.into() } else { GLIDING.replacen(".onMove {", ".onTap {", 1) };
    for by in [(0.0, 11.0), (11.0, 0.0), (0.0, -40.0)] {
        let mut page = Page::open(&list(true));
        let scroll = page.entry("scroll").1;
        let at = page.center("row-3");
        let to = (at.0 + by.0, at.1 + by.1);
        let r = page.finger(DOWN, at);
        assert_eq!((r.scroll, r.flags & (KEEPS | KEEPS_ACROSS | KEEPS_DOWN)), (scroll, 0), "{by:?}");
        page.wait(0.3);
        assert_eq!(page.finger(MOVE, to).flags & KEEPS, 0, "{by:?}");
        page.finger(MOVE, at);
        page.wait(1.0);
        assert_eq!((page.view.items().order().is_some(), page.kept()), (false, None), "{by:?}, back where it began");
        page.finger(UP, at);
        assert_eq!(ran(&page), "[]", "{by:?}");
    }
    let mut page = Page::open(&list(true));
    let at = page.center("row-3");
    page.finger(DOWN, at);
    page.finger(CANCEL, at);
    page.wait(1.0);
    assert_eq!((page.view.items().order().is_some(), page.kept()), (false, None), "the list took it");
}

#[test]
fn a_row_held_and_let_go_without_moving_stays_and_does_not_tap() {
    let source = REORDER.replacen(".onTap {", ".onPress { e => down.append(e.down) }.onTap {", 1);
    let mut page = Page::open(&source.replacen("state taps = 0", "state taps = 0\nstate down: [bool] = []", 1));
    let at = page.center("row-2");
    page.finger(DOWN, at);
    assert_eq!(page.look("row-2").flags & IS_PRESSED, IS_PRESSED, "pressed while it waits");
    page.wait(0.4);
    assert_eq!((is_lifted(&page, "row-2"), page.look("row-2").flags & IS_PRESSED), (true, 0));
    assert_eq!(page.get("down").text(), "[true, false]", "the press ends as it lifts");
    let r = page.finger(UP, at);
    assert_eq!(r.flags & USED, USED);
    assert_eq!((&*ran(&page), page.int("taps"), page.kept()), ("[]", 0, None));
    assert_eq!((order(&page).as_str(), page.get("down").text().as_str()), ("1 2 3 4 5", "[true, false]"));
    page.finger(DOWN, at);
    page.wait(0.2);
    page.finger(UP, at);
    assert_eq!((&*ran(&page), page.int("taps")), ("[]", 1), "a shorter press taps");
}

#[test]
fn a_kept_finger_stays_kept_until_it_is_up_whatever_ends_its_drag() {
    let source =
        REORDER.replacen("VStack(spacing: 0) {", "state shown = true\nVStack(spacing: 0) {\n    if shown {", 1);
    let source = source.replacen("    Text(\"after\")", "    }\n    Text(\"after\")", 1);
    let held = || {
        let mut page = Page::open(&source);
        let at = page.center("row-1");
        page.finger(DOWN, at);
        page.wait(0.4);
        page.finger(MOVE, (at.0, at.1 + 50.0));
        assert_eq!(page.kept(), Some(FINGER));
        (page, (at.0, at.1 + 50.0))
    };
    type Ends = fn(&mut Page, &str);
    let ends: [(&str, Ends); 6] = [
        ("Escape", |page, _| page.escape()),
        ("a second finger", |page, _| {
            page.contact(DOWN, TOUCH, 9, (300.0, 500.0));
        }),
        ("a second finger that comes and goes", |page, _| {
            for action in [DOWN, MOVE, UP] {
                page.contact(action, TOUCH, 9, (300.0, 500.0));
            }
        }),
        ("the mouse", |page, _| {
            page.contact(DOWN, MOUSE, 1, (300.0, 500.0));
        }),
        ("the list went", |page, _| page.give("shown", Value::Bool(false), true)),
        ("a reload", |page, source| page.reload(source)),
    ];
    for (name, end) in ends {
        for last in [UP, CANCEL] {
            let (mut page, at) = held();
            end(&mut page, &source);
            assert_eq!((page.kept(), page.view.items().order().is_some()), (Some(FINGER), false), "{name}");
            page.wait(1.0);
            page.finger(MOVE, (at.0, at.1 + 10.0));
            assert_eq!(page.kept(), Some(FINGER), "{name}, moved on");
            let p = Pointer {
                action: last,
                kind: TOUCH,
                id: FINGER,
                x: at.0,
                y: at.1,
                time: page.now,
                ..Pointer::default()
            };
            page.view.pointer(&p);
            assert!(page.view.needs_update(), "{name}: the next update says so");
            page.update();
            assert_eq!((page.kept(), ran(&page).as_str(), page.int("taps")), (None, "[]", 0), "{name}");
        }
    }
}

#[test]
fn a_second_finger_never_takes_the_place_of_the_kept_one() {
    let mut page = Page::open(REORDER);
    let (first, second) = (page.center("row-1"), page.center("row-3"));
    page.finger(DOWN, first);
    page.wait(0.4);
    page.contact(DOWN, TOUCH, 9, second);
    assert_eq!((is_lifted(&page, "row-1"), page.kept()), (false, Some(FINGER)), "its press ends the drag");
    page.wait(0.4);
    assert_eq!((is_lifted(&page, "row-3"), page.kept()), (false, Some(FINGER)), "and lifts nothing");
    page.contact(UP, TOUCH, 9, second);
    assert_eq!((page.kept(), page.int("taps")), (Some(FINGER), 1), "it is a tap");
    page.wait(1.0);
    page.contact(DOWN, TOUCH, 9, second);
    page.wait(0.4);
    assert_eq!((is_lifted(&page, "row-3"), page.kept()), (false, Some(FINGER)), "nor once the rows are at rest");
    page.contact(UP, TOUCH, 9, second);
    page.finger(UP, first);
    assert_eq!(page.kept(), None);
    page.wait(1.0);
    page.contact(DOWN, TOUCH, 9, second);
    page.wait(0.4);
    assert_eq!((is_lifted(&page, "row-3"), page.kept()), (true, Some(9)));
    page.contact(UP, TOUCH, 9, second);
    assert_eq!(page.kept(), None);
}

#[test]
fn a_second_finger_before_the_hold_begins_a_hold_of_its_own() {
    let mut page = Page::open(REORDER);
    let (first, second) = (page.center("row-1"), page.center("row-3"));
    page.finger(DOWN, first);
    page.wait(0.3);
    page.contact(DOWN, TOUCH, 9, second);
    page.wait(0.3);
    assert_eq!((is_lifted(&page, "row-1"), is_lifted(&page, "row-3"), page.kept()), (false, false, None));
    page.wait(0.1);
    assert_eq!((is_lifted(&page, "row-1"), is_lifted(&page, "row-3"), page.kept()), (false, true, Some(9)));
    page.finger(UP, first);
    assert_eq!((is_lifted(&page, "row-3"), page.kept()), (true, Some(9)), "the first finger's release changes nothing");
}

#[test]
fn the_start_of_a_pinch_or_a_turn_ends_the_wait_of_a_finger() {
    let mut page = Page::open(
        r#"component Page(rows: [int] = [1, 2]) {
    state holds = 0
    state taps = 0

    VStack(alignment: .center) {
        for r in rows {
            Rectangle().frame(width: 200, height: 40).id("row-\(r)").onTap { taps = taps + 1 }
        }.onMove { }
        Rectangle()
            .frame(width: 200, height: 40)
            .id("menu")
            .onTap { taps = taps + 1 }
            .onMenu { holds = holds + 1 }
        Rectangle()
            .frame(width: 200, height: 40)
            .id("long")
            .onTap { taps = taps + 1 }
            .onLongPress { holds = holds + 1 }
    }.justify(.center)
}"#,
    );
    let gesture = |page: &mut Page, action, phase| {
        let p = Pointer { action, phase, amount: 0.1, x: 200.0, y: 300.0, time: page.now, ..Pointer::default() };
        page.view.pointer(&p);
        page.update();
    };
    let held = |page: &Page| page.view.items().dragged().is_some() || page.int("holds") > 0;
    let steps: [(&[u32], bool); 5] = [
        (&[PHASE_BEGAN], false),
        (&[PHASE_BEGAN, PHASE_CHANGED, PHASE_ENDED], false),
        (&[PHASE_CHANGED], false),
        (&[PHASE_ENDED], true),
        (&[PHASE_CANCELLED], true),
    ];
    for name in ["row-1", "menu", "long"] {
        let at = page.center(name);
        for (action, kind) in [(MAGNIFY, TOUCH), (ROTATE, TOUCH), (MAGNIFY, PEN)] {
            for (phases, holds) in steps {
                let which = format!("{name}, {action}, {kind}, {phases:?}");
                page.give("holds", Value::Int(0), true);
                page.give("taps", Value::Int(0), true);
                page.contact(DOWN, TOUCH, 9, (200.0, 300.0));
                page.contact(DOWN, kind, FINGER, at);
                page.wait(0.3);
                assert!(!held(&page), "{which}");
                phases.iter().for_each(|&phase| gesture(&mut page, action, phase));
                assert_eq!(page.view.next() < f64::INFINITY, holds, "{which}: whether it still waits");
                page.wait(1.0);
                assert_eq!(held(&page), holds, "{which}");
                page.contact(UP, kind, FINGER, at);
                assert_eq!(page.int("taps"), i64::from(!holds), "{which}: without a hold it is a tap");
                page.contact(UP, TOUCH, 9, (200.0, 300.0));
                gesture(&mut page, action, PHASE_ENDED);
                page.wait(1.0);
            }
        }
        page.contact(DOWN, TOUCH, FINGER, at);
        page.wait(0.4);
        assert!(held(&page), "{name}: the next press waits again");
        gesture(&mut page, MAGNIFY, PHASE_BEGAN);
        assert!(held(&page), "{name}: a pinch undoes no hold");
        gesture(&mut page, MAGNIFY, PHASE_ENDED);
        page.contact(UP, TOUCH, FINGER, at);
        page.wait(1.0);
    }
    page.give("holds", Value::Int(0), true);
    let at = page.center("long");
    page.send(DOWN, LEFT, at);
    gesture(&mut page, MAGNIFY, PHASE_BEGAN);
    page.wait(0.4);
    assert_eq!(page.int("holds"), 1, "the mouse's long press goes on");
}

#[test]
fn a_press_with_the_id_of_a_kept_finger_begins_anew() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-1");
    let next = page.center("row-3");
    page.finger(DOWN, at);
    page.wait(0.4);
    assert_eq!(page.kept(), Some(FINGER));
    let r = page.finger(DOWN, next);
    assert_eq!(r.flags & (USED | KEEPS), USED);
    assert_eq!((is_lifted(&page, "row-1"), page.kept()), (false, None), "the app told no end of the last press");
    page.wait(0.2);
    page.finger(UP, next);
    assert_eq!((&*ran(&page), page.int("taps"), page.kept()), ("[]", 1, None));
    page.finger(DOWN, next);
    page.wait(0.4);
    page.escape();
    page.wait(1.0);
    page.finger(DOWN, next);
    assert_eq!(page.kept(), None, "after a drag that ended first, too");
}

#[test]
fn a_pen_s_side_button_ends_no_drag() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-1");
    page.contact(DOWN, PEN, FINGER, at);
    page.wait(0.4);
    for action in [DOWN, UP] {
        let p = Pointer { action, kind: PEN, id: FINGER, button: RIGHT, x: at.0, y: at.1, ..Pointer::default() };
        page.view.pointer(&Pointer { time: page.now, ..p });
        page.update();
        assert_eq!((is_lifted(&page, "row-1"), page.kept()), (true, Some(FINGER)), "{action}");
    }
    page.contact(MOVE, PEN, FINGER, (at.0, at.1 + 50.0));
    page.contact(UP, PEN, FINGER, (at.0, at.1 + 50.0));
    assert_eq!((ran(&page).as_str(), page.kept()), ("[[0, 1]]", None));
}

#[test]
fn a_mouse_with_the_id_of_a_kept_finger_takes_nothing_from_it() {
    let mut page = Page::open(REORDER);
    let (at, next) = (page.center("row-1"), page.center("row-3"));
    page.finger(DOWN, at);
    page.wait(0.4);
    for action in [MOVE, UP, CANCEL] {
        page.contact(action, MOUSE, FINGER, next);
        assert_eq!((is_lifted(&page, "row-1"), &*ran(&page), page.kept()), (true, "[]", Some(FINGER)), "{action}");
    }
    page.contact(DOWN, MOUSE, FINGER, next);
    assert_eq!((is_lifted(&page, "row-1"), page.kept()), (false, Some(FINGER)), "as any other press");
    page.contact(UP, MOUSE, FINGER, next);
    assert_eq!(page.kept(), Some(FINGER));
    page.finger(UP, at);
    assert_eq!(page.kept(), None);
}

#[test]
fn a_cancel_ends_only_the_press_of_its_own_pointer() {
    let view = r#"Rectangle().frame(width: 200, height: 40).id("view")"#;
    let tapped = in_page(&format!(
        "state longs = 0\nstate menus: [int] = []\nVStack {{ {view}.onLongPress {{ longs = longs + 1 }}.onMenu {{ menus.append(1) }} }}"
    ));
    for (id, longs) in [(FINGER, 0), (9, 1)] {
        let mut page = Page::open(&tapped);
        let at = page.center("view");
        page.finger(DOWN, at);
        page.contact(CANCEL, TOUCH, id, at);
        page.wait(0.4);
        assert_eq!(page.int("longs"), longs, "pointer {id}");
        page.finger(UP, at);
        page.send(DOWN, RIGHT, at);
        page.contact(CANCEL, TOUCH, if id == FINGER { 0 } else { id }, at);
        page.send(UP, RIGHT, at);
        assert_eq!(menus(&page), if id == FINGER { "[]" } else { "[1]" }, "pointer {id}");
        let mut page = Page::open(REORDER);
        let at = page.center("row-1");
        page.finger(DOWN, at);
        page.contact(CANCEL, TOUCH, id, at);
        page.wait(0.4);
        assert_eq!(is_lifted(&page, "row-1"), id != FINGER, "pointer {id}");
    }
}

#[test]
fn a_pressed_row_that_is_no_longer_built_isn_t_lifted() {
    let inner = "for k in inner { Text(\"k\").frame(width: 200, height: 20).id(\"r\\(r)k\\(k)\") }.onMove { e => other = e.key }";
    let source = in_page(&format!(
        "state other = 0\nstate inner = [1, 2, 3]\nVStack {{ Text(\"\\(other)\")\nList(spacing: 0) {{ for r in range(100) {{ VStack {{ {inner} }} }} }}.frame(height: 160).id(\"list\") }}"
    ));
    for kind in [MOUSE, TOUCH] {
        let mut page = Page::open(&source);
        let (at, list) = (page.center("r1k1"), page.entry("list").1);
        page.contact(DOWN, kind, FINGER, at);
        page.view.scrolled(list, 3000.0, 3000.0);
        page.update();
        page.give("other", Value::Int(1), false);
        if kind == MOUSE {
            page.contact(MOVE, kind, FINGER, (at.0, at.1 + 20.0));
        }
        page.wait(0.4);
        assert_eq!((page.view.items().dragged().is_some(), page.kept()), (false, None), "{kind}");
    }
}

#[test]
fn a_mouse_lifts_by_moving_only_and_is_never_kept() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-1");
    page.send(DOWN, LEFT, at);
    assert_eq!(page.view.next(), f64::INFINITY);
    page.wait(1.0);
    assert_eq!((is_lifted(&page, "row-1"), page.kept()), (false, None));
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    assert_eq!((is_lifted(&page, "row-1"), page.kept()), (true, None));
    page.send(UP, LEFT, (at.0, at.1 + 50.0));
    assert_eq!((ran(&page).as_str(), page.kept()), ("[[0, 1]]", None));
}

#[test]
fn a_finger_the_answer_already_kept_is_not_kept_again() {
    let source = REORDER.replacen("state taps = 0", "state taps = 0\nstate dragged = 0", 1);
    let source = with_root(&source, ".onDrag { dragged = dragged + 1 }");
    let mut page = Page::open(&source);
    let at = page.center("row-1");
    let r = page.finger(DOWN, at);
    assert_eq!(r.flags & KEEPS, KEEPS, "for the drag around the list");
    page.wait(0.4);
    assert_eq!((is_lifted(&page, "row-1"), page.kept()), (true, None));
    page.finger(MOVE, (at.0, at.1 + 50.0));
    page.finger(UP, (at.0, at.1 + 50.0));
    assert_eq!((ran(&page).as_str(), page.int("dragged")), ("[[0, 1]]", 0));
    let mut page = Page::open(&source);
    page.gestures(0.0, 1.0);
    let at = page.center("row-1");
    page.finger(DOWN, at);
    page.finger(MOVE, (at.0, at.1 + 1.5));
    page.wait(0.4);
    assert_eq!((page.view.items().order().is_some(), page.kept()), (false, None), "that drag has begun");
}

#[test]
fn a_long_press_of_the_page_comes_before_lifting() {
    let mut page = Page::open(
        r#"component Page {
    state moved: [int] = []
    state held = 0

    VStack(spacing: 0) {
        for r in [1, 2, 3] {
            Text("row").frame(width: 100, height: 40).id("row-\(r)").onLongPress { held = held + 1 }
        }.onMove { e => moved.append(e.key) }
    }
}"#,
    );
    let at = page.center("row-1");
    page.finger(DOWN, at);
    page.wait(0.4);
    assert_eq!((page.int("held"), is_lifted(&page, "row-1"), page.kept()), (1, false, None));
    page.finger(MOVE, (at.0, at.1 + 50.0));
    page.wait(1.0);
    page.finger(UP, (at.0, at.1 + 50.0));
    assert_eq!((page.get("moved").text().as_str(), page.int("held")), ("[]", 1));
}

#[test]
fn a_finger_lifts_no_row_where_the_mouse_lifts_none() {
    let rows = |row: &str, around: &str| {
        in_page(&format!(
            r#"    state moved: [int] = []
    state on = false
    state name = ""

    VStack(spacing: 0) {{
        for r in [1, 2, 3] {{ {row} }}.onMove {{ e => moved.append(e.key) }}
    }}{around}"#
        ))
    };
    let plain = r#"Rectangle().frame(width: 200, height: 40).id("at-\(r)")"#;
    for (row, around, lifts) in [
        (plain, "", true),
        (plain, ".disabled(true)", false),
        (r#"Rectangle().frame(width: 200, height: 40).id("at-\(r)").movable(r != 2)"#, "", false),
        (r#"HStack { Toggle($on).id("at-\(r)") }"#, "", false),
        (r#"HStack { TextField($name, placeholder: "Name").id("at-\(r)") }"#, "", false),
        (r#"HStack { Rectangle().frame(width: 40, height: 40).id("at-\(r)").onDrag { on = true } }"#, "", false),
        (r#"Text { Span("a link that is long").link("https://a.b") }.id("at-\(r)")"#, "", false),
    ] {
        let mut page = Page::open(&rows(row, around));
        let at = page.center("at-2");
        page.finger(DOWN, at);
        page.wait(0.4);
        assert_eq!(page.view.items().order().is_some(), lifts, "{row} {around}");
        assert_eq!(page.kept(), lifts.then_some(FINGER), "{row} {around}");
        page.finger(UP, at);
        assert_eq!(page.kept(), None);
    }
    let mut page = Page::open(&rows(plain, ""));
    let at = page.center("at-2");
    let p = Pointer { action: DOWN, kind: TOUCH, x: at.0, y: at.1, taken: true, time: page.now, ..Pointer::default() };
    page.view.pointer(&p);
    page.wait(0.4);
    assert_eq!((page.view.items().order().is_some(), page.kept()), (false, None), "an element of the app's took it");
}

#[test]
fn a_row_that_can_no_longer_move_when_the_hold_is_due_taps() {
    let source = REORDER.replacen("VStack(spacing: 0) {", "state locked = 0\nVStack(spacing: 0) {", 1).replacen(
        ".movable(r.id != 5)",
        ".movable(r.id != locked)",
        1,
    );
    for updated in [true, false] {
        let mut page = Page::open(&source);
        let at = page.center("row-2");
        page.finger(DOWN, at);
        page.give("locked", Value::Int(2), updated);
        page.wait(0.4);
        assert_eq!((is_lifted(&page, "row-2"), page.kept()), (false, None), "updated {updated}");
        page.finger(UP, at);
        assert_eq!((page.int("taps"), ran(&page).as_str()), (1, "[]"), "updated {updated}");
    }
}

#[test]
fn a_list_that_changes_around_a_finger_moves_the_row_it_holds() {
    for updated in [true, false] {
        for early in [true, false] {
            let mut page = Page::open(REORDER);
            let at = page.center("row-2");
            page.finger(DOWN, at);
            if early {
                page.give("rows", numbered(&[9, 1, 2, 3, 4, 5]), updated);
            }
            page.wait(0.4);
            assert!(is_lifted(&page, "row-2"), "early {early}, updated {updated}");
            page.finger(MOVE, (at.0, at.1 + 50.0));
            if !early {
                page.give("rows", numbered(&[9, 1, 2, 3, 4, 5]), updated);
            }
            page.finger(UP, (at.0, at.1 + 50.0));
            let moved = match (early, updated) {
                (true, false) => ("[]", "9 1 2 3 4 5"),
                _ => ("[[2, 3]]", "9 1 3 2 4 5"),
            };
            assert_eq!((&*ran(&page), &*order(&page)), moved, "a row more, early {early}, updated {updated}");
        }
        let mut page = Page::open(REORDER);
        let at = page.center("row-2");
        page.finger(DOWN, at);
        page.wait(0.4);
        page.give("rows", numbered(&[1, 3, 4, 5]), updated);
        page.wait(0.1);
        assert_eq!((page.view.items().order().is_some(), page.kept()), (false, Some(FINGER)), "its row is gone");
        page.finger(MOVE, (at.0, at.1 + 50.0));
        page.finger(UP, (at.0, at.1 + 50.0));
        assert_eq!((&*ran(&page), &*order(&page), page.kept()), ("[]", "1 3 4 5", None), "{updated}");
    }
}

#[test]
fn a_finger_that_ends_a_drag_leaves_nothing_hovered() {
    let source = REORDER.replacen("state taps = 0", "state taps = 0\nstate over: [string] = []", 1).replacen(
        ".onTap { taps = taps + 1 }",
        ".background(.clear, hover: #ff0000).onHover { e => over.append(\"\\(r.id) \\(e.inside)\") }",
        1,
    );
    for last in [UP, CANCEL] {
        let mut page = Page::open(&source);
        let at = page.center("row-1");
        page.finger(DOWN, at);
        page.wait(0.4);
        page.finger(MOVE, (at.0, at.1 + 50.0));
        page.finger(last, (at.0, at.1 + 50.0));
        page.wait(1.0);
        assert_eq!(page.get("over").text(), "[1 true, 1 false]", "{last}");
        for id in 1..=5 {
            assert_eq!(page.look(&format!("row-{id}")).flags & IS_HOVERED, 0, "{last}, row {id}");
        }
    }
}

#[test]
fn a_mouse_that_leaves_while_a_finger_waits_does_not_stop_it() {
    let mut page = Page::open(GLIDING);
    let list = page.entry("scroll").1;
    page.scroll(list, 400.0);
    let at = page.center("row-12");
    page.finger(DOWN, at);
    page.finger(MOVE, (at.0, at.1 + 2.0));
    page.send(LEAVE, LEFT, (-1.0, -1.0));
    page.wait(0.4);
    assert_eq!((is_lifted(&page, "row-12"), page.kept()), (true, Some(FINGER)));
    page.finger(MOVE, (at.0, 599.0));
    assert_eq!(speeds(&mut page, list), [1453], "it still finds the ends of the list");
    page.finger(UP, (at.0, 599.0));
    assert_eq!(speeds(&mut page, list), [0]);
}

#[test]
fn a_held_finger_near_the_end_of_a_list_glides_it_at_once() {
    let mut page = Page::open(GLIDING);
    let list = page.entry("scroll").1;
    let at = (100.0, 590.0);
    page.finger(DOWN, at);
    page.wait(0.3);
    assert!(speeds(&mut page, list).is_empty());
    page.wait(0.1);
    let started = speeds(&mut page, list);
    assert!(started.len() == 1 && started[0] > 500, "{started:?}");
    page.glide(1.0);
    page.finger(UP, at);
    assert_eq!(page.kept(), None);
    let moved = page.get("ran");
    let moved = moved.as_list().unwrap()[0].as_list().unwrap();
    assert!(moved[0] == Value::Int(14) && moved[1].as_int().unwrap() > 20, "{moved:?}");
}

#[test]
fn a_mouse_that_moves_while_a_finger_waits_does_not_move_its_list() {
    for (y, mouse, glides) in [(300.0, 20.0, false), (300.0, 590.0, false), (590.0, 300.0, true)] {
        let mut page = Page::open(GLIDING);
        let list = page.entry("scroll").1;
        page.scroll(list, 400.0);
        page.glides();
        page.finger(DOWN, (100.0, y));
        page.send(MOVE, LEFT, (100.0, mouse));
        page.wait(0.4);
        assert_eq!(page.kept(), Some(FINGER));
        assert_eq!(speeds(&mut page, list).iter().any(|&s| s > 500), glides, "finger at {y}, mouse at {mouse}");
        page.finger(MOVE, (100.0, y + 1.0));
        assert_eq!(speeds(&mut page, list), [] as [i64; 0], "finger at {y}, mouse at {mouse}");
    }
}

#[test]
fn a_hold_that_is_due_is_found_without_an_update() {
    let mut page = Page::open(REORDER);
    let at = page.center("row-1");
    page.finger(DOWN, at);
    page.now += 0.4;
    page.view.advance(page.now);
    assert_eq!(page.kept(), Some(FINGER));
    assert!(page.view.needs_update());
    page.update();
    assert!(is_lifted(&page, "row-1"));
}

const HANDLES: &str = r##"type Row { id: int }

component Page {
    state rows = [Row(id: 1), Row(id: 2), Row(id: 3), Row(id: 4), Row(id: 5)]
    state ran: [[int]] = []
    state taps = 0
    state on = false
    func place(id: int?) -> int = id == nil ? rows.count() : rows.findIndex(row => row.id == id)

    VStack(spacing: 0) {
        for r in rows key r.id {
            HStack(spacing: 0) {
                Text("row \(r.id)").frame(width: 160, height: 40).id("row-\(r.id)")
                Rectangle().frame(width: 40, height: 40).moveHandle().id("grip-\(r.id)")
            }.movable(r.id != 5).onTap { taps = taps + 1 }
        }.onMove { e =>
            let from = place(e.key)
            let before = place(e.before)
            ran.append([from, before > from ? before - 1 : before])
            rows.move(from: from, before: before)
        }
    }
}"##;

fn lifts(page: &Page) -> bool {
    page.view.items().order().is_some()
}

#[test]
fn only_a_handle_lifts_a_row_that_has_one() {
    let mut page = Page::open(HANDLES);
    let at = page.center("row-2");
    let r = page.send(DOWN, LEFT, at);
    assert_eq!(r.flags & (USED | KEEPS), USED, "for the tap");
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    assert!(!lifts(&page));
    page.send(UP, LEFT, (at.0, at.1 + 50.0));
    for kind in [TOUCH, PEN] {
        page.contact(DOWN, kind, FINGER, at);
        page.wait(1.0);
        assert_eq!((lifts(&page), page.kept()), (false, None));
        page.contact(UP, kind, FINGER, at);
    }
    assert_eq!((page.int("taps"), ran(&page).as_str()), (2, "[]"));
    let at = page.center("grip-2");
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0, at.1 + 50.0));
    assert!(is_lifted(&page, "row-2"));
    page.send(UP, LEFT, (at.0, at.1 + 50.0));
    assert_eq!((page.int("taps"), ran(&page).as_str()), (2, "[[1, 2]]"));
}

#[test]
fn a_finger_on_a_handle_is_the_pages_from_the_press_and_lifts_by_moving() {
    for kind in [TOUCH, PEN] {
        let mut page = Page::open(HANDLES);
        let at = page.center("grip-2");
        let r = page.contact(DOWN, kind, FINGER, at);
        assert_eq!(r.flags & (USED | KEEPS), USED | KEEPS);
        assert_eq!(page.view.next(), f64::INFINITY, "it waits for no hold");
        page.contact(MOVE, kind, FINGER, (at.0, at.1 + 2.5));
        assert!(!lifts(&page), "within the drag distance");
        let r = page.contact(MOVE, kind, FINGER, (at.0, at.1 + 50.0));
        assert_eq!((r.flags & KEEPS, is_lifted(&page, "row-2"), page.kept()), (KEEPS, true, None));
        page.contact(UP, kind, FINGER, (at.0, at.1 + 50.0));
        assert_eq!((page.int("taps"), ran(&page).as_str(), page.kept()), (0, "[[1, 2]]", None));
        let at = page.center("grip-1");
        page.contact(DOWN, kind, FINGER, at);
        page.wait(1.0);
        assert!(!lifts(&page), "holding it still doesn't lift");
        page.contact(UP, kind, FINGER, at);
        assert_eq!((page.int("taps"), ran(&page).as_str()), (1, "[[1, 2]]"));
    }
}

#[test]
fn a_handle_that_can_lift_nothing_leaves_the_finger_to_the_list() {
    let still = HANDLES.replacen(".movable(r.id != 5)", ".movable(false)", 1);
    let control = HANDLES.replacen(
        r#"Rectangle().frame(width: 40, height: 40).moveHandle().id("grip-\(r.id)")"#,
        r#"HStack { Toggle($on).id("grip-\(r.id)") }.moveHandle()"#,
        1,
    );
    let across = HANDLES.replacen("VStack(spacing: 0)", "HStack(spacing: 0)", 1);
    let alone = in_page(r#"Rectangle().frame(width: 40, height: 40).moveHandle().id("grip-2")"#);
    for source in [still, with_root(HANDLES, ".disabled(true)"), control, across, alone] {
        let mut page = Page::open(&source);
        let at = page.center("grip-2");
        let r = page.finger(DOWN, at);
        assert_eq!(r.flags & KEEPS, 0, "{source}");
        page.finger(MOVE, (at.0, at.1 + 50.0));
        assert_eq!((lifts(&page), page.kept()), (false, None), "{source}");
    }
}

#[test]
fn a_row_with_no_handle_right_now_lifts_from_anywhere() {
    let grip = "Rectangle().frame(width: 40, height: 40).moveHandle()";
    for (written, lifted) in [
        ("Rectangle().frame(width: 40, height: 40).moveHandle(r.id != 2)", true),
        ("if r.id != 2 { Rectangle().frame(width: 40, height: 40).moveHandle() }", true),
        ("Rectangle().frame(width: 40, height: 40).moveHandle().hidden(r.id == 2)", false),
        ("Rectangle().frame(width: 40, height: 40).moveHandle().disabled(r.id == 2)", false),
    ] {
        let source = HANDLES.replacen(&format!(r#"{grip}.id("grip-\(r.id)")"#), written, 1);
        assert_ne!(source, HANDLES);
        let mut page = Page::open(&source);
        for (row, lifted) in [("row-2", lifted), ("row-3", false)] {
            let at = page.center(row);
            page.finger(DOWN, at);
            page.wait(0.4);
            assert_eq!((is_lifted(&page, row), page.kept().is_some()), (lifted, lifted), "{row} with {written}");
            page.finger(UP, at);
            page.wait(1.0);
        }
    }
}

#[test]
fn a_handle_lifts_the_nearest_row_that_moves() {
    let page = |outer: &str, stack: &str, inner: &str| {
        Page::open(&in_page(&format!(
            r#"state ran: [string] = []
VStack(spacing: 0) {{
    for g in [1, 2, 3] {{
        VStack(spacing: 0) {{
            Rectangle().frame(width: 100, height: 20){outer}.id("group-\(g)")
            {stack}(spacing: 0) {{
                for p in [1, 2] {{
                    Rectangle().frame(width: 100, height: 20).moveHandle().id("part-\(g)-\(p)")
                }}{inner}
            }}
        }}
    }}.onMove {{ e => ran.append("group \(e.key) before \(e.before ?? 0)") }}
}}"#
        )))
    };
    let dragged = |mut page: Page, name: &str, by: f64| {
        let at = page.center(name);
        page.finger(DOWN, at);
        page.finger(MOVE, (at.0, at.1 + by));
        page.finger(UP, (at.0, at.1 + by));
        ran(&page)
    };
    let moves = r#".onMove { e => ran.append("part \(e.key) before \(e.before ?? 0)") }"#;
    assert_eq!(dragged(page("", "VStack", moves), "part-1-1", 25.0), "[part 1 before 0]");
    assert_eq!(dragged(page("", "VStack", ""), "part-1-1", 70.0), "[group 1 before 3]");
    assert_eq!(dragged(page(".moveHandle()", "VStack", moves), "group-1", 70.0), "[group 1 before 3]");
    for (stack, pressed) in [("VStack", "group-1"), ("HStack", "group-1"), ("HStack", "part-1-1")] {
        let mut page = page("", stack, moves);
        let at = page.center(pressed);
        let r = page.finger(DOWN, at);
        page.wait(0.4);
        let seen = (r.flags & KEEPS, lifts(&page), page.kept());
        assert_eq!(seen, (0, true, Some(FINGER)), "{pressed} in {stack}: the group has no handle of its own");
        page.finger(MOVE, (at.0, at.1 + 70.0));
        page.finger(UP, (at.0, at.1 + 70.0));
        assert_eq!(ran(&page), "[group 1 before 3]");
    }
}

#[test]
fn a_handle_works_under_what_only_shows_and_as_a_whole_row() {
    let covered = HANDLES.replacen(
        "Rectangle().frame(width: 40, height: 40).moveHandle()",
        "ZStack { Rectangle().frame(width: 40, height: 40).moveHandle()\nRectangle().frame(width: 40, height: 40) }",
        1,
    );
    let whole = HANDLES.replacen("}.movable(r.id != 5)", "}.moveHandle().movable(r.id != 5)", 1);
    for (source, name) in [(covered, "grip-2"), (whole, "row-2")] {
        let mut page = Page::open(&source);
        let at = page.center(name);
        assert_eq!(page.finger(DOWN, at).flags & KEEPS, KEEPS, "{source}");
        page.finger(MOVE, (at.0, at.1 + 50.0));
        assert!(is_lifted(&page, "row-2"), "{source}");
    }
}

#[test]
fn a_second_finger_can_lift_by_a_handle_while_the_first_is_kept() {
    let source = HANDLES.replacen(".moveHandle()", ".moveHandle(r.id == 3)", 1);
    let mut page = Page::open(&source);
    let at = page.center("row-1");
    page.finger(DOWN, at);
    page.wait(0.4);
    assert_eq!((is_lifted(&page, "row-1"), page.kept()), (true, Some(FINGER)));
    page.escape();
    page.wait(1.0);
    let grip = page.center("grip-3");
    assert_eq!(page.contact(DOWN, TOUCH, 9, grip).flags & KEEPS, KEEPS);
    page.contact(MOVE, TOUCH, 9, (grip.0, grip.1 - 50.0));
    assert_eq!((is_lifted(&page, "row-3"), page.kept()), (true, Some(FINGER)));
    page.contact(UP, TOUCH, 9, (grip.0, grip.1 - 50.0));
    assert_eq!((ran(&page).as_str(), page.kept()), ("[[2, 1]]", Some(FINGER)));
    page.finger(UP, at);
    assert_eq!(page.kept(), None);
}

const MENUS: &str = r##"type Row { id: int }

component Page {
    state rows = [Row(id: 1), Row(id: 2), Row(id: 3), Row(id: 4), Row(id: 5)]
    state ran: [[int]] = []
    state taps = 0
    state menus: [[number]] = []
    state shown = true
    func place(id: int?) -> int = id == nil ? rows.count() : rows.findIndex(row => row.id == id)

    VStack(spacing: 0) {
        if shown {
            for r in rows key r.id {
                Text("row \(r.id)").frame(width: 200, height: 40).movable(r.id != 5)
                    .id("row-\(r.id)").onTap { taps = taps + 1 }.onMenu { e => menus.append([r.id, e.x, e.y]) }
            }.onMove { e =>
                let from = place(e.key)
                let before = place(e.before)
                ran.append([from, before > from ? before - 1 : before])
                rows.move(from: from, before: before)
            }
        }
        Text("after").frame(width: 200, height: 40).id("after")
    }
}"##;

fn menus(page: &Page) -> String {
    page.get("menus").text()
}

fn holding(source: &str, row: &str) -> (Page, (f64, f64)) {
    let mut page = Page::open(source);
    let at = page.center(row);
    page.finger(DOWN, at);
    page.wait(0.4);
    (page, at)
}

#[test]
fn a_row_that_can_move_opens_its_menu_when_a_still_hold_ends() {
    for kind in [TOUCH, PEN] {
        let mut page = Page::open(MENUS);
        let (_, id) = page.entry("row-2");
        let c = page.view.corners(id, f64::INFINITY).unwrap()[0];
        let at = (c.0 + 7.0, c.1 + 5.0);
        page.contact(DOWN, kind, FINGER, at);
        page.wait(0.4);
        assert_eq!((is_lifted(&page, "row-2"), page.kept()), (true, Some(FINGER)), "{kind}");
        page.wait(1.0);
        assert_eq!(menus(&page), "[]", "{kind}: not while it is held");
        page.contact(MOVE, kind, FINGER, (at.0 + 2.0, at.1 - 2.0));
        let r = page.contact(UP, kind, FINGER, (at.0 + 2.0, at.1 - 2.0));
        assert_eq!(r.flags & USED, USED, "{kind}");
        assert_eq!(menus(&page), "[[2, 7, 5]]", "{kind}: where it went down");
        assert_eq!((is_lifted(&page, "row-2"), page.kept()), (false, None), "{kind}");
        assert_eq!((&*ran(&page), &*order(&page), page.int("taps")), ("[]", "1 2 3 4 5", 0), "{kind}");
        page.wait(1.0);
        assert_eq!(menus(&page), "[[2, 7, 5]]", "{kind}: once");
    }
}

#[test]
fn a_finger_may_move_ten_points_during_a_hold_and_the_mouse_two() {
    let held = r#"component Page {
    state held = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 60).id("row-2").onLongPress { held = held + 1 }
    }.justify(.center)
}"#;
    let menu = r#"component Page {
    state held = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle().frame(width: 100, height: 60).id("row-2").onMenu { held = held + 1 }
    }.justify(.center)
}"#;
    for (kind, slop) in [(TOUCH, 10.0), (PEN, 10.0), (MOUSE, 2.0)] {
        for (by, holds) in [(slop, true), (slop + 0.1, false)] {
            for (x, y) in [(by, 0.0), (-by, 0.0), (0.0, by), (0.0, -by), (by, -by)] {
                for (name, source) in [("a long press", held), ("a menu", menu), ("a row", MENUS)] {
                    if kind == MOUSE && name != "a long press" {
                        continue;
                    }
                    let mut page = Page::open(source);
                    let at = page.center("row-2");
                    page.contact(DOWN, kind, FINGER, at);
                    page.contact(MOVE, kind, FINGER, (at.0 + x, at.1 + y));
                    page.contact(MOVE, kind, FINGER, at);
                    page.wait(0.4);
                    let ran = if name == "a row" { is_lifted(&page, "row-2") } else { page.int("held") == 1 };
                    assert_eq!(ran, holds, "{name}, kind {kind}, moved by {x}, {y}");
                }
            }
        }
    }
}

#[test]
fn a_row_lifts_from_where_the_finger_is_at_the_hold() {
    let low = MENUS.replacen("height: 40", "height: 6", 1);
    for (source, by, opened) in [
        (MENUS, 9.0, "[[2, 100, 20]]"),
        (MENUS, -9.0, "[[2, 100, 20]]"),
        (&*low, 9.0, "[[2, 100, 3]]"),
        (&*low, -9.0, "[[2, 100, 3]]"),
    ] {
        let mut page = Page::open(source);
        let at = page.center("row-2");
        let to = (at.0 + 6.0, at.1 + by);
        page.finger(DOWN, at);
        page.finger(MOVE, to);
        page.wait(0.4);
        assert!(is_lifted(&page, "row-2"), "{by}");
        page.wait(1.0);
        assert_eq!(page.center("row-2"), at, "{by}: the row stays where it was");
        page.finger(MOVE, (to.0, to.1 + 2.5));
        page.finger(UP, (to.0, to.1 + 2.5));
        assert_eq!((&*menus(&page), &*ran(&page)), (opened, "[]"), "{by}");
        page.finger(DOWN, at);
        page.finger(MOVE, to);
        page.wait(0.4);
        page.finger(MOVE, (to.0, to.1 + 3.0));
        page.finger(UP, (to.0, to.1 + 3.0));
        assert_eq!(menus(&page), opened, "{by}: it moved the drag distance since the hold");
    }
}

#[test]
fn a_hold_that_moves_the_drag_distance_opens_no_menu() {
    for (by, back) in [((0.0, 3.0), false), ((3.0, 0.0), true), ((0.0, -50.0), true), ((0.0, 50.0), false)] {
        let (mut page, at) = holding(MENUS, "row-2");
        let to = (at.0 + by.0, at.1 + by.1);
        page.finger(MOVE, to);
        page.finger(UP, if back { at } else { to });
        let moved = if by.1 == 50.0 { "[[1, 2]]" } else { "[]" };
        assert_eq!((&*menus(&page), &*ran(&page)), ("[]", moved), "{by:?} {back}");
        let (mut page, at) = holding(MENUS, "row-2");
        page.finger(UP, (at.0 + by.0, at.1 + by.1));
        let moved = if by.1 == -50.0 { "[[1, 0]]" } else { moved };
        assert_eq!((&*menus(&page), &*ran(&page)), ("[]", moved), "{by:?} at the release");
    }
    let mut page = Page::open(MENUS);
    page.gestures(0.0, 20.0);
    let at = page.center("row-2");
    page.finger(DOWN, at);
    page.wait(0.4);
    page.finger(MOVE, (at.0, at.1 + 19.0));
    page.finger(UP, at);
    assert_eq!(menus(&page).matches('[').count(), 2, "the app's distance is 20");
    page.gestures(0.0, 100.0);
    page.finger(DOWN, at);
    page.wait(0.4);
    page.finger(UP, (at.0, at.1 + 50.0));
    assert_eq!((menus(&page).matches('[').count(), &*ran(&page)), (2, "[[1, 2]]"), "a row that took another place");
}

#[test]
fn a_menu_that_went_or_was_disabled_while_its_row_was_held_does_not_open() {
    let row = "Text(\"row \\(r.id)\").frame(width: 200, height: 40).movable(r.id != 5)";
    let menu = ".onTap { taps = taps + 1 }.onMenu { e => menus.append([r.id, e.x, e.y]) }";
    let name = "\n                    .id(\"row-\\(r.id)\")";
    assert!(MENUS.contains(&format!("{row}{name}{menu}")));
    let inside = |inner: &str| {
        MENUS.replacen(&format!("{row}{name}{menu}"), inner, 1).replacen("state taps", "state on = true\nstate taps", 1)
    };
    let plain = "Rectangle().frame(width: 200, height: 40).id(\"row-\\(r.id)\")";
    let disabled = inside(&format!("VStack {{ {plain}{menu}.disabled(!on) }}"));
    let gone = inside(&format!("ZStack {{ Rectangle().frame(width: 200, height: 40)\nif on {{ {plain}{menu} }} }}"));
    for (name, source) in [("disabled", disabled), ("gone", gone)] {
        for on in [true, false] {
            let (mut page, at) = holding(&source, "row-2");
            page.give("on", Value::Bool(on), true);
            assert!(page.view.items().order().is_some(), "{name}: the row stays lifted");
            page.finger(UP, at);
            assert_eq!(menus(&page).matches('[').count(), 1 + usize::from(on), "{name} {on}");
        }
    }
}

#[test]
fn a_row_that_went_before_the_hold_was_due_leaves_it_to_the_menu_around_the_list() {
    let source = MENUS.replacen(".onMenu { e => menus.append([r.id, e.x, e.y]) }", "", 1);
    let source = with_root(&source, ".onMenu { menus.append([0]) }");
    for updated in [true, false] {
        let mut page = Page::open(&source);
        let at = page.center("row-2");
        page.finger(DOWN, at);
        page.give("shown", Value::Bool(false), updated);
        page.wait(0.4);
        assert_eq!((&*menus(&page), page.kept()), ("[[0]]", Some(FINGER)), "updated {updated}");
        page.finger(UP, at);
        assert_eq!((&*menus(&page), page.kept(), page.int("taps")), ("[[0]]", None, 0), "updated {updated}");
    }
}

#[test]
fn a_row_that_can_no_longer_move_when_the_hold_is_due_opens_its_menu_then() {
    let source = MENUS.replacen("state taps", "state locked = 0\nstate taps", 1);
    let mut page = Page::open(&source.replacen("movable(r.id != 5)", "movable(r.id != locked)", 1));
    let at = page.center("row-2");
    page.finger(DOWN, at);
    page.give("locked", Value::Int(2), true);
    page.wait(0.4);
    assert_eq!((menus(&page).matches('[').count(), is_lifted(&page, "row-2")), (2, false));
    page.finger(UP, at);
    assert_eq!((menus(&page).matches('[').count(), page.int("taps")), (2, 0));
}

#[test]
fn what_ends_a_hold_opens_no_menu() {
    type Ends = fn(&mut Page, (f64, f64));
    let ends: [(&str, Ends); 5] = [
        ("Escape", |page, _| page.escape()),
        ("a cancel", |page, at| {
            page.finger(CANCEL, at);
        }),
        ("a second finger", |page, _| {
            page.contact(DOWN, TOUCH, 9, (300.0, 500.0));
        }),
        ("the list went", |page, _| page.give("shown", Value::Bool(false), true)),
        ("a reload", |page, _| page.reload(MENUS)),
    ];
    for (name, end) in ends {
        let (mut page, at) = holding(MENUS, "row-2");
        end(&mut page, at);
        page.finger(UP, at);
        page.wait(1.0);
        assert_eq!((&*menus(&page), &*ran(&page), page.int("taps")), ("[]", "[]", 0), "{name}");
        assert_eq!(page.kept(), None, "{name}");
    }
}

#[test]
fn a_menu_around_the_list_does_not_open_for_a_held_row_that_went() {
    let source = MENUS.replacen(".onMenu { e => menus.append([r.id, e.x, e.y]) }", "", 1);
    let source = with_root(&source, ".onMenu { menus.append([0]) }");
    for updates in [1, 2] {
        let (mut page, at) = holding(&source, "row-2");
        page.give("shown", Value::Bool(false), false);
        for _ in 0..updates {
            page.view.update(page.now);
        }
        page.finger(UP, at);
        assert_eq!((&*menus(&page), page.kept(), page.int("taps")), ("[]", None, 0), "{updates} updates");
    }
}

#[test]
fn a_menu_that_waited_in_a_cancelled_drag_does_not_open_after_the_next_one() {
    let (mut page, at) = holding(MENUS, "row-2");
    page.escape();
    page.finger(UP, at);
    page.wait(1.0);
    page.send(DOWN, LEFT, at);
    page.send(MOVE, LEFT, (at.0 + 10.0, at.1));
    page.send(MOVE, LEFT, at);
    assert!(is_lifted(&page, "row-2"));
    page.send(UP, LEFT, at);
    assert_eq!((&*menus(&page), &*ran(&page), page.int("taps")), ("[]", "[]", 0));
}

#[test]
fn a_menu_waits_for_the_release_only_where_a_row_lifts() {
    let locked = MENUS.replacen(".movable(r.id != 5)", ".movable(r.id != 2)", 1);
    let across = MENUS.replacen("VStack(spacing: 0)", "HStack(spacing: 0)", 1);
    let moves = MENUS.find(".onMove {").unwrap();
    let after = MENUS[moves..].find("\n            }").unwrap() + moves + "\n            }".len();
    let still = format!("{}{}", &MENUS[..moves], &MENUS[after..]);
    for (name, source) in [("a row that can't move", locked), ("rows across", across), ("no onMove", still)] {
        let (mut page, at) = holding(&source, "row-2");
        assert_eq!(menus(&page).matches('[').count(), 2, "{name}: at the hold");
        assert_eq!((page.view.items().order().is_some(), page.kept()), (false, Some(FINGER)), "{name}");
        page.finger(MOVE, (at.0, at.1 + 50.0));
        assert_eq!(page.kept(), Some(FINGER), "{name}: no list scrolls under the menu");
        page.finger(UP, (at.0, at.1 + 50.0));
        assert_eq!((menus(&page).matches('[').count(), page.int("taps"), page.kept()), (2, 0, None), "{name}");
        assert_eq!(ran(&page), "[]", "{name}");
    }
}

#[test]
fn a_row_with_a_handle_opens_its_menu_at_the_hold_and_its_handle_opens_none() {
    let source = HANDLES.replacen("state on = false", "state menus: [int] = []", 1);
    let source = source.replacen(".onTap {", ".onMenu { menus.append(r.id) }.onTap {", 1);
    let (mut page, at) = holding(&source, "row-2");
    assert_eq!((&*menus(&page), lifts(&page), page.kept()), ("[2]", false, Some(FINGER)));
    page.finger(UP, at);
    assert_eq!((&*menus(&page), page.int("taps")), ("[2]", 0));
    let (mut page, at) = holding(&source, "grip-2");
    assert_eq!((&*menus(&page), lifts(&page)), ("[]", false));
    page.finger(MOVE, (at.0, at.1 + 50.0));
    assert!(lifts(&page), "a hold on the handle doesn't stop the drag");
    page.finger(UP, (at.0, at.1 + 50.0));
    assert_eq!((&*menus(&page), &*ran(&page)), ("[]", "[[1, 2]]"));
    let mut page = Page::open(&source);
    page.send(DOWN, RIGHT, at);
    page.send(UP, RIGHT, at);
    assert_eq!(&*menus(&page), "[2]", "the right button opens it on the handle too");
}

#[test]
fn a_hold_on_a_handle_runs_no_long_press_and_no_menu() {
    let grip = r#"Rectangle().frame(width: 40, height: 40).moveHandle().id("grip-\(r.id)")"#;
    let (long, menu) = (".onLongPress { held.append(r.id) }", ".onMenu { held.append(r.id) }");
    let inside = |what: &str| {
        format!(
            r#"VStack {{ Rectangle().frame(width: 40, height: 40){what}.id("grip-\(r.id)") }}.frame(width: 40, height: 40).moveHandle()"#
        )
    };
    let above = |what: &str| {
        format!(
            r#"ZStack {{ Rectangle().frame(width: 40, height: 40).moveHandle().id("grip-\(r.id)")
                Rectangle().frame(width: 40, height: 40){what} }}"#
        )
    };
    let under = |what: &str| {
        format!(
            r#"ZStack {{ Rectangle().frame(width: 40, height: 40){what}
                Rectangle().frame(width: 40, height: 40).moveHandle().id("grip-\(r.id)") }}"#
        )
    };
    let around = |what: &str| format!(r#"VStack {{ {grip} }}{what}"#);
    for what in [long, menu] {
        let cases = [
            ("on the row", HANDLES.replacen(".onTap {", &format!("{what}.onTap {{"), 1)),
            ("around the handle", HANDLES.replacen(grip, &around(what), 1)),
            ("under the handle", HANDLES.replacen(grip, &under(what), 1)),
            ("above the handle", HANDLES.replacen(grip, &above(what), 1)),
            ("in the handle", HANDLES.replacen(grip, &inside(what), 1)),
            ("on the handle", HANDLES.replacen(grip, &format!("{grip}{what}"), 1)),
        ];
        for (place, source) in cases {
            let source = source.replacen("state on = false", "state held: [int] = []", 1);
            assert_eq!(source.matches(what).count(), 1, "{place}");
            for kind in [MOUSE, TOUCH, PEN] {
                let name = format!("{what} {place}, kind {kind}");
                let mut page = Page::open(&source);
                let at = page.center("grip-2");
                let to = (at.0, at.1 + 50.0);
                page.contact(DOWN, kind, FINGER, at);
                page.wait(0.5);
                assert_eq!((page.get("held").text().as_str(), page.kept()), ("[]", None), "{name}");
                page.contact(MOVE, kind, FINGER, to);
                assert!(lifts(&page), "{name}");
                page.contact(UP, kind, FINGER, to);
                assert_eq!((page.get("held").text().as_str(), ran(&page).as_str()), ("[]", "[[1, 2]]"), "{name}");
                assert_eq!((page.int("taps"), page.kept()), (0, None), "{name}");

                let mut page = Page::open(&source);
                page.contact(DOWN, kind, FINGER, at);
                page.contact(MOVE, kind, FINGER, (at.0, at.1 + 5.0));
                assert!(lifts(&page), "{name}");
                page.wait(0.5);
                page.contact(UP, kind, FINGER, (at.0, at.1 + 5.0));
                assert_eq!(page.get("held").text(), "[]", "{name}: a drag before the hold");

                let mut page = Page::open(&source);
                let on = page.center("row-2");
                page.contact(DOWN, kind, FINGER, on);
                page.wait(0.5);
                let elsewhere = place == "on the row" && (kind != MOUSE || what == long);
                assert_eq!(page.get("held").text(), if elsewhere { "[2]" } else { "[]" }, "{name}: beside the handle");
            }
        }
    }
}

#[test]
fn a_long_press_and_a_menu_on_a_row_that_can_move_go_by_which_is_nearer() {
    let row = |inner: &str, outer: &str| {
        let text = "Text(\"row \\(r.id)\").frame(width: 200, height: 40).movable(r.id != 5)\n                    .id(\"row-\\(r.id)\").onTap { taps = taps + 1 }.onMenu { e => menus.append([r.id, e.x, e.y]) }";
        assert_eq!(MENUS.matches(text).count(), 1);
        let menus = MENUS.replacen("[[number]]", "[int]", 1);
        menus.replacen(
            text,
            &format!(
                "VStack {{ Text(\"row \\(r.id)\").frame(width: 200, height: 40).id(\"row-\\(r.id)\"){inner} }}{outer}"
            ),
            1,
        )
    };
    let (long, menu) = (".onLongPress { taps = taps + 1 }", ".onMenu { menus.append(r.id) }");
    for (inner, outer, runs_long) in [(long, menu, true), (menu, long, false), (&*format!("{long}{menu}"), "", true)] {
        let (mut page, at) = holding(&row(inner, outer), "row-2");
        assert_eq!((page.int("taps"), &*menus(&page)), (i64::from(runs_long), "[]"), "{inner} {outer}");
        assert_eq!(page.view.items().order().is_some(), !runs_long, "{inner} {outer}");
        page.finger(UP, at);
        let menu = if runs_long { "[]" } else { "[2]" };
        assert_eq!((page.int("taps"), &*menus(&page)), (i64::from(runs_long), menu), "{inner} {outer}");
    }
}

#[test]
fn a_finger_is_kept_only_when_its_menu_opens() {
    let view = "Rectangle().frame(width: 200, height: 40).onTap { taps = taps + 1 }.onMenu { menus.append(1) }";
    let disabled = format!("{view}.disabled(!on).id(\"view\")");
    let gone = format!("if on {{ {view}.id(\"view\") }}");
    for (name, inner, taps) in [("disabled", disabled, 1), ("gone", gone, 0)] {
        let source = in_page(&format!(
            "state on = true\nstate taps = 0\nstate menus: [int] = []\nScrollView {{ VStack {{ {inner}\nText(\"after\") }} }}"
        ));
        for on in [true, false] {
            let mut page = Page::open(&source);
            let at = page.center("view");
            page.finger(DOWN, at);
            page.give("on", Value::Bool(on), true);
            page.wait(0.4);
            let opened = if on { (Some(FINGER), "[1]") } else { (None, "[]") };
            assert_eq!((page.kept(), &*menus(&page)), opened, "{name} {on}");
            page.give("on", Value::Bool(true), true);
            page.finger(UP, at);
            assert_eq!(page.int("taps"), if on { 0 } else { taps }, "{name} {on}");
        }
    }
}

#[test]
fn a_second_finger_runs_no_long_press_around_a_nearer_menu() {
    let view = |inside: &str, around: &str| {
        in_page(&format!(
            "state longs = 0\nstate menus: [int] = []\nVStack {{ Rectangle().frame(width: 200, height: 40).id(\"first\").onMenu {{ menus.append(1) }}\nVStack {{ Rectangle().frame(width: 200, height: 40).id(\"second\"){inside} }}{around} }}"
        ))
    };
    let (menu, long) = (".onMenu { menus.append(2) }", ".onLongPress { longs = longs + 1 }");
    let cases = [(menu, long, "[2]", 0, 0), (long, menu, "[]", 1, 1)];
    for (inside, around, alone, longs_alone, longs) in cases {
        let source = view(inside, around);
        let (page, _) = holding(&source, "second");
        assert_eq!((&*menus(&page), page.int("longs")), (alone, longs_alone));
        let (mut page, _) = holding(&source, "first");
        let at = page.center("second");
        page.contact(DOWN, TOUCH, 9, at);
        page.wait(0.4);
        assert_eq!((&*menus(&page), page.int("longs")), ("[1]", longs), "beside a kept finger");
    }
}

#[test]
fn a_finger_on_an_element_of_the_app_or_beside_a_kept_one_opens_no_menu() {
    let still = MENUS.replacen(".movable(r.id != 5)", ".movable(false)", 1);
    let mut page = Page::open(&still);
    let at = page.center("row-2");
    let p = Pointer { action: DOWN, kind: TOUCH, x: at.0, y: at.1, taken: true, time: page.now, ..Pointer::default() };
    page.view.pointer(&p);
    page.wait(0.4);
    assert_eq!((&*menus(&page), page.kept()), ("[]", None));
    let (mut page, _) = holding(&still, "row-1");
    let at = page.center("row-3");
    page.contact(DOWN, TOUCH, 9, at);
    page.wait(0.4);
    page.contact(UP, TOUCH, 9, at);
    assert_eq!((menus(&page).matches('[').count(), page.kept()), (2, Some(FINGER)));
    assert_eq!(page.int("taps"), 1, "it taps, as a press without a hold");
}

#[test]
fn a_still_finger_near_the_end_of_a_list_glides_it_only_where_it_waits_for_no_menu() {
    let source = glides_a("Text(\"row \\(r)\").onMenu { menus.append(r) }");
    let mut page =
        Page::open(&source.replacen("state ran: [[int]] = []", "state ran: [[int]] = []\nstate menus: [int] = []", 1));
    let list = page.entry("scroll").1;
    let at = (100.0, 590.0);
    page.finger(DOWN, at);
    page.wait(1.0);
    assert!(speeds(&mut page, list).is_empty(), "the menu may still open");
    page.finger(UP, at);
    assert_eq!((&*menus(&page), &*ran(&page)), ("[14]", "[]"));
    page.finger(DOWN, at);
    page.wait(1.0);
    page.finger(MOVE, (at.0, at.1 + 4.0));
    let started = speeds(&mut page, list);
    assert!(started.len() == 1 && started[0] > 500, "{started:?}");
    page.finger(UP, at);
    assert_eq!(menus(&page), "[14]");
}

#[test]
fn a_finger_held_on_a_link_or_a_spoiler_opens_the_menu_around_it() {
    let mut page = Page::open(
        r#"component Page {
    state menus = 0
    state links = 0

    VStack(spacing: 8, alignment: .center) {
        Text { Span("a link that is long").link("https://a.b") }
            .id("link")
            .onLink { links = links + 1 }
        Text { Span("hidden and long").spoiler() }.id("spoiler")
    }.justify(.center).onMenu { menus = menus + 1 }
}"#,
    );
    let hidden = |page: &Page| match page.look("spoiler").content {
        Content::Text(t) => t.runs.iter().all(|r| r.flags & RUN_SPOILER != 0),
        _ => false,
    };
    for (k, name) in ["link", "spoiler"].into_iter().enumerate() {
        let at = page.center(name);
        page.finger(DOWN, at);
        page.wait(0.4);
        page.finger(UP, at);
        assert_eq!((page.int("menus"), page.int("links"), hidden(&page)), (k as i64 + 1, 0, true), "{name}");
    }
    for name in ["link", "spoiler"] {
        let at = page.center(name);
        page.finger(DOWN, at);
        page.finger(UP, at);
    }
    assert_eq!((page.int("menus"), page.int("links"), hidden(&page)), (2, 1, false), "a shorter press opens each");
}

#[test]
fn a_view_that_drags_opens_its_menu_and_then_drags_no_more() {
    let mut page = Page::open(
        r#"component Page {
    state menus = 0
    state drags = 0

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 100, height: 50)
            .id("a")
            .onDrag { drags = drags + 1 }
            .onMenu { menus = menus + 1 }
    }.justify(.center)
}"#,
    );
    let at = page.center("a");
    let r = page.finger(DOWN, at);
    assert_eq!(r.flags & KEEPS, KEEPS);
    page.wait(0.4);
    assert_eq!((page.int("menus"), page.kept()), (1, None), "the answer to the press kept it already");
    page.finger(MOVE, (at.0, at.1 + 50.0));
    page.finger(UP, (at.0, at.1 + 50.0));
    assert_eq!((page.int("menus"), page.int("drags")), (1, 0));
    page.finger(DOWN, at);
    page.finger(MOVE, (at.0, at.1 + 50.0));
    page.wait(0.4);
    page.finger(UP, (at.0, at.1 + 50.0));
    assert_eq!((page.int("menus"), page.int("drags")), (1, 2));
    page.gestures(0.0, 1.0);
    page.finger(DOWN, at);
    page.finger(MOVE, (at.0, at.1 + 1.5));
    page.wait(0.4);
    assert_eq!((page.int("menus"), page.int("drags")), (1, 3), "a drag that began within the slop");
}

#[test]
fn a_control_that_leaves_takes_no_change() {
    let mut page = Page::open(
        r#"component Page {
    state rows = [1, 2]
    state on = false
    state heard = 0

    VStack {
        Text("Swap").id("swap").onTap { withAnimation(.linear(1)) { rows = [2, 3] } }
        for row in rows {
            CheckBox($on).id("box \(row)").onChange { heard += row }.transition(.fade)
        }
    }
}"#,
    );
    let boxes = ["box 1", "box 2"].map(|name| page.entry(name).1);
    let swap = page.center("swap");
    page.click(swap);
    let drawing = page.view.drawing().unwrap();
    assert!(drawing.entries().iter().any(|e| e.id == boxes[0] && drawing.leaving(e)));
    assert_eq!(page.view.changed(boxes[0], Value::Bool(true), true), Err("no item has that id"));
    assert_eq!((page.get("on"), page.int("heard")), (Value::Bool(false), 0));
    assert_eq!(page.view.changed(boxes[1], Value::Bool(true), true), Ok(()));
    assert_eq!((page.get("on"), page.int("heard")), (Value::Bool(true), 2));
}
