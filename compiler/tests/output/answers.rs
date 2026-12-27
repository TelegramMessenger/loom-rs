use loom_page::{ActionOp, Value};

use crate::shown::Shown;
use crate::told::told;
use crate::written::{document, state, whole, why_not_whole};

fn source(action: &str) -> String {
    format!(
        "type Row {{ a: int, b: int }}
        enum Way {{ up, down, far(int) }}
        component Sender {{ event sent(value: int) Button(\"Send\").onTap {{ emit sent(3) }} }}
        component Main {{
            event went(value: int) event two(a: int, b: int)
            state n = 1 state total = 0 state on = false state maybe: int? = nil
            state all = [0, 0, 0] state ons = [false, false, false] state words = \"\" state way: Way = .up state row = Row(a: 1, b: 2)
            let twice = n * 2
            func add(by: int) -> int {{ n += by; save(n); return n }}
            func size(of: int) -> int {{ if of > 9 {{ return 3 }} else if of > 4 {{ return 2 }}; return 1 }}
            func yes(by: int) -> bool {{ save(by); return true }}
            func no(by: int) -> bool {{ save(by); return false }}
            func found(by: int) -> int? {{ save(by); if by > 5 {{ return by }}; return nil }}
            func both(a: int, b: int) -> int {{ return a * 100 + b }}
            func twiceAdded(by: int) -> int {{ var first = add(by); return first * 10 + add(by) }}
            func label(by: int) -> string {{ n += by; return \"\\(n)\" }}
            func bothAdded(by: int) -> int {{ if on {{ return add(by) }}; return add(by) + add(by + 1) }}
            func take() -> [int] {{ n += 1; save(n); return [n, n, n] }}
            func keep(a: int, b: int) {{ total = a * 100 + b }}
            func turned(by: int) -> Way {{ way = .far(by); n += 1; save(n); return way }}
            func go() {{ {action} }}
            VStack {{ Button(\"Go\").onTap {{ go() }} Button(\"Here\").onTap {{ {action} }} }}
        }}"
    )
}

fn after(action: &str, button: &str) -> (Shown, String) {
    let mut page = whole(&source(action));
    page.click(button);
    let did = page.did().replace("save[Int(", "").replace(")]", "").replace("emit went[Int(", "went ");
    let did = did.replace("emit two[Int(", "two ").replace("), Int(", " ");
    (page, did.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn plays(cases: &[(&str, &str, &str, Value)]) {
    for (action, did, name, value) in cases {
        for button in ["Go", "Here"] {
            let (page, told) = after(action, button);
            assert_eq!(told, *did, "{action}, by {button}");
            assert_eq!(state(&page, name), *value, "{action}, by {button}");
        }
    }
}

fn int(value: i64) -> Value {
    Value::Int(value)
}

#[test]
fn an_action_uses_what_a_function_with_an_if_gives() {
    plays(&[
        ("total = size(12)", "", "total", int(3)),
        ("total = size(5) * 10 + size(1)", "", "total", int(21)),
        ("let a = size(12); total = a + 1", "", "total", int(4)),
        ("var a = size(12); a += size(5); total = a", "", "total", int(5)),
        ("save(size(12))", "3", "n", int(1)),
        ("emit went(size(12))", "went 3", "n", int(1)),
        ("words = \"\\(size(12)) and \\(size(1))\"", "", "words", Value::string("3 and 1")),
        ("total = -size(12)", "", "total", int(-3)),
        ("total = [size(1), size(5), size(12)].count() + size(5)", "", "total", int(5)),
        ("total = size(size(12) * 4)", "", "total", int(3)),
    ]);
}

#[test]
fn calls_run_from_left_to_right_and_what_comes_after_sees_the_change() {
    plays(&[
        ("total = add(1) + add(2)", "2 4", "total", int(6)),
        ("total = add(1) - add(2) * add(3)", "2 4 7", "total", int(2 - 4 * 7)),
        ("total = n + add(1)", "2", "total", int(3)),
        ("total = add(1) + n", "2", "total", int(4)),
        ("total = n + add(1) + n + add(1) + n", "2 3", "total", int(1 + 2 + 2 + 3 + 3)),
        ("total = twice + add(1)", "2", "total", int(4)),
        ("n += add(1)", "2", "n", int(3)),
        ("total = add(1); save(n)", "2 2", "total", int(2)),
        ("total = both(add(1), add(2))", "2 4", "total", int(204)),
        ("total = both(b: add(1), a: add(2))", "2 4", "total", int(402)),
        ("total = both(n, add(2))", "3", "total", int(103)),
        ("total = twiceAdded(1) + twiceAdded(1)", "2 3 4 5", "total", int(23 + 45)),
        ("all = [n, add(1), n, add(1)]", "2 3", "all", Value::list([1, 2, 2, 3].map(int).to_vec())),
        ("words = \"\\(n) \\(label(1)) \\(n) \\(label(1))\"", "", "words", Value::string("1 2 2 3")),
        ("all[n] = add(1)", "2", "all", Value::list([0, 2, 0].map(int).to_vec())),
        ("all[add(1)] = add(1) + n", "2 3", "all", Value::list([0, 0, 6].map(int).to_vec())),
        ("all.append(add(1))", "2", "all", Value::list([0, 0, 0, 2].map(int).to_vec())),
        ("all.insert(add(4), at: size(1))", "5", "all", Value::list([0, 5, 0, 0].map(int).to_vec())),
        ("emit went(add(1)); emit went(n + add(1))", "2 went 2 3 went 5", "n", int(3)),
        ("save(add(1) + n)", "2 4", "n", int(2)),
        ("row.b = add(1); total = row.b * 10 + n", "2", "total", int(22)),
        ("total = Row(a: n, b: add(1)).a * 10 + row.b", "2", "total", int(12)),
        ("let r = Row(a: add(1), b: add(2)); total = r.a * 10 + r.b", "2 4", "total", int(24)),
        ("row = { ...row, a: add(1) }; total = row.a * 10 + row.b", "2", "total", int(22)),
        ("row = { ...row, b: add(1), a: add(2) + row.a }; total = row.a * 10 + row.b", "2 4", "total", int(52)),
        ("keep(add(1), add(2))", "2 4", "total", int(204)),
        ("keep(n, add(2)); total += n", "3", "total", int(106)),
        ("total = bothAdded(1)", "2 4", "total", int(6)),
        ("on = true; total = bothAdded(1)", "2", "total", int(2)),
        ("n = 2; n += add(1) * add(1)", "3 4", "n", int(14)),
        ("total = take()[add(1) - 2]", "2 3", "total", int(2)),
        ("all[add(1)] += 4", "2", "all", Value::list([0, 0, 4].map(int).to_vec())),
        ("all[n] += add(1) + all[n]", "2", "all", Value::list([0, 2, 0].map(int).to_vec())),
        ("ons[add(1)].toggle()", "2", "ons", Value::list([false, false, true].map(Value::Bool).to_vec())),
        ("all.remove(at: add(1)); total = all.count()", "2", "total", int(2)),
        ("all[add(1)] += add(1)", "2 3", "all", Value::list([0, 0, 3].map(int).to_vec())),
        ("all[[0, 0].filter(i => i > 0).count() + add(1)] += 5", "2", "all", Value::list([0, 0, 5].map(int).to_vec())),
        (
            "ons[[0, 0].filter(i => i > 0).count() + add(1)].toggle()",
            "2",
            "ons",
            Value::list([false, false, true].map(Value::Bool).to_vec()),
        ),
        (
            "way = .far(1); all[switch way { case .far(k): k + add(1) else: 0 } - 1] += 5",
            "2",
            "all",
            Value::list([0, 0, 5].map(int).to_vec()),
        ),
    ]);
}

#[test]
fn values_run_in_the_order_in_which_they_are_written() {
    let row = |action: &str| format!("row = {action}; total = row.a * 10 + row.b");
    let list = |all: &[i64]| Value::list(all.iter().copied().map(int).collect::<Vec<_>>());
    plays(&[
        (&row("Row(b: add(1), a: add(2))"), "2 4", "total", int(42)),
        (&row("Row(b: n, a: add(2))"), "3", "total", int(31)),
        (&row("Row(a: n, b: add(2))"), "3", "total", int(13)),
        (
            "let f = Frame(height: add(1), width: add(2)); total = round(f.width * 10 + f.height)",
            "2 4",
            "total",
            int(42),
        ),
        ("emit two(b: n, a: add(2))", "3 two 3 1", "n", int(3)),
        ("emit two(b: add(1), a: add(2))", "2 4 two 4 2", "n", int(4)),
        ("n = 2; all.insert(at: n - 1, add(2))", "4", "all", list(&[0, 4, 0, 0])),
        ("all.insert(at: add(1), n)", "2", "all", list(&[0, 0, 2, 0])),
        ("all = [5, 6, 7]; all.move(before: add(1) - 2, from: add(2) - 3)", "2 4", "all", list(&[6, 5, 7])),
        ("all = [5, 6, 7]; all.move(from: add(1), before: n - 2)", "2", "all", list(&[7, 5, 6])),
    ]);
}

#[test]
fn a_field_s_default_comes_after_the_written_values() {
    let page = |row: &str, type_is_first: bool| {
        let main = format!(
            "component Main {{
                state n = 1 state total = 0
                func add(by: int) -> int {{ n += by; if n > 9 {{ return 9 }}; return n }}
                Text(\"Go\").onTap {{ let row = {row}; total = row.a + row.b + row.d }}
            }}"
        );
        let row = "extern func counted(of: int) -> int type Row { a: int, b: int = counted(9), d: int }";
        told(&document(&if type_is_first { format!("{row}\n{main}") } else { format!("{main}\n{row}") }))
    };
    let written = page("Row(d: add(1), a: n, b: counted(9))", true);
    for type_is_first in [true, false] {
        assert_eq!(page("Row(d: add(1), a: n)", type_is_first), written);
    }
}

#[test]
fn only_the_side_that_is_needed_runs() {
    plays(&[
        ("on = yes(1) && yes(2)", "1 2", "on", Value::Bool(true)),
        ("on = no(1) && yes(2)", "1", "on", Value::Bool(false)),
        ("on = yes(1) || yes(2)", "1", "on", Value::Bool(true)),
        ("on = no(1) || yes(2)", "1 2", "on", Value::Bool(true)),
        ("on = no(1) || no(2)", "1 2", "on", Value::Bool(false)),
        ("on = n > 5 && yes(1)", "", "on", Value::Bool(false)),
        ("on = n < 5 && yes(1) && n < 5", "1", "on", Value::Bool(true)),
        ("on = no(1) && yes(2) || yes(3) && no(4) || yes(5)", "1 3 4 5", "on", Value::Bool(true)),
        ("total = found(7) ?? add(1)", "7", "total", int(7)),
        ("total = found(3) ?? add(1)", "3 2", "total", int(2)),
        ("total = found(3) ?? found(4) ?? add(1)", "3 4 2", "total", int(2)),
        ("total = maybe ?? add(1)", "2", "total", int(2)),
        ("maybe = 8; total = maybe ?? add(1)", "", "total", int(8)),
        ("total = yes(1) ? add(1) : add(5)", "1 2", "total", int(2)),
        ("total = no(1) ? add(1) : add(5)", "1 6", "total", int(6)),
        ("total = n > 0 ? 4 : add(5)", "", "total", int(4)),
        ("total = 100 + (n > 0 ? add(1) : 4) + n", "2", "total", int(104)),
        ("total = switch way { case .up: add(1) case .down: add(2) case .far(x): add(x) }", "2", "total", int(2)),
        (
            "way = .far(5); total = n + switch way { case .up: 0 case .far(x): add(x) + x else: 9 }",
            "6",
            "total",
            int(12),
        ),
    ]);
}

#[test]
fn a_condition_calls_only_as_far_as_it_has_to() {
    plays(&[
        ("if yes(1) { total = 1 } else { total = 2 }", "1", "total", int(1)),
        ("if no(1) { total = 1 } else { total = 2 }", "1", "total", int(2)),
        ("if no(1) && yes(2) { total = 1 } else { total = 2 }", "1", "total", int(2)),
        ("if yes(1) && no(2) { total = 1 } else { total = 2 }", "1 2", "total", int(2)),
        ("if yes(1) && yes(2) { total = 1 } else { total = 2 }", "1 2", "total", int(1)),
        ("if let a = found(7) && a > 3 { total = a } else { total = 2 }", "7", "total", int(7)),
        ("if let a = found(7) && let b = found(a + 1) { total = a + b } else { total = 2 }", "7 8", "total", int(15)),
        (
            "if let a = found(7) && let b = found(a - 4) { total = a + b } else { total = add(1) }",
            "7 3 2",
            "total",
            int(2),
        ),
        ("if let a = found(1) && let b = found(9) { total = a + b } else { total = add(1) }", "1 2", "total", int(2)),
        ("if n > 5 { total = 1 } else if yes(1) { total = 2 } else { total = 3 }", "1", "total", int(2)),
        ("if n < 5 { total = 1 } else if yes(1) { total = 2 }", "", "total", int(1)),
        ("if yes(1) && yes(2) { total = 1; return } else { total = 2 }; total = 3", "1 2", "total", int(1)),
        ("switch turned(4) { case .up: total = 1 case .far(x): total = x + n else: total = 9 }", "2", "total", int(6)),
        ("if yes(1) { total = 1 } else if yes(2) { total = 2 }", "1", "total", int(1)),
        ("if no(1) { total = 1 } else if yes(2) { total = 2 }", "1 2", "total", int(2)),
        ("if no(1) { total = 1 } else if no(2) { total = 2 } else if yes(3) { total = 3 }", "1 2 3", "total", int(3)),
        ("for one in take() { total += one }", "2", "total", int(6)),
        ("for one in take() { if one > n { total = 9 } else { total += add(1) } }", "2 3 4 5", "total", int(12)),
        ("for one in [add(1), add(1)] { total += one * add(1) }", "2 3 4 5", "total", int(2 * 4 + 3 * 5)),
        ("for one in [1, 2] { if one == 2 { return }; total += add(one) }; total = 50", "2", "total", int(2)),
    ]);
}

#[test]
fn a_call_works_in_a_timer_after_an_answer_and_in_an_animation() {
    let mut page = whole(&source("after(0.1) { total = n + add(1) }; let got = await pick(); all[1] = got + add(10)"));
    page.click("Go");
    assert_eq!(page.did(), "await pick[]\n");
    page.wait(0.11);
    page.wait(0.11);
    assert_eq!((page.did().as_str(), state(&page, "total")), ("save[Int(2)]\n", int(3)));
    page.answer(Ok(int(40)));
    assert_eq!(page.did(), "save[Int(12)]\n");
    assert_eq!(state(&page, "all"), Value::list([0, 52, 0].map(int).to_vec()));
    let (page, did) = after("withAnimation(.easeOut(0.2)) { total = n + add(1) }; total += add(1)", "Go");
    assert_eq!((did.as_str(), state(&page, "total")), ("2 3", int(6)));
    let (page, did) = after("try { total = add(1) + add(1) } catch { total = 9 }", "Go");
    assert_eq!((did.as_str(), state(&page, "total")), ("2 3", int(5)));
}

#[test]
fn a_call_around_an_await_runs_where_it_stands() {
    let mut page = whole(&source("let got = await pick(); total = n + add(1); all[add(1)] = got + n"));
    page.click("Go");
    assert_eq!(page.did(), "await pick[]\n");
    page.set("n", int(10));
    page.answer(Ok(int(40)));
    assert_eq!(page.did(), "save[Int(11)]\nsave[Int(12)]\n");
    assert_eq!(state(&page, "total"), int(21));
    let mut page = whole(&source("all[add(1)] = await pick()"));
    page.click("Go");
    assert_eq!(page.did(), "save[Int(2)]\nawait pick[]\n");
    page.answer(Ok(int(40)));
    assert_eq!((page.did().as_str(), state(&page, "all")), ("", Value::list([0, 0, 40].map(int).to_vec())));
}

#[test]
fn an_action_counts_the_steps_of_the_functions_that_it_calls() {
    let mut page = whole(
        "component Main {
            state n = 0 state total = 0
            func rest(of: int) -> int { for one in range(100) { n += 1 }; return of }
            Text(\"Go\").onTap { for one in range(100_000) { total = rest(one) } }
            Text(\"Few\").onTap { n = 0; for one in range(20) { total = rest(one) } }
        }",
    );
    page.click("Go");
    let Value::Int(rounds) = state(&page, "n") else { panic!("no number") };
    assert!((5_000..100_000).contains(&rounds), "{rounds}");
    page.click("Few");
    assert_eq!((state(&page, "n"), state(&page, "total")), (int(2000), int(19)));
}

#[test]
fn a_page_without_such_a_call_stays_the_same_document() {
    let plain =
        "component Main { state n = 1 func add(by: int) { n += by } Text(\"\\(n)\").onTap { add(1); n = n + 2 } }";
    let unused = plain.replace("func", "func size(of: int) -> int { if of > 1 { return 2 }; return 1 } func");
    assert_eq!(told(&document(plain)), told(&document(&unused)));
}

#[test]
fn an_action_that_calls_itself_does_not_work_yet() {
    for (function, call) in [
        ("func down(of: int) -> int { if of < 1 { return 0 }; return down(of - 1) + 1 }", "n = down(3)"),
        ("func down(of: int) { if of < 1 { return }; n += 1; down(of - 1) }", "down(3)"),
        ("func down(of: int) { if of > 0 { n += 1; down(of - 1) } }", "down(3)"),
        ("func down(of: int) { if of > 0 { up(of) } } func up(of: int) { down(of - 1) }", "down(3)"),
    ] {
        let why = why_not_whole(&format!("component Main {{ state n = 1 {function} Text(\"a\").onTap {{ {call} }} }}"));
        let expected = "A call of `down`, an action that calls itself, can't be compiled. Write a `for` in it instead";
        assert!(why.contains(expected), "{why}");
    }
}

#[test]
fn a_call_gives_the_same_as_a_function_that_keeps_its_answer_in_a_state() {
    let functions = "func grown(by: int) -> int { n += by; return twice } func grow(by: int) { n += by; last = twice }
        func add(by: int) -> int { n += by; return n } func adds(by: int) { n += by; last = n }";
    for (call, kept) in [
        ("total = add(1) * 100 + twice", "adds(1); total = last * 100 + twice"),
        ("total = twice * 100 + add(1)", "let t = twice; adds(1); total = t * 100 + last"),
        ("total = grown(1)", "grow(1); total = last"),
        ("n = 5; total = grown(1) + twice", "n = 5; grow(1); total = last + twice"),
        ("total = grown(1) + grown(1)", "grow(1); let t = last; grow(1); total = t + last"),
    ] {
        let total = |action: &str| {
            let mut page = whole(&format!(
                "component Main {{ state n = 1 state last = 0 state total = 0 let twice = n * 2 {functions}
                Text(\"Go\").onTap {{ {action} }} }}"
            ));
            page.click("Go");
            state(&page, "total")
        };
        assert_eq!(total(call), total(kept), "{call}");
    }
}

#[test]
fn a_call_works_in_a_row_and_in_a_component_with_a_binding() {
    let mut page = whole(
        "type Row { id: int, size: int? }
        component Step($value: int) {
            event stepped(by: int)
            func up(by: int) -> int { if value > 100 { return 0 }; value += by; return by }
            Text(\"Step\").onTap { value = 5; emit stepped(up(2)); save(value); emit stepped(up(3) + value) }
        }
        component Main {
            state rows = [Row(id: 1, size: 3), Row(id: 2)] state n = 0 state sum = 0
            func add(by: int) -> int { sum += by; return sum }
            VStack {
                for row in rows key row.id {
                    Text(\"Row \\(row.id)\").onTap {
                        n = add(row.id * 10) + (row.size ?? add(5))
                        rows[row.id - 1].size = add(1)
                    }
                }
                Step($n).onStepped { by => save(by); n = add(by) }
            }
        }",
    );
    for (what, n, sum, did) in [
        ("Row 1", 10 + 3, 11, ""),
        ("Row 2", 31 + 36, 37, ""),
        ("Step", 39 + 3 + 42, 39 + 3 + 42, "save[Int(2)]\nsave[Int(39)]\nsave[Int(45)]\n"),
    ] {
        page.click(what);
        assert_eq!(page.did(), did, "{what}");
        assert_eq!((state(&page, "n"), state(&page, "sum")), (int(n), int(sum)), "{what}");
    }
}

fn jumps(ops: &mut [ActionOp]) -> Vec<&mut i32> {
    ops.iter_mut()
        .flat_map(|op| match op {
            ActionOp::Jump { action } => vec![action],
            ActionOp::IfElse { then, otherwise, .. } => jumps(then).into_iter().chain(jumps(otherwise)).collect(),
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn a_jump_to_another_action_is_told_apart() {
    let page = document(
        "component Main {
            state n = 1 state all = [1, 2]
            func add(by: int) -> int { n += by; if n > 9 { return 9 }; return n }
            Text(\"One\").onTap { for one in all { save(add(one)) }; save(1) }
            Text(\"Two\").onTap { for one in all { save(add(one)) }; save(2) }
        }",
    );
    let written = told(&page);
    let mut changed = 0;
    for from in 0..page.actions.len() {
        for jump in 0..jumps(&mut page.clone().actions[from].ops).len() {
            for to in 0..page.actions.len() as i32 {
                let mut page = page.clone();
                let action = &mut *jumps(&mut page.actions[from].ops)[jump];
                if std::mem::replace(action, to) != to {
                    assert_ne!(told(&page), written, "{from} {jump} to {to}");
                    changed += 1;
                }
            }
        }
    }
    assert!(changed > 20, "{changed}");
}
