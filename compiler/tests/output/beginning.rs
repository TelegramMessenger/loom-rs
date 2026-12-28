use loom_page::{ActionOp, Overlap, Value};

use crate::shown::Shown;
use crate::told::told;
use crate::written::{document, page, state, whole, why_not_whole};

fn given(source: &str, values: &[(&str, Value)]) -> Shown {
    Shown::open(document(source), values)
}

#[test]
fn a_page_says_which_of_its_parameters_it_needs() {
    let page =
        document("component Main(user: string, size: int = 14, title: string? = nil, all: [int]) { Text(user) }");
    let extra = page.extra.as_ref().unwrap();
    let names: Vec<&str> = extra.needed.iter().map(|slot| &*page.state[*slot as usize].name).collect();
    assert_eq!(names, ["user", "all"]);
}

#[test]
fn a_first_value_is_worked_out_from_what_the_app_gives() {
    let source = "let base = 10
        func twice(n: int) -> int = n * 2
        component Main(size: int = 14, name: string = \"\", wide: int = twice(21)) {
            state chosen = once(size)
            state after = once(chosen + 1)
            state many = once([chosen, after, twice(base)])
            state title = once(name == \"\" ? nil : name)
            state still = 7
            state left = once(size + 1)
            Text(\"\\(chosen)\")
        }";
    let page = given(source, &[]);
    let list = |values: &[i64]| Value::list(values.iter().map(|n| Value::Int(*n)).collect());
    let ints = |page: &Shown, names: &[&str]| names.iter().map(|name| state(page, name)).collect::<Vec<_>>();
    assert_eq!(ints(&page, &["wide", "chosen", "after", "left"]), [42, 14, 15, 15].map(Value::Int));
    assert_eq!((state(&page, "many"), state(&page, "title")), (list(&[14, 15, 20]), Value::Null));
    let page = given(source, &[("size", Value::Int(3)), ("name", Value::string("Cats"))]);
    assert_eq!(ints(&page, &["wide", "chosen", "after", "left"]), [42, 3, 4, 4].map(Value::Int));
    assert_eq!((state(&page, "many"), state(&page, "title")), (list(&[3, 4, 20]), Value::string("Cats")));
    let first = document(source).extra.unwrap().first.len();
    assert_eq!(first, 5, "a value that is known needs no work");
}

#[test]
fn a_first_value_no_longer_follows_what_it_is_made_from() {
    let mut page = whole("component Main(size: int = 14) { state chosen = once(size) Text(\"\\(chosen)\") }");
    page.set("size", Value::Int(20));
    assert_eq!(state(&page, "chosen"), Value::Int(14));
}

#[test]
fn a_change_of_a_source_tells_the_old_and_the_new_value() {
    let changes = |how: &str| {
        format!("component Main {{ state all: [int] = [] from pick() on change(of: all) {{ {how} }} Text(\"a\") }}")
    };
    let source = |how: &str| changes(how).replace("pick()", "rows()");
    let list = |n: i64| Value::list(vec![Value::Int(n)]);
    let mut page = whole(&source("old, now => save(old.count() * 10 + now.count())"));
    page.deliver(list(1));
    assert_eq!(page.did(), "save[Int(1)]\n");
    page.deliver(list(2));
    assert_eq!(page.did(), "save[Int(11)]\n");
    page.deliver(list(2));
    assert_eq!(page.did(), "");
    let extra = |how: &str| document(&source(how)).extra.unwrap().changes[0].takes_values;
    assert!(extra("old, now => save(now.count())"));
    assert!(!extra("save(all.count())"));
}

#[test]
fn a_change_reads_the_page_and_waits() {
    let source = "component Main {
        state all: [int] = [] from rows()
        state n = 0
        let twice = all.count() * 2 + n
        on change(of: all) { old, now => n = await pick(); save(twice + n + old.count() + now.count()) }
        Text(\"a\")
    }";
    let mut page = whole(source);
    page.deliver(Value::list(vec![Value::Int(1), Value::Int(2)]));
    page.answer(Ok(Value::Int(100)));
    let did = page.did();
    assert!(did.ends_with("save[Int(206)]\n"), "{did}");
}

#[test]
fn a_later_run_ends_the_earlier_one() {
    let button = "component Main { state n = 0 VStack { Button(\"Go\").onTap(latest: true) { let found = await pick(); n += found } Text(\"\\(n)\") } }";
    assert_eq!(document(button).actions.iter().filter(|action| action.overlap == Overlap::Latest).count(), 1);
    let mut page = whole(button);
    page.click("Go");
    page.click("Go");
    assert_eq!(page.did(), "await pick[]\ncancel pick\nawait pick[]\n");
    page.answer(Ok(Value::Int(10)));
    assert_eq!(state(&page, "n"), Value::Int(10));
}

fn curves(body: &str) -> Vec<(i32, Option<String>)> {
    let page = page(body);
    let mut found = Vec::new();
    for op in page.actions.iter().flat_map(|action| &action.ops) {
        if let ActionOp::Animate { duration, curve, .. } = op {
            found.push((*duration, curve.map(|curve| format!("{:?}", page.exprs[curve as usize].code))));
        }
    }
    found
}

#[test]
fn a_block_moves_along_its_curve() {
    let tap = |curve: &str| format!("Text(words).onTap {{ withAnimation({curve}) {{ on = true }} }}");
    assert_eq!(curves(&tap(".ease(0.3)")), [(300, None)]);
    for (curve, parts) in [
        (".easeOut(0.2)", &["easeOut", "0.2"][..]),
        (".spring(duration: 0.4, bounce: 0.2)", &["0.4", "0.2"]),
        (".bezier(0.1, 0.2, 0.3, 0.4, 0.5)", &["0.1", "0.4", "0.5"]),
        ("on ? .linear(0.1) : .ease(0.3)", &["Slot(0)", "linear", "0.3"]),
    ] {
        let found = curves(&tap(curve));
        let [(0, Some(code))] = &found[..] else { panic!("{curve}: {found:?}") };
        assert!(parts.iter().all(|part| code.contains(part)), "{curve}: {code}");
    }
}

#[test]
fn a_block_that_waits_keeps_the_curve_it_began_with() {
    let body = "Text(words).onTap {
        withAnimation(on ? .linear(0.1) : .easeOut(0.3)) { on = true; let found = await pick(); n = found }
    }";
    let found = curves(body);
    assert!(found.len() >= 2 && found.iter().all(|one| *one == found[0]), "{found:?}");
    assert!(found[0].1.as_ref().unwrap().contains("[Local("), "{found:?}");
}

#[test]
fn a_page_reads_the_time() {
    let source = "component Main {
        state opened = time.now()
        state tapped = 0.0
        VStack { Button(\"Go\").onTap { tapped = time.seconds(time.now()) - time.seconds(opened); let from = time.now(); await sleep(2); save(time.seconds(time.now()) - time.seconds(from)) } }
    }";
    let mut page = whole(source);
    let opened = state(&page, "opened").as_double().unwrap();
    page.wait(3.0);
    page.click("Go");
    assert_eq!(state(&page, "opened").as_double().unwrap(), opened);
    assert_eq!(state(&page, "tapped").as_double().map(f64::round), Some(3.0));
    page.wait(2.0);
    assert!(page.did().starts_with("save[Double(2.0"), "{}", page.did());
    let without = document("component Main { Text(\"a\") }");
    assert_eq!((without.extra.unwrap().time, without.state.len()), (None, 0));
}

#[test]
fn a_sleep_that_ends_gives_nothing() {
    let race = "component Main {
        state n = 0
        Button(\"Go\").onTap { let found = await race(pick(), sleep(2)); n = found ?? 50 }
    }";
    let mut page = whole(race);
    page.click("Go");
    page.wait(2.0);
    assert_eq!(state(&page, "n"), Value::Int(50));
    page.click("Go");
    page.answer(Ok(Value::Int(7)));
    assert_eq!(state(&page, "n"), Value::Int(7));
}

#[test]
fn a_page_may_name_a_function_as_the_engine_names_its_own() {
    let source = "component Main {
        state n = 0
        public func key(by: int) { n += by }
        public func change(by: int) { n += by }
        Text(\"\\(n)\").onKey(\"Enter\") { n += 100 }
    }";
    let mut page = whole(source);
    assert!(page.key("return", 0));
    assert_eq!(state(&page, "n"), Value::Int(100));
    assert!(page.view.send("key", &[Value::Int(5)]));
    page.update();
    assert_eq!(state(&page, "n"), Value::Int(105));
    let names: Vec<String> = document(source).handlers.iter().map(|handler| handler.name.to_string()).collect();
    assert_eq!(names, ["key", "change", ".key"]);
}

#[test]
fn a_first_value_may_be_in_pixels() {
    let page = whole("component Main { state wide = 10px Rectangle().frame(width: wide) }");
    assert_eq!(state(&page, "wide").as_double(), Some(10.0));
}

#[test]
fn what_a_page_begins_with_is_told() {
    let page = document(
        "component Main(user: string) {
            state name = once(user)
            state opened = time.now()
            state all: [int] = [] from rows()
            on change(of: all) { save(1) }
            Text(name)
        }",
    );
    let told = told(&page);
    for line in ["needs user\n", "name begins as Slot(0)\n", "#time is the time\n", "on change of source 0 false\n"] {
        assert!(told.contains(line), "{line}{told}");
    }
}

#[test]
fn a_change_of_the_frame_s_time_is_told_in_seconds() {
    let page = "component Main { state t = 0.0 from time.frame() on change(of: t) { old, now => save(now); save(t); save(old) } Text(\"\\(t)\") }";
    let mut page = whole(page);
    page.wait(0.25);
    let did = page.did();
    assert!(did.starts_with("save[Double(0.233)]\nsave[Double(0.233)]\nsave["), "{did}");
}

#[test]
fn a_first_value_from_the_environment_is_refused() {
    for first in ["once(!env.reducedMotion)", "once(moves())"] {
        let page =
            format!("component Main {{ func moves() = !env.reducedMotion state on = {first} Text(\"\\(on)\") }}");
        let why = why_not_whole(&page);
        assert!(why.contains("`env.reducedMotion` in a first value"), "{first}: {why}");
    }
}

#[test]
fn a_page_with_more_than_its_file_holds_is_refused() {
    let many = |count: usize, one: &dyn Fn(usize) -> String| (0..count).map(one).collect::<String>();
    let sources = many(65, &|n| format!("state s{n}: [int] = [] from rows()\n"));
    let sliders = many(257, &|_| "Slider($all[0]).onChange(exclusive: true) { save(1) }\n".to_owned());
    for (page, why) in [
        (format!("component Main {{ {sources} Text(\"a\") }}"), "too much for one place"),
        (format!("component Main {{ state all = [0.5] VStack {{ {sliders} }} }}"), "too much for one place"),
    ] {
        let said = why_not_whole(&page);
        assert!(said.contains(why), "{said}");
    }
}

#[test]
fn each_handler_that_the_engine_calls_loads_from_the_file() {
    let page = document(
        "component Main {
            state words = \"\"
            state rows = range(4)
            VStack {
                TextField($words).onKey(\"Escape\") { save(1) }
                List { for row in rows { Text(\"\\(row)\") } }.onLoadMore { save(2) }
            }.onKey(\"Enter\") { save(3) }
        }",
    );
    let names: Vec<&str> = page.handlers.iter().map(|handler| &*handler.name).collect();
    assert_eq!(names, [".key", ".fieldKey", ".loadMore"]);
}

#[test]
fn no_two_handlers_share_a_name() {
    let page = document(
        "component Runner { event run() Button(\"Run\").onTap { emit run() } }
        component Main {
            state on = false
            VStack {
                Toggle($on).onChange(exclusive: true) { save(1) }
                Runner().onRun(exclusive: true) { await sleep(1); save(2) }
            }.onKey(\"Enter\", exclusive: true) { save(3) }
        }",
    );
    let mut names: Vec<&str> = page.handlers.iter().map(|handler| &*handler.name).collect();
    let count = names.len();
    names.sort();
    names.dedup();
    assert!(count >= 3 && names.len() == count, "{:?}", page.handlers);
}
