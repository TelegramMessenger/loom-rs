#![cfg(feature = "compiler")]

use core::ffi::c_void;
use core::ptr;
use std::cell::Cell;

use loom_engine::ffi::*;
use loom_engine::*;

const LIBRARY: &str = r#"{"name": "app", "functions": [
    {"name": "app.ping", "parameters": ["n"], "optional": 0, "kind": "action", "access": "app", "summary": "x"},
    {"name": "app.feed", "parameters": ["topic"], "optional": 0, "kind": "source", "access": "app", "summary": "x"},
    {"name": "app.fetch", "parameters": ["id"], "optional": 0, "kind": "async", "access": "app", "summary": "x"},
    {"name": "app.lookup", "parameters": ["n"], "optional": 0, "kind": "pure", "access": "app", "summary": "x"}
]}"#;

const WORDS: &str = "title \"Words\"\nimport app\nstate n = 1\n\
on look() { emit(\"seen\", app.lookup(n)) }\n\
VStack {\n    Text(l10n(\"hi %@\", n))\n    Text(\"\\(app.lookup(n))\")\n    Text(l10n(\"hi %@\", n))\n}\n";

const FORMATS: &str = "title \"Formats\"\nimport time\nimport format\nstate n = 1234\n\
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

const FETCH: &str = "title \"Fetch\"\nimport app\n\
on first() {\n    let v = await race(app.fetch(1), app.fetch(2))\n    emit(\"got\", v)\n}\nText(\"x\")\n";

const FEED: &str = "title \"Feed\"\nimport app\nstate topic = \"news\"\nstate feed = 0 from app.feed(topic)\n\
on change(name) { app.ping(feed) }\nText(\"\\(feed)\")\n";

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
    if unsafe { loom_view_send(view, text("change"), ptr::null(), 0) } == LOOM_BAD_CALL {
        feeds.refused.set(feeds.refused.get() + 1);
    }
    unsafe { loom_answer(answer, &int(topic.len() as i64)) };
}

unsafe extern "C" fn unsubscribe(context: *mut c_void, subscription: u64) {
    let feeds = unsafe { &*context.cast::<Feeds>() };
    feeds.log.borrow_mut().push(format!("unsubscribe {subscription}"));
}

const PAGE: &str = "title \"View\"\nimport app\nstate count = 0\nstate name = \"\"\n\
on add(n) {\n    count += n\n    app.ping(count)\n    emit(\"added\", count, \"x\")\n}\n\
on quiet() { count = count }\non later() { debounce(\"later\", 0.5) { emit(\"done\", count) } }\n\
Text(\"\\(count) \\(name)\")\n";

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
        string: None,
        format: None,
        wake: Some(wake),
        functions: functions.as_ptr(),
        function_count: functions.len(),
    }
}

fn page() -> *mut LoomPage {
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { loom_page_compile(text(PAGE), text(LIBRARY), &mut page) }, LOOM_OK, "{}", error());
    page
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
        assert_eq!(loom_view_send(view, text("add"), &int(5), 1), LOOM_OK, "{}", error());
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

        assert_eq!(loom_view_send(view, text("add"), &int(1), 1), LOOM_OK);
        assert_eq!(woken.get(), 1, "an update is already due");
        assert_eq!(loom_view_send(view, text("nobody"), ptr::null(), 0), LOOM_OK);
        assert_eq!(loom_view_set(view, text("name"), &int(3)), LOOM_OK);
        assert_eq!(loom_view_set(view, text("missing"), &int(3)), LOOM_BAD_CALL);
        let deep = LoomValue { kind: 99, as_: LoomValueAs { integer: 0 } };
        assert_eq!(loom_view_send(view, text("add"), &deep, 1), LOOM_BAD_CALL);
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
        assert_eq!(loom_view_update(view, 100.0, &mut update), LOOM_OK, "{}", error());
        assert_eq!((*update).next, f64::INFINITY);

        assert_eq!(loom_view_send(view, text("later"), ptr::null(), 0), LOOM_OK);
        assert_eq!(woken.get(), 1, "the page has something to do at 100.5");
        assert_eq!(loom_view_update(view, 100.25, &mut update), LOOM_OK);
        assert_eq!((*update).next, 100.5);
        assert!(loom_view_next_event(view).is_null());

        assert_eq!(loom_view_send(view, text("later"), ptr::null(), 0), LOOM_OK);
        assert_eq!(woken.get(), 1, "the app updates at 100.5 anyway, and learns the debounce moved");
        assert_eq!(loom_view_update(view, 100.5, &mut update), LOOM_OK);
        assert_eq!((*update).next, 100.75);
        assert!(loom_view_next_event(view).is_null());
        assert_eq!(loom_view_update(view, 90.0, &mut update), LOOM_OK, "an earlier time is taken as the last one");
        assert!(loom_view_next_event(view).is_null());

        assert_eq!(loom_view_update(view, 101.0, &mut update), LOOM_OK);
        assert_eq!((*update).next, f64::INFINITY);
        let done = &*loom_view_next_event(view);
        assert_eq!(string(done.name), "done");
        assert_eq!(loom_view_update(view, f64::NAN, &mut update), LOOM_BAD_CALL);
        assert!(update.is_null());
        loom_view_free(view);
    }
}

#[test]
fn subscribes_to_the_app_s_sources() {
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { loom_page_compile(text(FEED), text(LIBRARY), &mut page) }, LOOM_OK, "{}", error());
    let feeds = Feeds::default();
    let functions = [text("app.ping"), text("app.feed")];
    let woken = Cell::new(0);
    let app = LoomApp {
        context: ptr::from_ref(&feeds).cast_mut().cast(),
        subscribe: Some(subscribe),
        unsubscribe: Some(unsubscribe),
        wake: None,
        ..app(&woken, &functions)
    };
    let mut view = ptr::null_mut();
    let mut update = ptr::null();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        feeds.view.set(view as usize);
        assert_eq!(loom_view_update(view, 1.0, &mut update), LOOM_OK, "{}", error());
        assert_eq!(*feeds.log.borrow(), ["subscribe 1 1 news"]);
        assert_eq!(feeds.refused.get(), 1);
        assert_eq!((*loom_view_next_event(view)).function, 0, "the first answer runs `on change`");
        assert!(loom_view_next_event(view).is_null());

        assert_eq!(loom_view_deliver(view, 1, &int(7)), LOOM_OK);
        assert_eq!((*(*loom_view_next_event(view)).arguments).as_.integer, 7);
        assert_eq!(loom_view_deliver(view, 1, &int(7)), LOOM_OK);
        assert!(loom_view_next_event(view).is_null(), "the same value again changes nothing");

        let sport = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text("sport") } };
        assert_eq!(loom_view_set(view, text("topic"), &sport), LOOM_OK);
        assert_eq!(loom_view_update(view, 2.0, &mut update), LOOM_OK);
        assert_eq!(*feeds.log.borrow(), ["subscribe 1 1 news", "unsubscribe 1", "subscribe 2 1 sport"]);
        assert_eq!(loom_view_deliver(view, 1, &int(9)), LOOM_OK, "a late value is no mistake");
        while !loom_view_next_event(view).is_null() {}
        assert_eq!(loom_view_deliver(view, 1, &int(9)), LOOM_OK);
        assert!(loom_view_next_event(view).is_null(), "but it is dropped");
        loom_view_free(view);
        assert_eq!(feeds.log.borrow().last().unwrap(), "unsubscribe 2");
    }
}

#[test]
fn waits_for_the_app_s_answers() {
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { loom_page_compile(text(FETCH), text(LIBRARY), &mut page) }, LOOM_OK, "{}", error());
    let woken = Cell::new(0);
    let functions = [text("app.fetch")];
    let app = app(&woken, &functions);
    let mut view = ptr::null_mut();
    unsafe {
        assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
        loom_page_free(page);
        assert_eq!(loom_view_send(view, text("first"), ptr::null(), 0), LOOM_OK);
        assert_eq!(woken.get(), 1, "the timeout is due");
        let one = *loom_view_next_event(view);
        assert_eq!((one.kind, one.function, (*one.arguments).as_.integer), (LOOM_EVENT_CALL, 0, 1));
        let two = *loom_view_next_event(view);
        assert_eq!((two.kind, (*two.arguments).as_.integer), (LOOM_EVENT_CALL, 2));
        assert!(loom_view_next_event(view).is_null());
        assert!(one.call != 0 && two.call != 0 && one.call != two.call);

        assert_eq!(loom_view_answer(view, two.call, &int(20), false), LOOM_OK, "{}", error());
        let cancel = &*loom_view_next_event(view);
        assert_eq!((cancel.kind, cancel.call, cancel.argument_count), (LOOM_EVENT_CANCEL, one.call, 0));
        let got = &*loom_view_next_event(view);
        assert_eq!((string(got.name), (*got.arguments).as_.integer), ("got".to_string(), 20));

        assert_eq!(loom_view_answer(view, one.call, &int(10), false), LOOM_OK, "a late answer is no mistake");
        assert!(loom_view_next_event(view).is_null(), "but it is dropped");
        let deep = LoomValue { kind: 99, as_: LoomValueAs { integer: 0 } };
        assert_eq!(loom_view_answer(view, one.call, &deep, true), LOOM_BAD_CALL);

        assert_eq!(loom_view_send(view, text("first"), ptr::null(), 0), LOOM_OK);
        let three = (*loom_view_next_event(view)).call;
        assert!(!loom_view_next_event(view).is_null());
        let offline = LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: text("offline") } };
        assert_eq!(loom_view_answer(view, three, &offline, true), LOOM_OK, "{}", error());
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
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { loom_page_compile(text(WORDS), text(LIBRARY), &mut page) }, LOOM_OK, "{}", error());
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

        assert_eq!(loom_view_send(view, text("look"), ptr::null(), 0), LOOM_OK);
        let seen = &*loom_view_next_event(view);
        assert_eq!((string(seen.name), (*seen.arguments).as_.integer), ("seen".to_string(), 10));

        assert_eq!(loom_view_update(view, 1.0, &mut update), LOOM_OK);
        let woken = words.woken.get();
        assert_eq!(loom_view_locale(view), LOOM_OK, "{}", error());
        assert_eq!(words.woken.get(), woken + 1);
        assert_eq!(loom_view_update(view, 2.0, &mut update), LOOM_OK);
        assert_eq!(*words.strings.borrow(), ["hi %@ 1", "hi %@ 1"]);
        loom_view_free(view);
    }
}

#[test]
fn asks_the_app_to_format() {
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { loom_page_compile(text(FORMATS), text(LIBRARY), &mut page) }, LOOM_OK, "{}", error());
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

        assert_eq!(loom_view_send(view, text("look"), ptr::null(), 0), LOOM_OK);
        let seen = &*loom_view_next_event(view);
        let args = core::slice::from_raw_parts(seen.arguments, seen.argument_count);
        assert_eq!((string(args[0].as_.string), args[1].as_.integer), ("1,234".to_string(), 7200));
        assert_eq!(
            *words.strings.borrow(),
            [number.clone(), now.clone(), at.clone()],
            "the number came from the cache"
        );

        assert_eq!(loom_view_locale(view), LOOM_OK);
        assert_eq!(loom_view_update(view, 1.0, &mut update), LOOM_OK);
        assert_eq!(words.strings.borrow()[3..], [number, now]);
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
        loom_view_send(address as *mut LoomView, LoomString { data: "add".as_ptr().cast(), size: 3 }, ptr::null(), 0)
    })
    .join()
    .unwrap();
    assert_eq!(status, LOOM_BAD_CALL);
    unsafe { loom_view_free(view) };
}
