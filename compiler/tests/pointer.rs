use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::drawing::{Content, IS_DISABLED, IS_HOVERED, IS_PRESSED, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::look::{Font, NamedFont, Theme};
use loom_page::pointer::{
    CURSOR_HAND, DOWN, KEEPS, LEAVE, LEFT, MOUSE, MOVE, PHASE_BEGAN, PHASE_CHANGED, PHASE_ENDED, Pointer,
    PointerResult, RIGHT, SHIFT, UP, USED, WHEEL,
};
use loom_page::view::{Logic, View};
use loom_page::{Document, Value};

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
}

struct Page {
    view: View,
    now: f64,
}

impl Page {
    fn open(source: &str) -> Page {
        let libraries = Libraries::standard();
        let options = Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false };
        let document: Document = compile(source, &options).unwrap_or_else(|e| panic!("{e:?}")).document;
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(Measurer));
        let mut theme = Theme::default();
        let body = Font { family: "".into(), size: 16.0, weight: 400, flags: 0 };
        theme.fonts.insert("body".into(), NamedFont { font: body, line_height: 0.0 });
        theme.colors.insert("text".into(), 0xff00_0000);
        theme.colors.insert("red".into(), 0xffff_0000);
        view.set_theme(theme);
        view.resize(400.0, 600.0, 1.0);
        let mut page = Page { view, now: 10.0 };
        page.update();
        page
    }

    fn update(&mut self) {
        for _ in 0..4 {
            self.view.update(self.now);
            if !self.view.needs_update() {
                break;
            }
        }
        while self.view.next_event().is_some() {}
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
        let c = self.view.corners(id).unwrap_or_else(|| panic!("no corners for {name}"));
        ((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0)
    }

    fn send(&mut self, action: u32, button: u32, at: (f64, f64)) -> PointerResult {
        self.now += 0.01;
        let p =
            Pointer { action, kind: MOUSE, button, clicks: 1, x: at.0, y: at.1, time: self.now, ..Pointer::default() };
        let r = self.view.pointer(&p);
        self.update();
        r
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
        r#"state n = 0
VStack { Rect().frame(width: 100, height: 50).id("a").onTap { n = n + 1 } }"#,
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
        r#"state n = 0
state m = 0
ZStack {
    Rect().frame(width: 100, height: 50).id("under").onTap { n = n + 1 }
    Rect().frame(width: 100, height: 50).id("over")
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
        r#"state outer = 0
state inner = 0
VStack {
    Rect().frame(width: 50, height: 30).id("inner").onTap { inner = inner + 1 }
}.padding(20).id("outer").onTap { outer = outer + 1 }"#,
    );
    let inner = page.center("inner");
    page.click(inner);
    assert_eq!((page.int("outer"), page.int("inner")), (0, 1));
    let corner = page.view.corners(page.entry("outer").1).unwrap()[0];
    page.click((corner.0 + 5.0, corner.1 + 5.0));
    assert_eq!((page.int("outer"), page.int("inner")), (1, 1));
}

#[test]
fn disabled_turns_off_what_is_inside_too() {
    let mut page = Page::open(
        r#"state n = 0
state off = true
VStack {
    Rect().frame(width: 100, height: 50).id("a").onTap { n = n + 1 }
}.disabled(off).id("box")"#,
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
        r#"state n = 0
VStack { Rect().frame(width: 100, height: 50).id("a").onTap { n = n + 1 }.disabled(true) }"#,
    );
    let at = page.center("a");
    page.click(at);
    assert_eq!(page.int("n"), 0);
}

#[test]
fn a_long_press_fires_once_and_then_does_not_tap() {
    let mut page = Page::open(
        r#"state taps = 0
state held = 0
VStack { Rect().frame(width: 100, height: 50).id("a").onTap { taps = taps + 1 }.onLongPress { held = held + 1 } }"#,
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
fn a_double_click_runs_both() {
    let mut page = Page::open(
        r#"state taps = 0
state doubles = 0
state x = -1
VStack { Rect().frame(width: 100, height: 50).id("a").onTap { taps = taps + 1 }.onDoubleTap { doubles = doubles + 1 } }"#,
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
        r#"state px = -1
state py = -1
state rx = -1
VStack { Rect().frame(width: 100, height: 50).id("a").onTap { px = x
py = y
rx = rootX } }"#,
    );
    let (_, id) = page.entry("a");
    let c = page.view.corners(id).unwrap()[0];
    page.click((c.0 + 10.0, c.1 + 20.0));
    assert_eq!((page.int("px"), page.int("py"), page.int("rx")), (10, 20, (c.0 + 10.0) as i64));
}

#[test]
fn a_drag_follows_and_never_taps() {
    let mut page = Page::open(
        r#"state taps = 0
state moved = 0
state done = false
VStack { Rect().frame(width: 100, height: 50).id("a").onTap { taps = taps + 1 }.onDrag { moved = dx
done = ended } }"#,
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
        r#"state down = false
state count = 0
VStack { Rect().frame(width: 100, height: 50).id("a").onPress { down = pressed
count = count + 1 } }"#,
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
        r#"state outer = false
state inner = false
state shown = true
VStack {
    if shown {
        Rect().frame(width: 50, height: 30).id("inner").onHover { inner = hovering }
    }
}.frame(width: 200, height: 200).id("outer").onHover { outer = hovering }"#,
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
        r#"state n = 0
VStack {
    Rect().frame(width: 100, height: 50).id("a").hoverColor(.red).pressScale(0.9).onTap { n = n + 1 }
    Rect().frame(width: 100, height: 50).id("b").onTap { n = n + 1 }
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
fn a_menu_opens_on_the_right_button() {
    let mut page = Page::open(
        r#"state n = 0
state mx = -1
VStack { Rect().frame(width: 100, height: 50).id("a").onTap { n = n + 1 }.onMenu { mx = x } }"#,
    );
    let (_, id) = page.entry("a");
    let c = page.view.corners(id).unwrap()[0];
    let r = page.send(DOWN, RIGHT, (c.0 + 7.0, c.1 + 5.0));
    assert_eq!(r.flags & USED, USED);
    page.send(UP, RIGHT, (c.0 + 7.0, c.1 + 5.0));
    assert_eq!((page.int("n"), page.int("mx")), (0, 7));
}

#[test]
fn the_wheel_scrolls_along_its_axis() {
    let mut page = Page::open(
        r#"state rows = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
ScrollView {
    VStack {
        ScrollView(.horizontal) {
            HStack { for r in rows { Rect().frame(width: 100, height: 60) } }
        }.id("strip")
        for r in rows { Rect().frame(height: 60) }
    }
}.id("page")"#,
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
        r#"state total = 0
VStack {
    Rect().frame(width: 100, height: 50).id("a").onScroll { total = total + dy }
    Rect().frame(width: 100, height: 50).id("b")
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
        r#"state n = 0
state m = 0
ScrollView {
    VStack(spacing: 0) {
        Rect().frame(height: 500)
        Rect().frame(width: 100, height: 50).offset(x: 40).id("moved").onTap { n = n + 1 }
        Rect().frame(width: 100, height: 100).scale(0.5).id("small").onTap { m = m + 1 }
        Rect().frame(height: 500)
    }
}.id("page")"#,
    );
    let moved = page.center("moved");
    let small = page.center("small");
    page.click(moved);
    assert_eq!(page.int("n"), 1);
    let (_, id) = page.entry("small");
    let c = page.view.corners(id).unwrap();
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
        r#"VStack {
    Rect().frame(width: 100, height: 50).id("a").cursor("pointingHand").tooltip("Hello")
}.cursor("iBeam")"#,
    );
    let at = page.center("a");
    page.send(MOVE, LEFT, at);
    assert_eq!(page.view.pointing().cursor(), CURSOR_HAND);
    assert_eq!(page.view.pointing().tooltip().map(|t| &*t.1), Some("Hello"));
    page.send(LEAVE, LEFT, at);
    assert!(page.view.pointing().tooltip().is_none());
}

#[test]
fn tap_on_press_runs_on_the_way_down() {
    let mut page = Page::open(
        r#"state n = 0
VStack { Rect().frame(width: 100, height: 50).id("a").tapOnPress().onTap { n = n + 1 } }"#,
    );
    let at = page.center("a");
    page.send(DOWN, LEFT, at);
    assert_eq!(page.int("n"), 1);
    page.send(UP, LEFT, at);
    assert_eq!(page.int("n"), 1);
}
