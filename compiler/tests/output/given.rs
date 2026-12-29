use std::rc::Rc;

use loom_page::{LongList, Value, file};

use crate::shown::Shown;
use crate::written::{document, state, whole};

const TYPES: &str = "
type Row { id: int, a: int }
enum Way { up, far(int) }
component Middle(title: int, $live: int) { Card(title: title + 0, live: $live) }
component Deeper(title: int, $live: int) { let same = title * 1 Text(\"\\(same) \\(same)\") Middle(title: same, live: $live) }
component Later(first: int, $live: int, times: int = 1) { let all = first * times Text(\"\\(all) \\(all)\") Card(title: all, live: $live) }
component Box(by: int) { slot inside(by * 1) { Text(\"none\") } }
";

const STATES: &str = "
state t = 1
state l = 5
state maybe: int? = 1
state way: Way = .far(1)
state all = [Row(id: 4, a: 1), Row(id: 5, a: 50)]
state lists = [[Row(id: 4, a: 1)]]
let same = t * 1
let found = all.filter(r => r.id == 4)
";

const CHANGE: &str = "
t = 7
l = 6
maybe = 7
way = .far(7)
all = [Row(id: 9, a: 90), Row(id: 5, a: 50), Row(id: 4, a: 7)]
lists = [[Row(id: 9, a: 90), Row(id: 5, a: 50)], [Row(id: 4, a: 7)]]
";

const PLACES: [&str; 20] = [
    "Card(title: t, live: $l)",
    "Card(title: t * 2 - t, live: $l)",
    "for one in [0] key one { Card(title: t + one, live: $l) }",
    "for r in all key r.id { if r.id == 4 { Card(title: r.a, live: $l) } }",
    "List { for r in all key r.id { for _ in range(r.id == 4 ? 1 : 0) { Card(title: r.a, live: $l) } } }",
    "for r, i in all key r.id { if r.id == 4 { Card(title: all[i].a, live: $l) } }",
    "for r, i in all key r.id { if r.id == 4 { Card(title: r.a + i - i, live: $l) } }",
    "for r in all.filter(r => r.id == 4) key r.id { Card(title: r.a, live: $l) }",
    "for r in found key r.id { let same = r.a * 1 Text(\"\\(same) \\(same)\") Card(title: same, live: $l) }",
    "for r, i in all.filter(r => r.id == 4) key i { Card(title: r.a, live: $l) }",
    "for rows in lists key rows.count() { for r in rows key r.id { if r.id == 4 { Card(title: r.a, live: $l) } } }",
    "if let one = maybe { Card(title: one, live: $l) }",
    "if let one = all.find(r => r.id == 4) { Card(title: one.a, live: $l) }",
    "if let one = maybe { let more = one * 1 Text(\"\\(more) \\(more)\") Card(title: more, live: $l) }",
    "switch way { case .far(k): Card(title: k, live: $l) else: Text(\"up\") }",
    "Middle(title: t, live: $l)",
    "Deeper(title: same, live: $l)",
    "Later(first: t, live: $l)",
    "Box(by: t) { inside: { got => Card(title: got, live: $l) } }",
    "Box(by: t) { inside: { got => for r in all key r.id { if r.id == 4 { Middle(title: r.a + got - got, live: $l) } } } }",
];

const ACTIONS: [(&str, &str); 18] = [
    ("save(title); await sleep(0.1); save(title); save(big)", "1 7 70"),
    ("await sleep(0.1); save(title); save(title); save(title)", "7 7 7"),
    ("after(0.1) { save(title); save(big) }", "7 70"),
    ("every(0.1) { save(title) }", "7"),
    ("slow()", "7"),
    ("await sleep(0.1); tell()", "7 7"),
    ("await sleep(0.1); if isMore { save(1) } else { save(0) }", "0"),
    ("let kept = title; await sleep(0.1); save(kept); save(title)", "1 7"),
    ("let kept = big + title; await sleep(0.1); save(kept)", "11"),
    ("var kept = title; await sleep(0.1); kept += title; save(kept)", "8"),
    ("save(live); await sleep(0.1); save(live)", "5 6"),
    ("await sleep(0.1); save(plus(1)); save(plus())", "8 77"),
    ("take(title)", "1 7"),
    ("await sleep(0.1); save(range(3).count(n => n + 6 == title)); save([title].sum())", "1 7"),
    ("await sleep(0.1); for n in range(2) { save(title + n) }", "7 8"),
    ("for n in range(1) { await sleep(0.1); save(title + n) }", "7"),
    ("await sleep(0.1); withAnimation(.ease) { live += title }; save(live)", "13"),
    ("await sleep(0.1); if title > 1 { save(title) }", "7"),
];

fn card(name: &str, action: &str, shown: &str) -> String {
    format!(
        "component {name}(title: int, $live: int) {{
            let big = title * 10
            let isMore = live > title
            func slow() {{ await sleep(0.1); save(title) }}
            func tell() {{ save(title); save(big / 10) }}
            func take(given: int) {{ save(given); await sleep(0.1); save(given + title - 1) }}
            func plus(by: int = big) -> int = title + by
            VStack {{ Text(\"Go\").onTap {{ {action} }} Text(\"{shown}\") }}
        }}"
    )
}

fn saved(page: &mut Shown) -> String {
    let did = page.did().replace("save[Int(", "").replace("save[Double(", "").replace(".0)]", "").replace(")]", "");
    did.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn part(place: &str, action: &str, shown: &str) -> Shown {
    whole(&format!(
        "{TYPES} {} component Main {{ {STATES} VStack {{ {place} Text(\"Change\").onTap {{ {CHANGE} }} }} }}",
        card("Card", action, shown)
    ))
}

#[test]
fn a_component_reads_what_it_was_given_as_it_is_now_wherever_it_stands() {
    let mut wrong = Vec::new();
    for shown in ["", "\\(title) \\(title)", "\\(big) \\(big) \\(title)"] {
        for (action, expected) in ACTIONS {
            let mut page = whole(&card("Main", action, shown));
            page.set("title", Value::Int(1));
            page.set("live", Value::Int(5));
            page.click("Go");
            page.set("title", Value::Int(7));
            page.set("live", Value::Int(6));
            page.wait(0.11);
            assert_eq!(saved(&mut page), expected, "the page, {action}, {shown}");
            for place in PLACES {
                let mut page = part(place, action, shown);
                page.click("Go");
                page.click("Change");
                page.wait(0.11);
                let saved = saved(&mut page);
                if saved != expected {
                    wrong.push(format!("{saved} and not {expected}: {place}, {action}, {shown}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_component_reads_what_it_was_given_after_an_event() {
    for (place, change) in [
        ("Card(title: t).onNext { @ }", "t = 7"),
        ("Card(title: same).onNext { @ }", "t = 7"),
        ("Around(title: t).onNext { @ }", "t = 7"),
        ("for r, i in all key r.id { Card(title: r.a).onNext { @ } }", "all[i].a = 7"),
        ("for r in all key r.id { Card(title: r.a).onNext { @ } }", "all = [Row(id: 5, a: 3), Row(id: 4, a: 7)]"),
        ("if let one = maybe { Card(title: one).onNext { @ } }", "maybe = 7"),
    ] {
        for (before, wait) in [("", 0.0), ("await sleep(0.1); ", 0.11)] {
            let mut page = whole(&format!(
                "type Row {{ id: int, a: int }}
                component Card(title: int) {{
                    event next()
                    let big = title * 10
                    VStack {{ Text(\"Go\").onTap {{ save(title); emit next(); {before}save(title); save(big) }}
                        Text(\"\\(big) \\(big)\") }}
                }}
                component Around(title: int) {{ event next() Card(title: title * 1).onNext {{ emit next(); save(title) }} }}
                component Main {{
                    state t = 1 state maybe: int? = 1 state all = [Row(id: 4, a: 1)]
                    let same = t * 1
                    VStack {{ Text(\"\\(same) \\(same)\") {} }}
                }}",
                place.replace('@', &format!("{before}{change}"))
            ));
            page.click("Go");
            page.wait(wait);
            page.wait(wait);
            let expected = match (place.starts_with("Around"), before) {
                (true, "") => "1 7 7 70",
                (true, _) => "1 1 7 70",
                _ => "1 7 70",
            };
            assert_eq!(saved(&mut page), expected, "{place}, {before}");
        }
    }
}

#[test]
fn a_component_keeps_what_it_was_given_when_that_has_gone() {
    for (place, change) in [
        ("for r in all key r.id { if r.id == 4 { Card(title: r.a) } }", "all = [Row(id: 5, a: 50)]"),
        ("for r in all key r.id { if r.id == 4 { Card(title: r.a) } }", "all = []"),
        (
            "List { for r in all key r.id { for _ in range(r.id == 4 ? 1 : 0) { Card(title: r.a) } } }",
            "all.remove(at: 0)",
        ),
        ("for r, i in all key r.id { if r.id == 4 { Card(title: i + 1) } }", "all = []"),
        ("if let one = maybe { Card(title: one) }", "maybe = nil"),
        ("if let one = maybe { let more = one * 1 Text(\"\\(more) \\(more)\") Card(title: more) }", "maybe = nil"),
        ("if let one = all.find(r => r.id == 4) { Card(title: one.a) }", "all = [Row(id: 5, a: 50)]"),
        ("switch way { case .far(k): Card(title: k) else: Text(\"up\") }", "way = .up"),
        ("switch way { case .far(k): Card(title: k) else: Text(\"up\") }", "way = .near(9)"),
        ("if t == 1 { Card(title: maybe ?? 1) }", "t = 2"),
    ] {
        for action in [
            "await sleep(0.1); save(title); save(big)",
            "after(0.1) { save(title); save(big) }",
            "emit gone(); save(title); save(big)",
            "emit gone(); await sleep(0.1); save(title); save(big)",
        ] {
            let place = place.replace("Card(", "Card(@");
            let place = place.split_once("Card(@").map(|(before, after)| {
                let end = after.find(") ").or(after.strip_suffix(')').map(str::len)).unwrap();
                format!("{before}Card({}).onGone {{ {change} }}{}", &after[..end], &after[end + 1..])
            });
            let place = place.unwrap();
            let mut page = whole(&format!(
                "type Row {{ id: int, a: int }}
                enum Way {{ up, far(int), near(int) }}
                component Card(title: int) {{
                    event gone()
                    let big = title * 10
                    VStack {{ Text(\"Go\").onTap {{ {action} }} Text(\"\\(big) \\(big)\") }}
                }}
                component Main {{
                    state t = 1 state maybe: int? = 1 state way: Way = .far(1)
                    state all = [Row(id: 4, a: 1), Row(id: 5, a: 50)]
                    VStack {{ {place} Text(\"Change\").onTap {{ {change} }} }}
                }}"
            ));
            page.click("Go");
            if !action.contains("gone") {
                page.click("Change");
            }
            page.wait(0.11);
            assert_eq!(saved(&mut page), "1 10", "{place}, {action}, {change}");
        }
    }
}

#[test]
fn a_component_changes_its_own_row_after_a_wait_wherever_that_is_now() {
    let row = "for r, i in all key r.id { if r.id == 4 { Part($all[i].a) } }";
    let deep = "for r, i in all key r.id { if r.id == 4 { Around($all[i]) } }";
    let shown = "for r, i in all key r.id { if r.id == 4 { let at = i * 1 Text(\"\\(at) \\(at)\") Part($all[at].a) } }";
    for place in [row, deep, shown] {
        for (change, expected) in [
            ("all = [Row(id: 6, a: 60), Row(id: 5, a: 50), Row(id: 4, a: 7)]", "60 50 9"),
            ("all.move(from: 0, before: 2)", "50 9"),
            ("all.remove(at: 0)", "50"),
            ("all = []", ""),
        ] {
            for action in ["v = await pick()", "await pick(); v = 9", "await pick(); v += 9 - v"] {
                let mut page = whole(&format!(
                    "type Row {{ id: int, a: int }}
                    component Part($v: int) {{ Text(\"Go\").onTap {{ {action} }} }}
                    component Around($row: Row) {{ Part($row.a) }}
                    component Main {{
                        state all = [Row(id: 4, a: 1), Row(id: 5, a: 50)]
                        VStack {{ {place} Text(\"Change\").onTap {{ {change} }}
                            Text(\"Save\").onTap {{ for r in all {{ save(r.a) }} }} }}
                    }}"
                ));
                page.click("Go");
                page.click("Change");
                page.answer(Ok(Value::Int(9)));
                page.did();
                page.click("Save");
                assert_eq!(saved(&mut page), expected, "{place}, {change}, {action}");
            }
        }
    }
}

#[test]
fn a_component_in_a_row_without_a_key_of_its_own_changes_the_place_that_it_was_given() {
    for action in [
        "await pick(); value = 5",
        "value = 1; await pick(); value += 1; value += 3",
        "count += 1; await pick(); value = 4; await pick(); count += 1; value += count - 1",
    ] {
        for key in ["", "key one"] {
            for shown in ["", "let at = i * 1 Text(\"\\(at) \\(at)\")"] {
                let mut page = whole(&format!(
                    "component Part(at: int, $value: int, $count: int) {{ Text(\"Go \\(at)\").onTap {{ {action} }} }}
                    component Main {{
                        state all = [0, 0, 0] state count = 0
                        VStack {{ for one, i in all {key} {{ {shown} Part(at: i, $all[i], $count) }}
                            Text(\"Save\").onTap {{ for one in all {{ save(one) }} }} }}
                    }}"
                ));
                page.click("Go 2");
                for _ in 0..action.matches("await").count() {
                    page.answer(Ok(Value::Null));
                }
                page.did();
                page.click("Save");
                assert_eq!(saved(&mut page), "0 0 5", "{action}, {key}, {shown}");
            }
        }
    }
}

#[test]
fn a_component_in_a_long_list_keeps_its_row_and_its_place() {
    for list in ["all", "isAll ? all : all.filter(r => r.id > 1)", "all.count() == 0 ? all.filter(r => r.id > 1) : all"]
    {
        let mut page = whole(&
        "type Row { id: int, a: int }
        component Part(a: int?, $picked: int) {
            Text(\"Go\").onTap { picked += 1; await pick(); picked += 4; save(picked); if let a = a { save(a) } else { save(0) } }
        }
        component Main {
            state all = [Row(id: 1, a: 1)] state picked = [0, 0] state isAll = true
            VStack {
                for r, i in LIST key r.id { if i == 1 { Part(a: r.a, $picked[i]) } }
                Text(\"Longer\").onTap { picked.append(7) }
            }
        }".replace("LIST", list),
    );
        page.set("all", Value::LongList(Rc::new(LongList { id: 1, len: 2, version: 1 })));
        page.click("Go");
        page.set("all", Value::LongList(Rc::new(LongList { id: 1, len: 2, version: 2 })));
        page.click("Longer");
        page.answer(Ok(Value::Null));
        assert!(saved(&mut page).ends_with("5 0"));
        assert_eq!(state(&page, "picked"), Value::list(vec![Value::Int(0), Value::Int(5), Value::Int(7)]));
    }
}

#[test]
fn each_component_that_hands_on_what_it_was_given_costs_an_action_as_much_as_the_one_before() {
    let size = |depth: usize, one: &str, other: &str| {
        let mut source = String::from(
            "component Part0(a: int, b: int) { Text(\"Go\").onTap { await sleep(0.1); save(a); save(b) } }\n",
        );
        for n in 1..=depth {
            let within = n - 1;
            source += &format!("component Part{n}(a: int, b: int) {{ Part{within}(a: {one}, b: {other}) }}\n");
        }
        source += &format!("component Main {{ state n = 1 state m = 2 Part{depth}(a: n, b: m) }}");
        file::write(&document(&source)).len()
    };
    for (one, other) in [("a + b", "a - b"), ("range(a).count(n => n > b)", "range(b).count(n => n > a)")] {
        let sizes = [4, 6, 8, 10].map(|depth| size(depth, one, other));
        assert!(sizes[3] - sizes[2] <= sizes[1] - sizes[0] + 8, "{one}: {sizes:?}");
    }
}
