use std::sync::Arc;

use loom_compiler::next::{Options, compile};
use loom_page::Value;
use loom_page::view::{Logic, View};

const START: f64 = 1_750_000_000.0;

fn view(body: &str) -> View {
    let source = format!("component Page {{\n{body}\nText(\"x\")\n}}\n");
    let document = compile(&source, &Options::default()).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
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
        r"state fired = 0
state refused = 0
state t: Timer? = nil

public func one() {
    t = after(10) { fired += 1 }
    if t == nil { refused += 1 }
}",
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
        r"state handle: Timer? = nil
state isRefused = false
state fired = 0

public func wait(s: number) {
    isRefused = false
    handle = after(s) { fired += 1 }
    isRefused = handle == nil
}",
    );
    for seconds in [Value::Double(-1.0), Value::Double(3600.5), Value::Double(f64::NAN), Value::string("soon")] {
        view.send("wait", std::slice::from_ref(&seconds));
        assert_eq!(state(&view, "isRefused"), &Value::Bool(true), "{seconds:?}");
    }
    view.send("wait", &[Value::Int(3600)]);
    assert!(state(&view, "handle").as_str().is_some_and(|h| h.starts_with("loom-timer:")));
    view.update(START + 3600.0);
    assert_eq!(int(&view, "fired"), 1);
    assert_eq!(view.next(), f64::INFINITY);
}

#[test]
fn a_row_has_its_own_timers() {
    let long = "k".repeat(129);
    let page = r#"state saved = 0
state pinged = 0
state handle: Timer? = nil
state isRefused = false

for k in ["a", "b", "LONG"] key k {
    Button("Save")
        .onTap {
            handle = debounce(1) { saved += 1 }
            isRefused = handle == nil
        }
        .id("save-\(k)")
    Button("Ping").onTap { throttle(1) { pinged += 1 } }.id("ping-\(k)")
}"#;
    let mut view = view(&page.replace("LONG", &long));
    assert!(view.tap(&format!("save-{long}")));
    assert_eq!(state(&view, "isRefused"), &Value::Bool(true), "a key over 128 bytes");
    for id in ["save-a", "save-a", "save-b", "ping-a", "ping-a"] {
        assert!(view.tap(id));
    }
    assert_eq!(int(&view, "pinged"), 1);
    view.update(START + 1.0);
    assert_eq!(int(&view, "saved"), 2);
    assert!(view.tap("ping-a"));
    assert_eq!(int(&view, "pinged"), 2);
}

#[test]
fn a_late_update_runs_a_repeating_timer_once() {
    let mut view = view(
        r"state ticks = 0
state seen = 0 from time.tick(every: 0.1)
public func start() { every(0.1) { ticks += 1 } }",
    );
    view.send("start", &[]);
    view.update(START + 5.0);
    assert_eq!(int(&view, "ticks"), 1);
    assert_eq!(int(&view, "seen"), 1);
    assert!(view.next() > START + 5.0 && view.next() <= START + 5.1);
    view.update(START + 5.1);
    assert_eq!(int(&view, "ticks"), 2);
}

const MINUTES: &str = r"state clock = time.now() from time.now(every: 60)
state runs = 0
on change(of: clock) { runs += 1 }";
const MIDNIGHT: f64 = 1_765_497_600.0;

fn at(view: &mut View, seconds: f64) {
    view.time_of_day(START + seconds, MIDNIGHT + seconds);
    view.update(START + seconds);
}

fn clock(view: &View) -> f64 {
    state(view, "clock").as_double().unwrap() - MIDNIGHT
}

#[test]
fn a_clock_shows_the_newest_minute_after_a_gap() {
    let day = 86400.0;
    for (gap, newest) in
        [(600.5, 600.0), (600.0, 600.0), (3.0 * day + 119.9, 3.0 * day + 60.0), (365.0 * day, 365.0 * day)]
    {
        let mut view = view(MINUTES);
        at(&mut view, 0.0);
        at(&mut view, 60.0);
        let runs = int(&view, "runs");
        at(&mut view, gap);
        assert_eq!((clock(&view), int(&view, "runs")), (newest, runs + 1), "after {gap} s");
        assert_eq!(view.next(), START + newest + 60.0);
        at(&mut view, newest + 60.0);
        assert_eq!((clock(&view), int(&view, "runs")), (newest + 60.0, runs + 2));
    }
}

#[test]
fn a_clock_stands_while_the_app_s_time_goes_back() {
    let mut view = view(MINUTES);
    at(&mut view, 0.0);
    at(&mut view, 660.0);
    let runs = int(&view, "runs");
    for seconds in [100.0, 659.0, 719.0] {
        view.update(START + seconds);
        assert_eq!((clock(&view), int(&view, "runs")), (660.0, runs));
    }
    at(&mut view, 1000.0);
    assert_eq!((clock(&view), int(&view, "runs")), (960.0, runs + 1));
}

#[test]
fn a_clock_shows_the_minute_that_began_when_the_two_times_waver() {
    for wavers in [1e-6, 0.016] {
        let mut view = view(MINUTES);
        at(&mut view, 0.0);
        let runs = int(&view, "runs");
        for minute in 1..200 {
            let seconds = f64::from(minute) * 60.0;
            for (after, behind) in [(-0.02, 0.0), (0.0, wavers), (0.02, 0.0)] {
                view.time_of_day(START + seconds + after, MIDNIGHT + seconds + after - behind);
                view.update(START + seconds + after);
            }
            assert_eq!((clock(&view), int(&view, "runs")), (seconds, runs + i64::from(minute)), "{wavers}");
        }
    }
}

#[test]
fn a_clock_follows_the_time_of_day_when_it_is_set() {
    let mut view = view(MINUTES);
    at(&mut view, 0.0);
    at(&mut view, 70.0);
    for (now, time) in [(75.0, 675.0), (80.0, -3520.0), (81.0, 86400.0 * 30.0 + 59.0)] {
        view.time_of_day(START + now, MIDNIGHT + time);
        view.update(START + now);
        let minute = (time / 60.0).floor() * 60.0;
        assert_eq!(clock(&view), minute, "at {time}");
        assert_eq!(view.next(), START + now + minute + 60.0 - time);
    }
}

#[test]
fn a_clock_runs_once_an_update_and_gives_whole_intervals() {
    let mut seed = 11_u64;
    let mut random = move || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as f64 / (1_u64 << 31) as f64
    };
    for ms in [100, 1000, 7000, 60000, 3_600_000] {
        let interval = f64::from(ms) / 1000.0;
        let mut view = view(&MINUTES.replace("60", &interval.to_string()));
        at(&mut view, 0.0);
        let mut now = 0.0;
        for _ in 0..2000 {
            now += [0.016, interval * random(), interval * 40.0 * random()][(random() * 3.0) as usize];
            let wavers = 0.016 * random();
            let runs = int(&view, "runs");
            view.time_of_day(START + now, MIDNIGHT + now - wavers);
            view.update(START + now);
            let shown = clock(&view);
            let count = (shown + MIDNIGHT) / interval;
            assert!((count - count.round()).abs() < 1e-4, "{shown} every {interval}");
            assert!(shown < now + 0.017 && shown > now - interval - 0.017, "{shown} at {now} every {interval}");
            assert!(int(&view, "runs") <= runs + 1);
            let next = view.next() - START - now;
            assert!(next > 0.0 && next < interval + 0.017, "{next} every {interval}");
        }
    }
}

#[test]
fn what_a_clock_changes_after_a_gap_runs_as_before() {
    let mut view = view(
        r#"state clock = time.now() from time.now(every: 60)
state ticks = 0 from time.tick(every: 1)
state log: [string] = []

on change(of: clock) {
    log.append("clock")
    after(5) { log.append("after") }
}

public func start() {
    log = []
    every(90) { log.append("every") }
}"#,
    );
    at(&mut view, 0.0);
    at(&mut view, 10.0);
    view.send("start", &[]);
    at(&mut view, 600.0);
    let log: Vec<&str> = state(&view, "log").as_list().unwrap().iter().filter_map(Value::as_str).collect();
    assert_eq!(log, ["clock", "after", "every"]);
    assert_eq!((clock(&view), int(&view, "ticks")), (600.0, 2));
}

#[test]
fn a_timer_that_a_clock_starts_waits_from_then_after_the_time_of_day_is_set() {
    let mut view = view(
        r"state clock = time.now() from time.now(every: 60)
state late = 0
on change(of: clock) { after(10) { late += 1 } }",
    );
    at(&mut view, 0.0);
    at(&mut view, 70.0);
    at(&mut view, 90.0);
    let late = int(&view, "late");
    view.time_of_day(START + 95.0, MIDNIGHT + 6050.0);
    view.update(START + 95.0);
    assert_eq!((clock(&view), int(&view, "late")), (6000.0, late));
    view.update(START + 106.0);
    assert_eq!(int(&view, "late"), late + 1);
}

#[test]
fn a_clock_waits_a_whole_minute_also_when_the_time_of_day_is_behind() {
    for behind in [0.0, 1e-6, 0.016] {
        let mut view = view(MINUTES);
        at(&mut view, 0.0);
        view.time_of_day(START + 60.0, MIDNIGHT + 60.0 - behind);
        view.update(START + 60.0);
        let next = view.next() - START - 60.0;
        assert!((59.9..60.1).contains(&next), "{next} s, {behind} s behind");
    }
}

#[test]
fn a_clock_runs_once_an_update_however_far_the_app_s_time_is() {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut view = view(MINUTES);
        at(&mut view, 0.0);
        for far in [1e15, 1e18, 1e300] {
            view.update(far);
            send.send(view.next() > far).unwrap();
        }
    });
    for _ in 0..3 {
        assert!(receive.recv_timeout(std::time::Duration::from_secs(20)).expect("the update returns"));
    }
}

#[test]
fn time_never_goes_back() {
    let mut view = view(
        r"state n = 0
public func start() { after(1) { n += 1 } }",
    );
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
        r"state log: [string] = []
state handle: Timer? = nil

public func start(word: string) {
    let twice = word + word
    let t = after(1) { log.append(twice) }
    handle = every(2) { log.append(word) }
}

public func stop() { if let handle { handle.cancel() } }",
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
        let mut view = view("state ms: number = 0 from time.frame()");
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
