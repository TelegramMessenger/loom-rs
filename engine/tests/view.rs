#![cfg(feature = "compiler")]

use core::ffi::c_void;
use core::ptr;
use std::cell::Cell;

use loom_engine::ffi::*;
use loom_engine::*;

const LIBRARY: &str = r#"{"name": "app", "functions": [
    {"name": "app.ping", "parameters": ["n"], "optional": 0, "kind": "action", "access": "app", "summary": "x"}
]}"#;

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
