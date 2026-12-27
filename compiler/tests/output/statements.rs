use loom_page::Value;

use crate::kept::Kept;
use crate::shown::Shown;
use crate::steps::scrolled;
use crate::told::told;
use crate::written::{document, page, shown, state, whole, why_not, why_not_whole};

#[test]
fn changes_do_what_they_did() {
    let mut kept = Kept::of("changes_do_what_they_did");
    kept.same_clicks(&[
        "n = 5",
        "n += 2; n *= 3; n -= 1",
        "part = part / 2",
        "on = !on",
        "words += \"!\"",
        "all.append(n)",
        "all[1] = 7",
        "all[0] += 1",
        "all.remove(at: 0)",
        "let twice = n * 2; n = twice; save(twice)",
        "var sum = 0; for one in all { sum += one }; save(sum)",
        "for one, i in all { if one > 7 { return }; save(one + i) }",
        "if n > 2 { return }; n += 1; save(n)",
        "if on { n = 1 } else if n > 1 { n = 9 } else { n += 1 }",
    ]);
}

#[test]
fn timers_do_what_they_did() {
    let mut kept = Kept::of("timers_do_what_they_did");
    kept.same_clicks(&[
        "after(0.3) { n += 1 }",
        "after(0.3) { save(n) }; n += 1",
        "debounce(0.3) { n += 1 }",
        "throttle(0.3) { n += 1 }",
        "await sleep(0.2); n += 1",
        "n += 1; await sleep(0.2); save(n); await sleep(0.2); save(n)",
    ]);
}

#[test]
fn an_animation_carries_what_its_block_changes() {
    let mut kept = Kept::of("an_animation_carries_what_its_block_changes");
    kept.same_clicks(&["withAnimation(.linear(0.2)) { n += 1 }", "withAnimation(.ease(0.4)) { n += 1 }"]);
    kept.same_documents(&["Text(words).onTap { withAnimation(.ease(0.4)) { n += 1 } }"]);
}

#[test]
fn a_timer_is_cancelled() {
    let mut page = whole(
        "component Main {
            state n = 0
            state timer: Timer? = nil
            VStack {
                Button(\"Go\").onTap { timer = every(1) { n += 1 } }
                Button(\"Stop\").onTap { if let timer { timer.cancel() } }
                Text(\"\\(n)\")
            }
        }",
    );
    page.click("Go");
    (0..3).for_each(|_| page.wait(1.0));
    assert_eq!(state(&page, "n"), Value::Int(3));
    page.click("Stop");
    (0..3).for_each(|_| page.wait(1.0));
    assert_eq!(state(&page, "n"), Value::Int(3));
}

#[test]
fn a_debounce_in_a_row_is_the_row_s_own() {
    let mut page =
        shown("VStack { for one in all key one { Button(\"\\(one)\").onTap { debounce(0.3) { save(one) } } } }");
    page.click("3");
    page.click("5");
    page.click("3");
    page.wait(1.0);
    assert_eq!(page.did(), "save[Int(5)]\nsave[Int(3)]\n");
}

fn asks(body: &str) -> Shown {
    whole(&format!(
        "extern async func seek(text: string) -> int?
        extern async func ask(text: string) -> bool
        component Main {{ state n = 0 state on = false state words = \"\" Button(\"Go\").onTap {{ {body} }} }}"
    ))
}

#[test]
fn an_action_waits_for_the_app() {
    let mut page = asks("n = 1; let found = await seek(\"a\"); n = found ?? 9");
    page.click("Go");
    assert_eq!(page.did(), "await seek[String(\"a\")]\n");
    assert_eq!(state(&page, "n"), Value::Int(1));
    page.answer(Ok(Value::Int(4)));
    assert_eq!(state(&page, "n"), Value::Int(4));
}

#[test]
fn what_stands_after_a_call_that_waits_runs_when_it_is_done() {
    let page = |members: &str, action: &str| {
        whole(&format!(
            "component Main {{ state n = 0\n{members}\n\
             Button(\"Go\").onTap {{ {action} }} }}"
        ))
    };
    let slow = "func rest() { save(1); await sleep(1); save(2) }\nfunc outer() { rest(); save(3) }";
    for action in ["outer(); save(4)", "await outer(); save(4)"] {
        let mut page = page(slow, action);
        page.click("Go");
        let early = page.did();
        assert!(early.starts_with("save[Double(1.0)]") && early.matches("save").count() == 1, "{early}");
        page.wait(1.5);
        let did = page.did();
        let saves: Vec<&str> = did.lines().filter(|line| line.starts_with("save")).collect();
        assert_eq!(saves, ["save[Double(2.0)]", "save[Double(3.0)]", "save[Double(4.0)]"], "{action}");
    }
    let early = "async func still() { save(1) }\nasync func early(a: int) -> int { save(a); return a + 1 }\n\
                 async func short(a: int) = a * 2";
    for (action, wanted) in [
        ("still(); save(2)", vec![1, 2]),
        ("await still(); save(2)", vec![1, 2]),
        ("let a = await early(1); save(a); n = await early(3); save(n)", vec![1, 2, 3, 4]),
        ("await early(1); save(5)", vec![1, 5]),
        ("let a = await short(2); save(a); save(5)", vec![4, 5]),
        ("for i in [1, 2] { let a = await short(i); save(a) }; save(9)", vec![2, 4, 9]),
    ] {
        let mut page = page(early, action);
        page.click("Go");
        page.wait(0.5);
        let wanted: String = wanted.iter().map(|n| format!("save[Int({n})]\n")).collect();
        assert_eq!(page.did().replace("Double", "Int").replace(".0)", ")"), wanted, "{action}");
    }
}

#[test]
fn a_failure_is_caught() {
    let mut page = asks("try { let found = await seek(\"a\"); n = found ?? 0 } catch e { words = e }");
    page.click("Go");
    page.answer(Err(Value::string("gone")));
    assert_eq!(state(&page, "words"), Value::string("gone"));
    page.click("Go");
    page.answer(Ok(Value::Int(3)));
    assert_eq!(state(&page, "n"), Value::Int(3));
}

#[test]
fn an_action_waits_for_all_or_the_first() {
    let mut page = asks("let both = await all(seek(\"a\"), seek(\"b\")); n = (both[0] ?? 0) + (both[1] ?? 0)");
    page.click("Go");
    page.answer(Ok(Value::Int(4)));
    assert_eq!(state(&page, "n"), Value::Int(0));
    page.answer(Ok(Value::Int(5)));
    assert_eq!(state(&page, "n"), Value::Int(9));
    let mut page = asks("let one = await race(seek(\"a\"), seek(\"b\")); n = one ?? 9");
    page.click("Go");
    page.answer(Ok(Value::Int(6)));
    assert_eq!(state(&page, "n"), Value::Int(6));
}

#[test]
fn an_action_waits_no_longer_than_a_sleep() {
    let mut page = asks("n = 1; await race(ask(\"a\"), sleep(2)); n = 5");
    page.click("Go");
    page.wait(1.0);
    assert_eq!(state(&page, "n"), Value::Int(1));
    page.wait(2.0);
    assert_eq!(state(&page, "n"), Value::Int(5));
}

#[test]
fn a_wait_ends_after_its_time() {
    let mut page =
        asks("try { let found = await(timeout: 2) seek(\"a\"); n = found ?? 0 } catch e { words = \"late\" }");
    page.click("Go");
    page.wait(3.0);
    assert_eq!(state(&page, "words"), Value::string("late"));
}

#[test]
fn an_exclusive_tap_runs_once() {
    let mut page =
        whole("component Main { state n = 0 Button(\"Go\").onTap(exclusive: true) { n += 1; await sleep(1) } }");
    page.click("Go");
    page.click("Go");
    assert_eq!(state(&page, "n"), Value::Int(1));
    page.wait(2.0);
    page.click("Go");
    assert_eq!(state(&page, "n"), Value::Int(2));
}

#[test]
fn a_page_scrolls_and_moves_the_keyboard() {
    let rows = "for one in all key one { Text(\"\\(one)\").id(\"\\(one)\").frame(height: 400) }";
    let mut kept = Kept::of("a_page_scrolls_and_moves_the_keyboard");
    for action in [
        "scroll.to(\"list\", .end)",
        "scroll.to(\"8\")",
        "scroll.to(\"8\", .nearest)",
        "scroll.to(\"5\", .center, animated: false)",
        "scroll.to(\"5\", .start, animated: false)",
        "scroll.to(\"list\", offset: 90)",
    ] {
        let document = page(&format!("ScrollView {{ Button(\"Go\").onTap {{ {action} }} {rows} }}.id(\"list\")"));
        let (told, did) = scrolled(document);
        kept.same(action, &told);
        assert!(did.starts_with("scroll "), "{action} {did}");
    }
    let mut page = shown(
        "VStack { Button(\"Go\").onTap { ui.focus(\"name\") } Button(\"Away\").onTap { ui.unfocus() } TextField($words).id(\"name\").onFocus { e => on = e.focused } }",
    );
    page.click("Go");
    let did = page.did();
    assert!(did.starts_with("focus ") || state(&page, "on") == Value::Bool(true), "{did}");
}

#[test]
fn a_page_scrolls_to_a_row_by_its_key() {
    let page = |rows: &str, action: &str| {
        whole(&format!(
            "enum Way {{ up, down, left }}
            type Line {{ id: int, name: string, way: Way }}
            component Lines(from: [Line]) {{ for line in from key line.id {{ Row(name: line.name) }} }}
            component Row(name: string) {{ Text(name).frame(height: 400) }}
            component Main {{
                state all = [Line(id: 7, name: \"a\", way: .up), Line(id: 5, name: \"b\", way: .down), Line(id: 9, name: \"c\", way: .left)]
                state chosen: int? = 5 state none: int? = nil
                let last = all.last()?.id ?? 0
                VStack {{ Button(\"Go\").id(\"go\").onTap {{ {action} }} {rows} }}
            }}"
        ))
    };
    let list = |rows: &str| format!("List {{ {rows} }}.id(\"list\").frame(height: 500)");
    let by_id = "for line in all key line.id { Text(line.name).frame(height: 400) }";
    for (rows, action, scrolled) in [
        (by_id, "scroll.to(\"list\", row: 5, .start, animated: false)", "scroll 400"),
        (by_id, "scroll.to(\"list\", row: 5, .center, animated: false)", "scroll 350"),
        (by_id, "scroll.to(\"list\", row: 5, .end, animated: false)", "scroll 300"),
        (by_id, "scroll.to(\"list\", row: 5, animated: false)", "scroll 300"),
        (by_id, "scroll.to(\"list\", row: 5)", "scroll 300"),
        (by_id, "scroll.to(\"list\", row: 5, .start)", "scroll 400"),
        (by_id, "scroll.to(\"list\", row: chosen, .start)", "scroll 400"),
        (by_id, "scroll.to(\"list\", row: last, .end)", "scroll 700"),
        (by_id, "all.append(Line(id: 3, name: \"d\", way: .up)); scroll.to(\"list\", row: 3, .end)", "scroll 1100"),
        (by_id, "scroll.to(\"list\", row: 1, .start)", ""),
        (by_id, "scroll.to(\"list\", row: none, .start)", ""),
        (by_id, "scroll.to(\"go\", row: 5, .start)", ""),
        ("Lines(from: all)", "scroll.to(\"list\", row: 5, .start)", "scroll 400"),
        (
            "for line in all key line.way { Row(name: line.name) }",
            "scroll.to(\"list\", row: all[1].way, .start)",
            "scroll 400",
        ),
        (
            "for line in all key line.name { Row(name: line.name) }",
            "scroll.to(\"list\", row: \"b\", .start)",
            "scroll 400",
        ),
        (
            "for name in all.map(line => line.name) { Row(name: name) }",
            "scroll.to(\"list\", row: \"b\", .start)",
            "scroll 400",
        ),
    ] {
        for rows in [list(rows), format!("ScrollView {{ VStack {{ {rows} }}.id(\"list\") }}.frame(height: 500)")] {
            let mut page = page(&rows, action);
            page.click("Go");
            for _ in 0..40 {
                page.wait(0.05);
            }
            let did = page.did();
            assert_eq!(did.lines().last().unwrap_or(""), scrolled, "{action} in {rows}\n{did}");
        }
    }
}

#[test]
fn many_branches_and_loops_compile_at_once() {
    let ifs = "if n == 2 { n = 3 }\n".repeat(60);
    let switches = "switch kind { case .one: n = 1\ncase .two: n = 2\ncase .three: n = 3 }\n".repeat(30);
    let loops = format!("{}n += 1{}", "for a in all { ".repeat(14), " }".repeat(14));
    for body in [ifs, switches, loops] {
        let began = std::time::Instant::now();
        let states = "state n = 1 state all = [1] state kind: Kind = .one";
        whole(&format!(
            "enum Kind {{ one, two, three }}\ncomponent Main {{ {states} Text(\"a\").onTap {{ n = 1; {body} }} }}"
        ));
        assert!(began.elapsed().as_secs() < 5, "{body}");
    }
    let began = std::time::Instant::now();
    let deep = format!("{}n += 1{}", "for a in all { ".repeat(40), " }".repeat(40));
    let deep = page(&format!("Text(words).onTap {{ {deep} }}"));
    loom_page::file::read(&loom_page::file::write(&deep)).unwrap();
    assert!(began.elapsed().as_secs() < 5);
}

#[test]
fn a_call_with_too_many_values_is_refused() {
    let least = |count: usize| {
        let all: Vec<String> = (0..count).map(|n| format!("n + {n}")).collect();
        format!("Text(\"[\\(min({}))]\")", all.join(", "))
    };
    assert!(shown(&least(200)).told().contains("[1]"));
    assert!(why_not(&least(256)).contains("too much for one place"));
}

#[test]
fn a_change_inside_a_value_of_a_dictionary_is_refused() {
    let page = |change: &str| {
        format!(
            "type Note {{ n: int }}
            component Main {{
                state notes = [\"a\": Note(n: 1)]
                state lists = [\"x\": [1, 2]]
                Button(\"Go\").onTap {{ {change} }}
            }}"
        )
    };
    for (change, value) in [
        ("notes[\"a\"].n = 5", "notes[\"a\"]"),
        ("lists[\"x\"][0] = 7", "lists[\"x\"]"),
        ("lists[\"x\"].append(3)", "lists[\"x\"]"),
        ("lists[\"x\"].insert(3, at: 0)", "lists[\"x\"]"),
        ("lists[\"x\"].remove(at: 0)", "lists[\"x\"]"),
        ("lists[\"x\"].move(from: 0, before: 2)", "lists[\"x\"]"),
    ] {
        let why = why_not_whole(&page(change));
        assert!(why.contains(&format!("`{value}` may be `nil`")), "{change}: {why}");
    }
    let mut page = whole(&page("lists[\"y\"] = [3]"));
    page.click("Go");
    let Value::Record(lists) = state(&page, "lists") else { panic!() };
    assert_eq!(lists.get("y"), Some(&Value::list(vec![Value::Int(3)])));
}

#[test]
fn a_number_stays_a_double_inside_an_expression_and_a_list() {
    let source = "type Rock { x: number }
        component Main {
            state rocks = [Rock(x: 8), Rock(x: 0.5)]
            state all: [number] = [8, 0.5]
            state sum = 0.5
            state count = 2
            Button(\"Go\").onTap { sum = sum * 8 + 4; count = count * 8 }
        }";
    let told = told(&document(source));
    for code in
        ["Slot(2) Push(Double(8.0)) Binary(Mul) Push(Double(4.0)) Binary(Add)", "Slot(3) Push(Int(8)) Binary(Mul)"]
    {
        assert!(told.contains(code), "{code}\n{told}");
    }
    let mut page = whole(source);
    let numbers = [Value::Double(8.0), Value::Double(0.5)];
    assert_eq!(state(&page, "all"), Value::list(numbers.to_vec()));
    let rocks = state(&page, "rocks");
    let xs = rocks.as_list().unwrap().iter().map(|rock| rock.as_record().unwrap().get("x").unwrap().clone());
    assert_eq!(xs.collect::<Vec<_>>(), numbers);
    page.click("Go");
    assert_eq!((state(&page, "sum"), state(&page, "count")), (Value::Double(8.0), Value::Int(16)));
}

#[test]
fn a_state_that_a_scroll_view_writes_has_the_engine_s_kind() {
    let mut page = whole(
        "component Main {
            state y = 0.0
            state all = range(50)
            VStack {
                Text(\"Top\").onTap { if y < 9 { after(0) { y = 0 } } }
                ScrollView(offset: $y) { for n in all { Rectangle().frame(height: 40) } }
            }
        }",
    );
    assert_eq!(state(&page, "y"), Value::Int(0));
    page.click("Top");
    page.wait(0.1);
    assert_eq!(state(&page, "y"), Value::Int(0));
}

#[test]
fn a_number_given_again_starts_no_source_again() {
    for again in ["n = max(0, n - 1)", "n = clamp(n - 5, 0, 10)", "n = on ? 5 : 0", "n = n * 1", "n = 0"] {
        let mut page = whole(&format!(
            "component Main {{
                state on = false
                state n: number = 0
                state t = 0 from time.tick(every: 1, restart: n)
                VStack {{ Text(\"Go\").onTap {{ {again} }} Text(\"\\(t)\") }}
            }}"
        ));
        (0..5).for_each(|_| page.wait(1.0));
        page.click("Go");
        assert_eq!(state(&page, "t"), Value::Int(5), "{again}");
    }
}

#[test]
fn numbers_given_again_keep_their_rows() {
    for (first, again) in [("[8, 9]", "all[0] = 8"), ("[8]", "all.append(9); all = [8, 9]"), ("[8, 9]", "all = [8, 9]")]
    {
        let mut page = whole(&format!(
            "component Main {{
                state all: [number] = {first}
                VStack {{ Text(\"Go\").onTap {{ {again} }} for n in all {{ Rectangle().frame(height: n) }} }}
            }}"
        ));
        let rows = |page: &Shown| page.view.drawing().unwrap().entries().iter().map(|e| e.id).collect::<Vec<_>>();
        let before = rows(&page);
        page.click("Go");
        assert!(before.iter().all(|row| rows(&page).contains(row)), "{again}");
        assert_eq!(state(&page, "all"), Value::list(vec![Value::Double(8.0), Value::Double(9.0)]), "{again}");
    }
}

#[test]
fn the_app_finds_the_plural_of_every_whole_count() {
    for (count, given) in [
        ("3", "Int(3)"),
        ("-3", "Int(-3)"),
        ("n", "Int(3)"),
        ("n + 1", "Int(4)"),
        ("n * 0.5", "Double(1.5)"),
        ("on ? 3 : 4", "Int(4)"),
        ("all[0]", "Int(8)"),
        ("all.count()", "Int(2)"),
        ("n * -0.0", "Int(0)"),
        ("words", "String(\\\"3\\\")"),
        ("on ? words : words", "String(\\\"3\\\")"),
    ] {
        let page = whole(&format!(
            "component Main {{
                state n: number = 3
                state on = false
                state all: [number] = [8, 0.5]
                state words = \"3\"
                VStack {{ Text(l10n(\"Members\", {count})) Text(members(n)) }}
            }}
            func members(n: number) = l10n(\"Members\", n, n / 2)"
        ));
        let told = page.told();
        for text in [format!("Members[{given}]"), "Members[Int(3), Double(1.5)]".to_owned()] {
            assert!(told.contains(&text), "{count}: {text}\n{told}");
        }
    }
}
