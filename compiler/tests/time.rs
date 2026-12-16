use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::Value;
use loom_page::view::{Logic, View};

const START: f64 = 1_750_000_000.0;

fn view(body: &str) -> View {
    let source = format!("title \"Time\"\nimport time\n{body}\nText(\"x\")\n");
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.update(START);
    view
}

fn state<'a>(view: &'a View, name: &str) -> &'a Value {
    &view.slots()[view.slot(name).unwrap()]
}

fn int(view: &View, name: &str) -> i64 {
    state(view, name).as_int().unwrap()
}

#[test]
fn at_most_256_timers_wait_at_once() {
    let mut view = view(
        "state fired = 0\nstate refused = 0\n\
         on one() {\n    let t = after(10) { fired += 1 }\n    if t == nil { refused += 1 }\n}",
    );
    for _ in 0..300 {
        view.send("one", &[]);
    }
    assert_eq!(int(&view, "refused"), 44);
    view.update(START + 10.0);
    assert_eq!(int(&view, "fired"), 256);
    view.send("one", &[]);
    assert_eq!(int(&view, "refused"), 44, "fired timers make room");
}

#[test]
fn refuses_delays_outside_an_hour() {
    let mut view = view(
        "state handle = 1\nstate fired = 0\n\
         on wait(s) { handle = after(s) { fired += 1 } }",
    );
    for seconds in [Value::Double(-1.0), Value::Double(3600.5), Value::Double(f64::NAN), Value::string("soon")] {
        view.send("wait", std::slice::from_ref(&seconds));
        assert!(state(&view, "handle").is_null(), "{seconds:?}");
    }
    view.send("wait", &[Value::Int(3600)]);
    assert!(state(&view, "handle").as_str().is_some_and(|h| h.starts_with("loom-timer:")));
    view.update(START + 3600.0);
    assert_eq!(int(&view, "fired"), 1);
    assert_eq!(view.next(), f64::INFINITY);
}

#[test]
fn a_key_names_one_timer_of_each_kind() {
    let mut view = view(
        "state saved = 0\nstate pinged = 0\nstate handle = 1\n\
         on save(k) { handle = debounce(k, 1) { saved += 1 } }\n\
         on ping(k) { throttle(k, 1) { pinged += 1 } }",
    );
    let long = Value::string(&"k".repeat(129));
    view.send("save", std::slice::from_ref(&long));
    assert!(state(&view, "handle").is_null(), "a key over 128 bytes");
    view.send("save", &[Value::string("a")]);
    view.send("save", &[Value::string("a")]);
    view.send("save", &[Value::string("b")]);
    view.send("ping", &[Value::string("a")]);
    view.send("ping", &[Value::string("a")]);
    assert_eq!(int(&view, "pinged"), 1);
    view.update(START + 1.0);
    assert_eq!(int(&view, "saved"), 2);
    view.send("ping", &[Value::string("a")]);
    assert_eq!(int(&view, "pinged"), 2);
}

#[test]
fn a_late_update_runs_a_repeating_timer_once() {
    let mut view =
        view("state ticks = 0\nstate seen = 0 from time.tick(100)\non start() { every(0.1) { ticks += 1 } }");
    view.send("start", &[]);
    view.update(START + 5.0);
    assert_eq!(int(&view, "ticks"), 1);
    assert_eq!(int(&view, "seen"), 1);
    assert!(view.next() > START + 5.0 && view.next() <= START + 5.1);
    view.update(START + 5.1);
    assert_eq!(int(&view, "ticks"), 2);
}

#[test]
fn time_never_goes_back() {
    let mut view = view("state n = 0\non start() { after(1) { n += 1 } }");
    view.send("start", &[]);
    view.update(START + 0.5);
    view.update(START - 100.0);
    view.update(f64::NAN);
    assert_eq!(int(&view, "n"), 0);
    view.update(START + 1.0);
    assert_eq!(int(&view, "n"), 1);
}

#[test]
fn a_timer_keeps_the_locals_it_was_set_with() {
    let mut view = view(
        "state log = []\nstate handle = 1\n\
         on start(word) {\n    let twice = word + word\n    \
         let t = after(1) { log.append(twice) }\n    handle = every(2) { log.append(word) }\n}\n\
         on stop() { handle.cancel() }",
    );
    view.send("start", &[Value::string("a")]);
    view.update(START + 4.0);
    view.update(START + 6.0);
    view.send("stop", &[]);
    view.update(START + 10.0);
    let log: Vec<&str> = state(&view, "log").as_list().unwrap().iter().filter_map(Value::as_str).collect();
    assert_eq!(log, ["aa", "a", "a"]);
}

fn after_a_jump(to: f64) -> i64 {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut view = view("state ms = 0 from time.frame()");
        view.update(START + 0.1);
        view.update(to);
        send.send(int(&view, "ms")).unwrap();
    });
    receive.recv_timeout(std::time::Duration::from_secs(20)).expect("the update returns")
}

#[test]
fn a_large_jump_of_the_clock_runs_a_frame_once() {
    assert_eq!(after_a_jump(START + 1e9), after_a_jump(START + 1.0));
    assert_eq!(after_a_jump(1e16), after_a_jump(START + 1.0));
    assert_eq!(after_a_jump(1e300), after_a_jump(START + 1.0));
}
