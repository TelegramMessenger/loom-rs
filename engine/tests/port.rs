#![cfg(feature = "compiler")]

use core::ffi::c_void;
use core::ptr;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use loom_engine::ffi::*;
use loom_engine::*;

mod older;

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.with(|n| n.set(n.get() + 1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { ptr::write_bytes(ptr, 0xdd, layout.size()) };
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn allocations() -> usize {
    ALLOCATIONS.with(Cell::get)
}

type Measuring = Rc<dyn Fn(LoomPort) -> f64>;

#[derive(Default)]
struct App {
    woken: RefCell<Vec<LoomRoot>>,
    asked: RefCell<Vec<String>>,
    subscribed: RefCell<Vec<(LoomPort, u64)>>,
    ended: RefCell<Vec<u64>>,
    texts: RefCell<Vec<u64>>,
    context: Cell<*mut LoomContext>,
    inside: RefCell<Vec<LoomStatus>>,
    given: Cell<*const LoomEvent>,
    faults: RefCell<Vec<String>>,
    measuring: RefCell<Option<Measuring>>,
    spoken: RefCell<Vec<String>>,
    worded: RefCell<Vec<(f64, String)>>,
    corners: RefCell<Vec<(LoomPort, LoomPoint)>>,
    located: RefCell<Vec<LoomPort>>,
    fails: Cell<bool>,
}

fn text(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

fn string(s: LoomString) -> String {
    if s.size == 0 {
        return String::new();
    }
    String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(s.data.cast(), s.size) }).into_owned()
}

fn error() -> String {
    string(loom_error())
}

fn int(i: i64) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_INT, as_: LoomValueAs { integer: i } }
}

unsafe fn app<'a>(context: *mut c_void) -> &'a App {
    unsafe { &*context.cast::<App>() }
}

unsafe extern "C" fn wake(context: *mut c_void, root: LoomRoot) {
    unsafe { app(context) }.woken.borrow_mut().push(root);
}

unsafe extern "C" fn lookup(
    context: *mut c_void,
    caller: *const LoomCaller,
    _: u32,
    arguments: *const LoomValue,
    _: usize,
    answer: *mut LoomAnswer,
) {
    let app = unsafe { app(context) };
    let caller = unsafe { &*caller };
    app.asked.borrow_mut().push(format!("{} {} {}", caller.root, caller.port, caller.tag));
    let inside = app.context.get();
    if !inside.is_null() {
        let mut update = ptr::null();
        let mut inner = app.inside.borrow_mut();
        unsafe {
            inner.push(loom_root_update(inside, caller.root, 1.0, 1.0, &mut update));
            inner.push(loom_port_resize(inside, caller.port, 1.0, 1.0));
            inner.push(loom_port_free(inside, caller.port));
            inner.push(loom_context_free(inside));
            assert!(loom_context_next_event(inside).is_null());
            loom_event_free(inside, app.given.take());
        }
    }
    unsafe { loom_answer(answer, &int((*arguments).as_.integer * 10)) };
    if app.fails.get() {
        unsafe { loom_answer_failed(answer, text("no database")) };
    }
}

unsafe extern "C" fn subscribe(
    context: *mut c_void,
    caller: *const LoomCaller,
    subscription: u64,
    _: u32,
    _: *const LoomValue,
    _: usize,
    answer: *mut LoomAnswer,
) {
    unsafe {
        app(context).subscribed.borrow_mut().push(((*caller).port, subscription));
        loom_answer(answer, &int(0));
        if app(context).fails.get() {
            loom_answer_failed(answer, text("no feed"));
        }
    }
}

unsafe extern "C" fn unsubscribe(context: *mut c_void, subscription: u64) {
    unsafe { app(context) }.ended.borrow_mut().push(subscription);
}

unsafe extern "C" fn measure_text(context: *mut c_void, text: *const LoomText, size: *mut LoomTextSize) {
    let text = unsafe { &*text };
    let app = unsafe { app(context) };
    app.worded.borrow_mut().push((text.text_scale, string(text.language)));
    let mut texts = app.texts.borrow_mut();
    if !texts.contains(&text.layout) {
        texts.push(text.layout);
    }
    let length = unsafe { (*text.runs).text.size } as f64 * text.text_scale;
    let measured = LoomTextSize {
        width: length * 10.0,
        height: 20.0,
        baseline: 15.0,
        last_baseline: 15.0,
        lines: 1,
        line_end: length * 10.0,
    };
    unsafe { *size = measured };
}

unsafe extern "C" fn measure(
    context: *mut c_void,
    caller: *const LoomCaller,
    what: *const LoomMeasure,
    size: *mut LoomTextSize,
) -> bool {
    let worded = unsafe {
        let LoomMeasure { kind, as_, .. } = *what;
        match kind {
            LOOM_ITEM_CONTROL => Some(((*as_.control).text_scale, string((*as_.control).language))),
            LOOM_ITEM_FIELD => Some(((*as_.field).text_scale, string((*as_.field).language))),
            LOOM_ITEM_CONTENT => Some(((*as_.content).text_scale, string((*as_.content).language))),
            _ => None,
        }
    };
    unsafe { app(context) }.worded.borrow_mut().extend(worded);
    let measuring = unsafe { app(context) }.measuring.borrow().clone();
    let Some(measuring) = measuring else { return false };
    unsafe { *size = LoomTextSize { width: 50.0, height: measuring((*caller).port), ..*size } };
    true
}

unsafe extern "C" fn answer_string(
    context: *mut c_void,
    language: LoomString,
    key: LoomString,
    _: *const LoomValue,
    _: usize,
    answer: *mut LoomAnswer,
) {
    let said = format!("{}:{}", string(language), string(key));
    let value = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text(&said) } };
    unsafe { loom_answer(answer, &value) };
    unsafe { app(context) }.spoken.borrow_mut().push(said);
}

unsafe extern "C" fn answer_format(
    context: *mut c_void,
    language: LoomString,
    format: LoomFormat,
    _: *const LoomValue,
    _: usize,
    answer: *mut LoomAnswer,
) {
    if format == LOOM_FORMAT_UTC_OFFSET {
        return;
    }
    let said = format!("{}:#{format}", string(language));
    let value = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text(&said) } };
    unsafe { loom_answer(answer, &value) };
    unsafe { app(context) }.spoken.borrow_mut().push(said);
}

unsafe extern "C" fn forget_text(context: *mut c_void, layout: u64) {
    unsafe { app(context) }.texts.borrow_mut().retain(|&l| l != layout);
}

unsafe extern "C" fn port_at(context: *mut c_void, _: LoomRoot, port: LoomPort, at: *mut LoomPoint) -> bool {
    let app = unsafe { app(context) };
    app.located.borrow_mut().push(port);
    let corner = app.corners.borrow().iter().find(|c| c.0 == port).map(|c| c.1);
    corner.is_some_and(|corner| {
        unsafe { *at = corner };
        true
    })
}

unsafe extern "C" fn fault(context: *mut c_void, fault: *const LoomFault) {
    let f = unsafe { &*fault };
    let (page, file) = (string(f.page), string(f.at.file));
    let said = format!("{} {} {page} {} {} {file}:{} {}", f.port, f.tag, f.kind, f.stops, f.at.line, string(f.details));
    unsafe { app(context) }.faults.borrow_mut().push(said);
}

fn callbacks(app: &App, functions: &[LoomString]) -> LoomApp {
    LoomApp {
        context: ptr::from_ref(app).cast_mut().cast(),
        measure_text: Some(measure_text),
        text_at: None,
        forget_text: Some(forget_text),
        measure: Some(measure),
        call: Some(lookup),
        subscribe: Some(subscribe),
        unsubscribe: Some(unsubscribe),
        read_rows: None,
        row_with_key: None,
        string: Some(answer_string),
        format: Some(answer_format),
        port_at: Some(port_at),
        fault: Some(fault),
        wake: Some(wake),
        functions: functions.as_ptr(),
        function_count: functions.len(),
    }
}

fn compiled(source: &str, name: &str) -> *mut LoomPage {
    compiled_as_it_is(&format!("// converted\n{source}"), name)
}

fn compiled_as_it_is(source: &str, name: &str) -> *mut LoomPage {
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
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { loom_page_compile(&compile, &mut page) }, LOOM_OK, "{}", error());
    page
}

fn color(name: &str, color: LoomColor) -> LoomNamedColor {
    LoomNamedColor { name: text(name), color, gradient: ptr::null(), material: text("") }
}

fn environment(colors: &[LoomNamedColor], parts: LoomEnvironmentParts) -> LoomEnvironment {
    LoomEnvironment {
        colors: colors.as_ptr(),
        color_count: colors.len(),
        fonts: ptr::null(),
        font_count: 0,
        values: ptr::null(),
        value_count: 0,
        parts,
        dark: true,
        high_contrast: false,
        right_to_left: true,
        reduced_motion: true,
        power_saving: false,
        text_scale: 1.0,
        language: text(""),
        assets: 0,
    }
}

const SETTINGS: LoomRootSettings = LoomRootSettings {
    scale: 1.0,
    halves_up: false,
    hold_time: 0.0,
    drag_distance: 0.0,
    hover_keeps_press: false,
    hover_includes_parents: false,
    screen_reader: false,
    active: true,
    largest: LoomPoint { x: 0.0, y: 0.0 },
};

struct Window<'a> {
    app: &'a App,
    context: *mut LoomContext,
    root: LoomRoot,
}

struct Seen {
    frame: *const LoomFrame,
    changed: Vec<LoomPortUpdate>,
    next: f64,
}

impl Seen {
    fn ports(&self) -> &[LoomPortFrame] {
        unsafe {
            let frame = &*self.frame;
            if frame.port_count == 0 { &[] } else { core::slice::from_raw_parts(frame.ports, frame.port_count) }
        }
    }

    fn port(&self, port: LoomPort) -> &LoomPortFrame {
        self.ports().iter().find(|p| p.port == port).unwrap()
    }

    fn items(&self, port: LoomPort) -> Vec<&LoomItem> {
        places(self.port(port)).iter().map(|p| unsafe { &*p.item }).collect()
    }

    fn words(&self, port: LoomPort) -> Vec<String> {
        let texts = self.items(port).into_iter().filter(|i| i.kind == LOOM_ITEM_TEXT);
        texts.map(|i| string(unsafe { (*(*i.as_.text).runs).text })).collect()
    }

    fn changed(&self) -> Vec<LoomPort> {
        self.changed.iter().map(|c| c.port).collect()
    }

    fn free(self) {
        unsafe { loom_frame_free(self.frame) };
    }
}

fn places(port: &LoomPortFrame) -> &[LoomPlace] {
    if port.place_count == 0 { &[] } else { unsafe { core::slice::from_raw_parts(port.places, port.place_count) } }
}

impl<'a> Window<'a> {
    fn open(app: &'a App) -> Window<'a> {
        let functions = [text("app.ping"), text("app.feed"), text("app.fetch"), text("app.lookup")];
        let mut context = ptr::null_mut();
        let colors = [color("text", 0xff00_0000), color("card", 0xffee_eeee)];
        unsafe {
            assert_eq!(loom_context_create(LOOM_INTERFACE, &callbacks(app, &functions), &mut context), LOOM_OK);
            assert_eq!(loom_context_environment(context, &environment(&colors, 0)), LOOM_OK, "{}", error());
        }
        let mut window = Window { app, context, root: 0 };
        window.root = window.new_root();
        window
    }

    fn new_root(&self) -> LoomRoot {
        let mut root = 0;
        assert_eq!(unsafe { loom_root_create(self.context, &SETTINGS, &mut root) }, LOOM_OK, "{}", error());
        root
    }

    fn port_in(&self, root: LoomRoot, page: *const LoomPage, tag: u64) -> LoomPort {
        let mut port = 0;
        unsafe {
            assert_eq!(loom_port_create(self.context, root, page, tag, &mut port), LOOM_OK, "{}", error());
            assert_eq!(loom_port_resize(self.context, port, 200.0, 100.0), LOOM_OK, "{}", error());
        }
        port
    }

    fn port(&self, source: &str, tag: u64) -> LoomPort {
        let page = compiled(source, "");
        let port = self.port_in(self.root, page, tag);
        unsafe { loom_page_free(page) };
        port
    }

    fn update_of(&self, root: LoomRoot, now: f64) -> Seen {
        let mut update = ptr::null();
        let status = unsafe { loom_root_update(self.context, root, now, now, &mut update) };
        assert_eq!(status, LOOM_OK, "{}", error());
        let update = unsafe { &*update };
        let changed = (0..update.port_count).map(|k| unsafe { *update.ports.add(k) }).collect();
        Seen { frame: update.frame, changed, next: update.next }
    }

    fn update(&self, now: f64) -> Seen {
        self.update_of(self.root, now)
    }

    fn measure(&self, port: LoomPort, now: f64) -> (f64, f64) {
        let mut size = LoomPoint { x: -1.0, y: -1.0 };
        let status = unsafe { loom_port_measure(self.context, port, now, now, &mut size) };
        assert_eq!(status, LOOM_OK, "{}", error());
        (size.x, size.y)
    }

    fn resize(&self, port: LoomPort, width: f64, height: f64) {
        assert_eq!(unsafe { loom_port_resize(self.context, port, width, height) }, LOOM_OK, "{}", error());
    }

    fn send(&self, port: LoomPort, now: f64, name: &str) {
        let status = unsafe { loom_port_send(self.context, port, now, text(name), ptr::null(), 0) };
        assert_eq!(status, LOOM_OK, "{}", error());
    }

    fn set(&self, port: LoomPort, now: f64, name: &str, value: i64) {
        let status = unsafe { loom_port_set(self.context, port, now, text(name), &int(value)) };
        assert_eq!(status, LOOM_OK, "{}", error());
    }

    fn given(&self, port: LoomPort, names: &[&str]) -> LoomPort {
        names.iter().for_each(|name| self.set(port, 0.0, name, 0));
        port
    }

    fn event(&self) -> Option<&'a LoomEvent> {
        unsafe { loom_context_next_event(self.context).as_ref() }
    }

    fn events(&self) -> Vec<String> {
        let mut events = Vec::new();
        while let Some(e) = self.event() {
            let argument = if e.argument_count > 0 { unsafe { (*e.arguments).as_.integer } } else { 0 };
            events.push(format!("{} {} {} {argument}", e.port, e.tag, string(e.name)));
            unsafe { loom_event_free(self.context, e) };
        }
        events
    }

    fn woken(&self) -> Vec<LoomRoot> {
        self.app.woken.take()
    }

    fn measuring(&self, measuring: impl Fn(LoomPort) -> f64 + 'static) {
        self.app.measuring.replace(Some(Rc::new(measuring)));
    }

    fn close(self) {
        assert_eq!(unsafe { loom_context_free(self.context) }, LOOM_OK, "{}", error());
        assert!(self.app.texts.borrow().is_empty(), "every text is forgotten");
        let (subscribed, ended) = (self.app.subscribed.borrow(), self.app.ended.borrow());
        assert_eq!(subscribed.len(), ended.len(), "every subscription ends");
    }
}

const COUNTS: &str = r#"
extern color card
extern library app { action ping(n: int) }

component Page {
    event grown(n: int)
    state n = 1
    public func grow() { n += 1; emit grown(n) }
    public func look() { app.ping(n) }

    VStack(alignment: .center) {
        Text("n \(n)").id("n")
        Rectangle().background(.card).frame(width: 30, height: 10).id("card")
    }.justify(.center)
}
"#;

#[test]
fn a_frame_has_every_port_with_its_size_and_its_items() {
    let app = App::default();
    let window = Window::open(&app);
    let first = window.port(COUNTS, 7);
    let second = window.port(COUNTS, 8);
    assert_eq!(window.woken(), [window.root], "once for all that happened");
    unsafe {
        assert_eq!(loom_port_resize(window.context, second, f64::INFINITY, f64::INFINITY), LOOM_OK);
        let seen = window.update(1.0);
        let frame = &*seen.frame;
        assert_eq!((frame.root, frame.now, frame.scale, frame.port_count), (window.root, 1.0, 1.0, 2));
        assert_eq!(seen.changed(), [first, second]);
        assert_eq!([seen.changed[0].index, seen.changed[1].index], [0, 1]);
        let (a, b) = (seen.port(first), seen.port(second));
        assert_eq!((a.state, a.width, a.height), (LOOM_PORT_READY, 200.0, 100.0));
        assert_eq!((b.state, b.width, b.height), (LOOM_PORT_READY, 30.0, 30.0), "what its content takes");
        assert_eq!(places(a)[0].parent, LOOM_NO_INDEX);
        assert_eq!(places(a)[0].end as usize, a.place_count);
        assert_eq!(seen.words(first), ["n 1"]);
        let (n, other) =
            (loom_port_find(window.context, first, text("n")), loom_port_find(window.context, second, text("n")));
        assert!(n != 0 && other != 0 && n != other, "an id is unique in the context");
        assert!(seen.items(first).iter().any(|i| i.id == n && string(i.name) == "n"));
        let card = seen.items(first).into_iter().find(|i| string(i.name) == "card").unwrap();
        assert_eq!((*card.style).background, 0xffee_eeee);
        seen.free();
    }
    window.close();
}

const LISTS: &str = r#"
component Page {
    List { for i in range(500) key i { Rectangle().frame(width: 30, height: 10) } }
}
"#;

#[test]
fn a_list_in_a_port_as_high_as_its_content_ends_at_what_the_app_says() {
    let app = App::default();
    let window = Window::open(&app);
    let [free, own, sized] = [1, 2, 3].map(|tag| window.port(LISTS, tag));
    let largest = |port, height| unsafe { loom_port_largest(window.context, port, 0.0, height) };
    let settings = |height| {
        let settings = LoomRootSettings { largest: LoomPoint { x: 0.0, y: height }, ..SETTINGS };
        unsafe { loom_root_settings(window.context, window.root, &settings) }
    };
    let mut now = 0.0;
    let mut heights = || {
        now += 1.0;
        let seen = window.update(now);
        let heights = [free, own, sized].map(|port| seen.port(port).height);
        let changed = seen.changed();
        seen.free();
        (heights, changed)
    };
    assert_eq!(largest(own, 300.0), LOOM_OK, "before it has a height");
    window.resize(free, 200.0, f64::INFINITY);
    window.resize(own, 200.0, f64::INFINITY);
    assert_eq!(heights(), ([2000.0, 300.0, 100.0], vec![free, own, sized]));
    window.woken();

    assert_eq!(settings(700.0), LOOM_OK);
    assert_eq!(window.woken(), [window.root]);
    assert_eq!(heights(), ([700.0, 300.0, 100.0], vec![free]));
    assert_eq!(window.measure(free, 3.0), (200.0, 700.0));
    window.woken();
    assert_eq!(settings(700.0), LOOM_OK);
    assert_eq!(largest(sized, 50.0), LOOM_OK);
    assert_eq!(window.woken(), [0; 0], "nothing that they limit changed");

    assert_eq!(largest(own, 0.0), LOOM_OK);
    assert_eq!(heights(), ([700.0, 700.0, 100.0], vec![own]));
    window.resize(sized, 200.0, f64::INFINITY);
    assert_eq!(heights(), ([700.0, 700.0, 50.0], vec![sized]));
    for wrong in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!((largest(own, wrong), settings(wrong)), (LOOM_BAD_CALL, LOOM_BAD_CALL));
    }
    unsafe { loom_port_free(window.context, sized) };
    assert_eq!(largest(sized, 10.0), LOOM_GONE);
    window.close();
}

#[test]
fn an_update_in_which_nothing_changed_gives_the_same_frame() {
    let app = App::default();
    let window = Window::open(&app);
    let (first, second) = (window.port(COUNTS, 1), window.port(COUNTS, 2));
    let before = window.update(1.0);
    window.woken();
    let same = window.update(2.0);
    assert_eq!(same.frame, before.frame);
    assert!(same.changed.is_empty());
    assert_eq!(same.next, f64::INFINITY);

    window.send(second, 3.0, "grow");
    window.send(second, 3.0, "grow");
    assert_eq!(window.woken(), [window.root]);
    let after = window.update(3.0);
    assert_eq!(after.changed(), [second]);
    assert_eq!(after.changed[0].index, 1);
    assert_ne!(after.frame, before.frame);
    assert_eq!(after.port(first).places, before.port(first).places, "a port that didn't change shares its list");
    assert_eq!(before.words(second), ["n 1"], "a frame never changes");
    assert_eq!(after.words(second), ["n 3"]);
    for seen in [before, same, after] {
        seen.free();
    }
    window.close();
}

#[test]
fn a_frame_outlives_its_root_and_is_given_back_on_any_thread() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(COUNTS, 1);
    let seen = window.update(1.0);
    unsafe {
        assert_eq!(loom_root_free(window.context, window.root), LOOM_OK);
        assert_eq!(seen.words(port), ["n 1"]);
        assert_eq!(loom_context_free(window.context), LOOM_BAD_CALL);
        assert_eq!(error(), "the app still holds a frame");
        let frame = seen.frame as usize;
        std::thread::spawn(move || loom_frame_free(frame as *const LoomFrame)).join().unwrap();
    }
    window.close();
}

#[test]
fn what_was_freed_is_gone_for_good() {
    let app = App::default();
    let window = Window::open(&app);
    let page = compiled(COUNTS, "");
    let port = window.port_in(window.root, page, 1);
    let other = window.new_root();
    unsafe {
        let context = window.context;
        let mut update = ptr::null();
        window.send(port, 0.0, "look");
        assert_eq!(loom_port_free(context, port), LOOM_OK);
        assert!(window.event().is_none(), "with the events that the app hasn't read");
        assert_eq!(loom_port_free(context, port), LOOM_GONE);
        assert_eq!(loom_port_resize(context, port, 1.0, 1.0), LOOM_GONE);
        assert_eq!(loom_port_send(context, port, 0.0, text("grow"), ptr::null(), 0), LOOM_GONE);
        assert_eq!(loom_port_set(context, port, 0.0, text("n"), &int(1)), LOOM_GONE);
        assert_eq!(loom_port_show(context, port, true), LOOM_GONE);
        assert_eq!(loom_port_environment(context, port, ptr::null()), LOOM_GONE);
        assert_eq!(loom_port_find(context, port, text("n")), 0);
        assert_eq!(loom_port_resize(context, 0, 1.0, 1.0), LOOM_GONE);
        assert_eq!(loom_port_resize(context, other, 1.0, 1.0), LOOM_GONE, "a root is no port");
        let inside = window.port_in(other, page, 2);
        assert!(inside > port, "a number is never used again");
        assert_eq!(loom_root_free(context, other), LOOM_OK);
        assert_eq!(loom_port_resize(context, inside, 1.0, 1.0), LOOM_GONE);
        assert_eq!(loom_root_update(context, other, 0.0, 0.0, &mut update), LOOM_GONE);
        assert!(update.is_null());
        let mut late = 9;
        assert_eq!(loom_port_create(context, other, page, 0, &mut late), LOOM_GONE);
        assert_eq!(late, 0);
        assert_eq!(loom_root_settings(context, other, &SETTINGS), LOOM_GONE);
        assert_eq!(loom_root_reload(context, other, ptr::null(), 0), LOOM_GONE);
        loom_page_free(page);
    }
    let seen = window.update(1.0);
    assert!(seen.ports().is_empty());
    seen.free();
    window.close();
}

#[test]
fn what_changed_can_be_read_after_its_port_is_freed() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(COUNTS, 1);
    let seen = window.update(1.0);
    let before = unsafe { *seen.changed[0].changes };
    assert_eq!(unsafe { loom_port_free(window.context, port) }, LOOM_OK);
    for _ in 0..9 {
        window.new_root();
    }
    let after = unsafe { *seen.changed[0].changes };
    assert_eq!((before.index, before.what), (after.index, after.what));
    seen.free();
    window.close();
}

#[test]
fn a_context_belongs_to_its_thread() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(COUNTS, 1);
    window.send(port, 0.0, "grow");
    let (context, root) = (window.context as usize, window.root);
    std::thread::spawn(move || unsafe {
        let context = context as *mut LoomContext;
        let mut update = ptr::null();
        assert_eq!(loom_root_update(context, root, 0.0, 0.0, &mut update), LOOM_BAD_CALL);
        assert_eq!(error(), "a context belongs to the thread that made it");
        assert_eq!(loom_context_free(context), LOOM_BAD_CALL);
        assert!(loom_context_next_event(context).is_null());
    })
    .join()
    .unwrap();
    assert_eq!(window.events(), [format!("{port} 1 grown 2")]);
    window.close();
}

const ASKS: &str = r#"
extern library app { func lookup(n: int) -> int }

component Page {
    event grown(n: int)
    state n = 1
    public func grow() { n += 1; emit grown(n) }

    Text("\(app.lookup(n))")
}
"#;

#[test]
fn a_callback_says_for_whom_it_is_and_can_not_call_back() {
    let app = App::default();
    let window = Window::open(&app);
    let (first, second) = (window.port(ASKS, 70), window.port(ASKS, 80));
    let root = window.root;
    window.update(1.0).free();
    assert_eq!(app.asked.take(), [format!("{root} {first} 70"), format!("{root} {second} 80")]);

    window.send(first, 2.0, "grow");
    app.given.set(window.event().unwrap());
    app.context.set(window.context);
    let seen = window.update(2.0);
    app.context.set(ptr::null_mut());
    assert_eq!(app.inside.take(), [LOOM_BAD_CALL; 4]);
    assert_eq!(seen.words(first), ["20"]);
    seen.free();
    window.close();
}

#[test]
fn events_of_all_ports_come_in_the_order_in_which_they_happened() {
    let app = App::default();
    let window = Window::open(&app);
    let (a, b) = (window.port(COUNTS, 1), window.port(COUNTS, 2));
    for port in [b, a, b] {
        window.send(port, 0.0, "grow");
    }
    let first = window.event().unwrap();
    window.send(a, 0.0, "grow");
    unsafe { loom_port_free(window.context, b) };
    assert_eq!((first.port, first.tag, first.root, string(first.name)), (b, 2, window.root, "grown".into()));
    assert_eq!(unsafe { (*first.arguments).as_.integer }, 2, "an event that the app has read outlives its port");
    assert_eq!(window.events(), [format!("{a} 1 grown 2"), format!("{a} 1 grown 3")]);
    unsafe {
        loom_event_free(window.context, first);
        loom_event_free(window.context, first);
        loom_event_free(window.context, ptr::null());
    }
    window.close();
}

const WATCHED: &str = r#"
component Page($x: int, $y: int) {
    event told()
    public func bumpX() { x += 1 }
    public func bumpY() { y += 1 }
    public func tell() { emit told() }

    Text("\(x) \(y)")
}
"#;

#[test]
fn changes_of_a_state_in_a_row_are_one_event() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.given(window.port(WATCHED, 5), &["x", "y"]);
    window.update(0.0).free();
    let names = [text("x"), text("y")];
    assert_eq!(unsafe { loom_port_watch(window.context, port, names.as_ptr(), 2) }, LOOM_OK);
    for name in ["bumpX", "bumpY", "bumpX"] {
        window.send(port, 0.0, name);
    }
    let said = |name: &str| format!("{port} 5 {name}");
    assert_eq!(window.events(), [said("x 2"), said("y 1")]);

    for name in ["bumpX", "tell", "bumpX", "bumpY"] {
        window.send(port, 0.0, name);
    }
    window.set(port, 0.0, "x", 40);
    assert_eq!(window.events(), [said("x 3"), said("told 0"), said("y 2")], "the app hears nothing of its own change");
    window.send(port, 0.0, "bumpX");
    assert_eq!(window.events(), [said("x 41")]);
    window.close();
}

const WAITS: &str = r#"
extern library app {
    source feed(topic: string) -> int
    async func fetch(id: int) -> int
}

component Page {
    state got = 0
    state feed = 0 from app.feed("a")
    public async func ask() { got = await app.fetch(1) }

    Text("\(got) \(feed)")
}
"#;

#[test]
fn an_answer_and_a_source_find_their_port() {
    let app = App::default();
    let window = Window::open(&app);
    let (a, b) = (window.port(WAITS, 1), window.port(WAITS, 2));
    window.update(1.0).free();
    let subscribed = app.subscribed.borrow().clone();
    assert_eq!([subscribed[0].0, subscribed[1].0], [a, b]);
    assert_ne!(subscribed[0].1, subscribed[1].1);
    window.send(a, 1.0, "ask");
    window.send(b, 1.0, "ask");
    let calls = [window.event().unwrap(), window.event().unwrap()];
    assert_eq!([calls[0].port, calls[1].port], [a, b]);
    assert_ne!(calls[0].call, calls[1].call);
    let context = window.context;
    unsafe {
        assert_eq!(loom_context_answer(context, 2.0, calls[1].call, &int(9), false), LOOM_OK);
        assert_eq!(loom_context_deliver(context, 2.0, subscribed[0].1, &int(4)), LOOM_OK);
        assert_eq!(loom_context_answer(context, 2.0, calls[1].call, &int(8), false), LOOM_OK, "it is dropped");
        assert_eq!(loom_context_deliver(context, 2.0, 999, &int(8)), LOOM_OK);
        assert_eq!(loom_context_deliver(context, 2.0, 0, &int(8)), LOOM_OK);
        let seen = window.update(2.0);
        assert_eq!((seen.words(a), seen.words(b)), (vec!["0 4".to_string()], vec!["9 0".to_string()]));
        seen.free();
        let late = calls[0].call;
        assert_eq!(loom_port_free(context, a), LOOM_OK);
        assert_eq!(*app.ended.borrow(), [subscribed[0].1]);
        assert_eq!(loom_context_answer(context, 3.0, late, &int(1), false), LOOM_OK);
        for call in calls {
            loom_event_free(context, call);
        }
    }
    window.close();
}

const TICKS: &str = r#"
extern library app { source feed(topic: string) -> int }

component Page {
    state n = 0
    state feed = 0 from app.feed("a")
    public func begin() { every(1) { n += 1 } }

    Text("\(n) \(feed)")
}
"#;

#[test]
fn a_hidden_port_keeps_its_items_and_only_its_sources_go_on() {
    let app = App::default();
    let window = Window::open(&app);
    let (hidden, other) = (window.port(TICKS, 1), window.port(TICKS, 2));
    window.update(0.0).free();
    window.send(hidden, 0.0, "begin");
    window.update(0.5).free();
    window.woken();
    unsafe {
        assert_eq!(loom_port_show(window.context, hidden, false), LOOM_OK);
        assert!(window.woken().is_empty());
        let source = app.subscribed.borrow()[0].1;
        assert_eq!(loom_context_deliver(window.context, 3.5, source, &int(6)), LOOM_OK);
        window.send(other, 4.0, "begin");
        let seen = window.update(5.0);
        assert_eq!((seen.words(hidden), seen.words(other)), (vec!["0 0".to_string()], vec!["1 0".to_string()]));
        assert_eq!(seen.next, 6.0, "of the port that is shown");
        assert_eq!(seen.changed(), [other]);
        seen.free();
        window.woken();
        assert_eq!(loom_port_show(window.context, hidden, true), LOOM_OK);
        assert_eq!(loom_port_show(window.context, hidden, true), LOOM_OK);
        assert_eq!(window.woken(), [window.root]);
        let seen = window.update(5.0);
        assert_eq!(seen.words(hidden), ["1 6"], "a repeating timer is due once for all that it missed");
        seen.free();
    }
    window.close();
}

#[test]
fn a_port_waits_for_its_size_while_the_others_go_on() {
    let app = App::default();
    let window = Window::open(&app);
    let page = compiled(COUNTS, "");
    let ready = window.port_in(window.root, page, 1);
    let mut waiting = 0;
    unsafe {
        assert_eq!(loom_port_create(window.context, window.root, page, 2, &mut waiting), LOOM_OK);
        loom_page_free(page);
    }
    let seen = window.update(1.0);
    let port = seen.port(waiting);
    assert_eq!((port.state, port.place_count), (LOOM_PORT_WAITS, 0));
    assert_eq!(string(port.why), "the port has no size yet");
    assert_eq!(seen.words(ready), ["n 1"]);
    window.woken();
    assert_eq!(unsafe { loom_port_resize(window.context, waiting, 50.0, 50.0) }, LOOM_OK);
    assert_eq!(window.woken(), [window.root]);
    let after = window.update(2.0);
    assert_eq!((after.changed(), after.port(waiting).state), (vec![waiting], LOOM_PORT_READY));
    assert_eq!(after.words(waiting), ["n 1"]);
    seen.free();
    after.free();
    window.close();
}

fn converted(source: &str) -> *mut LoomPage {
    let options = loom_compiler::next::Options { id: Some("a.loom"), ..Default::default() };
    let compiled = loom_compiler::next::compile(source, &options);
    loaded(&compiled.unwrap_or_else(|e| panic!("{e}")).document)
}

fn loaded(document: &loom_page::Document) -> *mut LoomPage {
    let bytes = loom_page::file::write(document);
    let mut page = ptr::null_mut();
    let status = unsafe { loom_page_load(bytes.as_ptr().cast(), bytes.len(), text("changed"), &mut page) };
    assert_eq!(status, LOOM_OK, "{}", error());
    page
}

#[test]
fn a_mistake_in_a_page_says_which_port_and_which_page() {
    let app = App::default();
    let window = Window::open(&app);
    let page =
        converted("component Page(rows: [int] = [1, 2]) {\n    VStack {\n        Text(\"\\(rows[5])\")\n    }\n}");
    let port = window.port_in(window.root, page, 12);
    unsafe { loom_page_free(page) };
    window.update(1.0).free();
    let expected = format!("{port} 12 changed {LOOM_FAULT_INDEX} {LOOM_STOPS_BOUNDARY} a.loom:3 index 5, 2 items");
    assert_eq!(app.faults.take(), [expected]);
    window.close();
}

#[test]
fn an_answer_that_failed_stops_what_asked_and_tells_the_app() {
    let app = App::default();
    let window = Window::open(&app);
    let source = r#"
extern library app { func lookup(n: int) -> int }

component Page {
    state n = 1
    state m = 0
    public func ask() { n += 1; m = app.lookup(n); n += 10 }

    VStack(spacing: 8, alignment: .center) {
        for i in range(2) { Text("r\(i) \(app.lookup(i))") }
        Text("n\(n) m\(m)")
    }.justify(.center)
}
"#;
    app.fails.set(true);
    let port = window.port(source, 4);
    let other = window.port(COUNTS, 5);
    let seen = window.update(1.0);
    assert_eq!(seen.words(port), ["n1 m0"]);
    assert_eq!((seen.port(port).state, seen.words(other).len()), (LOOM_PORT_READY, 1));
    seen.free();
    let told = |stops, line| format!("{port} 4  {LOOM_FAULT_APP} {stops} :{line} no database");
    assert_eq!(app.faults.take(), [told(LOOM_STOPS_BOUNDARY, 11), told(LOOM_STOPS_BOUNDARY, 11)]);
    window.send(port, 2.0, "ask");
    window.send(port, 2.0, "ask");
    let seen = window.update(2.0);
    assert_eq!(seen.words(port), ["n3 m0"]);
    seen.free();
    assert_eq!(app.faults.take(), [told(LOOM_STOPS_ACTION, 8)]);
    app.fails.set(false);
    window.send(port, 3.0, "ask");
    let seen = window.update(3.0);
    assert_eq!(seen.words(port), ["n14 m40"]);
    seen.free();
    assert!(app.faults.take().is_empty());
    window.close();
}

const FEEDS: &str = r#"
extern library app { source feed(topic: string) -> int }

component Page {
    state n = 0 from app.feed("a")
    Text("n \(n)")
}
"#;

#[test]
fn a_source_that_failed_shows_an_empty_page_until_it_gives_a_value() {
    let app = App::default();
    let window = Window::open(&app);
    app.fails.set(true);
    let port = window.port(FEEDS, 4);
    let seen = window.update(1.0);
    let shown = seen.port(port);
    assert_eq!((shown.state, seen.words(port).len()), (LOOM_PORT_READY, 0));
    seen.free();
    assert_eq!(app.faults.take(), [format!("{port} 4  {LOOM_FAULT_APP} {LOOM_STOPS_BOUNDARY} :0 no feed")]);
    let subscription = app.subscribed.borrow()[0].1;
    unsafe { assert_eq!(loom_context_deliver(window.context, 2.0, subscription, &int(3)), LOOM_OK, "{}", error()) };
    let seen = window.update(2.0);
    assert_eq!(seen.words(port), ["n 3"]);
    seen.free();
    window.close();
}

const MOVES: &str = r#"
component Page {
    state word = ""
    state rows = 20
    public func down(y: number) { scroll.to("list", offset: y, animated: false) }
    public func empty() { rows = 0 }
    public func jump() { ui.focus("word") }

    VStack(alignment: .center) {
        TextField($word, placeholder: "Word").id("word").frame(width: 50, height: 20)
        if rows > 0 {
            ScrollView {
                VStack(alignment: .center) { for i in range(rows) { Rectangle().frame(width: 40, height: 60) } }
            }.id("list").frame(height: 60)
        }
    }.justify(.center)
}
"#;

#[test]
fn what_an_unread_event_asked_for_is_dropped_when_it_no_longer_counts() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(MOVES, 1);
    window.update(1.0).free();
    let context = window.context;
    let kinds = || {
        let mut kinds = Vec::new();
        while let Some(e) = window.event() {
            kinds.push((e.kind, e.to));
            unsafe { loom_event_free(context, e) };
        }
        kinds
    };
    assert_eq!(kinds(), []);
    for (now, y) in [(2.0, 100), (3.0, 200)] {
        assert_eq!(unsafe { loom_port_send(context, port, now, text("down"), &int(y), 1) }, LOOM_OK);
        window.update(now).free();
    }
    assert_eq!(kinds(), [(LOOM_EVENT_SCROLL, 200.0)], "only the last place of a list");

    assert_eq!(unsafe { loom_port_send(context, port, 4.0, text("down"), &int(300), 1) }, LOOM_OK);
    window.update(4.0).free();
    window.send(port, 5.0, "empty");
    window.update(5.0).free();
    assert_eq!(kinds(), [], "the list is gone");

    window.send(port, 6.0, "jump");
    window.update(6.0).free();
    let mut focused = 9;
    let status = unsafe { loom_port_focus(context, port, 6.0, LOOM_FOCUS_NONE, 0, LOOM_NO_INDEX, &mut focused) };
    assert_eq!((status, focused), (LOOM_OK, 0));
    assert!(kinds().iter().all(|k| k.0 != LOOM_EVENT_FOCUS), "the keyboard went elsewhere");
    window.send(port, 7.0, "jump");
    window.update(7.0).free();
    assert_eq!(kinds(), [(LOOM_EVENT_FOCUS, 0.0)]);
    window.close();
}

#[test]
fn an_update_with_nothing_to_do_allocates_nothing() {
    let app = App::default();
    let window = Window::open(&app);
    let rows = r#"
extern library app { source feed(topic: string) -> int }

component Page {
    state feed = 0 from app.feed("a")

    ScrollView {
        VStack(spacing: 8, alignment: .center) {
            for i in range(200) {
                HStack(spacing: 8) { Text("row \(i)"); Rectangle().frame(width: 9, height: 9) }
            }
        }
    }
}
"#;
    let waits = converted("component Page(n: int) { Text(\"\\(n)\") }");
    let (ports, hidden) = ([window.port(rows, 1), window.port(COUNTS, 2)], window.port(COUNTS, 3));
    window.port_in(window.root, waits, 4);
    unsafe {
        loom_page_free(waits);
        for now in [1.0, 2.0] {
            window.update(now).free();
        }
        assert_eq!(loom_port_show(window.context, hidden, false), LOOM_OK);
        window.update(2.5).free();
        window.woken();
        let mut update = ptr::null();
        for port in ports {
            loom_port_at(window.context, port, 2.5, LoomPoint { x: 900.0, y: 900.0 });
        }
        let before = allocations();
        for now in [3.0, 4.0, 5.0] {
            assert_eq!(loom_root_update(window.context, window.root, now, now, &mut update), LOOM_OK);
            assert_eq!((*update).port_count, 0);
            loom_frame_free((*update).frame);
            assert!(loom_context_next_event(window.context).is_null());
            for port in ports {
                assert_eq!(loom_port_at(window.context, port, now, LoomPoint { x: 900.0, y: 900.0 }), 0);
            }
        }
        assert_eq!(allocations() - before, 0);
    }
    window.close();
}

#[test]
fn a_port_waits_for_the_states_its_page_needs() {
    let app = App::default();
    let window = Window::open(&app);
    let page = converted("component Page(n: int) { Text(\"\\(n)\") }");
    let port = window.port_in(window.root, page, 1);
    let seen = window.update(1.0);
    assert_eq!(seen.port(port).state, LOOM_PORT_WAITS);
    assert_eq!(string(seen.port(port).why), "the page needs a value for `n`");
    assert_eq!((seen.port(port).width, seen.port(port).height), (200.0, 100.0));
    assert_eq!(seen.next, f64::INFINITY);
    let same = window.update(2.0);
    assert_eq!(same.frame, seen.frame);
    window.woken();
    assert_eq!(unsafe { loom_port_resize(window.context, port, f64::INFINITY, 70.0) }, LOOM_OK);
    assert_eq!(window.woken(), [window.root]);
    let resized = window.update(2.0);
    assert_eq!((resized.port(port).width, resized.port(port).height), (0.0, 70.0));
    resized.free();
    assert!(window.woken().is_empty());
    assert_eq!(unsafe { loom_port_resize(window.context, port, 200.0, 100.0) }, LOOM_OK);
    window.update(2.0).free();
    window.woken();
    window.set(port, 2.0, "n", 6);
    assert_eq!(window.woken(), [window.root]);
    let after = window.update(3.0);
    assert_eq!((after.port(port).state, after.words(port)), (LOOM_PORT_READY, vec!["6".to_string()]));
    for seen in [seen, same, after] {
        seen.free();
    }

    let next = converted("component Page(m: int) { Text(\"new \\(m)\") }");
    let swap = LoomPageSwap { from: page, to: next };
    assert_eq!(unsafe { loom_root_reload(window.context, window.root, &swap, 1) }, LOOM_OK);
    let old = window.update(4.0);
    assert_eq!((old.port(port).state, old.words(port)), (LOOM_PORT_WAITS, vec!["6".to_string()]));
    window.set(port, 4.0, "m", 1);
    let new = window.update(5.0);
    assert_eq!((new.port(port).state, new.words(port)), (LOOM_PORT_READY, vec!["new 1".to_string()]));
    assert_eq!(new.changed[0].removed_count, 1);
    old.free();
    new.free();
    unsafe {
        loom_page_free(page);
        loom_page_free(next);
    }
    window.close();
}

#[test]
fn a_reload_changes_every_port_with_the_page_or_none() {
    let app = App::default();
    let window = Window::open(&app);
    let first = compiled(COUNTS, "counts");
    let second = compiled(&COUNTS.replace("n \\(n)", "m \\(n)"), "counts");
    let third = compiled(WATCHED, "watched");
    let bad = compiled(
        "extern library app { func lookup(n: int) -> int }\ncomponent Page { Text(\"\\(app.lookup(1))\") }",
        "bad",
    );
    let (a, b) = (window.port_in(window.root, first, 1), window.port_in(window.root, third, 2));
    window.given(b, &["x", "y"]);
    let elsewhere = window.new_root();
    let c = window.port_in(elsewhere, first, 3);
    window.send(a, 1.0, "grow");
    window.update(1.0).free();
    window.events();
    window.woken();
    unsafe {
        let swaps = [LoomPageSwap { from: first, to: second }, LoomPageSwap { from: bad, to: first }];
        assert_eq!(loom_root_reload(window.context, window.root, swaps.as_ptr(), 2), LOOM_OK, "{}", error());
        assert_eq!(window.woken(), [window.root]);
        let seen = window.update(2.0);
        assert_eq!((seen.changed(), seen.words(a)), (vec![a], vec!["m 2".to_string()]));
        assert_eq!(seen.changed[0].removed_count, 1);
        assert_eq!(seen.words(b), ["0 0"]);
        seen.free();
        let seen = window.update_of(elsewhere, 2.0);
        assert_eq!(seen.words(c), ["n 1"], "a port of another root keeps the page");
        seen.free();
        let missing = LoomPageSwap { from: first, to: ptr::null() };
        assert_eq!(loom_root_reload(window.context, window.root, &missing, 1), LOOM_BAD_CALL);
        for page in [first, second, third, bad] {
            loom_page_free(page);
        }
    }
    window.close();
}

#[test]
fn a_page_that_the_app_can_not_run_is_named_and_changes_nothing() {
    let app = App::default();
    let few = [text("app.ping")];
    let (mut context, mut root, mut port) = (ptr::null_mut(), 0, 0);
    let colors = [color("text", 0xff00_0000)];
    let (counts, watched, asks) = (compiled(COUNTS, "counts"), compiled(WATCHED, "watched"), compiled(ASKS, "asks"));
    unsafe {
        assert_eq!(loom_context_create(LOOM_INTERFACE, &callbacks(&app, &few), &mut context), LOOM_OK);
        assert_eq!(loom_context_environment(context, &environment(&colors, 0)), LOOM_OK);
        assert_eq!(loom_root_create(context, &SETTINGS, &mut root), LOOM_OK);
        assert_eq!(loom_port_create(context, root, asks, 0, &mut port), LOOM_BAD_PAGE);
        assert_eq!(error(), "asks: the page uses app.lookup, which the app doesn't have");
        assert_eq!(port, 0);
        let window = Window { app: &app, context, root };
        let (a, b) = (window.port_in(root, counts, 1), window.port_in(root, watched, 2));
        window.given(b, &["x", "y"]);
        let before = window.update(1.0);
        let swaps = [LoomPageSwap { from: counts, to: watched }, LoomPageSwap { from: watched, to: asks }];
        assert_eq!(loom_root_reload(context, root, swaps.as_ptr(), 2), LOOM_BAD_PAGE);
        assert_eq!(error(), "asks: the page uses app.lookup, which the app doesn't have");
        let after = window.update(2.0);
        assert_eq!(after.frame, before.frame);
        assert_eq!((after.words(a), after.words(b)), (vec!["n 1".to_string()], vec!["0 0".to_string()]));
        before.free();
        after.free();
        for page in [counts, watched, asks] {
            loom_page_free(page);
        }
        window.close();
    }
}

fn fill(seen: &Seen, port: LoomPort) -> LoomColor {
    let card = seen.items(port).into_iter().find(|i| string(i.name) == "card").unwrap();
    unsafe { (*card.style).background }
}

#[test]
fn the_nearest_environment_counts() {
    let app = App::default();
    let window = Window::open(&app);
    let (a, b) = (window.port(COUNTS, 1), window.port(COUNTS, 2));
    let context = window.context;
    let fills = |now: f64| {
        let seen = window.update(now);
        let fills = [fill(&seen, a), fill(&seen, b)];
        seen.free();
        fills
    };
    assert_eq!(fills(1.0), [0xffee_eeee; 2]);
    window.woken();
    unsafe {
        let red = [color("card", 0xffff_0000)];
        assert_eq!(loom_root_environment(context, window.root, &environment(&red, 0)), LOOM_OK);
        assert_eq!(window.woken(), [window.root]);
        assert_eq!(fills(2.0), [0xffff_0000; 2]);
        let blue = [color("card", 0xff00_00ff)];
        assert_eq!(loom_port_environment(context, b, &environment(&blue, 0)), LOOM_OK);
        assert_eq!(fills(3.0), [0xffff_0000, 0xff00_00ff]);
        let all = [color("text", 0xff11_1111), color("card", 0xff22_2222)];
        assert_eq!(loom_context_environment(context, &environment(&all, 0)), LOOM_OK);
        assert_eq!(fills(4.0), [0xffff_0000, 0xff00_00ff]);
        assert_eq!(loom_root_environment(context, window.root, ptr::null()), LOOM_OK);
        assert_eq!(loom_port_environment(context, b, ptr::null()), LOOM_OK);
        assert_eq!(fills(5.0), [0xff22_2222; 2]);

        let is_mirrored = |port: LoomPort, now: f64| {
            let seen = window.update(now);
            let is_mirrored = seen.items(port).iter().any(|i| i.flags & LOOM_IS_RIGHT_TO_LEFT != 0);
            seen.free();
            is_mirrored
        };
        assert!(!is_mirrored(a, 6.0), "a flag that isn't in `parts` doesn't count");
        assert_eq!(loom_port_environment(context, b, &environment(&[], LOOM_ENVIRONMENT_RIGHT_TO_LEFT)), LOOM_OK);
        assert!(is_mirrored(b, 7.0) && !is_mirrored(a, 7.0));

        assert_eq!(loom_context_environment(context, &environment(&red, 0)), LOOM_BAD_CALL);
        assert_eq!(error(), "the context's environment has no `text` color");
        assert_eq!(loom_context_environment(context, ptr::null()), LOOM_BAD_CALL);
        assert_eq!(fills(8.0), [0xff22_2222; 2]);
    }
    window.close();
}

#[test]
fn the_settings_of_a_root_reach_its_ports() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(COUNTS, 1);
    let first = window.update(1.0);
    assert_eq!(first.changed[0].spoken_count, 0);
    first.free();
    window.woken();
    unsafe {
        assert_eq!(loom_root_settings(window.context, window.root, &SETTINGS), LOOM_OK);
        assert!(window.woken().is_empty());
        let heard = LoomRootSettings { scale: 1.5, screen_reader: true, ..SETTINGS };
        assert_eq!(loom_root_settings(window.context, window.root, &heard), LOOM_OK);
        assert_eq!(window.woken(), [window.root]);
        let seen = window.update(2.0);
        assert_eq!((*seen.frame).scale, 1.5);
        assert_eq!(seen.changed(), [port]);
        assert_eq!(string((*seen.changed[0].spoken).label), "n 1");
        seen.free();
        assert_eq!(loom_root_settings(window.context, window.root, &SETTINGS), LOOM_OK);
        let seen = window.update(3.0);
        assert_eq!((seen.changed(), seen.changed[0].spoken_count), (vec![port], 0));
        seen.free();
        for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let wrong = LoomRootSettings { scale, ..SETTINGS };
            assert_eq!(loom_root_settings(window.context, window.root, &wrong), LOOM_BAD_CALL);
        }
    }
    window.close();
}

#[test]
fn a_root_that_could_not_update_is_woken_by_the_environment() {
    let app = App::default();
    let (mut context, mut root, mut update) = (ptr::null_mut(), 0, ptr::null());
    unsafe {
        assert_eq!(loom_context_create(LOOM_INTERFACE, &callbacks(&app, &[]), &mut context), LOOM_OK);
        assert_eq!(loom_root_create(context, &SETTINGS, &mut root), LOOM_OK);
        let window = Window { app: &app, context, root };
        window.port("component Page { Text(\"a\") }", 1);
        assert_eq!(window.woken(), [root]);
        assert_eq!(loom_root_update(context, root, 0.0, 0.0, &mut update), LOOM_BAD_CALL);
        assert_eq!(loom_context_environment(context, &environment(&[color("text", 1)], 0)), LOOM_OK);
        assert_eq!(window.woken(), [root]);
        window.update(1.0).free();
        window.close();
    }
}

#[test]
fn a_root_can_not_update_before_there_is_an_environment() {
    let app = App::default();
    let (mut context, mut root, mut update) = (ptr::null_mut(), 0, ptr::null());
    unsafe {
        assert_eq!(loom_context_create(LOOM_INTERFACE, &callbacks(&app, &[]), &mut context), LOOM_OK);
        assert_eq!(loom_root_create(context, &SETTINGS, &mut root), LOOM_OK);
        assert_eq!(loom_root_update(context, root, 0.0, 0.0, &mut update), LOOM_BAD_CALL);
        assert_eq!(error(), "the context has no environment yet");
        assert_eq!(loom_context_free(context), LOOM_OK);
    }
}

#[test]
fn a_context_needs_its_own_version_and_an_app() {
    let app = App::default();
    let mut context = ptr::dangling_mut();
    unsafe {
        assert_eq!(loom_context_create(LOOM_INTERFACE + 1, &callbacks(&app, &[]), &mut context), LOOM_BAD_CALL);
        assert!(context.is_null());
        assert_eq!(error(), "the app and the engine were built with different versions of loom.h");
        assert_eq!(loom_context_create(LOOM_INTERFACE, ptr::null(), &mut context), LOOM_BAD_CALL);
        assert_eq!(loom_context_create(LOOM_INTERFACE, &callbacks(&app, &[]), ptr::null_mut()), LOOM_BAD_CALL);
        assert_eq!(loom_context_free(ptr::null_mut()), LOOM_BAD_CALL);
    }
}

const RICH: &str = r#"
extern color card
extern image photo

component Page {
    state far = false
    public func go() { withAnimation(.easeOut(0.4)) { far = !far } }

    VStack(spacing: 4, alignment: .center) {
        Text("a").padding(4).background(.linear([#f00, #00f])).border(.card, 2)
            .shadow(.black.opacity(0.18), radius: 3, y: 1).id("styled")
        Path("M0 0 L10 0 L10 10 Z").fill(.card).frame(width: 10, height: 10)
        Image(.photo).frame(width: 10, height: 10)
        Toggle($far)
        Rectangle().frame(width: 10, height: 10).offset(x: far ? 40 : 0).id("moves")
    }.justify(.center)
}
"#;

#[test]
fn an_item_of_an_older_frame_keeps_all_that_it_had() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(RICH, 1);
    window.update(1.0).free();
    window.send(port, 1.0, "go");
    let seen = window.update(1.0);
    window.send(port, 1.1, "go");
    window.update(5.0).free();
    unsafe {
        let named = |name: &str| *seen.items(port).into_iter().find(|i| string(i.name) == name).unwrap();
        let style = &*named("styled").style;
        assert_eq!((*style.gradient).stop_count, 2);
        assert_eq!((*(*style.gradient).stops.add(1)).color, 0xff00_00ff);
        assert_eq!((*style.border).left, 2.0);
        assert_eq!((*style.shadow).radius, 3.0);
        let moves = named("moves");
        assert_eq!(moves.animation_count, 1);
        let keys = core::slice::from_raw_parts((*moves.animations).keys, (*moves.animations).key_count);
        assert_eq!((keys[0].value[0], keys[1].value[0]), (0.0, 40.0));
        assert!(seen.port(port).moving_until > 1.0);
        let kinds: Vec<LoomItemKind> = seen.items(port).iter().map(|i| i.kind).collect();
        for kind in [LOOM_ITEM_TEXT, LOOM_ITEM_PATH, LOOM_ITEM_IMAGE, LOOM_ITEM_CONTROL] {
            assert!(kinds.contains(&kind), "{kinds:?}");
        }
        let path = seen.items(port).into_iter().find(|i| i.kind == LOOM_ITEM_PATH).unwrap();
        let path = &*path.as_.path;
        let steps = core::slice::from_raw_parts(path.steps, path.step_count);
        assert_eq!(steps, [LOOM_PATH_MOVE, LOOM_PATH_LINE, LOOM_PATH_LINE, LOOM_PATH_CLOSE]);
        assert_eq!(((*path.points.add(2)).x, (*path.points.add(2)).y), (10.0, 10.0));
        let image = seen.items(port).into_iter().find(|i| i.kind == LOOM_ITEM_IMAGE).unwrap();
        assert_eq!(string((*image.as_.image).name), "photo");
    }
    seen.free();
    window.close();
}

#[test]
fn a_new_environment_makes_the_calls_to_the_app_again() {
    let app = App::default();
    let window = Window::open(&app);
    let (a, b) = (window.port(ASKS, 1), window.port(ASKS, 2));
    window.update(1.0).free();
    let asked = |port: LoomPort| format!("{} {port} {}", window.root, if port == a { 1 } else { 2 });
    assert_eq!(app.asked.take(), [asked(a), asked(b)]);
    let red = [color("text", 0xffff_0000)];
    unsafe {
        assert_eq!(loom_port_environment(window.context, b, &environment(&red, 0)), LOOM_OK);
        window.update(2.0).free();
        assert_eq!(app.asked.take(), [asked(b)]);
        assert_eq!(loom_root_environment(window.context, window.root, &environment(&red, 0)), LOOM_OK);
        window.update(3.0).free();
        assert_eq!(app.asked.take(), [asked(a), asked(b)]);
        assert_eq!(loom_context_environment(window.context, &environment(&red, 0)), LOOM_OK);
        window.update(4.0).free();
        assert_eq!(app.asked.take(), [asked(a), asked(b)]);
        let settings = LoomRootSettings { hold_time: 0.7, ..SETTINGS };
        assert_eq!(loom_root_settings(window.context, window.root, &settings), LOOM_OK);
        window.update(5.0).free();
        assert!(app.asked.take().is_empty());
    }
    window.close();
}

#[test]
fn a_tooltip_that_comes_or_goes_wakes_the_app() {
    let app = App::default();
    let window = Window::open(&app);
    let source = r#"
component Page {
    VStack(alignment: .center) {
        Rectangle().frame(width: 200, height: 40).tooltip("Hello")
        Rectangle().frame(width: 200, height: 60)
    }.justify(.center)
}
"#;
    let port = window.port(source, 1);
    window.update(1.0).free();
    window.woken();
    let point = |y: f64, time: f64| unsafe {
        let mut pointer: LoomPointer = core::mem::zeroed();
        pointer.action = LOOM_POINTER_MOVE;
        pointer.position = LoomPoint { x: 100.0, y };
        pointer.time = time;
        let mut result: LoomPointerResult = core::mem::zeroed();
        assert_eq!(loom_port_pointer(window.context, port, &pointer, &mut result), LOOM_OK, "{}", error());
    };
    for (y, time, tooltip) in [(20.0, 2.0, "Hello"), (80.0, 3.0, "")] {
        point(y, time);
        assert_eq!(window.woken(), [window.root], "for {tooltip:?}");
        let seen = window.update(time);
        assert_eq!((seen.changed(), string(seen.changed[0].tooltip)), (vec![port], tooltip.to_string()));
        seen.free();
        point(y, time + 0.5);
        assert!(window.woken().is_empty());
    }
    window.close();
}

const LIST: &str = r#"
component Page {
    state n = 1
    state on = false
    public func grow() { n += 1 }
    public func swap() { on = !on }

    ZStack {
        if on { Text("first") }
        Text("n \(n)")
        for i in range(20) { Text("row \(i)") }
    }
}
"#;

#[test]
fn an_item_that_only_moves_shares_what_it_is_made_of_and_outlives_its_older_self() {
    let app = App::default();
    let window = Window::open(&app);
    let stack = "VStack(spacing: 4, alignment: .center) {\n";
    let above = format!("{stack}        Rectangle().frame(width: 10, height: far ? 30 : 10)\n");
    let port = window
        .port(&RICH.replace("withAnimation(.easeOut(0.4)) { far = !far }", "far = !far").replace(stack, &above), 1);
    let first = window.update(1.0);
    window.send(port, 2.0, "go");
    let second = window.update(2.0);
    let made_of = |seen: &Seen| unsafe {
        let items = seen.items(port);
        let of = |kind: LoomItemKind| **items.iter().find(|i| i.kind == kind).unwrap();
        let styled = **items.iter().find(|i| string(i.name) == "styled").unwrap();
        let runs = (*of(LOOM_ITEM_TEXT).as_.text).runs;
        (styled.style, (*styled.style).gradient, runs, (*of(LOOM_ITEM_PATH).as_.path).steps, styled.frame.y)
    };
    let (before, after) = (made_of(&first), made_of(&second));
    assert_eq!((before.0, before.1, before.2, before.3), (after.0, after.1, after.2, after.3));
    assert_eq!(after.4 - before.4, 20.0);
    first.free();
    window.send(port, 3.0, "go");
    window.update(3.0).free();
    window.send(port, 4.0, "go");
    window.update(4.0).free();
    unsafe {
        assert_eq!((*(*(*after.0).gradient).stops.add(1)).color, 0xff00_00ff);
        assert_eq!((*(*after.0).shadow).radius, 3.0);
        assert_eq!(*after.3, LOOM_PATH_MOVE);
    }
    assert_eq!(second.words(port), ["a"]);
    second.free();
    window.close();
}

#[test]
fn an_item_changes_where_it_is_only_when_the_app_holds_no_frame_that_has_it() {
    let app = App::default();
    let window = Window::open(&app);
    let (port, other) = (window.port(COUNTS, 1), window.port(COUNTS, 2));
    let elsewhere = window.new_root();
    let page = compiled(COUNTS, "");
    let far = window.port_in(elsewhere, page, 3);
    unsafe { loom_page_free(page) };
    window.resize(far, 300.0, 400.0);
    let grown = |now: f64| {
        [port, other, far].iter().for_each(|&port| window.send(port, now, "grow"));
        window.update(now)
    };
    let texts = |seen: &Seen| {
        let of = |port| seen.items(port).into_iter().map(ptr::from_ref).nth(1).unwrap();
        (of(port), of(other), seen.words(port), seen.words(other))
    };

    let far_frame = window.update_of(elsewhere, 1.0);
    let far_words = far_frame.words(far);
    let first = window.update(1.0);
    let before = texts(&first);
    first.free();
    let second = grown(2.0);
    let after = texts(&second);
    assert_eq!((before.0, before.1), (after.0, after.1), "a frame of a root without these ports counts for nothing");
    assert_ne!((&before.2, &before.3), (&after.2, &after.3));

    let third = grown(3.0);
    let newest = texts(&third);
    assert!(newest.0 != after.0 && newest.1 != after.1);
    third.free();
    let fourth = grown(4.0);
    assert!(texts(&fourth).0 != newest.0, "an older frame counts too");
    assert_eq!(texts(&second), after);
    second.free();
    fourth.free();

    window.update_of(elsewhere, 4.0).free();
    assert_eq!(far_frame.words(far), far_words);
    far_frame.free();
    window.close();
}

#[test]
fn a_frame_is_another_one_whenever_an_item_in_it_changed() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(COUNTS, 1);
    let first = window.update(1.0);
    let old = first.frame;
    first.free();
    window.send(port, 2.0, "grow");
    let second = window.update(2.0);
    assert_ne!(second.frame, old);
    assert_eq!(second.changed(), [port]);
    second.free();
    window.close();
}

#[test]
fn an_item_that_stays_the_same_is_shared_when_another_changes_or_comes() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(LIST, 1);
    let first = window.update(1.0);
    let pointers = |seen: &Seen| places(seen.port(port)).iter().map(|p| p.item).collect::<Vec<_>>();
    let before = pointers(&first);

    window.send(port, 2.0, "grow");
    let second = window.update(2.0);
    let after = pointers(&second);
    let differ: Vec<usize> = (0..before.len()).filter(|&k| before[k] != after[k]).collect();
    let changes = unsafe { core::slice::from_raw_parts(second.changed[0].changes, second.changed[0].change_count) };
    assert_eq!(differ, changes.iter().map(|c| c.index as usize).collect::<Vec<_>>());
    assert_eq!(differ.len(), 1);
    assert_eq!((first.words(port)[0].as_str(), second.words(port)[0].as_str()), ("n 1", "n 2"));

    window.send(port, 3.0, "swap");
    let third = window.update(3.0);
    assert_eq!(third.words(port)[..2], ["first", "n 2"]);
    let all = pointers(&third);
    assert_eq!(all.len(), after.len() + 1);
    assert_eq!(all.iter().filter(|p| !after.contains(p)).count(), 1, "only the one that came is new");

    window.send(port, 4.0, "swap");
    let fourth = window.update(4.0);
    assert_eq!(pointers(&fourth), after);
    for seen in [second, first, fourth, third] {
        seen.free();
    }
    window.close();
}

#[test]
fn a_text_is_forgotten_when_no_frame_that_the_app_holds_has_it() {
    let app = App::default();
    let window = Window::open(&app);
    let (port, other) = (window.port(COUNTS, 1), window.port(COUNTS, 2));
    let texts = || app.texts.borrow().len();
    let old = window.update(1.0);
    assert_eq!(texts(), 2);
    window.send(port, 2.0, "grow");
    let new = window.update(2.0);
    assert_eq!(texts(), 3, "the old frame still has the first");
    old.free();
    assert_eq!(texts(), 3, "nothing is called when a frame is given back");
    unsafe { loom_port_find(window.context, port, text("n")) };
    assert_eq!(texts(), 2, "the next call of any kind does it");

    window.send(port, 4.0, "grow");
    new.free();
    window.update(4.0).free();
    assert_eq!(texts(), 2, "at once when the app holds no frame");

    let held = window.update(5.0);
    assert_eq!(unsafe { loom_port_free(window.context, port) }, LOOM_OK);
    assert_eq!(texts(), 2);
    held.free();
    window.update(6.0).free();
    assert_eq!(texts(), 1);
    assert_eq!(unsafe { loom_port_free(window.context, other) }, LOOM_OK);
    assert_eq!(texts(), 0, "a port that is in no frame of the app's forgets them as it is freed");
    window.close();
}

#[test]
fn a_text_that_was_never_drawn_is_forgotten_with_the_next_update() {
    let app = App::default();
    let window = Window::open(&app);
    let page = r#"
component Page {
    state n = 1
    public func grow() { n += 1 }

    ViewThatFits { Text("far too long for the room that there is \(n)"); Text("b") }
}
"#;
    let port = window.port(page, 1);
    let held = window.update(1.0);
    let texts = app.texts.borrow().len();
    for k in 0..9 {
        window.send(port, 2.0 + f64::from(k), "grow");
        window.update(2.0 + f64::from(k)).free();
        assert_eq!(app.texts.borrow().len(), texts);
    }
    held.free();
    window.close();
}

#[test]
fn an_item_is_read_after_its_port_is_freed() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(COUNTS, 1);
    window.update(1.0).free();
    window.send(port, 2.0, "grow");
    let held = window.update(2.0);
    assert_eq!(unsafe { loom_port_free(window.context, port) }, LOOM_OK);
    window.update(3.0).free();
    assert_eq!(held.words(port), ["n 2"]);
    let card = held.items(port).into_iter().find(|i| string(i.name) == "card").unwrap();
    assert_eq!(unsafe { (*card.style).background }, 0xffee_eeee);
    held.free();
    window.close();
}

#[test]
fn a_frame_that_is_held_for_long_keeps_nothing_that_came_after_it() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(COUNTS, 1);
    let oldest = window.update(1.0);
    for k in 0..200 {
        let now = 2.0 + f64::from(k);
        window.send(port, now, "grow");
        window.update(now).free();
    }
    assert_eq!(app.texts.borrow().len(), 2);
    assert_eq!(oldest.words(port), ["n 1"]);
    oldest.free();
    window.update(30_000.0).free();
    assert_eq!(app.texts.borrow().len(), 1);
    window.close();
}

fn read(frame: &LoomFrame) -> String {
    let mut read = String::new();
    for port in unsafe { core::slice::from_raw_parts(frame.ports, frame.port_count) } {
        for place in places(port) {
            let item = unsafe { &*place.item };
            read += &format!("{} {} {} {} ", item.id, place.parent, place.end, item.frame.width);
            if item.kind == LOOM_ITEM_TEXT {
                read += &string(unsafe { (*(*item.as_.text).runs).text });
            }
        }
    }
    read
}

#[test]
fn a_frame_is_read_and_given_back_on_a_thread_while_the_next_ones_are_made() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(LIST, 1);
    let (give, take) = std::sync::mpsc::channel::<(usize, String)>();
    let reader = std::thread::spawn(move || {
        for (frame, expected) in take {
            let frame = unsafe { &*(frame as *const LoomFrame) };
            for _ in 0..5 {
                assert_eq!(read(frame), expected);
            }
            unsafe { loom_frame_free(frame) };
        }
    });
    for k in 0..500 {
        let now = 1.0 + f64::from(k);
        window.send(port, now, if k % 3 == 0 { "swap" } else { "grow" });
        let seen = window.update(now);
        let expected = read(unsafe { &*seen.frame });
        give.send((seen.frame as usize, expected)).unwrap();
    }
    drop(give);
    reader.join().unwrap();
    window.update(1000.0).free();
    window.close();
}

const GROWS: &str = r#"
component Page {
    event tapped(row: int)
    state n = 1
    public func more() { n += 1 }
    public func fewer() { n -= 1 }

    VStack(alignment: .center) {
        for i in range(n) { Text("row \(i)").onTap { emit tapped(i) } }
    }.justify(.center)
}
"#;

#[test]
fn a_measure_says_what_the_next_frame_has_and_gives_none_itself() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(GROWS, 0);
    window.resize(port, 200.0, f64::INFINITY);
    assert_eq!(window.measure(port, 1.0), (200.0, 20.0));
    let first = window.update(1.0);
    assert_eq!((first.port(port).width, first.port(port).height), (200.0, 20.0));
    app.woken.take();
    window.send(port, 1.1, "more");
    assert_eq!(window.measure(port, 1.1), (200.0, 40.0));
    window.send(port, 1.2, "more");
    assert_eq!(window.measure(port, 1.2), (200.0, 60.0));
    assert_eq!(window.measure(port, 1.2), (200.0, 60.0));
    assert_eq!(window.woken(), [window.root]);
    assert_eq!(first.port(port).height, 20.0);
    let second = window.update(1.3);
    assert_eq!(second.port(port).height, 60.0);
    assert_eq!(second.words(port), ["row 0", "row 1", "row 2"]);
    assert_eq!(second.changed(), [port]);
    let third = window.update(1.4);
    assert_eq!(third.frame, second.frame);
    [first, second, third].into_iter().for_each(Seen::free);
    window.close();
}

#[test]
fn a_measure_lays_out_no_other_port_and_runs_no_timer() {
    let app = App::default();
    let window = Window::open(&app);
    let ticks = r#"
component Page {
    state n = 0
    public func start() { after(1) { n = 1 } }

    VStack(alignment: .center) {
        Text("ticks \(n)")
        if n > 0 { Text("late") }
    }.justify(.center)
}
"#;
    let port = window.port(ticks, 0);
    let other = window.port(GROWS, 0);
    window.resize(port, 200.0, f64::INFINITY);
    window.resize(other, 200.0, f64::INFINITY);
    window.update(1.0).free();
    window.send(port, 1.0, "start");
    window.send(other, 1.1, "more");
    app.texts.take();
    window.resize(port, 150.0, f64::INFINITY);
    assert_eq!(window.measure(port, 9.0), (150.0, 20.0));
    assert!(app.texts.borrow().len() <= 1);
    let seen = window.update(1.2);
    assert_eq!((seen.port(port).height, seen.port(other).height), (20.0, 40.0));
    seen.free();
    let seen = window.update(2.1);
    assert_eq!(seen.port(port).height, 40.0);
    seen.free();
    window.close();
}

#[test]
fn a_row_that_a_measure_removed_takes_no_click() {
    let app = App::default();
    let window = Window::open(&app);
    let source = r#"
component Page {
    event tapped(row: int)
    state rows = [1, 2, 3]
    public func swap() { rows = [4, 5, 6] }

    VStack(alignment: .center) {
        for row in rows key row { Text("row \(row)").onTap { emit tapped(row) } }
    }.justify(.center)
}
"#;
    let port = window.port(source, 0);
    window.resize(port, 200.0, f64::INFINITY);
    window.update(1.0).free();
    let click = |now: f64| {
        for action in [LOOM_POINTER_DOWN, LOOM_POINTER_UP] {
            let mut pointer: LoomPointer = unsafe { core::mem::zeroed() };
            (pointer.action, pointer.clicks, pointer.time) = (action, 1, now);
            pointer.position = LoomPoint { x: 100.0, y: 30.0 };
            let mut result = unsafe { core::mem::zeroed() };
            let status = unsafe { loom_port_pointer(window.context, port, &pointer, &mut result) };
            assert_eq!(status, LOOM_OK, "{}", error());
        }
    };
    click(1.1);
    assert_eq!(window.events().len(), 1);
    window.send(port, 1.2, "swap");
    assert_eq!(window.measure(port, 1.2), (200.0, 60.0));
    click(1.3);
    assert!(window.events().is_empty());
    window.update(1.4).free();
    click(1.5);
    assert_eq!(window.events().len(), 1);
    window.close();
}

#[test]
fn a_port_that_waits_or_is_gone_has_no_size() {
    let app = App::default();
    let window = Window::open(&app);
    let page = converted("component Page(n: int) { Text(\"n \\(n)\") }");
    let mut port = 0;
    let mut size = LoomPoint { x: -1.0, y: -1.0 };
    let measure = |port, size: &mut LoomPoint| unsafe { loom_port_measure(window.context, port, 1.0, 1.0, size) };
    unsafe { assert_eq!(loom_port_create(window.context, window.root, page, 0, &mut port), LOOM_OK) };
    window.resize(port, f64::INFINITY, f64::INFINITY);
    assert_eq!(measure(port, &mut size), LOOM_NOT_READY);
    assert_eq!(error(), "the page needs a value for `n`");
    let seen = window.update(1.0);
    assert_eq!(seen.port(port).state, LOOM_PORT_WAITS);
    seen.free();
    window.set(port, 1.1, "n", 7);
    assert_eq!(window.measure(port, 1.1), (30.0, 20.0));
    unsafe { assert_eq!(loom_port_create(window.context, window.root, page, 0, &mut port), LOOM_OK) };
    assert_eq!((measure(port, &mut size), error().as_str()), (LOOM_NOT_READY, "the port has no size yet"));
    unsafe { assert_eq!(loom_port_free(window.context, port), LOOM_OK) };
    assert_eq!(measure(port, &mut size), LOOM_GONE);
    assert_eq!((size.x, size.y), (-1.0, -1.0));
    unsafe { loom_page_free(page) };
    window.close();
}

#[test]
fn a_text_that_only_a_measure_had_is_forgotten_with_the_next_frame() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(COUNTS, 1);
    window.resize(port, 200.0, f64::INFINITY);
    let texts = || app.texts.borrow().len();
    let held = window.update(1.0);
    let drawn = texts();
    for k in 0..9 {
        window.send(port, 2.0 + f64::from(k), "grow");
        window.measure(port, 2.0 + f64::from(k));
    }
    assert_eq!(held.words(port), ["n 1"]);
    let next = window.update(11.0);
    assert_eq!(next.words(port), ["n 10"]);
    assert_eq!(texts(), drawn + 1, "the frame that the app holds has the first");
    held.free();
    next.free();
    window.update(12.0).free();
    assert_eq!(texts(), drawn);
    window.close();
}

fn pointer(window: &Window, port: LoomPort, action: LoomPointerAction, x: f64, y: f64, now: f64) {
    let mut pointer: LoomPointer = unsafe { core::mem::zeroed() };
    (pointer.action, pointer.clicks, pointer.time) = (action, 1, now);
    pointer.position = LoomPoint { x, y };
    let mut result = unsafe { core::mem::zeroed() };
    let status = unsafe { loom_port_pointer(window.context, port, &pointer, &mut result) };
    assert_eq!(status, LOOM_OK, "{}", error());
}

#[test]
fn a_click_between_a_measure_and_its_frame_hits_what_is_on_screen() {
    let app = App::default();
    let window = Window::open(&app);
    let page = r#"
component Page {
    event tapped(row: int)
    event hovered(row: int)
    state rows = [1, 2, 3]
    public func add() { rows = [9, 1, 2, 3] }

    VStack(alignment: .center) {
        for row in rows key row {
            Text("row \(row)").onTap { emit tapped(row) }.onHover { emit hovered(row) }
        }
    }.justify(.center)
}
"#;
    let port = window.port(page, 0);
    window.resize(port, 200.0, f64::INFINITY);
    window.update(1.0).free();
    pointer(&window, port, LOOM_POINTER_MOVE, 100.0, 29.0, 1.0);
    window.events();
    window.send(port, 1.1, "add");
    assert_eq!(window.measure(port, 1.1), (200.0, 80.0));
    pointer(&window, port, LOOM_POINTER_MOVE, 100.0, 30.0, 1.2);
    assert!(window.events().is_empty());
    pointer(&window, port, LOOM_POINTER_DOWN, 100.0, 30.0, 1.2);
    pointer(&window, port, LOOM_POINTER_UP, 100.0, 30.0, 1.2);
    let second = unsafe { loom_port_at(window.context, port, 1.2, LoomPoint { x: 100.0, y: 30.0 }) };
    assert_eq!(window.events(), [format!("{port} 0 tapped 2")]);
    window.update(1.3).free();
    let moved = unsafe { loom_port_at(window.context, port, 1.3, LoomPoint { x: 100.0, y: 50.0 }) };
    assert_eq!(second, moved);
    assert_eq!(window.events(), [format!("{port} 0 hovered 2"), format!("{port} 0 hovered 1")]);
    window.close();
}

#[test]
fn a_port_measured_at_two_widths_has_the_size_of_the_last() {
    let app = App::default();
    let window = Window::open(&app);
    let page = r#"
component Page {
    state s = Frame(x: 0, y: 0, width: 0, height: 0)
    state tall = false
    public func rise() { tall = true }
    public func fall() { tall = false }

    VStack(alignment: .center) {
        Rectangle().frame(height: tall ? 30 : 20).geometry($s)
        if s.width > 250 || s.height > 25 { Text("large") } else { Text("small"); Text("small") }
    }.justify(.center)
}
"#;
    let port = window.port(page, 0);
    window.resize(port, 200.0, f64::INFINITY);
    window.update(1.0).free();
    for _ in 0..3 {
        window.resize(port, 300.0, f64::INFINITY);
        assert_eq!(window.measure(port, 2.0), (300.0, 40.0));
        window.resize(port, 200.0, f64::INFINITY);
        assert_eq!(window.measure(port, 2.0), (200.0, 60.0));
        let seen = window.update(2.0);
        assert_eq!(seen.words(port), ["small", "small"]);
        seen.free();
        window.send(port, 2.0, "rise");
        assert_eq!(window.measure(port, 2.0), (200.0, 50.0));
        window.send(port, 2.0, "fall");
        assert_eq!(window.measure(port, 2.0), (200.0, 60.0));
    }
    window.close();
}

#[test]
fn a_scroll_that_was_measured_is_sent_though_the_list_reports_its_place() {
    let app = App::default();
    let window = Window::open(&app);
    let page = r#"
component Page {
    public func top() { scroll.to("s", offset: 0, animated: false) }

    VStack(alignment: .center) {
        ScrollView {
            VStack(alignment: .center) { for i in range(40) key i { Text("row \(i)") } }
        }.id("s").frame(height: 60)
    }.justify(.center)
}
"#;
    let port = window.port(page, 0);
    window.update(1.0).free();
    let list = unsafe { loom_port_find(window.context, port, text("s")) };
    let scrolled = |now, at, rest| unsafe {
        assert_eq!(loom_port_scrolled(window.context, port, now, list, at, rest), LOOM_OK);
    };
    scrolled(1.1, 200.0, 300.0);
    window.update(1.1).free();
    window.send(port, 1.2, "top");
    window.measure(port, 1.2);
    scrolled(1.21, 220.0, 300.0);
    window.update(1.22).free();
    let event = window.event().unwrap();
    assert_eq!((event.kind, event.item, event.to), (LOOM_EVENT_SCROLL, list, 0.0));
    unsafe { loom_event_free(window.context, event) };
    window.close();
}

const HOLDS: &str = r#"
extern color card
extern image box

component Page {
    state w: number = 9
    public func widen() { w += 1 }

    VStack(alignment: .center) {
        Image(.box).id("box")
        Rectangle().background(.card).frame(width: w, height: 10)
    }.justify(.center)
}
"#;

unsafe fn size_of(context: *mut LoomContext, port: LoomPort, now: f64) -> LoomPoint {
    let mut size = LoomPoint { x: -1.0, y: -1.0 };
    assert_eq!(unsafe { loom_port_measure(context, port, now, now, &mut size) }, LOOM_OK, "{}", error());
    size
}

fn asks_again(window: &Window, port: LoomPort) {
    unsafe {
        let item = loom_port_find(window.context, port, text("box"));
        assert_eq!(loom_port_size_changed(window.context, port, item), LOOM_OK, "{}", error());
    }
}

#[test]
fn a_port_is_made_and_measured_inside_a_measure() {
    let app = App::default();
    let window = Window::open(&app);
    let page = compiled(GROWS, "");
    let inner = Rc::new(Cell::new(0));
    let (context, root, made) = (window.context, window.root, inner.clone());
    window.measuring(move |outer| unsafe {
        let mut port = made.get();
        if port == 0 {
            assert_eq!(loom_port_create(context, root, page, 7, &mut port), LOOM_OK, "{}", error());
            assert_eq!(loom_port_resize(context, port, 80.0, f64::INFINITY), LOOM_OK);
            made.set(port);
        }
        let mut update = ptr::null();
        assert_eq!(loom_port_resize(context, outer, 1.0, 1.0), LOOM_BAD_CALL);
        assert_eq!(error(), "the port waits for an answer of the app itself");
        assert_eq!(loom_port_free(context, outer), LOOM_BAD_CALL);
        assert_eq!(loom_port_find(context, outer, text("box")), 0);
        assert_eq!(loom_root_update(context, root, 1.0, 1.0, &mut update), LOOM_BAD_CALL);
        assert_eq!(loom_root_settings(context, root, &SETTINGS), LOOM_BAD_CALL);
        assert_eq!(loom_root_free(context, root), LOOM_BAD_CALL);
        assert_eq!(loom_context_locale(context), LOOM_BAD_CALL);
        assert_eq!(loom_context_free(context), LOOM_BAD_CALL);
        assert!(loom_context_next_event(context).is_null());
        size_of(context, port, 1.0).y
    });
    let outer = window.port(HOLDS, 1);
    app.woken.take();
    let first = window.update(1.0);
    let inner = inner.get();
    assert_eq!(first.ports().iter().map(|p| p.port).collect::<Vec<_>>(), [outer]);
    assert_eq!(first.items(outer)[1].frame.height, 20.0);
    assert_eq!((window.woken(), first.next), (vec![root], 1.0));

    let second = window.update(1.1);
    assert_eq!((second.changed(), second.next), (vec![inner], f64::INFINITY));
    assert_eq!((second.words(inner), second.port(inner).height), (vec!["row 0".into()], 20.0));

    window.send(inner, 1.2, "more");
    asks_again(&window, outer);
    assert_eq!(window.measure(outer, 1.2), (200.0, 100.0));
    let third = window.update(1.2);
    assert_eq!((third.items(outer)[1].frame.height, third.port(inner).height), (40.0, 40.0));
    assert_eq!(third.changed(), [outer, inner]);
    [first, second, third].into_iter().for_each(Seen::free);
    unsafe { loom_page_free(page) };
    window.close();
}

#[test]
fn what_is_changed_inside_a_measure_shows_in_the_next_update_and_wakes() {
    let app = App::default();
    let window = Window::open(&app);
    let before = window.port(COUNTS, 1);
    let outer = window.port(HOLDS, 2);
    let far_root = window.new_root();
    let page = compiled(COUNTS, "");
    let far = window.port_in(far_root, page, 3);
    unsafe { loom_page_free(page) };
    window.update(1.0).free();
    window.update_of(far_root, 1.0).free();
    app.woken.take();

    let context = window.context;
    window.measuring(move |_| unsafe {
        for port in [before, far] {
            assert_eq!(loom_port_send(context, port, 2.0, text("grow"), ptr::null(), 0), LOOM_OK, "{}", error());
            assert_ne!(loom_port_find(context, port, text("n")), 0);
            assert!(loom_port_at(context, port, 2.0, LoomPoint { x: 1.0, y: 1.0 }) != 0);
        }
        30.0
    });
    window.send(outer, 2.0, "widen");
    asks_again(&window, outer);
    app.woken.take();
    let seen = window.update(2.0);
    assert_eq!((seen.changed(), seen.words(before)), (vec![outer], vec!["n 1".into()]));
    assert_eq!((window.woken(), seen.next), (vec![window.root, far_root], 2.0));
    assert_eq!(window.events(), [format!("{before} 1 grown 2"), format!("{far} 3 grown 2")]);
    seen.free();
    let seen = window.update(2.1);
    assert_eq!((seen.changed(), seen.words(before)), (vec![before], vec!["n 2".into()]));
    seen.free();
    let seen = window.update_of(far_root, 2.1);
    assert_eq!(seen.words(far), ["n 2"]);
    seen.free();
    window.close();
}

const LISTENS: &str = r#"
extern library app { source feed(topic: string) -> int }

component Page {
    event grown(n: int)
    state n = 1
    state feed = 0 from app.feed("a")
    public func grow() { n += 1; emit grown(n) }

    Text("n \(n)")
}
"#;

#[test]
fn a_port_freed_inside_a_measure_is_gone_at_once_and_its_memory_later() {
    let app = App::default();
    let window = Window::open(&app);
    let [first, second] = [1, 2].map(|tag| window.port(LISTENS, tag));
    let outer = window.port(HOLDS, 3);
    let third = window.port(LISTENS, 4);
    let held = window.update(1.0);
    assert_eq!(app.subscribed.borrow().len(), 3);
    for port in [first, second, third] {
        window.send(port, 1.5, "grow");
    }

    let (context, state) = (window.context, ptr::from_ref(&app));
    window.measuring(move |_| unsafe {
        for port in [first, third] {
            assert_eq!(loom_port_free(context, port), LOOM_OK, "{}", error());
            assert_eq!(loom_port_free(context, port), LOOM_GONE);
            assert_eq!(loom_port_send(context, port, 2.0, text("grow"), ptr::null(), 0), LOOM_GONE);
        }
        assert!((*state).ended.borrow().is_empty());
        30.0
    });
    asks_again(&window, outer);
    app.woken.take();
    let seen = window.update(2.0);
    app.measuring.take();
    assert_eq!(app.ended.borrow().len(), 2);
    assert_eq!(seen.ports().iter().map(|p| p.port).collect::<Vec<_>>(), [second, outer]);
    assert_eq!((seen.changed(), window.woken()), (vec![second, outer], vec![window.root]));
    assert_eq!(seen.changed.iter().map(|c| c.index).collect::<Vec<_>>(), [0, 1]);
    assert_eq!((held.words(first)[0].as_str(), held.words(third)[0].as_str()), ("n 1", "n 1"));
    assert_eq!(window.events(), [format!("{second} 2 grown 2")]);
    [held, seen].into_iter().for_each(Seen::free);
    let seen = window.update(3.0);
    assert_eq!((seen.changed(), seen.next), (vec![], f64::INFINITY));
    seen.free();
    window.close();
}

#[test]
fn ports_measure_each_other_to_any_depth_but_none_that_waits() {
    let app = App::default();
    let window = Window::open(&app);
    let ports: [LoomPort; 9] = core::array::from_fn(|tag| window.port(HOLDS, tag as u64));
    for port in ports {
        window.resize(port, 200.0, f64::INFINITY);
    }
    let context = window.context;
    window.measuring(move |port| unsafe {
        let at = ports.iter().position(|&p| p == port).unwrap();
        for &waits in &ports[..=at] {
            let mut size = LoomPoint { x: 0.0, y: 0.0 };
            assert_eq!(loom_port_measure(context, waits, 1.0, 1.0, &mut size), LOOM_BAD_CALL);
        }
        ports.get(at + 1).map_or(5.0, |&next| size_of(context, next, 1.0).y)
    });
    assert_eq!(window.measure(ports[0], 1.0), (200.0, 95.0));
    let seen = window.update(1.0);
    assert_eq!(ports.map(|port| seen.port(port).height), [95.0, 85.0, 75.0, 65.0, 55.0, 45.0, 35.0, 25.0, 15.0]);
    seen.free();
    window.close();
}

const SPEAKS: &str = r#"
extern string hello

component Page(at: date) {
    VStack(alignment: .center) {
        Text(l10n("hello"))
        Text(format.number(7))
        Text(format.date(at, .relative))
    }.justify(.center)
}
"#;

fn speaking(language: &str) -> LoomEnvironment {
    LoomEnvironment { language: text(language), ..environment(&[], LOOM_ENVIRONMENT_LANGUAGE) }
}

#[test]
fn strings_and_formats_are_asked_once_for_a_context_and_a_language() {
    let app = App::default();
    let window = Window::open(&app);
    let (number, date) = (format!(":#{LOOM_FORMAT_NUMBER}"), format!(":#{LOOM_FORMAT_DATE}"));
    let said = |language: &str, what: &str| format!("{language}{what}");
    let first = window.given(window.port(SPEAKS, 1), &["at"]);
    window.update(1.0).free();
    assert_eq!(app.spoken.take(), [said("", ":hello"), number.clone(), date.clone()]);
    let second = window.given(window.port(SPEAKS, 2), &["at"]);
    let elsewhere = window.new_root();
    let other = window.given(window.port_in(elsewhere, converted(SPEAKS), 3), &["at"]);
    window.update(2.0).free();
    window.update_of(elsewhere, 2.0).free();
    assert_eq!(app.spoken.take(), [date.clone(), date.clone()], "only a date with \"Today\" is each port's own");

    unsafe {
        assert_eq!(loom_port_environment(window.context, second, &speaking("it")), LOOM_OK);
        let seen = window.update(3.0);
        assert_eq!(seen.words(second), [said("it", ":hello"), said("it", &number), said("it", &date)]);
        assert_eq!(seen.words(first), [said("", ":hello"), number.clone(), date.clone()]);
        seen.free();
        assert_eq!(app.spoken.take().len(), 3);
        assert_eq!(loom_port_environment(window.context, first, &speaking("it")), LOOM_OK);
        assert_eq!(loom_port_environment(window.context, second, ptr::null()), LOOM_OK);
        let seen = window.update(4.0);
        assert_eq!(seen.words(first)[..2], [said("it", ":hello"), said("it", &number)]);
        assert_eq!(seen.words(second)[..2], [said("", ":hello"), number.clone()]);
        seen.free();
        assert_eq!(app.spoken.take(), [said("it", &date)], "both languages are kept");

        assert_eq!(loom_context_locale(window.context), LOOM_OK);
        window.update(5.0).free();
        assert_eq!(app.spoken.take().len(), 6, "each language is asked again");
        assert_eq!(loom_port_free(window.context, first), LOOM_OK);
        assert_eq!(loom_port_free(window.context, second), LOOM_OK);
        assert_eq!(loom_port_free(window.context, other), LOOM_OK);
        window.given(window.port(SPEAKS, 4), &["at"]);
        window.update(6.0).free();
        assert_eq!(app.spoken.take(), [date], "the context keeps them when its ports are gone");
    }
    window.close();
}

#[test]
fn another_locale_counts_when_the_context_has_no_port() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.given(window.port(SPEAKS, 1), &["at"]);
    window.update(1.0).free();
    let first = app.spoken.take();
    assert_eq!(first.len(), 3);
    unsafe {
        assert_eq!(loom_port_free(window.context, port), LOOM_OK);
        assert_eq!(loom_context_locale(window.context), LOOM_OK);
    }
    window.given(window.port(SPEAKS, 2), &["at"]);
    window.update(2.0).free();
    assert_eq!(app.spoken.take(), first);
    window.close();
}

#[test]
fn a_reloaded_page_asks_in_the_language_of_its_port() {
    let app = App::default();
    let window = Window::open(&app);
    let (from, to) = (compiled(SPEAKS, "a"), compiled(&SPEAKS.replace("hello", "bye"), "b"));
    let port = window.given(window.port_in(window.root, from, 1), &["at"]);
    unsafe {
        assert_eq!(loom_root_environment(window.context, window.root, &speaking("ar")), LOOM_OK);
        window.update(1.0).free();
        app.spoken.take();
        assert_eq!(loom_root_reload(window.context, window.root, &LoomPageSwap { from, to }, 1), LOOM_OK);
        let seen = window.update(2.0);
        assert_eq!(seen.words(port)[0], "ar:bye");
        seen.free();
        assert_eq!(app.spoken.take(), ["ar:bye".to_owned(), format!("ar:#{LOOM_FORMAT_DATE}")]);
        loom_page_free(from);
        loom_page_free(to);
    }
    window.close();
}

const WORDED: &str = r#"
extern image cat

component Page {
    state on = false
    state typed = ""

    VStack(alignment: .center) {
        Text("abcd")
        Toggle($on)
        TextField($typed)
        Surface("face").frame(width: 10, height: 10)
        Image(.cat).frame(width: 10, height: 10)
        Rectangle().frame(width: 10, height: 10)
    }.justify(.center)
}
"#;

fn wording(item: &LoomItem) -> Option<(f64, String)> {
    unsafe {
        let (scale, language) = match item.kind {
            LOOM_ITEM_TEXT => ((*item.as_.text).text_scale, (*item.as_.text).language),
            LOOM_ITEM_CONTROL => ((*item.as_.control).text_scale, (*item.as_.control).language),
            LOOM_ITEM_FIELD => ((*item.as_.field).text_scale, (*item.as_.field).language),
            LOOM_ITEM_CONTENT => ((*item.as_.content).text_scale, (*item.as_.content).language),
            _ => return None,
        };
        Some((scale, string(language)))
    }
}

#[test]
fn the_text_scale_and_the_language_come_with_every_item_that_has_words() {
    let app = App::default();
    let window = Window::open(&app);
    let (plain, large) = (window.port(WORDED, 1), window.port(WORDED, 2));
    let first = window.update(1.0);
    app.worded.take();
    let parts = LOOM_ENVIRONMENT_TEXT_SCALE | LOOM_ENVIRONMENT_LANGUAGE;
    let of = |port: LoomPort, seen: &Seen| -> Vec<_> { seen.items(port).into_iter().filter_map(wording).collect() };
    unsafe {
        let set = LoomEnvironment { text_scale: 1.5, language: text("pt-BR"), ..environment(&[], parts) };
        assert_eq!(loom_port_environment(window.context, large, &set), LOOM_OK);
    }
    let second = window.update(2.0);
    assert_eq!(second.changed(), [large]);
    assert_eq!(of(plain, &second), vec![(1.0, String::new()); 4]);
    assert_eq!(of(large, &second), vec![(1.5, "pt-BR".to_owned()); 4]);
    assert_eq!(of(large, &first), vec![(1.0, String::new()); 4], "an older frame keeps its own");
    let measured = app.worded.take();
    assert!(measured.len() >= 3 && measured.iter().all(|w| *w == (1.5, "pt-BR".to_owned())), "{measured:?}");
    let widths = |seen: &Seen| {
        let items = seen.items(large);
        items.iter().find(|i| i.kind == LOOM_ITEM_TEXT).map(|i| i.frame.width)
    };
    assert_eq!((widths(&first), widths(&second)), (Some(40.0), Some(60.0)));
    first.free();
    unsafe { assert_eq!(loom_port_environment(window.context, large, ptr::null()), LOOM_OK) };
    let third = window.update(3.0);
    assert_eq!(of(large, &third), vec![(1.0, String::new()); 4]);
    assert_eq!(of(large, &second), vec![(1.5, "pt-BR".to_owned()); 4]);
    second.free();
    third.free();
    window.close();
}

#[test]
fn a_measure_already_has_the_new_text_scale() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port("component Page { Text(\"abcd\") }", 1);
    window.resize(port, f64::INFINITY, f64::INFINITY);
    window.update(1.0).free();
    assert_eq!(window.measure(port, 1.0).0, 40.0);
    let large = LoomEnvironment { text_scale: 2.0, ..environment(&[], LOOM_ENVIRONMENT_TEXT_SCALE) };
    assert_eq!(unsafe { loom_port_environment(window.context, port, &large) }, LOOM_OK);
    assert_eq!(window.measure(port, 2.0).0, 80.0);
    let seen = window.update(2.0);
    assert_eq!((seen.port(port).width, seen.items(port).into_iter().find_map(wording).unwrap().0), (80.0, 2.0));
    seen.free();
    window.close();
}

#[test]
fn an_inner_level_replaces_only_what_it_sets() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port("component Page { Text(\"a\") }", 1);
    let outer = LOOM_ENVIRONMENT_TEXT_SCALE | LOOM_ENVIRONMENT_LANGUAGE;
    let of = |now: f64| {
        let seen = window.update(now);
        let found = seen.items(port).into_iter().find_map(wording).unwrap();
        seen.free();
        found
    };
    unsafe {
        let root = LoomEnvironment { text_scale: 2.0, language: text("it"), ..environment(&[], outer) };
        assert_eq!(loom_root_environment(window.context, window.root, &root), LOOM_OK);
        assert_eq!(of(1.0), (2.0, "it".into()));
        assert_eq!(loom_port_environment(window.context, port, &speaking("de")), LOOM_OK);
        assert_eq!(of(2.0), (2.0, "de".into()));
        assert_eq!(loom_port_environment(window.context, port, &speaking("")), LOOM_OK);
        assert_eq!(of(3.0), (2.0, String::new()));
        assert_eq!(loom_root_environment(window.context, window.root, ptr::null()), LOOM_OK);
        assert_eq!(of(4.0), (1.0, String::new()));
        for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let wrong = LoomEnvironment { text_scale: scale, ..environment(&[], LOOM_ENVIRONMENT_TEXT_SCALE) };
            assert_eq!(loom_port_environment(window.context, port, &wrong), LOOM_BAD_CALL);
            assert_eq!(error(), "the text scale isn't a scale");
        }
    }
    window.close();
}

#[test]
fn other_assets_change_every_frame_and_all_images_and_texts() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(WORDED, 1);
    let empty = window.new_root();
    let first = window.update(1.0);
    window.update_of(empty, 1.0).free();
    window.woken();
    let colors = [color("text", 0xff00_0000), color("card", 0xffee_eeee)];
    unsafe {
        let set = LoomEnvironment { assets: 7, ..environment(&colors, 0) };
        assert_eq!(loom_context_environment(window.context, &set), LOOM_OK);
        assert_eq!(window.woken().len(), 2);
        let seen = window.update(2.0);
        assert_eq!(((*first.frame).assets, (*seen.frame).assets), (0, 7));
        let changes = seen.changed.iter().find(|c| c.port == port).unwrap();
        let changes = core::slice::from_raw_parts(changes.changes, changes.change_count);
        let items = seen.items(port);
        for (at, item) in items.iter().enumerate() {
            let is_changed = changes.iter().any(|c| c.index as usize == at && c.what & LOOM_CHANGE_CONTENT != 0);
            let uses_assets = !matches!(item.kind, LOOM_ITEM_GROUP | LOOM_ITEM_PATH);
            assert_eq!(is_changed, uses_assets, "item {at}, a {}", item.kind);
        }
        seen.free();
        let other = window.update_of(empty, 2.0);
        assert_eq!((*other.frame).assets, 7);
        other.free();
        first.free();
        window.woken();
        let inner = LoomEnvironment { assets: 9, ..environment(&[], 0) };
        assert_eq!(loom_port_environment(window.context, port, &inner), LOOM_OK);
        let seen = window.update(3.0);
        assert_eq!((*seen.frame).assets, 7, "it is the context's");
        seen.free();
    }
    window.close();
}

fn reader(reads_app: bool, reads_active: bool) -> *mut LoomPage {
    let wide = if reads_app { "env.bubbleWidth" } else { "10" };
    let front = if reads_active { "env.active" } else { "false" };
    converted(&format!(
        "environment bubbleWidth: number = 10
        component Page {{
            VStack(alignment: .center) {{
                Rectangle().frame(width: {wide}, height: 5)
                Text(\"\\({front})\")
            }}.justify(.center)
        }}"
    ))
}

#[test]
fn a_page_reads_the_values_of_its_app_and_whether_its_window_is_in_front() {
    let app = App::default();
    let window = Window::open(&app);
    let page = reader(true, true);
    let (a, b) = (window.port_in(window.root, page, 1), window.port_in(window.root, page, 2));
    let read = |port: LoomPort, seen: &Seen| (seen.items(port)[1].frame.width, seen.words(port)[0].clone());
    let seen = window.update(1.0);
    assert_eq!(read(a, &seen), (10.0, "true".into()));
    seen.free();
    window.woken();
    unsafe {
        let field = |value: LoomValue| LoomField { name: text("bubbleWidth"), value };
        let set = |port: LoomPort, fields: &[LoomField]| {
            let set = LoomEnvironment { values: fields.as_ptr(), value_count: fields.len(), ..environment(&[], 0) };
            loom_port_environment(window.context, port, &set)
        };
        assert_eq!(set(b, &[field(int(30)), LoomField { name: text("other"), value: int(1) }]), LOOM_OK);
        let seen = window.update(2.0);
        assert_eq!((read(a, &seen).0, read(b, &seen).0), (10.0, 30.0));
        seen.free();
        window.woken();

        let wide = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text("wide") } };
        assert_eq!(set(b, &[field(wide)]), LOOM_BAD_CALL);
        let said = "changed: the environment gives a string for `bubbleWidth`, which is a number in the page";
        assert_eq!(error(), said);
        let fields = [field(wide)];
        let outer = LoomEnvironment { values: fields.as_ptr(), value_count: 1, ..environment(&[], 0) };
        assert_eq!(loom_root_environment(window.context, window.root, &outer), LOOM_BAD_CALL);
        assert!(window.woken().is_empty());
        let seen = window.update(3.0);
        assert_eq!((read(a, &seen).0, read(b, &seen).0), (10.0, 30.0), "nothing changed");
        seen.free();

        let behind = LoomRootSettings { active: false, ..SETTINGS };
        assert_eq!(loom_root_settings(window.context, window.root, &behind), LOOM_OK);
        assert_eq!(window.woken(), [window.root]);
        let seen = window.update(4.0);
        assert_eq!(read(b, &seen), (30.0, "false".into()));
        seen.free();
        loom_page_free(page);
    }
    window.close();
}

const OWN: &str = "component Main {
    state was = once(\"\\(env.scale) \\(env.textScale)\")
    VStack {
        Text(\"\\(env.dark) \\(env.rightToLeft) \\(env.highContrast) \\(env.powerSaving) \\(env.active)\")
        Text(\"\\(env.scale) \\(env.textScale), once \\(was)\")
    }
}";

#[test]
fn a_page_reads_the_engine_s_values_of_the_nearest_level() {
    let app = App::default();
    let mut window = Window::open(&app);
    let (context, page) = (window.context, converted(OWN));
    let settings = |scale: f64, active: bool| LoomRootSettings { scale, active, ..SETTINGS };
    let colors = [color("text", 0xff00_0000)];
    unsafe {
        let set = environment(&colors, LOOM_ENVIRONMENT_DARK | LOOM_ENVIRONMENT_RIGHT_TO_LEFT);
        assert_eq!(loom_context_environment(context, &set), LOOM_OK, "{}", error());
        assert_eq!(loom_root_create(context, &settings(1.5, true), &mut window.root), LOOM_OK);
        let (a, b) = (window.port_in(window.root, page, 1), window.port_in(window.root, page, 2));
        let read = |now: f64| {
            let seen = window.update(now);
            let read = (seen.words(a), seen.words(b));
            seen.free();
            read
        };
        let words = |flags: &str, sizes: &str| vec![flags.to_owned(), format!("{sizes}, once 1.5 1")];
        let first = words("true true false false true", "1.5 1");
        assert_eq!(read(1.0), (first.clone(), first.clone()));

        let parts = LOOM_ENVIRONMENT_DARK | LOOM_ENVIRONMENT_HIGH_CONTRAST | LOOM_ENVIRONMENT_TEXT_SCALE;
        let set = LoomEnvironment { dark: false, high_contrast: true, text_scale: 2.0, ..environment(&[], parts) };
        assert_eq!(loom_port_environment(context, b, &set), LOOM_OK, "{}", error());
        let inner = words("false true true false true", "1.5 2");
        assert_eq!(read(2.0), (first, inner.clone()));

        let parts = LOOM_ENVIRONMENT_RIGHT_TO_LEFT | LOOM_ENVIRONMENT_POWER_SAVING | LOOM_ENVIRONMENT_TEXT_SCALE;
        let set =
            LoomEnvironment { right_to_left: false, power_saving: true, text_scale: 1.25, ..environment(&[], parts) };
        assert_eq!(loom_root_environment(context, window.root, &set), LOOM_OK, "{}", error());
        let outer = words("true false false true true", "1.5 1.25");
        assert_eq!(read(3.0), (outer, words("false false true true true", "1.5 2")));

        assert_eq!(loom_root_environment(context, window.root, ptr::null()), LOOM_OK);
        let parts = LOOM_ENVIRONMENT_RIGHT_TO_LEFT | LOOM_ENVIRONMENT_TEXT_SCALE;
        let set = LoomEnvironment { text_scale: 1.75, ..environment(&colors, parts) };
        assert_eq!(loom_context_environment(context, &set), LOOM_OK, "{}", error());
        assert_eq!(read(4.0), (words("false true false false true", "1.5 1.75"), inner));

        assert_eq!(loom_root_settings(context, window.root, &settings(2.0, false)), LOOM_OK);
        let last = words("false true false false false", "2 1.75");
        assert_eq!(read(5.0), (last, words("false true true false false", "2 2")));
        loom_page_free(page);
    }
    window.close();
}

const ROOMS: &str = "environment gap: number = 4
    environment menuBelow: bool = false
    component Main {
        state words = \"\"
        state count = 0
        public func more() { count += 1 }
        VStack {
            if !env.menuBelow { Text(\"menu above\").transition(.fade).id(\"menu\") }
            Text(\"\\(env.gap) \\(count)\").transition(.fade)
            TextField($words).id(\"words\")
            ScrollView {
                VStack { for i in range(40) key i { Text(\"row \\(i)\").frame(height: 20) } }
            }.frame(height: 60).id(\"rows\")
            if env.menuBelow { Text(\"menu below\").transition(.fade).id(\"menu\") }
        }
    }";

struct Skin<'a>(&'a Window<'a>);

impl Skin<'_> {
    fn on(&self, port: Option<LoomPort>, fields: &[(&str, LoomValue)]) {
        let (context, root) = (self.0.context, self.0.root);
        let fields: Vec<_> = fields.iter().map(|&(name, value)| LoomField { name: text(name), value }).collect();
        let set = LoomEnvironment { values: fields.as_ptr(), value_count: fields.len(), ..environment(&[], 0) };
        let status = match port {
            Some(port) => unsafe { loom_port_environment(context, port, &set) },
            None => unsafe { loom_root_environment(context, root, &set) },
        };
        assert_eq!(status, LOOM_OK, "{}", error());
    }
}

fn truth(boolean: bool) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean } }
}

#[test]
fn a_declared_value_comes_from_the_nearest_level_that_gives_it() {
    let app = App::default();
    let window = Window::open(&app);
    let page = converted(ROOMS);
    let (a, b) = (window.port_in(window.root, page, 1), window.port_in(window.root, page, 2));
    let skin = Skin(&window);
    let read = |now: f64| {
        let seen = window.update(now);
        let read = [a, b].map(|port| seen.words(port)[..2].join(", "));
        seen.free();
        read
    };
    let default = "menu above, 4 0";
    assert_eq!(read(1.0), [default, default]);
    let colors = [color("text", 0xff00_0000)];
    let outer = [LoomField { name: text("gap"), value: int(5) }];
    let set = LoomEnvironment { values: outer.as_ptr(), value_count: 1, ..environment(&colors, 0) };
    assert_eq!(unsafe { loom_context_environment(window.context, &set) }, LOOM_OK, "{}", error());
    assert_eq!(read(2.0), ["menu above, 5 0"; 2]);
    skin.on(Some(b), &[("menuBelow", truth(true))]);
    assert_eq!(read(3.0), ["menu above, 5 0", "5 0, row 0"]);
    skin.on(None, &[("gap", int(6)), ("unknown", int(1))]);
    assert_eq!(read(4.0), ["menu above, 6 0", "6 0, row 0"]);
    skin.on(Some(b), &[("gap", int(7))]);
    assert_eq!(read(5.0), ["menu above, 6 0", "menu above, 7 0"]);
    assert_eq!(unsafe { loom_port_environment(window.context, b, ptr::null()) }, LOOM_OK);
    skin.on(None, &[]);
    assert_eq!(read(6.0), ["menu above, 5 0"; 2]);
    unsafe { loom_page_free(page) };
    window.close();
}

#[test]
fn what_stands_outside_of_an_if_keeps_all_when_the_environment_changes() {
    for level in 0..2 {
        let app = App::default();
        let window = Window::open(&app);
        let context = window.context;
        let page = converted(ROOMS);
        let port = window.port_in(window.root, page, 1);
        let skin = Skin(&window);
        let set = |below: bool| skin.on((level == 1).then_some(port), &[("menuBelow", truth(below))]);
        let find = |name: &str| unsafe { loom_port_find(context, port, text(name)) };
        window.update(1.0).free();
        let (field, rows) = (find("words"), find("rows"));
        let mut focused = 0;
        unsafe {
            let status = loom_port_focus(context, port, 1.1, LOOM_FOCUS_ITEM, field, LOOM_NO_INDEX, &mut focused);
            assert_eq!((status, focused), (LOOM_OK, field), "{}", error());
            assert_eq!(loom_port_scrolled(context, port, 1.2, rows, 400.0, 400.0), LOOM_OK);
        }
        window.send(port, 1.3, "more");
        let before = window.update(1.3);
        assert!(before.words(port).contains(&"row 20".to_owned()), "{:?}", before.words(port));
        while let Some(event) = window.event() {
            unsafe { loom_event_free(context, event) };
        }
        for (now, below) in [(2.0, true), (3.0, false), (4.0, true)] {
            set(below);
            let seen = window.update(now);
            let menu = seen.named(port, "menu");
            assert_eq!(menu.len(), 1, "the other menu is gone at once");
            let words = if below { "menu below" } else { "menu above" };
            assert!(seen.words(port).contains(&words.to_owned()), "{:?}", seen.words(port));
            assert!(seen.words(port).contains(&"4 1".to_owned()), "the state stays");
            assert!(seen.items(port).iter().all(|item| item.animation_count == 0), "nothing plays");
            assert_eq!((seen.port(port).focused, find("words"), find("rows")), (field, field, rows));
            let shown = |seen: &Seen| -> Vec<_> {
                seen.words(port).into_iter().filter(|words| words.starts_with("row")).collect()
            };
            assert_eq!(shown(&seen), shown(&before), "the same rows");
            assert!(window.event().is_none(), "nothing scrolls");
            seen.free();
        }
        before.free();
        unsafe { loom_page_free(page) };
        window.close();
    }
}

#[test]
fn a_page_that_reads_a_value_as_another_kind_does_not_open() {
    let app = App::default();
    let window = Window::open(&app);
    let (plain, reads) = (reader(false, false), reader(true, false));
    let port = window.port_in(window.root, plain, 1);
    window.update(1.0).free();
    let wide = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text("wide") } };
    let fields = [LoomField { name: text("bubbleWidth"), value: wide }];
    let said = "changed: the environment gives a string for `bubbleWidth`, which is a number in the page";
    unsafe {
        let set = LoomEnvironment { values: fields.as_ptr(), value_count: 1, ..environment(&[], 0) };
        assert_eq!(loom_root_environment(window.context, window.root, &set), LOOM_OK, "no page reads it");
        let mut other = 0;
        assert_eq!(loom_port_create(window.context, window.root, reads, 2, &mut other), LOOM_BAD_PAGE);
        assert_eq!((error().as_str(), other), (said, 0));
        let swap = LoomPageSwap { from: plain, to: reads };
        assert_eq!(loom_root_reload(window.context, window.root, &swap, 1), LOOM_BAD_PAGE);
        assert_eq!(error(), said);
        let seen = window.update(2.0);
        assert_eq!(seen.port(port).state, LOOM_PORT_READY);
        seen.free();
        loom_page_free(plain);
        loom_page_free(reads);
    }
    window.close();
}

#[test]
fn a_value_that_does_not_fit_its_declared_type_is_refused_with_its_place() {
    let app = App::default();
    let window = Window::open(&app);
    let page = converted(
        "enum Kind { plain, cups(int) }
        environment steps: [int] = [1]
        environment kind: Kind = .plain
        environment wide: number? = 4
        component Main { Text(\"\\(env.steps[0]) \\(env.kind == .plain) \\(env.wide == nil)\") }",
    );
    let port = window.port_in(window.root, page, 1);
    let read = |now: f64| {
        let seen = window.update(now);
        let words = seen.words(port)[0].clone();
        seen.free();
        words
    };
    let number = |n: f64| LoomValue { kind: LOOM_VALUE_NUMBER, as_: LoomValueAs { number: n } };
    let word = |of: &'static str| LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text(of) } };
    let set = |name: &'static str, value: LoomValue| {
        let fields = [LoomField { name: text(name), value }];
        let set = LoomEnvironment { values: fields.as_ptr(), value_count: 1, ..environment(&[], 0) };
        unsafe { loom_port_environment(window.context, port, &set) }
    };
    let items = |items: &[LoomValue]| LoomValue {
        kind: LOOM_VALUE_ITEMS,
        as_: LoomValueAs { items: LoomValueItems { data: items.as_ptr(), size: items.len() } },
    };
    let cups = [
        LoomField { name: text("$enum"), value: word("Kind") },
        LoomField { name: text("$case"), value: word("cups") },
        LoomField { name: text("$payload"), value: int(3) },
    ];
    let cups = LoomValue {
        kind: LOOM_VALUE_RECORD,
        as_: LoomValueAs { record: LoomValueRecord { data: cups.as_ptr(), size: cups.len() } },
    };
    assert_eq!(read(1.0), "1 true false");
    assert_eq!(set("wide", LoomValue { kind: LOOM_VALUE_NONE, as_: LoomValueAs { integer: 0 } }), LOOM_OK);
    assert_eq!(read(2.0), "1 true true");
    assert_eq!(set("kind", cups), LOOM_OK);
    assert_eq!(read(3.0), "1 false false");
    assert_eq!(set("steps", items(&[number(2.0)])), LOOM_OK);
    assert_eq!(read(4.0), "2 true false");
    assert_eq!(set("steps", items(&[int(1), number(2.5)])), LOOM_BAD_CALL);
    assert_eq!(error(), "changed: the environment gives 2.5 for `steps[1]`, which is a whole number in the page");
    assert_eq!(read(5.0), "2 true false", "nothing changed");
    unsafe { loom_page_free(page) };
    window.close();
}

const ANIMATED: &str = r#"
extern color card

component Page {
    state on = false
    public func turn() { on = true }

    VStack(alignment: .center) {
        Rectangle().background(.card).frame(width: 10, height: 5).animation(.linear(1), for: .all).id("own")
        Rectangle().background(.card).frame(width: 10, height: 5).id("plain")
        if on { Rectangle().frame(width: 5, height: 5).transition(.fade).id("new") }
        Spacer()
    }.justify(.center)
}
"#;

fn animated(seen: &Seen, port: LoomPort) -> Vec<(String, LoomProperty)> {
    let items = seen.items(port).into_iter().filter(|i| i.animation_count > 0);
    items.map(|i| (string(i.name), unsafe { (*i.animations).property })).collect()
}

#[test]
fn only_what_has_an_animation_moves_when_the_environment_changes() {
    animates_in_an_environment(false);
    animates_in_an_environment(true);
}

fn animates_in_an_environment(holds: bool) {
    let app = App::default();
    let window = Window::open(&app);
    let page = compiled(ANIMATED, "animated");
    let port = window.port_in(window.root, page, 1);
    window.update(1.0).free();
    let set = |card: LoomColor| {
        let colors = [color("card", card)];
        assert_eq!(unsafe { loom_root_environment(window.context, window.root, &environment(&colors, 0)) }, LOOM_OK);
    };
    let mut held = Vec::new();
    let mut end = |seen: Seen| if holds { held.push(seen) } else { seen.free() };
    let own = || vec![("own".to_owned(), LOOM_PROPERTY_BACKGROUND)];

    set(0xff00_0000);
    window.send(port, 2.0, "turn");
    let seen = window.update(2.0);
    assert_eq!(animated(&seen, port), own());
    assert!(seen.items(port).iter().any(|i| string(i.name) == "new"));
    assert_eq!(seen.port(port).moving_until, 3.0);
    end(seen);
    end(window.update(4.0));

    set(0xff11_1111);
    window.resize(port, 180.0, 100.0);
    let seen = window.update(5.0);
    assert_eq!(animated(&seen, port), []);
    end(seen);

    set(0xff22_2222);
    unsafe {
        let swap = LoomPageSwap { from: page, to: page };
        assert_eq!(loom_root_reload(window.context, window.root, &swap, 1), LOOM_OK, "{}", error());
    }
    set(0xff33_3333);
    let seen = window.update(6.0);
    assert_eq!(animated(&seen, port), []);
    end(seen);

    set(0xff44_4444);
    window.measure(port, 7.0);
    let seen = window.update(7.0);
    assert_eq!(animated(&seen, port), own());
    end(seen);
    held.into_iter().for_each(Seen::free);
    unsafe { loom_page_free(page) };
    window.close();
}

fn matched(on: bool, body: &str) -> String {
    format!(
        "extern image box\n\ncomponent Page {{\n    event open()\n    state on = {on}\n    \
         public func turn() {{ on = !on }}\n    \
         public func glide() {{ withAnimation(.easeOut(1)) {{ on = !on }} }}\n    \
         public func touch() {{ withAnimation(.easeOut(1)) {{ emit open() }} }}\n{body}\n}}\n"
    )
}

const TILE: &str = r#"
VStack {
    Rectangle().frame(width: 10, height: 30)
    if on { Rectangle().frame(width: 40, height: 20).matchedGeometry("photo").id("photo") }
}.justify(.center)
"#;
const VIEWER: &str = r#"
VStack {
    Rectangle().frame(width: 10, height: 5)
    if on {
        Rectangle().frame(width: 100, height: 80).matchedGeometry("photo").animation(.easeOut(1), for: .all).id("photo")
    }
}.justify(.center)
"#;

const TILE_AT: [f64; 4] = [0.0, 55.0, 40.0, 20.0];
const VIEWER_AT: [f64; 4] = [0.0, 12.0, 100.0, 80.0];

impl Seen {
    fn named(&self, port: LoomPort, name: &str) -> Vec<&LoomItem> {
        self.items(port).into_iter().filter(|i| string(i.name) == name).collect()
    }

    fn flight(&self, port: LoomPort, to: [f64; 4]) -> Option<[f64; 4]> {
        let [item] = self.named(port, "photo")[..] else { panic!("no single photo") };
        let animations = if item.animation_count == 0 {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(item.animations, item.animation_count) }
        };
        let frame = animations.iter().find(|a| a.property == LOOM_PROPERTY_FRAME)?;
        let by = unsafe { (*frame.keys).value };
        Some(core::array::from_fn(|k| to[k] + by[k]))
    }
}

impl Window<'_> {
    fn surround(&self, parts: LoomEnvironmentParts) {
        let colors = [color("text", 0xff00_0000), color("card", 0xffee_eeee)];
        let environment = LoomEnvironment { power_saving: true, ..environment(&colors, parts) };
        assert_eq!(unsafe { loom_context_environment(self.context, &environment) }, LOOM_OK, "{}", error());
    }

    fn put(&self, port: LoomPort, x: f64, y: f64) {
        let mut corners = self.app.corners.borrow_mut();
        corners.retain(|c| c.0 != port);
        corners.push((port, LoomPoint { x, y }));
    }

    fn located(&self) -> Vec<LoomPort> {
        self.app.located.take()
    }

    fn free(&self, port: LoomPort) {
        assert_eq!(unsafe { loom_port_free(self.context, port) }, LOOM_OK, "{}", error());
    }

    fn show(&self, port: LoomPort, shown: bool) {
        assert_eq!(unsafe { loom_port_show(self.context, port, shown) }, LOOM_OK, "{}", error());
    }
}

#[test]
fn an_item_flies_from_a_port_that_is_freed_or_hidden_to_a_new_one() {
    for is_freed in [true, false] {
        let app = App::default();
        let window = Window::open(&app);
        let tiles = window.port(&matched(true, TILE), 1);
        window.put(tiles, 300.0, 200.0);
        window.update(1.0).free();
        assert!(window.located().is_empty(), "nothing goes or comes");
        if is_freed {
            window.free(tiles)
        } else {
            window.show(tiles, false)
        }
        assert_eq!(window.located(), [tiles], "asked inside the call");
        let viewer = window.port(&matched(true, VIEWER), 2);
        window.put(viewer, 100.0, 50.0);
        let seen = window.update(2.0);
        assert_eq!(window.located(), [viewer]);
        let from = [200.0, 205.0, 40.0, 20.0];
        assert_eq!(seen.flight(viewer, VIEWER_AT), Some(from));
        assert_eq!((seen.port(viewer).moving_until, seen.port(viewer).flying_until), (3.0, 3.0));
        seen.free();
        let still = window.update(4.0);
        assert!(window.located().is_empty());
        assert!(still.port(viewer).flying_until < 4.0);
        still.free();
        window.close();
    }
}

#[test]
fn an_item_flies_between_ports_that_both_stay_in_either_order() {
    for comes_first in [false, true] {
        let app = App::default();
        let window = Window::open(&app);
        let sources = [matched(true, TILE), matched(false, VIEWER)];
        let mut ports = [0, 1].map(|k| window.port(&sources[k ^ usize::from(comes_first)], k as u64));
        if comes_first {
            ports.reverse();
        }
        let [tiles, viewer] = ports;
        window.put(tiles, 300.0, 200.0);
        window.put(viewer, 100.0, 50.0);
        window.update(1.0).free();
        let photo = unsafe { loom_port_find(window.context, tiles, text("photo")) };
        window.send(tiles, 2.0, "glide");
        window.send(viewer, 2.0, "turn");
        window.woken();
        let seen = window.update(2.0);
        assert!(window.woken().is_empty(), "an update never wakes the app");
        let mut located = window.located();
        located.sort_unstable();
        assert_eq!(located, [tiles.min(viewer), tiles.max(viewer)]);
        let from = [200.0, 205.0, 40.0, 20.0];
        assert_eq!(seen.flight(viewer, VIEWER_AT), Some(from));
        assert!(seen.named(tiles, "photo").is_empty(), "it leaves at once");
        let left = seen.changed.iter().find(|c| c.port == tiles).unwrap();
        assert_eq!(unsafe { core::slice::from_raw_parts(left.removed, left.removed_count) }, [photo]);
        assert!(seen.port(tiles).flying_until < 2.0);
        seen.free();

        window.send(tiles, 2.5, "glide");
        window.send(viewer, 2.5, "turn");
        let back = window.update(2.5);
        let from = back.flight(tiles, TILE_AT).unwrap();
        assert!(from[0] < 0.0 && from[0] > -200.0 && from[2] > 40.0 && from[2] < 100.0, "from its flight: {from:?}");
        back.free();
        window.close();
    }
}

#[test]
fn an_item_flies_back_to_a_port_that_is_shown_again() {
    let app = App::default();
    let window = Window::open(&app);
    let source = matched(true, &VIEWER.replace("width: 100", "width: 60"));
    let (list, page) = (window.port(&source, 1), window.port(&matched(true, VIEWER), 2));
    window.put(list, 0.0, 0.0);
    window.put(page, 100.0, 50.0);
    window.show(list, false);
    window.show(page, false);
    window.show(list, true);
    window.update(1.0).free();
    window.show(list, false);
    window.show(page, true);
    let there = window.update(2.0);
    assert_eq!(there.flight(page, VIEWER_AT), Some([-100.0, -38.0, 60.0, 80.0]));
    there.free();
    window.free(page);
    window.show(list, true);
    window.resize(list, 210.0, 100.0);
    let back = window.update(2.5);
    let from = back.flight(list, [0.0, 12.0, 60.0, 80.0]).unwrap();
    assert!(from[0] > 0.0 && from[0] < 100.0 && from[2] > 60.0 && from[2] < 100.0, "where it is at 2.5: {from:?}");
    back.free();
    window.close();
}

#[test]
fn a_hidden_port_that_is_shown_before_the_update_flies_nothing() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(&matched(true, VIEWER), 1);
    window.put(port, 0.0, 0.0);
    window.update(1.0).free();
    window.show(port, false);
    window.show(port, true);
    window.located();
    let seen = window.update(2.0);
    assert!(window.located().is_empty());
    assert_eq!(seen.flight(port, VIEWER_AT), None);
    seen.free();
    window.close();
}

#[test]
fn a_place_is_forgotten_in_the_next_update_of_the_root() {
    let app = App::default();
    let window = Window::open(&app);
    let tiles = window.port(&matched(true, TILE), 1);
    window.put(tiles, 0.0, 0.0);
    window.update(1.0).free();
    window.free(tiles);
    window.update(1.1).free();
    let viewer = window.port(&matched(true, VIEWER), 2);
    window.put(viewer, 0.0, 0.0);
    let seen = window.update(1.2);
    assert_eq!(seen.flight(viewer, VIEWER_AT), None);
    seen.free();
    window.close();
}

#[test]
fn without_a_place_an_item_comes_and_goes_as_any_other() {
    for (knows_tiles, knows_viewer) in [(true, false), (false, true)] {
        let app = App::default();
        let window = Window::open(&app);
        let (tiles, viewer) = (window.port(&matched(true, TILE), 1), window.port(&matched(false, VIEWER), 2));
        if knows_tiles {
            window.put(tiles, 0.0, 0.0);
        }
        if knows_viewer {
            window.put(viewer, 0.0, 0.0);
        }
        window.update(1.0).free();
        window.send(tiles, 2.0, "glide");
        window.send(viewer, 2.0, "turn");
        let seen = window.update(2.0);
        assert_eq!(seen.flight(viewer, VIEWER_AT), None);
        let [leaves] = seen.named(tiles, "photo")[..] else { panic!("it plays its exit") };
        assert_ne!(leaves.flags & LOOM_IS_LEAVING, 0);
        seen.free();
        window.close();
    }
}

#[test]
fn an_item_that_another_port_still_shows_does_not_fly() {
    let app = App::default();
    let window = Window::open(&app);
    let (tiles, viewer) = (window.port(&matched(true, TILE), 1), window.port(&matched(false, VIEWER), 2));
    window.put(tiles, 0.0, 0.0);
    window.put(viewer, 0.0, 0.0);
    window.update(1.0).free();
    window.send(viewer, 2.0, "glide");
    let seen = window.update(2.0);
    assert_eq!((seen.flight(viewer, VIEWER_AT), seen.named(tiles, "photo").len()), (None, 1));
    assert!(window.located().is_empty());
    seen.free();
    window.close();
}

#[test]
fn a_flight_takes_the_curve_of_the_port_that_the_item_leaves_when_its_own_page_gives_none() {
    let app = App::default();
    let window = Window::open(&app);
    let tiles = window.port(&matched(true, TILE), 1);
    window.put(tiles, 0.0, 0.0);
    window.update(1.0).free();
    for (name, flies) in [("touch", true), ("turn", false)] {
        window.send(tiles, 2.0, name);
        window.show(tiles, false);
        let other = window.port(&matched(true, TILE), 2);
        window.put(other, 0.0, 10.0);
        let seen = window.update(2.0);
        assert_eq!(seen.flight(other, VIEWER_AT).is_some(), flies, "{name}");
        seen.free();
        window.free(other);
        window.show(tiles, true);
        window.update(9.0).free();
    }
    window.events();
    window.close();
}

fn boxed() -> String {
    VIEWER.replace("    if on", "    Image(.box).id(\"box\").frame(width: 3)\n    if on")
}

fn widening() -> String {
    let page = matched(true, &TILE.replace("width: 10,", "width: w,"));
    page.replace("state on", "state w: number = 10\n    public func widen() { w += 1 }\n    state on")
}

fn once(act: impl Fn() + 'static) -> impl Fn(LoomPort) -> f64 {
    let is_done = Cell::new(false);
    move |_| {
        if !is_done.replace(true) {
            act();
        }
        30.0
    }
}

fn leaves(context: *mut LoomContext, port: LoomPort, is_freed: bool) {
    let status = unsafe { if is_freed { loom_port_free(context, port) } else { loom_port_show(context, port, false) } };
    assert_eq!(status, LOOM_OK, "{}", error());
}

#[test]
fn a_flight_to_a_port_that_is_hidden_before_its_turn_never_plays() {
    let app = App::default();
    let window = Window::open(&app);
    let (tiles, holds) = (window.port(&matched(true, TILE), 1), window.port(HOLDS, 2));
    let viewer = window.port(&matched(false, VIEWER), 3);
    window.put(tiles, 300.0, 200.0);
    window.put(viewer, 100.0, 50.0);
    window.update(1.0).free();
    window.send(tiles, 2.0, "turn");
    window.send(viewer, 2.0, "turn");
    asks_again(&window, holds);
    let context = window.context;
    window.measuring(once(move || leaves(context, viewer, false)));
    window.update(2.0).free();
    assert_eq!(window.located(), [viewer, tiles]);
    window.show(viewer, true);
    let seen = window.update(50.0);
    assert_eq!(seen.flight(viewer, VIEWER_AT), None);
    assert!(window.located().is_empty());
    seen.free();
    window.close();
}

#[test]
fn an_item_that_was_given_away_is_not_kept_when_its_port_leaves_before_its_turn() {
    for is_freed in [true, false] {
        let app = App::default();
        let window = Window::open(&app);
        let (holds, tiles) = (window.port(HOLDS, 1), window.port(&matched(true, TILE), 2));
        let viewer = window.port(&matched(false, VIEWER), 3);
        window.put(tiles, 300.0, 200.0);
        window.put(viewer, 100.0, 50.0);
        window.update(1.0).free();
        window.send(tiles, 2.0, "turn");
        window.send(viewer, 2.0, "turn");
        asks_again(&window, holds);
        let context = window.context;
        window.measuring(once(move || leaves(context, tiles, is_freed)));
        let seen = window.update(2.0);
        assert!(seen.flight(viewer, VIEWER_AT).is_some());
        assert_eq!(window.located(), [viewer, tiles]);
        let third = window.port(&matched(true, VIEWER), 4);
        window.put(third, 0.0, 0.0);
        let next = window.update(2.1);
        assert_eq!(next.flight(third, VIEWER_AT), None);
        assert!(window.located().is_empty());
        seen.free();
        next.free();
        window.close();
    }
}

#[test]
fn an_item_flies_once_from_a_port_that_leaves_while_another_is_laid_out() {
    for is_freed in [true, false] {
        for goes in [true, false] {
            let app = App::default();
            let window = Window::open(&app);
            let (tiles, viewer) = (window.port(&widening(), 1), window.port(&matched(false, &boxed()), 2));
            window.put(tiles, 300.0, 200.0);
            window.put(viewer, 100.0, 50.0);
            window.update(1.0).free();
            window.send(tiles, 2.0, if goes { "turn" } else { "widen" });
            window.send(viewer, 2.0, "turn");
            asks_again(&window, viewer);
            let context = window.context;
            window.measuring(once(move || leaves(context, tiles, is_freed)));
            let seen = window.update(2.0);
            let is_asked_once = window.located() == [tiles, viewer];
            assert!(is_asked_once, "{is_freed} {goes}");
            assert_eq!(seen.flight(viewer, VIEWER_AT).map(|f| [f[0], f[2], f[3]]), Some([200.0, 40.0, 20.0]));
            let third = window.port(&matched(true, VIEWER), 4);
            window.put(third, 0.0, 0.0);
            let next = window.update(2.1);
            assert_eq!(next.flight(third, VIEWER_AT), None);
            seen.free();
            next.free();
            window.close();
        }
    }
}

#[test]
fn a_place_kept_while_ports_are_laid_out_lasts_until_the_next_update() {
    let app = App::default();
    let window = Window::open(&app);
    let (tiles, holds) = (window.port(&widening(), 1), window.port(&matched(false, &boxed()), 2));
    window.put(tiles, 300.0, 200.0);
    window.put(holds, 0.0, 0.0);
    window.update(1.0).free();
    window.send(tiles, 2.0, "widen");
    asks_again(&window, holds);
    let context = window.context;
    window.measuring(once(move || leaves(context, tiles, false)));
    window.update(2.0).free();
    let viewer = window.port(&matched(true, VIEWER), 3);
    window.put(viewer, 100.0, 50.0);
    let seen = window.update(2.1);
    assert!(seen.flight(viewer, VIEWER_AT).is_some());
    seen.free();
    window.free(viewer);
    window.update(2.2).free();
    let late = window.port(&matched(true, VIEWER), 4);
    window.put(late, 0.0, 0.0);
    let seen = window.update(2.3);
    assert_eq!(seen.flight(late, VIEWER_AT), None);
    seen.free();
    window.close();
}

#[test]
fn nothing_flies_from_a_port_that_is_shown_again_while_another_is_laid_out() {
    let app = App::default();
    let window = Window::open(&app);
    let (list, viewer) = (window.port(&matched(true, TILE), 1), window.port(&matched(false, &boxed()), 2));
    window.put(list, 300.0, 200.0);
    window.put(viewer, 100.0, 50.0);
    window.update(1.0).free();
    window.show(list, false);
    window.send(viewer, 2.0, "turn");
    asks_again(&window, viewer);
    let context = window.context;
    window.measuring(once(move || assert_eq!(unsafe { loom_port_show(context, list, true) }, LOOM_OK)));
    let seen = window.update(2.0);
    assert_eq!(seen.named(list, "photo").len(), 1);
    assert_eq!(seen.flight(viewer, VIEWER_AT), None);
    seen.free();
    window.close();
}

const LEFT: &str = r#"
component Page {
    state on = false
    public func turn() { on = !on }
    public func glide() { withAnimation(.easeOut(1)) { on = !on } }
    public func down() { scroll.to("list", offset: 200, animated: true) }
    public func up() { scroll.to("list", offset: 0, animated: true) }

    VStack {
        Rectangle().background(on ? #f00 : #00f).frame(width: on ? 40 : 10, height: 5)
            .animation(.easeOut(1), for: .all).id("own")
        if on {
            Rectangle().frame(width: 5, height: 5)
                .transition(.fade).animation(.easeOut(1), for: .all).id("new")
        } else {
            Rectangle().frame(width: 5, height: 9)
                .transition(.fade).animation(.easeOut(1), for: .all).id("old")
        }
        Text(on ? "after" : "before").textTransition(.fade).animation(.easeOut(1), for: .all).id("text")
        ScrollView { Rectangle().frame(width: 5, height: 900) }.id("list").frame(height: 30)
    }.justify(.center)
}
"#;

impl Window<'_> {
    fn scrolls(&self) -> Vec<(f64, bool)> {
        let mut scrolls = Vec::new();
        while let Some(event) = self.event() {
            if event.kind == LOOM_EVENT_SCROLL {
                scrolls.push((event.to, event.duration > 0.0));
            }
            unsafe { loom_event_free(self.context, event) };
        }
        scrolls
    }
}

fn assert_at_once(seen: &Seen, port: LoomPort, now: f64, about: &str) {
    assert_eq!(animated(seen, port), [], "{about}");
    assert!(seen.port(port).moving_until < now, "{about}");
    let names: Vec<_> = seen.items(port).into_iter().map(|i| string(i.name)).collect();
    assert!(names.iter().any(|n| n == "new") && !names.iter().any(|n| n == "old"), "{about}: {names:?}");
    assert_eq!(seen.words(port), ["after"], "{about}");
    let [own] = seen.named(port, "own")[..] else { panic!("no single rectangle, {about}") };
    assert_eq!(unsafe { (*own.style).background }, 0xffff_0000, "{about}");
}

#[test]
fn what_changed_in_a_hidden_port_is_there_at_once_when_it_is_shown() {
    for meta in ["", ".contentAnimation(.easeOut(1))"] {
        for action in ["turn", "glide"] {
            for when in ["before it is hidden", "while it is hidden", "and is measured", "after it is shown"] {
                let about = format!("{action} {when} {meta}");
                let app = App::default();
                let window = Window::open(&app);
                let port = window.port(&LEFT.replace(".justify(.center)", &format!(".justify(.center){meta}")), 1);
                window.update(1.0).free();
                let changes = || window.send(port, 2.0, action);
                if when.starts_with("before") {
                    changes();
                }
                window.show(port, false);
                if !when.starts_with("before") && !when.starts_with("after") {
                    changes();
                    window.send(port, 2.0, "down");
                }
                if when.ends_with("measured") {
                    window.measure(port, 2.0);
                }
                window.update(2.1).free();
                window.show(port, true);
                if when.starts_with("after") {
                    changes();
                    window.send(port, 2.0, "down");
                }
                let seen = window.update(2.2);
                assert_at_once(&seen, port, 2.2, &about);
                seen.free();
                let is_sent = !when.starts_with("before");
                assert_eq!(window.scrolls(), vec![(200.0, false); usize::from(is_sent)], "{about}");
                let seen = window.update(2.3);
                assert_at_once(&seen, port, 2.3, &about);
                seen.free();

                window.send(port, 3.0, action);
                window.send(port, 3.0, if is_sent { "up" } else { "down" });
                let seen = window.update(3.0);
                assert_eq!(window.scrolls(), [(if is_sent { 0.0 } else { 200.0 }, true)], "{about}");
                let moving: Vec<_> = animated(&seen, port).into_iter().map(|a| a.0).collect();
                assert!(["own", "old", "new"].iter().all(|n| moving.iter().any(|m| m == n)), "{about}: {moving:?}");
                seen.free();
                window.close();
            }
        }
    }
}

#[test]
fn a_list_or_a_pager_that_moved_in_a_hidden_port_jumps_when_it_is_shown() {
    let list = r#"
component Page {
    state word = ""
    public func go() { ui.focus("word") }

    ScrollView {
        VStack(alignment: .center) {
            Rectangle().frame(width: 5, height: 900)
            TextField($word).id("word").frame(width: 50, height: 20)
        }
    }.frame(height: 90)
}
"#;
    let pager = r#"
component Page {
    state page = 0
    public func go() { page = 1 }

    Pager($page) { Text("a"); Text("b") }.frame(width: 200, height: 90)
}
"#;
    for (source, is_hidden) in [(list, true), (list, false), (pager, true), (pager, false)] {
        let app = App::default();
        let window = Window::open(&app);
        let port = window.port(source, 1);
        window.update(1.0).free();
        window.scrolls();
        if is_hidden {
            window.show(port, false);
        }
        window.send(port, 2.0, "go");
        window.show(port, true);
        window.update(2.0).free();
        window.update(2.1).free();
        let scrolls = window.scrolls();
        assert!(scrolls.len() == 1 && scrolls[0].0 > 0.0 && scrolls[0].1 != is_hidden, "{scrolls:?} {source}");
        window.close();
    }
}

#[test]
fn an_animation_that_a_hidden_port_was_playing_ends_at_what_changed_since() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(LEFT, 1);
    window.send(port, 1.0, "turn");
    window.update(1.0).free();
    window.send(port, 2.0, "turn");
    let seen = window.update(2.0);
    assert_eq!(seen.port(port).moving_until, 3.0);
    seen.free();
    window.show(port, false);
    window.send(port, 2.2, "turn");
    window.show(port, true);
    let seen = window.update(2.3);
    let moving: Vec<_> = seen.items(port).into_iter().filter(|i| i.animation_count > 0).collect();
    let [exit] = moving[..] else { panic!("only what began to leave goes on") };
    assert_eq!((string(exit.name), exit.flags & LOOM_IS_LEAVING != 0), ("new".to_owned(), true));
    assert_eq!((seen.words(port), seen.named(port, "new").len()), (vec!["after".to_owned()], 2));
    assert_eq!(unsafe { (*seen.named(port, "own")[0].style).background }, 0xffff_0000);
    seen.free();
    window.close();
}

const SHAKES: &str = r#"
component Page {
    state on = false
    state far = 5
    public func turn() { on = !on; far += 1 }

    VStack(alignment: .center) {
        Rectangle().frame(width: 9, height: 9).keyframes(x: [0, far, 0], duration: 1).id("bump")
        if on {
            Rectangle().frame(width: 9, height: 9).keyframes(x: [0, 9, 0], duration: 1).id("shake")
            Rectangle().frame(width: 9, height: 9).keyframes(x: [0, 9, 0], duration: 1, repeat: .forever).id("drift")
        }
    }.justify(.center)
}
"#;

#[test]
fn only_key_frames_that_repeat_start_when_a_port_is_shown_again() {
    let app = App::default();
    let window = Window::open(&app);
    let port = window.port(SHAKES, 1);
    window.show(port, false);
    window.show(port, true);
    let playing = |now: f64| {
        let seen = window.update(now);
        let names: Vec<_> = animated(&seen, port).into_iter().map(|a| a.0).collect();
        seen.free();
        names
    };
    assert_eq!(playing(1.0), ["bump"], "a page that opens plays its key frames");
    window.show(port, false);
    window.send(port, 3.0, "turn");
    window.show(port, true);
    assert_eq!(playing(3.0), ["drift"]);
    assert_eq!(playing(3.1), ["drift"]);
    window.send(port, 4.0, "turn");
    assert_eq!(playing(4.0), ["bump"]);
    window.send(port, 6.0, "turn");
    assert_eq!(playing(6.0), ["bump", "shake", "drift"]);
    window.show(port, false);
    window.show(port, true);
    assert_eq!(playing(6.5), ["bump", "shake", "drift"], "those under way go on");
    window.close();
}

#[test]
fn an_item_that_was_given_away_leaves_no_exit_in_a_port_that_is_hidden_and_shown_before_its_turn() {
    let app = App::default();
    let window = Window::open(&app);
    let source = TILE.replace(".id(\"photo\")", ".transition(.fade).animation(.easeOut(1), for: .all).id(\"photo\")");
    let (holds, tiles) = (window.port(HOLDS, 1), window.port(&matched(true, &source), 2));
    let viewer = window.port(&matched(false, VIEWER), 3);
    window.put(tiles, 300.0, 200.0);
    window.put(viewer, 100.0, 50.0);
    window.update(1.0).free();
    window.send(tiles, 2.0, "turn");
    window.send(viewer, 2.0, "turn");
    asks_again(&window, holds);
    let context = window.context;
    window.measuring(once(move || {
        for shown in [false, true] {
            assert_eq!(unsafe { loom_port_show(context, tiles, shown) }, LOOM_OK, "{}", error());
        }
    }));
    let seen = window.update(2.0);
    assert!(seen.named(tiles, "photo").is_empty() && seen.flight(viewer, VIEWER_AT).is_some());
    seen.free();
    window.close();
}

#[test]
fn an_item_flies_into_a_port_that_is_shown_again_while_the_rest_changes_at_once() {
    for (list, action) in [(VIEWER, "turn"), (TILE, "glide")] {
        let app = App::default();
        let window = Window::open(&app);
        let changing = "VStack {\n    \
                        Rectangle().frame(width: on ? 30 : 10, height: 5).animation(.easeOut(1), for: .all).id(\"own\")";
        let list = matched(false, &list.replace("VStack {", changing));
        let (list, page) = (window.port(&list, 1), window.port(&matched(true, VIEWER), 2));
        window.put(list, 0.0, 0.0);
        window.put(page, 100.0, 50.0);
        window.update(1.0).free();
        window.show(list, false);
        window.send(list, 2.0, action);
        window.show(page, false);
        window.show(list, true);
        let seen = window.update(2.0);
        assert_eq!(animated(&seen, list), [("photo".to_owned(), LOOM_PROPERTY_FRAME)], "{action}");
        assert_eq!(seen.port(list).flying_until, 3.0);
        seen.free();
        window.close();
    }
}

#[test]
fn an_old_page_that_gives_a_time_without_a_curve_flies_with_ease_out() {
    let old = r#"
state on = false
on glide() { withAnimation(1) { on = !on } }
VStack(alignment: .leading, spacing: 0) {
    Rect().frame(width: 10, height: 30)
    if on { Rect().frame(width: 40, height: 20).matchedGeometry("photo").id("photo") }
}"#;
    let flown = |page: *mut LoomPage| {
        let app = App::default();
        let window = Window::open(&app);
        let (list, viewer) = (window.port_in(window.root, page, 1), window.port(&matched(true, VIEWER), 2));
        unsafe { loom_page_free(page) };
        window.put(list, 0.0, 0.0);
        window.put(viewer, 100.0, 50.0);
        window.update(1.0).free();
        window.show(viewer, false);
        window.send(list, 2.0, "glide");
        let seen = window.update(2.0);
        assert_eq!(seen.port(list).flying_until, 3.0);
        let [photo] = seen.named(list, "photo")[..] else { panic!("no single photo") };
        let curve = unsafe { (*(*photo.animations).keys).curve };
        seen.free();
        window.close();
        (curve.kind, curve.values)
    };
    assert_eq!(flown(older::page(old)), flown(compiled(&matched(false, TILE), "")));
}

#[test]
fn an_item_never_flies_to_another_root() {
    let app = App::default();
    let window = Window::open(&app);
    let tiles = window.port(&matched(true, TILE), 1);
    window.put(tiles, 0.0, 0.0);
    window.update(1.0).free();
    window.free(tiles);
    let page = compiled(&matched(true, VIEWER), "");
    let root = window.new_root();
    let far = window.port_in(root, page, 2);
    unsafe { loom_page_free(page) };
    window.put(far, 0.0, 0.0);
    window.located();
    let seen = window.update_of(root, 2.0);
    assert_eq!(seen.flight(far, VIEWER_AT), None);
    assert!(window.located().is_empty());
    seen.free();
    window.update(2.0).free();
    window.close();
}

#[test]
fn a_reload_in_the_middle_of_a_flight_ends_it() {
    let app = App::default();
    let window = Window::open(&app);
    let tiles = window.port(&matched(true, TILE), 1);
    window.put(tiles, 0.0, 0.0);
    window.update(1.0).free();
    window.free(tiles);
    let (from, to) = (compiled(&matched(true, VIEWER), "v"), compiled(&matched(true, TILE), "v"));
    let viewer = window.port_in(window.root, from, 2);
    window.put(viewer, 0.0, 40.0);
    let seen = window.update(2.0);
    assert!(seen.flight(viewer, VIEWER_AT).is_some());
    seen.free();
    let swap = LoomPageSwap { from, to };
    unsafe {
        assert_eq!(loom_root_reload(window.context, window.root, &swap, 1), LOOM_OK, "{}", error());
        loom_page_free(from);
        loom_page_free(to);
    }
    let seen = window.update(2.5);
    assert_eq!(seen.flight(viewer, VIEWER_AT), None);
    assert!(seen.port(viewer).flying_until < 2.5);
    seen.free();
    window.close();
}

#[test]
fn a_root_with_matched_names_and_nothing_to_do_allocates_nothing() {
    let app = App::default();
    let window = Window::open(&app);
    let ports = [1, 2].map(|tag| window.port(&matched(true, TILE), tag));
    for port in ports {
        window.put(port, 0.0, 0.0);
    }
    for now in 1..5 {
        window.update(f64::from(now)).free();
    }
    let mut update = ptr::null();
    let before = allocations();
    assert_eq!(unsafe { loom_root_update(window.context, window.root, 9.0, 9.0, &mut update) }, LOOM_OK);
    assert_eq!(allocations() - before, 0);
    unsafe { loom_frame_free((*update).frame) };
    assert!(window.located().is_empty());
    window.close();
}

#[test]
fn an_item_that_flies_on_inside_its_port_can_still_be_outside_of_it() {
    let app = App::default();
    let window = Window::open(&app);
    let page = r#"
VStack(spacing: 8, alignment: .center) {
    if on { Rectangle().frame(width: 40, height: 20).matchedGeometry("photo").animation(.easeOut(1), for: .all) }
    if !on { Rectangle().frame(width: 60, height: 20).matchedGeometry("photo").animation(.easeOut(1), for: .all) }
}.justify(.center)
"#;
    let tiles = window.port(&matched(true, TILE), 1);
    window.put(tiles, 500.0, 0.0);
    window.update(1.0).free();
    window.free(tiles);
    let viewer = window.port(&matched(true, page), 2);
    window.put(viewer, 0.0, 0.0);
    let there = window.update(2.0);
    assert_eq!(there.port(viewer).flying_until, 3.0);
    window.send(viewer, 2.5, "turn");
    let on = window.update(2.5);
    assert_eq!(on.port(viewer).flying_until, 3.5);
    window.send(viewer, 4.0, "turn");
    let landed = window.update(4.0);
    assert_eq!(landed.port(viewer).moving_until, 5.0);
    assert!(landed.port(viewer).flying_until < 4.0, "this one starts inside its port");
    for seen in [there, on, landed] {
        seen.free();
    }
    window.close();
}

struct Chance(u64);

impl Chance {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

const NAMES: usize = 3;
const PLACES: usize = 4;

fn half(chance: &mut Chance, side: usize) -> String {
    let mut out = String::from("VStack(spacing: 3) {\n");
    for place in [0, 1] {
        if chance.below(3) == 0 {
            out += "Rectangle().frame(width: 7, height: 9)\n";
        }
        let wraps = chance.below(3) == 0;
        if wraps {
            out += "HStack(spacing: 2) {\nRectangle().frame(width: 5, height: 4)\n";
        }
        for name in 0..NAMES {
            let (width, height) = (10 + chance.below(60), 5 + chance.below(20));
            let curve = ["", ".animation(.easeOut(0.6), for: .all)", ".animation(.easeOut(0.3), for: .all)"]
                [chance.below(3) as usize];
            let exit = ["", ".transition(.fade)"][chance.below(2) as usize];
            let at = side * 2 + place + 1;
            out += &format!(
                "if p{name} == {at} {{ Rectangle().frame(width: {width}, height: {height}).matchedGeometry(\"m{name}\"){curve}{exit}.id(\"m{name}\") }}\n"
            );
        }
        if wraps {
            out += "}.background(.card).padding(4)\n";
        }
    }
    out + "}.justify(.center)"
}

fn moving(body: &str) -> String {
    let states: String = (0..NAMES).map(|n| format!("    state p{n} = 0\n")).collect();
    let sets: String = (0..NAMES).map(|n| format!("p{n} = q{n}; ")).collect();
    format!(
        "extern color card\n\ncomponent Page {{\n{states}    \
         public func jump(q0: int, q1: int, q2: int) {{ {sets} }}\n    \
         public func glide(q0: int, q1: int, q2: int) {{ withAnimation(.easeOut(0.5)) {{ {sets} }} }}\n{body}\n}}\n"
    )
}

impl Window<'_> {
    fn corners(&self, port: LoomPort, name: &str, now: f64) -> Option<[LoomPoint; 4]> {
        let item = unsafe { loom_port_find(self.context, port, text(name)) };
        let mut corners = [LoomPoint { x: 0.0, y: 0.0 }; 4];
        let found = item != 0 && unsafe { loom_port_corners(self.context, port, now, item, corners.as_mut_ptr()) };
        found.then_some(corners)
    }

    fn scroll(&self, port: LoomPort, now: f64, name: &str, to: f64) {
        let list = unsafe { loom_port_find(self.context, port, text(name)) };
        assert_eq!(unsafe { loom_port_scrolled(self.context, port, now, list, to, to) }, LOOM_OK, "{}", error());
    }
}

#[test]
fn two_ports_fly_what_one_page_with_both_flies() {
    let rounds = std::env::var("LOOM_FLOWN_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(150);
    let first = std::env::var("LOOM_FLOWN_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut flown = 0;
    for seed in first..first + rounds {
        let mut chance = Chance(seed);
        for _ in 0..8 {
            chance.below(2);
        }
        let app = App::default();
        let window = Window::open(&app);
        let is_turned = chance.below(2) == 0;
        let parts = [
            LOOM_ENVIRONMENT_RIGHT_TO_LEFT * LoomEnvironmentParts::from(is_turned),
            [0, LOOM_ENVIRONMENT_REDUCED_MOTION][chance.below(2) as usize],
            [0, LOOM_ENVIRONMENT_POWER_SAVING][chance.below(2) as usize],
        ];
        window.surround(parts.iter().sum());
        let lists = [chance.below(3) == 0, chance.below(3) == 0];
        let halves = [half(&mut chance, 0), half(&mut chance, 1)];
        let framed = |side: usize| {
            let end = "Rectangle().frame(width: 3, height: 400)";
            let body = if lists[side] {
                let inside = format!("VStack {{\n{}\n{end}\n}}", halves[side]);
                format!("ScrollView {{\n{inside}\n}}.id(\"list{side}\")")
            } else {
                halves[side].clone()
            };
            format!("VStack(alignment: .center) {{ {body}.frame(width: 200, height: 100) }}")
        };
        let both = moving(&format!("HStack {{\n{}\n{}\n}}", framed(0), framed(1)));
        let whole_root = window.new_root();
        let page = compiled(&both, "");
        let whole = window.port_in(whole_root, page, 9);
        unsafe { loom_page_free(page) };
        window.resize(whole, 400.0, 100.0);
        let is_swapped = chance.below(2) == 0;
        let mut ports = [0, 1].map(|k| window.port(&moving(&framed(k ^ usize::from(is_swapped))), k as u64));
        if is_swapped {
            ports.reverse();
        }
        let corners = if is_turned { [200.0, 0.0] } else { [0.0, 200.0] };
        window.put(ports[0], corners[0], 0.0);
        window.put(ports[1], corners[1], 0.0);
        let mut now = 1.0;
        window.update_of(whole_root, now).free();
        window.update(now).free();
        for step in 0..12 {
            now += [0.05, 0.2, 0.7][chance.below(3) as usize];
            for side in [0, 1] {
                if lists[side] && chance.below(3) == 0 {
                    let to = chance.below(80) as f64;
                    for port in [whole, ports[side]] {
                        window.scroll(port, now, &format!("list{side}"), to);
                    }
                }
            }
            let places: Vec<LoomValue> = (0..NAMES).map(|_| int(chance.below(PLACES as u64 + 1) as i64)).collect();
            let action = ["jump", "glide"][chance.below(2) as usize];
            for port in [whole, ports[0], ports[1]] {
                let status = unsafe { loom_port_send(window.context, port, now, text(action), places.as_ptr(), NAMES) };
                assert_eq!(status, LOOM_OK, "{}", error());
            }
            window.located();
            let one = window.update_of(whole_root, now);
            assert!(window.located().is_empty());
            let two = window.update(now);
            flown += usize::from(!window.located().is_empty());
            let leaving =
                |seen: &Seen, port| seen.items(port).iter().filter(|i| i.flags & LOOM_IS_LEAVING != 0).count();
            let about = format!("seed {seed}, step {step}, {action}\n{both}");
            assert_eq!(leaving(&one, whole), leaving(&two, ports[0]) + leaving(&two, ports[1]), "{about}");
            for name in ["m0", "m1", "m2"] {
                for later in [0.0, 0.1, 0.25, 1.0] {
                    let at = now + later;
                    let expected = window.corners(whole, name, at);
                    let found = [0, 1].iter().find_map(|&k| {
                        let found = window.corners(ports[k], name, at)?;
                        Some(found.map(|p| LoomPoint { x: p.x + corners[k], ..p }))
                    });
                    assert_eq!(expected.is_some(), found.is_some(), "{name} {about}");
                    for (a, b) in expected.into_iter().flatten().zip(found.into_iter().flatten()) {
                        let is_near = (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6;
                        assert!(is_near, "{name} +{later}: ({}, {}) and ({}, {}), {about}", a.x, a.y, b.x, b.y);
                    }
                }
            }
            one.free();
            two.free();
        }
        window.close();
    }
    assert!(flown as u64 > rounds, "{flown} updates with a flight between ports");
}
