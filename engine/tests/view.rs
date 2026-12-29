#![cfg(feature = "compiler")]

use core::ffi::c_void;
use core::ptr;
use std::cell::Cell;
use std::rc::Rc;

use loom_engine::ffi::views::*;
use loom_engine::*;

const LIBRARY: &str = r#"{"name": "app", "functions": [
    {"name": "app.ping", "parameters": ["n"], "optional": 0, "kind": "action", "access": "app", "summary": "x"},
    {"name": "app.feed", "parameters": ["topic"], "optional": 0, "kind": "source", "access": "app", "summary": "x"},
    {"name": "app.fetch", "parameters": ["id"], "optional": 0, "kind": "async", "access": "app", "summary": "x"},
    {"name": "app.lookup", "parameters": ["n"], "optional": 0, "kind": "pure", "access": "app", "summary": "x"},
    {"name": "app.forever", "parameters": ["n"], "optional": 0, "kind": "async", "access": "app", "summary": "x",
     "timeout": null}
], "modifiers": [{"name": "sheen", "parameters": ["color"], "optional": 1}]}"#;

const WORDS: &str = r#"
extern library app { func lookup(n: int) -> int }

component Page(n: int = 1) {
    event seen(value: int)
    public func look() { emit seen(app.lookup(n)) }

    VStack {
        Text(l10n("hi %@", n))
        Text("\(app.lookup(n))")
        Text(l10n("hi %@", n))
    }
}
"#;

const FORMATS: &str = r#"
component Page(n: int = 1234) {
    event seen(number: string, offset: number)
    public func look(at: date) { emit seen(format.number(n), time.parts(at).offset) }

    VStack {
        Text(format.number(n))
        Text(format.number(n))
    }
}
"#;

const OLD_FORMATS: &str = "title \"Formats\"\nimport time\nimport format\nstate n = 1234\n\
on look() { emit(\"seen\", format.number(n), time.tzOffset(5)) }\n\
VStack {\n    Text(format.number(n))\n    Text(format.number(n))\n    Text(\"\\(time.tzOffset())\")\n}\n";

unsafe extern "C" fn format(
    context: *mut c_void,
    format: LoomFormat,
    arguments: *const LoomValue,
    count: usize,
    answer: *mut LoomAnswer,
) {
    let words = unsafe { &*context.cast::<Words>() };
    let first = unsafe { core::slice::from_raw_parts(arguments, count)[0] };
    words.strings.borrow_mut().push(format!("{format} {}", first.kind));
    if format == LOOM_FORMAT_UTC_OFFSET {
        unsafe { loom_answer(answer, &int(7200)) };
    } else {
        let text = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text("1,234") } };
        unsafe { loom_answer(answer, &text) };
    }
}

#[repr(C)]
#[derive(Default)]
struct Words {
    woken: Cell<u32>,
    calls: Cell<u32>,
    strings: std::cell::RefCell<Vec<String>>,
}

unsafe extern "C" fn lookup(
    context: *mut c_void,
    function: u32,
    arguments: *const LoomValue,
    count: usize,
    answer: *mut LoomAnswer,
) {
    let words = unsafe { &*context.cast::<Words>() };
    words.calls.set(words.calls.get() + 1);
    assert_eq!((function, count), (0, 1));
    unsafe { loom_answer(answer, &int((*arguments).as_.integer * 10)) };
}

unsafe extern "C" fn translate(
    context: *mut c_void,
    key: LoomString,
    arguments: *const LoomValue,
    count: usize,
    answer: *mut LoomAnswer,
) {
    let words = unsafe { &*context.cast::<Words>() };
    let n = unsafe { core::slice::from_raw_parts(arguments, count)[0].as_.integer };
    words.strings.borrow_mut().push(format!("{} {n}", unsafe { string(key) }));
    let hej = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text("hej") } };
    unsafe { loom_answer(answer, &hej) };
}

const FETCH: &str = r#"
extern library app { async func fetch(id: int) -> int }

component Page {
    event got(value: int)
    public func ask() {
        let v = await race(app.fetch(1), app.fetch(2))
        emit got(v)
    }

    Text("x")
}
"#;

const FEED: &str = r#"
extern library app {
    source feed(topic: string) -> int
    action ping(n: int)
}

component Page {
    state topic = "news"
    state feed = 0 from app.feed(topic)
    on change(of: feed) { app.ping(feed) }

    Text("\(feed)")
}
"#;

#[derive(Default)]
struct Feeds {
    view: Cell<usize>,
    log: std::cell::RefCell<Vec<String>>,
    refused: Cell<u32>,
}

unsafe extern "C" fn subscribe(
    context: *mut c_void,
    subscription: u64,
    function: u32,
    arguments: *const LoomValue,
    count: usize,
    answer: *mut LoomAnswer,
) {
    let feeds = unsafe { &*context.cast::<Feeds>() };
    let topic = unsafe { string(core::slice::from_raw_parts(arguments, count).first().unwrap().as_.string) };
    feeds.log.borrow_mut().push(format!("subscribe {subscription} {function} {topic}"));
    let view = feeds.view.get() as *mut LoomView;
    if unsafe { loom_view_send(view, 0.0, text("change"), ptr::null(), 0) } == LOOM_BAD_CALL {
        feeds.refused.set(feeds.refused.get() + 1);
    }
    unsafe { loom_answer(answer, &int(topic.len() as i64)) };
}

unsafe extern "C" fn unsubscribe(context: *mut c_void, subscription: u64) {
    let feeds = unsafe { &*context.cast::<Feeds>() };
    feeds.log.borrow_mut().push(format!("unsubscribe {subscription}"));
}

const PAGE: &str = r#"
extern library app { action ping(n: int) }

component Page {
    event added(count: int, word: string)
    event done(count: int)
    state count = 0
    state name = ""
    public func add(n: int) {
        count += n
        app.ping(count)
        emit added(count, "x")
    }
    public func quiet() { count = count }
    public func later() { debounce(0.5) { emit done(count) } }

    Text("\(count) \(name)")
}
"#;

fn text(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

fn error() -> String {
    let e = loom_error();
    String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(e.data.cast::<u8>(), e.size) }).into_owned()
}

unsafe fn string(s: LoomString) -> String {
    String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(s.data.cast::<u8>(), s.size) }).into_owned()
}

fn int(i: i64) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_INT, as_: LoomValueAs { integer: i } }
}

unsafe extern "C" fn wake(context: *mut c_void) {
    let woken = unsafe { &*context.cast::<Cell<u32>>() };
    woken.set(woken.get() + 1);
}

fn app(context: &Cell<u32>, functions: &[LoomString]) -> LoomApp {
    LoomApp {
        context: ptr::from_ref(context).cast_mut().cast(),
        measure_text: None,
        text_at: None,
        forget_text: None,
        measure: None,
        call: None,
        subscribe: None,
        unsubscribe: None,
        read_rows: None,
        row_with_key: None,
        string: None,
        format: None,
        wake: Some(wake),
        fault: None,
        functions: functions.as_ptr(),
        function_count: functions.len(),
    }
}

unsafe fn from_source(source: &str, library: &str, page: &mut *mut LoomPage) -> LoomStatus {
    let libraries = [text(library)];
    let compile = LoomCompile {
        source: text(source),
        name: text(""),
        prelude: text(""),
        libraries: libraries.as_ptr(),
        library_count: 1,
        context: ptr::null_mut(),
        module: None,
        flags: 0,
    };
    unsafe { loom_page_compile(&compile, page) }
}

fn compiled(source: &str) -> *mut LoomPage {
    old_compiled(&format!("// converted\n{source}"))
}

fn old_compiled(source: &str) -> *mut LoomPage {
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { from_source(source, LIBRARY, &mut page) }, LOOM_OK, "{}", error());
    page
}

fn page() -> *mut LoomPage {
    compiled(PAGE)
}

#[test]
fn sends_sets_and_queues_events() {
    let page = page();
    let woken = Cell::new(0);
    let functions = [text("other"), text("app.ping")];
    let app = app(&woken, &functions);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_send(view, 0.0, text("add"), &int(5), 1), LOOM_OK, "{}", error());
        assert_eq!(woken.get(), 1);

        let call = &*loom_view_next_event(view);
        assert_eq!(call.kind, LOOM_EVENT_CALL);
        assert_eq!(call.function, 1);
        assert_eq!(call.argument_count, 1);
        assert_eq!((*call.arguments).as_.integer, 5);

        let named = &*loom_view_next_event(view);
        assert_eq!(named.kind, LOOM_EVENT_NAMED);
        assert_eq!(string(named.name), "added");
        let args = core::slice::from_raw_parts(named.arguments, named.argument_count);
        assert_eq!(args[0].as_.integer, 5);
        assert_eq!(string(args[1].as_.string), "x");
        assert!(loom_view_next_event(view).is_null());

        assert_eq!(loom_view_send(view, 0.0, text("add"), &int(1), 1), LOOM_OK);
        assert_eq!(woken.get(), 1, "an update is already due");
        assert_eq!(loom_view_send(view, 0.0, text("nobody"), ptr::null(), 0), LOOM_OK);
        assert_eq!(loom_view_set(view, 0.0, text("name"), &int(3)), LOOM_OK);
        assert_eq!(loom_view_set(view, 0.0, text("missing"), &int(3)), LOOM_BAD_CALL);
        let deep = LoomValue { kind: 99, as_: LoomValueAs { integer: 0 } };
        assert_eq!(loom_view_send(view, 0.0, text("add"), &deep, 1), LOOM_BAD_CALL);
        loom_view_free(view);
    }
}

#[test]
fn a_shadow_that_fades_out_keeps_its_color_until_the_animation_ends() {
    for (shadow, more) in [
        ("on ? 0 : 6", ""),
        ("on ? 0 : 6", ".background(\"#ffffff\")"),
        ("color: \"#102030\", radius: 6, opacity: on ? 0 : 0.5", ".background(\"#ffffff\")"),
    ] {
        let source = format!(
            r#"state on = false
HStack {{ }}.frame(width: 40, height: 20){more}.shadow({shadow}).animation(duration: 1, curve: "linear")"#
        );
        let page = old_compiled(&source);
        let woken = Cell::new(0);
        let app = app(&woken, &[]);
        let mut view = ptr::null_mut();
        let shadows = |update: &LoomUpdate| unsafe {
            let items = core::slice::from_raw_parts(update.items, update.item_count);
            let styles = items.iter().filter_map(|i| i.style.as_ref()).filter_map(|s| s.shadow.as_ref());
            styles.map(|s| (s.color, s.opacity)).collect::<Vec<_>>()
        };
        let on = LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: true } };
        unsafe {
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
            loom_page_free(page);
            let first = shadows(update(view, 1.0));
            let [(color, opacity)] = first[..] else { panic!("{source}: {first:?}") };
            assert!(color >> 24 == 255 && opacity > 0.0, "{source}");
            assert_eq!(loom_view_set(view, 1.0, text("on"), &on), LOOM_OK);
            let starts = update(view, 2.0);
            assert_eq!((shadows(starts), starts.next), (vec![(color, 0.0)], 3.0), "{source}");
            let fades = update(view, 2.5);
            assert_eq!((shadows(fades), fades.change_count), (vec![(color, 0.0)], 0), "{source}");
            let ended = update(view, 3.0);
            assert_eq!((ended.change_count, ended.next), (1, f64::INFINITY), "{source}");
            let change = &*ended.changes;
            assert_ne!(change.what & LOOM_CHANGE_STYLE, 0, "{source}");
            assert!(animations(&*ended.items.add(change.index as usize)).is_empty(), "{source}");
            assert_eq!(shadows(ended).is_empty(), !shadow.contains("opacity"), "{source}");
            loom_view_free(view);
        }
    }
}

fn told(update: &LoomUpdate) -> Vec<LoomChangeFlags> {
    unsafe { core::slice::from_raw_parts(update.changes, update.change_count) }.iter().map(|c| c.what).collect()
}

fn shadow(update: &LoomUpdate) -> (u32, f64, Vec<(f64, f64)>) {
    unsafe {
        let items = core::slice::from_raw_parts(update.items, update.item_count);
        let item = items.iter().find(|i| i.style.as_ref().is_some_and(|s| !s.shadow.is_null())).unwrap();
        let runs = animations(item).iter().filter(|a| a.property == LOOM_PROPERTY_SHADOW);
        let runs = runs.map(|a| core::slice::from_raw_parts(a.keys, a.key_count));
        let ends = runs.map(|keys| (keys[0].value[0], keys[keys.len() - 1].value[0])).collect();
        let shadow = &*(*item.style).shadow;
        (shadow.color, shadow.opacity, ends)
    }
}

#[test]
fn a_shadow_of_another_color_changes_at_once() {
    const RED: u32 = 0xffe5_3935;
    const BLUE: u32 = 0xff1e_88e5;
    const WEAK: f64 = 64.0 / 255.0;
    type Step = (f64, i64, u32, f64, Option<(f64, f64)>, f64);
    let never = f64::INFINITY;
    let cases: [(&str, &[Step]); 7] = [
        ("strong red to weak blue", &[(2.0, 1, BLUE, WEAK, None, never)]),
        ("weak blue to strong red", &[(2.0, 1, BLUE, WEAK, None, never), (3.0, 0, RED, 1.0, None, never)]),
        ("another radius too", &[(2.0, 2, BLUE, WEAK, Some((WEAK, WEAK)), never)]),
        (
            "nothing to blue",
            &[(2.0, 3, RED, 0.0, Some((1.0, 0.0)), 3.0), (4.0, 1, BLUE, WEAK, Some((0.0, WEAK)), never)],
        ),
        ("blue while red fades", &[(2.0, 3, RED, 0.0, Some((1.0, 0.0)), 3.0), (2.5, 1, BLUE, WEAK, None, never)]),
        ("as weak in blue", &[(2.0, 4, RED, WEAK, Some((1.0, WEAK)), never), (2.5, 1, BLUE, WEAK, None, never)]),
        (
            "red again half way",
            &[(2.0, 3, RED, 0.0, Some((1.0, 0.0)), 3.0), (2.5, 0, RED, 1.0, Some((0.5, 1.0)), never)],
        ),
    ];
    for (name, steps) in cases {
        let page = compiled(
            "component Page {
    state n = 0
    let colors: [color] = [#e53935, #1e88e540, #1e88e540, .clear, #e5393540]
    public func turn(to: int) { n = to }
    HStack()
        .frame(width: 40, height: 20)
        .shadow(colors.at(n) ?? .clear, radius: n == 2 ? 12 : 6)
        .animation(.linear(1), for: .all)
}",
        );
        let woken = Cell::new(0);
        let app = app(&woken, &[]);
        let mut view = ptr::null_mut();
        unsafe {
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
            loom_page_free(page);
            assert_eq!(shadow(update(view, 1.0)), (RED, 1.0, vec![]), "{name}");
            let mut moved = false;
            for &(now, n, color, opacity, run, next) in steps {
                assert_eq!(loom_view_send(view, now, text("turn"), &int(n), 1), LOOM_OK);
                let update = update(view, now);
                assert_eq!(
                    (shadow(update), update.next),
                    ((color, opacity, Vec::from_iter(run)), next),
                    "{name}, {now}"
                );
                let moves = run.is_some();
                let plays = if moves || moved { LOOM_CHANGE_ANIMATIONS } else { 0 };
                assert_eq!(told(update), [LOOM_CHANGE_STYLE | plays], "{name}, {now}");
                moved = moves;
            }
            loom_view_free(view);
        }
    }
}

#[test]
fn another_color_leaves_the_glide_of_a_shadow_alone() {
    let page = compiled(
        "component Page {
    state n = 0
    state on = false
    public func turn() { on = !on }
    public func recolor() { n += 1 }
    HStack()
        .frame(width: 40, height: 20)
        .shadow(n % 2 == 0 ? #e5393540 : #1e88e580, radius: on ? 12 : 0)
        .animation(.linear(0.5).delay(0.3), for: .all)
}",
    );
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    let glide = |update: &LoomUpdate| unsafe {
        let items = core::slice::from_raw_parts(update.items, update.item_count);
        let mut runs = items.iter().flat_map(|i| animations(i)).filter(|a| a.property == LOOM_PROPERTY_SHADOW);
        let run = runs.next().unwrap();
        assert!(runs.next().is_none());
        let [first, last] = keys(run) else { panic!("{} keys", run.key_count) };
        (run.id, run.start, run.duration, [first.value[..2].to_vec(), last.value[..2].to_vec()])
    };
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        update(view, 1.0);
        assert_eq!(loom_view_send(view, 2.0, text("turn"), ptr::null(), 0), LOOM_OK);
        let mut last = glide(update(view, 2.0)).0;
        for (now, strength) in [(2.2, 128.0), (2.4, 64.0), (2.6, 128.0), (2.7, 64.0)] {
            assert_eq!(loom_view_send(view, now, text("recolor"), ptr::null(), 0), LOOM_OK);
            let opacity = strength / 255.0;
            let update = update(view, now);
            assert_eq!(told(update), [LOOM_CHANGE_STYLE | LOOM_CHANGE_ANIMATIONS], "{now}");
            let (id, start, duration, keys) = glide(update);
            assert_eq!((start, duration, keys), (2.3, 0.5, [vec![opacity, 0.0], vec![opacity, 12.0]]), "{now}");
            assert_ne!(id, last, "{now}: the app hears of the other strength");
            last = id;
        }
        loom_view_free(view);
    }
}

#[test]
fn a_shadow_that_goes_before_its_delay_is_over_never_plays() {
    let page = compiled(
        "component Page {
    state on = false
    public func turn() { on = !on }
    HStack()
        .frame(width: 40, height: 20)
        .shadow(on ? #10203080 : .clear, radius: 6)
        .animation(.linear(1).delay(0.5), for: .all)
}",
    );
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        update(view, 1.0);
        assert_eq!(loom_view_send(view, 2.0, text("turn"), ptr::null(), 0), LOOM_OK);
        assert_eq!(shadow(update(view, 2.0)).2, [(0.0, 128.0 / 255.0)]);
        assert_eq!(loom_view_send(view, 2.2, text("turn"), ptr::null(), 0), LOOM_OK);
        let update = update(view, 2.2);
        let (_, opacity, runs) = shadow(update);
        assert_eq!((opacity, runs, update.next), (0.0, vec![], f64::INFINITY));
        assert_eq!(told(update), [LOOM_CHANGE_STYLE | LOOM_CHANGE_ANIMATIONS]);
        loom_view_free(view);
    }
}

#[test]
fn a_shadow_that_cannot_be_seen_plays_nothing() {
    let page = compiled(
        "component Page {
    state on = false
    public func turn() { on = !on }
    VStack {
        HStack().frame(width: 40, height: 20).shadow(.clear, radius: on ? 12 : 0).animation(.linear(1), for: .all)
        HStack().frame(width: 40, height: 20).shadow(on ? .clear : #10203000, radius: 6).animation(.linear(1), for: .all)
    }
}",
    );
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        update(view, 1.0);
        for now in [2.0, 2.5] {
            assert_eq!(loom_view_send(view, now, text("turn"), ptr::null(), 0), LOOM_OK);
            let update = update(view, now);
            assert_eq!((told(update), update.next), (vec![LOOM_CHANGE_STYLE], f64::INFINITY), "{now}");
        }
        loom_view_free(view);
    }
}

#[test]
fn a_shadow_of_another_color_changes_at_once_with_the_rest_of_its_view() {
    let page = compiled(
        "component Page {
    state on = false
    public func turn() { on = !on }
    HStack { Text(\"a\") }
        .frame(width: 40, height: 20)
        .shadow(on ? #1e88e540 : #e53935, radius: 6)
        .disabled(on)
        .animation(.linear(1), for: .all)
}",
    );
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(shadow(update(view, 1.0)), (0xffe5_3935, 1.0, vec![]));
        assert_eq!(loom_view_send(view, 2.0, text("turn"), ptr::null(), 0), LOOM_OK);
        assert_eq!(shadow(update(view, 2.0)), (0xff1e_88e5, 64.0 / 255.0, vec![]));
        loom_view_free(view);
    }
}

#[test]
fn a_shadow_of_another_color_leaves_the_other_animations_of_its_view_alone() {
    let page = compiled(
        "component Page {
    state on = false
    public func turn() { on = !on }
    HStack()
        .frame(width: 40, height: 20)
        .shadow(on ? #1e88e540 : #e53935, radius: 6)
        .offset(x: on ? 20 : 10)
        .scale(x: 0, y: on ? 2 : 1)
        .animation(.linear(1), for: .all)
}",
    );
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        update(view, 1.0);
        assert_eq!(loom_view_send(view, 2.0, text("turn"), ptr::null(), 0), LOOM_OK);
        let update = update(view, 2.0);
        let items = core::slice::from_raw_parts(update.items, update.item_count);
        let runs: Vec<_> = items.iter().flat_map(|i| animations(i)).collect();
        let ends = runs.iter().map(|run| (run.property, keys(run)[0].value[0], keys(run)[1].value[0]));
        assert_eq!(Vec::from_iter(ends), [(LOOM_PROPERTY_OFFSET, 10.0, 20.0), (LOOM_PROPERTY_SCALE, 0.0, 0.0)]);
        loom_view_free(view);
    }
}

#[test]
fn a_shadow_that_glides_shows_another_color_at_its_own_strength() {
    let page = compiled(
        "component Page {
    state n = 0
    let colors: [color] = [#e53935, #e5393580, #1e88e540]
    public func glide() { withAnimation(.linear(1)) { n = 1 } }
    public func turn() { n = 2 }
    HStack().frame(width: 40, height: 20).shadow(colors.at(n) ?? .clear, radius: 6 + n * 6)
}",
    );
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        update(view, 1.0);
        assert_eq!(loom_view_send(view, 2.0, text("glide"), ptr::null(), 0), LOOM_OK);
        assert_eq!(shadow(update(view, 2.0)).2, [(1.0, 128.0 / 255.0)]);
        assert_eq!(loom_view_send(view, 2.5, text("turn"), ptr::null(), 0), LOOM_OK);
        let weak = 64.0 / 255.0;
        assert_eq!(shadow(update(view, 2.5)), (0xff1e_88e5, weak, vec![(weak, weak)]));
        loom_view_free(view);
    }
}

#[test]
fn a_shadow_whose_color_gets_weaker_or_stronger_fades() {
    const STRONG: f64 = 128.0 / 255.0;
    for (color, faded, moves) in [
        ("#102030.opacity(on ? 0 : 0.5)", 0xff10_2030, (STRONG, 0.0)),
        ("on ? .clear : #10203080", 0xff10_2030, (STRONG, 0.0)),
        ("on ? #ff000000 : #10203080", 0xff10_2030, (STRONG, 0.0)),
        ("on ? #10203080 : .clear", 0xff10_2030, (0.0, STRONG)),
        ("on ? #102030 : #10203080", 0xff10_2030, (STRONG, 1.0)),
    ] {
        let source = format!(
            "component Page {{
    state on = false
    public func turn() {{ on = !on }}
    HStack().frame(width: 40, height: 20).shadow({color}, radius: 6).animation(.linear(1), for: .all)
}}"
        );
        let page = compiled(&source);
        let woken = Cell::new(0);
        let app = app(&woken, &[]);
        let mut view = ptr::null_mut();
        unsafe {
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
            loom_page_free(page);
            let (first, last) = moves;
            let (_, opacity, runs) = shadow(update(view, 1.0));
            assert_eq!((opacity, runs), (first, vec![]), "{color}");
            assert_eq!(loom_view_send(view, 2.0, text("turn"), ptr::null(), 0), LOOM_OK);
            let starts = update(view, 2.0);
            assert_eq!(shadow(starts), (faded, last, vec![moves]), "{color}");
            assert_eq!(shadow(update(view, 2.5)).0, faded, "{color}");
            let ended = update(view, 3.0);
            assert_eq!((shadow(ended).1, ended.next), (last, f64::INFINITY), "{color}");
            loom_view_free(view);
        }
    }
}

#[test]
fn each_shadow_that_fades_out_ends_at_its_own_time() {
    let page = old_compiled(
        r#"state gone = [false, false, false]
on toggle(i) { gone[i] = !gone[i] }
VStack { for i in range(0, 3) {
    HStack { }.frame(width: 40, height: 20).shadow(gone[i] ? 0 : 6).animation(duration: i + 1, curve: "linear")
} }"#,
    );
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    let shadows = |update: &LoomUpdate| unsafe {
        let items = core::slice::from_raw_parts(update.items, update.item_count);
        items.iter().filter_map(|i| i.style.as_ref()).filter(|s| !s.shadow.is_null()).count()
    };
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        update(view, 1.0);
        for i in 0..3 {
            assert_eq!(loom_view_send(view, 1.0, text("toggle"), &int(i), 1), LOOM_OK);
        }
        let at = |now: f64| {
            let u = update(view, now);
            (shadows(u), u.change_count, u.next)
        };
        assert_eq!(at(10.0), (3, 3, 11.0));
        assert_eq!(at(11.0), (2, 1, 12.0));
        assert_eq!(loom_view_send(view, 11.5, text("toggle"), &int(1), 1), LOOM_OK);
        assert_eq!(at(11.5), (2, 1, 13.0), "the second shadow comes back");
        assert_eq!(at(13.0), (1, 1, f64::INFINITY));
        assert_eq!(at(20.0), (1, 0, f64::INFINITY));
        loom_view_free(view);
    }
}

#[test]
fn runs_timers_when_the_app_says_the_time() {
    let page = page();
    let woken = Cell::new(0);
    let functions = [text("app.ping")];
    let app = app(&woken, &functions);
    let mut view = ptr::null_mut();
    let mut update = ptr::null();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_update(view, 100.0, 100.0, &mut update), LOOM_OK, "{}", error());
        assert_eq!((*update).next, f64::INFINITY);

        assert_eq!(loom_view_send(view, 100.0, text("later"), ptr::null(), 0), LOOM_OK);
        assert_eq!(woken.get(), 1, "the page has something to do at 100.5");
        assert_eq!(loom_view_update(view, 100.25, 100.25, &mut update), LOOM_OK);
        assert_eq!((*update).next, 100.5);
        assert!(loom_view_next_event(view).is_null());

        assert_eq!(loom_view_send(view, 100.25, text("later"), ptr::null(), 0), LOOM_OK);
        assert_eq!(woken.get(), 1, "the app updates at 100.5 anyway, and learns the debounce moved");
        assert_eq!(loom_view_update(view, 100.5, 100.5, &mut update), LOOM_OK);
        assert_eq!((*update).next, 100.75);
        assert!(loom_view_next_event(view).is_null());
        assert_eq!(
            loom_view_update(view, 90.0, 90.0, &mut update),
            LOOM_OK,
            "an earlier time is taken as the last one"
        );
        assert!(loom_view_next_event(view).is_null());

        assert_eq!(loom_view_update(view, 101.0, 101.0, &mut update), LOOM_OK);
        assert_eq!((*update).next, f64::INFINITY);
        let done = &*loom_view_next_event(view);
        assert_eq!(string(done.name), "done");
        assert_eq!(loom_view_update(view, f64::NAN, f64::NAN, &mut update), LOOM_BAD_CALL);
        assert!(update.is_null());
        loom_view_free(view);
    }
}

#[test]
fn subscribes_to_the_app_s_sources() {
    let page = compiled(FEED);
    let feeds = Feeds::default();
    let functions = [text("app.ping"), text("app.feed")];
    let woken = Cell::new(0);
    let app = LoomApp {
        context: ptr::from_ref(&feeds).cast_mut().cast(),
        subscribe: Some(subscribe),
        unsubscribe: Some(unsubscribe),
        wake: None,
        fault: None,
        ..app(&woken, &functions)
    };
    let mut view = ptr::null_mut();
    let mut update = ptr::null();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        feeds.view.set(view as usize);
        assert_eq!(loom_view_update(view, 1.0, 1.0, &mut update), LOOM_OK, "{}", error());
        assert_eq!(*feeds.log.borrow(), ["subscribe 1 1 news"]);
        assert_eq!(feeds.refused.get(), 1);
        assert_eq!((*loom_view_next_event(view)).function, 0, "the first answer runs `on change`");
        assert!(loom_view_next_event(view).is_null());

        assert_eq!(loom_view_deliver(view, 1.0, 1, &int(7)), LOOM_OK);
        assert_eq!((*(*loom_view_next_event(view)).arguments).as_.integer, 7);
        assert_eq!(loom_view_deliver(view, 1.0, 1, &int(7)), LOOM_OK);
        assert!(loom_view_next_event(view).is_null(), "the same value again changes nothing");

        let sport = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text("sport") } };
        assert_eq!(loom_view_set(view, 1.0, text("topic"), &sport), LOOM_OK);
        assert_eq!(loom_view_update(view, 2.0, 2.0, &mut update), LOOM_OK);
        assert_eq!(*feeds.log.borrow(), ["subscribe 1 1 news", "unsubscribe 1", "subscribe 2 1 sport"]);
        assert_eq!(loom_view_deliver(view, 2.0, 1, &int(9)), LOOM_OK, "a late value is no mistake");
        while !loom_view_next_event(view).is_null() {}
        assert_eq!(loom_view_deliver(view, 2.0, 1, &int(9)), LOOM_OK);
        assert!(loom_view_next_event(view).is_null(), "but it is dropped");
        loom_view_free(view);
        assert_eq!(feeds.log.borrow().last().unwrap(), "unsubscribe 2");
    }
}

#[test]
fn waits_for_the_app_s_answers() {
    let page = compiled(FETCH);
    let woken = Cell::new(0);
    let functions = [text("app.fetch")];
    let app = app(&woken, &functions);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_send(view, 0.0, text("ask"), ptr::null(), 0), LOOM_OK);
        assert_eq!(woken.get(), 1, "the timeout is due");
        let one = *loom_view_next_event(view);
        assert_eq!((one.kind, one.function, (*one.arguments).as_.integer), (LOOM_EVENT_CALL, 0, 1));
        let two = *loom_view_next_event(view);
        assert_eq!((two.kind, (*two.arguments).as_.integer), (LOOM_EVENT_CALL, 2));
        assert!(loom_view_next_event(view).is_null());
        assert!(one.call != 0 && two.call != 0 && one.call != two.call);

        assert_eq!(loom_view_answer(view, 0.0, two.call, &int(20), false), LOOM_OK, "{}", error());
        let cancel = &*loom_view_next_event(view);
        assert_eq!((cancel.kind, cancel.call, cancel.argument_count), (LOOM_EVENT_CANCEL, one.call, 0));
        let got = &*loom_view_next_event(view);
        assert_eq!((string(got.name), (*got.arguments).as_.integer), ("got".to_string(), 20));

        assert_eq!(loom_view_answer(view, 0.0, one.call, &int(10), false), LOOM_OK, "a late answer is no mistake");
        assert!(loom_view_next_event(view).is_null(), "but it is dropped");
        let deep = LoomValue { kind: 99, as_: LoomValueAs { integer: 0 } };
        assert_eq!(loom_view_answer(view, 0.0, one.call, &deep, true), LOOM_BAD_CALL);

        assert_eq!(loom_view_send(view, 0.0, text("ask"), ptr::null(), 0), LOOM_OK);
        let three = (*loom_view_next_event(view)).call;
        assert!(!loom_view_next_event(view).is_null());
        let offline = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text("offline") } };
        assert_eq!(loom_view_answer(view, 0.0, three, &offline, true), LOOM_OK, "{}", error());
        assert_eq!((*loom_view_next_event(view)).kind, LOOM_EVENT_CANCEL);
        let failed = &*loom_view_next_event(view);
        let error = string((*failed.arguments).as_.string);
        assert_eq!(
            (failed.kind, failed.function, failed.argument_count, error.as_str()),
            (LOOM_EVENT_FAILED, 0, 1, "offline")
        );
        loom_view_free(view);
    }
}

#[test]
fn asks_the_app_for_values_and_strings() {
    let page = compiled(WORDS);
    let words = Words::default();
    let functions = [text("app.lookup")];
    let app = LoomApp {
        context: ptr::from_ref(&words).cast_mut().cast(),
        call: Some(lookup),
        string: Some(translate),
        ..app(&words.woken, &functions)
    };
    let mut view = ptr::null_mut();
    let mut update = ptr::null();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(*words.strings.borrow(), ["hi %@ 1"], "the same key and arguments are asked once");
        assert_eq!(words.calls.get(), 1);

        assert_eq!(loom_view_send(view, 1.0, text("look"), ptr::null(), 0), LOOM_OK);
        let seen = &*loom_view_next_event(view);
        assert_eq!((string(seen.name), (*seen.arguments).as_.integer), ("seen".to_string(), 10));

        assert_eq!(loom_view_update(view, 1.0, 1.0, &mut update), LOOM_OK);
        let woken = words.woken.get();
        assert_eq!(loom_view_locale(view), LOOM_OK, "{}", error());
        assert_eq!(words.woken.get(), woken + 1);
        assert_eq!(loom_view_update(view, 2.0, 2.0, &mut update), LOOM_OK);
        assert_eq!(*words.strings.borrow(), ["hi %@ 1", "hi %@ 1"]);
        loom_view_free(view);
    }
}

#[test]
fn asks_the_app_to_format() {
    let page = old_compiled(OLD_FORMATS);
    let words = Words::default();
    let app =
        LoomApp { context: ptr::from_ref(&words).cast_mut().cast(), format: Some(format), ..app(&words.woken, &[]) };
    let mut view = ptr::null_mut();
    let mut update = ptr::null();
    let number = format!("{LOOM_FORMAT_NUMBER} {LOOM_VALUE_INT}");
    let now = format!("{LOOM_FORMAT_UTC_OFFSET} {LOOM_VALUE_NONE}");
    let at = format!("{LOOM_FORMAT_UTC_OFFSET} {LOOM_VALUE_NUMBER}");
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(*words.strings.borrow(), [number.clone(), now.clone()]);

        assert_eq!(loom_view_send(view, 1.0, text("look"), ptr::null(), 0), LOOM_OK);
        let seen = &*loom_view_next_event(view);
        let args = core::slice::from_raw_parts(seen.arguments, seen.argument_count);
        assert_eq!((string(args[0].as_.string), args[1].as_.integer), ("1,234".to_string(), 7200));
        assert_eq!(
            *words.strings.borrow(),
            [number.clone(), now.clone(), at.clone()],
            "the number came from the cache"
        );

        assert_eq!(loom_view_locale(view), LOOM_OK);
        assert_eq!(loom_view_update(view, 1.0, 1.0, &mut update), LOOM_OK);
        assert_eq!(words.strings.borrow()[3..], [number, now]);
        loom_view_free(view);
    }
}

#[test]
fn a_page_asks_the_app_for_the_offset_of_a_date() {
    let page = compiled(FORMATS);
    let words = Words::default();
    let app =
        LoomApp { context: ptr::from_ref(&words).cast_mut().cast(), format: Some(format), ..app(&words.woken, &[]) };
    let mut view = ptr::null_mut();
    let number = format!("{LOOM_FORMAT_NUMBER} {LOOM_VALUE_INT}");
    let at = format!("{LOOM_FORMAT_UTC_OFFSET} {LOOM_VALUE_NUMBER}");
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(*words.strings.borrow(), std::slice::from_ref(&number), "the same number is asked once");
        let date = LoomValue { kind: LOOM_VALUE_NUMBER, as_: LoomValueAs { number: 5.0 } };
        assert_eq!(loom_view_send(view, 1.0, text("look"), &date, 1), LOOM_OK);
        let seen = &*loom_view_next_event(view);
        let args = core::slice::from_raw_parts(seen.arguments, seen.argument_count);
        assert_eq!((string(args[0].as_.string), args[1].as_.integer), ("1,234".to_string(), 7200));
        assert_eq!(*words.strings.borrow(), [number.clone(), at.clone()], "the number came from the cache");
        assert_eq!(loom_view_locale(view), LOOM_OK);
        update(view, 1.0);
        assert_eq!(words.strings.borrow()[2..], [number]);
        loom_view_free(view);
    }
}

#[test]
fn refuses_an_app_without_the_page_s_functions() {
    let page = page();
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_BAD_PAGE);
        assert!(view.is_null());
        assert!(error().contains("app.ping"), "{}", error());
        loom_page_free(page);
    }
}

#[test]
fn belongs_to_its_thread() {
    let page = page();
    let woken = Cell::new(0);
    let functions = [text("app.ping")];
    let app = app(&woken, &functions);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
    }
    let address = view as usize;
    let status = std::thread::spawn(move || unsafe {
        loom_view_send(
            address as *mut LoomView,
            0.0,
            LoomString { data: "add".as_ptr().cast(), size: 3 },
            ptr::null(),
            0,
        )
    })
    .join()
    .unwrap();
    assert_eq!(status, LOOM_BAD_CALL);
    unsafe { loom_view_free(view) };
}

const MOVES: &str = r#"
component Page {
    event reduced(is_on: bool)
    state tall = false
    public func grow() { withAnimation(.easeOut(0.4)) { tall = !tall } }
    public func jump() { tall = !tall }
    public func check() { emit reduced(env.reducedMotion) }

    VStack {
        Rectangle().frame(width: 100, height: tall ? 100 : 20).id("top")
        Rectangle().frame(width: 100, height: 20).id("below")
    }.justify(.center)
}
"#;

const TEXT: [LoomNamedColor; 1] = [LoomNamedColor {
    name: LoomString { data: b"text".as_ptr().cast(), size: 4 },
    color: 0xff00_0000,
    gradient: std::ptr::null(),
    material: LoomString { data: std::ptr::null(), size: 0 },
}];

fn theme(less_motion: bool) -> LoomTheme {
    LoomTheme {
        colors: TEXT.as_ptr(),
        color_count: 1,
        fonts: ptr::null(),
        font_count: 0,
        dark: false,
        right_to_left: false,
        less_motion,
        screen_reader: false,
        hold_time: 0.0,
        drag_distance: 0.0,
        hover_keeps_press: false,
        hover_includes_parents: false,
        halves_up: false,
    }
}

unsafe fn update(view: *mut LoomView, now: f64) -> &'static LoomUpdate {
    let mut update = ptr::null();
    assert_eq!(unsafe { loom_view_update(view, now, now, &mut update) }, LOOM_OK, "{}", error());
    unsafe { &*update }
}

unsafe fn corners(view: *mut LoomView, now: f64, item: LoomId) -> Vec<(f64, f64)> {
    let mut out = [LoomPoint { x: 0.0, y: 0.0 }; 4];
    assert!(unsafe { loom_view_corners(view, now, item, out.as_mut_ptr()) });
    out.iter().map(|p| (p.x, p.y)).collect()
}

unsafe fn item(update: &LoomUpdate, id: LoomId) -> (u32, &LoomItem) {
    let items = unsafe { core::slice::from_raw_parts(update.items, update.item_count) };
    let at = items.iter().position(|i| i.id == id).unwrap();
    (at as u32, &items[at])
}

unsafe fn animations(item: &LoomItem) -> &[LoomAnimation] {
    if item.animation_count == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(item.animations, item.animation_count) }
    }
}

unsafe fn keys(animation: &LoomAnimation) -> &[LoomKeyFrame] {
    unsafe { core::slice::from_raw_parts(animation.keys, animation.key_count) }
}

unsafe fn emitted(view: *mut LoomView) -> bool {
    let event = unsafe { &*loom_view_next_event(view) };
    assert_eq!(unsafe { string(event.name) }, "reduced");
    unsafe { (*event.arguments).as_.boolean }
}

#[test]
fn the_smallest_corners_come_back_when_an_item_grows_from_nothing() {
    let page = compiled(
        r#"
extern color text

component Page { Rectangle().cornerRadius(0.5).background(.text).id("a") }
"#,
    );
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK, "{}", error());
        for (now, height, corner) in [(1.0, 0.0, 0.0), (2.0, 400.0, 0.5), (3.0, 0.0, 0.0)] {
            assert_eq!(loom_view_resize(view, 300.0, height, 1.0), LOOM_OK);
            let seen = update(view, now);
            assert_eq!((*item(seen, loom_view_find(view, text("a"))).1.style).corners, [corner; 4], "{height}");
        }
        loom_view_free(view);
    }
}

#[test]
fn a_border_gets_the_gradient_of_its_color() {
    let page = compiled(
        r#"
extern color text

component Page { VStack { Rectangle().frame(width: 20, height: 20).border(.text, 2).id("a") } }
"#,
    );
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    let stops = [LoomStop { at: 0.33, color: 0xff11_1111 }, LoomStop { at: 1.0, color: 0xff22_2222 }];
    let good = LoomEdgeGradient {
        from: LOOM_EDGE_BOTTOM,
        share: false,
        length: 3.0,
        stops: stops.as_ptr(),
        stop_count: stops.len(),
    };
    let themed = |view, gradient: &LoomEdgeGradient| {
        let colors = [LoomNamedColor { gradient, ..TEXT[0] }];
        unsafe { loom_view_theme(view, &LoomTheme { colors: colors.as_ptr(), ..theme(false) }) }
    };
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        for bad in [
            LoomEdgeGradient { from: 4, ..good },
            LoomEdgeGradient { length: 0.0, ..good },
            LoomEdgeGradient { length: f64::NAN, ..good },
            LoomEdgeGradient { stop_count: 0, ..good },
            LoomEdgeGradient { stops: ptr::null(), ..good },
        ] {
            assert_eq!(themed(view, &bad), LOOM_BAD_CALL);
        }
        assert_eq!(themed(view, &good), LOOM_OK, "{}", error());
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        let first = update(view, 1.0);
        let border = &*(*item(first, loom_view_find(view, text("a"))).1.style).border;
        let drawn = &*border.gradient;
        assert_eq!((border.color, drawn.from, drawn.share, drawn.length), (0xff00_0000, LOOM_EDGE_BOTTOM, false, 3.0));
        let drawn = core::slice::from_raw_parts(drawn.stops, drawn.stop_count);
        assert_eq!(
            drawn.iter().map(|s| (s.at, s.color)).collect::<Vec<_>>(),
            [(0.33, 0xff11_1111), (1.0, 0xff22_2222)]
        );
        loom_view_free(view);
    }
}

#[test]
fn a_slider_says_how_far_apart_its_ticks_are() {
    let page = compiled(
        r#"
component Page(apart: number = -1) {
    VStack {
        Slider(2, max: 6, step: 1, ticks: 1).id("a")
        Slider(2, max: 6, step: 1).id("b")
        Slider(2, ticks: 0.25).id("c")
        Slider(2, ticks: apart).id("d")
    }
}
"#,
    );
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        let first = update(view, 1.0);
        let ticks = |name: &str| {
            let control = &*item(first, loom_view_find(view, text(name))).1.as_.control;
            (control.step, control.ticks)
        };
        assert_eq!(["a", "b", "c", "d"].map(ticks), [(1.0, 1.0), (1.0, 0.0), (0.0, 0.25), (0.0, 0.0)]);
        loom_view_free(view);
    }
}

#[test]
fn a_border_is_dashed_from_where_its_phase_says() {
    let page = compiled(
        r#"
extern color text

component Page {
    VStack {
        Rectangle().frame(width: 20, height: 20).stroke(.text, width: 2, dash: [6, 3]).id("a")
        Rectangle().frame(width: 20, height: 20).border(.text, top: 2).id("b")
    }
}
"#,
    );
    let old_page = old_compiled(
        "title \"Dashes\"\nVStack {\n    Rect().frame(width: 20, height: 20).border(.text, width: 2).dash([\"pattern\": [6, 3], \"phase\": 4]).id(\"a\")\n    Rect().frame(width: 20, height: 20).borderSides([\"top\": 2]).dash([6, 3]).id(\"b\")\n}\n",
    );
    for (page, start) in [(page, 0.0), (old_page, 4.0)] {
        let woken = Cell::new(0);
        let app = app(&woken, &[]);
        let mut view = ptr::null_mut();
        unsafe {
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
            loom_page_free(page);
            assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
            let first = update(view, 1.0);
            let dashes = |name: &str| {
                let border = &*(*item(first, loom_view_find(view, text(name))).1.style).border;
                (border.dash, border.gap, border.dash_start)
            };
            assert_eq!(dashes("a"), (6.0, 3.0, start));
            assert_eq!(dashes("b"), (0.0, 0.0, 0.0));
            loom_view_free(view);
        }
    }
}

#[test]
fn a_background_gets_the_material_of_its_color() {
    let page = compiled(
        r#"
extern color header, text

component Page {
    VStack {
        Rectangle().frame(width: 20, height: 20).background(.header).id("a")
        Rectangle().frame(width: 20, height: 20).background(.text).id("b")
    }
}
"#,
    );
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    let themed = |view, material: LoomString| {
        let header = LoomNamedColor { name: text("header"), color: 0xff20_2020, material, ..TEXT[0] };
        let colors = [TEXT[0], header];
        unsafe { loom_view_theme(view, &LoomTheme { colors: colors.as_ptr(), color_count: 2, ..theme(false) }) }
    };
    let none = LoomString { data: ptr::null(), size: 0 };
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(themed(view, LoomString { data: b"\xff".as_ptr().cast(), size: 1 }), LOOM_BAD_CALL);
        assert_eq!(themed(view, LoomString { data: ptr::null(), size: 4 }), LOOM_BAD_CALL);
        assert_eq!(themed(view, text("acrylic")), LOOM_OK, "{}", error());
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        let drawn = |update: &LoomUpdate, id| {
            let style = &*item(update, id).1.style;
            (style.background, string(style.material))
        };
        let first = update(view, 1.0);
        let (a, b) = (loom_view_find(view, text("a")), loom_view_find(view, text("b")));
        assert_eq!(drawn(first, a), (0xff20_2020, "acrylic".to_string()));
        assert_eq!(drawn(first, b), (0xff00_0000, String::new()));

        let restyled = |update: &LoomUpdate| {
            let changes = core::slice::from_raw_parts(update.changes, update.change_count);
            changes.iter().map(|c| (c.index, c.what)).collect::<Vec<_>>()
        };
        for (material, drawn_now) in [(text("mica"), "mica"), (none, ""), (text("acrylic"), "acrylic")] {
            assert_eq!(themed(view, material), LOOM_OK);
            let next = update(view, 2.0);
            let (at, _) = item(next, a);
            assert_eq!(restyled(next), [(at, LOOM_CHANGE_STYLE)], "only the item of the name, to {drawn_now:?}");
            assert_eq!(drawn(next, a), (0xff20_2020, drawn_now.to_string()));
        }
        assert_eq!(themed(view, text("acrylic")), LOOM_OK);
        assert_eq!(update(view, 3.0).change_count, 0, "the same theme changes nothing");

        for (first, last, expected) in [(text("acrylic"), none, ""), (none, text("mica"), "mica")] {
            let named = |color, material| LoomNamedColor { name: text("header"), color, material, ..TEXT[0] };
            let colors = [TEXT[0], named(0xff11_1111, first), named(0xff22_2222, last)];
            let twice = LoomTheme { colors: colors.as_ptr(), color_count: 3, ..theme(false) };
            assert_eq!(loom_view_theme(view, &twice), LOOM_OK, "{}", error());
            assert_eq!(drawn(update(view, 4.0), a), (0xff22_2222, expected.to_string()), "the last of a name counts");
        }
        loom_view_free(view);
    }
}

#[test]
fn sends_what_moves_and_where_it_is() {
    let page = compiled(MOVES);
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        let first = update(view, 1.0);
        let below = loom_view_find(view, text("below"));
        assert!(first.moving_until < 1.0);
        assert!(animations(item(first, below).1).is_empty(), "the first update never animates");
        let before = corners(view, 1.0, below);
        let frame = item(first, below).1.frame;

        assert_eq!(loom_view_send(view, 0.0, text("grow"), ptr::null(), 0), LOOM_OK);
        let grown = update(view, 2.0);
        assert!((grown.moving_until - 2.4).abs() < 1e-9);
        let (at, moved) = item(grown, below);
        let changes = core::slice::from_raw_parts(grown.changes, grown.change_count);
        let change = changes.iter().find(|c| c.index == at).unwrap();
        assert_eq!(change.what, LOOM_CHANGE_FRAME | LOOM_CHANGE_ANIMATIONS);
        let moved = moved.frame;
        let [animation] = animations(item(grown, below).1) else { panic!("one animation") };
        let first_id = animation.id;
        assert_eq!((animation.property, animation.start, animation.duration), (LOOM_PROPERTY_FRAME, 2.0, 0.4));
        let [from, to] = keys(animation) else { panic!("two keys") };
        let dy = frame.y - moved.y;
        assert_eq!((from.at, from.value, to.at, to.value), (0.0, [0.0, dy, 0.0, 0.0], 1.0, [0.0; 4]));
        assert_eq!(from.curve.kind, LOOM_CURVE_BEZIER);
        assert!((loom_curve_at(&from.curve, 0.5) - 0.5).abs() > 0.05);
        assert_eq!(corners(view, 2.0, below), before, "it starts where it was");
        let (cx, cy) = (before[0].0 + 1.0, before[0].1 + 1.0);
        assert_eq!(loom_view_at(view, 2.0, LoomPoint { x: cx, y: cy }), below);
        assert_ne!(loom_view_at(view, 9.0, LoomPoint { x: cx, y: cy }), below);

        let halfway = corners(view, 2.2, below);
        assert!(halfway[0].1 != before[0].1 && halfway[0].1 != before[0].1 - dy);
        assert_eq!(loom_view_send(view, 0.0, text("grow"), ptr::null(), 0), LOOM_OK);
        let back = update(view, 2.2);
        let [again] = animations(item(back, below).1) else { panic!("one animation") };
        assert_ne!(again.id, first_id);
        let again_id = again.id;
        assert_eq!((again.start, again.duration), (2.2, 0.4));
        assert_eq!(corners(view, 2.2, below), halfway, "an interrupted move starts where it is");
        assert!((back.moving_until - 2.6).abs() < 1e-9);

        assert_eq!(loom_view_send(view, 0.0, text("jump"), ptr::null(), 0), LOOM_OK);
        let jumped = update(view, 2.3);
        let [retargeted] = animations(item(jumped, below).1) else { panic!("one animation") };
        assert_ne!(retargeted.id, again_id);
        assert_eq!(
            (retargeted.start, retargeted.duration),
            (2.2, 0.4),
            "a change without animation goes on moving to the new place"
        );
        assert_eq!(item(jumped, below).1.frame.y, moved.y);

        let still = update(view, 5.0);
        assert!(still.moving_until < 5.0);

        assert_eq!(loom_view_send(view, 0.0, text("check"), ptr::null(), 0), LOOM_OK);
        assert!(!emitted(view));
        assert_eq!(loom_view_theme(view, &theme(true)), LOOM_OK);
        let themed = update(view, 6.0);
        assert!(themed.moving_until < 6.0, "a new theme never animates");
        assert_eq!(loom_view_send(view, 0.0, text("check"), ptr::null(), 0), LOOM_OK);
        assert!(emitted(view));
        loom_view_free(view);
    }
}

const GLIDES: &str = r#"
extern color red

component Page {
    state wide = false
    public func widen() { wide = true }

    VStack {
        VStack {
            for i in range(200) {
                Rectangle().fill(.red).frame(width: 20, height: 4).margin(leading: wide ? i : 0)
                    .animation(.easeOut(1), for: .all)
            }
        }.frame(width: wide ? 400 : 100).animation(.easeOut(1), for: .all).id("glides")
        Spacer()
    }
}
"#;

#[test]
fn the_animations_of_a_gliding_container_s_children_stay_until_the_next_update() {
    let page = compiled(GLIDES);
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &LoomTheme { right_to_left: true, ..theme(false) }), LOOM_OK);
        assert_eq!(loom_view_resize(view, 500.0, 900.0, 1.0), LOOM_OK);
        update(view, 1.0);
        assert_eq!(loom_view_send(view, 0.0, text("widen"), ptr::null(), 0), LOOM_OK);
        let widened = update(view, 2.0);
        let glides = item(widened, loom_view_find(view, text("glides"))).0;
        let items = core::slice::from_raw_parts(widened.items, widened.item_count);
        let held: Vec<_> = items.iter().filter(|i| i.parent == glides).map(|i| animations(i)).collect();
        assert_eq!(held.len(), 200);
        for i in items {
            corners(view, 2.5, i.id);
        }
        for (i, animations) in held.into_iter().enumerate() {
            let [animation] = animations else { panic!("one animation") };
            assert_eq!((animation.property, animation.components & 1), (LOOM_PROPERTY_FRAME, 1));
            let [from, to] = keys(animation) else { panic!("two keys") };
            assert_eq!((from.value[0], to.value[0]), (i as f64 - 300.0, 0.0));
        }
        loom_view_free(view);
    }
}

const LEVELS: &str = r#"
component Page {
    state level = 0.25
    state on = false
    public func slide() { withAnimation(.easeOut(0.4)) { level = 0.75; on = true } }
    public func jump() { level = 0 }

    VStack {
        Slider($level).id("slider")
        Progress(level).id("progress")
        Toggle($on).id("switch")
    }
}
"#;

#[test]
fn the_value_of_a_control_is_animated() {
    let page = compiled(LEVELS);
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        update(view, 1.0);
        let ids = ["slider", "progress", "switch"].map(|name| loom_view_find(view, text(name)));

        assert_eq!(loom_view_send(view, 0.0, text("slide"), ptr::null(), 0), LOOM_OK);
        let slid = update(view, 2.0);
        for (id, from, to) in [(ids[0], 0.25, 0.75), (ids[1], 0.25, 0.75), (ids[2], 0.0, 1.0)] {
            let control = item(slid, id).1;
            assert_eq!((*control.as_.control).value, to);
            let [animation] = animations(control) else { panic!("one animation") };
            assert_eq!((animation.property, animation.components), (LOOM_PROPERTY_VALUE, 1));
            assert_eq!((animation.start, animation.duration), (2.0, 0.4));
            let [first, last] = keys(animation) else { panic!("two keys") };
            assert_eq!((first.value[0], last.value[0]), (from, to));
        }

        assert!(update(view, 5.0).moving_until < 5.0);
        assert_eq!(loom_view_send(view, 0.0, text("jump"), ptr::null(), 0), LOOM_OK);
        let jumped = update(view, 6.0);
        assert!(animations(item(jumped, ids[0]).1).is_empty(), "a change without animation is at once");
        loom_view_free(view);
    }
}

const LEAVES: &str = r#"
component Page {
    state shown = true
    public func hide() { withAnimation(.easeOut(0.3)) { shown = false } }
    public func show() { shown = true }

    VStack(alignment: .center) {
        if shown {
            VStack(alignment: .center) {
                Rectangle().frame(width: 10, height: 10)
                    .transition(.scale(from: 0.6) + .fade, out: .fade, .easeOut(0.3)).id("badge")
            }
            .justify(.center).frame(width: 100, height: 20)
            .transition(.scale(from: 0.2) + .fade, .easeInOut(0.2)).id("card")
        }
        Rectangle().frame(width: 100, height: 20).scale(1, press: 0.9).onTap { shown = true }.id("below")
    }.justify(.center)
}
"#;

unsafe fn removed(update: &LoomUpdate) -> &[LoomId] {
    if update.removed_count == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(update.removed, update.removed_count) }
    }
}

unsafe fn find(update: &LoomUpdate, id: LoomId) -> Option<&LoomItem> {
    let items = unsafe { core::slice::from_raw_parts(update.items, update.item_count) };
    items.iter().find(|i| i.id == id)
}

unsafe fn press(view: *mut LoomView, action: LoomPointerAction, x: f64, y: f64, time: f64) -> LoomId {
    unsafe { point(view, action, x, y, time) }.item
}

unsafe fn point(view: *mut LoomView, action: LoomPointerAction, x: f64, y: f64, time: f64) -> LoomPointerResult {
    let pointer = LoomPointer {
        action,
        kind: LOOM_POINTER_MOUSE,
        id: 0,
        button: 0,
        modifiers: 0,
        clicks: 1,
        position: LoomPoint { x, y },
        wheel: LoomPoint { x: 0.0, y: 0.0 },
        phase: 0,
        momentum: false,
        precise: false,
        taken: false,
        amount: 0.0,
        time,
    };
    let mut result = LoomPointerResult { flags: 0, item: 0, scroll: 0, cursor: 0 };
    assert_eq!(unsafe { loom_view_pointer(view, &pointer, &mut result) }, LOOM_OK, "{}", error());
    result
}

const POINTS: &str = r#"
component Page {
    VStack {
        Rectangle().frame(width: 100, height: 40).id("hand").cursor(.hand)
        Rectangle().frame(width: 100, height: 40).id("plain")
    }
}
"#;

#[test]
fn a_pointer_move_says_the_cursor_without_waiting_for_an_update() {
    let page = compiled(POINTS);
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        update(view, 1.0);
        let hand = corners(view, 1.0, loom_view_find(view, text("hand")))[0];
        let plain = corners(view, 1.0, loom_view_find(view, text("plain")))[0];
        let over = point(view, LOOM_POINTER_MOVE, hand.0 + 50.0, hand.1 + 20.0, 1.1);
        assert_eq!(over.cursor, LOOM_CURSOR_HAND);
        assert!(update(view, 1.1).change_count == 0, "nothing on the page changes, so the move alone has to say it");
        let off = point(view, LOOM_POINTER_MOVE, plain.0 + 50.0, plain.1 + 20.0, 1.2);
        assert_eq!(off.cursor, LOOM_CURSOR_ARROW);
        loom_view_free(view);
    }
}

const RIPPLES: &str = r#"
extern modifier sheen(color: string? = nil)

component Page {
    state on = false
    public func flip() { on = !on }

    VStack {
        Rectangle().frame(width: 100, height: 20).id("plain").sheen()
        Rectangle().frame(width: 100, height: 20).id("tab").sheen(on ? "lightButtonBgOver" : "windowBgOver")
        Rectangle().frame(width: 100, height: 20).id("none")
    }
}
"#;

const OLD_RIPPLES: &str = "title \"Ripples\"\nimport app\nstate on = false\non flip() { on = !on }\n\
VStack(spacing: 0) {\n    Rect().frame(width: 100, height: 20).id(\"plain\").sheen()\n\
    Rect().frame(width: 100, height: 20).id(\"tab\").sheen(on ? \"lightButtonBgOver\" : \"windowBgOver\")\n\
    Rect().frame(width: 100, height: 20).id(\"none\")\n}\n";

unsafe fn modifiers(item: &LoomItem) -> Vec<Vec<String>> {
    if item.modifiers.is_null() {
        return Vec::new();
    }
    let list = unsafe { &*item.modifiers };
    assert_eq!(list.kind, LOOM_VALUE_ITEMS);
    let list = unsafe { core::slice::from_raw_parts(list.as_.items.data, list.as_.items.size) };
    list.iter()
        .map(|m| {
            assert_eq!(m.kind, LOOM_VALUE_ITEMS);
            let values = unsafe { core::slice::from_raw_parts(m.as_.items.data, m.as_.items.size) };
            let said =
                |v: &LoomValue| if v.kind == LOOM_VALUE_NONE { "none".into() } else { unsafe { string(v.as_.string) } };
            values.iter().map(said).collect()
        })
        .collect()
}

#[test]
fn carries_the_app_s_own_modifiers() {
    for (page, bare) in [(compiled(RIPPLES), [vec!["sheen", "none"]]), (old_compiled(OLD_RIPPLES), [vec!["sheen"]])] {
        let woken = Cell::new(0);
        let app = app(&woken, &[]);
        let mut view = ptr::null_mut();
        unsafe {
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
            loom_page_free(page);
            assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
            assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
            let first = update(view, 1.0);
            let find = |name: &str| loom_view_find(view, text(name));
            let (plain, tab, none) = (find("plain"), find("tab"), find("none"));
            assert_eq!(modifiers(item(first, plain).1), bare);
            assert_eq!(modifiers(item(first, tab).1), [["sheen", "windowBgOver"]]);
            assert!(item(first, none).1.modifiers.is_null());

            assert_eq!(loom_view_send(view, 0.0, text("flip"), ptr::null(), 0), LOOM_OK);
            let flipped = update(view, 2.0);
            let (at, changed) = item(flipped, tab);
            assert_eq!(modifiers(changed), [["sheen", "lightButtonBgOver"]]);
            let changes = core::slice::from_raw_parts(flipped.changes, flipped.change_count);
            assert!(changes.iter().any(|c| c.index == at && c.what & LOOM_CHANGE_CONTENT != 0), "the app hears of it");
            assert_eq!(modifiers(item(flipped, plain).1), bare);
            loom_view_free(view);
        }
    }
}

#[test]
fn leaving_items_stay_until_their_exit_ends() {
    let page = compiled(LEAVES);
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        let first = update(view, 1.0);
        let card = loom_view_find(view, text("card"));
        let below = loom_view_find(view, text("below"));
        let place = corners(view, 1.0, card);
        let before = find(first, below).unwrap().frame.y;

        assert_eq!(loom_view_send(view, 0.0, text("hide"), ptr::null(), 0), LOOM_OK);
        let hidden = update(view, 2.0);
        let leaving = find(hidden, card).expect("a leaving item stays");
        assert_ne!(leaving.flags & LOOM_IS_LEAVING, 0);
        assert!(removed(hidden).is_empty());
        let mut properties: Vec<u32> = animations(leaving).iter().map(|a| a.property).collect();
        properties.sort_unstable();
        assert_eq!(properties, [LOOM_PROPERTY_FADE, LOOM_PROPERTY_GROW]);
        for a in animations(leaving) {
            let [from, to] = keys(a) else { panic!("two keys") };
            let expected = if a.property == LOOM_PROPERTY_FADE { 0.0 } else { 0.2 };
            assert_eq!((from.value[0], to.value[0], a.start, a.duration), (1.0, expected, 2.0, 0.2));
        }
        assert!(hidden.next > 2.0 && hidden.next <= 2.2 + 1e-9, "next is {}", hidden.next);
        assert_eq!(find(hidden, below).unwrap().frame.y, before - 10.0, "its siblings close the gap at once");
        assert_eq!(corners(view, 2.0, card), place, "it stays where it was");
        let inside = LoomPoint { x: place[0].0 + 50.0, y: place[0].1 + 5.0 };
        assert_ne!(loom_view_at(view, 2.0, inside), card, "the pointer goes through it");

        assert_eq!(loom_view_send(view, 0.0, text("show"), ptr::null(), 0), LOOM_OK);
        let shown = update(view, 2.1);
        let again = loom_view_find(view, text("card"));
        assert_ne!(again, card, "a new item, while the old one leaves");
        assert_ne!(find(shown, card).unwrap().flags & LOOM_IS_LEAVING, 0);
        let new = find(shown, again).unwrap();
        assert_eq!(new.flags & LOOM_IS_LEAVING, 0);
        let grow = animations(new).iter().find(|a| a.property == LOOM_PROPERTY_GROW).expect("it grows in");
        assert_eq!(keys(grow)[0].value[0], 0.2);
        let badge = find(shown, loom_view_find(view, text("badge"))).unwrap();
        let pop =
            animations(badge).iter().find(|a| a.property == LOOM_PROPERTY_GROW).expect("its own transition plays");
        assert_eq!(keys(pop)[0].value[0], 0.6);

        let gone = update(view, 2.25);
        assert_eq!(removed(gone), [card]);
        assert!(find(gone, card).is_none());
        assert!(find(gone, again).is_some());

        update(view, 5.0);
        let at = corners(view, 5.0, below)[0];
        press(view, LOOM_POINTER_DOWN, at.0 + 50.0, at.1 + 10.0, 5.0);
        let down = update(view, 5.0);
        let pressed = animations(find(down, below).unwrap());
        let [grow] = pressed else { panic!("one animation, not {}", pressed.len()) };
        let [from, to] = keys(grow) else { panic!("two keys") };
        assert_eq!((grow.property, grow.duration), (LOOM_PROPERTY_GROW, 0.3));
        assert_eq!((from.value[0], to.value[0]), (1.0, 0.9));
        assert_eq!(from.curve.kind, LOOM_CURVE_SPRING);
        press(view, LOOM_POINTER_UP, at.0 + 50.0, at.1 + 10.0, 5.1);
        let up = update(view, 5.1);
        let [back] = animations(find(up, below).unwrap()) else { panic!("one animation") };
        let [from, to] = keys(back) else { panic!("two keys") };
        assert!(
            from.value[0] < 1.0 && (from.value[0] - 0.9).abs() > 1e-3,
            "it springs back from where it is: {}",
            from.value[0]
        );
        assert_eq!((back.start, to.value[0]), (5.1, 1.0));
        loom_view_free(view);
    }
}

const SWAPS: &str = r#"
component Page {
    state count = 1
    state shakes = 0
    state lifted: number = 0
    public func bump() { count = count + 1 }
    public func shake() { shakes = shakes + 1 }
    public func lift() { withAnimation(.easeOut(0.3)) { lifted = 10 } }

    VStack(spacing: 8, alignment: .center) {
        Text("\(count)").textTransition(.push).keyframes(y: [0, -4, 0], duration: 1, repeat: .forever).id("count")
        Rectangle().frame(width: 40, height: 40)
            .keyframes(scale: [1, 1.2, 1], opacity: [1, 0.5], duration: 0.4, repeat: 2, reverses: true, restart: shakes)
            .id("shake")
        Rectangle().frame(width: 40, height: 40).keyframes(x: [0, 10], y: [0, -5, 0], duration: 1, curve: .easeIn).id("pair")
        Rectangle().frame(width: 40, height: 40).offset(y: lifted)
            .keyframes(x: [0, 10, 0], duration: 1, repeat: .forever).id("drift")
    }.justify(.center)
}
"#;

const OLD_SWAPS: &str = "title \"Swaps\"\nstate count = 1\nstate shakes = 0\nstate lifted = 0\n\
on bump() { count = count + 1 }\non shake() { shakes = shakes + 1 }\n\
on lift() { withAnimation(0.3) { lifted = 10 } }\n\
VStack {\n    Text(\"\\(count)\").contentTransition(\"push\").keyframes(y: [0, -4, 0], duration: 1, repeat: true)\
.id(\"count\")\n\
    Rect().frame(width: 40, height: 40).keyframes(scale: [1, 1.2, 1], opacity: [1, 0.5], duration: 0.4, \
repeat: 2, autoreverse: true, restart: shakes).id(\"shake\")\n\
    Rect().frame(width: 40, height: 40).keyframes(x: [0, 10], y: [0, -5, 0], xCurve: \"easeIn\", duration: 1)\
.id(\"pair\")\n\
    Rect().frame(width: 40, height: 40).offset(y: lifted).keyframes(x: [0, 10, 0], duration: 1, repeat: true)\
.id(\"drift\")\n}\n";

fn components(animations: &[LoomAnimation], property: LoomProperty) -> Vec<u8> {
    let mut out: Vec<u8> = animations.iter().filter(|a| a.property == property).map(|a| a.components).collect();
    out.sort_unstable();
    out
}

unsafe extern "C" fn line(_: *mut c_void, _: *const LoomText, size: *mut LoomTextSize) {
    unsafe { *size = LoomTextSize { width: 20.0, height: 16.0, baseline: 12.0, last_baseline: 12.0, lines: 1 } };
}

#[test]
fn key_frames_and_changed_texts_play() {
    for (page, y_curve) in [(compiled(SWAPS), LOOM_CURVE_BEZIER), (old_compiled(OLD_SWAPS), LOOM_CURVE_LINEAR)] {
        let woken = Cell::new(0);
        let app = LoomApp { measure_text: Some(line), ..app(&woken, &[]) };
        let mut view = ptr::null_mut();
        unsafe {
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
            loom_page_free(page);
            assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
            assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
            let first = update(view, 1.0);
            let shake = loom_view_find(view, text("shake"));
            let played = animations(find(first, shake).unwrap());
            let mut properties: Vec<u32> = played.iter().map(|a| a.property).collect();
            properties.sort_unstable();
            assert_eq!(properties, [LOOM_PROPERTY_OPACITY, LOOM_PROPERTY_SCALE]);
            for a in played {
                assert_eq!((a.start, a.duration, a.times, a.reverses), (1.0, 0.4, 4.0, true));
            }
            let scale = played.iter().find(|a| a.property == LOOM_PROPERTY_SCALE).unwrap();
            let scales: Vec<(f64, f64)> = keys(scale).iter().map(|k| (k.at, k.value[0])).collect();
            assert_eq!(scales, [(0.0, 1.0), (0.5, 1.2), (1.0, 1.0)]);
            let opacity = played.iter().find(|a| a.property == LOOM_PROPERTY_OPACITY).unwrap();
            assert_eq!(keys(opacity).iter().map(|k| k.value[0]).collect::<Vec<_>>(), [1.0, 0.5]);
            assert_eq!(scale.components, 0b11);
            let pair = animations(find(first, loom_view_find(view, text("pair"))).unwrap());
            assert_eq!(components(pair, LOOM_PROPERTY_OFFSET), [0b1, 0b10], "x and y play apart");
            let x = pair.iter().find(|a| a.components == 0b1).unwrap();
            let y = pair.iter().find(|a| a.components == 0b10).unwrap();
            assert_eq!(keys(x).iter().map(|k| k.value[0]).collect::<Vec<_>>(), [0.0, 10.0]);
            assert_eq!(keys(x)[0].curve.kind, LOOM_CURVE_BEZIER, "on its own curve");
            assert_eq!(
                keys(y).iter().map(|k| (k.at, k.value[1])).collect::<Vec<_>>(),
                [(0.0, 0.0), (0.5, -5.0), (1.0, 0.0)]
            );
            assert_eq!(keys(y)[0].curve.kind, y_curve);

            let still = update(view, 1.5);
            assert!(
                find(still, shake).is_none_or(|i| animations(i).iter().all(|a| a.start == 1.0)),
                "an unchanged record doesn't restart"
            );
            assert_eq!(loom_view_send(view, 0.0, text("shake"), ptr::null(), 0), LOOM_OK);
            let again = update(view, 3.0);
            assert!(animations(find(again, shake).unwrap()).iter().all(|a| a.start == 3.0), "a new record restarts");

            let drift = loom_view_find(view, text("drift"));
            assert_eq!(loom_view_send(view, 0.0, text("lift"), ptr::null(), 0), LOOM_OK);
            let lifted = animations(find(update(view, 3.5), drift).unwrap());
            assert_eq!(
                components(lifted, LOOM_PROPERTY_OFFSET),
                [0b1, 0b10],
                "the lift moves y while x key frames play"
            );
            let lift = lifted.iter().find(|a| a.components == 0b10).unwrap();
            assert_eq!(
                (lift.start, lift.duration, keys(lift)[0].value[1], keys(lift)[1].value[1]),
                (3.5, 0.3, 0.0, 10.0)
            );

            let count = loom_view_find(view, text("count"));
            let bob = |list: &[LoomAnimation]| {
                let found: Vec<(u8, f64, f64)> = list
                    .iter()
                    .filter(|a| a.property == LOOM_PROPERTY_OFFSET)
                    .map(|a| (a.components, a.start, a.times))
                    .collect();
                assert_eq!(found, [(0b10, 1.0, f64::INFINITY)], "the bob plays on");
            };
            let place = corners(view, 3.0, count);
            assert_eq!(loom_view_send(view, 0.0, text("bump"), ptr::null(), 0), LOOM_OK);
            let bumped = update(view, 4.0);
            let new = find(bumped, count).expect("the text keeps its item");
            bob(animations(new));
            let push = animations(new).iter().find(|a| a.property == LOOM_PROPERTY_SHIFT).expect("it pushes in");
            let [from, to] = keys(push) else { panic!("two keys") };
            let height = place[2].1 - place[0].1;
            assert_eq!(height, 16.0);
            assert_eq!((push.property, push.duration), (LOOM_PROPERTY_SHIFT, 0.22));
            assert_eq!((from.value[1], to.value[1]), (-height, 0.0));
            let old: Vec<&LoomItem> = core::slice::from_raw_parts(bumped.items, bumped.item_count)
                .iter()
                .filter(|i| i.flags & LOOM_IS_LEAVING != 0)
                .collect();
            let [old] = old[..] else { panic!("the old text leaves") };
            bob(animations(old));
            let out = animations(old).iter().find(|a| a.property == LOOM_PROPERTY_SHIFT).expect("it pushes out");
            let [from, to] = keys(out) else { panic!("two keys") };
            assert_eq!((out.property, from.value[1], to.value[1]), (LOOM_PROPERTY_SHIFT, 0.0, height));
            assert_eq!(corners(view, 4.0, old.id), place, "it stays where it was");
            assert!(bumped.next <= 4.22 + 1e-9, "next is {}", bumped.next);
            let old = old.id;
            let later = update(view, 4.1);
            let held = find(later, old).expect("it is still leaving");
            assert!(animations(held).iter().any(|a| a.property == LOOM_PROPERTY_SHIFT), "it keeps its exit");
            let gone = update(view, 4.3);
            assert_eq!(removed(gone), [old]);

            assert_eq!(loom_view_send(view, 0.0, text("bump"), ptr::null(), 0), LOOM_OK);
            update(view, 5.0);
            assert_eq!(loom_view_send(view, 0.0, text("bump"), ptr::null(), 0), LOOM_OK);
            let twice = update(view, 5.11);
            let leaving = core::slice::from_raw_parts(twice.items, twice.item_count);
            assert_eq!(leaving.iter().filter(|i| i.flags & LOOM_IS_LEAVING != 0).count(), 2, "both old texts leave");
            let [old] = core::slice::from_raw_parts(twice.items, twice.item_count)
                .iter()
                .filter(|i| i.flags & LOOM_IS_LEAVING != 0)
                .filter(|i| animations(i).iter().any(|a| a.property == LOOM_PROPERTY_SHIFT && a.start == 5.11))
                .collect::<Vec<_>>()[..]
            else {
                panic!("the text that was coming in leaves")
            };
            let out = animations(old).iter().find(|a| a.property == LOOM_PROPERTY_SHIFT && a.start == 5.11).unwrap();
            let from = keys(out)[0].value[1];
            assert!(-height < from && from < 0.0, "it leaves from where it was coming in: {from}");
            loom_view_free(view);
        }
    }
}

#[test]
fn inputs_run_the_page_up_to_their_time() {
    let page = page();
    let woken = Cell::new(0);
    let functions = [text("app.ping")];
    let app = app(&woken, &functions);
    let mut view = ptr::null_mut();
    let mut update = ptr::null();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_update(view, 100.0, 5000.0, &mut update), LOOM_OK, "{}", error());
        assert_eq!(loom_view_send(view, 103.0, text("later"), ptr::null(), 0), LOOM_OK);
        assert_eq!(loom_view_update(view, 103.0, 1403.0, &mut update), LOOM_OK);
        assert_eq!((*update).next, 103.5, "the timer counts from the input, whatever the time of day does");

        assert_eq!(loom_view_send(view, 104.0, text("add"), &int(2), 1), LOOM_OK);
        let done = &*loom_view_next_event(view);
        assert_eq!((string(done.name), (*done.arguments).as_.integer), ("done".to_string(), 0));
        assert_eq!((*loom_view_next_event(view)).kind, LOOM_EVENT_CALL);
        assert_eq!(string((*loom_view_next_event(view)).name), "added");
        assert!(loom_view_next_event(view).is_null());
        assert_eq!(loom_view_send(view, f64::NAN, text("add"), &int(2), 1), LOOM_BAD_CALL);
        loom_view_free(view);
    }
}

#[test]
fn a_wait_counts_from_the_input() {
    let page = compiled(FETCH);
    let woken = Cell::new(0);
    let functions = [text("app.fetch")];
    let app = app(&woken, &functions);
    let mut view = ptr::null_mut();
    let mut update = ptr::null();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_update(view, 100.0, 100.0, &mut update), LOOM_OK, "{}", error());
        assert_eq!(loom_view_send(view, 500.0, text("ask"), ptr::null(), 0), LOOM_OK);
        assert_eq!(loom_view_update(view, 500.0, 500.0, &mut update), LOOM_OK);
        assert_eq!((*update).next, 560.0);
        loom_view_free(view);
    }
}

const CLOCK: &str = r#"
component Page {
    event t(time: date?)
    state now: date? = nil from time.now(every: 1)
    public func look() { emit t(now) }

    Text("x")
}
"#;

unsafe fn seen(view: *mut LoomView, now: f64) -> f64 {
    assert_eq!(unsafe { loom_view_send(view, now, text("look"), ptr::null(), 0) }, LOOM_OK);
    let event = unsafe { &*loom_view_next_event(view) };
    unsafe { (*event.arguments).as_.number }
}

#[test]
fn the_time_of_day_comes_apart_from_the_clock() {
    let page = compiled(CLOCK);
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    let mut update = ptr::null();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_update(view, 10.0, 5000.25, &mut update), LOOM_OK, "{}", error());
        assert_eq!(seen(view, 10.0), 5000.25);
        assert_eq!((*update).next, 10.75, "it ticks on the second of the time of day");
        assert_eq!(loom_view_update(view, 10.75, 5001.0, &mut update), LOOM_OK);
        assert_eq!(seen(view, 10.75), 5001.0);

        assert_eq!(loom_view_update(view, 11.0, 1400.75, &mut update), LOOM_OK);
        assert_eq!((*update).next, 11.25, "set back an hour and a half second, it ticks on the new second");
        assert_eq!(loom_view_update(view, 11.25, 1401.0, &mut update), LOOM_OK);
        assert_eq!(seen(view, 11.25), 1401.0);
        loom_view_free(view);
    }
}

#[test]
fn a_pointer_finds_what_is_there_at_its_time() {
    let page = compiled(MOVES);
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        update(view, 1.0);
        let below = loom_view_find(view, text("below"));
        assert_eq!(loom_view_send(view, 2.0, text("grow"), ptr::null(), 0), LOOM_OK);
        update(view, 2.0);
        let start = corners(view, 2.0, below)[0];
        let end = corners(view, 2.4, below)[0];
        assert!(end.1 > start.1 + 30.0);
        let middle = start.0 + 50.0;
        assert_ne!(press(view, LOOM_POINTER_MOVE, middle, end.1 + 10.0, 2.0), below);
        assert_eq!(press(view, LOOM_POINTER_MOVE, middle, end.1 + 10.0, 2.4), below, "by then it had moved there");
        loom_view_free(view);
    }
}

const DATED: &str = r#"
component Page {
    state t = once(time.now())

    Text(format.date(t, .relative))
}
"#;

#[test]
fn a_relative_date_is_asked_again_when_the_day_changes() {
    let page = compiled(DATED);
    let words = Words::default();
    let app =
        LoomApp { context: ptr::from_ref(&words).cast_mut().cast(), format: Some(format), ..app(&words.woken, &[]) };
    let mut view = ptr::null_mut();
    let mut update = ptr::null();
    let dates = || words.strings.borrow().iter().filter(|s| s.starts_with(&format!("{LOOM_FORMAT_DATE} "))).count();
    let eleven = 20_000.0 * 86_400.0 + 23.0 * 3600.0 - 7200.0;
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_update(view, 10.0, eleven, &mut update), LOOM_OK, "{}", error());
        assert_eq!(dates(), 1);
        assert_eq!((*update).next, 3610.0, "midnight where the user is, two hours east of UTC");

        assert_eq!(loom_view_update(view, 3609.0, eleven + 3599.0, &mut update), LOOM_OK);
        assert_eq!(dates(), 1);
        assert_eq!(loom_view_update(view, 3610.0, eleven + 3600.0, &mut update), LOOM_OK);
        assert_eq!(dates(), 2, "a new day asks again");
        assert_eq!((*update).next, 3610.0 + 86_400.0);

        assert_eq!(loom_view_update(view, 3700.0, eleven - 7200.0, &mut update), LOOM_OK);
        assert_eq!(dates(), 3, "so does the clock being set");
        assert_eq!((*update).next, 3700.0 + 3.0 * 3600.0, "midnight is three hours away again");
        loom_view_free(view);
    }
}

#[test]
fn a_page_without_relative_dates_never_wakes_at_midnight() {
    for page in [compiled(FORMATS), old_compiled(OLD_FORMATS)] {
        let words = Words::default();
        let app = LoomApp {
            context: ptr::from_ref(&words).cast_mut().cast(),
            format: Some(format),
            ..app(&words.woken, &[])
        };
        let mut view = ptr::null_mut();
        let mut update = ptr::null();
        unsafe {
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
            loom_page_free(page);
            assert_eq!(loom_view_update(view, 10.0, 1_700_000_000.0, &mut update), LOOM_OK, "{}", error());
            assert_eq!((*update).next, f64::INFINITY);
            loom_view_free(view);
        }
    }
}

const FOREVER: &str = r#"
extern library app { async func forever(n: int) -> int }

component Page {
    event got(value: int)
    public func ask() {
        let v = await(timeout: nil) app.forever(1)
        emit got(v)
    }
    public func second() {
        let v = await(timeout: 5) app.forever(2)
        emit got(v)
    }

    Text("x")
}
"#;

const OLD_FOREVER: &str = "title \"Forever\"\nimport app\n\
on ask() {\n    let v = await app.forever(1)\n    emit(\"got\", v)\n}\n\
on second() {\n    let v = await(timeout: 5) app.forever(2)\n    emit(\"got\", v)\n}\nText(\"x\")\n";

#[test]
fn a_function_without_a_timeout_is_awaited_as_long_as_it_takes() {
    for page in [compiled(FOREVER), old_compiled(OLD_FOREVER)] {
        let woken = Cell::new(0);
        let functions = [text("app.forever")];
        let app = app(&woken, &functions);
        let mut view = ptr::null_mut();
        let mut update = ptr::null();
        unsafe {
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
            loom_page_free(page);
            assert_eq!(loom_view_update(view, 100.0, 100.0, &mut update), LOOM_OK, "{}", error());
            assert_eq!(loom_view_send(view, 100.0, text("ask"), ptr::null(), 0), LOOM_OK);
            let call = (*loom_view_next_event(view)).call;
            assert_eq!(loom_view_update(view, 100.0, 100.0, &mut update), LOOM_OK);
            assert_eq!((*update).next, f64::INFINITY);
            assert_eq!(loom_view_update(view, 100_000.0, 100_000.0, &mut update), LOOM_OK);
            assert!(loom_view_next_event(view).is_null());
            assert_eq!(loom_view_answer(view, 100_000.0, call, &int(4), false), LOOM_OK);
            let got = &*loom_view_next_event(view);
            assert_eq!((string(got.name), (*got.arguments).as_.integer), ("got".to_string(), 4));

            assert_eq!(loom_view_send(view, 100_000.0, text("second"), ptr::null(), 0), LOOM_OK);
            assert!(!loom_view_next_event(view).is_null());
            assert_eq!(loom_view_update(view, 100_000.0, 100_000.0, &mut update), LOOM_OK);
            assert_eq!((*update).next, 100_005.0, "a page's own timeout still holds");
            loom_view_free(view);
        }
    }
}

const TALL: &str = r#"
component Page { ScrollView { Rectangle().frame(width: 40, height: 1200) } }
"#;

#[test]
fn an_arrow_scrolls_as_far_and_as_fast_as_xaml_s() {
    let page = compiled(TALL);
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    let mut update = ptr::null();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_resize(view, 300.0, 600.0, 1.0), LOOM_OK);
        assert_eq!(loom_view_update(view, 100.0, 100.0, &mut update), LOOM_OK, "{}", error());
        let key = LoomKey {
            name: text("down"),
            modifiers: 0,
            field: 0,
            down: true,
            repeats: false,
            sends: false,
            time: 100.0,
        };
        let mut used = LOOM_KEY_UNUSED;
        assert_eq!((loom_view_key(view, &key, &mut used), used), (LOOM_OK, LOOM_KEY_USED));
        assert_eq!(loom_view_update(view, 100.0, 100.0, &mut update), LOOM_OK);
        let event = &*loom_view_next_event(view);
        assert_eq!((event.kind, event.to, event.duration), (LOOM_EVENT_SCROLL, 90.0, 0.25));
        for (at, part) in [(0.25, 0.4375), (0.5, 0.75), (0.75, 0.9375)] {
            assert!((loom_curve_at(&event.curve, at) - part).abs() < 1e-3, "it slows down evenly");
        }
        loom_view_free(view);
    }
}

const PICTURE: &str = r#"
extern image star

component Page {
    VStack {
        Image(.star).id("picture")
        Rectangle().frame(width: 10, height: 10).id("below")
    }
}
"#;

#[repr(C)]
#[derive(Default)]
struct Sizes {
    woken: Cell<u32>,
    height: Cell<f64>,
    asked: Cell<u32>,
}

unsafe extern "C" fn measure(context: *mut c_void, _: *const LoomMeasure, size: *mut LoomPoint) -> bool {
    let sizes = unsafe { &*context.cast::<Sizes>() };
    sizes.asked.set(sizes.asked.get() + 1);
    unsafe { size.write(LoomPoint { x: 20.0, y: sizes.height.get() }) };
    true
}

#[test]
fn an_item_whose_size_changed_is_measured_again_once() {
    let page = compiled(PICTURE);
    let sizes = Sizes { height: Cell::new(30.0), ..Sizes::default() };
    let app =
        LoomApp { context: ptr::from_ref(&sizes).cast_mut().cast(), measure: Some(measure), ..app(&sizes.woken, &[]) };
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        update(view, 1.0);
        let asked = sizes.asked.get();
        let picture = loom_view_find(view, text("picture"));
        let below = loom_view_find(view, text("below"));
        let top = corners(view, 1.0, below)[0].1 - corners(view, 1.0, picture)[0].1;
        assert_eq!(top, 30.0);
        update(view, 1.0);
        assert_eq!(sizes.asked.get(), asked, "nothing changed, nothing is asked");

        sizes.height.set(50.0);
        let woken = sizes.woken.get();
        assert_eq!(loom_view_size_changed(view, picture), LOOM_OK, "{}", error());
        assert_eq!(loom_view_size_changed(view, picture), LOOM_OK);
        assert_eq!(sizes.woken.get(), woken + 1);
        assert_eq!(sizes.asked.get(), asked, "only the next update measures");
        update(view, 1.0);
        assert_eq!(sizes.asked.get(), asked + 1, "two calls, one question");
        let moved = corners(view, 1.0, below)[0].1 - corners(view, 1.0, picture)[0].1;
        assert_eq!(moved, 50.0);

        assert_eq!(loom_view_size_changed(view, 0), LOOM_BAD_CALL);
        assert_eq!(loom_view_size_changed(view, below + 1000), LOOM_OK, "an id that is gone is ignored");
        update(view, 1.0);
        loom_view_free(view);
    }
}

const LONG: &str = r#"
component Page(chats: [int] = []) {
    ScrollView {
        List { for c in chats key c { Image("\(c)") } }
    }
}
"#;

#[repr(C)]
#[derive(Default)]
struct Rows {
    woken: Cell<u32>,
    heights: std::cell::RefCell<Vec<f64>>,
}

unsafe extern "C" fn row_height(context: *mut c_void, what: *const LoomMeasure, size: *mut LoomPoint) -> bool {
    let rows = unsafe { &*context.cast::<Rows>() };
    let row: usize = unsafe { string((*(*what).as_.image).name) }.parse().unwrap();
    unsafe { size.write(LoomPoint { x: 20.0, y: rows.heights.borrow()[row] }) };
    true
}

unsafe extern "C" fn read_rows(_: *mut c_void, _: u64, first: u64, count: u64, answer: *mut LoomAnswer) {
    let rows: Vec<LoomValue> = (first..first + count).map(|r| int(r as i64)).collect();
    let items = LoomValue {
        kind: LOOM_VALUE_ITEMS,
        as_: LoomValueAs { items: LoomValueItems { data: rows.as_ptr(), size: rows.len() } },
    };
    unsafe { loom_answer(answer, &items) };
}

unsafe fn row(update: &LoomUpdate, row: usize) -> Option<(LoomId, f64)> {
    let items = unsafe { core::slice::from_raw_parts(update.items, update.item_count) };
    items
        .iter()
        .find(|i| i.kind == LOOM_ITEM_IMAGE && unsafe { string((*i.as_.image).name) } == row.to_string())
        .map(|i| (i.id, i.frame.y))
}

unsafe fn longest(update: &LoomUpdate) -> f64 {
    let items = unsafe { core::slice::from_raw_parts(update.items, update.item_count) };
    let scroll = items.iter().find(|i| i.kind == LOOM_ITEM_SCROLL).unwrap();
    unsafe { (*scroll.as_.scroll).max }
}

#[test]
fn a_row_whose_size_changed_moves_the_rows_after_it() {
    let page = compiled(LONG);
    let rows = Rows { heights: std::cell::RefCell::new(vec![50.0; 1000]), ..Rows::default() };
    let app = LoomApp {
        context: ptr::from_ref(&rows).cast_mut().cast(),
        measure: Some(row_height),
        read_rows: Some(read_rows),
        ..app(&rows.woken, &[])
    };
    let mut view = ptr::null_mut();
    let chats = LoomValue {
        kind: LOOM_VALUE_LONG_LIST,
        as_: LoomValueAs { long_list: LoomValueLongList { id: 7, size: 1000 } },
    };
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        assert_eq!(loom_view_set(view, 1.0, text("chats"), &chats), LOOM_OK, "{}", error());
        let first = update(view, 1.0);
        let max = longest(first);
        let (top, at) = row(first, 0).unwrap();
        assert_eq!(row(first, 1).unwrap().1 - at, 50.0);
        let (below, _) = row(first, 12).expect("a row below the screen is built");

        rows.heights.borrow_mut()[0] = 80.0;
        rows.heights.borrow_mut()[12] = 90.0;
        assert_eq!(loom_view_size_changed(view, top), LOOM_OK);
        assert_eq!(loom_view_size_changed(view, below), LOOM_OK);
        let grown = update(view, 1.0);
        assert_eq!(row(grown, 1).unwrap().1 - row(grown, 0).unwrap().1, 80.0);
        assert_eq!(row(grown, 13).unwrap().1 - row(grown, 12).unwrap().1, 90.0);
        assert!(longest(grown) > max + 30.0 + 40.0, "and the rows not built yet are guessed taller");
        loom_view_free(view);
    }
}

#[test]
fn an_image_s_content_mode_is_its_fit() {
    let page = compiled(
        r#"
extern image none, fit, aspectFill, resize, center

component Page {
    VStack {
        Image(.none)
        Image(.fit).fit(.contain)
        Image(.aspectFill).fit(.cover)
        Image(.resize).fit(.stretch)
        Image(.center).fit(.center)
    }
}
"#,
    );
    let old_page = old_compiled(
        r#"title "Fits"
VStack {
    Image("none")
    Image("fit").contentMode("fit")
    Image("fill").contentMode("fill")
    Image("aspectFill").contentMode("aspectFill")
    Image("stretch").contentMode("stretch")
    Image("resize").contentMode("resize")
    Image("slice").contentMode("slice(4)")
    Image("center").contentMode("center")
}
"#,
    );
    let modes = [
        ("none", LOOM_FIT_INSIDE),
        ("fit", LOOM_FIT_INSIDE),
        ("fill", LOOM_FIT_FILL),
        ("aspectFill", LOOM_FIT_FILL),
        ("stretch", LOOM_FIT_STRETCH),
        ("resize", LOOM_FIT_STRETCH),
        ("slice", LOOM_FIT_STRETCH),
        ("center", LOOM_FIT_CENTER),
    ];
    let old_names = modes.map(|(name, _)| name);
    for (page, names) in [(page, &["none", "fit", "aspectFill", "resize", "center"][..]), (old_page, &old_names)] {
        let woken = Cell::new(0);
        let mut view = ptr::null_mut();
        unsafe {
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app(&woken, &[]), &mut view), LOOM_OK, "{}", error());
            loom_page_free(page);
            assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
            assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
            let update = update(view, 1.0);
            let items = core::slice::from_raw_parts(update.items, update.item_count);
            let fits: Vec<(String, LoomFit)> = items
                .iter()
                .filter(|i| i.kind == LOOM_ITEM_IMAGE)
                .map(|i| (string((*i.as_.image).name), (*i.as_.image).fit))
                .collect();
            let expected = modes.iter().filter(|(name, _)| names.contains(name));
            let expected: Vec<(String, LoomFit)> = expected.map(|&(name, fit)| (name.to_string(), fit)).collect();
            assert_eq!(fits, expected);
            loom_view_free(view);
        }
    }
}

#[test]
fn an_aspect_takes_the_side_a_view_fills() {
    let page = compiled(
        r#"
extern color accent

component Page {
    VStack {
        Rectangle().fill(.accent).fillWidth().aspect(0.5).id("wide")
        HStack { Rectangle().fill(.accent).fillHeight().aspect(2).id("tall") }.frame(height: 50)
    }
}
"#,
    );
    let woken = Cell::new(0);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app(&woken, &[]), &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 1000.0, 1.0), LOOM_OK);
        let update = update(view, 1.0);
        let size = |name: &str| {
            let (_, item) = item(update, loom_view_find(view, text(name)));
            (item.frame.width, item.frame.height)
        };
        assert_eq!(size("wide"), (200.0, 400.0));
        assert_eq!(size("tall"), (100.0, 50.0));
        loom_view_free(view);
    }
}

#[test]
fn what_the_app_draws_goes_inside_its_padding() {
    let page = compiled(
        r#"
extern image a

component Page {
    state pad = 4
    state wide = 100
    state name = ""
    public func pads() { pad = 10 }
    public func widens() { wide = 150 }

    VStack {
        Image(.a).padding(h: pad, v: 6).frame(width: wide, height: 40).id("image")
        TextField($name, placeholder: "").padding(h: pad, v: 6).frame(width: wide, height: 40).id("field")
        Slider(0.5).padding(h: pad, v: 6).frame(width: wide, height: 40).id("slider")
    }
}
"#,
    );
    let woken = Cell::new(0);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app(&woken, &[]), &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        update(view, 1.0);
        let ids = ["image", "field", "slider"].map(|name| loom_view_find(view, text(name)));
        let check = |update: &LoomUpdate, x: f64, width: f64, what: Option<LoomChangeFlags>| {
            for id in ids {
                let (at, item) = item(update, id);
                let b = match item.kind {
                    LOOM_ITEM_IMAGE => (*item.as_.image).bounds,
                    LOOM_ITEM_FIELD => (*item.as_.field).bounds,
                    _ => (*item.as_.control).bounds,
                };
                assert_eq!((b.x, b.y, b.width, b.height), (x, 6.0, width, 28.0));
                let changes = core::slice::from_raw_parts(update.changes, update.change_count);
                let change =
                    changes.iter().find(|c| c.index == at).map(|c| c.what & (LOOM_CHANGE_FRAME | LOOM_CHANGE_CONTENT));
                assert!(what.is_none() || change == what, "{change:?}");
            }
        };
        check(update(view, 1.5), 4.0, 92.0, None);
        assert_eq!(loom_view_send(view, 2.0, text("widens"), ptr::null(), 0), LOOM_OK);
        check(update(view, 2.0), 4.0, 142.0, Some(LOOM_CHANGE_FRAME));
        assert_eq!(loom_view_send(view, 3.0, text("pads"), ptr::null(), 0), LOOM_OK);
        check(update(view, 3.0), 10.0, 130.0, Some(LOOM_CHANGE_FRAME | LOOM_CHANGE_CONTENT));
        loom_view_free(view);
    }
}

#[test]
fn a_page_hears_which_return_sends() {
    let page = old_compiled(
        r#"title "Sends"
state name = ""
on fieldKey(key, id, send) { emit("heard", send) }
VStack { TextField("", text: $name).id("name") }
"#,
    );
    let woken = Cell::new(0);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app(&woken, &[]), &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        update(view, 1.0);
        let field = loom_view_find(view, text("name"));
        for sends in [true, false] {
            let key =
                LoomKey { name: text("return"), modifiers: 0, field, down: true, repeats: false, sends, time: 2.0 };
            let mut used = LOOM_KEY_UNUSED;
            assert_eq!((loom_view_key(view, &key, &mut used), used), (LOOM_OK, LOOM_KEY_USED));
            let said = &*(*loom_view_next_event(view)).arguments;
            assert_eq!((said.kind, said.as_.boolean), (LOOM_VALUE_BOOL, sends));
        }
        loom_view_free(view);
    }
}

#[derive(Default)]
struct Layouts {
    live: std::cell::RefCell<std::collections::BTreeSet<u64>>,
    stale: Cell<u32>,
}

unsafe extern "C" fn measure_kept(context: *mut c_void, text: *const LoomText, size: *mut LoomTextSize) {
    let layouts = unsafe { &*context.cast::<Layouts>() };
    layouts.live.borrow_mut().insert(unsafe { (*text).layout });
    unsafe { *size = LoomTextSize { width: 20.0, height: 16.0, baseline: 12.0, last_baseline: 12.0, lines: 1 } };
}

unsafe extern "C" fn forget_kept(context: *mut c_void, layout: u64) {
    let layouts = unsafe { &*context.cast::<Layouts>() };
    if !layouts.live.borrow_mut().remove(&layout) {
        layouts.stale.set(layouts.stale.get() + 1);
    }
}

#[test]
fn texts_that_change_or_go_are_forgotten() {
    for leaving in ["", ".transition(.fade)"] {
        forgets(&format!(
            r#"
component Page {{
    state n = 0
    state shown = 10

    VStack {{ for i in range(shown) {{ Text("Row \(i) of \(n)"){leaving} }} }}
}}
"#
        ));
    }
}

#[test]
fn a_text_that_leaves_keeps_its_layout_until_it_has_gone() {
    let page = compiled(
        r#"
component Page {
    state n = 0

    VStack { Text("Row \(n)").textTransition(.push).animation(.easeOut(0.5), for: .all) }
}
"#,
    );
    let layouts = Layouts::default();
    let woken = Cell::new(0);
    let app = LoomApp {
        context: ptr::from_ref(&layouts).cast_mut().cast(),
        measure_text: Some(measure_kept),
        forget_text: Some(forget_kept),
        wake: None,
        fault: None,
        ..app(&woken, &[])
    };
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        update(view, 1.0);
        assert_eq!(layouts.live.borrow().len(), 1);
        assert_eq!(loom_view_set(view, 2.0, text("n"), &int(1)), LOOM_OK);
        update(view, 2.0);
        update(view, 2.2);
        assert_eq!(layouts.live.borrow().len(), 2, "the old text is still leaving");
        update(view, 4.0);
        update(view, 4.1);
        assert_eq!(layouts.live.borrow().len(), 1, "the old text has gone");
        assert_eq!(layouts.stale.get(), 0);
        loom_view_free(view);
    }
}

#[test]
fn views_that_share_texts_keep_their_layouts_apart_and_forget_them_when_freed() {
    let layouts = Layouts::default();
    let woken = Cell::new(0);
    let app = LoomApp {
        context: ptr::from_ref(&layouts).cast_mut().cast(),
        measure_text: Some(measure_kept),
        forget_text: Some(forget_kept),
        wake: None,
        fault: None,
        ..app(&woken, &[])
    };
    let open = || {
        let page = compiled(
            r#"
component Page { VStack { for i in range(3) { Text("Row \(i)") } } }
"#,
        );
        let mut view = ptr::null_mut();
        unsafe {
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
            loom_page_free(page);
            assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
            assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
            update(view, 1.0);
        }
        view
    };
    let first = open();
    let second = open();
    assert_eq!(layouts.live.borrow().len(), 6, "two views never give the same layout");
    unsafe { loom_view_free(first) };
    assert_eq!(layouts.live.borrow().len(), 3, "a freed view forgets its texts");
    unsafe { loom_view_free(second) };
    assert!(layouts.live.borrow().is_empty());
    assert_eq!(layouts.stale.get(), 0);
}

#[test]
fn texts_of_rows_that_scroll_away_are_forgotten() {
    let page = compiled(
        r#"
component Page { ScrollView { List { for i in range(1000) { HStack { Text("Row \(i)") } } } } }
"#,
    );
    let layouts = Layouts::default();
    let woken = Cell::new(0);
    let app = LoomApp {
        context: ptr::from_ref(&layouts).cast_mut().cast(),
        measure_text: Some(measure_kept),
        forget_text: Some(forget_kept),
        wake: None,
        fault: None,
        ..app(&woken, &[])
    };
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        let first = update(view, 1.0);
        let list = core::slice::from_raw_parts(first.items, first.item_count)
            .iter()
            .find(|i| i.kind == LOOM_ITEM_SCROLL)
            .unwrap()
            .id;
        for step in 0..400 {
            let (now, at) = (1.0 + 0.01 * f64::from(step), 40.0 * f64::from(step));
            assert_eq!(loom_view_scrolled(view, now, list, at, at + 200.0), LOOM_OK);
            let shown = update(view, now);
            let texts = core::slice::from_raw_parts(shown.items, shown.item_count)
                .iter()
                .filter(|i| i.kind == LOOM_ITEM_TEXT)
                .count();
            let live = layouts.live.borrow().len();
            assert!(live <= texts, "{live} layouts for {texts} texts after {step} steps");
        }
        assert_eq!(layouts.stale.get(), 0);
        loom_view_free(view);
    }
    assert!(layouts.live.borrow().is_empty());
}

fn forgets(source: &str) {
    let page = compiled(source);
    let layouts = Layouts::default();
    let woken = Cell::new(0);
    let app = LoomApp {
        context: ptr::from_ref(&layouts).cast_mut().cast(),
        measure_text: Some(measure_kept),
        forget_text: Some(forget_kept),
        wake: None,
        fault: None,
        ..app(&woken, &[])
    };
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        update(view, 1.0);
        assert_eq!(layouts.live.borrow().len(), 10);
        for n in 1..5 {
            assert_eq!(loom_view_set(view, 1.0 + f64::from(n), text("n"), &int(i64::from(n))), LOOM_OK);
            update(view, 1.0 + f64::from(n));
            assert_eq!(layouts.live.borrow().len(), 10, "after {n} changes");
        }
        assert_eq!(loom_view_set(view, 6.0, text("shown"), &int(3)), LOOM_OK);
        update(view, 6.0);
        update(view, 8.0);
        assert_eq!(layouts.live.borrow().len(), 3, "texts that went are forgotten");
        assert_eq!(layouts.stale.get(), 0, "only measured layouts are forgotten");
        loom_view_free(view);
    }
}

const JUMP: &str = r#"
component Page {
    public func down() { scroll.to("page", offset: 300, animated: false) }

    ScrollView {
        VStack { for i in range(20) { Rectangle().frame(width: 40, height: 60) } }
    }.id("page")
}
"#;

#[test]
fn a_handler_that_only_scrolls_wakes_the_app_and_scrolls() {
    let page = compiled(JUMP);
    let woken = Cell::new(0);
    let app = app(&woken, &[]);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_resize(view, 200.0, 200.0, 1.0), LOOM_OK);
        update(view, 1.0);
        while !loom_view_next_event(view).is_null() {}
        woken.set(0);
        assert_eq!(loom_view_send(view, 1.0, text("down"), ptr::null(), 0), LOOM_OK);
        assert_eq!(woken.get(), 1);
        while !loom_view_next_event(view).is_null() {}
        update(view, 1.1);
        let event = loom_view_next_event(view);
        assert!(!event.is_null());
        assert_eq!((*event).kind, LOOM_EVENT_SCROLL);
        assert_eq!((*event).to, 300.0);
        loom_view_free(view);
    }
}

const RELOADED: &str = r#"
extern library app {
    source feed(topic: string) -> int
    async func fetch(id: int) -> int
}

component Page {
    event got(value: int)
    event ticked()
    state n = 0
    state word = "a"
    state left = 1
    state timer: Timer? = nil
    state feed = 0 from app.feed("news")
    public func wait() { let v = await app.fetch(n); emit got(v) }
    public func tick() { timer = every(1) { emit ticked() } }

    VStack {
        Text("\(n) \(word) \(left) \(timer == nil)").id("text")
        Text("more")
    }
}
"#;

const EDITED: &str = r#"
extern library app {
    source feed(topic: string) -> int
    action ping(n: int)
}

component Page {
    state added = 5
    state left = 2
    state timer: Timer? = nil
    state word = 3
    state n = 1
    state feed = 0 from app.feed("sport")
    public func again() { app.ping(added) }

    VStack { Text("\(n) \(word) \(left) \(timer == nil) \(added)").id("text") }
}
"#;

struct Reloads {
    feeds: Feeds,
    layouts: Layouts,
}

unsafe extern "C" fn reload_subscribe(
    context: *mut c_void,
    subscription: u64,
    _: u32,
    arguments: *const LoomValue,
    count: usize,
    _: *mut LoomAnswer,
) {
    let feeds = unsafe { &(*context.cast::<Reloads>()).feeds };
    let topic = unsafe { string(core::slice::from_raw_parts(arguments, count)[0].as_.string) };
    feeds.log.borrow_mut().push(format!("subscribe {subscription} {topic}"));
}

unsafe extern "C" fn reload_unsubscribe(context: *mut c_void, subscription: u64) {
    let feeds = unsafe { &(*context.cast::<Reloads>()).feeds };
    feeds.log.borrow_mut().push(format!("unsubscribe {subscription}"));
}

unsafe extern "C" fn reload_measure(context: *mut c_void, text: *const LoomText, size: *mut LoomTextSize) {
    let layouts = unsafe { &raw const (*context.cast::<Reloads>()).layouts };
    unsafe { measure_kept(layouts.cast_mut().cast(), text, size) };
}

unsafe extern "C" fn reload_forget(context: *mut c_void, layout: u64) {
    let layouts = unsafe { &raw const (*context.cast::<Reloads>()).layouts };
    unsafe { forget_kept(layouts.cast_mut().cast(), layout) };
}

unsafe fn shown_text(update: &LoomUpdate, id: LoomId) -> String {
    let text = unsafe { &*item(update, id).1.as_.text };
    let runs = unsafe { core::slice::from_raw_parts(text.runs, text.run_count) };
    runs.iter().map(|r| unsafe { string(r.text) }).collect()
}

#[test]
fn a_reloaded_view_goes_on_where_it_was() {
    let context = Reloads { feeds: Feeds::default(), layouts: Layouts::default() };
    let functions = [text("app.feed"), text("app.ping"), text("app.fetch")];
    let woken = Cell::new(0);
    let app = LoomApp {
        context: ptr::from_ref(&context).cast_mut().cast(),
        subscribe: Some(reload_subscribe),
        unsubscribe: Some(reload_unsubscribe),
        measure_text: Some(reload_measure),
        forget_text: Some(reload_forget),
        wake: None,
        fault: None,
        ..app(&woken, &functions)
    };
    let mut view = ptr::null_mut();
    unsafe {
        let page = compiled(RELOADED);
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &LoomTheme { screen_reader: true, ..theme(false) }), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        let first = update(view, 10.0);
        let old = loom_view_find(view, text("text"));
        assert_eq!(shown_text(first, old), "0 a 1 true");
        let roots: Vec<u64> = core::slice::from_raw_parts(first.items, first.item_count)
            .iter()
            .filter(|i| i.parent == LOOM_NO_INDEX)
            .map(|i| i.id)
            .collect();
        let spoken = first.spoken_count;
        assert!(spoken > 0);
        let last = core::slice::from_raw_parts(first.items, first.item_count).iter().map(|i| i.id).max().unwrap();

        assert_eq!(loom_view_set(view, 10.0, text("n"), &int(7)), LOOM_OK);
        let b = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text("b") } };
        assert_eq!(loom_view_set(view, 10.0, text("word"), &b), LOOM_OK);
        assert_eq!(loom_view_send(view, 10.0, text("tick"), ptr::null(), 0), LOOM_OK);
        assert_eq!(loom_view_send(view, 10.0, text("wait"), ptr::null(), 0), LOOM_OK);
        let waited = *loom_view_next_event(view);
        assert_eq!((waited.kind, waited.function), (LOOM_EVENT_CALL, 2));

        let page = compiled(EDITED);
        assert_eq!(loom_view_reload(view, page), LOOM_OK, "{}", error());
        loom_page_free(page);
        let cancel = *loom_view_next_event(view);
        assert_eq!((cancel.kind, cancel.function, cancel.call), (LOOM_EVENT_CANCEL, 2, waited.call));
        assert!(loom_view_next_event(view).is_null());

        let after = update(view, 10.5);
        let new = loom_view_find(view, text("text"));
        assert!(new > last, "ids are never used again");
        assert_eq!(shown_text(after, new), "7 3 2 true 5");
        assert_eq!(core::slice::from_raw_parts(after.removed, after.removed_count), roots);
        assert_eq!(after.change_count, after.item_count);
        for change in core::slice::from_raw_parts(after.changes, after.change_count) {
            assert_eq!(change.what, LOOM_CHANGE_ADDED);
        }
        assert_eq!(after.spoken_removed_count, spoken);
        assert_eq!(after.next, f64::INFINITY, "the timer has stopped");
        assert_eq!(*context.feeds.log.borrow(), ["subscribe 1 news", "unsubscribe 1", "subscribe 2 sport"]);
        assert_eq!(context.layouts.live.borrow().len(), 1, "the old texts are forgotten");
        assert_eq!(context.layouts.stale.get(), 0);
        let again = update(view, 11.0);
        assert_eq!((again.removed_count, again.spoken_removed_count, again.change_count), (0, 0, 0));
        let root = (*again.items).id;

        assert_eq!(loom_view_answer(view, 11.0, waited.call, &int(1), false), LOOM_OK, "a late answer is dropped");
        assert_eq!(loom_view_send(view, 11.0, text("again"), ptr::null(), 0), LOOM_OK);
        let page = compiled(RELOADED);
        assert_eq!(loom_view_reload(view, page), LOOM_OK, "{}", error());
        assert_eq!(loom_view_reload(view, page), LOOM_OK, "{}", error());
        loom_page_free(page);
        let ping = *loom_view_next_event(view);
        assert_eq!((ping.kind, ping.function), (LOOM_EVENT_CALL, 1), "an unread event is kept");
        assert!(loom_view_next_event(view).is_null());
        let twice = update(view, 12.0);
        assert_eq!(*core::slice::from_raw_parts(twice.removed, twice.removed_count), [root]);
        assert_eq!(shown_text(twice, loom_view_find(view, text("text"))), "7 a 1 true");
        assert_eq!(loom_view_send(view, 12.0, text("wait"), ptr::null(), 0), LOOM_OK);
        assert_ne!((*loom_view_next_event(view)).call, waited.call);
        loom_view_free(view);
        assert!(context.layouts.live.borrow().is_empty());
    }
}

#[test]
fn a_page_that_can_not_load_leaves_the_view_as_it_was() {
    let woken = Cell::new(0);
    let functions = [text("app.ping")];
    let app = app(&woken, &functions);
    let mut view = ptr::null_mut();
    unsafe {
        let page = compiled(PAGE);
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_send(view, 0.0, text("add"), &int(5), 1), LOOM_OK);
        while !loom_view_next_event(view).is_null() {}
        let other = compiled(FETCH);
        assert_eq!(loom_view_reload(view, other), LOOM_BAD_PAGE);
        assert_eq!(error(), "the page uses app.fetch, which the app doesn't have");
        assert_eq!(loom_view_reload(view, ptr::null_mut()), LOOM_BAD_CALL);
        loom_page_free(other);
        assert_eq!(loom_view_send(view, 0.0, text("add"), &int(1), 1), LOOM_OK);
        assert_eq!((*(*loom_view_next_event(view)).arguments).as_.integer, 6);

        update(view, 1.0);
        woken.set(0);
        let page = compiled(PAGE);
        assert_eq!(loom_view_reload(view, page), LOOM_OK, "{}", error());
        assert_eq!(woken.get(), 1);
        assert_eq!(loom_view_set(view, 1.0, text("count"), &int(2)), LOOM_OK);
        assert_eq!(woken.get(), 1, "an update is already due");
        loom_page_free(page);
        loom_view_free(view);
    }
}

const WATCHED: &str = r#"
extern library app { action ping(n: int) }

component Page {
    event added(count: int)
    event did()
    state on = true
    state count = 0
    state word = "a"
    state list = [1, 2]
    state own = 0
    public func add() { count = count + 1; count = count + 1; emit added(count); count = count + 1 }
    public func both() { on = !on; own = own + 1; word = "\(word)b"; emit did() }
    public func push() { list.append(3) }
    public func ask() { word = "asked"; app.ping(1) }

    Text("\(count) \(on) \(word) \(own)")
}
"#;

#[test]
fn the_app_hears_of_the_states_it_watches() {
    let woken = Cell::new(0);
    let functions = [text("app.ping")];
    let app = app(&woken, &functions);
    let mut view = ptr::null_mut();
    unsafe {
        let page = compiled(WATCHED);
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        let events = || {
            let mut out = Vec::new();
            loop {
                let event = loom_view_next_event(view);
                let Some(event) = event.as_ref() else { return out };
                let mut said = format!("{} {}", event.kind, string(event.name));
                for value in core::slice::from_raw_parts(event.arguments, event.argument_count) {
                    said += &match value.kind {
                        LOOM_VALUE_BOOL => format!(" {}", value.as_.boolean),
                        LOOM_VALUE_INT => format!(" {}", value.as_.integer),
                        LOOM_VALUE_STRING => format!(" {}", string(value.as_.string)),
                        LOOM_VALUE_ITEMS => format!(" list of {}", value.as_.items.size),
                        kind => panic!("{kind}"),
                    };
                }
                out.push(said);
            }
        };
        let send = |name: &str| assert_eq!(loom_view_send(view, 0.0, text(name), ptr::null(), 0), LOOM_OK);

        send("add");
        assert_eq!(events(), ["1 added 2"]);

        let names = ["word", "count", "on", "list", "nothing"].map(text);
        assert_eq!(loom_view_watch(view, names.as_ptr(), names.len()), LOOM_OK, "{}", error());
        assert_eq!(events(), [""; 0]);
        send("add");
        assert_eq!(events(), ["6 count 5", "1 added 5", "6 count 6"]);
        send("both");
        assert_eq!(events(), ["6 on false", "6 word ab", "1 did"]);
        send("push");
        send("push");
        assert_eq!(events(), ["6 list list of 4"]);
        send("ask");
        assert_eq!(events(), ["6 word asked", "0  1"]);

        assert_eq!(loom_view_set(view, 0.0, text("count"), &int(9)), LOOM_OK);
        assert_eq!(events(), [""; 0], "the app did it");
        send("push");
        let two = [int(1), int(2)];
        let items = LoomValueItems { data: two.as_ptr(), size: 2 };
        let list = LoomValue { kind: LOOM_VALUE_ITEMS, as_: LoomValueAs { items } };
        assert_eq!(loom_view_set(view, 0.0, text("list"), &list), LOOM_OK);
        assert_eq!(events(), [""; 0], "the app's value is the last one");

        send("add");
        assert_eq!(loom_view_reload(view, page), LOOM_OK, "{}", error());
        assert_eq!(events(), ["6 count 11", "1 added 11", "6 count 12"], "unread changes are kept");
        send("both");
        assert_eq!(events(), ["6 on true", "6 word askedb", "1 did"], "it goes on watching");

        assert_eq!(loom_view_watch(view, ptr::null(), 0), LOOM_OK);
        send("add");
        assert_eq!(events(), ["1 added 14"]);
        loom_page_free(page);
        loom_view_free(view);
    }
}

const RENAMED: &str = r#"
component Page {
    event x()
    state n = 0
    public func grow() { n += 2 }

    VStack {
        Button {
            Text("A")
            Text("B")
            if n > 0 { Rectangle().frame(width: 4, height: 4) }
            Text("C")
        }.onTap { emit x() }
    }
}
"#;

unsafe fn values(update: &LoomUpdate) -> Vec<String> {
    unsafe {
        core::slice::from_raw_parts(update.spoken, update.spoken_count).iter().map(|s| string(s.value_text)).collect()
    }
}

#[test]
fn spoken_strings_outlive_an_entry_rebuilt_the_same() {
    let woken = Cell::new(0);
    let functions: [LoomString; 0] = [];
    let app = app(&woken, &functions);
    let mut view = ptr::null_mut();
    unsafe {
        let page = compiled(RENAMED);
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &LoomTheme { screen_reader: true, ..theme(false) }), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        let before = values(update(view, 1.0));
        assert!(before.iter().any(|v| v == "B, C"), "{before:?}");
        assert_eq!(loom_view_send(view, 1.0, text("grow"), ptr::null(), 0), LOOM_OK);
        update(view, 2.0);
        let after = update(view, 3.0);
        let churn: Vec<Rc<str>> = (0..5000).map(|_| Rc::from("zzzz")).collect();
        assert_eq!(values(after), before);
        drop(churn);
        loom_view_free(view);
    }
}

const PROFILE: &str = r#"
component Page(user: string, title: string, photo: string) {
    event added(n: int, user: string)
    state n = 0
    public func add(by: int) { n += by; emit added(n, user) }

    Text("\(user) \(n)")
}
"#;

fn loaded(source: &str) -> *mut LoomPage {
    let options = loom_compiler::next::Options { component: Some("Page"), ..Default::default() };
    let document = loom_compiler::next::compile(source, &options).unwrap_or_else(|e| panic!("{e}")).document;
    let bytes = loom_page::file::write(&document);
    let mut page = ptr::null_mut();
    assert_eq!(
        unsafe { loom_page_load(bytes.as_ptr().cast(), bytes.len(), text(""), &mut page) },
        LOOM_OK,
        "{}",
        error()
    );
    page
}

#[test]
fn a_page_without_the_states_it_needs_names_them() {
    let woken = Cell::new(0);
    let functions: [LoomString; 0] = [];
    let app = app(&woken, &functions);
    let mut view = ptr::null_mut();
    let name = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text("Anna") } };
    unsafe {
        let page = loaded(PROFILE);
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
        assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
        assert_eq!(loom_view_send(view, 0.0, text("add"), &int(5), 1), LOOM_OK);
        let refused = |now: f64, what: &str| {
            let mut made = ptr::dangling();
            assert_eq!(loom_view_update(view, now, 0.0, &mut made), LOOM_NOT_READY);
            assert_eq!(error(), what);
            assert!(made.is_null());
            assert!(loom_view_next_event(view).is_null());
        };
        refused(1.0, "the page needs a value for `user`, `title` and `photo`");
        refused(1.5, "the page needs a value for `user`, `title` and `photo`");

        woken.set(0);
        assert_eq!(loom_view_resize(view, 300.0, 400.0, 1.0), LOOM_OK);
        assert_eq!(loom_view_send(view, 1.5, text("add"), &int(2), 1), LOOM_OK);
        assert_eq!(woken.get(), 0, "neither gives the page what it needs");
        assert_eq!(loom_view_set(view, 1.5, text("title"), &name), LOOM_OK);
        assert_eq!(woken.get(), 1);
        assert_eq!(loom_view_set(view, 1.5, text("n"), &int(100)), LOOM_OK);
        assert_eq!(woken.get(), 1, "an update is already due");
        refused(2.0, "the page needs a value for `user` and `photo`");
        assert_eq!(loom_view_set(view, 2.0, text("photo"), &text_value("")), LOOM_OK);
        assert_eq!(woken.get(), 2, "an empty value is one too");
        refused(3.0, "the page needs a value for `user`");
        assert_eq!(loom_view_set(view, 3.0, text("user"), &name), LOOM_OK);
        assert_eq!(woken.get(), 3);

        update(view, 4.0);
        let next = || {
            let arguments = (*loom_view_next_event(view)).arguments;
            ((*arguments).as_.integer, string((*arguments.add(1)).as_.string))
        };
        assert_eq!([next(), next()], [(105, "Anna".into()), (107, "Anna".into())]);
        assert!(loom_view_next_event(view).is_null());

        let more = loaded(
            &PROFILE.replace("title: string, photo: string", r#"title: string = "", photo: string = "", badge: int"#),
        );
        woken.set(0);
        assert_eq!(loom_view_reload(view, more), LOOM_OK, "{}", error());
        loom_page_free(more);
        assert_eq!(woken.get(), 1);
        refused(5.0, "the page needs a value for `badge`");
        assert_eq!(loom_view_set(view, 5.0, text("badge"), &int(0)), LOOM_OK);
        assert_eq!(woken.get(), 2);
        update(view, 6.0);
        loom_view_free(view);
    }
}

fn text_value(s: &str) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text(s) } }
}

const ITS_OWN: &str = r#"// converted
extern func price(id: int) -> int
extern action copy(id: int)
extern async func fetch(id: int) -> int
extern source status(id: int) -> int

component Page {
    state now = 0 from status(4)
    public func हिन्दी() { copy(5); let got = await fetch(6) }

    Text("\(price(4)) \(now)")
}
"#;

#[test]
fn a_page_in_any_folder_reaches_the_functions_that_it_declares_itself() {
    let long = format!("{}/Page.loom", ["a folder with a long name"; 100].join("/"));
    for path in
        ["Page.loom", "Pages/extern-func.loom", "Meine Seiten/Über uns (2).loom", "页面/हिन्दी.loom", "Page", &long]
    {
        let id = format!("C:/apps/shop/{path}");
        let options = loom_compiler::next::Options {
            component: Some("Page"),
            id: Some(&id),
            root: Some("C:/apps/shop"),
            ..Default::default()
        };
        let document = loom_compiler::next::compile(ITS_OWN, &options).unwrap_or_else(|e| panic!("{e}")).document;
        let bytes = loom_page::file::write(&document);
        let names = ["price", "copy", "fetch", "status"].map(|name| format!("{path}.{name}"));
        let functions = names.each_ref().map(|name| text(name));
        let words = Words::default();
        let app = LoomApp {
            context: ptr::from_ref(&words).cast_mut().cast(),
            call: Some(lookup),
            ..app(&words.woken, &functions)
        };
        let (mut page, mut view) = (ptr::null_mut(), ptr::null_mut());
        unsafe {
            let loaded = loom_page_load(bytes.as_ptr().cast(), bytes.len(), text(""), &mut page);
            assert_eq!(loaded, LOOM_OK, "{path}: {}", error());
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{path}: {}", error());
            loom_page_free(page);
            assert_eq!(loom_view_theme(view, &theme(false)), LOOM_OK);
            assert_eq!(loom_view_resize(view, 200.0, 400.0, 1.0), LOOM_OK);
            update(view, 1.0);
            assert_eq!(words.calls.get(), 1, "{path}");
            assert_eq!(loom_view_send(view, 1.0, text("हिन्दी"), ptr::null(), 0), LOOM_OK);
            for (function, id) in [(1, 5), (2, 6)] {
                let call = &*loom_view_next_event(view);
                assert_eq!((call.kind, call.function), (LOOM_EVENT_CALL, function), "{path}");
                assert_eq!((*call.arguments).as_.integer, id, "{path}");
            }
            loom_view_free(view);
        }
    }
}
