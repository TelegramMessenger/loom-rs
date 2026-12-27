use loom_page::{Value, file};

use crate::shown::Shown;
use crate::written::{try_document, whole, why_not_whole};

const TYPES: &str = "
type Row { id: int, a: int, text: string = \"\" }
enum Way { up, far(int) }
";

fn saved(page: &mut Shown) -> String {
    page.did()
        .replace("await pick[]", "")
        .replace("save[Int(", "")
        .replace(")]", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn did(parts: &str, states: &str, view: &str, steps: &[&str]) -> String {
    let mut page = whole(&format!(
        "{TYPES}{parts}
        component Main {{
            state all = [Row(id: 1, a: 10), Row(id: 2, a: 20), Row(id: 3, a: 30)]
            {states}
            VStack {{ {view}
                Text(\"First\").onTap {{ all.remove(at: 0) }}
                Text(\"Top\").onTap {{ all.insert(Row(id: 9, a: 90), at: 0) }}
                Text(\"Rows\").onTap {{ for one in all {{ save(one.id); save(one.a) }} }}
            }}
        }}"
    ));
    page.did();
    for step in steps {
        match *step {
            "answer" => page.answer(Ok(Value::Int(7))),
            "wait" => page.wait(0.11),
            "long wait" => page.wait(1.01),
            title => page.click(title),
        }
    }
    saved(&mut page)
}

#[test]
fn an_action_that_gives_its_row_another_key_goes_on_with_that_row() {
    let row = "for r, i in all key r.id { Part($all[i]) }";
    for action in [
        "row.id = 9; row.a = 5; save(row.a); save(row.id)",
        "row = Row(id: 9, a: 1); row.a = 5; save(row.a); save(row.id)",
        "row.id = await pick(); row.id = 9; row.a = 5; save(row.a); save(row.id)",
        "let id = await pick(); row.id = id + 2; await pick(); row.a = 5; save(row.a); save(row.id)",
        "if row.a > 0 { row.id = 9 }; row.a = 5; save(row.a); save(row.id)",
        "rename(); row.a = 5; save(row.a); save(row.id)",
        "row.id = 8; row.id = 9; await pick(); row.a = 5; save(row.a); save(row.id)",
    ] {
        let part = format!(
            "component Part($row: Row) {{ func rename() {{ row.id = 9 }}
            Text(\"Go \\(row.id)\").onTap {{ {} }} }}",
            action.replace("}; ", "}\n")
        );
        let steps: Vec<&str> =
            ["Go 2"].into_iter().chain(vec!["answer"; action.matches("await").count()]).chain(["Rows"]).collect();
        assert_eq!(did(&part, "", row, &steps), "5 9 1 10 9 5 3 30", "{action}");
    }
}

#[test]
fn a_handler_that_gives_the_row_another_key_leaves_the_action_with_that_row() {
    let part = "component Part($row: Row) { event sent(id: int)
        Text(\"Go \\(row.id)\").onTap { let id = await pick(); emit sent(id); row.a = 5; save(row.id) } }";
    let row = "for r, i in all key r.id { Part($all[i]).onSent { id => all[i].id = id; save(r.id) } }";
    assert_eq!(did(part, "", row, &["Go 2", "Top", "answer", "Rows"]), "2 7 9 90 1 10 7 5 3 30");
}

#[test]
fn a_handler_that_renames_the_row_and_does_more_never_leaves_the_action_with_another_row() {
    let part = "component Part($row: Row) { event sent(id: int)
        Text(\"Go \\(row.id)\").onTap { emit sent(7); row.a = 5; save(row.id); save(row.a) } }";
    for (handler, expected) in [
        ("all[i].id = id; await sleep(0.1)", "7 5 1 10 7 5 3 30"),
        ("all[i].id = id; await sleep(0.1); all.remove(at: 0)", "7 5 7 5 3 30"),
        ("all[i].id = id; all.insert(Row(id: 9, a: 90), at: 0)", "2 20 9 90 1 10 7 20 3 30"),
    ] {
        let row = format!("for r, i in all key r.id {{ Part($all[i]).onSent {{ id => {handler} }} }}");
        assert_eq!(did(part, "", &row, &["Go 2", "wait", "Rows"]), expected, "{handler}");
    }
}

#[test]
fn what_comes_from_a_row_that_is_gone_stays_as_it_was_seen_last() {
    let parts = "
        component Whole($row: Row) { Text(\"Go \\(row.id)\").onTap { await pick(); save(row.id); save(row.a) } }
        component Two(id: int, title: int) { Text(\"Go \\(id)\").onTap { await pick(); save(id); save(title) } }
        component Middle(id: int, title: int, $more: int) { Two(id: id, title: title + more) }
        component Function(id: int, title: int) { func tell() { save(id); save(title) }
            Text(\"Go \\(id)\").onTap { await pick(); tell() } }
    ";
    let states = "state names = [11, 12, 13] state more = 0";
    for (used, expected) in [
        ("Whole($all[i])", "1 10"),
        ("Two(id: r.id, title: names[i])", "1 11"),
        ("Two(id: all[i].id, title: all[i].a)", "1 10"),
        ("Two(id: r.id, title: r.a + more)", "1 10"),
        ("Middle(id: r.id, title: names[i], $more)", "1 11"),
        ("Function(id: r.id, title: names[i])", "1 11"),
    ] {
        let view = format!(
            "for r, i in all key r.id {{ {used} }}
            Text(\"Lose\").onTap {{ all.remove(at: 0); names.remove(at: 0); more = 5 }}"
        );
        assert_eq!(did(parts, states, &view, &["Go 1", "Lose", "answer"]), expected, "{used}");
    }
}

#[test]
fn a_write_to_a_row_that_is_gone_goes_nowhere() {
    let parts =
        "component Put($v: int, id: int) { Text(\"Go \\(id)\").onTap { await pick(); v = 99; v += 1; save(v) } }
        component PutLast($v: int, id: int) { Text(\"Go \\(id)\").onTap { v = await pick() } }";
    let lose = "Text(\"Lose\").onTap { all.remove(at: 1) }";
    for (used, seen) in [
        ("Put($all[i].a, id: r.id)", "20 "),
        ("Put($all[i + 1].a, id: r.id)", "30 "),
        ("Put($all[i - 1].a, id: r.id)", "10 "),
        ("PutLast($all[i + 1].a, id: r.id)", ""),
    ] {
        let view = format!("for r, i in all key r.id {{ if r.id == 2 {{ {used} }} }} {lose}");
        let expected = format!("{seen}1 10 3 30");
        assert_eq!(did(parts, "", &view, &["Go 2", "Lose", "answer", "Rows"]), expected, "{used}");
    }
}

#[test]
fn a_name_that_is_gone_keeps_the_value_that_was_seen_last_and_not_the_first() {
    let tick = "component Tick(id: int) { Text(\"Go\").onTap { save(id); await sleep(0.1); save(id); await sleep(0.1); save(id) } }
        component Told(id: int) { event told() Text(\"Go\").onTap { save(id); emit told(); save(id); emit told(); save(id) } }";
    let states = "state open: int? = 1 state way: Way = .far(1) state times = 0";
    let steps = ["Go", "Two", "wait", "None", "wait"];
    for (view, two, none) in [
        ("if let one = open { Tick(id: one) }", "open = 2", "open = nil"),
        ("switch way { case .far(one): Tick(id: one) else: Text(\"up\") }", "way = .far(2)", "way = .up"),
        ("if let one = all.find(r => r.a == 10) { Tick(id: one.id) }", "all[0].id = 2", "all[0].a = 0"),
    ] {
        let view = format!("{view} Text(\"Two\").onTap {{ {two} }} Text(\"None\").onTap {{ {none} }}");
        assert_eq!(did(tick, states, &view, &steps), "1 2 2", "{view}");
    }
    let told = "if let one = open { Told(id: one).onTold { times += 1; open = times == 1 ? 2 : nil } }";
    assert_eq!(did(tick, states, told, &["Go"]), "1 2 2");
}

#[test]
fn a_part_whose_place_is_gone_is_read_as_it_was_and_not_written() {
    let part = "component Put($row: Row) { Text(\"Go\").onTap { await pick(); row.a = 5; save(row.a) } }";
    let view = "if let i = picked { Put($all[i]) } Text(\"None\").onTap { picked = nil }";
    let steps = ["Go", "None", "answer", "Rows"];
    assert_eq!(did(part, "state picked: int? = 1", view, &steps), "20 1 10 2 20 3 30");
}

#[test]
fn a_let_keeps_the_value_of_a_row_that_changes_after_it() {
    let part = "component Part(a: int, id: int) { Text(\"Go \\(id)\").onTap { let before = a; await pick(); save(before); save(a) } }";
    let view = "for r in all key r.id { Part(a: r.a, id: r.id) } Text(\"Change\").onTap { all[1].a = 21 }";
    assert_eq!(did(part, "", view, &["Go 2", "Change", "Top", "answer"]), "20 21");
}

#[test]
fn a_row_in_a_row_that_is_gone_is_gone_too() {
    let parts = "type Group { id: int, rows: [Row] }
        component Put($row: Row) { Text(\"Go \\(row.id)\").onTap { await pick(); row.a = 5; save(row.a) } }";
    let states = "state groups = [Group(id: 1, rows: [Row(id: 1, a: 1)]), Group(id: 2, rows: [Row(id: 1, a: 2)])]";
    let view =
        "for g, j in groups key g.id { for r, i in g.rows key r.id { if g.id == 1 { Put($groups[j].rows[i]) } } }
        Text(\"Lose\").onTap { groups.remove(at: 0) }
        Text(\"Swap\").onTap { groups.move(from: 0, before: 2) }
        Text(\"Groups\").onTap { for g in groups { save(g.rows[0].a) } }";
    assert_eq!(did(parts, states, view, &["Go 1", "Lose", "answer", "Groups"]), "1 2");
    assert_eq!(did(parts, states, view, &["Go 1", "Swap", "answer", "Groups"]), "5 2 5");
}

struct Random(u64);

impl Random {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % most
    }
}

#[derive(Default)]
struct Model {
    rows: Vec<(i64, i64)>,
    own: Option<usize>,
    seen: (i64, i64),
    said: Vec<i64>,
}

impl Model {
    fn write(&mut self, change: impl Fn(&mut (i64, i64))) {
        if let Some(at) = self.own {
            change(&mut self.rows[at]);
            self.seen = self.rows[at];
        }
    }
}

fn an_own_step(random: &mut Random, next: &mut i64, model: &mut Model, deep: usize) -> String {
    *next += 1;
    let n = *next;
    match random.below(if deep == 0 { 7 } else { 9 }) {
        0 => {
            model.write(|row| row.0 = n);
            format!("row.id = {n}\n")
        }
        1 | 2 => {
            model.write(|row| row.1 = n);
            format!("row.a = {n}\n")
        }
        3 => {
            model.write(|row| *row = (n, n));
            format!("row = Row(id: {n}, a: {n})\n")
        }
        4 => {
            model.said.extend([model.seen.0, model.seen.1]);
            "save(row.id)\nsave(row.a)\n".into()
        }
        5 => {
            model.write(|row| row.0 = n);
            format!("rename({n})\n")
        }
        6 if model.own.is_some() => {
            model.write(|row| row.0 = n);
            format!("emit renamed({n})\n")
        }
        6 => "tell()\n".into(),
        7 => {
            let is_so = model.seen.1 % 2 == 0;
            let mut other = Model { rows: model.rows.clone(), own: model.own, seen: model.seen, said: Vec::new() };
            let then = an_own_step(random, next, if is_so { model } else { &mut other }, deep - 1);
            format!("if row.a % 2 == 0 {{\n{then}}}\n")
        }
        _ => format!("withAnimation(.ease) {{\n{}}}\n", an_own_step(random, next, model, deep - 1)),
    }
}

fn another_s_step(random: &mut Random, next: &mut i64, model: &mut Model) -> String {
    *next += 1;
    let n = *next;
    let count = model.rows.len();
    match random.below(6) {
        0 | 1 => {
            model.rows.insert(0, (n, n));
            model.own = model.own.map(|at| at + 1);
            format!("all.insert(Row(id: {n}, a: {n}), at: 0)\n")
        }
        2 if count > 0 && random.below(3) == 0 => {
            let at = random.below(count);
            model.rows.remove(at);
            model.own = model.own.filter(|own| *own != at).map(|own| own - usize::from(own > at));
            format!("all.remove(at: {at})\n")
        }
        3 if count > 0 => {
            let first = model.rows.remove(0);
            model.rows.push(first);
            model.own = model.own.map(|at| if at == 0 { count - 1 } else { at - 1 });
            format!("all.move(from: 0, before: {count})\n")
        }
        4 if count > 0 => {
            let at = random.below(count);
            model.rows[at].1 = n;
            format!("all[{at}].a = {n}\n")
        }
        _ => String::new(),
    }
}

#[test]
fn an_action_keeps_to_its_own_row_whatever_it_and_others_do_to_it() {
    let rounds = std::env::var("LOOM_FUZZ_ITERATIONS").map_or(150, |rounds| rounds.parse().unwrap());
    for seed in 1..=rounds {
        let mut random = Random(seed * 0x9E37_79B9 + 1);
        let mut next = 100;
        let mut model = Model { rows: vec![(1, 10), (2, 20), (3, 30)], own: Some(1), seen: (2, 20), said: Vec::new() };
        let (mut action, mut buttons) = (String::new(), String::new());
        for n in 0..4 {
            for _ in 0..1 + random.below(4) {
                action += &an_own_step(&mut random, &mut next, &mut model, 2);
            }
            action += "await sleep(1)\n";
            let steps: String =
                (0..random.below(3)).map(|_| another_s_step(&mut random, &mut next, &mut model)).collect();
            buttons += &format!("Text(\"Step {n}\").onTap {{\n{steps}}}\n");
            if let Some(at) = model.own {
                model.seen = model.rows[at];
            }
            action += "save(row.id)\nsave(row.a)\n";
            model.said.extend([model.seen.0, model.seen.1]);
        }
        let part = format!(
            "component Part($row: Row) {{ event renamed(id: int)
            func rename(id: int) {{ row.id = id }}
            func tell() {{ }}
            Text(\"Go \\(row.id)\").onTap {{\n{action}}} }}"
        );
        let view = format!(
            "for r, i in all key r.id {{ Part($all[i]).onRenamed {{ id => all[i].id = id }} }}
            {buttons}"
        );
        let steps = [
            "Go 2",
            "Step 0",
            "long wait",
            "Step 1",
            "long wait",
            "Step 2",
            "long wait",
            "Step 3",
            "long wait",
            "Rows",
        ];
        model.said.extend(model.rows.iter().flat_map(|row| [row.0, row.1]));
        let expected: Vec<String> = model.said.iter().map(i64::to_string).collect();
        assert_eq!(did(&part, "", &view, &steps), expected.join(" "), "{seed}\n{action}\n{buttons}");
    }
}

#[test]
fn a_costly_parameter_that_is_read_often_after_a_wait_is_not_worked_out_each_time() {
    for used in
        ["Card(n: rows.count(n => picked.contains(known(n))))", "Middle(n: rows.count(n => picked.contains(known(n))))"]
    {
        let mut page = whole(&format!(
            "extern func known(n: int) -> int
            component Card(n: int) {{ Text(\"Go\").onTap {{ await pick(); save(n); save(n); save(n); save(n); save(n) }} }}
            component Middle(n: int) {{ Card(n: n) }}
            component Main {{ state rows = range(200) state picked = [1, 3, 5]
                VStack {{ {used} Text(\"More\").onTap {{ picked.append(7) }} }} }}"
        ));
        page.click("Go");
        page.click("More");
        let before = page.calls();
        page.answer(Ok(Value::Int(0)));
        assert_eq!(saved(&mut page), "4 4 4 4 4");
        assert!(page.calls() - before <= 400, "{used}: {}", page.calls() - before);
    }
}

#[test]
fn an_action_without_room_to_find_its_row_is_refused_and_not_wrong() {
    let (mut runs, mut is_refused) = (0, 0);
    for names in 235..262 {
        let lets: String = (0..names).map(|n| format!("let x{n} = all.count() + {n}\n")).collect();
        let sum: String = (0..names).map(|n| format!("x{n}, ")).collect();
        let source = format!(
            "{TYPES}component Part($row: Row, all: [int]) {{
                Text(\"Go \\(row.id)\").onTap {{ {lets} await pick(); save(row.a); save([{sum}].sum()) }} }}
            component Main {{ state all = [Row(id: 1, a: 10), Row(id: 2, a: 20)] state some = [1]
                VStack {{ for r, i in all key r.id {{ Part($all[i], all: some) }}
                    Text(\"Top\").onTap {{ all.insert(Row(id: 9, a: 90), at: 0); some = [] }} }} }}"
        );
        let Ok(document) = try_document(&source) else {
            assert!(why_not_whole(&source).contains("too much for one place"), "{names}");
            is_refused += 1;
            continue;
        };
        let read = file::read(&file::write(&document)).unwrap_or_else(|error| panic!("{names}: {error:?}"));
        let mut page = Shown::open(read, &[]);
        page.click("Go 2");
        page.click("Top");
        page.answer(Ok(Value::Int(0)));
        assert_eq!(saved(&mut page), format!("20 {}", names + names * (names - 1) / 2), "{names}");
        runs += 1;
    }
    assert!(runs > 3 && is_refused > 3, "{runs} {is_refused}");
}
