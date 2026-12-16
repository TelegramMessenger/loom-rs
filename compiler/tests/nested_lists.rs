use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::Value;
use loom_page::host::NoHost;
use loom_page::look::Theme;
use loom_page::view::{Event, Logic, View};

const VIEWPORT: f64 = 150.0;

struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
}

enum Part {
    Leaf { height: u64, step: u64 },
    Rows { slot: usize, body: Vec<Part> },
}

fn parts(random: &mut Random, depth: usize, slots: &mut usize) -> Vec<Part> {
    let mut made: Vec<Part> = Vec::new();
    for _ in 0..1 + random.below(3) {
        made.push(if depth < 3 && random.below(2) == 0 {
            *slots += 1;
            Part::Rows { slot: *slots - 1, body: parts(random, depth + 1, slots) }
        } else {
            Part::Leaf { height: 10 + random.below(90), step: random.below(20) }
        });
    }
    made
}

fn write(parts: &[Part], depth: usize, path: &str, into: &mut String) {
    for (k, part) in parts.iter().enumerate() {
        match part {
            Part::Leaf { height, step } => {
                let height = match depth {
                    0 => height.to_string(),
                    _ => format!("{height} + {step} * (r{} % 3)", depth - 1),
                };
                into.push_str(&format!("Rect().frame(width: 50, height: {height}).id(\"{path}{k}\")\n"));
            }
            Part::Rows { slot, body } => {
                into.push_str(&format!("for r{depth} in n{slot} key r{depth} {{\n"));
                write(body, depth + 1, &format!("{path}{k}:\\(r{depth})/"), into);
                into.push_str("}\n");
            }
        }
    }
}

fn expect(parts: &[Part], row: u64, path: &str, lists: &[Vec<u64>], into: &mut Vec<(String, f64)>) {
    for (k, part) in parts.iter().enumerate() {
        match part {
            Part::Leaf { height, step } => into.push((format!("{path}{k}"), (height + step * (row % 3)) as f64)),
            Part::Rows { slot, body } => {
                for &r in &lists[*slot] {
                    expect(body, r, &format!("{path}{k}:{r}/"), lists, into);
                }
            }
        }
    }
}

fn change(random: &mut Random, rows: &mut Vec<u64>) {
    match random.below(4) {
        0 => *rows = (0..random.below(16)).collect(),
        1 => rows.reverse(),
        2 => {
            let from = random.below(rows.len() as u64 + 1) as usize;
            let count = random.below(4) as usize;
            rows.drain(from..(from + count).min(rows.len()));
        }
        _ => {
            let at = random.below(rows.len() as u64 + 1) as usize;
            let next = rows.iter().max().map_or(0, |m| m + 1);
            rows.splice(at..at, next..next + 1 + random.below(3));
        }
    }
}

fn settle(view: &mut View) {
    for _ in 0..16 {
        view.update(10.0);
        while let Some(event) = view.next_event() {
            if let Event::Scroll { id, to, .. } = event {
                view.scrolled(id, to, to);
            }
        }
        let layout = view.layout().unwrap();
        let scroll = view.drawing().unwrap().entries().iter().find(|e| layout.extent(e.item).is_some()).unwrap();
        let (id, extent, at) = (scroll.id, layout.extent(scroll.item).unwrap(), layout.position(scroll.item).unwrap());
        let inside = at.clamp(extent.min, extent.max);
        if inside != at {
            view.scrolled(id, inside, inside);
        }
        if !view.needs_update() {
            return;
        }
    }
    panic!("the page never rests");
}

fn built(view: &View) -> (u32, u64, Vec<(String, f64, f64)>) {
    let (layout, drawing) = (view.layout().unwrap(), view.drawing().unwrap());
    let scroll = drawing.entries().iter().find(|e| layout.extent(e.item).is_some()).unwrap();
    let at = layout.position(scroll.item).unwrap();
    let mut found = Vec::new();
    for e in drawing.entries() {
        let name = drawing.look(e).name.to_string();
        if !name.is_empty() {
            let (start, length, _) = layout.place_in_scroll(e.item, false).unwrap();
            found.push((name, start + at, length));
        }
    }
    (scroll.item, scroll.id, found)
}

fn check(view: &View, expected: &[(String, f64)], spacing: f64) {
    let (scroll, _, rows) = built(view);
    let layout = view.layout().unwrap();
    let (at, extent) = (layout.position(scroll).unwrap(), layout.extent(scroll).unwrap());
    let mut last: Option<(usize, f64)> = None;
    let mut seen = at;
    for (name, start, length) in &rows {
        let from = last.map_or(0, |l| l.0 + 1);
        let k = from + expected[from..].iter().position(|e| e.0 == *name).unwrap_or_else(|| panic!("{name} again"));
        assert_eq!(*length, expected[k].1, "{name}");
        if let Some((before, end)) = last
            && before + 1 == k
        {
            assert_eq!(*start, end + spacing, "{name} after {}", expected[before].0);
        }
        if k == 0 {
            assert_eq!(*start, extent.min, "{name} is first");
        }
        if *start <= seen + spacing {
            seen = seen.max(start + length);
        }
        last = Some((k, start + length));
    }
    let end = last.is_none_or(|l| l.0 + 1 == expected.len());
    assert!(seen >= at + VIEWPORT || end, "{at} to {seen} is built, of {VIEWPORT}");
}

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(default)
}

fn play(random: &mut Random, kind: &str, spacing: f64, checked: bool) {
    let mut slots = 0;
    let parts = parts(random, 0, &mut slots);
    let mut lists: Vec<Vec<u64>> = (0..slots).map(|_| (0..1 + random.below(12)).collect()).collect();
    let mut source = String::new();
    for (k, rows) in lists.iter().enumerate() {
        source.push_str(&format!("state n{k} = {rows:?}\n"));
    }
    source.push_str(&format!("ScrollView {{ {kind} {{\n"));
    write(&parts, 0, "", &mut source);
    source.push_str(&format!("}} }}.frame(width: 300, height: {VIEWPORT})\n"));
    println!("PAGE\n{source}");
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(&source, &options).unwrap().document;
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost));
    view.set_theme(Theme::default());
    view.resize(400.0, 600.0, 1.0);
    for _ in 0..20 {
        settle(&mut view);
        let mut expected = Vec::new();
        expect(&parts, 0, "", &lists, &mut expected);
        if checked {
            check(&view, &expected, spacing);
        }
        if slots > 0 && random.below(5) == 0 {
            let slot = random.below(slots as u64) as usize;
            change(random, &mut lists[slot]);
            println!("SET n{slot} {:?}", lists[slot]);
            let at = view.slot(&format!("n{slot}")).unwrap();
            view.set(at, Value::list(lists[slot].iter().map(|&r| Value::Int(r as i64)).collect()));
        } else {
            let (item, id, _) = built(&view);
            let extent = view.layout().unwrap().extent(item).unwrap();
            let to = (extent.min + (extent.max - extent.min) * random.below(11) as f64 / 10.0).round();
            println!("SCROLL {to} of {extent:?}");
            view.scrolled(id, to, to);
        }
    }
}

#[test]
fn rows_of_lists_in_rows_follow_one_another() {
    let mut random = Random(setting("LOOM_NESTED_SEED", 0x9E37_79B9_7F4A_7C15));
    for _ in 0..setting("LOOM_NESTED_ROUNDS", 60) {
        let spacing = random.below(3) * 5;
        play(&mut random, &format!("List(spacing: {spacing})"), spacing as f64, true);
    }
}

#[test]
fn grids_with_lists_in_rows_come_to_rest() {
    let mut random = Random(setting("LOOM_NESTED_SEED", 0x9E37_79B9_7F4A_7C15));
    for _ in 0..setting("LOOM_NESTED_ROUNDS", 60) {
        let columns = 1 + random.below(4);
        play(&mut random, &format!("LazyGrid(columns: {columns}, spacing: 4)"), 4.0, false);
    }
}
