use std::sync::Arc;

use loom_compiler::next;
use loom_page::Value;
use loom_page::view::{Event, Logic, View};

const START: f64 = 1_750_000_000.0;

fn view(answer: &str, body: &str) -> View {
    page(&format!(
        "extern library api {{ async func fetch(id: int) -> {answer} }}\n\
         component Page {{\n{body}\nText(\"x\")\n}}\n"
    ))
}

fn page(source: &str) -> View {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    opened(next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")))
}

fn opened(page: loom_compiler::Compiled) -> View {
    let mut view = View::new(Arc::new(Logic::prepare(&page.document)), page.document);
    view.update(START);
    view
}

fn state<'a>(view: &'a View, name: &str) -> &'a Value {
    &view.slots()[view.slot(name).unwrap()]
}

fn calls(view: &mut View) -> Vec<u64> {
    let mut out = Vec::new();
    while let Some(event) = view.next_event() {
        if let Event::Await { call, .. } = event {
            out.push(call);
        }
    }
    out
}

fn cancels(view: &mut View) -> Vec<u64> {
    let mut out = Vec::new();
    while let Some(event) = view.next_event() {
        if let Event::Cancel { call, .. } = event {
            out.push(call);
        }
    }
    out
}

#[test]
fn at_most_256_calls_wait_at_once() {
    let mut view = view(
        "int",
        r"state errors = 0

public async func one() {
    try {
        let v = await api.fetch(1)
    } catch e {
        errors += 1
    }
}

public async func two() {
    try {
        let v = await all(api.fetch(1), api.fetch(2))
    } catch e {
        errors += 1
    }
}",
    );
    for _ in 0..255 {
        view.send("one", &[]);
    }
    view.send("two", &[]);
    assert_eq!(state(&view, "errors").as_int(), Some(1), "two more would be 257");
    view.send("one", &[]);
    assert_eq!(state(&view, "errors").as_int(), Some(1));
    view.send("one", &[]);
    assert_eq!(state(&view, "errors").as_int(), Some(2));
    let waiting = calls(&mut view);
    assert_eq!(waiting.len(), 256);
    assert!(view.answer(waiting[0], Ok(Value::Int(1))));
    view.send("one", &[]);
    assert_eq!(state(&view, "errors").as_int(), Some(2), "an answer makes room");
}

#[test]
fn a_timeout_that_is_no_time_fails_at_once() {
    let mut view = view(
        "int",
        r"state error: string? = nil
state result: int? = nil

public async func go(t: number) {
    try {
        let v = await(timeout: t) api.fetch(1)
        result = v
    } catch e {
        error = e
    }
}",
    );
    for t in [Value::Int(0), Value::Double(-1.0), Value::string("soon"), Value::Double(f64::INFINITY)] {
        view.send("go", std::slice::from_ref(&t));
        assert_eq!(state(&view, "error").as_str(), Some("timeout"), "{t:?}");
        assert!(calls(&mut view).is_empty(), "{t:?}");
    }
    view.send("go", &[Value::Null]);
    let call = calls(&mut view)[0];
    view.update(START + 59.0);
    assert!(view.answer(call, Ok(Value::Int(5))));
    assert_eq!(state(&view, "result").as_int(), Some(5), "no timeout waits 60 seconds");
    view.send("go", &[Value::Int(7200)]);
    let call = calls(&mut view)[0];
    view.update(START + 59.0 + 3600.0);
    assert_eq!(cancels(&mut view), [call], "and none waits more than an hour");
    assert!(!view.answer(call, Ok(Value::Int(6))));
    assert_eq!(state(&view, "result").as_int(), Some(5));
}

#[test]
fn an_exclusive_action_runs_once_for_each_item() {
    let mut view = view(
        "int",
        r#"state log: [int] = []

for id in [1, 2] key id {
    Button("Load")
        .onTap(exclusive: true) {
            let v = await api.fetch(id)
            log.append(v)
        }
        .id("load-\(id)")
}"#,
    );
    for id in ["load-1", "load-1", "load-2"] {
        assert!(view.tap(id));
    }
    let waiting = calls(&mut view);
    assert_eq!(waiting.len(), 2);
    view.answer(waiting[0], Err(Value::string("no")));
    assert!(view.tap("load-1"));
    assert_eq!(calls(&mut view).len(), 1, "a failure with no catch ends the action");
}

#[test]
fn an_emitted_handler_waits_alone() {
    let mut view = page(
        r#"extern library api { async func fetch(id: int) -> string }

component Sender($log: [string]) {
    event ask(n: int)

    Button("Send")
        .onTap {
            emit ask(1)
            log.append("outer")
        }
        .id("send")
}

component Page {
    state log: [string] = []

    Sender($log).onAsk { n =>
        let v = await api.fetch(n)
        log.append(v)
    }
}"#,
    );
    assert!(view.tap("send"));
    let call = calls(&mut view)[0];
    assert_eq!(state(&view, "log"), &Value::list(vec![Value::string("outer")]));
    view.answer(call, Ok(Value::string("inner")));
    assert_eq!(state(&view, "log"), &Value::list(vec![Value::string("outer"), Value::string("inner")]));
}

const NAP: &str = r"state log: [bool] = []

public async func nap(ms: number) {
    await sleep(ms / 1000)
    log.append(true)
}";

#[test]
fn a_short_sleep_wakes_at_the_next_update() {
    let mut view = view("int", NAP);
    view.send("nap", &[Value::Int(0)]);
    assert_eq!(state(&view, "log").as_list().map(<[Value]>::len), Some(0), "never inside the call that started it");
    assert!(view.needs_update());
    view.update(START);
    assert_eq!(state(&view, "log"), &Value::list(vec![Value::Bool(true)]));
    view.send("nap", &[Value::Double(f64::NAN)]);
    view.update(START);
    assert_eq!(state(&view, "log").as_list().map(<[Value]>::len), Some(2));
}

#[test]
fn a_sleep_has_no_timeout_of_its_own() {
    let mut view = view("int", NAP);
    view.send("nap", &[Value::Int(120_000)]);
    view.update(START + 90.0);
    assert_eq!(state(&view, "log").as_list().map(<[Value]>::len), Some(0));
    view.update(START + 120.0);
    assert_eq!(state(&view, "log"), &Value::list(vec![Value::Bool(true)]), "past the 60 s an app's call gets");
}

#[test]
fn a_failure_with_no_catch_is_reported() {
    let mut view = view(
        "int",
        r"public async func go() { let a = await api.fetch(1) }
public async func late() { let b = await(timeout: 0) api.fetch(2) }",
    );
    view.send("go", &[]);
    let call = calls(&mut view)[0];
    view.answer(call, Err(Value::string("offline")));
    view.send("late", &[]);
    let mut failed = Vec::new();
    while let Some(event) = view.next_event() {
        if let Event::Failed { function, error } = event {
            failed.push((view.document().functions[function as usize].to_string(), error.text()));
        }
    }
    assert_eq!(
        failed,
        [("api.fetch".to_string(), "offline".to_string()), ("api.fetch".to_string(), "timeout".to_string())]
    );
}

#[test]
fn cancelling_awaits_frees_their_actions() {
    let mut view = view(
        "int",
        r#"state log: [int] = []

Button("Load")
    .onTap(latest: true) {
        let v = await api.fetch(1)
        log.append(v)
    }
    .id("load")
Button("Stop")
    .onTap(exclusive: true) {
        let v = await api.fetch(0)
        log.append(v)
    }
    .id("stop")"#,
    );
    assert!(view.tap("load"));
    let first = calls(&mut view)[0];
    assert!(view.tap("stop"));
    let stopping = calls(&mut view)[0];
    assert!(view.tap("load"));
    let mut events = Vec::new();
    while let Some(event) = view.next_event() {
        events.push(event);
    }
    assert!(matches!(events[0], Event::Cancel { call, .. } if call == first));
    let Event::Await { call: second, .. } = events[1] else { panic!("{events:?}") };
    assert!(view.tap("stop"));
    assert!(calls(&mut view).is_empty(), "the running action keeps its place");
    assert!(!view.answer(first, Ok(Value::Int(1))));
    assert!(view.answer(stopping, Ok(Value::Int(0))));
    assert!(view.answer(second, Ok(Value::Int(2))));
    assert_eq!(state(&view, "log"), &Value::list(vec![Value::Int(0), Value::Int(2)]));
}

#[test]
fn each_answer_runs_with_a_fresh_step_allowance() {
    let mut view = view(
        "int?",
        r"state n = 0

public async func go() {
    let v = await api.fetch(1)
    for i in range(10000) {
        n += 1
    }
    let w = await api.fetch(2)
    for i in range(10000) {
        n += 1
    }
}",
    );
    view.send("go", &[]);
    let first = calls(&mut view)[0];
    view.answer(first, Ok(Value::Null));
    let second = calls(&mut view)[0];
    view.answer(second, Ok(Value::Null));
    assert_eq!(state(&view, "n").as_int(), Some(20_000));
}
