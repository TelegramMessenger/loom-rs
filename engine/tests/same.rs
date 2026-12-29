#![cfg(feature = "compiler")]

use core::ffi::c_void;
use core::fmt::Write;
use core::ptr;
use std::collections::VecDeque;
use std::path::Path;

use loom_engine::ffi::{views, *};
use loom_engine::*;

mod older;

fn text(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

fn string(s: LoomString) -> String {
    String::from_utf8_lossy(unsafe { list(s.data.cast(), s.size) }).into_owned()
}

fn error() -> String {
    string(loom_error())
}

unsafe fn list<'a, T>(from: *const T, count: usize) -> &'a [T] {
    if count == 0 { &[] } else { unsafe { core::slice::from_raw_parts(from, count) } }
}

unsafe extern "C" fn wake(_: *mut c_void, _: LoomRoot) {}

unsafe extern "C" fn wake_view(_: *mut c_void) {}

unsafe extern "C" fn measure(_: *mut c_void, text: *const LoomText, size: *mut LoomTextSize) {
    let (width, height) = unsafe { sized((*text).runs, (*text).run_count, (*text).max_width) };
    let mut measured = LoomTextSize { width, height, baseline: 9.0, last_baseline: 9.0, lines: 1, line_end: 0.0 };
    measured.last_baseline = height - 3.0;
    unsafe { *size = measured };
}

unsafe extern "C" fn measure_view(_: *mut c_void, text: *const views::LoomText, size: *mut views::LoomTextSize) {
    let (width, height) = unsafe { sized((*text).runs, (*text).run_count, (*text).max_width) };
    let measured = views::LoomTextSize { width, height, baseline: 9.0, last_baseline: height - 3.0, lines: 1 };
    unsafe { *size = measured };
}

unsafe fn sized(runs: *const LoomRun, count: usize, max_width: f64) -> (f64, f64) {
    let length: usize = unsafe { list(runs, count) }.iter().map(|r| r.text.size).sum();
    let width = length as f64 * 6.0;
    if width <= max_width { (width, 12.0) } else { (max_width, 12.0 * (width / max_width.max(6.0)).ceil()) }
}

macro_rules! described {
    ($item:expr, $now:expr, $out:expr) => {{
        let (i, now, out) = ($item, $now, $out);
        let f = i.frame;
        _ = write!(out, "{} {} {:x} [{} {} {} {}]", i.id, i.kind, i.flags, f.x, f.y, f.width, f.height);
        _ = write!(out, " {}", string(i.name));
        style(out, i.style);
        if let Some(s) = i.sticky.as_ref() {
            _ = write!(out, " sticky {} {} {}", s.scroll, s.inset, s.limit);
        }
        if let Some(l) = i.lift.as_ref() {
            _ = write!(out, " lift {} {} {}", l.scroll, l.at.x, l.at.y);
        }
        if let Some(s) = i.swipe.as_ref() {
            for a in list(s.leading, s.leading_count).iter().chain(list(s.trailing, s.trailing_count)) {
                _ = write!(out, " swipe {} {}", string(a.id), string(a.title));
            }
        }
        let is_playing = |a: &&LoomAnimation| a.start + a.duration * a.times > now;
        for a in list(i.animations, i.animation_count).iter().filter(is_playing) {
            _ = write!(out, " plays {} {} {} {} {}", a.id, a.property, a.components, a.start, a.duration);
            for k in list(a.keys, a.key_count) {
                _ = write!(out, " {}:{:?}", k.at, k.value);
            }
        }
        let bounds = match i.kind {
            LOOM_ITEM_TEXT => {
                let t = &*i.as_.text;
                for r in list(t.runs, t.run_count) {
                    _ = write!(out, " {:?} {:x} {} {}", string(r.text), r.color, r.font.size, r.flags);
                }
                _ = write!(out, " at most {} {}", t.max_width, t.max_lines);
                Some(t.bounds)
            }
            LOOM_ITEM_IMAGE => {
                _ = write!(out, " {}", string((*i.as_.image).name));
                Some((*i.as_.image).bounds)
            }
            LOOM_ITEM_PATH => {
                let p = &*i.as_.path;
                _ = write!(out, " {:?} {:x}", list(p.steps, p.step_count), p.fill);
                for p in list(p.points, p.point_count) {
                    _ = write!(out, " {} {}", p.x, p.y);
                }
                None
            }
            LOOM_ITEM_CONTROL => {
                let c = &*i.as_.control;
                _ = write!(out, " {} {} {:x}", c.kind, c.value, c.tint);
                for t in list(c.titles, c.title_count) {
                    _ = write!(out, " {}", string(*t));
                }
                Some(c.bounds)
            }
            LOOM_ITEM_FIELD => {
                let f = &*i.as_.field;
                _ = write!(out, " {} {} {}", string(f.text), string(f.placeholder), f.max_length);
                Some(f.bounds)
            }
            LOOM_ITEM_CONTENT => {
                _ = write!(out, " {}", string((*i.as_.content).name));
                Some((*i.as_.content).bounds)
            }
            LOOM_ITEM_SCROLL => {
                let s = &*i.as_.scroll;
                _ = write!(out, " {:x} {} {} {} {}", s.flags, s.min, s.max, s.ready_from, s.ready_to);
                None
            }
            _ => None,
        };
        if let Some(b) = bounds {
            _ = write!(out, " in [{} {} {} {}]", b.x, b.y, b.width, b.height);
        }
        out.push('\n');
    }};
}

unsafe fn stops(out: &mut String, stops: *const LoomStop, count: usize) {
    for s in unsafe { list(stops, count) } {
        _ = write!(out, " {}:{:x}", s.at, s.color);
    }
}

unsafe fn style(out: &mut String, style: *const LoomStyle) {
    unsafe {
        let Some(s) = style.as_ref() else { return };
        let points = [s.anchor, s.offset, s.shift, s.scale, s.grow, s.tilt].map(|p| (p.x, p.y));
        _ = write!(out, " style {} {} {points:?} {} {}", s.opacity, s.fade, s.rotation, s.perspective);
        _ = write!(out, " {:x} {:?} {} {} {}", s.background, s.corners, s.clips, s.mirrored, s.blur);
        if let Some(g) = s.gradient.as_ref() {
            _ = write!(out, " gradient {}", g.kind);
            stops(out, g.stops, g.stop_count);
        }
        if let Some(b) = s.border.as_ref() {
            _ = write!(out, " border {:x} {} {} {} {}", b.color, b.left, b.top, b.right, b.bottom);
            if let Some(g) = b.gradient.as_ref() {
                stops(out, g.stops, g.stop_count);
            }
        }
        if let Some(h) = s.shadow.as_ref() {
            _ = write!(out, " shadow {:x} {} {} {} {}", h.color, h.opacity, h.radius, h.x, h.y);
        }
        if !s.matrix.is_null() {
            _ = write!(out, " matrix {:?}", list(s.matrix, 16));
        }
    }
}

fn changed(out: &mut String, changes: &[LoomChange], removed: &[LoomId]) {
    for c in changes {
        _ = write!(out, "{}:{} ", c.index, c.what);
    }
    _ = write!(out, "without {removed:?}");
}

unsafe fn of_view(update: &views::LoomUpdate, now: f64) -> String {
    let mut out = String::new();
    unsafe {
        for i in list(update.items, update.item_count) {
            _ = write!(out, "{} {} ", i.parent, i.end);
            described!(i, now, &mut out);
        }
        changed(&mut out, list(update.changes, update.change_count), list(update.removed, update.removed_count));
    }
    out
}

unsafe fn of_frame(frame: *const LoomFrame, now: f64) -> String {
    let mut out = String::new();
    unsafe {
        let port = &*(*frame).ports;
        for p in list(port.places, port.place_count) {
            _ = write!(out, "{} {} ", p.parent, p.end);
            described!(&*p.item, now, &mut out);
        }
    }
    out
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
}

const MOVED: &str = r##"// converted
extern color red, text
extern image photo

type Person { id: int, name: string }

component Page {
    state people = range(12).map(i => Person(id: i, name: "Person \(i)"))
    state odd = false
    state chosen = 0
    state name = "Anna"

    ScrollView {
        VStack(alignment: .center) {
            for p in people key p.id {
                Text(p.name)
                    .frame(width: 200, height: 40)
                    .id("p\(p.id)")
                    .shadow(.black.opacity(0.18), radius: odd ? 3 : 0, y: (odd ? 3 : 0) / 3)
                    .onTap { withAnimation(.ease(0.3)) { odd = !odd } }
            }
            .onMove { e =>
                people.move(
                    from: people.findIndex(item => item.id == e.key),
                    before: e.before == nil
                        ? people.count()
                        : people.findIndex(item => item.id == e.before)
                )
            }
            Path("M0 0 L10 0 L10 10 Z").fill(.text).frame(width: odd ? 90 : 40, height: 20)
            Rectangle().cornerRadius(9).background(.red).frame(width: odd ? 14 : 80, height: 20)
            if odd { Toggle($odd).padding(4).transition(.fade, .easeInOut(0.2)) }
            Image(.photo).padding(odd ? 8 : 2).frame(width: 60, height: 40)
            Path("M0 0 L10 0 L10 10 Z").fill(.red).frame(height: 20)
            Rectangle().cornerRadius(300).background(.red).frame(height: 400)
            Segments($chosen) {
                Option(0) { Text("one") }
                Option(1) { Text("two") }
            }
            TextField($name, placeholder: "name")
            Text("styled, and long enough for lines")
                .padding(4)
                .background(.linear([#f00, #00f]))
                .border(.red, 2)
                .shadow(.black.opacity(0.18), radius: 3, y: 1)
        }
    }
}
"##;

const COMES_AND_GOES: &str = r##"// converted
extern color red, text

component Page {
    state odd = false
    state even = true
    state rows = [1, 2, 3]
    state next = 4

    VStack {
        Text("odd").frame(width: 200, height: 40).onTap { withAnimation(.ease(0.3)) { odd = !odd } }
        Text("even").frame(width: 200, height: 40).onTap { even = !even }
        Text("rows").frame(width: 200, height: 40).onTap {
            withAnimation(.ease(0.2)) {
                rows = rows.slice(1) + [next]
                next += 1
            }
        }
        if odd { Text("scale").frame(width: 90, height: 20).background(.red).transition(.scale(from: 0.8), .easeInOut(0.4)) }
        if even { Text("slide").frame(width: 90, height: 20).transition(.slide(.bottom)) }
        if odd {
            Text("both").frame(width: 90, height: 20).transition(.slide(.leading, by: 12) + .fade, out: .fade, .easeOut(0.5))
        }
        if even { Rectangle().fill(.red).frame(width: 90, height: 20).transition(.none, out: .scale(from: 0.2), .linear(0.3)) }
        if !even {
            HStack {
                Text("inside").transition(.scale)
                if odd { Rectangle().fill(.text).frame(width: 20, height: 20).transition(.slide(.top) + .fade) }
            }.transition(.slide(.trailing, by: 40))
        }
        for n in rows key n { Text("row \(n)").frame(width: 90, height: 20).transition(.slide(.leading), out: .scale) }
    }
}
"##;

const OLD_MOVED: &str = r##"title "Moved"
state people = map(range(12), i => [id: i, name: "Person \(i)"])
state odd = false
state chosen = 0
state name = "Anna"
ScrollView {
    VStack(spacing: 0) {
        for p in people key p.id {
            Text(p.name).frame(width: 200, height: 40).id("p\(p.id)").shadow(odd ? 3 : 0).onTap { withAnimation(0.3) { odd = !odd } }
        }.onMove { people.move(from: from, to: to) }
        Path("M0 0 L10 0 L10 10 Z").fill("text").frame(width: odd ? 90 : 40, height: 20)
        Rect().cornerRadius(9).background("red").frame(width: odd ? 14 : 80, height: 20)
        if odd { Toggle(isOn: $odd).padding(4).transition(.opacity) }
        Image("photo").padding(odd ? 8 : 2).frame(width: 60, height: 40)
        Path("M0 0 L10 0 L10 10 Z").fill("red").frame(height: 20)
        Rect().cornerRadius(300).background("red").frame(height: 400)
        Segments(titles: ["one", "two"], binding: $chosen)
        TextField("name", text: $name)
        Text("styled, and long enough for lines").padding(4).gradient(colors: ["#ff0000", "#0000ff"]).border("red", 2).shadow(3)
    }
}
"##;

fn names(colors: &[(&'static str, LoomColor)]) -> Vec<LoomNamedColor> {
    let named = |&(name, color)| LoomNamedColor { name: text(name), color, gradient: ptr::null(), material: text("") };
    colors.iter().map(named).collect()
}

#[derive(Clone, Copy, Debug)]
enum Holding {
    Always,
    Never,
    Sometimes,
}

impl Holding {
    fn most(self, random: &mut Random) -> usize {
        match self {
            Holding::Always => 1 + random.below(3) as usize,
            Holding::Never => 0,
            Holding::Sometimes => (random.below(6) as usize).saturating_sub(2),
        }
    }
}

unsafe fn compare(name: &str, source: &str, rounds: u64) -> bool {
    [Holding::Always, Holding::Never, Holding::Sometimes]
        .iter()
        .all(|&holding| unsafe { compare_holding(&format!("{name}, holding {holding:?}"), source, rounds, holding) })
}

unsafe fn compare_holding(name: &str, source: &str, rounds: u64, holding: Holding) -> bool {
    let compile = LoomCompile {
        source: text(source),
        name: text(name),
        prelude: text(""),
        libraries: ptr::null(),
        library_count: 0,
        context: ptr::null_mut(),
        module: None,
        flags: 0,
    };
    let colors = names(&[
        ("text", 0xff00_0000),
        ("accent", 0xff33_77ff),
        ("secondary", 0xff77_7777),
        ("surface", 0xffee_eeee),
        ("red", 0xffff_0000),
    ]);
    unsafe {
        let mut page = ptr::null_mut();
        if source == OLD_MOVED {
            page = older::page(source);
        } else if loom_page_compile(&compile, &mut page) != LOOM_OK {
            assert!(error().ends_with("isn't supported yet"), "{name}: {}", error());
            return false;
        }

        let app = views::LoomApp { measure_text: Some(measure_view), wake: Some(wake_view), ..core::mem::zeroed() };
        let theme = views::LoomTheme { colors: colors.as_ptr(), color_count: colors.len(), ..core::mem::zeroed() };
        let mut view = ptr::null_mut();
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{name}: {}", error());
        assert_eq!(loom_view_theme(view, &theme), LOOM_OK, "{}", error());
        assert_eq!(loom_view_resize(view, 300.0, 400.0, 1.0), LOOM_OK);

        let app = LoomApp { measure_text: Some(measure), wake: Some(wake), ..core::mem::zeroed() };
        let around = LoomEnvironment { colors: colors.as_ptr(), color_count: colors.len(), ..core::mem::zeroed() };
        let settings = LoomRootSettings { scale: 1.0, ..core::mem::zeroed() };
        let (mut context, mut root, mut port) = (ptr::null_mut(), 0, 0);
        assert_eq!(loom_context_create(LOOM_INTERFACE, &app, &mut context), LOOM_OK, "{}", error());
        assert_eq!(loom_context_environment(context, &around), LOOM_OK, "{}", error());
        assert_eq!(loom_root_create(context, &settings, &mut root), LOOM_OK);
        assert_eq!(loom_port_create(context, root, page, 0, &mut port), LOOM_OK, "{}", error());
        assert_eq!(loom_port_resize(context, port, 300.0, 400.0), LOOM_OK);
        loom_page_free(page);

        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        let (mut now, mut is_down) = (1.0, false);
        let mut at = LoomPoint { x: 0.0, y: 0.0 };
        let mut keeps = Random(7);
        let mut held: VecDeque<(*const LoomFrame, f64, String)> = VecDeque::new();
        for round in 0..rounds {
            let (mut update, mut other) = (ptr::null(), ptr::null());
            assert_eq!(loom_view_update(view, now, now, &mut update), LOOM_OK, "{name}: {}", error());
            assert_eq!(loom_root_update(context, root, now, now, &mut other), LOOM_OK, "{name}: {}", error());
            let expected = of_view(&*update, now);
            let drawn = of_frame((*other).frame, now);
            let mut found = drawn.clone();
            let told = list((*other).ports, (*other).port_count).first();
            let changes = told.map_or(&[][..], |t| list(t.changes, t.change_count));
            changed(&mut found, changes, told.map_or(&[][..], |t| list(t.removed, t.removed_count)));
            if found != expected {
                let line = found.lines().zip(expected.lines()).find(|(a, b)| a != b);
                panic!("{name}, round {round}: the port and the view differ: {line:#?}");
            }
            for (frame, then, before) in &held {
                assert_eq!(of_frame(*frame, *then), *before, "{name}, round {round}: a frame changed");
            }
            held.push_back(((*other).frame, now, drawn));
            let most = holding.most(&mut keeps);
            while held.len() > most {
                let at = if keeps.below(2) == 0 { 0 } else { held.len() - 1 };
                held.remove(at).inspect(|(frame, ..)| loom_frame_free(*frame));
            }

            if random.below(8) == 0 {
                let width = 200.0 + random.below(200) as f64;
                assert_eq!(loom_view_resize(view, width, 400.0, 1.0), LOOM_OK);
                assert_eq!(loom_port_resize(context, port, width, 400.0), LOOM_OK);
            }
            now += [0.0, 0.016, 0.1, 0.5][random.below(4) as usize];
            let action = match (is_down, random.below(3)) {
                (false, _) => LOOM_POINTER_DOWN,
                (true, 0) => LOOM_POINTER_UP,
                (true, _) => LOOM_POINTER_MOVE,
            };
            match action {
                LOOM_POINTER_DOWN => at = LoomPoint { x: random.below(120) as f64, y: random.below(400) as f64 },
                LOOM_POINTER_MOVE => at.y += random.below(60) as f64 - 30.0,
                _ => {}
            }
            is_down = action != LOOM_POINTER_UP;
            let pointer = LoomPointer {
                action,
                kind: LOOM_POINTER_MOUSE,
                button: LOOM_BUTTON_LEFT,
                clicks: 1,
                position: at,
                time: now,
                ..core::mem::zeroed()
            };
            let mut result = core::mem::zeroed();
            assert_eq!(loom_view_pointer(view, &pointer, &mut result), LOOM_OK, "{}", error());
            assert_eq!(loom_port_pointer(context, port, &pointer, &mut result), LOOM_OK, "{}", error());
        }
        held.iter().for_each(|(frame, ..)| loom_frame_free(*frame));
        loom_view_free(view);
        assert_eq!(loom_context_free(context), LOOM_OK, "{}", error());
    }
    true
}

#[test]
fn a_port_draws_what_a_view_draws_and_says_the_same_changes() {
    assert!(unsafe { compare("moved", MOVED, 600) });
    assert!(unsafe { compare("moved, on an old page", OLD_MOVED, 600) });
    assert!(unsafe { compare("comes and goes", COMES_AND_GOES, 600) });
    let mut compared = 0;
    for folder in ["motion", "layout"] {
        let pages = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests").join(folder).join("pages");
        for page in std::fs::read_dir(pages).unwrap() {
            let page = page.unwrap().path();
            let source = std::fs::read_to_string(&page).unwrap();
            compared += u32::from(unsafe { compare(&page.to_string_lossy(), &source, 100) });
        }
    }
    assert!(compared >= 18, "{compared}");
}
