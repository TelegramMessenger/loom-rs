use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::dump::value as print;
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile};
use loom_page::drawing::{
    CHANGE_ADDED, CHANGE_CHILDREN, CHANGE_CONTENT, CHANGE_FRAME, CHANGE_STYLE, Content, Drawing, Entry, Kind, Look,
    Text,
};
use loom_page::host::{Format, Host};
use loom_page::items::{ADDED, CHILDREN, Items, PROPS};
use loom_page::keys::Key;
use loom_page::layout::{Env, Extent, Layout, Rect, Sticky, TextSize};
use loom_page::look::{Font, NamedFont, Theme};
use loom_page::pointer::{DOWN, LEFT, MOUSE, MOVE, Pointer, UP};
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
        [
            "interpreter/pages",
            "runtime/pages",
            "benchmarks",
            "layout/pages",
            "drawing/pages",
            "drawing/edges",
            "drawing/fuzz",
        ]
        .map(|f| root().join(f)),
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
                pixels: false,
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

const PRESSED: [&str; 12] =
    ["tab", "tab", "tab", "down", "down", "up", "right", "left", "home", "end", "pageUp", "pageDown"];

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

fn staying(drawing: &Drawing) -> Vec<Entry> {
    let entries = drawing.entries();
    let mut before = vec![0u32; entries.len() + 1];
    for (k, e) in entries.iter().enumerate() {
        before[k + 1] = before[k] + u32::from(!drawing.leaving(e));
    }
    entries
        .iter()
        .filter(|e| !drawing.leaving(e))
        .map(|e| Entry {
            parent: if e.parent == u32::MAX { u32::MAX } else { before[e.parent as usize] },
            end: before[e.end as usize],
            ..*e
        })
        .collect()
}

fn settled_by_history(items: &Items, document: &Document) -> HashSet<u32> {
    let mut out = HashSet::new();
    let mut stack = vec![items.root()];
    while let Some(at) = stack.pop() {
        stack.extend(items.children(at));
        if items.lazy(at).is_none() {
            continue;
        }
        let mut top = items.parent(at);
        while top != u32::MAX && !document.nodes[items.node(top) as usize].kind.is_scroll() {
            top = items.parent(top);
        }
        let mut inside = vec![if top == u32::MAX { items.root() } else { top }];
        while let Some(i) = inside.pop() {
            if out.insert(i) {
                inside.extend(items.children(i));
            }
        }
    }
    out
}

fn same_frames(
    kept: &Drawing,
    kept_layout: &Layout,
    made: &Drawing,
    made_layout: &Layout,
    history: &HashSet<u32>,
) -> Result<(), String> {
    for (at, (k, m)) in staying(kept).iter().zip(made.entries()).enumerate() {
        if history.contains(&k.item) {
            continue;
        }
        let (a, b) = (kept_layout.exact_frame(k.item), made_layout.exact_frame(m.item));
        let mut shown = made_layout.frame(m.item);
        shown.y -= kept_layout.lifted(k.item);
        let seen = kept_layout.frame(k.item);
        let near = |x: f64, y: f64| (x - y).abs() < 1e-9;
        if a != b
            || seen.x != shown.x
            || !near(seen.y, shown.y)
            || seen.width != shown.width
            || seen.height != shown.height
        {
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
    let staying = staying(kept);
    if staying.len() != made.entries().len() {
        return Err(format!("{} items kept, {} made again", staying.len(), made.entries().len()));
    }
    for (at, (k, m)) in staying.iter().zip(made.entries()).enumerate() {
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
    let mut focused = 0;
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
                } else if step % 5 == 2 {
                    let name = PRESSED[random.below(PRESSED.len())];
                    let key = Key { name, modifiers: 0, field: 0, down: true, repeats: random.below(2) == 0 };
                    log.push(format!("{name} {:?}", view.key(&key)));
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
                made.rescale(size.2);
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
                if let Some(spot) = view.focused() {
                    focused += 1;
                    let at = kept.entries().iter().filter(|e| !kept.leaving(e)).position(|e| e.id == spot.id).unwrap();
                    made.focus(made.entries().get(at).map(|e| (e.item, e.id)));
                }
                if let Err(failure) = same_drawing(kept, &made)
                    .and_then(|_| {
                        let history = settled_by_history(view.items(), view.document());
                        same_frames(kept, kept_layout, &made, &made_layout, &history)
                    })
                    .and_then(|_| replica.apply(kept, kept_layout))
                {
                    panic!("{}\nafter {}\n{failure}", path.display(), log.join("\n"));
                }
            }
        }
    }
    assert!(drawn > 10_000, "only {drawn} items drawn");
    assert!(focused > 100, "only {focused} drawings with focus");
}

const LONG_PAGES: [&str; 4] = [
    r#"import scroll
title "Chats"
state chats = []
state gap = 0
on jump(n) { scroll.to("list", n, "top") }
ScrollView {
    List(spacing: gap) {
        for c in chats key c.id {
            if c.head { Text("head \(c.id)").frame(height: 24).sticky(true) } else { Text("row \(c.id) \(c.text)") }
        }
    }.id("list")
}
"#,
    r#"import scroll
title "Grid"
state chats = []
state gap = 0
on jump(n) { scroll.to("list", n, "center") }
ScrollView {
    LazyGrid(columns: 3, spacing: gap) {
        for c in chats key c.id { Text("\(c.id)").frame(height: 40 + c.id % 3 * 10) }
    }.id("list")
}
"#,
    r#"import scroll
title "Chat"
state chats = []
state gap = 2
on jump(n) { scroll.to("list", n) }
ScrollView(anchor: .bottom) {
    List(spacing: gap) {
        for c in chats key c.id { Text("\(c.text) \(c.id)") }
    }.id("list")
}
"#,
    r#"import scroll
title "Mixed"
state chats = []
state gap = 4
on jump(n) { scroll.to("list", n, "bottom") }
ScrollView {
    VStack(spacing: 0) {
        Text("above the list").frame(height: 120)
        List(spacing: gap) {
            for c in chats key c.id {
                if c.head { Text("head \(c.id)").frame(height: 30).sticky(true) } else { Text("row \(c.text)").frame(height: 20 + c.id % 5 * 9) }
            }
        }.id("list")
        Text("below the list").frame(height: 300)
    }
}
"#,
];

type Shared = Rc<std::cell::RefCell<HashMap<u64, Vec<i64>>>>;

type Revised = Rc<std::cell::RefCell<HashMap<i64, i64>>>;

struct LongHost {
    data: Shared,
    revised: Revised,
}

fn long_row(id: i64) -> Value {
    revised_row(id, 0)
}

fn revised_row(id: i64, revision: i64) -> Value {
    let text = ["a", "longer text that wraps", "x y z", "message"][(id + revision).rem_euclid(4) as usize];
    let pairs =
        [("id", Value::Int(id)), ("head", Value::Bool(id % 23 == 0 || revision < 0)), ("text", Value::string(text))];
    Value::Record(Record::from_pairs(pairs.into_iter().map(|(k, v)| (Rc::from(k), v))))
}

impl Host for LongHost {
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

    fn read_rows(&mut self, list: u64, first: u64, count: u64) -> Vec<Value> {
        let data = self.data.borrow();
        let Some(rows) = data.get(&list) else { return Vec::new() };
        let revised = self.revised.borrow();
        let row = |&id: &i64| revised_row(id, revised.get(&id).copied().unwrap_or(0));
        rows.iter().skip(first as usize).take(count as usize).map(row).collect()
    }

    fn measure_text(&mut self, text: &Text, max_width: f64) -> TextSize {
        Measurer.measure_text(text, max_width)
    }

    fn measure(&mut self, look: &Look, max_width: f64, height: f64) -> Option<(f64, f64)> {
        Measurer.measure(look, max_width, height)
    }
}

fn long_value(id: u64, len: usize, version: u64) -> Value {
    Value::LongList(Rc::new(loom_page::LongList { id, len: len as u64, version }))
}

fn the_scroll(view: &View) -> Option<(u32, u64)> {
    let layout = view.layout()?;
    view.drawing()?.entries().iter().find(|e| layout.extent(e.item).is_some()).map(|e| (e.item, e.id))
}

fn on_screen(view: &View, scroll: u32) -> Vec<(i64, f64, f64)> {
    let (items, layout) = (view.items(), view.layout().unwrap());
    let drawing = view.drawing().unwrap();
    let entries = drawing.entries();
    let at = layout.offset(scroll).unwrap_or(0.0) - layout.shift(scroll);
    let mut found = Vec::new();
    for (k, e) in entries.iter().enumerate() {
        let mut row = e.item;
        while row != u32::MAX && !items.is_row(row) {
            row = items.parent(row);
        }
        if row == u32::MAX {
            continue;
        }
        let Value::Int(id) = items.key(row) else { continue };
        if found.iter().any(|f: &(i64, f64, f64)| f.0 == *id) {
            continue;
        }
        let mut y = 0.0;
        let mut p = k as u32;
        while p != u32::MAX && entries[p as usize].item != scroll {
            y += layout.frame(entries[p as usize].item).y;
            p = entries[p as usize].parent;
        }
        found.push((*id, y - at, layout.frame(e.item).height));
    }
    found
}

fn state_rows(rows: &[i64]) -> Value {
    Value::list(rows.iter().map(|&id| long_row(id)).collect())
}

fn held_rows(view: &View, list: u64) -> Vec<u64> {
    let mut held = Vec::new();
    let mut from = 0;
    while let Some((first, count)) = view.rows_held(list, from) {
        assert!(first >= from && count > 0, "rows {first} and {count} asked from {from}");
        held.extend(first..first + count);
        from = first + count;
    }
    held
}

fn built_rows(view: &View, list: u64) -> Vec<u64> {
    let items = view.items();
    let mut built = Vec::new();
    let mut stack = vec![items.root()];
    while let Some(at) = stack.pop() {
        stack.extend(items.children(at));
        if items.lazy(at).is_some_and(|l| l.id == list) {
            built.extend(items.children(at).iter().map(|&r| items.row_index(r)));
        }
    }
    built.sort_unstable();
    built.dedup();
    built
}

fn moved_by(changes: &[(u64, u64, u64)], mut index: u64) -> Option<u64> {
    for &(first, removed, added) in changes {
        if index >= first + removed {
            index = index - removed + added;
        } else if index >= first {
            return None;
        }
    }
    Some(index)
}

fn check_held(view: &View, data: &Shared, revised: &Revised, list: u64, exact: bool) -> Result<(), String> {
    let items = view.items();
    let data = data.borrow();
    let revised = revised.borrow();
    let mut stack = vec![items.root()];
    while let Some(at) = stack.pop() {
        stack.extend(items.children(at));
        if items.lazy(at).is_none_or(|l| l.id != list) {
            continue;
        }
        for &row in items.children(at) {
            let index = items.row_index(row);
            let id = data[&list][index as usize];
            let scope = items.scope(row);
            let shown = &scope[scope.len() - 2];
            let wanted = revised_row(id, revised.get(&id).copied().unwrap_or(0));
            if *shown != wanted {
                return Err(format!("row {index} shows {shown:?}, the app's is {wanted:?}"));
            }
        }
    }
    let built = built_rows(view, list);
    let held = held_rows(view, list);
    if exact && held != built || built.iter().any(|b| held.binary_search(b).is_err()) {
        return Err(format!("rows {built:?} are built and {held:?} held"));
    }
    Ok(())
}

fn check_rows(view: &View, data: &Shared, current: u64) -> Result<(), String> {
    let items = view.items();
    let mut stack = vec![items.root()];
    while let Some(at) = stack.pop() {
        stack.extend(items.children(at));
        let Some(list) = items.lazy(at) else { continue };
        let data = data.borrow();
        let id = if list.id >= 1 << 63 { current } else { list.id };
        let rows = data.get(&id).ok_or("a list the app doesn't have")?;
        if list.len != rows.len() as u64 {
            return Err(format!("the list is {} long, the app's {}", list.len, rows.len()));
        }
        let header = items.header(at);
        let mut last = None;
        for &row in items.children(at) {
            let index = items.row_index(row);
            if last.is_some_and(|l| l >= index) || index >= list.len {
                return Err(format!("row {index} after {last:?} in a list of {}", list.len));
            }
            if Some(index) != header && last.is_some_and(|l| Some(l) != header && l + 1 != index) {
                return Err(format!("rows {last:?} and {index} are built with a gap"));
            }
            last = Some(index);
            if *items.key(row) != Value::Int(rows[index as usize]) {
                return Err(format!("row {index} is {:?}, the app's is {}", items.key(row), rows[index as usize]));
            }
        }
    }
    Ok(())
}

#[test]
fn long_lists_follow_the_app() {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(4, |n: usize| (n / 1000).max(4));
    let libraries = Libraries::standard();
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut touch = Random(0x2545_F491_4F6C_DD1D);
    let mut checked = 0;
    let mut held = 0;
    let mut touched = 0;
    for round in 0..rounds {
        for (p, source) in LONG_PAGES.iter().enumerate() {
            let options = Options {
                prelude: None,
                libraries: &libraries,
                resolver: None,
                source_id: None,
                lints: false,
                pixels: false,
            };
            let document = compile(source, &options).unwrap().document;
            let data: Shared = Rc::default();
            let revised: Revised = Rc::default();
            let host = LongHost { data: Rc::clone(&data), revised: Rc::clone(&revised) };
            let exact = !source.contains(".sticky(");
            let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(host));
            view.set_theme(theme(false));
            let mut size = (400.0, 700.0, 1.0);
            view.resize(size.0, size.1, size.2);
            let slot = view.slot("chats").unwrap();
            let mut list = 1 + round as u64 * 10;
            let owned = round % 2 == 1;
            let give = |view: &mut View, data: &Shared, list: u64| {
                let value = if owned {
                    state_rows(&data.borrow()[&list])
                } else {
                    long_value(list, data.borrow()[&list].len(), 0)
                };
                view.set(slot, value);
            };
            let mut next = 0i64;
            let len = [0, 1, 40, 3000, 20000][random.below(5)];
            data.borrow_mut().insert(
                list,
                (0..len)
                    .map(|_| {
                        next += 1;
                        next
                    })
                    .collect(),
            );
            give(&mut view, &data, list);
            let mut now = 1_750_000_000.0;
            let mut log = vec![format!("page {p}, {len} rows{}", if owned { " in state" } else { "" })];
            let mut replica = Replica::default();
            for step in 0..60 {
                let mut still = None;
                let scroll = the_scroll(&view);
                let len = data.borrow()[&list].len();
                match random.below(10) {
                    0..=2 if len > 0 || random.below(2) == 0 => {
                        let mut changes = Vec::new();
                        let mut rows = data.borrow_mut().remove(&list).unwrap();
                        let mut placed = Vec::new();
                        if let Some((s, _)) = scroll {
                            let e = view.layout().unwrap().extent(s).unwrap();
                            let layout = view.layout().unwrap();
                            let at = layout.offset(s).unwrap() - layout.shift(s);
                            if p != 1 && at > e.min + 1.0 && at < e.max - 1.0 {
                                let mut rows = on_screen(&view, s);
                                rows.sort_by(|a, b| a.1.total_cmp(&b.1));
                                still = rows
                                    .into_iter()
                                    .find(|r| r.1 + r.2 > 0.5)
                                    .filter(|r| r.1 <= 0.5 && r.0 % 23 != 0)
                                    .map(|r| (r.0, r.1));
                            }
                        }
                        for _ in 0..1 + random.below(3) {
                            let n = rows.len();
                            let first = random.below(n + 1);
                            match random.below(3) {
                                0 => {
                                    let most = if random.below(4) == 0 { 300 } else { 3 };
                                    let count = 1 + random.below(most);
                                    rows.splice(
                                        first..first,
                                        (0..count).map(|_| {
                                            next += 1;
                                            next
                                        }),
                                    );
                                    placed.extend(rows[first..first + count].iter().copied());
                                    changes.push((first as u64, 0, count as u64));
                                }
                                1 if n > 0 => {
                                    let first = first.min(n - 1);
                                    let count = (1 + random.below(4)).min(n - first);
                                    rows.drain(first..first + count);
                                    changes.push((first as u64, count as u64, 0));
                                }
                                _ if n > 1 => {
                                    let from = first.min(n - 1);
                                    let id = rows.remove(from);
                                    let to = random.below(n);
                                    rows.insert(to, id);
                                    placed.push(id);
                                    changes.push((from as u64, 1, 0));
                                    changes.push((to as u64, 0, 1));
                                }
                                _ => {}
                            }
                        }
                        if let Some((id, _)) = still
                            && (!rows.contains(&id) || placed.contains(&id))
                        {
                            still = None;
                        }
                        data.borrow_mut().insert(list, rows);
                        log.push(format!("rows {changes:?}"));
                        if owned {
                            give(&mut view, &data, list);
                        } else {
                            let built = built_rows(&view, list);
                            view.rows_changed(list, &changes).map_err(|e| format!("{e}\n{}", log.join("\n"))).unwrap();
                            let moved: Vec<u64> = built.into_iter().filter_map(|i| moved_by(&changes, i)).collect();
                            let held = held_rows(&view, list);
                            assert_eq!(held, moved, "held rows after {changes:?}\n{}", log.join("\n"));
                        }
                    }
                    3..=5 => {
                        if let Some((s, id)) = scroll {
                            let e = view.layout().unwrap().extent(s).unwrap();
                            let rest = e.min + (e.max - e.min) * random.below(1001) as f64 / 1000.0;
                            let at = if random.below(3) == 0 { rest - 300.0 } else { rest };
                            log.push(format!("scrolled {at} {rest}"));
                            view.scrolled(id, at, rest);
                        }
                    }
                    6 => {
                        let n = random.below(len + 2);
                        log.push(format!("jump {n}"));
                        view.send("jump", &[Value::Int(n as i64)]);
                    }
                    7 => {
                        size.0 = 200.0 + random.below(400) as f64;
                        size.2 = [1.0, 1.25, 2.0][random.below(3)];
                        log.push(format!("resize {size:?}"));
                        view.resize(size.0, size.1, size.2);
                    }
                    8 => {
                        let gap = Value::Int(random.below(3) as i64 * 3);
                        log.push(format!("gap {gap:?}"));
                        let g = view.slot("gap").unwrap();
                        view.set(g, gap);
                    }
                    _ if random.below(4) == 0 => {
                        list += 1;
                        let len = [0, 5, 500, 5000][random.below(4)];
                        data.borrow_mut().insert(
                            list,
                            (0..len)
                                .map(|_| {
                                    next += 1;
                                    next
                                })
                                .collect(),
                        );
                        log.push(format!("list {list} of {len}"));
                        give(&mut view, &data, list);
                    }
                    _ if !owned && len > 0 => {
                        let built = built_rows(&view, list);
                        for _ in 0..1 + touch.below(4) {
                            let near = !built.is_empty() && touch.below(3) > 0;
                            let index = if near { built[touch.below(built.len())] } else { touch.below(len) as u64 };
                            let id = data.borrow()[&list][index as usize];
                            *revised.borrow_mut().entry(id).or_default() += 1;
                            let told = view.rows_held(list, index).is_some_and(|(first, _)| first == index);
                            log.push(format!("touched {index}{}", if told { ", held" } else { "" }));
                            if told {
                                view.rows_changed(list, &[(index, 1, 1)]).unwrap();
                                assert!(view.rows_held(list, index).is_none_or(|(first, _)| first > index));
                                touched += 1;
                            }
                        }
                    }
                    _ => {}
                }
                now += 0.25;
                view.update(now);
                let mut failure = replica.apply(view.drawing().unwrap(), view.layout().unwrap());
                while let Some(event) = view.next_event() {
                    if let Event::Scroll { id, to, .. } = event {
                        log.push(format!("app scrolls to {to}"));
                        view.scrolled(id, to, to);
                    }
                }
                if failure.is_ok() && view.needs_update() {
                    now += 0.25;
                    view.update(now);
                    failure = replica.apply(view.drawing().unwrap(), view.layout().unwrap());
                    while view.next_event().is_some() {}
                }
                let failure =
                    failure.and_then(|_| if owned { Ok(()) } else { check_held(&view, &data, &revised, list, exact) });
                let failure = failure.and_then(|_| check_rows(&view, &data, list)).and_then(|_| {
                    let Some((s, _)) = the_scroll(&view) else { return Ok(()) };
                    let layout = view.layout().unwrap();
                    let e = layout.extent(s).unwrap();
                    let rest = layout.target(s).unwrap();
                    let viewport = layout.frame(s).height;
                    let length = layout.length(s).unwrap_or(0.0);
                    let (from, to) = (rest.max(e.min), (rest + viewport).min(e.min + length));
                    if e.ready_from > from + 0.5 || e.ready_to < to - 0.5 {
                        let items = view.items();
                        let built: Vec<u64> = (0..items.len() as u32)
                            .filter(|&i| items.lazy(i).is_some())
                            .flat_map(|i| items.children(i).iter().map(|&r| items.row_index(r)).collect::<Vec<_>>())
                            .collect();
                        return Err(format!(
                            "ready {}..{} but the screen is {from}..{to}; rows {built:?}",
                            e.ready_from, e.ready_to
                        ));
                    }
                    let Some((id, y)) = still else { return Ok(()) };
                    let at = layout.offset(s).unwrap() - layout.shift(s);
                    if at >= e.max - 0.5 || at <= e.min + 0.5 {
                        return Ok(());
                    }
                    held += 1;
                    let now = on_screen(&view, s).into_iter().find(|r| r.0 == id);
                    match now {
                        Some((_, after, _)) if (after - y).abs() > 1.0 / size.2 + 1e-9 => Err(format!(
                            "row {id} was at {y} on screen, now at {after}; at {rest} extent {e:?} shift {}",
                            layout.shift(s)
                        )),
                        _ => Ok(()),
                    }
                });
                if let Err(failure) = failure {
                    panic!("step {step}: {failure}\n{}", log.join("\n"));
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 100 && held > checked / 20 && touched > rounds);
}

const DRAGGED_PAGES: [&str; 3] = [
    r#"import api
title "Chats"
state chats = []
state gap = 0
ScrollView {
    List(spacing: gap) {
        for c in chats key c.id {
            if c.head {
                Text("head \(c.id)").frame(height: 24).sticky(true).id("r\(c.id)")
            } else {
                Text("row \(c.id) \(c.text)").moveDisabled(c.id % 17 == 0).id("r\(c.id)")
            }
        }.onMove {
            emit("moved", from, to)
            let done = await api.confirm("", "")
        }
    }.id("list")
}
"#,
    r#"import api
title "Chat"
state chats = []
state gap = 2
ScrollView(anchor: .bottom) {
    List(spacing: gap) {
        for c in chats key c.id {
            Text("\(c.text) \(c.id)").moveDisabled(c.head).id("r\(c.id)")
        }.onMove {
            emit("moved", from, to)
            let done = await api.confirm("", "")
        }
    }.id("list")
}
"#,
    r#"import api
title "Mixed"
state chats = []
state gap = 4
ScrollView {
    VStack(spacing: 0) {
        Text("above the list").frame(height: 120)
        List(spacing: gap) {
            for c in chats key c.id {
                if c.head {
                    Text("head \(c.id)").frame(height: 30).section(true)
                } else {
                    Text("row \(c.text)").frame(height: 20 + c.id % 5 * 9).id("r\(c.id)")
                }
            }.onMove {
                emit("moved", from, to)
                let done = await api.confirm("", "")
            }
        }.id("list")
        Text("below the list").frame(height: 300)
    }
}
"#,
];

struct Dragged {
    id: i64,
    call: Option<u64>,
    answered: bool,
}

fn fixed(p: usize, id: i64, revision: i64) -> bool {
    let head = id % 23 == 0 || revision < 0;
    head || p == 0 && id % 17 == 0
}

fn the_order(view: &View, list: u64) -> Option<loom_page::items::Order> {
    let items = view.items();
    items.order().filter(|o| items.lazy(o.at).is_some_and(|l| l.id == list || list == u64::MAX))
}

fn built_ids(view: &View, list: u64) -> Vec<i64> {
    let items = view.items();
    let mut ids = Vec::new();
    let mut stack = vec![items.root()];
    while let Some(at) = stack.pop() {
        stack.extend(items.children(at));
        if items.lazy(at).is_some_and(|l| l.id == list) {
            ids.extend(items.children(at).iter().filter_map(|&r| items.key(r).as_int()));
        }
    }
    ids
}

fn check_dragged(view: &View, data: &[i64], p: usize, revised: &HashMap<i64, i64>) -> Result<(), String> {
    let items = view.items();
    let mut stack = vec![items.root()];
    while let Some(at) = stack.pop() {
        stack.extend(items.children(at));
        let Some(list) = items.lazy(at) else { continue };
        if list.len != data.len() as u64 {
            return Err(format!("the list is {} long, the app's {}", list.len, data.len()));
        }
        let order = items.order().filter(|o| o.at == at);
        let listed = |i: u64| order.map_or(i, |o| o.listed(i));
        let mut last = None;
        for &row in items.children(at) {
            let index = items.row_index(row);
            if last.is_some_and(|l| l >= index) || index >= list.len {
                return Err(format!("row {index} after {last:?} in a list of {}", list.len));
            }
            last = Some(index);
            let id = data[listed(index) as usize];
            if *items.key(row) != Value::Int(id) {
                return Err(format!("row {index} is {:?}, the app's is {id} in the order {order:?}", items.key(row)));
            }
            let scope = items.scope(row);
            let wanted = revised_row(id, revised.get(&id).copied().unwrap_or(0));
            if scope[scope.len() - 2] != wanted || scope[scope.len() - 1] != Value::Int(index as i64) {
                return Err(format!("row {index} has {:?}", &scope[scope.len() - 2..]));
            }
        }
        if let Some(o) = order {
            let (lo, hi) = (o.from.min(o.to), o.from.max(o.to));
            let passed = (lo..=hi).filter(|&i| i != o.from).map(|i| data[i as usize]);
            if let Some(id) = passed.into_iter().find(|&id| fixed(p, id, revised.get(&id).copied().unwrap_or(0))) {
                return Err(format!("the order {o:?} passes the fixed row {id}"));
            }
        }
    }
    Ok(())
}

#[test]
fn rows_dragged_in_lists_follow_the_app() {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(4, |n: usize| (n / 1000).max(4));
    let mut libraries = Libraries::standard();
    let api = fs::read_to_string(root().join("runtime/libraries/api.json")).unwrap();
    libraries.declare(Library::from_json(&api).unwrap());
    let mut random = Random(0xD1B5_4A32_D192_ED03);
    let (mut checked, mut dropped, mut taken, mut followed, mut kept, mut stayed) = (0, 0, 0, 0, 0, 0);
    for round in 0..rounds {
        for (p, source) in DRAGGED_PAGES.iter().enumerate() {
            let options = Options {
                prelude: None,
                libraries: &libraries,
                resolver: None,
                source_id: None,
                lints: false,
                pixels: false,
            };
            let document = compile(source, &options).unwrap().document;
            let data: Shared = Rc::default();
            let revised: Revised = Rc::default();
            let host = LongHost { data: Rc::clone(&data), revised: Rc::clone(&revised) };
            let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(host));
            view.set_theme(theme(false));
            let mut size = (400.0, 700.0, 1.0);
            view.resize(size.0, size.1, size.2);
            let slot = view.slot("chats").unwrap();
            let list = 1 + round as u64;
            let owned = round % 2 == 1;
            let give = |view: &mut View, data: &Shared| {
                let value = if owned {
                    let revised = revised.borrow();
                    let data = data.borrow();
                    let rows = data[&list].iter().map(|&id| revised_row(id, revised.get(&id).copied().unwrap_or(0)));
                    Value::list(rows.collect())
                } else {
                    long_value(list, data.borrow()[&list].len(), 0)
                };
                view.set(slot, value);
            };
            let len = [2, 40, 600, 20000][random.below(4)];
            let mut next = len as i64;
            data.borrow_mut().insert(list, (1..=len as i64).collect());
            give(&mut view, &data);
            let mut now = 1_750_000_000.0;
            let mut log = vec![format!("page {p}, {len} rows{}", if owned { " in state" } else { "" })];
            let mut dragged: Option<Dragged> = None;
            for step in 0..80 {
                let len = data.borrow()[&list].len();
                let mut changes: Vec<(u64, u64, u64)> = Vec::new();
                let mut still = None;
                let above = the_order(&view, list).filter(|o| o.to > 0).map(|o| {
                    let rows = &data.borrow()[&list];
                    (rows[o.listed(o.to - 1) as usize], rows[o.from as usize], o.from, o.listed(o.to - 1))
                });
                match random.below(13) {
                    0..=3 if dragged.is_none() && !built_rows(&view, list).is_empty() => {
                        let built = built_ids(&view, list);
                        let top = the_scroll(&view).and_then(|(s, _)| {
                            let mut rows = on_screen(&view, s);
                            rows.sort_by(|a, b| a.1.total_cmp(&b.1));
                            rows.into_iter().find(|r| r.1 + r.2 > 0.5).map(|r| r.0)
                        });
                        let id = match top {
                            Some(top) if random.below(3) == 0 => top,
                            _ => built[random.below(built.len())],
                        };
                        if random.below(3) == 0 {
                            let mut rows = data.borrow_mut().remove(&list).unwrap();
                            let first = random.below(rows.len() + 1);
                            let change = if random.below(2) == 0 || rows.len() < 2 {
                                rows.splice(first..first, [next + 1, next + 2]);
                                next += 2;
                                (first as u64, 0, 2)
                            } else {
                                let first = first.min(rows.len() - 1);
                                rows.remove(first);
                                (first as u64, 1, 0)
                            };
                            data.borrow_mut().insert(list, rows);
                            log.push(format!("rows {change:?}, not yet updated"));
                            if owned {
                                give(&mut view, &data);
                            } else {
                                view.rows_changed(list, &[change]).unwrap();
                            }
                        }
                        let len = data.borrow()[&list].len();
                        let Some(shown) = data.borrow()[&list].iter().position(|&r| r == id).map(|i| i as u64) else {
                            assert_eq!(
                                view.move_row(&format!("r{id}"), 0),
                                Err("no item has that id"),
                                "{}",
                                log.join("\n")
                            );
                            continue;
                        };
                        let far = if random.below(4) == 0 { 300 } else { 12 };
                        let to = match random.below(5) {
                            0 => random.below(len + 1) as u64,
                            1 | 2 => shown.saturating_sub(random.below(far) as u64),
                            _ => (shown + random.below(far) as u64).min(len as u64),
                        };
                        still = the_scroll(&view).and_then(|(s, _)| {
                            let layout = view.layout().unwrap();
                            let e = layout.extent(s).unwrap();
                            let at = layout.offset(s).unwrap() - layout.shift(s);
                            let inside = at > e.min + 1.0 && at < e.max - 1.0;
                            let mut rows = on_screen(&view, s);
                            rows.sort_by(|a, b| a.1.total_cmp(&b.1));
                            let mut visible = rows.into_iter().filter(|r| r.1 + r.2 > 0.5);
                            let first = visible.next().filter(|r| inside && r.1 <= 0.5)?;
                            let top = if first.0 == id { visible.next()? } else { first };
                            Some((s, top.0, top.1))
                        });
                        let answer = view.move_row(&format!("r{id}"), to);
                        let rows = data.borrow()[&list].clone();
                        let revision = |id: i64| revised.borrow().get(&id).copied().unwrap_or(0);
                        let (lo, hi) = (shown.min(to) as usize, shown.max(to) as usize);
                        let wanted = if to >= len as u64 {
                            Err("the index is outside the list")
                        } else if fixed(p, id, revision(id)) {
                            Err(if p == 2 && rows[shown as usize] % 23 == 0 {
                                "no item has that id"
                            } else {
                                "its row can't move"
                            })
                        } else if (lo..=hi).any(|i| fixed(p, rows[i], revision(rows[i]))) {
                            Err("a row that can't move is in the way")
                        } else {
                            Ok(())
                        };
                        log.push(format!("drag {id} from {shown} to {to}: {answer:?}"));
                        if p == 2 && fixed(p, id, revision(id)) {
                            assert!(answer.is_err(), "{}", log.join("\n"));
                        } else {
                            assert_eq!(answer, wanted, "{}", log.join("\n"));
                        }
                        if answer.is_ok() && shown != to {
                            let mut said = None;
                            let mut call = None;
                            while let Some(event) = view.next_event() {
                                match event {
                                    Event::Named { name, args } if &*name == "moved" => said = Some(args),
                                    Event::Await { call: c, .. } => call = Some(c),
                                    _ => {}
                                }
                            }
                            let said = said.unwrap_or_default();
                            assert_eq!(said, [Value::Int(shown as i64), Value::Int(to as i64)], "{}", log.join("\n"));
                            dragged = Some(Dragged { id, call, answered: false });
                            dropped += 1;
                        }
                    }
                    4 if dragged.as_ref().is_some_and(|d| d.call.is_some() && !d.answered) => {
                        let d = dragged.as_mut().unwrap();
                        let yes = random.below(2) == 0;
                        log.push(format!("answer {yes}"));
                        assert!(view.answer(d.call.unwrap(), Ok(Value::Bool(yes))));
                        d.answered = true;
                    }
                    5 if dragged.is_some() => {
                        let id = dragged.as_ref().unwrap().id;
                        if let Some(order) = the_order(&view, list)
                            && data.borrow()[&list].get(order.from as usize) == Some(&id)
                        {
                            let mut rows = data.borrow_mut().remove(&list).unwrap();
                            let row = rows.remove(order.from as usize);
                            rows.insert(order.to as usize, row);
                            data.borrow_mut().insert(list, rows);
                            changes = vec![(order.from, 1, 0), (order.to, 0, 1)];
                            log.push(format!("the app moves {id} to {}", order.to));
                            taken += 1;
                        }
                    }
                    6..=7 if len > 0 || random.below(2) == 0 => {
                        let mut rows = data.borrow_mut().remove(&list).unwrap();
                        for _ in 0..1 + random.below(3) {
                            let n = rows.len();
                            let first = random.below(n + 1);
                            match random.below(4) {
                                0 => {
                                    let most = if random.below(4) == 0 { 300 } else { 3 };
                                    let count = 1 + random.below(most);
                                    rows.splice(
                                        first..first,
                                        (0..count).map(|_| {
                                            next += 1;
                                            next
                                        }),
                                    );
                                    changes.push((first as u64, 0, count as u64));
                                }
                                1 if n > 0 => {
                                    let first = first.min(n - 1);
                                    let count = (1 + random.below(4)).min(n - first);
                                    rows.drain(first..first + count);
                                    changes.push((first as u64, count as u64, 0));
                                }
                                2 if n > 0 => {
                                    let first = first.min(n - 1);
                                    let id = rows[first];
                                    let mut revised = revised.borrow_mut();
                                    let r = revised.entry(id).or_default();
                                    *r = if random.below(5) == 0 { -1 } else { r.abs() + 1 };
                                    changes.push((first as u64, 1, 1));
                                }
                                _ if n > 1 => {
                                    let from = first.min(n - 1);
                                    let id = rows.remove(from);
                                    let to = random.below(n);
                                    rows.insert(to, id);
                                    changes.push((from as u64, 1, 0));
                                    changes.push((to as u64, 0, 1));
                                }
                                _ => {}
                            }
                        }
                        data.borrow_mut().insert(list, rows);
                        log.push(format!("rows {changes:?}"));
                        if dragged.is_some() {
                            followed += 1;
                        }
                    }
                    8..=9 => {
                        if let Some((s, id)) = the_scroll(&view) {
                            let e = view.layout().unwrap().extent(s).unwrap();
                            let rest = e.min + (e.max - e.min) * random.below(1001) as f64 / 1000.0;
                            log.push(format!("scrolled {rest}"));
                            view.scrolled(id, rest, rest);
                        }
                    }
                    10 => {
                        size.0 = 200.0 + random.below(400) as f64;
                        size.2 = [1.0, 1.25, 2.0][random.below(3)];
                        log.push(format!("resize {size:?}"));
                        view.resize(size.0, size.1, size.2);
                    }
                    11 => {
                        let gap = Value::Int(random.below(3) as i64 * 3);
                        log.push(format!("gap {gap:?}"));
                        let g = view.slot("gap").unwrap();
                        view.set(g, gap);
                    }
                    _ => {}
                }
                if !changes.is_empty() {
                    if owned {
                        give(&mut view, &data);
                    } else {
                        view.rows_changed(list, &changes).map_err(|e| format!("{e}\n{}", log.join("\n"))).unwrap();
                    }
                }
                let answered = dragged.as_ref().is_some_and(|d| d.answered);
                for _ in 0..2 {
                    now += 0.25;
                    view.update(now);
                    while let Some(event) = view.next_event() {
                        if let Event::Scroll { id, to, .. } = event {
                            view.scrolled(id, to, to);
                        }
                    }
                }
                if let Some((s, id, y)) = still
                    && the_order(&view, list).is_some()
                {
                    let layout = view.layout().unwrap();
                    let e = layout.extent(s).unwrap();
                    let at = layout.offset(s).unwrap() - layout.shift(s);
                    let after = on_screen(&view, s).into_iter().find(|r| r.0 == id).map(|r| r.1);
                    if at < e.max - 0.5 && after.is_some_and(|after| (after - y).abs() > 1.0 / size.2 + 1e-9) {
                        panic!("step {step}: row {id} was at {y}, now at {after:?}\n{}", log.join("\n"));
                    }
                    stayed += 1;
                }
                if answered {
                    if let Some(o) = the_order(&view, u64::MAX) {
                        panic!("step {step}: the order {o:?} outlived its handler\n{}", log.join("\n"));
                    }
                    dragged = None;
                }
                if let Some(d) = &dragged
                    && the_order(&view, u64::MAX).is_none()
                    && !d.answered
                {
                    log.push(format!("the drag of {} ended", d.id));
                    if data.borrow()[&list].contains(&d.id) {
                        panic!("step {step}: the drag of {} ended with its row in the list\n{}", d.id, log.join("\n"));
                    }
                    if let Some(call) = d.call {
                        view.answer(call, Ok(Value::Bool(false)));
                        now += 0.25;
                        view.update(now);
                    }
                    dragged = None;
                }
                let rows = data.borrow()[&list].clone();
                let untouched =
                    |i: u64| moved_by(&changes, i).is_some() && !changes.iter().any(|c| c.0 == i && c.1 == 1);
                if let Some((a, id, from, at)) = above
                    && let Some(o) = the_order(&view, list)
                    && untouched(from)
                    && untouched(at)
                    && rows[o.from as usize] == id
                    && let Some(i) = rows.iter().position(|&r| r == a)
                    && !fixed(p, a, revised.borrow().get(&a).copied().unwrap_or(0))
                {
                    let shown = o.shown(i as u64);
                    let wanted = shown + 1;
                    let (lo, hi) = (o.from.min(i as u64 + 1), o.from.max(i as u64));
                    let blocked = (lo..=hi).filter(|&k| k != o.from).any(|k| {
                        fixed(p, rows[k as usize], revised.borrow().get(&rows[k as usize]).copied().unwrap_or(0))
                    });
                    if o.to != wanted && !blocked {
                        panic!("step {step}: the drag of {id} left {a}, in {o:?}\n{}", log.join("\n"));
                    }
                    kept += 1;
                }
                if let Err(failure) = check_dragged(&view, &rows, p, &revised.borrow()) {
                    panic!("step {step}: {failure}\n{}", log.join("\n"));
                }
                checked += 1;
            }
        }
    }
    assert!(
        checked > 100
            && dropped > rounds
            && taken > rounds / 2
            && followed > rounds / 2
            && kept > rounds
            && stayed > rounds
    );
}

const LIFTED: &str = r#"title "Rows"
state chats = []
ScrollView {
    List(spacing: 0) {
        for c in chats key c.id {
            Text(lifted ? "up" : "row").frame(width: 200, height: 40).moveDisabled(c.head)
        }.onMove { emit("moved", from, to) }
    }
}
"#;

struct Lifted {
    view: View,
    now: f64,
    at: (f64, f64),
    data: Shared,
    revised: Revised,
}

impl Lifted {
    fn open(rows: Vec<i64>) -> Lifted {
        let document = compiled(LIFTED);
        let (data, revised) = (Shared::default(), Revised::default());
        let host = LongHost { data: Rc::clone(&data), revised: Rc::clone(&revised) };
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(host));
        view.set_theme(theme(false));
        view.resize(200.0, 400.0, 1.0);
        view.set(view.slot("chats").unwrap(), long_value(1, rows.len(), 0));
        data.borrow_mut().insert(1, rows);
        let mut page = Lifted { view, now: 1.0, at: (100.0, 0.0), data, revised };
        page.update();
        page
    }

    fn update(&mut self) {
        self.now += 0.01;
        for _ in 0..4 {
            self.view.update(self.now);
        }
    }

    fn pointer(&mut self, action: u32) {
        self.now += 0.01;
        let (x, y) = self.at;
        let p = Pointer { action, kind: MOUSE, button: LEFT, clicks: 1, x, y, time: self.now, ..Pointer::default() };
        self.view.pointer(&p);
    }

    fn press(&mut self, id: i64) {
        let (scroll, _) = the_scroll(&self.view).unwrap();
        let rows = on_screen(&self.view, scroll);
        let &(_, y, height) = rows.iter().find(|r| r.0 == id).unwrap();
        self.at.1 = y + height / 2.0;
        self.pointer(DOWN);
    }

    fn drag(&mut self, by: f64) {
        self.at.1 += by;
        self.pointer(MOVE);
    }

    fn lift(&mut self, id: i64) {
        self.press(id);
        self.drag(10.0);
        self.update();
        assert_eq!(self.lifted(), Some(id));
    }

    fn lifted(&self) -> Option<i64> {
        self.view.items().dragged().and_then(|(_, row)| self.view.items().key(row).as_int())
    }

    fn change(&mut self, changes: &[(u64, u64, u64)], rows: &[i64]) {
        self.data.borrow_mut().insert(1, rows.to_vec());
        self.view.rows_changed(1, changes).unwrap();
    }

    fn drop(&mut self) -> Vec<(i64, i64)> {
        self.pointer(UP);
        let mut moved = Vec::new();
        while let Some(event) = self.view.next_event() {
            if let Event::Named { name, args } = event
                && &*name == "moved"
            {
                moved.push((args[0].as_int().unwrap(), args[1].as_int().unwrap()));
            }
        }
        moved
    }
}

#[test]
fn a_slot_reached_at_the_release_shows_when_the_app_answers_at_once() {
    let mut page = Lifted::open((1..=9).collect());
    page.lift(3);
    page.drag(40.0);
    assert_eq!(page.drop(), [(2, 3)]);
    let moved = [1, 2, 4, 3, 5, 6, 7, 8, 9];
    page.change(&[(2, 1, 0), (3, 0, 1)], &moved);
    page.update();
    assert_eq!(built_ids(&page.view, 1), moved);
    page.now += 1.0;
    page.update();
    page.lift(4);
    page.drag(40.0);
    assert_eq!(page.drop(), [(2, 3)]);
}

#[test]
fn a_change_before_the_slot_shows_keeps_the_drop() {
    let mut page = Lifted::open((1..=9).collect());
    page.lift(3);
    page.drag(40.0);
    page.change(&[(7, 1, 0)], &[1, 2, 3, 4, 5, 6, 7, 9]);
    page.update();
    assert_eq!(built_ids(&page.view, 1), [1, 2, 4, 3, 5, 6, 7, 9]);
    assert_eq!(page.drop(), [(2, 3)]);
}

#[test]
fn changes_that_wait_at_a_lift_count_once() {
    for (updated, to) in [(false, 2), (true, 3)] {
        let mut page = Lifted::open((1..=9).collect());
        page.press(3);
        page.change(&[(0, 1, 0)], &[2, 3, 4, 5, 6, 7, 8, 9]);
        page.drag(10.0);
        if updated {
            page.update();
        }
        page.drag(40.0);
        assert_eq!(page.drop(), [(1, to)], "updated {updated}");
    }
}

#[test]
fn a_row_that_changes_under_the_pointer_still_lands() {
    let mut page = Lifted::open((1..=9).collect());
    page.lift(3);
    page.drag(40.0);
    page.update();
    page.revised.borrow_mut().insert(3, 1);
    page.change(&[(2, 1, 1)], &[1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(page.drop(), [(2, 3)]);
}

#[test]
fn a_row_that_changed_since_the_last_update_lifts() {
    let mut page = Lifted::open((1..=9).collect());
    page.revised.borrow_mut().insert(3, 1);
    page.change(&[(2, 1, 1)], &[1, 2, 3, 4, 5, 6, 7, 8, 9]);
    page.press(3);
    page.drag(10.0);
    assert_eq!(page.lifted(), Some(3));
}

#[test]
fn a_row_the_app_moves_while_it_is_held_lands_from_its_new_place() {
    let mut page = Lifted::open((1..=9).collect());
    page.lift(3);
    page.drag(40.0);
    page.update();
    page.change(&[(2, 1, 0), (6, 0, 1)], &[1, 2, 4, 5, 6, 7, 3, 8, 9]);
    assert_eq!(page.drop(), [(6, 3)]);
}

#[test]
fn a_row_fixed_since_the_last_update_isnt_passed() {
    let mut page = Lifted::open((1..=9).collect());
    page.lift(3);
    page.drag(120.0);
    page.update();
    page.revised.borrow_mut().insert(5, -1);
    page.change(&[(4, 1, 1)], &[1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(page.drop(), [(2, 3)]);
}

#[test]
fn a_row_held_while_its_list_jumps_lands_where_it_is_shown() {
    for updated in [false, true] {
        for (fixed, to) in [(None, 502), (Some(300), 299)] {
            let mut rows: Vec<i64> = (0..1000).map(|i| i * 23 + 1).collect();
            if let Some(row) = fixed {
                rows[row] = 23;
            }
            let mut page = Lifted::open(rows);
            page.lift(2 * 23 + 1);
            let (_, id) = the_scroll(&page.view).unwrap();
            page.view.scrolled(id, 20_000.0, 20_000.0);
            if updated {
                page.update();
            }
            assert_eq!(page.drop(), [(2, to)], "updated {updated}, fixed {fixed:?}");
        }
    }
}

fn shown_texts(view: &View) -> Vec<String> {
    let drawing = view.drawing().unwrap();
    let texts = drawing.entries().iter().filter_map(|e| match &drawing.look(e).content {
        Content::Text(text) => Some(text.runs.iter().map(|r| &*r.text).collect::<String>()),
        _ => None,
    });
    texts.collect()
}

#[test]
fn rows_that_read_their_number_follow_it_and_the_others_are_left() {
    let source = "title \"Rows\"\nstate rows = [1, 2, 3]\non add() { rows = [0] + rows }\nHStack {\n    \
                  List { for m, i in rows key m { Text(\"\\(i):\\(m)\") } }\n    \
                  List { for m, i in rows key m { VStack { let n = i * 10\n Text(\"\\(n):\\(m)\") } } }\n    \
                  List { for m in rows key m { Text(\"\\(m)\") } }\n}\n";
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(source, &options).unwrap_or_else(|e| panic!("{e}")).document;
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.set_theme(theme(false));
    view.resize(600.0, 800.0, 1.0);
    view.update(1.0);
    assert_eq!(shown_texts(&view), ["0:1", "1:2", "2:3", "0:1", "10:2", "20:3", "1", "2", "3"]);
    let before = view.work().rows;
    view.send("add", &[]);
    view.update(2.0);
    assert_eq!(shown_texts(&view), ["0:0", "1:1", "2:2", "3:3", "0:0", "10:1", "20:2", "30:3", "0", "1", "2", "3"]);
    assert_eq!(view.work().rows - before, 4 + 4 + 1);
}

fn finish_reading(view: &mut View) {
    while view.next_event().is_some() {}
}

#[test]
fn a_reloaded_page_is_one_opened_with_its_values() {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(1, |n: usize| (n / 4000).max(1));
    let documents = documents();
    let mut random = Random(0x1F3D_5B79_97B5_D3F1);
    let mut kept = 0;
    let mut scrolled = 0;
    for _ in 0..rounds {
        for (at, (path, document)) in documents.iter().enumerate() {
            let open = |document: &Document| {
                View::drawn(Arc::new(Logic::prepare(document)), document.clone(), Box::new(Measurer), theme(false))
            };
            let mut view = open(document);
            let (width, height) = (200.0 + random.below(400) as f64, 300.0 + random.below(600) as f64);
            view.resize(width, height, 1.5);
            let mut log = Vec::new();
            let mut now = 1_750_000_000.0;
            let mut calls = Vec::new();
            view.update(now);
            for step in 0..12 {
                log.push(play(&mut view, &mut random, &mut now, &mut calls));
                view.update(now);
                finish_reading(&mut view);
                if step % 4 != 3 {
                    continue;
                }
                let to = if random.below(2) == 0 { at } else { random.below(documents.len()) };
                let (next_path, next) = &documents[to];
                log.push(format!("reload {}", next_path.display()));
                for _ in 0..6.min(view.slots().len()) {
                    let slot = random.below(view.slots().len());
                    let next = mutate(&mut random, &view.slots()[slot]);
                    log.push(format!("set {} {}", view.document().state[slot].name, print(&next)));
                    view.set(slot, next);
                }
                view.update(now);
                finish_reading(&mut view);
                let last = view.drawing().unwrap().entries().iter().map(|e| e.id).max().unwrap_or(0);
                let before: Vec<(Rc<str>, Value, Value)> = view
                    .document()
                    .state
                    .iter()
                    .zip(view.slots())
                    .map(|(s, v)| (s.name.clone(), s.initial.clone(), v.clone()))
                    .collect();
                view.reload(Arc::new(Logic::prepare(next)), next.clone(), Box::new(Measurer));
                let mut opened = next.clone();
                for (slot, state) in next.state.iter().enumerate() {
                    let value = view.slots()[slot].clone();
                    let was = before.iter().find(|b| b.0 == state.name);
                    if value != state.initial {
                        kept += 1;
                        assert!(
                            was.is_some_and(|b| b.2 == value && b.1 != value),
                            "{}: {}",
                            path.display(),
                            state.name
                        );
                    }
                    opened.state[slot].initial = value;
                }
                let mut fresh = open(&opened);
                fresh.resize(width, height, 1.5);
                now += 0.25;
                view.update(now);
                fresh.update(now);
                let moving = [&view, &fresh].map(|v| v.animations().moving_until());
                assert!(moving[0] <= moving[1], "{}\nafter {}", path.display(), log.join("\n"));
                let (made, made_layout) = (fresh.drawing().unwrap(), fresh.layout().unwrap());
                let (drawing, layout) = (view.drawing().unwrap(), view.layout().unwrap());
                assert!(drawing.entries().iter().all(|e| e.id > last), "an item of the old page came back");
                let history = settled_by_history(view.items(), view.document());
                let was_scrolled = drawing.entries().iter().any(|e| layout.target(e.item).is_some_and(|t| t > 0.5));
                scrolled += usize::from(was_scrolled);
                if let Err(failure) = if was_scrolled || view.focused().is_some() {
                    Ok(())
                } else {
                    same_drawing(drawing, made).and_then(|_| same_frames(drawing, layout, made, made_layout, &history))
                } {
                    panic!("{}\nafter {}\n{failure}", path.display(), log.join("\n"));
                }
                finish_reading(&mut view);
                calls.clear();
            }
        }
    }
    assert!(scrolled > 2, "only {scrolled} pages scrolled");
    assert!(kept > 80, "only {kept} values kept");
}

fn compiled(source: &str) -> Document {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(source, &options).unwrap().document
}

fn visible(view: &View, height: f64) -> Vec<(i64, f64)> {
    let Some((scroll, _)) = the_scroll(view) else { return Vec::new() };
    let rows = on_screen(view, scroll);
    rows.into_iter().filter(|&(_, y, h)| y + h > 0.0 && y < height).map(|(id, y, _)| (id, y)).collect()
}

fn same_rows(a: &[(i64, f64)], b: &[(i64, f64)]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.01)
}

#[test]
fn a_reloaded_list_shows_the_same_rows() {
    let mut random = Random(0x6A09_E667_F3BC_C909);
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(4, |n: usize| (n / 500).max(4));
    for round in 0..rounds {
        for (page, source) in LONG_PAGES.iter().enumerate() {
            let source = if round % 4 < 2 { source.to_string() } else { source.replace(".id(\"list\")", "") };
            let document = compiled(&source);
            let logic = Arc::new(Logic::prepare(&document));
            let data: Shared = Rc::default();
            data.borrow_mut().insert(1, (0..1000).collect());
            let host = || Box::new(LongHost { data: Rc::clone(&data), revised: Rc::default() });
            let mut view = View::drawn(logic.clone(), document.clone(), host(), theme(false));
            view.resize(400.0, 700.0, 1.0);
            let rows = if round % 2 == 0 { long_value(1, 1000, 0) } else { state_rows(&data.borrow()[&1]) };
            let slot = view.slot("chats").unwrap();
            view.set(slot, rows);
            view.update(1.0);
            finish_reading(&mut view);
            for step in 0..6 {
                let (item, id) = the_scroll(&view).unwrap();
                let max = view.layout().unwrap().extent(item).unwrap().max;
                let to = if step == 5 { max } else { random.below(max as usize) as f64 };
                view.scrolled(id, to, to);
                let now = 2.0 + f64::from(step);
                view.update(now);
                while let Some(event) = view.next_event() {
                    if let Event::Scroll { id, to, .. } = event {
                        view.scrolled(id, to, to);
                    }
                }
                view.update(now);
                finish_reading(&mut view);
                let before = visible(&view, 700.0);
                assert!(!before.is_empty());
                view.reload(logic.clone(), document.clone(), host());
                view.update(now + 0.5);
                let after = visible(&view, 700.0);
                assert!(same_rows(&before, &after), "page {page}, {source}\n{before:?}\n{after:?}");
                let (item, id) = the_scroll(&view).unwrap();
                let at = view.layout().unwrap().position(item).unwrap();
                let mut told = None;
                while let Some(event) = view.next_event() {
                    if let Event::Scroll { id: of, to, motion } = event {
                        assert_eq!((of, motion), (id, loom_page::layout::Motion::Jump));
                        told = Some(to);
                    }
                }
                assert!(at < 0.5 || told == Some(at), "the app is told {told:?} and the page is at {at}");
            }
        }
    }
}

const HEADED_PAGE: &str = r#"import scroll
title "Headed"
state chats = []
on jump(id) { scroll.to(id, "top") }
component Named(c) {
    let name = "row \(c.id)"
    Text(name).frame(height: 20 + c.id % 5 * 9)
}
ScrollView {
    List(spacing: 0) {
        for c in chats key c.id {
            ROW
        }
    }
}
"#;

const PLAIN_ROW: &str = r#"if c.head { Text("head \(c.id)").frame(height: 24).id("r\(c.id)").sticky(c.head) }
            else { Text("row \(c.id)").frame(height: 20 + c.id % 5 * 9).id("r\(c.id)").sticky(c.id % 31 == 0) }"#;

const ROWS_BEHIND_A_LET: [&str; 3] = [
    r#"let head = c.head
            let name = "r\(c.id)"
            if head { Text("head \(c.id)").frame(height: 24).id(name).sticky(head) }
            else { Text("row \(c.id)").frame(height: 20 + c.id % 5 * 9).id(name).sticky(c.id % 31 == 0) }"#,
    r#"if c.head { let head = c.head; let name = "r\(c.id)"; Text("head \(c.id)").frame(height: 24).id(name).sticky(head) }
            else { let left = c.id % 31; let name = "r\(c.id)"; Text("row \(c.id)").frame(height: 20 + c.id % 5 * 9).id(name).sticky(left == 0) }"#,
    r#"let name = "r\(c.id)"
            if c.head { let head = c.head; Text("head \(c.id)").frame(height: 24).id(name).sticky(head) }
            else { Named(c).id(name).sticky(c.id % 31 == 0) }"#,
];

#[test]
fn a_list_with_lets_shows_what_it_shows_without() {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(4, |n: usize| (n / 200).max(4));
    let mut random = Random(0xBB67_AE85_84CA_A73B);
    let (mut headers, mut jumps) = (0, 0);
    for round in 0..rounds {
        let behind = ROWS_BEHIND_A_LET[round % ROWS_BEHIND_A_LET.len()];
        let len = [1, 40, 1500, 20_000][random.below(4)];
        let data: Shared = Rc::default();
        data.borrow_mut().insert(1, (0..len).collect());
        let owned = random.below(2) == 0;
        let mut views = [PLAIN_ROW, behind].map(|row| {
            let document = compiled(&HEADED_PAGE.replace("ROW", row));
            let host = LongHost { data: Rc::clone(&data), revised: Rc::default() };
            let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(host));
            view.set_theme(theme(false));
            view.resize(400.0, 700.0, 1.0);
            view
        });
        let mut next = len;
        let mut log = vec![format!("{len} rows{}, {behind}", if owned { " in state" } else { "" })];
        for step in 0..40 {
            let rows = data.borrow()[&1].len();
            let changed = step == 0 || random.below(3) == 0;
            let mut change = (0, 0, 0);
            if step > 0 && changed {
                let first = random.below(rows + 1);
                let removed = random.below(4).min(rows - first);
                let added = random.below(4);
                data.borrow_mut().get_mut(&1).unwrap().splice(first..first + removed, next..next + added as i64);
                next += added as i64;
                change = (first as u64, removed as u64, added as u64);
                log.push(format!("rows {change:?}"));
            }
            let to = (random.below(3) == 0).then(|| random.below(1_000_000) as f64 / 1_000_000.0);
            let jump = (random.below(4) == 0).then(|| format!("r{}", random.below(next as usize + 1)));
            log.push(format!("scroll {to:?}, jump {jump:?}"));
            let shown = views.each_mut().map(|view| {
                let now = 1.0 + f64::from(step);
                if owned && changed {
                    view.set(view.slot("chats").unwrap(), state_rows(&data.borrow()[&1]));
                } else if step == 0 {
                    view.set(view.slot("chats").unwrap(), long_value(1, len as usize, 0));
                } else if changed {
                    view.rows_changed(1, &[change]).unwrap();
                }
                if let (Some(to), Some((item, id))) = (to, the_scroll(view)) {
                    let extent = view.layout().unwrap().extent(item).unwrap();
                    let to = (extent.min + (extent.max - extent.min) * to).round();
                    view.scrolled(id, to, to);
                }
                view.update(now);
                if let Some(id) = &jump {
                    view.send("jump", &[Value::string(id)]);
                }
                let mut scrolls = Vec::new();
                for k in 1..4 {
                    view.update(now + f64::from(k) / 8.0);
                    while let Some(event) = view.next_event() {
                        if let Event::Scroll { id, to, .. } = event {
                            scrolls.push(to);
                            view.scrolled(id, to, to);
                        }
                    }
                }
                (scrolls, header_of(view, 1), visible(view, 700.0))
            });
            jumps += usize::from(jump.is_some() && !shown[0].0.is_empty());
            headers += usize::from(shown[0].1.is_some());
            assert_eq!(shown[1], shown[0], "\n{}", log.join("\n"));
        }
    }
    assert!(headers > rounds, "only {headers} headers");
    assert!(jumps > rounds, "only {jumps} jumps");
}

const KEPT_PAGE: &str = r#"import ui
title "Kept"
state chats = []
state word = ""
state opened = []
on jump() { ui.focus("word") }
VStack {
    HStack { Text("new") }.hidden(true)
    ScrollView(.horizontal) { HStack { for i in range(40) { Text("tab \(i)").frame(width: 50, height: 20) } } }.frame(height: 20)
    TextField("Search", text: $word).id("word")
    ScrollView {
        List {
            for c in chats key c.id { Text("row \(c.id)").frame(height: 30).id("row \(c.id)").onTap { opened.append(c.id) } }
        }
    }.frame(height: 500)
}
"#;

#[test]
fn a_reloaded_page_keeps_its_focus_and_strips() {
    let data: Shared = Rc::default();
    data.borrow_mut().insert(1, (0..1000).collect());
    let host = || Box::new(LongHost { data: Rc::clone(&data), revised: Rc::default() });
    let document = compiled(KEPT_PAGE);
    let edited = compiled(&KEPT_PAGE.replace(".hidden(true)", "").replace("height: 30", "height: 36"));
    let logic = [&document, &edited].map(|d| Arc::new(Logic::prepare(d)));
    let mut view = View::drawn(logic[0].clone(), document, host(), theme(false));
    view.resize(400.0, 700.0, 1.0);
    view.set(view.slot("chats").unwrap(), long_value(1, 1000, 0));
    view.update(1.0);
    let scrolls = |view: &View| -> Vec<(u32, u64)> {
        let layout = view.layout().unwrap();
        let entries = view.drawing().unwrap().entries();
        entries.iter().filter(|e| layout.extent(e.item).is_some()).map(|e| (e.item, e.id)).collect()
    };
    let found = scrolls(&view);
    view.scrolled(found[0].1, 333.0, 333.0);
    view.scrolled(found[1].1, 15_010.0, 15_010.0);
    view.update(2.0);
    let name = |view: &View| view.focused().map(|s| view.drawing().unwrap().look_of(s.item).unwrap().name.to_string());
    let row = |view: &View, name: &str| {
        let drawing = view.drawing().unwrap();
        drawing.entries().iter().find(|e| &*drawing.look(e).name == name).map_or(0, |e| e.id)
    };
    let id = row(&view, "row 505");
    assert_eq!(view.focus(loom_page::view::To::Item(id, loom_page::view::WHOLE)), id);
    view.update(2.5);
    finish_reading(&mut view);

    view.reload(logic[1].clone(), edited.clone(), host());
    view.update(3.0);
    assert_eq!(name(&view).as_deref(), Some("row 505"));
    let found = scrolls(&view);
    let layout = view.layout().unwrap();
    assert_eq!(layout.position(found[0].0), Some(333.0));
    let rows = on_screen(&view, found[1].0);
    let top = rows.iter().find(|r| r.1 + r.2 > 0.0).unwrap();
    assert_eq!((top.0, top.1), (500, -10.0), "the row at the top stays there, whatever the rows above it became");
    let mut told = Vec::new();
    while let Some(event) = view.next_event() {
        told.push(event);
    }
    assert_eq!(told.len(), 2, "two scrolls, and the keyboard stays with the page: {told:?}");
    assert!(view.drawing().unwrap().look_of(view.focused().unwrap().item).is_some_and(|l| l.flags != 0));

    view.send("jump", &[]);
    view.update(4.0);
    finish_reading(&mut view);
    assert_eq!(name(&view).as_deref(), Some("word"));
    view.set(view.slot("word").unwrap(), Value::string("typed"));
    view.reload(logic[0].clone(), compiled(KEPT_PAGE), host());
    view.update(5.0);
    assert_eq!(name(&view).as_deref(), Some("word"));
    let field = row(&view, "word");
    let mut keyboard = None;
    while let Some(event) = view.next_event() {
        if let Event::Focus { id, args } = event {
            keyboard = Some((id, args.len()));
        }
    }
    assert_eq!(keyboard, Some((field, 0)), "the keyboard goes to the new field");
    assert_eq!(view.slots()[view.slot("word").unwrap()], Value::string("typed"));

    let without = compiled(&KEPT_PAGE.replace(".id(\"word\")", ""));
    view.reload(Arc::new(Logic::prepare(&without)), without, host());
    view.update(6.0);
    assert!(view.focused().is_none());
}

#[test]
fn a_stack_shares_its_space_again_when_an_alternative_starts_to_stretch() {
    let fixed = "Rect().frame(width: 30, height: 10)";
    for (alternatives, grows) in [
        (format!("{fixed}.grow(stretches ? 1 : 0)"), true),
        (format!("{fixed}.frame(maxHeight: stretches ? .infinity : nil)"), true),
        (format!("{fixed}\nRect().grow(1).hidden(!stretches)"), false),
        (format!("{fixed}\nif stretches {{ Rect().grow(1) }}"), false),
        (format!("{fixed}\nSpacer().frame(height: stretches ? nil : 5)"), false),
        (format!("{fixed}\nViewThatFits {{ Rect().grow(stretches ? 1 : 0) }}"), false),
    ] {
        let source = format!(
            "state stretches = false\nVStack(spacing: 0) {{\nViewThatFits {{\n{alternatives}\n}}\nRect().grow(1).color(.accent)\n}}"
        );
        let document = compiled(&source);
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(Measurer));
        view.set_theme(theme(false));
        view.resize(200.0, 100.0, 1.0);
        let mut now = 1_750_000_000.0;
        for stretches in [false, true, false, true] {
            view.set(0, Value::Bool(stretches));
            now += 10.0;
            view.update(now);
            let layout = view.layout().unwrap();
            let frames: Vec<Rect> = staying(view.drawing().unwrap()).iter().map(|e| layout.frame(e.item)).collect();
            let height = if stretches { 50.0 } else { 10.0 };
            let last = frames.last().unwrap();
            assert_eq!((last.y, last.height), (height, 100.0 - height), "{alternatives}\n{frames:?}");
            assert_eq!(frames[2].height, if grows { height } else { 10.0 }, "{alternatives}\n{frames:?}");
        }
    }
}

fn settle(view: &mut View, from: f64) {
    for k in 0..4 {
        view.update(from + f64::from(k));
        while let Some(event) = view.next_event() {
            if let Event::Scroll { id, to, .. } = event {
                view.scrolled(id, to, to);
            }
        }
    }
}

fn header_of(view: &View, list: u64) -> Option<u64> {
    let items = view.items();
    let mut stack = vec![items.root()];
    while let Some(at) = stack.pop() {
        stack.extend(items.children(at));
        if items.lazy(at).is_some_and(|l| l.id == list) {
            return items.header(at);
        }
    }
    None
}

#[test]
fn rows_held_reach_back_to_the_sticky_header() {
    let document = compiled(LONG_PAGES[0]);
    let ids: Vec<i64> = (0..3000).map(|i| if i == 1000 { 23 } else { i * 23 + 1 }).collect();
    let data: Shared = Rc::default();
    data.borrow_mut().insert(1, ids.clone());
    let revised: Revised = Rc::default();
    let host = Box::new(LongHost { data: Rc::clone(&data), revised: Rc::clone(&revised) });
    let mut view = View::drawn(Arc::new(Logic::prepare(&document)), document, host, theme(false));
    view.resize(400.0, 700.0, 1.0);
    let slot = view.slot("chats").unwrap();
    view.set(slot, long_value(1, ids.len(), 0));
    settle(&mut view, 1.0);
    let (scroll, id) = the_scroll(&view).unwrap();
    let extent = view.layout().unwrap().extent(scroll).unwrap();
    let middle = extent.min + (extent.max - extent.min) / 2.0;
    view.scrolled(id, middle, middle);
    settle(&mut view, 10.0);
    assert_eq!(header_of(&view, 1), Some(1000));
    let built = built_rows(&view, 1);
    assert!(built.contains(&1000) && built.iter().filter(|&&b| b != 1000).all(|&b| b > 1300), "{built:?}");
    assert_eq!(view.rows_held(1, 500).map(|h| h.0), Some(1000));
    assert_eq!(view.rows_held(1, 1200).map(|h| h.0), Some(1200));
    revised.borrow_mut().insert(ids[1200], -1);
    view.rows_changed(1, &[(1200, 1, 1)]).unwrap();
    settle(&mut view, 20.0);
    assert_eq!(header_of(&view, 1), Some(1200));
    assert_eq!(view.rows_held(1, 500).map(|h| h.0), Some(1200));
}

#[test]
fn rows_held_of_a_list_built_whole_are_all_of_it() {
    let document = compiled(
        r#"title "Whole"
state chats = []
VStack {
    for c in chats key c.id { Text("row \(c.text)") }
}
"#,
    );
    let ids: Vec<i64> = (1..=30).collect();
    let data: Shared = Rc::default();
    data.borrow_mut().insert(4, ids.clone());
    let revised: Revised = Rc::default();
    let host = Box::new(LongHost { data: Rc::clone(&data), revised: Rc::clone(&revised) });
    let mut view = View::drawn(Arc::new(Logic::prepare(&document)), document, host, theme(false));
    view.resize(400.0, 700.0, 1.0);
    assert_eq!(view.rows_held(4, 0), None);
    let slot = view.slot("chats").unwrap();
    view.set(slot, long_value(4, ids.len(), 0));
    settle(&mut view, 1.0);
    assert_eq!(held_rows(&view, 4), (0..30).collect::<Vec<u64>>());
    revised.borrow_mut().insert(ids[5], 1);
    view.rows_changed(4, &[(5, 1, 1)]).unwrap();
    assert_eq!(view.rows_held(4, 0), None);
    settle(&mut view, 10.0);
    assert_eq!(held_rows(&view, 4), (0..30).collect::<Vec<u64>>());
    assert!(shown_texts(&view).iter().any(|t| t == "row longer text that wraps"), "{:?}", shown_texts(&view));
}
