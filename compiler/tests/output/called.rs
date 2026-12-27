use loom_page::Value;

use crate::shown::Shown;
use crate::written::{document, state, whole};

const BODIES: [&str; 15] = [
    "n += by",
    "n += by; save(by); n += by; save(n)",
    "save(twice); n = by; save(twice); save(by)",
    "if by > 2 { n = by } else { return }; save(n)",
    "for one in all { n += one * by }; save(n)",
    "switch way { case .up: n = by\nelse: n = -by }; save(n)",
    "other(by); other(by + 1); save(n)",
    "emit went(by); n += by; emit went(n)",
    "withAnimation(.easeOut(0.2)) { n += by }; save(n)",
    "after(0.1) { n += by; save(twice) }; save(n)",
    "n += 1; await sleep(0.1); n += by; save(twice); save(by)",
    "await slow(by); save(n); await slow(by)",
    "try { let got = await pick(); n = got + by } catch error { n = by }; save(n)",
    "for one in all { await sleep(0.1); n += one; save(by) }",
    "all[0] = by; pair.a.b = by; words = \"\\(by)\"; save(all[0] + pair.a.b)",
];

fn page(names: [&str; 2], body: &str, caller: &str) -> Shown {
    let [name, mark] = names;
    whole(&format!(
        "type Inner {{ b: int }}
        type Pair {{ a: Inner }}
        enum Way {{ up, down }}
        component Sender {{ event sent(value: int) Button(\"Go\").onTap {{ emit sent(3) }} }}
        component Main {{
            event went(value: int)
            state n = 3
            state all = [1, 2]
            state words = \"\"
            state pair = Pair(a: Inner(b: 1))
            state way: Way = .up
            let twice = n * 2
            func other(by: int) {{ n += by }}
            func slow(by: int) {{ await sleep(0.1); n += by }}
            public func {name}(by: int) {{ {body} }}
            func through(by: int) {{ {name}(by) }}
            VStack {{ Text(\"\\(twice) \\(twice)\") {caller} }}{mark}
        }}"
    ))
}

fn after(mut page: Shown, start: impl FnOnce(&mut Shown)) -> String {
    start(&mut page);
    if page.awaits() {
        page.answer(Ok(Value::Int(40)));
    }
    for _ in 0..6 {
        page.wait(0.11);
    }
    let states = ["n", "all", "words", "pair"].map(|name| format!("{:?}\n", state(&page, name)));
    format!("{}{}", page.did(), states.concat())
}

fn by_the_app(names: [&str; 2], body: &str, value: i64) -> String {
    after(page(names, body, "Button(\"Go\")"), |page| {
        assert!(page.view.send(names[0], &[Value::Int(value)]));
        page.update();
    })
}

fn by_the_page(names: [&str; 2], body: &str, caller: &str) -> String {
    after(page(names, body, caller), |page| page.click("Go"))
}

#[test]
fn a_call_by_the_app_and_one_by_the_page_do_the_same() {
    for body in BODIES {
        for (given, value) in [("5", 5), ("n", 3), ("twice", 6)] {
            let app = by_the_app(["go", ""], body, value);
            for caller in [
                format!("Button(\"Go\").onTap {{ go({given}) }}"),
                format!("Button(\"Go\").onTap(exclusive: true) {{ go({given}) }}"),
                format!("Button(\"Go\").onTap(latest: true) {{ go({given}) }}"),
                format!("Button(\"Go\").onTap {{ if n > 0 {{ go({given}) }} }}"),
                format!("Button(\"Go\").onTap {{ let given = {given}; through(given) }}"),
                format!("Sender().onSent {{ value => go({given}) }}"),
            ] {
                assert_eq!(by_the_page(["go", ""], body, &caller), app, "{body}\n{caller}");
            }
        }
    }
}

#[test]
fn a_page_calls_a_function_that_has_one_of_the_engine_s_names() {
    let key = ".onKey(\"Enter\") { save(0) }";
    for names in [["key", key], ["change", key], ["link", key], ["loadMore", key], ["fieldKey", key], ["keyUp", key]] {
        for body in [BODIES[0], BODIES[10]] {
            let caller = format!("Button(\"Go\").onTap {{ {}(5) }}", names[0]);
            assert_eq!(by_the_page(names, body, &caller), by_the_app(names, body, 5), "{names:?} {body}");
        }
    }
}

#[test]
fn a_page_may_call_its_public_function_from_everywhere() {
    let page = |body: &str| {
        whole(&format!(
            "component Main {{
                state n = 0
                state on = false
                state all: [int] = [] from rows()
                public func go(by: int) {{ n += by }}
                public func far(by: int) {{ await sleep(0.1); go(by); go(by) }}
                on change(of: all) {{ go(1) }}
                VStack {{ Text(\"\\(n)\") Toggle($on).onChange {{ go(10) }} Button(\"Go\").onTap {{ {body} }} }}.onKey(\"Enter\") {{ go(100) }}
            }}"
        ))
    };
    let mut one = page("");
    one.deliver(Value::list(vec![Value::Int(1)]));
    one.change(0, Value::Bool(true));
    assert!(one.key("return", 0));
    assert_eq!(state(&one, "n"), Value::Int(111));
    for (body, n) in [
        ("far(2)", 4),
        ("await far(2); go(3)", 7),
        ("after(0.1) { go(2) }", 2),
        ("withAnimation(.easeOut(0.1)) { go(2) }", 2),
        ("for one in range(3) { go(one) }", 3),
        ("try { let got = await pick(); go(got) } catch error { go(2) }", 40),
    ] {
        let mut page = page(body);
        page.click("Go");
        if page.awaits() {
            page.answer(Ok(Value::Int(40)));
        }
        page.wait(0.11);
        page.wait(0.11);
        assert_eq!(state(&page, "n"), Value::Int(n), "{body}");
    }
}

#[test]
fn a_page_that_calls_its_public_function_has_it_for_the_app_too() {
    let source = "component Main { state n = 0 public func go(by: int) { n += by } Button(\"Go\").onTap { go(5) } }";
    let page = document(source);
    let handlers: Vec<_> = page.handlers.iter().map(|handler| (&*handler.name, handler.parameters)).collect();
    assert_eq!(handlers, [("go", 1)]);
}
