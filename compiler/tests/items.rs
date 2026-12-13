use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::dump::value as print;
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile};
use loom_page::drawing::{
    CHANGE_ADDED, CHANGE_CHILDREN, CHANGE_CONTENT, CHANGE_FRAME, CHANGE_STYLE, Content, Drawing, Kind, Look, Text,
};
use loom_page::host::{Format, Host};
use loom_page::items::{ADDED, CHILDREN, Items, PROPS};
use loom_page::layout::{Env, Extent, Layout, Rect, Sticky, TextSize};
use loom_page::look::{Font, NamedFont, Theme};
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, PropValue, Record, Value};

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const WORDS: [&str; 8] = ["", "a", "b", "photo", "video", "1", "Anna", "x y"];
const FIELDS: [&str; 8] = ["id", "name", "kind", "title", "count", "items", "text", "selected"];

fn value(random: &mut Random, depth: usize) -> Value {
    match random.below(if depth == 0 { 5 } else { 8 }) {
        0 => Value::Null,
        1 => Value::Bool(random.below(2) == 1),
        2 => Value::Int(random.below(12) as i64 - 2),
        3 => Value::Double(random.below(40) as f64 / 4.0 - 1.0),
        4 => Value::string(WORDS[random.below(WORDS.len())]),
        5 | 6 => {
            let n = random.below(6);
            Value::list((0..n).map(|_| value(random, depth - 1)).collect())
        }
        _ => {
            let mut record = Record::empty();
            for _ in 0..random.below(4) {
                record.set(FIELDS[random.below(FIELDS.len())], value(random, depth - 1));
            }
            if random.below(2) == 0 {
                record.set("id", Value::Int(random.below(6) as i64));
            }
            Value::Record(record)
        }
    }
}

fn mutate(random: &mut Random, old: &Value) -> Value {
    match old {
        Value::List(list) if random.below(4) != 0 => {
            let mut items = list.to_vec();
            match random.below(6) {
                0 if !items.is_empty() => {
                    items.remove(random.below(items.len()));
                }
                1 if !items.is_empty() => {
                    let at = random.below(items.len());
                    let copy = items[random.below(items.len())].clone();
                    items.insert(at, copy);
                }
                2 if items.len() > 1 => {
                    let (a, b) = (random.below(items.len()), random.below(items.len()));
                    items.swap(a, b);
                }
                3 if !items.is_empty() => {
                    let at = random.below(items.len());
                    items[at] = mutate(random, &items[at]);
                }
                4 => items.reverse(),
                _ => items.insert(random.below(items.len() + 1), value(random, 2)),
            }
            Value::list(items)
        }
        Value::Record(record) if random.below(4) != 0 => {
            let mut record = record.clone();
            let field = FIELDS[random.below(FIELDS.len())];
            let next = mutate(random, &record.get(field).cloned().unwrap_or_default());
            record.set(field, next);
            Value::Record(record)
        }
        Value::Int(i) if random.below(2) == 0 => Value::Int(i + random.below(3) as i64 - 1),
        Value::Bool(b) => Value::Bool(!b),
        _ => value(random, 3),
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests")
}

fn loom_files(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "loom") && !p.ends_with("prelude.loom"))
        .collect();
    files.sort();
    files
}

fn documents() -> Vec<(PathBuf, Document)> {
    let mut libraries = Libraries::standard();
    for folder in ["compiler/libraries", "runtime/libraries"] {
        let mut manifests: Vec<PathBuf> = fs::read_dir(root().join(folder))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        manifests.sort();
        for path in manifests {
            libraries.declare(Library::from_json(&fs::read_to_string(&path).unwrap()).unwrap());
        }
    }
    let mut folders: Vec<PathBuf> =
        fs::read_dir(root().join("compiler/pages")).unwrap().map(|e| e.unwrap().path()).collect();
    folders.sort();
    folders.extend(
        ["interpreter/pages", "runtime/pages", "benchmarks", "layout/pages", "drawing/pages"].map(|f| root().join(f)),
    );
    let mut documents = Vec::new();
    for folder in folders {
        let prelude_path = folder.join("prelude.loom");
        let prelude =
            prelude_path.exists().then(|| Prelude::parse(&fs::read_to_string(&prelude_path).unwrap()).unwrap());
        for path in loom_files(&folder) {
            let options = Options {
                prelude: prelude.as_ref(),
                libraries: &libraries,
                resolver: None,
                source_id: None,
                lints: false,
            };
            if let Ok(result) = compile(&fs::read_to_string(&path).unwrap(), &options) {
                documents.push((path, result.document));
            }
        }
    }
    documents
}

struct Same(HashSet<(usize, usize)>);

impl Same {
    fn values(&mut self, a: &[Value], b: &[Value]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| self.value(a, b))
    }

    fn value(&mut self, a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Double(a), Value::Double(b)) => a.to_bits() == b.to_bits(),
            (Value::List(x), Value::List(y)) => {
                let pair = (Rc::as_ptr(x) as usize, Rc::as_ptr(y) as usize);
                if Rc::ptr_eq(x, y) || self.0.contains(&pair) {
                    return true;
                }
                let equal = self.values(x, y);
                if equal {
                    self.0.insert(pair);
                }
                equal
            }
            (Value::Record(x), Value::Record(y)) => {
                x.len() == y.len() && x.iter().zip(y.iter()).all(|((k, v), (l, w))| k == l && self.value(v, w))
            }
            _ => a == b,
        }
    }
}

fn differ(kept: &Items, built: &Items) -> Option<String> {
    let mut same = Same(HashSet::new());
    let mut stack = vec![(kept.root(), built.root(), String::from("root"))];
    while let Some((a, b, at)) = stack.pop() {
        if kept.node(a) != built.node(b) || kept.is_row(a) != built.is_row(b) {
            return Some(format!("{at}: node {} or {}", kept.node(a), built.node(b)));
        }
        if !same.value(kept.key(a), built.key(b)) {
            return Some(format!("{at}: key {} or {}", print(kept.key(a)), print(built.key(b))));
        }
        if !same.values(kept.values(a), built.values(b)) {
            return Some(format!(
                "{at}: values {} or {}",
                print(&Value::list(kept.values(a).to_vec())),
                print(&Value::list(built.values(b).to_vec()))
            ));
        }
        if !same.values(kept.scope(a), built.scope(b)) {
            return Some(format!(
                "{at}: scope {} or {}",
                print(&Value::list(kept.scope(a).to_vec())),
                print(&Value::list(built.scope(b).to_vec()))
            ));
        }
        if kept.children(a).len() != built.children(b).len() {
            return Some(format!("{at}: {} or {} children", kept.children(a).len(), built.children(b).len()));
        }
        for (n, (&c, &d)) in kept.children(a).iter().zip(built.children(b)).enumerate() {
            stack.push((c, d, format!("{at}/{n}")));
        }
    }
    None
}

struct Seen {
    values: String,
    children: Vec<u64>,
}

fn snapshot(items: &Items) -> HashMap<u64, Seen> {
    let mut seen = HashMap::new();
    let mut stack = vec![items.root()];
    while let Some(item) = stack.pop() {
        let values = print(&Value::list(items.values(item).to_vec()));
        let children = items.children(item).iter().map(|&c| items.id(c)).collect();
        seen.insert(items.id(item), Seen { values, children });
        stack.extend(items.children(item));
    }
    seen
}

fn check_changes(items: &Items, before: &HashMap<u64, Seen>, after: &HashMap<u64, Seen>) -> Result<(), String> {
    let flags: HashMap<u64, u8> = items.changes().map(|(i, f)| (items.id(i), f)).collect();
    for (id, now) in after {
        let f = flags.get(id).copied().unwrap_or(0);
        match before.get(id) {
            None if f & ADDED == 0 => return Err(format!("item {id} is new but not added")),
            None => {}
            Some(old) => {
                if f & ADDED != 0 {
                    return Err(format!("item {id} was there already but is added"));
                }
                if (old.values != now.values) != (f & PROPS != 0) {
                    return Err(format!("item {id}: {} to {}, flags {f}", old.values, now.values));
                }
                if old.children != now.children && f & CHILDREN == 0 {
                    return Err(format!("item {id}'s children changed without a change"));
                }
            }
        }
    }
    for id in flags.keys() {
        if !after.contains_key(id) {
            return Err(format!("item {id} has a change but isn't there"));
        }
    }
    let removed: HashSet<u64> = items.removed().iter().copied().collect();
    for id in before.keys() {
        if !after.contains_key(id) && !removed.contains(id) {
            return Err(format!("item {id} went without being removed"));
        }
    }
    if let Some(id) = removed.iter().find(|id| after.contains_key(id)) {
        return Err(format!("item {id} is removed but still there"));
    }
    Ok(())
}

fn tappable(view: &View) -> Vec<(u32, u32, Vec<Value>)> {
    let (items, document) = (view.items(), view.document());
    let mut found = Vec::new();
    let mut stack = vec![items.root()];
    while let Some(item) = stack.pop() {
        if !items.is_row(item) {
            for p in &document.nodes[items.node(item) as usize].props {
                if let PropValue::Action(a) = p.value {
                    found.push((a as u32, item, items.scope(item).to_vec()));
                }
            }
        }
        stack.extend(items.children(item));
    }
    found
}

fn play(view: &mut View, random: &mut Random, now: &mut f64, calls: &mut Vec<u64>) -> String {
    let document = view.document();
    let slots = document.state.len();
    let handlers: Vec<(String, usize)> = document.handlers.iter().map(|h| (h.name.to_string(), h.parameters)).collect();
    match random.below(8) {
        7 => {
            view.locale();
            "language".to_string()
        }
        6 if !calls.is_empty() => {
            let call = calls.swap_remove(random.below(calls.len()));
            let answer = value(random, 2);
            let text = format!("answer {call} {}", print(&answer));
            view.answer(call, if random.below(4) == 0 { Err(answer) } else { Ok(answer) });
            text
        }
        5 => {
            let subscription = 1 + random.below(4) as u64;
            let next = value(random, 2);
            let text = format!("deliver {subscription} {}", print(&next));
            view.deliver(subscription, next);
            text
        }
        3 if view.drawing().is_some() => {
            let (drawing, layout) = (view.drawing().unwrap(), view.layout().unwrap());
            let scrolls: Vec<(u64, f64, f64)> = drawing
                .entries()
                .iter()
                .filter(|e| drawing.look(e).kind == Kind::Scroll)
                .map(|e| (e.id, layout.extent(e.item).map_or(0.0, |x| x.max), layout.frame(e.item).width))
                .collect();
            if scrolls.is_empty() {
                return "nothing to scroll".into();
            }
            let (id, max, width) = scrolls[random.below(scrolls.len())];
            let pick =
                |random: &mut Random| random.below(max as usize + 41) as f64 - 20.0 + [0.0, 0.5][random.below(2)];
            let at = pick(random);
            let rest = match random.below(3) {
                0 => at,
                1 if width > 0.0 => (pick(random) / width).round() * width,
                _ => pick(random),
            };
            view.scrolled(id, at, rest);
            format!("scrolled {id} {at} {rest}")
        }
        4 => {
            let seconds = [0.001, 0.0166, 0.1, 0.5, 2.0][random.below(5)];
            *now += seconds;
            format!("time {seconds}")
        }
        0 if !handlers.is_empty() => {
            let (name, count) = handlers[random.below(handlers.len())].clone();
            let args: Vec<Value> = (0..count).map(|_| value(random, 2)).collect();
            view.send(&name, &args);
            format!("send {name} {}", print(&Value::list(args)))
        }
        1 => {
            let actions = tappable(view);
            if actions.is_empty() {
                return "nothing to tap".into();
            }
            let (action, item, scope) = actions[random.below(actions.len())].clone();
            let args: Vec<Value> = (0..random.below(3)).map(|_| value(random, 1)).collect();
            view.perform(action, item, &scope, &args);
            format!("perform {action} in {}", print(&Value::list(scope)))
        }
        _ if slots > 0 => {
            let slot = random.below(slots);
            let next = mutate(random, &view.slots()[slot]);
            let text = format!("set {} {}", view.document().state[slot].name, print(&next));
            view.set(slot, next);
            text
        }
        _ => "nothing".into(),
    }
}

#[test]
fn kept_items_equal_items_built_again() {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(1, |n: usize| (n / 2000).max(1));
    let documents = documents();
    assert!(documents.len() > 30, "only {} pages", documents.len());
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut steps = 0;
    for _ in 0..rounds {
        for (path, document) in &documents {
            let mut view = View::new(Arc::new(Logic::prepare(document)), document.clone());
            let mut before = snapshot(view.items());
            let mut log = Vec::new();
            let mut now = 1_750_000_000.0;
            let mut calls = Vec::new();
            for _ in 0..30 {
                log.push(play(&mut view, &mut random, &mut now, &mut calls));
                view.update(now);
                while let Some(event) = view.next_event() {
                    match event {
                        Event::Await { call, .. } => calls.push(call),
                        Event::Cancel { call, .. } => calls.retain(|&c| c != call),
                        _ => {}
                    }
                }
                assert!(view.next() > now && !view.needs_update(), "{}\nafter {}", path.display(), log.join("\n"));
                steps += 1;
                let built = view.build_items();
                let after = snapshot(view.items());
                let failure = match differ(view.items(), &built) {
                    Some(difference) => Some(difference),
                    None => check_changes(view.items(), &before, &after).err(),
                };
                if let Some(failure) = failure {
                    panic!("{}\nafter {}\n{failure}", path.display(), log.join("\n"));
                }
                before = after;
                view.update(now);
                assert!(view.items().changes().next().is_none() && view.items().removed().is_empty());
            }
        }
    }
    assert!(steps > 1000);
}

fn theme(dark: bool) -> Theme {
    let mut theme = Theme { dark, ..Theme::default() };
    for (name, color) in
        [("text", 0xff10_1010), ("accent", 0xff20_80f0), ("separator", 0xffc0_c0c0), ("surface", 0xfff0_f0f0)]
    {
        theme.colors.insert(name.into(), if dark { !color | 0xff00_0000 } else { color });
    }
    let font = |size: f64, weight: u32| NamedFont {
        font: Font { family: "".into(), size, weight, flags: 0 },
        line_height: 0.0,
    };
    theme.fonts.insert("body".into(), font(14.0, 400));
    theme.fonts.insert("headline".into(), font(16.0, 600));
    theme
}

struct Measurer;

impl Host for Measurer {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, _: &[Value]) -> Value {
        Value::Null
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, text: &Text, max_width: f64) -> TextSize {
        let size = text.runs.first().map_or(16.0, |r| r.font.size);
        let length: usize = text.runs.iter().map(|r| r.text.chars().count()).sum();
        let natural = length as f64 * size / 2.0;
        let width = natural.min(max_width.max(size / 2.0));
        let mut lines = (natural / width.max(1.0)).ceil().max(1.0) as u32;
        if text.max_lines > 0 {
            lines = lines.min(text.max_lines);
        }
        let height = f64::from(lines) * size * 1.2;
        TextSize { width, height, baseline: size, last_baseline: height - size * 0.2, lines }
    }

    fn measure(&mut self, look: &Look, max_width: f64, _: f64) -> Option<(f64, f64)> {
        match &look.content {
            Content::Image { name, .. } => Some((name.len() as f64 * 4.0, 20.0)),
            Content::Field(_) if max_width.is_finite() => Some((max_width, 32.0)),
            _ => None,
        }
    }
}

fn same_frames(kept: &Drawing, kept_layout: &Layout, made: &Drawing, made_layout: &Layout) -> Result<(), String> {
    for (at, (k, m)) in kept.entries().iter().zip(made.entries()).enumerate() {
        let (a, b) = (kept_layout.exact_frame(k.item), made_layout.exact_frame(m.item));
        let mut shown = made_layout.frame(m.item);
        shown.y -= kept_layout.lifted(k.item);
        if a != b || kept_layout.frame(k.item) != shown {
            return Err(format!("item {at} is at {a:?}, laid out again at {b:?}"));
        }
        let (a, b) = (kept_layout.text_width(k.item), made_layout.text_width(m.item));
        if a != b {
            return Err(format!("item {at}'s text is {a} wide, laid out again {b}"));
        }
        let d = kept_layout.shift(k.item);
        let (a, b) = (
            kept_layout.extent(k.item),
            made_layout.extent(m.item).map(|e| Extent {
                min: e.min - d,
                max: e.max - d,
                ready_from: e.ready_from - d,
                ready_to: e.ready_to - d,
            }),
        );
        if a != b {
            return Err(format!("item {at} scrolls over {a:?}, laid out again {b:?}"));
        }
        let (a, b) = (kept_layout.sticky(k.item), made_layout.sticky(m.item));
        if a != b {
            return Err(format!("item {at} sticks as {a:?}, laid out again {b:?}"));
        }
    }
    Ok(())
}

fn plain(look: &Look) -> Look {
    let mut look = look.clone();
    if let Content::Text(text) = &mut look.content {
        text.layout = 0;
    }
    look
}

fn same_drawing(kept: &Drawing, made: &Drawing) -> Result<(), String> {
    if kept.entries().len() != made.entries().len() {
        return Err(format!("{} items kept, {} made again", kept.entries().len(), made.entries().len()));
    }
    for (at, (k, m)) in kept.entries().iter().zip(made.entries()).enumerate() {
        if (k.parent, k.end) != (m.parent, m.end) {
            return Err(format!("item {at} sits at {:?}, made again at {:?}", (k.parent, k.end), (m.parent, m.end)));
        }
        if plain(kept.look(k)) != plain(made.look(m)) {
            return Err(format!("item {at} looks like\n{:?}\nmade again\n{:?}", kept.look(k), made.look(m)));
        }
    }
    Ok(())
}

#[derive(Default)]
struct Replica {
    frames: HashMap<u64, Rect>,
    looks: HashMap<u64, Look>,
    parents: HashMap<u64, u64>,
    children: HashMap<u64, Vec<u64>>,
    extents: HashMap<u64, Option<Extent>>,
    stickies: HashMap<u64, Option<Sticky>>,
}

impl Replica {
    fn apply(&mut self, drawing: &Drawing, layout: &Layout) -> Result<(), String> {
        let entries = drawing.entries();
        let mut inside: Vec<Vec<u64>> = vec![Vec::new(); entries.len()];
        for e in entries.iter().filter(|e| e.parent != u32::MAX) {
            inside[e.parent as usize].push(e.id);
        }
        for &id in drawing.removed() {
            if !self.looks.contains_key(&id) {
                return Err(format!("{id} removed but never shown"));
            }
            let mut doomed = vec![id];
            while let Some(id) = doomed.pop() {
                self.looks.remove(&id);
                self.frames.remove(&id);
                self.parents.remove(&id);
                self.extents.remove(&id);
                self.stickies.remove(&id);
                doomed.extend(self.children.remove(&id).unwrap_or_default());
            }
        }
        let mut last = None;
        for &(at, what) in drawing.changes() {
            if last.is_some_and(|l| l >= at) {
                return Err(format!("changes out of order at {at}"));
            }
            last = Some(at);
            let entry = &entries[at as usize];
            let look = drawing.look(entry);
            let kids = || inside[at as usize].clone();
            if what & (CHANGE_ADDED | CHANGE_FRAME) != 0 {
                self.frames.insert(entry.id, layout.frame(entry.item));
            }
            if what & (CHANGE_ADDED | CHANGE_CONTENT) != 0 {
                self.extents.insert(entry.id, layout.extent(entry.item));
            }
            if what & (CHANGE_ADDED | CHANGE_STYLE) != 0 {
                self.stickies.insert(entry.id, layout.sticky(entry.item));
            }
            if what == CHANGE_ADDED {
                if self.looks.insert(entry.id, look.clone()).is_some() {
                    return Err(format!("{} added twice", entry.id));
                }
                self.children.insert(entry.id, kids());
                continue;
            }
            let Some(old) = self.looks.get_mut(&entry.id) else { return Err(format!("{} changed unseen", entry.id)) };
            if what & CHANGE_STYLE != 0 {
                old.style = look.style.clone();
            }
            if what & CHANGE_CONTENT != 0 {
                old.content = look.content.clone();
                old.flags = look.flags;
                old.name = look.name.clone();
            }
            if what & CHANGE_CHILDREN != 0 {
                self.children.insert(entry.id, kids());
            }
        }
        if self.looks.len() != entries.len() {
            return Err(format!("the app holds {} items, the page has {}", self.looks.len(), entries.len()));
        }
        for (at, e) in entries.iter().enumerate() {
            let parent = if e.parent == u32::MAX { u64::MAX } else { entries[e.parent as usize].id };
            self.parents.insert(e.id, parent);
            match self.looks.get(&e.id) {
                Some(look) if look == drawing.look(e) => {}
                Some(look) => {
                    return Err(format!("the app has item {at} as\n{look:?}\nthe page\n{:?}", drawing.look(e)));
                }
                None => return Err(format!("the app lacks item {at}")),
            }
            if self.children.get(&e.id) != Some(&inside[at]) {
                return Err(format!("the app has other children in item {at}"));
            }
            if self.extents.get(&e.id) != Some(&layout.extent(e.item)) {
                return Err(format!(
                    "the app has item {at} over {:?}, the page {:?}",
                    self.extents.get(&e.id),
                    layout.extent(e.item)
                ));
            }
            if self.stickies.get(&e.id) != Some(&layout.sticky(e.item)) {
                return Err(format!(
                    "the app has item {at} sticking as {:?}, the page {:?}",
                    self.stickies.get(&e.id),
                    layout.sticky(e.item)
                ));
            }
            if self.frames.get(&e.id) != Some(&layout.frame(e.item)) {
                return Err(format!(
                    "the app has item {at} at {:?}, the page at {:?}",
                    self.frames.get(&e.id),
                    layout.frame(e.item)
                ));
            }
        }
        Ok(())
    }
}

#[test]
fn kept_drawings_equal_drawings_made_again() {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(1, |n: usize| (n / 2000).max(1));
    let documents = documents();
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    let mut drawn = 0;
    for _ in 0..rounds {
        for (path, document) in &documents {
            let mut view = View::with_host(Arc::new(Logic::prepare(document)), document.clone(), Box::new(Measurer));
            view.set_theme(theme(false));
            let mut size = (400.0, 800.0, 1.5);
            view.resize(size.0, size.1, size.2);
            let mut replica = Replica::default();
            let mut log = Vec::new();
            let mut now = 1_750_000_000.0;
            let mut calls = Vec::new();
            for step in 0..30 {
                if step % 11 == 10 {
                    view.set_theme(theme(step % 2 == 0));
                    log.push("theme".to_string());
                } else if step % 7 == 3 {
                    let scales = [1.0, 1.25, 1.5, 2.0];
                    size = (
                        100.0 + random.below(600) as f64 * 0.5,
                        if random.below(4) == 0 { f64::INFINITY } else { 100.0 + random.below(900) as f64 },
                        scales[random.below(4)],
                    );
                    view.resize(size.0, size.1, size.2);
                    log.push(format!("resize {size:?}"));
                } else {
                    log.push(play(&mut view, &mut random, &mut now, &mut calls));
                }
                view.update(now);
                while let Some(event) = view.next_event() {
                    match event {
                        Event::Await { call, .. } => calls.push(call),
                        Event::Cancel { call, .. } => calls.retain(|&c| c != call),
                        _ => {}
                    }
                }
                let built = view.build_items();
                let mut made = Drawing::new();
                let mut made_layout = Layout::new();
                made_layout.resize(size.0, size.1, size.2);
                made.prepare(view.document(), &built, view.theme().unwrap(), true);
                made_layout.update(
                    &mut Env { document: view.document(), items: &built, drawing: &made, host: &mut Measurer },
                    true,
                );
                made.finish(&built, Some(&made_layout));
                let kept = view.drawing().unwrap();
                let kept_layout = view.layout().unwrap();
                drawn += kept.entries().len();
                if let Err(failure) = same_drawing(kept, &made)
                    .and_then(|_| same_frames(kept, kept_layout, &made, &made_layout))
                    .and_then(|_| replica.apply(kept, kept_layout))
                {
                    panic!("{}\nafter {}\n{failure}", path.display(), log.join("\n"));
                }
            }
        }
    }
    assert!(drawn > 10_000, "only {drawn} items drawn");
}
