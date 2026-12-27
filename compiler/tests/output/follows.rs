use loom_page::{ActionOp, Value};

use crate::shown::Shown;
use crate::written::{document, state, whole, why_not_whole};

fn page(action: &str) -> Shown {
    whole(&format!(
        "enum Way {{ up, far(int) }}
        component Sender {{ event sent(value: int) Text(\"Send\").onTap {{ emit sent(3) }} }}
        component Main {{
            state n = 1 state other = 5 state all = [1, 2] state way: Way = .up state maybe: int? = 7
            let twice = n * 2
            let sum = twice + twice + all.count()
            let next: Way = n > 2 ? .far(sum) : .up
            func sumPlus(by: int) -> int = sum + by
            func grow(by: int) {{ n += by; save(twice) }}
            func grown(by: int) -> int {{ n += by; return sum }}
            func slow() {{ await sleep(0.1); n += 1 }}
            func again(of: int) -> int = of < 1 ? twice : again(of - 1)
            public func go() {{ {action} }}
            VStack {{
                Text(\"\\(twice) \\(sum) \\(sum)\")
                Text(\"Here\").onTap {{ {action} }}
                Text(\"Call\").onTap {{ go() }}
                Text(\"Alone\").onTap(exclusive: true) {{ {action} }}
                Text(\"Latest\").onTap(latest: true) {{ {action} }}
                Sender().onSent {{ value => {action} }}
                Text(\"Add\").onTap {{ n += 10 }}
            }}
        }}"
    ))
}

fn saved(page: &mut Shown) -> String {
    let did = page.did().replace("save[Int(", "").replace("save[Double(", "").replace(".0)]", "").replace(")]", "");
    did.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn saves(cases: &[(&str, &str)]) {
    for (action, expected) in cases {
        for from in ["Here", "Call", "Alone", "Latest", "Send", "the app"] {
            let mut page = page(action);
            if from == "the app" {
                assert!(page.view.send("go", &[]));
                page.update();
            } else {
                page.click(from);
            }
            for _ in 0..8 {
                page.wait(0.11);
            }
            assert_eq!(saved(&mut page), *expected, "{action}, from {from}");
        }
    }
}

#[test]
fn a_let_has_its_new_value_after_a_change() {
    saves(&[
        ("save(twice); n += 4; save(twice)", "2 10"),
        ("n += 4; save(twice); n += 1; save(twice); save(twice)", "10 12 12"),
        ("other += 1; save(twice)", "2"),
        ("n = twice; n = twice; save(twice)", "8"),
        ("n += 1; save(sum); all.append(3); save(sum)", "10 11"),
        ("n += 1; save(sumPlus(100)); n += 1; save(sumPlus(100))", "110 114"),
        ("n += 1; save(again(3)); n += 1; save(again(3))", "4 6"),
        ("grow(2); save(twice); grow(1)", "6 6 8"),
        ("save(grown(1) + sum)", "20"),
        ("save(sum + grown(1))", "16"),
        ("n = 3; switch next { case .far(k): save(k)\nelse: save(0) }", "14"),
        ("all[twice - 1] = 9; n = 0; save(all[1]); all[twice] = 8; save(all[0])", "9 8"),
    ]);
}

#[test]
fn a_let_has_its_new_value_in_and_after_every_block() {
    saves(&[
        ("if n > 0 { n += 1; save(twice) }; save(twice)", "4 4"),
        ("if n > 5 { n += 1 } else { save(twice) }; save(twice)", "2 2"),
        ("n += 1; if twice > 3 { save(sum) } else { save(0) }", "10"),
        ("if n > 5 { save(0) } else if twice > 1 { n = 4; save(twice) }; save(sum)", "8 18"),
        ("switch way { case .up: n = 4; save(twice)\nelse: save(0) }; save(twice)", "8 8"),
        ("for one in all { save(twice); n += one }; save(twice)", "2 4 8"),
        ("for one in all { n += one; save(twice); if one > 1 { save(sum) } }", "4 8 18"),
        ("n += 1; for one in all { save(twice + one) }", "5 6"),
        ("withAnimation(.easeOut(0.2)) { n += 1; save(twice) }; save(twice)", "4 4"),
        ("try { n += 1; save(twice) } catch { save(0) }; save(twice)", "4 4"),
        ("after(0.1) { save(twice); n += 1; save(twice) }; n += 1; save(twice)", "4 4 6"),
    ]);
}

#[test]
fn a_let_has_its_new_value_after_an_await() {
    saves(&[
        ("save(twice); n += 1; await sleep(0.1); save(twice); n += 1; save(twice)", "2 4 6"),
        ("await slow(); save(twice); await slow(); save(sum)", "4 14"),
        ("for one in all { await slow(); save(twice + one) }", "5 8"),
        ("if n > 0 { await slow() }; save(twice)", "4"),
        ("n += 1; if twice > 3 { await sleep(0.1); n += 1 }; save(twice)", "6"),
        ("withAnimation(.easeOut(0.2)) { await slow() }; save(twice)", "4"),
    ]);
}

#[test]
fn a_let_sees_what_another_action_changed_during_an_await() {
    for from in ["Here", "Call", "Alone", "Latest", "Send"] {
        let mut page = page("save(twice); await sleep(0.3); save(twice); save(sum)");
        page.click(from);
        page.click("Add");
        page.wait(0.31);
        assert_eq!(saved(&mut page), "2 22 46", "{from}");
    }
}

#[test]
fn an_action_s_own_names_keep_their_values() {
    saves(&[
        ("let first = twice; n += 4; save(first); save(twice)", "2 10"),
        ("var first = twice; n += 4; first += 1; save(first)", "3"),
        ("let first = twice; await slow(); save(first); save(twice)", "2 4"),
        ("if let one = maybe { maybe = nil; n = one; save(one); save(twice) }", "7 14"),
        ("for one in range(twice) { n += 1; save(one) }; save(twice)", "0 1 6"),
    ]);
}

#[test]
fn what_a_component_was_given_and_a_let_among_the_views_follow() {
    let mut page = whole(
        "component Child(given: int, $value: int) {
            event changed()
            let own = given * 10
            let half = value * 10
            func both(by: int) -> int = own * 1000 + half * 10 + by
            Text(\"Child\").onTap { value += 1; emit changed(); save(given); save(own); save(half); save(both(1)) }
        }
        component Main {
            state n = 1 state rows = [3, 4] state maybe: int? = 7
            VStack {
                Child(given: n, value: $n).onChanged { n += 1 }
                if let one = maybe {
                    let more = one * 10 + n
                    Text(\"Maybe\").onTap { maybe = nil; n = 5; save(one); save(more); n = 2; save(more) }
                }
                for row in rows key row {
                    let size = row * n + n
                    Text(\"Row \\(row) \\(size) \\(size)\").onTap { n = 2; save(size); rows.remove(at: 0); save(size); save(row) }
                }
            }
        }",
    );
    page.click("Row 3 4 4");
    assert_eq!(saved(&mut page), "8 8 3");
    page.click("Maybe");
    assert_eq!(saved(&mut page), "7 75 72");
    page.click("Child");
    assert_eq!(saved(&mut page), "4 40 40 40401");
    assert_eq!(state(&page, "n"), Value::Int(4));
}

#[test]
fn a_long_chain_of_lets_follows_a_change() {
    let mut chain = String::from("let l0 = n * 2\n");
    for at in 1..2000 {
        chain += &format!("let l{at} = l{} + n\n", at - 1);
    }
    let mut page = whole(&format!(
        "component Main {{ state n = 1 {chain} Text(\"Go\").onTap {{ save(l1999); n = 2; save(l1999); save(l1999) }} }}"
    ));
    page.click("Go");
    assert_eq!(saved(&mut page), "2001 4002 4002");
}

#[test]
fn an_action_keeps_a_new_value_only_when_it_reads_it_again() {
    for (action, kept) in [
        ("n = 2; save(sum)", 0),
        ("save(sum); other = 2; save(sum); save(sum)", 0),
        ("n = 2; save(sum); n = 3; save(sum)", 0),
        ("n = 2; save(sum + sum)", 1),
        ("n = 2; save(sum); save(sum); save(sum)", 1),
        ("n = 2; save(row.b); save(big)", 0),
    ] {
        let page = document(&format!(
            "type Row {{ b: int }}
            component Main {{
                state n = 1 state other = 1 state row = Row(b: 1)
                let twice = n * 2 let sum = twice + n * 7 let big = row.b
                VStack {{ Text(\"\\(sum) \\(sum)\") Text(\"Go\").onTap {{ {action} }} }}
            }}"
        ));
        let ops = page.actions.iter().flat_map(|action| &action.ops);
        assert_eq!(ops.filter(|op| matches!(op, ActionOp::Bind { .. })).count(), kept, "{action}");
    }
}

#[test]
fn a_let_has_its_new_value_where_an_await_failed() {
    let mut page = page("try { n += 1; let got = await pick(); save(got) } catch { save(twice) }; save(twice)");
    page.click("Here");
    page.click("Add");
    page.answer(Err(Value::string("no")));
    assert!(saved(&mut page).ends_with("24 24"));
}

#[test]
fn a_parameter_follows_and_so_does_what_a_let_makes_of_it() {
    let mut page = whole(
        "component Child(given: int, $value: int) {
            let own = given * 10
            let half = value * 10
            Text(\"Child\").onTap { await sleep(0.1); value += 1; save(given); save(own); save(half) }
        }
        component Main { state n = 1 VStack { Child(given: n, value: $n) Text(\"Add\").onTap { n += 10 } } }",
    );
    page.click("Child");
    page.click("Add");
    page.wait(0.11);
    assert_eq!(saved(&mut page), "12 120 120");
}

#[test]
fn a_function_reads_a_let_that_is_worked_out_once() {
    for (action, value, at_most) in [
        ("save(rows.count(n => isPicked(n)))", 3, 0),
        ("isBusy = true; save(rows.count(n => isPicked(n)))", 3, 0),
        ("isBusy = true; save(rows.count(n => isFar(n)))", 3, 0),
        ("isBusy = true; for n in [1, 2, 3] { save(isPicked(n) ? 1 : 0) }", 101, 0),
        ("picked.append(2); save(rows.count(n => isPicked(n)))", 4, 400),
        ("picked.append(2); save(rows.count(n => isFar(n)))", 4, 400),
        ("picked.append(2); for n in [1, 2, 3] { save(isPicked(n) ? 1 : 0) }", 111, 400),
        ("picked.append(2); await sleep(0.1); save(rows.count(n => isPicked(n)))", 4, 800),
    ] {
        let mut page = whole(&format!(
            "extern func known(n: int) -> int
            component Main {{
                state isBusy = false state rows = range(200) state picked = [1, 3, 5]
                let chosen = rows.filter(n => picked.contains(known(n)))
                func isPicked(n: int) -> bool = chosen.contains(n)
                func isFar(n: int, among: [int] = chosen) -> bool = among.contains(n)
                VStack {{
                    Text(\"\\(chosen.count()) \\(chosen.count())\")
                    Text(\"Go\").onTap {{ {action} }}
                }}
            }}"
        ));
        let before = page.calls();
        page.click("Go");
        page.wait(0.11);
        let calls = page.calls() - before;
        assert!(calls <= at_most, "{action}: {calls}");
        assert_eq!(saved(&mut page).replace(' ', ""), value.to_string(), "{action}");
    }
}

#[test]
fn a_function_reads_a_long_chain_of_lets_after_a_change() {
    for (times, last) in [(1, 2.0_f64.powi(40)), (2, 2.0_f64.powi(41))] {
        let mut chain = String::from("let l0 = n + n\n");
        for at in 1..40 {
            chain += &format!("let l{at} = l{0} + l{0}\n", at - 1);
        }
        let mut page = whole(&format!(
            "component Main {{
                state n = 1 state other = 0
                {chain}
                func top() -> int = l39
                Text(\"Go\").onTap {{ other = 1; n = {times}; save(top()) }}
            }}"
        ));
        page.click("Go");
        assert_eq!(saved(&mut page), last.to_string());
    }
}

#[test]
fn a_let_that_is_a_function_follows_a_change() {
    for shown in ["\\(twice) \\(twice)", "\\(twice)", ""] {
        let parts = format!(
            "let twice = n * 2
            let scale: (int) => int = x => x * twice
            let more: (int) => int = x => scale(x) + n
            let big = scale(10)
            func scaled(x: int) -> int = scale(x) + big
            Text(\"Go\").onTap {{
                n = 5; save(scale(3)); save(more(1)); save(big); save([1, 2].map(scale).sum()); save(scaled(1))
                await sleep(0.1); n = 6; save(scaled(1))
            }}
            Text(\"{shown}\")"
        );
        let as_page = format!("component Main {{ state n = 1 {parts} }}");
        let as_part = format!("component Part($n: int) {{ {parts} }} component Main {{ state m = 1 Part($m) }}");
        for source in [as_page, as_part] {
            let mut page = whole(&source);
            page.click("Go");
            page.wait(0.11);
            assert_eq!(saved(&mut page), "30 15 100 30 110 132", "{source}");
        }
    }
}

#[test]
fn a_parameter_s_default_follows_a_change() {
    for shown in ["\\(twice) \\(twice)", ""] {
        let parts = format!(
            "let twice = n * 2
            func by(x: int = twice) -> int = x + 1
            func far(x: int = twice) -> int = [x, x + 1, x + 2, x + 3, x + 4, x + 5].sum()
            func through() -> int = by()
            func tell(x: int = twice) {{ save(x) }}
            func grow(x: int = twice) {{ n += 1; save(x); save(twice) }}
            func slow(x: int = twice) {{ await sleep(0.1); save(x) }}
            Text(\"Go\").onTap {{
                n = 5; save(by()); save(far()); save(through()); tell(); tell(x: twice); grow(); tell(); await slow(); n = 7; await slow()
            }}
            Text(\"{shown}\")"
        );
        let as_page = format!("component Main {{ state n = 1 {parts} }}");
        let as_part = format!("component Part($n: int) {{ {parts} }} component Main {{ state m = 1 Part($m) }}");
        for source in [as_page, as_part] {
            let mut page = whole(&source);
            page.click("Go");
            page.wait(0.11);
            page.wait(0.11);
            assert_eq!(saved(&mut page), "11 75 11 10 10 10 12 12 12 14", "{source}");
        }
    }
}

#[test]
fn a_let_of_a_part_follows_the_place_of_the_part() {
    for (given, place) in [("$all[at]", "at += 1"), ("$rows[at].n", "at += 1"), ("$all[at + 1 - 1]", "at = 1")] {
        let mut page = whole(&format!(
            "type Row {{ n: int }}
            component Part($v: int) {{
                event next()
                let ten = v * 10
                VStack {{
                    Text(\"\\(ten) \\(ten)\")
                    Text(\"Go\").onTap {{ save(ten); emit next(); save(v); save(ten); v += 1; save(v); save(ten) }}
                }}
            }}
            component Main {{
                state all = [1, 2, 3] state rows = [Row(n: 1), Row(n: 2)] state at = 0
                Part({given}).onNext {{ {place} }}
            }}"
        ));
        page.click("Go");
        assert_eq!(saved(&mut page), "10 2 20 3 30", "{given}");
    }
}

#[test]
fn a_function_of_an_action_reads_a_let_as_it_is_when_called() {
    for shown in ["\\(twice) \\(twice)", ""] {
        let parts = format!(
            "let twice = n * 2
            Text(\"Go\").onTap {{
                let first = twice
                let f: (int) => int = x => x + twice + first
                let g: (int) => int = x => f(x) * 10
                save(f(1)); n = 5; save(f(1)); save(g(1)); if n > 1 {{ n = 6; save(f(1)) }}
                save(f(1)); await sleep(0.1); n = 7; save([1, 2].map(g).sum())
            }}
            Text(\"{shown}\")"
        );
        let as_page = format!("component Main {{ state n = 1 {parts} }}");
        let as_part = format!("component Part($n: int) {{ {parts} }} component Main {{ state m = 1 Part($m) }}");
        for source in [as_page, as_part] {
            let mut page = whole(&source);
            page.click("Go");
            page.wait(0.11);
            assert_eq!(saved(&mut page), "5 13 130 15 15 350", "{source}");
        }
    }
}

#[test]
fn a_part_follows_a_let_that_says_its_place() {
    for shown in ["\\(index) \\(index) \\(next) \\(next)", ""] {
        for given in ["$all[index]", "$all[next - 1]", "$rows[index].n"] {
            let mut page = whole(&format!(
                "type Row {{ n: int }}
                component Inner($w: int) {{
                    event next()
                    let hundred = w * 100
                    VStack {{
                        Text(\"\\(hundred) \\(hundred)\")
                        Text(\"Go\").onTap {{ w += 1; emit next(); w += 1; save(w); save(hundred); await sleep(0.1); w += 1; save(w); save(hundred) }}
                    }}
                }}
                component Part($v: int) {{
                    event next()
                    let ten = v * 10
                    Inner(w: $v).onNext {{ emit next(); save(ten) }}
                }}
                component Main {{
                    state all = [1, 20, 3] state rows = [Row(n: 1), Row(n: 20)] state chosen = 4
                    let index = [4, 5].findIndex(i => i == chosen)
                    let next = index + 1
                    VStack {{
                        Text(\"{shown}\")
                        Part(v: {given}).onNext {{ chosen = 5 }}
                    }}
                }}"
            ));
            page.click("Go");
            page.wait(0.11);
            assert_eq!(saved(&mut page), "200 21 2100 22 2200", "{given}, with {shown}");
        }
    }
}

#[test]
fn a_name_of_an_if_or_a_case_is_kept_where_an_event_is_heard() {
    for (heard, expected) in [
        ("save(one); save(more); save(far)", "7 71 3"),
        ("save(one + 0); save(more * 2)", "7 142"),
        ("await sleep(0.1); save(one); save(more); save(far)", "7 71 3"),
        ("withAnimation(.easeOut(0.1)) { save(one) }; after(0.2) { save(more + far) }", "7 74"),
        ("tell(one)", "7 7"),
    ] {
        for sent in ["maybe = nil; way = .up; emit sent()", "go()", "maybe = nil; way = .up; emit twice()"] {
            for around in ["", "await"] {
                let mut page = whole(&format!(
                    "enum Way {{ up, far(int) }}
                    component Inner($maybe: int?, $way: Way) {{
                        event sent() event twice()
                        func go() {{ maybe = nil; way = .up; emit sent() }}
                        Text(\"Go\").onTap {{ {} {sent} }}
                    }}
                    component Middle($maybe: int?, $way: Way) {{
                        event sent()
                        Inner($maybe, $way).onSent {{ emit sent() }}.onTwice {{ {} emit sent() }}
                    }}
                    component Main {{
                        state maybe: int? = 7 state way: Way = .far(3)
                        func tell(x: int) {{ save(x); save(x) }}
                        if let one = maybe {{
                            let more = one * 10 + 1
                            switch way {{
                                case .far(far): Middle($maybe, $way).onSent {{ {heard} }}
                                else: Text(\"No\")
                            }}
                        }}
                    }}",
                    if around.is_empty() { "" } else { "if 1 > 2 { await sleep(1) };" },
                    if around.is_empty() { "" } else { "await sleep(0.1);" },
                ));
                page.click("Go");
                (0..4).for_each(|_| page.wait(0.11));
                assert_eq!(saved(&mut page), expected, "{sent}, {heard}, {around}");
            }
        }
    }
}

#[test]
fn a_place_is_worked_out_before_the_wait() {
    for (action, expected) in [
        ("all[n] = await pick(); save(all[0]); save(all[1]); save(all[2])", "10 9 30"),
        ("all[index] = await pick(); save(all[0]); save(all[1]); save(all[2])", "10 9 30"),
        ("rows[n].a = await pick(); save(rows[1].a); save(rows[2].a)", "9 3"),
        ("rows[n].b[index - 1] = await pick(); save(rows[1].b[0]); save(rows[2].b[0])", "9 5"),
        ("names[\"k\\(n)\"] = await pick(); save(names[\"k1\"] ?? 0); save(names[\"k2\"] ?? 0)", "9 0"),
        ("var own = [1, 2, 3]; own[n] = await pick(); save(own[1]); save(own[2])", "9 3"),
        ("all[n] = await slow(); save(all[1]); save(all[2])", "9 30"),
        ("all[0] = await pick(); save(all[0])", "9"),
    ] {
        for is_shown in [true, false] {
            let shown = if is_shown { "\\(index) \\(index)" } else { "" };
            let mut page = whole(&format!(
                "type Row {{ a: int, b: [int] }}
                component Main {{
                    state n = 1 state all = [10, 20, 30] state names: [string: int] = [:]
                    state rows = [Row(a: 1, b: [3]), Row(a: 2, b: [4]), Row(a: 3, b: [5])]
                    let index = n * 1
                    async func slow() -> int {{ let one = await pick(); return one }}
                    VStack {{
                        Text(\"{shown}\")
                        Text(\"Go\").onTap {{ {action} }}
                        Text(\"Add\").onTap {{ n += 1 }}
                    }}
                }}"
            ));
            page.click("Go");
            page.click("Add");
            page.answer(Ok(Value::Int(9)));
            let did = page.did();
            let did: String =
                did.lines().filter(|line| line.starts_with("save")).map(|line| format!("{line}\n")).collect();
            let did = did.replace("save[Int(", "").replace(")]", "");
            assert_eq!(did.split_whitespace().collect::<Vec<_>>().join(" "), expected, "{action}");
        }
    }
}

#[test]
fn a_place_that_never_changes_is_not_kept_for_the_wait() {
    let names = |action: &str| {
        let page = document(&format!(
            "component Main {{ state n = 1 state all = [[1], [2]] state names: [string: int] = [:]
                Text(\"Go\").onTap {{ {action} }} Text(\"\\(all.count()) \\(names.count()) \\(n)\") }}"
        ));
        let ops = page.actions.iter().flat_map(|action| action.ops.iter());
        ops.filter(|op| matches!(op, ActionOp::SetLocal { .. } | ActionOp::Bind { .. })).count()
    };
    for (action, kept) in [
        ("all[1][0] = await pick()", 0),
        ("names[\"a\"] = await pick()", 0),
        ("all[n][0] = await pick()", 1),
        ("all[n][n - 1] = await pick()", 2),
    ] {
        assert_eq!(names(action), kept, "{action}");
    }
}

#[test]
fn a_part_with_a_place_is_found_again_after_a_wait() {
    let page = |write: &str, part: &str| {
        whole(&format!(
            "component Part($v: int) {{ Text(\"Go\").onTap {{ v = await pick() }} }}
            component Main {{ state n = 0 state all = [10, 20]
                VStack {{ {part} Text(\"Own\").onTap {{ {write} }} Text(\"Add\").onTap {{ n += 1 }}
                    Text(\"Save\").onTap {{ save(all[0]); save(all[1]) }} }} }}"
        ))
    };
    for (button, expected) in [("Go", "10 9"), ("Own", "9 20")] {
        let mut page = page("all[n] = await pick()", "Part($all[n])");
        page.click(button);
        page.click("Add");
        page.answer(Ok(Value::Int(9)));
        page.did();
        page.click("Save");
        assert_eq!(saved(&mut page), expected, "{button}");
    }
}

#[test]
fn a_costly_let_is_worked_out_once_before_a_loop() {
    let shown = ["\\(chosen.count()) \\(chosen.count())", "\\(chosen.count())", ""];
    let calls = [
        ("rows.count(n => chosen.contains(n))", 3),
        ("rows.count(n => isPicked(n))", 3),
        ("rows.count(n => isFar(n))", 3),
        ("rows.count(n => isFarther(n))", 3),
        ("rows.count(n => first == n)", 1),
        ("rows.count(is)", 3),
        ("rows.count(n => is(n) && isPicked(n))", 3),
        ("rows.count(n => rows.count(m => m < n && isFar(m)) == 3)", 194),
        ("rows.count(n => isAny(n, chosen))", 3),
        ("rows.count(n => again(n, 3))", 3),
    ];
    for shown in shown {
        for (call, expected) in calls {
            for place in ["text", "action", "after a change", "for"] {
                let (text, action) = match place {
                    "text" => (call, ""),
                    "action" => ("n", "n = @"),
                    "after a change" => ("n", "picked.append(5); n = @"),
                    _ => ("n", "for one in [1, 2, 3] { n = @ }"),
                };
                let mut page = whole(&format!(
                    "extern func known(n: int) -> int
                    component Main {{
                        state rows = range(200) state picked = [1, 3, 5] state n = 0
                        let chosen = rows.filter(n => picked.contains(known(n)))
                        let first = chosen.first() ?? 0
                        let is: (int) => bool = n => chosen.contains(n)
                        func isPicked(n: int) -> bool = chosen.contains(n)
                        func isFar(n: int) -> bool = chosen.contains(n) && n * 2 + n * 3 + n * 4 >= n + n && chosen.count() > 0
                        func isFarther(n: int) -> bool = isFar(n) && isPicked(n) && n * 2 + n * 3 >= n && first > 0
                        func isAny(n: int, among: [int]) -> bool = among.contains(n)
                        func again(n: int, times: int) -> bool = times < 1 ? isFar(n) : again(n, times - 1)
                        VStack {{
                            Text(\"{shown}\")
                            Text(\"Go\").onTap {{ {} }}
                            Text(\"= \\({text})\")
                        }}
                    }}",
                    action.replace('@', call)
                ));
                page.click("Go");
                assert_eq!(page.frames_of(&format!("= {expected}")).count(), 1, "{call}, {place}, {shown}");
                assert!(page.calls() <= 2000, "{call}, {place}, {shown}: {}", page.calls());
            }
        }
    }
}

#[test]
fn a_long_chain_of_lets_that_loop_is_worked_out() {
    let lets: String = (1..40).map(|n| format!("let z{n} = z{}.map(x => x + z{0}.count())\n", n - 1)).collect();
    let mut page = whole(&format!(
        "component Row(all: [int]) {{ let z0 = all\n{lets} Text(\"Go\").onTap {{ save(z39.sum()) }} }}
        component Main {{ state all = [1, 2] Row(all: all) }}"
    ));
    page.click("Go");
    assert_eq!(saved(&mut page), (3 + 2 * 2 * 39).to_string());
}

#[test]
fn a_name_that_a_slot_gives_is_kept_where_an_event_is_heard() {
    for shown in ["", "Text(\"\\(got)\")", "Text(\"\\(got) \\(got)\")"] {
        for (heard, expected) in
            [("save(got)", "140"), ("save(more); save(got)", "141 140"), ("await sleep(0.1); save(got)", "140")]
        {
            for sent in ["n = nil; emit sent()", "go()"] {
                let mut page = whole(&format!(
                    "component Leaf($n: int?) {{
                        event sent()
                        func go() {{ n = nil; emit sent() }}
                        Text(\"Go\").onTap {{ {sent} }}
                    }}
                    component Box(by: int) {{ slot inside(by * 2) {{ Text(\"none\") }} }}
                    component Main {{
                        state n: int? = 7
                        Box(by: (n ?? 0) * 10) {{ inside: {{ got =>
                            let more = got + 1
                            {shown}
                            Leaf($n).onSent {{ {heard} }}
                        }} }}
                    }}"
                ));
                page.click("Go");
                page.wait(0.11);
                assert_eq!(saved(&mut page), expected, "{shown}, {heard}, {sent}");
            }
        }
    }
}

#[test]
fn a_value_of_an_event_is_worked_out_when_it_is_sent_through_a_let_that_is_a_function() {
    for (value, expected) in [("ten(10)", "10"), ("ten(10) + 1", "11"), ("twice(10)", "20"), ("by(10)", "10")] {
        for heard in ["n = 5; save(got)", "n = 5; await sleep(0.1); save(got)"] {
            let mut page = whole(&format!(
                "component Leaf($n: int) {{
                    event sent(got: int)
                    let ten: (int) => int = x => n * x
                    let twice: (int) => int = x => ten(x) * 2
                    func by(x: int) -> int = ten(x)
                    Text(\"Go\").onTap {{ emit sent({value}) }}
                }}
                component Main {{ state n = 1 Leaf($n).onSent {{ got => {heard} }} }}"
            ));
            page.click("Go");
            page.wait(0.11);
            assert_eq!(saved(&mut page), expected, "{value}, {heard}");
        }
    }
}

#[test]
fn a_name_is_never_given_up_without_a_word() {
    let calls: String = (0..6).map(|n| format!("func f{n}() {{ f{0}(); f{0}(); f{0}() }}\n", n + 1)).collect();
    let page = |loops: usize| {
        format!(
            "component Leaf($m: int?) {{
                event sent() event first()
                Text(\"Go\").onTap {{ emit first(); m = nil; emit sent() }}
            }}
            component Main {{
                state m: int? = 7 state w = 0
                {calls} func f6() {{ w += 1 }}
                if let one = m {{ Leaf($m).onFirst {{ {} f0() {} }}.onSent {{ save(one) }} }}
            }}",
            (0..loops).map(|n| format!("for a{n} in range(1) {{")).collect::<String>(),
            "}".repeat(loops)
        )
    };
    let mut near = whole(&page(1));
    near.click("Go");
    assert_eq!(saved(&mut near), "7");
    let why = why_not_whole(&page(2));
    assert!(why.contains("too much for one place") && !why.starts_with("1:1 "), "{why}");
}
