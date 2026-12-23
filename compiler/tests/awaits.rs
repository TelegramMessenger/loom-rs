use std::fs;
use std::path::Path;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_page::Value;
use loom_page::view::{Event, Logic, View};

const START: f64 = 1_750_000_000.0;

fn view(body: &str) -> View {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let source = format!("title \"Awaits\"\nimport api\nimport time\n{body}\nText(\"x\")\n");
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
        "state errors = 0\n\
         on one() {\n    try {\n        let v = await api.fetch(1)\n    } catch e {\n        errors += 1\n    }\n}\n\
         on two() {\n    try {\n        let v = await all(api.fetch(1), api.fetch(2))\n    } catch e {\n        errors += 1\n    }\n}",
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
        "state error = nil\nstate result = nil\n\
         on go(t) {\n    try {\n        let v = await(timeout: t) api.fetch(1)\n        result = v\n    } catch e {\n        error = e\n    }\n}",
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
    let mut view =
        view("state log = []\nexclusive on load(id) {\n    let v = await api.fetch(id)\n    log.append(v)\n}");
    let action = view.document().handlers[0].action as u32;
    view.perform(action, 1, &[], &[Value::Int(1)]);
    view.perform(action, 1, &[], &[Value::Int(2)]);
    view.perform(action, 2, &[], &[Value::Int(3)]);
    let waiting = calls(&mut view);
    assert_eq!(waiting.len(), 2);
    view.answer(waiting[0], Err(Value::string("no")));
    view.perform(action, 1, &[], &[Value::Int(4)]);
    assert_eq!(calls(&mut view).len(), 1, "a failure with no catch ends the action");
}

#[test]
fn an_emitted_handler_waits_alone() {
    let mut view = view(
        "state log = []\n\
         on outer() {\n    emit(\"inner\", 1)\n    log.append(\"outer\")\n}\n\
         on inner(n) {\n    let v = await api.fetch(n)\n    log.append(v)\n}",
    );
    view.send("outer", &[]);
    let call = calls(&mut view)[0];
    assert_eq!(state(&view, "log"), &Value::list(vec![Value::string("outer")]));
    view.answer(call, Ok(Value::string("inner")));
    assert_eq!(state(&view, "log"), &Value::list(vec![Value::string("outer"), Value::string("inner")]));
}

#[test]
fn a_short_sleep_wakes_at_the_next_update() {
    let mut view = view("state log = []\non nap(ms) {\n    let ok = await time.sleep(ms)\n    log.append(ok)\n}");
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
    let mut view = view("state log = []\non nap(ms) {\n    let ok = await time.sleep(ms)\n    log.append(ok)\n}");
    view.send("nap", &[Value::Int(120_000)]);
    view.update(START + 90.0);
    assert_eq!(state(&view, "log").as_list().map(<[Value]>::len), Some(0));
    view.update(START + 120.0);
    assert_eq!(state(&view, "log"), &Value::list(vec![Value::Bool(true)]), "past the 60 s an app's call gets");
}

#[test]
fn a_failure_with_no_catch_is_reported() {
    let mut view = view(
        "on go() {\n    let a = await api.fetch(1)\n}\non late() {\n    let b = await(timeout: 0) api.fetch(2)\n}",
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
        "state log = []\n\
         exclusive on load(id) {\n    let v = await api.fetch(id)\n    log.append(v)\n}\n\
         exclusive on stop() {\n    time.cancelAwaits()\n    let v = await api.fetch(0)\n    log.append(v)\n}",
    );
    view.send("load", &[Value::Int(1)]);
    let first = calls(&mut view)[0];
    view.send("stop", &[]);
    let mut events = Vec::new();
    while let Some(event) = view.next_event() {
        events.push(event);
    }
    assert!(matches!(events[0], Event::Cancel { call, .. } if call == first));
    let Event::Await { call: stopping, .. } = events[1] else { panic!("{events:?}") };
    view.send("stop", &[]);
    assert!(calls(&mut view).is_empty(), "the running action keeps its place");
    view.send("load", &[Value::Int(2)]);
    assert_eq!(calls(&mut view).len(), 1, "the cancelled one doesn't");
    assert!(!view.answer(first, Ok(Value::Int(1))));
    assert!(view.answer(stopping, Ok(Value::Int(0))));
    assert_eq!(state(&view, "log"), &Value::list(vec![Value::Int(0)]));
}

#[test]
fn each_answer_runs_with_a_fresh_step_allowance() {
    let mut view = view(
        "state n = 0\n\
         on go() {\n    let v = await api.fetch(1)\n    for i in range(10000) { n += 1 }\n    \
         let w = await api.fetch(2)\n    for i in range(10000) { n += 1 }\n}",
    );
    view.send("go", &[]);
    let first = calls(&mut view)[0];
    view.answer(first, Ok(Value::Null));
    let second = calls(&mut view)[0];
    view.answer(second, Ok(Value::Null));
    assert_eq!(state(&view, "n").as_int(), Some(20_000));
}

#[test]
fn a_component_that_waits_or_loops_changes_the_part_it_was_given() {
    let mut view = view(
        "type Row { count: int, name: string }\n\
         state flags = [false, false]\n\
         state rows: [Row] = [[\"count\": 1, \"name\": \"\"], [\"count\": 1, \"name\": \"\"]]\n\
         state settings = [\"name\": \"\"]\n\
         component Flip(on) { Text(\"\").onTap { await api.fetch(1); on.toggle() } }\n\
         component Add(n) { Text(\"\").onTap { for i in range(3) { n += i } } }\n\
         component Name(name) { Text(\"\").onTap { name = name == \"\" ? await api.fetch(1) : \"\" } }\n\
         VStack {\n\
             for flag, i in flags key i { Flip(on: $flags[i]).id(\"flag\\(i)\") }\n\
             for row, i in rows key i { Add(n: $rows[i].count).id(\"count\\(i)\") }\n\
             Name(name: $rows[0].name).id(\"row\")\n\
             Name(name: $settings.name).id(\"settings\")\n\
         }",
    );
    assert!(view.tap("flag1"));
    let call = calls(&mut view)[0];
    assert_eq!(state(&view, "flags").text(), "[false, false]");
    assert!(view.answer(call, Ok(Value::Null)));
    assert_eq!(state(&view, "flags").text(), "[false, true]");

    assert!(view.tap("count1"));
    assert_eq!(state(&view, "rows").text(), "[{count: 1, name: }, {count: 4, name: }]");

    for (id, name, expected) in
        [("row", "rows", "[{count: 1, name: Ann}, {count: 4, name: }]"), ("settings", "settings", "{name: Ann}")]
    {
        assert!(view.tap(id));
        let call = calls(&mut view)[0];
        assert!(view.answer(call, Ok(Value::string("Ann"))));
        assert_eq!(state(&view, name).text(), expected);
    }
}
