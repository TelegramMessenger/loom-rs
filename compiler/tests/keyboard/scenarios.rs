use std::fs;

use loom_compiler::dump::value;
use loom_page::keys::Taken;
use loom_page::pointer::{DOWN, Pointer, UP};
use loom_page::view::{Act, MENU, PRESS, Spoken, To, WHOLE};
use loom_page::{Value, json};

use crate::page::{Page, root};
use crate::spoken;

type Step = (String, Vec<String>, Option<Vec<String>>);

const COMPARED: [&str; 6] = ["call ", "state ", "scroll ", "unused ", "not done", "focus "];
const NEED_LATER: [&str; 1] = ["links"];
const ENGINE_S_OWN: [&str; 3] = ["call ui.pass ", "call ui.focus ", "call ui.returnFocus "];

fn swift(name: &str) -> Vec<Step> {
    let answers = fs::read_to_string(root().join(format!("tests/access/answers/{name}.txt"))).unwrap();
    let mut steps: Vec<Step> = Vec::new();
    for line in answers.lines() {
        let starts = |all: &[&str]| all.iter().any(|p| line.starts_with(p));
        if let Some(step) = line.strip_prefix("-- ") {
            steps.push((step.into(), Vec::new(), None));
        } else if starts(&COMPARED) && !starts(&ENGINE_S_OWN) {
            let line = line.split(", with a ring").next().unwrap().split("; ").next().unwrap();
            steps.last_mut().unwrap().1.push(line.into());
        } else if line.trim_start().starts_with("AX") {
            steps.last_mut().unwrap().2.get_or_insert_default().push(line.into());
        }
    }
    steps
}

fn focus(page: &Page) -> String {
    let Some(spot) = page.view.focused() else { return "focus nothing".into() };
    let name = &page.view.drawing().unwrap().look_of(spot.item).unwrap().name;
    if spot.part == WHOLE { format!("focus #{name}") } else { format!("focus #{name} link {}", spot.part) }
}

fn act(page: &mut Page, words: &[&str]) -> &'static str {
    let id = page.id(words[1]);
    let all = page.view.spoken().unwrap().entries();
    let Some(at) = all.iter().position(|s| s.id == id) else { return "not said" };
    let nth = words.get(2).map_or(0, |n| n.parse::<usize>().unwrap());
    let is_inside = |s: &&Spoken| s.parent == at as u32;
    let inside = all.iter().filter(is_inside).nth(nth).filter(|_| words.len() > 2);
    let (said, act) = match words[0] {
        "press" => (&all[at], Act::Press),
        "menu" => (&all[at], Act::Menu),
        "show" => (&all[at], Act::Show),
        "child" => (inside.unwrap(), Act::Press),
        "action" if all[at].actions.is_empty() => (inside.unwrap(), Act::Press),
        "action" => (&all[at], Act::Other(nth as u32)),
        way => {
            let to = all[at].value + if way == "more" { all[at].step } else { -all[at].step };
            page.view.changed(id, Value::Double(to), true).unwrap();
            return "";
        }
    };
    let offered = match act {
        Act::Press => said.flags & PRESS != 0,
        Act::Menu => said.flags & MENU != 0,
        _ => true,
    };
    let part = said.part;
    page.view.act(id, part, act);
    if offered { "" } else { "not done" }
}

fn click(page: &mut Page, id: &str, side: Option<&&str>) {
    let now = page.now;
    let id = page.id(id);
    let corners = page.view.corners(id, now).unwrap();
    let (left, right) = (corners[0].0, corners[2].0);
    let x = match side {
        Some(&"left") => left + 3.0,
        Some(&"right") => right - 3.0,
        _ => (left + right) / 2.0,
    };
    let y = (corners[0].1 + corners[2].1) / 2.0;
    for action in [DOWN, UP] {
        page.view.pointer(&Pointer { action, clicks: 1, x, y, time: now, ..Pointer::default() });
    }
}

fn play(name: &str) -> Vec<Step> {
    let script = fs::read_to_string(root().join(format!("tests/access/{name}.scenario"))).unwrap();
    let mut size = (400.0, 600.0);
    let mut page = None;
    let mut source = String::new();
    let mut last: Vec<Value> = Vec::new();
    let mut had = String::new();
    let mut said = Vec::new();
    let mut steps = Vec::new();
    let mut record = |page: &mut Page, step: &str, after: &str| {
        page.update();
        let mut lines = page.took();
        let slots = page.view.slots().to_vec();
        for (i, v) in slots.iter().enumerate().filter(|(i, v)| last.get(*i) != Some(*v)) {
            lines.push(format!("state {} = {}", page.view.document().state[i].name, value(v)));
        }
        last = slots;
        let has = focus(page);
        if has != had {
            lines.push(has.clone());
            had = has;
        }
        lines.sort_by_key(|l| l.starts_with("scroll "));
        lines.extend((!after.is_empty()).then(|| after.to_owned()));
        let says = spoken::lines(&page.view);
        let tree = (says != said).then(|| says.clone());
        said = says;
        steps.push((step.to_owned(), lines, tree));
    };
    for line in script.lines().map(str::trim).filter(|l| !l.is_empty() && *l != "shortcuts") {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "page" => {
                source = fs::read_to_string(root().join(words[1])).unwrap();
                continue;
            }
            "size" => {
                size = (words[1].parse().unwrap(), words[2].parse().unwrap());
                continue;
            }
            _ => {}
        }
        let page = page.get_or_insert_with(|| {
            let mut page = Page::open(&source.replace(", role: \"knob\"", ""), size);
            record(&mut page, "load", "");
            page
        });
        let mut after = "";
        match words[0] {
            "key" => {
                after = match page.send(words[1], page.keyboard, true, words.contains(&"held")) {
                    Taken::Unused => "unused key",
                    Taken::Used => "",
                    Taken::LeavesForward => "leaves forward",
                    Taken::LeavesBack => "leaves back",
                }
            }
            "up" => _ = page.press_with(words[1], page.keyboard, false, false),
            "wait" => page.now += words[1].parse::<f64>().unwrap(),
            "set" => {
                let slot = page.view.slot(words[1]).unwrap();
                page.view.set(slot, json::read(words[2].as_bytes(), 1 << 16, 8, false).unwrap());
            }
            "focus" => {
                let to = words.get(1).map_or(To::Nothing, |id| To::Item(page.id(id), WHOLE));
                page.view.focus(to);
                page.keyboard = 0;
            }
            "click" => click(page, words[1], words.get(2)),
            "do" => after = act(page, &words[1..]),
            verb => panic!("can't {verb}: {line}"),
        }
        record(page, line, after);
    }
    steps
}

fn without(all: &[String], some: &[String]) -> Vec<String> {
    let mut left = some.to_vec();
    let mut is_new = |l: &&String| left.iter().position(|s| s == *l).map(|at| left.swap_remove(at)).is_none();
    all.iter().filter(|l| is_new(l)).cloned().collect()
}

fn heard(steps: &mut [Step]) {
    let mut last: Vec<String> = Vec::new();
    for (_, lines, tree) in steps {
        let Some(tree) = tree else { continue };
        lines.extend(without(&last, tree).iter().map(|l| format!("gone {}", l.trim_start())));
        lines.extend(without(tree, &last));
        last.clone_from(tree);
    }
}

fn is_heard(line: &str) -> bool {
    line.trim_start().strip_prefix("gone ").unwrap_or(line).trim_start().starts_with("AX")
}

fn unlike(all: &[String], others: &[String]) -> Vec<String> {
    let (heard, rest): (Vec<_>, Vec<_>) = all.iter().cloned().partition(|l| is_heard(l));
    let (others_heard, others_rest): (Vec<_>, Vec<_>) = others.iter().cloned().partition(|l| is_heard(l));
    let mut out = if rest == others_rest { Vec::new() } else { rest };
    out.extend(without(&heard, &others_heard));
    out
}

fn added(steps: &mut [Step]) {
    let mut last = String::new();
    for line in steps.iter_mut().flat_map(|s| &mut s.1) {
        if let Some(log) = line.strip_prefix("state log = ") {
            let log = log.to_owned();
            if let Some(more) = last.strip_suffix(']').and_then(|l| log.strip_prefix(l)) {
                let more = more.trim_start().strip_suffix(']').unwrap();
                let more = more.strip_prefix('[').and_then(|m| m.strip_suffix(']')).unwrap_or(more);
                *line = format!("state log += {more}");
            }
            last = log;
        }
    }
}

#[test]
fn the_keyboard_differs_from_swift_only_where_we_say() {
    let mut failures = Vec::new();
    let mut names: Vec<String> = fs::read_dir(root().join("tests/access"))
        .unwrap()
        .filter_map(|f| f.unwrap().file_name().to_str()?.strip_suffix(".scenario").map(str::to_owned))
        .collect();
    names.retain(|n| !NEED_LATER.contains(&&**n));
    names.sort();
    assert!(!names.is_empty());
    for name in &names {
        let (mut swift, mut engine) = (swift(name), play(name));
        added(&mut swift);
        added(&mut engine);
        heard(&mut swift);
        heard(&mut engine);
        assert_eq!(swift.len(), engine.len(), "{name}");
        let mut found = String::new();
        for (n, ((step, theirs, _), (mine, ours, _))) in swift.iter().zip(&engine).enumerate() {
            assert_eq!(step, mine, "{name}");
            if theirs != ours {
                let lines = |sign: &str, all: &[String]| -> String {
                    all.iter().map(|l| format!("{sign} {l}\n")).collect::<String>()
                };
                found +=
                    &format!("{n}. {step}\n{}{}", lines("-", &unlike(theirs, ours)), lines("+", &unlike(ours, theirs)));
            }
        }
        let path = root().join(format!("tests/access/differences/{name}.txt"));
        if std::env::var_os("LOOM_ACCESS_WRITE").is_some() {
            if found.is_empty() {
                _ = fs::remove_file(&path);
            } else {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, &found).unwrap();
            }
        }
        let known = fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        if found != known {
            failures.push(format!("{name}: the differences from Swift aren't those in {}:\n{found}", path.display()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
