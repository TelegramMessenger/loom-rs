use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile, next};
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, Extra, Value, file};

const START: f64 = 1000.0;
const UTC: f64 = 1_765_540_830.25;

fn document(body: &str) -> Document {
    let source = format!("component Page {{\n    state log: [date] = []\n{body}\n}}\n");
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    let document = next::compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    file::read(&file::write(&document)).unwrap()
}

fn old_document(body: &str) -> Document {
    let source = format!("title \"Now\"\nimport time\nstate now = 0\n{body}\n");
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let mut document = compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    document.extra = Some(Box::new(Extra { time: Some(0), ..Extra::default() }));
    file::read(&file::write(&document)).unwrap()
}

fn open(body: &str) -> View {
    view(document(body))
}

fn view(document: Document) -> View {
    View::new(Arc::new(Logic::prepare(&document)), document)
}

fn update(view: &mut View, after: f64) {
    view.time_of_day(START + after, UTC + after);
    view.update(START + after);
}

fn state(view: &View, name: &str) -> Value {
    view.slots()[view.slot(name).unwrap()].clone()
}

fn log(view: &View) -> Vec<f64> {
    state(view, "log").as_list().unwrap().iter().map(|v| v.as_double().unwrap() - UTC).collect()
}

const NOTE: &str = "    public func note() { log.append(time.now()) }\n";

#[test]
fn an_action_gets_the_time_it_runs_at() {
    let mut view = open(&format!("{NOTE}    Text(\"x\")"));
    update(&mut view, 0.0);
    view.send("note", &[]);
    view.advance(START + 2.5);
    view.send("note", &[]);
    view.send("note", &[]);
    assert_eq!(log(&view), [0.0, 2.5, 2.5]);
}

#[test]
fn an_event_before_the_first_update_gets_the_time_of_that_update() {
    let mut view = open(&format!("{NOTE}    Text(\"x\")"));
    view.advance(START - 5.0);
    view.send("note", &[]);
    assert_eq!(state(&view, "log"), Value::list(Vec::new()), "it waits, since the time isn't known");
    update(&mut view, 0.0);
    assert_eq!(log(&view), [0.0]);
}

#[test]
fn one_run_sees_one_time_and_after_a_wait_the_time_then() {
    let calls = document(
        r#"    public func note() {
        log.append(time.now())
        inner()
        await sleep(2)
        log.append(time.now())
        inner()
    }
    func inner() { log.append(time.now()) }
    Text("x")"#,
    );
    let emits = old_document(
        "state log = []\non note() {\n    log.append(now)\n    emit(\"inner\")\n    let ok = await time.sleep(2000)\n\
         log.append(now)\n    emit(\"inner\")\n}\non inner() { log.append(now) }\nText(\"x\")",
    );
    for mut view in [calls, emits].map(view) {
        update(&mut view, 0.0);
        view.send("note", &[]);
        update(&mut view, 2.0);
        assert_eq!(log(&view), [0.0, 0.0, 2.0, 2.0]);
    }
}

#[test]
fn a_first_value_is_what_the_source_answers_first() {
    let mut view = open(
        r#"    state opened = once(time.now())
    state again = once(time.now())
    state clock = time.now() from time.now(every: 60)
    state changes = 0
    on change(of: clock) { changes += 1 }
    Text("\(time.seconds(clock))")"#,
    );
    view.watch(Box::new(["clock".into()]));
    update(&mut view, 0.0);
    for name in ["opened", "again", "clock"] {
        assert_eq!(state(&view, name), Value::Double(UTC), "{name}");
    }
    let time = view.document().extra.as_ref().unwrap().time.unwrap();
    assert_eq!(view.slots()[time as usize], Value::Double(UTC));
    assert_eq!(state(&view, "changes"), Value::Int(0), "the source's first answer changes nothing");
    let heard = std::iter::from_fn(|| view.next_event()).collect::<Vec<_>>();
    assert_eq!(heard, [Event::State { name: "clock".into(), value: Value::Double(UTC) }]);
    let to_the_minute = 60.0 - UTC.rem_euclid(60.0);
    update(&mut view, to_the_minute);
    assert_eq!(state(&view, "clock"), Value::Double(UTC + to_the_minute));
    assert_eq!(state(&view, "changes"), Value::Int(1));
    assert_eq!(state(&view, "opened"), Value::Double(UTC));
}

const CLOCK: &str = r#"    state clock: date? = nil from time.now(every: 60)
    on change(of: clock) { old, new => log.append(time.now()); if let new { log.append(new) } }
    Text("x")"#;

#[test]
fn a_source_is_never_ahead_of_it() {
    let mut view = open(CLOCK);
    for after in [0.0, 10.0, 29.75, 95.0, 700.0] {
        update(&mut view, after);
    }
    let log = log(&view);
    assert_eq!(log.len(), 8);
    assert!(log.chunks(2).all(|c| c[0] >= c[1]), "{log:?}");
}

#[test]
fn after_a_gap_a_source_gives_the_last_whole_minute_before_it() {
    let mut view = open(CLOCK);
    update(&mut view, 0.0);
    update(&mut view, 700.0);
    assert_eq!(log(&view), [0.0, 0.0, 700.0, 689.75]);
}

#[test]
fn a_timer_that_runs_late_gets_the_time_it_runs_at() {
    let mut view = open("    public func wait() { after(5) { log.append(time.now()) } }\n    Text(\"x\")");
    update(&mut view, 0.0);
    view.send("wait", &[]);
    update(&mut view, 3600.0);
    assert_eq!(log(&view), [3600.0]);
}

#[test]
fn it_follows_the_app_s_clock() {
    let mut view = open(&format!("{NOTE}    Text(\"x\")"));
    update(&mut view, 0.0);
    view.time_of_day(START + 1.0, UTC - 3600.0);
    view.update(START + 1.0);
    view.send("note", &[]);
    assert_eq!(log(&view), [-3600.0]);
}

#[test]
fn a_view_that_reads_it_shows_the_time_it_was_built_at() {
    let mut view = view(old_document("state n = 0\non add() { n += 1 }\nText(\"\\(n) \\(now)\")"));
    let shown = |view: &View| {
        let root = view.items().root();
        let text = view.items().value_of(view.document(), root, loom_page::PropKey::Text).unwrap().text();
        text.split(' ').nth(1).unwrap().parse::<f64>().unwrap() - UTC
    };
    update(&mut view, 0.0);
    update(&mut view, 5.0);
    assert_eq!(shown(&view), 0.0);
    view.send("add", &[]);
    update(&mut view, 6.0);
    assert_eq!(shown(&view), 6.0);
}

#[test]
fn a_reload_goes_on_with_the_time() {
    let body = format!("    state opened = once(time.now())\n{NOTE}    Text(\"x\")");
    let mut view = open(&body);
    update(&mut view, 0.0);
    let new = document(&body);
    view.reload(Arc::new(Logic::prepare(&new)), new, Box::new(loom_page::host::NoHost));
    view.send("note", &[]);
    update(&mut view, 3.0);
    assert_eq!((log(&view), state(&view, "opened")), (vec![3.0], Value::Double(UTC + 3.0)));
}
