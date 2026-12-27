use std::collections::HashMap;

use crate::run::run;
use crate::samples::{Sample, compiled};

fn after(text: &str, change: &str, left: &str) -> Option<String> {
    let sample = Sample { at: change.into(), text, steps: vec![("tap", "Go"), ("wait", "1"), ("shows", left)] };
    match compiled(&sample, &HashMap::new()) {
        Err(message) => Some(format!("{change}: {message}")),
        Ok(document) => run(&sample, document),
    }
}

#[test]
fn a_list_or_a_text_at_its_limit_is_as_the_manual_says() {
    let mut failures = Vec::new();
    for (first, change, left) in [
        ("range(99999)", "all.append(1); all.append(2); all.append(3)", "100000 left"),
        ("range(100000)", "all.insert(5, at: 0)", "0 left"),
        ("[\"a\"]", "all = \"a\".padStart(200001, \",\").split(\",\")", "0 left"),
        ("range(99999)", "all = all + [1, 2, 3]", "0 left"),
        ("range(99999)", "all += [1, 2, 3]", "0 left"),
        ("[1]", "all = range(200000)", "100000 left"),
        ("\"a\".padStart(1048570)", "all += \"0123456789\"", "0 left"),
        ("\"a\".padStart(1048570)", "all = \"\\(all)0123456789\"", "0 left"),
        ("\"a\".padStart(1048570)", "all = [all, all].join(\"\")", "0 left"),
        ("\"a\".padStart(1048570)", "all = all.replace(\" \", \"--\")", "0 left"),
        ("\"a\".padStart(600000, \"ß\")", "all = all.upper()", "0 left"),
        ("\"a\".padStart(500000, \"İ\")", "all = all.lower()", "0 left"),
        ("\"a\"", "all = all.padStart(2000000)", "1048576 left"),
        ("\"a\"", "all = all.padEnd(2000000)", "1048576 left"),
        ("\"ß\"", "all = all.padStart(2000000)", "0 left"),
        ("\"a\"", "all = all.padEnd(2000000, \"ß\")", "0 left"),
    ] {
        let text = format!(
            "component Page {{\nstate all = {first}\nText(\"\\(all.count()) left\")\nText(\"Go\").onTap {{ {change} }}\n}}\n"
        );
        failures.extend(after(&text, change, left));
    }
    let fields = (0..12).map(|n| format!("f{n}: int = 0")).collect::<Vec<_>>().join(", ");
    for (state, change, count, left) in [
        ("all = Box(rows: range(100000))", "all.rows.append(1)", "all.rows.count()", "0 left"),
        ("all = [range(100000)]", "all[0].append(1)", "all[0].count()", "0 left"),
        ("all = 7", "var l = range(100000); l.append(1); all = l.count()", "all", "0 left"),
        ("all: [Wide] = []", "all = range(80658).map(n => Wide()); all.append(Wide())", "all.count()", "80659 left"),
        ("all: [Wide] = []", "all = range(80659).map(n => Wide()); all.append(Wide())", "all.count()", "80659 left"),
        ("all: [Wide] = []", "all = range(80659).map(n => Wide()); all += [Wide()]", "all.count()", "0 left"),
        ("all: [Wide] = []", "all = range(80659).map(n => Wide()); all.insert(Wide(), at: 0)", "all.count()", "0 left"),
        ("all: [Wide] = []", "all = range(100000).map(n => Wide())", "all.count()", "100000 left"),
        (
            "all: [Wide] = []",
            "all = range(100000).map(n => Wide()).filter(n => n.f1 == 0)",
            "all.count()",
            "100000 left",
        ),
        ("all: [Wide] = []", "all = range(80660).map(n => Wide(f0: n)); all = all.unique()", "all.count()", "0 left"),
        ("all = 7", "let l = range(80660).map(n => Wide()); all = l.zip(l).count()", "all", "0 left"),
        ("all = 7", "let l = range(80660).map(n => Wide()); all = l.chunk(10).count()", "all", "0 left"),
        ("all = 7", "let l = range(80660).map(n => Wide()); all = l.groupBy(n => \"a\").count()", "all", "0 left"),
        ("all = 7", "let l = range(80000).map(n => Wide()); all = l.groupBy(n => \"a\").count()", "all", "1 left"),
        (
            "all = Two()",
            "all.b = range(5).map(n => Wide()); all.a = range(60000).map(n => Wide()); all.b = all.a",
            "all.b.count()",
            "5 left",
        ),
        ("all = 7", "var l = range(80659).map(n => Wide()); l.append(Wide()); all = l.count()", "all", "0 left"),
        ("all = Two()", "all.a = range(80659).map(n => Wide()); all.a.append(Wide())", "all.a.count()", "0 left"),
        (
            "all = Two()",
            "all.a = range(60000).map(n => Wide()); all.b = all.a",
            "all.a.count() - all.b.count()",
            "60000 left",
        ),
        (
            "all = 7",
            "let l = range(60000).map(n => Wide()); let two = Two(a: l, b: l); all = two.a.count() + two.b.count()",
            "all",
            "0 left",
        ),
        (
            "all: [string: [Wide]] = [:]",
            "all[\"a\"] = range(60000).map(n => Wide()); all[\"b\"] = all[\"a\"] ?? []",
            "(all[\"a\"] ?? []).count() - (all[\"b\"] ?? []).count()",
            "60000 left",
        ),
        (
            "all = 0",
            "for n in range(12000) { all += 1 }; for n in range(12000) { all += 1 }; all = 5",
            "all",
            "12499 left",
        ),
        (
            "all = 0",
            "for n in range(12000) { all += 1 }; await sleep(0); for n in range(12000) { all += 1 }",
            "all",
            "24000 left",
        ),
        ("all = 0", "for n in range(100000) { all += 1 }; all = 5", "all", "12500 left"),
        ("all = 0", "for n in range(12000) { all += 1 }; all = 5", "all", "5 left"),
        ("all = 0", "all = range(100000).map(n => n * 2 + 1).count()", "all", "100000 left"),
    ] {
        let text = format!(
            "type Box {{ rows: [int] }}\ntype Wide {{ {fields} }}\ntype Two {{ a: [Wide] = [], b: [Wide] = [] }}\ncomponent Page {{\nstate {state}\nText(\"\\({count}) left\")\nText(\"Go\").onTap {{ {change} }}\n}}\n"
        );
        failures.extend(after(&text, change, left));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
