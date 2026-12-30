mod stateful;

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::dump::value as print;
use loom_compiler::next;
use loom_page::drawing::{
    CHANGE_ADDED, CHANGE_CHILDREN, CHANGE_CONTENT, CHANGE_FRAME, CHANGE_STYLE, Content, Drawing, Entry, Kind, Look,
    TAKES_FOCUS, Text,
};
use loom_page::host::{Format, Host, RowPlace};
use loom_page::items::{ADDED, CHILDREN, Items, NO_ITEM, PROPS};
use loom_page::keys::Key;
use loom_page::layout::{Env, Extent, Layout, Rect, Sticky, TextSize};
use loom_page::look::{Font, NamedFont, Theme};
use loom_page::motion::FRAME;
use loom_page::pointer::{CANCEL, DOWN, LEFT, MOUSE, MOVE, Pointer, TOUCH, UP, USED};
use loom_page::view::{Event, Logic, ROW_PASSES, View};
use loom_page::{Document, Node, NodeKind, Prop, PropKey, PropValue, Record, Value, file};

mod older;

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
        .filter(|p| p.extension().is_some_and(|x| x == "loom"))
        .collect();
    files.sort();
    files
}

fn documents() -> Vec<(PathBuf, Document)> {
    let folders = [
        "compiler/pages/demos",
        "interpreter/pages",
        "runtime/pages",
        "benchmarks",
        "layout/pages",
        "drawing/pages",
        "drawing/edges",
        "drawing/fuzz",
    ]
    .map(|f| root().join(f));
    let mut documents = Vec::new();
    for folder in folders {
        for path in loom_files(&folder) {
            let options = next::Options { id: path.to_str(), ..next::Options::default() };
            let source = fs::read_to_string(&path).unwrap();
            let compiled = next::compile(&source, &options).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            documents.push((path, compiled.document));
        }
    }
    for folder in [
        "compiler/older/runtime",
        "compiler/older/drawing_edges",
        "compiler/older/drawing_fuzz",
        "interpreter/compiled/edge",
        "interpreter/compiled/swift",
    ] {
        for path in loom_files(&root().join(folder)) {
            let document = file::read(&fs::read(path.with_extension("page")).unwrap()).unwrap();
            documents.push((path, document));
        }
    }
    assert!(documents.len() >= 100, "{} pages", documents.len());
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

fn differ(kept: &Items, built: &Items, instances: &mut usize) -> Option<String> {
    let mut same = Same(HashSet::new());
    let mut stack = vec![(kept.root(), built.root(), String::from("root"))];
    while let Some((a, b, at)) = stack.pop() {
        if kept.node(a) != built.node(b) || kept.is_row(a) != built.is_row(b) {
            return Some(format!("{at}: node {} or {}", kept.node(a), built.node(b)));
        }
        if let (Some(kept), Some(built)) = (kept.instance(a), built.instance(b)) {
            *instances += 1;
            if !same.values(kept, built) {
                let [kept, built] = [kept, built].map(|values| print(&Value::list(values.to_vec())));
                return Some(format!("{at}: an instance with {kept} or {built}"));
            }
        } else if !same.value(kept.key(a), built.key(b)) {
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
    let mut stack = Vec::from_iter(Some(items.root()).filter(|&root| root != NO_ITEM));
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

struct Told<'a>(&'a Path);

impl Drop for Told<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("in {}", self.0.display());
        }
    }
}

#[test]
fn kept_items_equal_items_built_again() {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(1, |n: usize| (n / 2000).max(1));
    let mut documents = documents();
    assert!(documents.len() > 30, "only {} pages", documents.len());
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    documents.extend((0..rounds * 60).map(|n| stateful::page(&mut |below| random.below(below), n)));
    let (mut steps, mut instances) = (0, 0);
    for _ in 0..rounds {
        for (path, document) in &documents {
            let _page = Told(path);
            let mut view = View::new(Arc::new(Logic::prepare(document)), document.clone());
            let mut now = 1_750_000_000.0;
            if view.items().root() == NO_ITEM {
                view.update(now);
            }
            let mut before = snapshot(view.items());
            let mut log = Vec::new();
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
                let failure = match differ(view.items(), &built, &mut instances) {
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
    assert!(steps > 1000 && instances > 1000, "{steps} steps, {instances} instances");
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

fn with_all_inside(items: &Items, top: u32) -> HashSet<u32> {
    let mut out = HashSet::new();
    let mut inside = vec![top];
    while let Some(i) = inside.pop() {
        out.insert(i);
        inside.extend(items.children(i));
    }
    out
}

const MOST_WITHOUT_A_HEIGHT: f64 = 2000.0;

fn settled_by_history(items: &Items, document: &Document, without_a_height: Option<&Layout>) -> HashSet<u32> {
    let mut out = HashSet::new();
    let mut stack = vec![items.root()];
    while let Some(at) = stack.pop() {
        stack.extend(items.children(at));
        let Some(rows) = items.lazy(at) else { continue };
        let mut top = items.parent(at);
        while top != u32::MAX && !document.nodes[items.node(top) as usize].kind.is_scroll() {
            top = items.parent(top);
        }
        let is_estimated = (items.children(at).len() as u64) < rows.len;
        let is_lower_than_it_gets = |layout: &Layout| layout.exact_frame(items.root()).height < MOST_WITHOUT_A_HEIGHT;
        if is_estimated && without_a_height.is_some_and(|layout| top == u32::MAX || is_lower_than_it_gets(layout)) {
            return with_all_inside(items, items.root());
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

fn settle_rows(layout: &mut Layout, env: &mut Env) -> Result<(), String> {
    let mut unbuilt = Vec::new();
    for _ in 0..ROW_PASSES {
        layout.take_windows(&mut unbuilt);
        if !layout.unsettled() {
            return Ok(());
        }
        layout.again(env);
    }
    layout.take_windows(&mut unbuilt);
    if layout.unsettled() {
        return Err(format!("the page made again is still open after {ROW_PASSES} passes"));
    }
    Ok(())
}

fn give_row_stops(drawing: &mut Drawing, layout: &Layout, items: &Items, document: &Document) -> usize {
    let mut rows: BTreeMap<(Reverse<usize>, u32), Vec<u32>> = BTreeMap::new();
    for (position, e) in drawing.entries().iter().enumerate() {
        let around = drawing.entries().get(e.parent as usize).map_or(NO_ITEM, |p| p.item);
        let mut at = e.item;
        while at != around && at != NO_ITEM {
            let list = items.parent(at);
            if items.is_row(at) && document.nodes[items.node(list) as usize].prop(PropKey::OnMove).is_some() {
                let depth =
                    std::iter::successors(Some(at), |&i| Some(items.parent(i)).filter(|&p| p != NO_ITEM)).count();
                rows.entry((Reverse(depth), at)).or_default().push(position as u32);
                break;
            }
            at = list;
        }
    }
    let mut found = 0;
    for ((_, row), tops) in rows {
        let list = items.parent(row);
        let item = |at: u32| drawing.entries()[at as usize].item;
        let is_true = |i: u32, key| items.value_of(document, i, key).is_some_and(|v| v.is_truthy());
        let inside = |at: u32| at..drawing.entries()[at as usize].end;
        let takes = |at: u32| drawing.look(&drawing.entries()[at as usize]).flags & TAKES_FOCUS != 0;
        let says = |at: u32| {
            let label = items.value_of(document, item(at), PropKey::AccessibilityLabel).filter(|l| !l.is_null());
            matches!(drawing.look(&drawing.entries()[at as usize]).content, Content::Text(_))
                || label.is_some_and(|l| l.as_str() != Some(""))
        };
        let is_fixed = |&at: &u32| {
            [PropKey::MoveDisabled, PropKey::Sticky, PropKey::Section].iter().any(|&key| is_true(item(at), key))
        };
        let moves = layout.stacks_down(list) || layout.stack_across(list).is_some();
        if !moves || tops.iter().any(is_fixed) || tops.iter().any(|&at| inside(at).any(takes)) {
            continue;
        }
        let mut heard = tops.iter().copied().filter(|&at| !drawing.is_quiet(item(at)));
        let first = heard.clone().next();
        if let Some(at) = heard.find(|&at| inside(at).any(says)).or(first) {
            drawing.set_row_stop(at, true, false);
            found += 1;
        }
    }
    found
}

fn pages_of_stops() -> Vec<(PathBuf, Document)> {
    let rows = r#"for r in rows key r {
    if r == a { Rectangle().frame(width: 20, height: 4) }
    if r != b { Text("row").movable(r != c) }
    if c == 1 { Text("tap").onTap { } }
}.onMove { }"#;
    let nested = format!(
        "VStack(spacing: 8, alignment: .center) {{ for q in rows key q {{ VStack(spacing: 8, alignment: .center) {{ \
         {rows} }}.movable(q != a) }}.onMove {{ }} }}"
    );
    let views = ["VStack(spacing: 8, alignment: .center)", "HStack(spacing: 8)", "List"]
        .map(|name| format!("{name} {{ {rows} }}"));
    let page = |view: &String| {
        let states = "rows: [int] = [1, 2, 3, 4, 5, 6], a: int = 1, b: int = 2, c: int = 3";
        compiled(&format!("component Page({states}) {{ ScrollView {{ {view} }} }}"))
    };
    views.iter().chain([&nested]).map(|view| (view.into(), page(view))).collect()
}

#[test]
fn kept_drawings_equal_drawings_made_again() {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(1, |n: usize| (n / 2000).max(1));
    let mut documents = documents();
    documents.extend((0..3).flat_map(|_| pages_of_stops()));
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    documents.extend((0..rounds * 60).map(|n| stateful::page(&mut |below| random.below(below), n)));
    let mut drawn = 0;
    let mut focused = 0;
    let mut row_stops = 0;
    for round in 0..rounds {
        let turned = round % 2 == 1;
        for (path, document) in &documents {
            let _page = Told(path);
            let mut view = View::with_host(Arc::new(Logic::prepare(document)), document.clone(), Box::new(Measurer));
            view.set_theme(Theme { right_to_left: turned, ..theme(false) });
            let mut size = (400.0, 800.0, 1.5);
            view.resize(size.0, size.1, size.2);
            let mut replica = Replica::default();
            let mut log = Vec::new();
            let mut now = 1_750_000_000.0;
            let mut calls = Vec::new();
            for step in 0..30 {
                if step % 11 == 10 {
                    view.set_theme(Theme { right_to_left: turned != (step < 20), ..theme(step % 2 == 0) });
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
                    let key =
                        Key { name, modifiers: 0, field: 0, down: true, repeats: random.below(2) == 0, sends: false };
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
                let mut env = Env { document: view.document(), items: &built, drawing: &made, host: &mut Measurer };
                made_layout.update(&mut env, true);
                let settled = settle_rows(&mut made_layout, &mut env);
                made.finish(&built, Some(&made_layout));
                row_stops += give_row_stops(&mut made, &made_layout, &built, view.document());
                let kept = view.drawing().unwrap();
                let kept_layout = view.layout().unwrap();
                drawn += kept.entries().len();
                if let Some(spot) = view.focused() {
                    focused += 1;
                    let at = kept.entries().iter().filter(|e| !kept.leaving(e)).position(|e| e.id == spot.id).unwrap();
                    made.focus(made.entries().get(at).map(|e| (e.item, e.id)));
                }
                if let Err(failure) = settled
                    .and_then(|_| same_drawing(kept, &made))
                    .and_then(|_| {
                        let history = settled_by_history(
                            view.items(),
                            view.document(),
                            size.1.is_infinite().then_some(kept_layout),
                        );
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
    assert!(row_stops > 100, "only {row_stops} rows that take the focus themselves");
}

fn unmirrored(ltr: &View, rtl: &View, compared: &mut usize) -> Option<String> {
    let (items, document) = (ltr.items(), ltr.document());
    let (left, right) = (ltr.layout().unwrap(), rtl.layout().unwrap());
    let transparent = |i: u32| items.is_row(i) || document.nodes[items.node(i) as usize].kind.is_transparent();
    let mut stack = vec![(items.root(), NO_ITEM)];
    while let Some((item, parent)) = stack.pop() {
        if rtl.items().id(item) != items.id(item) {
            return Some(format!("item {item} is another item from right to left"));
        }
        let laid = parent == NO_ITEM || !transparent(item);
        if laid && left.shown(item) {
            *compared += 1;
            let (l, r) = (left.exact_frame(item), right.exact_frame(item));
            let x = if parent == NO_ITEM { l.x } else { right.exact_frame(parent).width - l.x - l.width };
            if (r.x, r.y, r.width, r.height) != (x, l.y, l.width, l.height) {
                return Some(format!("item {item} is at {r:?} from right to left, not x {x} of {l:?}"));
            }
        }
        let inner = if laid { item } else { parent };
        stack.extend(items.children(item).iter().map(|&c| (c, inner)));
    }
    None
}

#[test]
fn right_to_left_pages_mirror_left_to_right_ones() {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(1, |n: usize| (n / 4000).max(1));
    let mut documents = documents();
    let sets_its_direction = "moving_texts_from_right_to_left.loom";
    documents.retain(|(path, _)| !path.ends_with(sets_its_direction));
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut compared = 0;
    for _ in 0..rounds {
        for (path, document) in &documents {
            let logic = Arc::new(Logic::prepare(document));
            let mut views = [false, true].map(|right_to_left| {
                let mut view = View::with_host(logic.clone(), document.clone(), Box::new(Measurer));
                view.set_theme(Theme { right_to_left, ..theme(false) });
                view
            });
            let mut log = Vec::new();
            for step in 0..12 {
                let scales = [1.0, 1.25, 1.5, 2.0];
                let size = (
                    100.0 + random.below(600) as f64 * 0.5,
                    if random.below(4) == 0 { f64::INFINITY } else { 100.0 + random.below(900) as f64 },
                    scales[random.below(4)],
                );
                let presses = (0..random.below(3))
                    .map(|_| PRESSED[random.below(PRESSED.len())])
                    .filter(|&name| name != "left" && name != "right")
                    .collect::<Vec<_>>();
                log.push(format!("step {step} {size:?} {presses:?}"));
                for view in &mut views {
                    view.resize(size.0, size.1, size.2);
                    for &name in &presses {
                        _ = view.key(&Key { name, modifiers: 0, field: 0, down: true, repeats: false, sends: false });
                    }
                    view.update(1_750_000_000.0 + step as f64);
                    while view.next_event().is_some() {}
                }
                if let Some(failure) = unmirrored(&views[0], &views[1], &mut compared) {
                    panic!("{}\nafter {}\n{failure}", path.display(), log.join("\n"));
                }
            }
        }
    }
    assert!(compared > 10_000, "only {compared} items compared");
}

const CHAT: &str = "type Chat { id: int, head: bool, text: string }\n";

const LONG_PAGES: [&str; 4] = [
    r#"type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], gap: int = 0) {
    public func jump(n: int) { scroll.to("list", row: n, .start) }

    ScrollView {
        List(spacing: gap) {
            for c in chats key c.id {
                if c.head { Text("head \(c.id)").frame(height: 24).sticky() } else { Text("row \(c.id) \(c.text)") }
            }
        }.id("list")
    }
}
"#,
    r#"type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], gap: int = 0) {
    public func jump(n: int) { scroll.to("list", row: n, .center) }

    ScrollView {
        List(spacing: gap, columns: 3) {
            for c in chats key c.id { Text("\(c.id)").frame(height: 40 + c.id % 3 * 10) }
        }.id("list")
    }
}
"#,
    r#"type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], gap: int = 2) {
    public func jump(n: int) { scroll.to("list", row: n) }

    ScrollView(anchor: .end) {
        List(spacing: gap) {
            for c in chats key c.id { Text("\(c.text) \(c.id)") }
        }.id("list")
    }
}
"#,
    r#"type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], gap: int = 4) {
    public func jump(n: int) { scroll.to("list", row: n, .end) }

    ScrollView {
        VStack(alignment: .center) {
            Text("above the list").frame(height: 120)
            List(spacing: gap) {
                for c in chats key c.id {
                    if c.head { Text("head \(c.id)").frame(height: 30).sticky() } else { Text("row \(c.text)").frame(height: 20 + c.id % 5 * 9) }
                }
            }.id("list")
            Text("below the list").frame(height: 300)
        }
    }
}
"#,
];

type Shared = Rc<std::cell::RefCell<HashMap<u64, Vec<i64>>>>;

type Revised = Rc<std::cell::RefCell<HashMap<i64, i64>>>;

fn behind_ifs(document: &Document, count: usize) -> Document {
    let mut document = document.clone();
    let mut add = |kind, props, children| {
        document.nodes.push(Node::new(kind, props, children));
        document.nodes.len() as i32 - 1
    };
    let mut root = document.root;
    if count == 0 {
        return document;
    }
    for _ in 0..count {
        let branch = add(NodeKind::Group, Vec::new(), vec![root]);
        let condition = Prop::new(PropKey::Condition, PropValue::Constant(Value::Int(1)));
        root = add(NodeKind::Conditional, vec![condition], vec![branch]);
    }
    let stack = add(NodeKind::Vstack, Vec::new(), vec![root]);
    let alone = Prop::new(PropKey::Alone, PropValue::Constant(Value::Bool(true)));
    document.nodes[document.root as usize].props.push(alone);
    document.root = stack;
    document
}

fn drawn_alike(behind: &View, plainly: &View, more: u64) -> Result<usize, String> {
    let (at, bt) = (behind.drawing().unwrap(), plainly.drawing().unwrap());
    let (al, bl) = (behind.layout().unwrap(), plainly.layout().unwrap());
    let root = |view: &View| view.items().id(view.items().root());
    let (page, twin) = (al.frame(behind.items().root()), bl.frame(plainly.items().root()));
    if page != twin {
        return Err(format!("the page is at {page:?}, without the if at {twin:?}"));
    }
    let extra = at.entries().len().wrapping_sub(bt.entries().len());
    if extra > 1 {
        return Err(format!("{} items drawn, {} without the if", at.entries().len(), bt.entries().len()));
    }
    for (k, (x, y)) in at.entries()[extra..].iter().zip(bt.entries()).enumerate() {
        let moved = extra as u32;
        let own_root = k == 0 && extra == 0;
        let same_place = x.parent == y.parent.wrapping_add(moved) && x.end == y.end + moved;
        if !same_place
            || !own_root && x.id - root(behind) != y.id - root(plainly) + more
            || at.leaving(x) != bt.leaving(y)
        {
            return Err(format!("item {k} is {x:?}, without the if {y:?}"));
        }
        let (f, g) = (al.exact_frame(x.item), bl.exact_frame(y.item));
        let shown = al.frame(x.item) == bl.frame(y.item);
        if f != g
            || !shown
            || al.extent(x.item) != bl.extent(y.item)
            || stuck(behind, x.item, more) != stuck(plainly, y.item, 0)
        {
            return Err(format!("item {k} is at {f:?}, without the if at {g:?}"));
        }
        if plain(at.look(x)) != plain(bt.look(y)) {
            return Err(format!("item {k} looks like\n{:?}\nwithout the if\n{:?}", at.look(x), bt.look(y)));
        }
    }
    Ok(bt.entries().len())
}

fn stuck(view: &View, item: u32, more: u64) -> Option<(u64, f64, f64)> {
    let first = view.items().id(view.items().root()) + more;
    view.layout().unwrap().sticky(item).map(|s| (s.scroll - first, s.inset, s.limit))
}

fn said(view: &mut View, more: u64) -> Vec<String> {
    let first = view.items().id(view.items().root()) + more;
    let spoken = view.spoken_from_nothing();
    spoken
        .iter()
        .map(|s| {
            let words = (&s.label, &s.value_text, &s.help, &s.actions);
            let numbers = (s.value, s.min, s.max, s.step, s.place, s.places);
            format!("{} {} {} {} {:?} {} {words:?} {numbers:?}", s.id - first, s.part, s.parent, s.end, s.role, s.flags)
        })
        .collect()
}

#[test]
fn a_component_looks_the_same_with_a_state_of_its_own() {
    twins_are_alike(stateful::twins);
}

#[test]
fn a_component_with_states_does_what_a_page_with_them_does() {
    twins_are_alike(stateful::wrapped);
}

type Twins = fn(&mut dyn FnMut(usize) -> usize, usize) -> (PathBuf, [Document; 2]);

fn twins_are_alike(twins: Twins) {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(1, |n: usize| (n / 2000).max(1));
    let mut random = Random(0x3C6E_F372_FE94_F82B);
    let (mut drawn, mut instances) = (0, 0);
    for n in 0..rounds * 60 {
        let (path, twins) = twins(&mut |below| random.below(below), n);
        let _page = Told(&path);
        let mut pages = twins.map(|document| {
            let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(Measurer));
            view.set_theme(Theme { right_to_left: n % 4 > 1, ..theme(false) });
            view.resize(400.0, 800.0, 1.5);
            view.update(1.0);
            view
        });
        let is_over_what_goes = stateful::hovers_on(n);
        for step in 0..20 {
            let name = ["n", "words", "rows", "on", "env.gap", "env.dark", "env.reducedMotion"][random.below(7)];
            let next = match name {
                "n" | "env.gap" => Value::Int(random.below(9) as i64),
                "words" => Value::string(["a", "b", "Cats"][random.below(3)]),
                "rows" => Value::list((0..random.below(4)).map(|n| Value::Int(n as i64 * 2)).collect()),
                _ => Value::Bool(random.below(2) == 0),
            };
            let taps = random.next();
            let (x, y) = (random.below(120) as f64, random.below(200) as f64);
            for view in &mut pages {
                if step % 3 == 0 {
                    let mut point = Pointer { action: MOVE, kind: MOUSE, x, y, ..Pointer::default() };
                    view.pointer(&point);
                    view.update(f64::from(step) + 1.3);
                    if !is_over_what_goes {
                        point.x = -100.0;
                        view.pointer(&point);
                        view.update(f64::from(step) + 1.6);
                    }
                }
                if step % 3 == 2 {
                    let found = tappable(view);
                    if let Some((action, item, scope)) = found.get(taps as usize % found.len().max(1)).cloned() {
                        view.perform(action, item, &scope, &[]);
                    }
                } else if let Some(slot) = view.slot(name) {
                    view.set(slot, next.clone());
                }
                view.update(f64::from(step) + 2.0);
            }
            let events = pages.each_mut().map(|view| {
                std::iter::from_fn(|| view.next_event()).map(|event| format!("{event:?}")).collect::<Vec<_>>()
            });
            if is_over_what_goes {
                continue;
            }
            assert_eq!(events[0], events[1], "step {step}");
            let [instanced, expanded] = &mut pages;
            let looks = [&*instanced, &*expanded].map(looks_below_a_lone_root);
            let unlike = looks[0].iter().zip(&looks[1]).position(|(a, b)| a != b);
            if let Some(k) = unlike.or((looks[0].len() != looks[1].len()).then_some(0)) {
                panic!("step {step}, view {k}: {:?}\nor {:?}", looks[0].get(k), looks[1].get(k));
            }
            let said = [instanced, expanded].map(|view| {
                view.spoken_from_nothing().iter().map(|s| format!("{:?} {}", s.role, s.label)).collect::<Vec<_>>()
            });
            assert_eq!(said[0], said[1]);
            drawn += looks[0].len();
            instances += pages[0].document().components().len();
        }
    }
    assert!(drawn > 1000 && instances > 100, "only {drawn} drawn, {instances} instances");
}

fn looks_below_a_lone_root(view: &View) -> Vec<(u32, u32, Rect, Look)> {
    let (drawing, layout) = (view.drawing().unwrap(), view.layout().unwrap());
    let entries = drawing.entries();
    let lone = entries.windows(2).take_while(|pair| pair[1].end as usize == entries.len()).count();
    let below = entries[lone..].iter().filter(|e| entries.len() > lone + 1 || drawing.look(e).kind != Kind::Group);
    let moved = |index: u32| index.wrapping_sub(lone as u32);
    below.map(|e| (moved(e.parent), moved(e.end), layout.frame(e.item), plain(drawing.look(e)))).collect()
}

#[test]
fn every_page_is_the_same_behind_an_if() {
    let (mut drawn, mut heard) = (0, 0);
    for (n, (path, document)) in documents().iter().enumerate() {
        let ifs = 1 + n % 2;
        let mut pages = [ifs, 0].map(|ifs| {
            let document = behind_ifs(document, ifs);
            let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(Measurer));
            view.set_theme(Theme { right_to_left: n % 4 > 1, screen_reader: n % 3 > 0, ..theme(false) });
            view.resize(400.0, 800.0, 1.5);
            (view, Random(0x51_7CC1 + n as u64), 1_750_000_000.0, Vec::new(), Vec::new())
        });
        for step in 0..20 {
            for (view, random, now, calls, log) in &mut pages {
                if step % 7 == 3 {
                    let size = (100.0 + random.below(600) as f64 * 0.5, 100.0 + random.below(900) as f64);
                    view.resize(size.0, size.1, [1.0, 1.25, 2.0][random.below(3)]);
                    log.push(format!("resize {size:?}"));
                } else {
                    log.push(play(view, random, now, calls));
                }
                view.update(*now);
                while let Some(event) = view.next_event() {
                    match event {
                        Event::Await { call, .. } => calls.push(call),
                        Event::Cancel { call, .. } => calls.retain(|&c| c != call),
                        _ => {}
                    }
                }
            }
            let [(a, _, _, _, log), (b, ..)] = &mut pages;
            match drawn_alike(a, b, ifs as u64 + 1) {
                Ok(count) => drawn += count,
                Err(failure) => panic!("{}\nafter {}\n{failure}", path.display(), log.join("\n")),
            }
            let words = said(b, 0);
            assert_eq!(said(a, ifs as u64 + 1), words, "{}\nafter {}", path.display(), log.join("\n"));
            heard += words.len();
        }
    }
    assert!(drawn > 10_000 && heard > 1_000, "only {drawn} items drawn and {heard} spoken");
}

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

    fn row_with_key(&mut self, list: u64, key: &Value) -> RowPlace {
        let data = self.data.borrow();
        let place = data.get(&list).and_then(|rows| rows.iter().position(|&id| *key == Value::Int(id)));
        place.map_or(RowPlace::Nowhere, |row| RowPlace::At(row as u64))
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
        if items.lazy(at).is_some_and(|l| l.id == list || list == u64::MAX) {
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

const MOST_BUILT: usize = 400;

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
        if items.children(at).len() > MOST_BUILT {
            return Err(format!("{} rows of {} are built", items.children(at).len(), list.len));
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

#[derive(Clone, Copy, Debug)]
struct Place {
    id: u64,
    at: f64,
    rest: f64,
    start: f64,
    end: f64,
    turned: bool,
}

impl Place {
    fn of(view: &View, turned: bool) -> Option<Place> {
        let (item, id) = the_scroll(view)?;
        let layout = view.layout()?;
        let (extent, rest, shift) = (layout.extent(item)?, layout.target(item)?, layout.shift(item));
        let at = layout.offset(item)? - shift;
        if turned {
            return Some(Place { id, at, rest: 0.0 - rest, start: 0.0 - extent.max, end: 0.0 - extent.min, turned });
        }
        Some(Place { id, at, rest, start: extent.min, end: extent.max, turned })
    }

    fn follow(&mut self, view: &View, sent: bool) -> Result<(), String> {
        let Some(now) = Place::of(view, self.turned) else { return Ok(()) };
        let was = std::mem::replace(self, now);
        if sent || was.id != now.id {
            return Ok(());
        }
        let shorter = (was.end - now.end).max(0.0);
        let at = if was.at > was.end { was.at - shorter } else { was.at.min(now.end) };
        let rest = was.rest.clamp(now.start, now.end);
        if (now.at - at).abs() > 1e-6 || (now.rest - rest).abs() > 1e-4 {
            return Err(format!("the app has the page at {was:?}, the engine at {now:?}, and not at {at} and {rest}"));
        }
        Ok(())
    }
}

#[test]
fn long_lists_follow_the_app() {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(4, |n: usize| (n / 1000).max(4));
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut touch = Random(0x2545_F491_4F6C_DD1D);
    let mut pull = Random(0x5851_F42D_4C95_7F2D);
    let mut checked = 0;
    let mut held = 0;
    let mut touched = 0;
    for round in 0..rounds {
        for (p, source) in LONG_PAGES.iter().enumerate() {
            let document = compiled(source);
            let data: Shared = Rc::default();
            let revised: Revised = Rc::default();
            let host = LongHost { data: Rc::clone(&data), revised: Rc::clone(&revised) };
            let exact = !source.contains(".sticky()");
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
                let mut place = Place::of(&view, false);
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
                            let (at, rest) = match pull.below(6) {
                                0 => (e.max + 0.00001, e.max + 0.00001),
                                1 => (e.max + 5.0 + pull.below(90) as f64, e.max),
                                _ => (at, rest),
                            };
                            log.push(format!("scrolled {at} {rest}"));
                            view.scrolled(id, at, rest);
                            place = place.map(|p| Place { at, rest, ..p });
                        }
                    }
                    6 => {
                        let n = random.below(len + 2);
                        log.push(format!("jump {n}"));
                        let id = data.borrow()[&list].get(n).copied().unwrap_or(-1);
                        view.send("jump", &[Value::Int(id)]);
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
                let mut sent = Vec::new();
                while let Some(event) = view.next_event() {
                    if let Event::Scroll { id, to, .. } = event {
                        sent.push((id, to));
                    }
                }
                if let Some(place) = &mut place {
                    failure = failure.and_then(|_| place.follow(&view, !sent.is_empty()));
                }
                for (id, to) in sent {
                    log.push(format!("app scrolls to {to}"));
                    view.scrolled(id, to, to);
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

const ANSWERED: &str = r#"
component Page {
    state rows = 5
    state more = true
    public func answer() { rows = 50; more = false }

    ScrollView {
        VStack(alignment: .center) {
            Rectangle().frame(height: 400).fillWidth()
            List(spacing: 4) { for i in range(rows) { Rectangle().frame(height: 48).fillWidth() } }
            if more { Button("Show more").onTap { more = more }.frame(height: 40) }
            Rectangle().frame(height: 300).fillWidth()
        }
    }.contentAnimation(.easeOut(0.167))
}
"#;

#[test]
fn a_page_at_its_end_stays_inside_when_rows_come_above_and_go_below() {
    let source = r#"
component Page(rows: [int] = []) {
    ScrollView { List { for r in rows key r { Text("\(r)").frame(height: 50) } } }
}
"#;
    let mut view = View::new(Arc::new(Logic::prepare(&compiled(source))), compiled(source));
    view.set_theme(theme(false));
    view.resize(400.0, 700.0, 1.0);
    let ids = |rows: &[i64]| Value::list(rows.iter().map(|&r| Value::Int(r)).collect());
    let slot = view.slot("rows").unwrap();
    view.set(slot, ids(&(1..=40).collect::<Vec<i64>>()));
    view.update(1.0);
    let (scroll, id) = the_scroll(&view).unwrap();
    for (now, at) in [(2.0, 1300.0), (3.0, 1299.0), (4.0, 1300.0)] {
        view.scrolled(id, at, at);
        view.update(now);
    }
    view.set(slot, ids(&(101..=103).chain(1..=37).collect::<Vec<i64>>()));
    view.update(5.0);
    let layout = view.layout().unwrap();
    let end = layout.extent(scroll).unwrap().max;
    assert_eq!((layout.position(scroll), layout.target(scroll)), (Some(end), Some(end)));
}

#[test]
fn a_page_past_its_end_stays_where_it_is_when_the_end_moves_away() {
    for (height, lower) in [(700.0, None), (1100.0, None), (700.0, Some(500.0))] {
        for past in [-0.00001, 0.0, 0.00001, 30.0] {
            let document = compiled(ANSWERED);
            let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
            view.set_theme(theme(false));
            view.resize(400.0, height, 1.0);
            view.update(1.0);
            let place = Place::of(&view, false).unwrap();
            let at = (place.end + past).max(0.0);
            view.scrolled(place.id, at, at.min(place.end));
            view.update(1.1);
            let scroll = the_scroll(&view).unwrap().0;
            let before = on_screen(&view, scroll);
            assert_eq!(before.len(), 5);
            match lower {
                Some(height) => view.resize(400.0, height, 1.0),
                None => assert!(view.send("answer", &[])),
            }
            for now in [3.0, 3.1, 3.3, 6.0] {
                view.update(now);
                let case = format!("{past} past {} in {height}, {lower:?}, at {now}", place.end);
                let drawing = view.drawing().unwrap();
                let is_row = |item: u32| {
                    std::iter::successors(Some(item), |&i| Some(view.items().parent(i)).filter(|&p| p != NO_ITEM))
                        .any(|i| view.items().is_row(i))
                };
                assert!(!drawing.entries().iter().any(|e| drawing.leaving(e) && is_row(e.item)), "{case}");
                let shown = on_screen(&view, scroll);
                let same = |b: &(i64, f64, f64)| shown.iter().any(|s| s.0 == b.0 && (s.1 - b.1).abs() < 1e-6);
                assert!(before.iter().all(same), "{case}: {before:?}, then {shown:?}");
                assert!((Place::of(&view, false).unwrap().at - at).abs() < 1e-6, "{case}");
                assert!(view.next_event().is_none(), "{case}");
            }
        }
    }
}

const PLACED: [(&str, bool); 5] = [
    (
        r#"ScrollView {
    VStack(alignment: .center) {
        Rectangle().frame(height: 90)
        List(spacing: gap) { for r in rows key r { Rectangle().frame(height: 20 + r % 5 * 13) } }
        if more { Rectangle().frame(height: 170) }
    }
}"#,
        false,
    ),
    (
        r#"ScrollView {
    VStack(spacing: gap, alignment: .center) {
        for r in rows key r { Rectangle().frame(height: 20 + r % 5 * 13) }
        if more { Spacer().frame(height: 80) }
    }
}"#,
        false,
    ),
    (
        r#"ScrollView(anchor: .end) {
    List(spacing: gap) { for r in rows key r { Rectangle().frame(height: 20 + r % 5 * 13) } }
}"#,
        false,
    ),
    (
        r#"ScrollView(.horizontal) {
    List(.horizontal, spacing: gap) { for r in rows key r { Rectangle().frame(width: 20 + r % 5 * 13, height: 40) } }
}"#,
        false,
    ),
    (
        r#"ScrollView(.horizontal) {
    List(.horizontal, spacing: gap) { for r in rows key r { Rectangle().frame(width: 20 + r % 5 * 13, height: 40) } }
}"#,
        true,
    ),
];

#[test]
fn the_page_stays_where_the_app_has_it() {
    let env = |name: &str, or: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(or);
    let (seed, rounds) = (env("LOOM_PLACED_SEED", 1), env("LOOM_PLACED_ROUNDS", 40));
    let mut kept = 0;
    for round in seed..seed + rounds {
        for (p, &(source, turned)) in PLACED.iter().enumerate() {
            let mut random = Random((round * 5 + p as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let document = compiled(&format!(
                "component Page(rows: [int] = [], gap: int = 0, more: bool = false) {{\n{source}\n}}"
            ));
            let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
            view.set_theme(Theme { right_to_left: turned, ..theme(false) });
            view.resize(400.0, 300.0, 1.0);
            let mut rows: Vec<i64> = (0..[0, 4, 30, 400][random.below(4)]).collect();
            let mut next = rows.len() as i64;
            let set = |view: &mut View, name: &str, value: Value| view.set(view.slot(name).unwrap(), value);
            let ids = |rows: &[i64]| Value::list(rows.iter().map(|&r| Value::Int(r)).collect());
            set(&mut view, "rows", ids(&rows));
            let mut now = 1.0;
            view.update(now);
            let mut place = Place::of(&view, turned).unwrap();
            let mut log = vec![format!("page {p}, seed {round}, {} rows", rows.len())];
            for step in 0..40 {
                if random.below(2) == 0 {
                    let (start, end) = (place.start, place.end);
                    let at = match random.below(6) {
                        0 => end + 0.00001,
                        1 => end + 1.0 + random.below(60) as f64,
                        2 => end,
                        3 => start - random.below(40) as f64,
                        _ => start + (end - start) * random.below(1001) as f64 / 1000.0,
                    };
                    let rest = at.clamp(start, end);
                    let rest = if at - rest < 0.001 { at } else { rest };
                    log.push(format!("scrolled {at} {rest}"));
                    let told = |at: f64| if turned { 0.0 - at } else { at };
                    view.scrolled(place.id, told(at), told(rest));
                    (place.at, place.rest) = (at, rest);
                }
                for _ in 0..random.below(3) {
                    match random.below(6) {
                        0 | 1 => {
                            let first = [0, rows.len(), random.below(rows.len() + 1)][random.below(3)];
                            let count = 1 + random.below(30) as i64;
                            rows.splice(first..first, next..next + count);
                            next += count;
                            log.push(format!("{count} rows at {first}"));
                        }
                        2 if !rows.is_empty() => {
                            let first = random.below(rows.len());
                            let count = (1 + random.below(20)).min(rows.len() - first);
                            rows.drain(first..first + count);
                            log.push(format!("{count} rows less at {first}"));
                        }
                        3 => {
                            let more = Value::Bool(random.below(2) == 0);
                            log.push(format!("more {more:?}"));
                            set(&mut view, "more", more);
                        }
                        4 => {
                            let size = (200.0 + random.below(5) as f64 * 100.0, 100.0 + random.below(6) as f64 * 100.0);
                            log.push(format!("resized {size:?}"));
                            view.resize(size.0, size.1, 1.0);
                        }
                        _ => {
                            let gap = random.below(4) as i64 * 3;
                            log.push(format!("gap {gap}"));
                            set(&mut view, "gap", Value::Int(gap));
                        }
                    }
                }
                set(&mut view, "rows", ids(&rows));
                now += 0.1;
                view.update(now);
                let mut sent = Vec::new();
                while let Some(event) = view.next_event() {
                    if let Event::Scroll { id, to, .. } = event {
                        sent.push((id, to));
                    }
                }
                let followed = place.follow(&view, !sent.is_empty());
                assert!(followed.is_ok(), "step {step}: {}\n{}", followed.unwrap_err(), log.join("\n"));
                kept += usize::from(sent.is_empty());
                for (id, to) in sent {
                    log.push(format!("the page scrolls to {to}"));
                    view.scrolled(id, to, to);
                    place = Place::of(&view, turned).unwrap();
                }
            }
        }
    }
    assert!(kept as u64 > rounds * 100);
}

const FADING_LISTS: [&str; 4] = [
    r#"List(spacing: 4) {
            for c in chats key c.id {
                if c.head { Text("head \(c.id)").frame(height: 24).sticky() } else { Text("row \(c.text)").frame(height: 20 + c.id % 5 * 9) }
            }
        }"#,
    r#"List(spacing: 4, columns: 3) {
            for c in chats key c.id { Text("\(c.text)").frame(height: 40 + c.id % 3 * 10) }
        }"#,
    r#"List {
            for c in chats key c.id {
                VStack(spacing: 8, alignment: .center) { Text("row \(c.id)"); if c.id % 3 == 0 { Text(c.text) } }.justify(.center)
                    .frame(height: 50 + c.id % 4 * 7).transition(.slide(.leading) + .fade, out: .fade, .easeOut(0.2))
            }
        }"#,
    r#"List {
            for c in chats key c.id {
                ScrollView(.horizontal) { List(.horizontal) { for n in range(40) { Text("\(n)").frame(width: 30 + n % 3 * 9, height: 30) } } }
            }
        }"#,
];

fn fading_page(offset: &str, above: &str, list: &str) -> String {
    format!(
        "\n{CHAT}component Page(chats: [Chat] = [], other: int = 0) {{\n    state scrolled = 0.0\n    \
         ScrollView{offset} {{\n        VStack(alignment: .center) {{\n            {above}\n            \
         Text(\"above \\(other)\").frame(height: 100)\n            {list}\n            \
         Text(\"below\").frame(height: 60)\n        }}\n    }}.contentAnimation(.easeOut(0.2))\n}}\n"
    )
}

struct Fading {
    view: View,
    data: Shared,
    list: u64,
    owned: bool,
    next: i64,
    now: f64,
    keys: HashMap<u64, i64>,
    gone: HashSet<u64>,
    unseen: HashSet<i64>,
    taken: usize,
    pushed: bool,
    restated: bool,
    log: Vec<String>,
}

impl Fading {
    fn chats(&self) -> Option<u32> {
        let items = self.view.items();
        (0..).take_while(|&i| items.has(i)).find(|&i| items.lazy(i).is_some() && self.row_of(i).is_none())
    }

    fn open(source: &str, owned: bool, len: i64) -> Fading {
        let document = compiled(source);
        let data: Shared = Rc::default();
        let host = LongHost { data: Rc::clone(&data), revised: Rc::default() };
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(host));
        view.set_theme(theme(false));
        view.resize(400.0, 700.0, 1.0);
        data.borrow_mut().insert(1, (1..=len).collect());
        let mut fading = Fading {
            view,
            data,
            list: 1,
            owned,
            next: len,
            now: 1_750_000_000.0,
            keys: HashMap::new(),
            gone: HashSet::new(),
            unseen: HashSet::new(),
            taken: 0,
            pushed: false,
            restated: false,
            log: vec![format!("{len} rows{} in{source}", if owned { " in state" } else { "" })],
        };
        fading.give();
        for _ in 0..3 {
            fading.now += 1.0;
            fading.view.update(fading.now);
        }
        fading.follow();
        fading
    }

    fn rows(&self) -> Vec<i64> {
        self.data.borrow()[&self.list].clone()
    }

    fn give(&mut self) {
        let rows = self.rows();
        let value = if self.owned { state_rows(&rows) } else { long_value(self.list, rows.len(), 0) };
        let slot = self.view.slot("chats").unwrap();
        self.view.set(slot, value);
    }

    fn edit(&mut self, random: &mut Random) {
        let mut rows = self.rows();
        let built: Vec<u64> = {
            let items = self.view.items();
            self.chats().map_or(Vec::new(), |l| items.children(l).iter().map(|&r| items.row_index(r)).collect())
        };
        let seen: HashSet<i64> = built.iter().filter_map(|&i| rows.get(i as usize)).copied().collect();
        let near = |random: &mut Random, n: usize| match random.below(3) {
            0 if !built.is_empty() => (built[random.below(built.len())] as usize).min(n),
            1 => n - random.below(3).min(n),
            _ => random.below(n + 1),
        };
        let mut changes = Vec::new();
        let (last, mut lost_unseen) = (self.next, false);
        for _ in 0..1 + random.below(3) {
            let n = rows.len();
            let first = near(random, n);
            let (removed, added) = match random.below(5) {
                0 => (0, 1 + random.below(40)),
                1 => ((1 + random.below(4)).min(n - first), 0),
                2 => ((1 + random.below(3)).min(n - first), 1),
                _ if !self.owned => (usize::from(first < n), 0),
                _ => (0, 0),
            };
            if removed > 0 && added == 0 && random.below(3) > 0 && !self.owned {
                changes.push((first as u64, removed as u64, removed as u64));
                continue;
            }
            let is_unseen = rows[first..first + removed].iter().any(|key| !seen.contains(key));
            lost_unseen |= is_unseen;
            if is_unseen && removed == added {
                self.unseen.insert(self.next + 1);
            }
            self.taken += removed.saturating_sub(added);
            self.pushed |= added > removed;
            rows.splice(first..first + removed, self.next + 1..=self.next + added as i64);
            self.next += added as i64;
            changes.push((first as u64, removed as u64, added as u64));
        }
        if self.owned && lost_unseen {
            self.unseen.extend(last + 1..=self.next);
        }
        self.data.borrow_mut().insert(self.list, rows);
        self.log.push(format!("rows {changes:?}"));
        self.restated = true;
        if self.owned {
            self.give();
        } else {
            self.view.rows_changed(self.list, &changes).unwrap();
        }
    }

    fn come_between(&mut self, random: &mut Random) {
        let in_view = self.in_view();
        let (mut rows, mut changes) = (Vec::new(), Vec::new());
        for key in self.rows() {
            rows.push(key);
            let added = if in_view.contains(&key) { random.below(40) } else { 0 };
            if added > 0 {
                changes.push((rows.len() as u64, 0, added as u64));
                rows.extend(self.next + 1..=self.next + added as i64);
                self.next += added as i64;
            }
        }
        self.data.borrow_mut().insert(self.list, rows);
        self.log.push(format!("rows between {changes:?}"));
        if self.owned {
            self.give();
        } else {
            self.view.rows_changed(self.list, &changes).unwrap();
        }
    }

    fn scroll(&mut self, random: &mut Random) -> bool {
        let Some((s, id)) = the_scroll(&self.view) else { return false };
        let layout = self.view.layout().unwrap();
        let (e, at) = (layout.extent(s).unwrap(), layout.offset(s).unwrap() - layout.shift(s));
        let far = [40.0, 400.0, 3000.0, 1e6][random.below(4)];
        let to = (at + (random.below(2001) as f64 / 1000.0 - 1.0) * far).clamp(e.min, e.max);
        self.log.push(format!("scrolled {at} to {to}"));
        for _ in 0..1 + self.log.len() % 2 {
            self.view.scrolled(id, to, to);
        }
        to != at
    }

    fn row_of(&self, item: u32) -> Option<i64> {
        let items = self.view.items();
        let mut at = item;
        let mut key = None;
        while at != NO_ITEM {
            if items.is_row(at)
                && let Value::Int(id) = items.key(at)
            {
                key = Some(*id);
            }
            at = items.parent(at);
        }
        key
    }

    fn in_view(&mut self) -> HashSet<i64> {
        let entries = self.view.drawing().unwrap().entries().to_vec();
        let mut keys = HashSet::new();
        for e in entries {
            if !self.view.drawing().unwrap().leaving(&e)
                && let Some(key) = self.row_of(e.item)
                && let Some(corners) = self.view.corners(e.id, f64::INFINITY)
                && corners[2].1 > 0.0
                && corners[0].1 < 700.0
            {
                keys.insert(key);
            }
        }
        keys
    }

    fn follow(&mut self) -> (Vec<Entry>, Vec<i64>) {
        let drawing = self.view.drawing().unwrap();
        let leaving: Vec<u64> = drawing.entries().iter().filter(|e| drawing.leaving(e)).map(|e| e.id).collect();
        let left = leaving.iter().filter(|id| !self.gone.contains(id)).filter_map(|id| self.keys.get(id)).copied();
        let left = left.collect();
        let shown: Vec<Entry> = drawing.entries().iter().filter(|e| !drawing.leaving(e)).copied().collect();
        self.gone.extend(leaving);
        let keyed: Vec<(u64, i64)> = shown.iter().filter_map(|e| Some((e.id, self.row_of(e.item)?))).collect();
        self.keys.extend(keyed);
        (shown, left)
    }

    fn step(&mut self, before: &[i64], scrolled: bool, only_scrolled: bool) -> Result<(usize, usize), String> {
        let known: HashSet<u64> = self.keys.keys().copied().collect();
        let was: HashSet<i64> = before.iter().copied().collect();
        self.now += [0.016, 0.05, 1.0][self.log.len() % 3];
        self.view.update(self.now);
        while self.view.next_event().is_some() {}
        let (shown, left) = self.follow();
        let after: HashSet<i64> = self.rows().into_iter().collect();
        let motion = self.view.animations();
        let starts = |e: &Entry| motion.runs(e.item).iter().filter(|r| r.start >= self.now).count();
        let fresh: Vec<&Entry> =
            shown.iter().filter(|e| self.keys.contains_key(&e.id) && !known.contains(&e.id)).collect();
        let came: HashSet<i64> = fresh.iter().filter(|e| starts(e) > 0).map(|e| self.keys[&e.id]).collect();
        let (taken, restated) = (std::mem::take(&mut self.taken), std::mem::take(&mut self.restated));
        let known_came: Vec<i64> = came.iter().filter(|key| was.contains(key)).copied().collect();
        if scrolled && known_came.len() > taken {
            return Err(format!("rows {known_came:?} appear with an animation, and only {taken} made room for them"));
        }
        let mut quiet = fresh.iter().map(|e| self.keys[&e.id]).filter(|key| was.contains(key) && !came.contains(key));
        if restated
            && !scrolled
            && let Some(key) = quiet.next()
        {
            return Err(format!("row {key} comes up without a scroll, and appears without an animation"));
        }
        let pushed = std::mem::take(&mut self.pushed);
        if scrolled
            && !pushed
            && let Some(key) = left.iter().find(|key| after.contains(key))
        {
            return Err(format!("row {key} only scrolled out, and leaves with an animation"));
        }
        let mut new = fresh.iter().map(|e| self.keys[&e.id]).filter(|key| !was.contains(key));
        if let Some(key) = new.find(|key| !(came.contains(key) || scrolled && self.unseen.contains(key))) {
            return Err(format!("row {key} is new, and appears without an animation"));
        }
        if only_scrolled && let Some(e) = shown.iter().find(|e| known.contains(&e.id) && starts(e) > 0) {
            return Err(format!("row {} moves with an animation, and was only scrolled", self.keys[&e.id]));
        }
        Ok((came.len(), left.len()))
    }
}

#[test]
fn a_view_that_the_offset_shows_still_comes_with_an_animation() {
    let source = r#"
type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = []) {
    state scrolled = 0.0

    VStack(alignment: .center) {
        if scrolled > 500 { Text("top").frame(height: 30) }
        ScrollView(offset: $scrolled) { List { for c in chats key c.id { Text(c.text).frame(height: 50) } } }.frame(height: 600)
    }.justify(.center).contentAnimation(.easeOut(0.2))
}
"#;
    let mut fading = Fading::open(source, false, 2000);
    let (_, id) = the_scroll(&fading.view).unwrap();
    for (to, shows) in [(400.0, false), (2000.0, true)] {
        fading.now += 1.0;
        fading.view.scrolled(id, to, to);
        fading.view.update(fading.now);
        let (drawing, motion) = (fading.view.drawing().unwrap(), fading.view.animations());
        let moving: Vec<&Entry> = drawing.entries().iter().filter(|e| !motion.runs(e.item).is_empty()).collect();
        let is_top = |e: &&Entry| matches!(&drawing.look(e).content, Content::Text(t) if &*t.runs[0].text == "top");
        assert_eq!(moving.iter().any(is_top), shows, "at {to}");
        assert!(moving.iter().all(|e| fading.row_of(e.item).is_none()), "a row moves at {to}");
    }
}

const ROWS_COME_UP: &str = r#"
type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], open: bool = true, height: number = 100) {
    state scrolled = 0.0

    VStack(alignment: .center) {
        ScrollView(offset: $scrolled) {
            VStack(alignment: .center) {
                if open { Rectangle().frame(height: 900) }
                List { for c in chats key c.id { Text(c.text).frame(height: 50) } }
            }
        }.frame(height: 500)
        ScrollView { List { for n in range(200) { Text("other \(n)").frame(height: 50) } } }.frame(height: height)
    }.justify(.center).contentAnimation(.easeOut(0.2))
}
"#;

fn rows_that_come(fading: &Fading, known: &HashSet<u64>) -> (usize, usize) {
    let (drawing, motion) = (fading.view.drawing().unwrap(), fading.view.animations());
    let fresh = drawing.entries().iter().filter(|e| !known.contains(&e.id) && !drawing.leaving(e));
    let fresh: Vec<&Entry> = fresh.filter(|e| fading.row_of(e.item).is_some()).collect();
    let animated = fresh.iter().filter(|e| motion.runs(e.item).iter().any(|r| r.start >= fading.now)).count();
    (animated, fresh.len() - animated)
}

#[test]
fn rows_that_come_up_because_others_went_come_with_an_animation() {
    let filtered = |every: i64| (1..=2000).filter(move |key| key % every == 0).collect::<Vec<i64>>();
    let without = |count: i64| (1..=45).chain(46 + count..=2000).collect::<Vec<i64>>();
    let cases = [
        ("one row in 40 stays", filtered(40), None),
        ("one row in 3 stays", filtered(3), None),
        ("15 rows go", without(15), None),
        ("30 rows go", without(30), None),
        ("100 rows go", without(100), None),
        ("as many other rows", (5001..=7000).collect(), Some(0.0)),
        ("fewer other rows", (5001..=6000).collect(), Some(0.0)),
    ];
    for (what, rows, to) in cases {
        for (owned, by) in [(false, 0.0), (false, 1.0), (true, 0.0), (true, 1.0)] {
            let mut fading = Fading::open(ROWS_COME_UP, owned, 2000);
            let id = the_scroll(&fading.view).unwrap().1;
            for _ in 0..2 {
                fading.now += 1.0;
                fading.view.scrolled(id, 3000.0, 3000.0);
                fading.view.update(fading.now);
            }
            let known: HashSet<u64> = fading.view.drawing().unwrap().entries().iter().map(|e| e.id).collect();
            let before = fading.data.borrow_mut().insert(1, rows.clone()).unwrap();
            if owned {
                fading.give();
            } else {
                let mut changes = Vec::new();
                let mut at = 0;
                let stays = |key: &i64| rows.binary_search(key).is_ok();
                for run in before.chunk_by(|a, b| stays(a) == stays(b)) {
                    let added = if to.is_some() { rows.len() } else { 0 };
                    if stays(&run[0]) {
                        at += run.len()
                    } else {
                        changes.push((at as u64, run.len() as u64, added as u64))
                    }
                }
                fading.view.rows_changed(1, &changes).unwrap();
            }
            if by > 0.0 {
                let to = to.unwrap_or(3000.0 + by);
                fading.view.scrolled(id, to, to);
            }
            fading.now += 0.016;
            fading.view.update(fading.now);
            let (animated, at_once) = rows_that_come(&fading, &known);
            assert!(animated >= 8 && at_once == 0, "{what}, {owned}, {by}: {animated} fade in, {at_once} come at once");
        }
    }
}

const HEADED_ROWS: &str = r#"
type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = []) {
    state scrolled = 0.0

    VStack(alignment: .center) {
        ScrollView(offset: $scrolled) {
            List {
                for c in chats key c.id {
                    if c.head { Text("head").frame(height: 50).sticky() } else { Text(c.text).frame(height: 50) }
                }
            }
        }.frame(height: 200)
    }.justify(.center).contentAnimation(.easeOut(0.2))
}
"#;

#[test]
fn rows_that_leave_because_others_came_go_with_an_animation() {
    for (owned, by) in [(false, 0.0), (false, 1.0), (true, 0.0), (true, 1.0)] {
        let mut fading = Fading::open(HEADED_ROWS, owned, 20);
        let (scroll, id) = the_scroll(&fading.view).unwrap();
        fading.now += 1.0;
        fading.view.scrolled(id, 300.0, 300.0);
        fading.view.update(fading.now);
        fading.follow();
        let rows = on_screen(&fading.view, scroll);
        let was: Vec<i64> = rows.iter().filter(|r| r.1 >= 0.0 && r.1 < 200.0).map(|r| r.0).collect();
        assert_eq!(was, [7, 8, 9, 10]);
        let all = (1..=20).flat_map(|key| std::iter::once(key).chain(key * 1000..key * 1000 + 40)).collect();
        fading.data.borrow_mut().insert(1, all);
        if owned {
            fading.give();
        } else {
            let changes: Vec<(u64, u64, u64)> = (0..20).map(|k| (k * 41 + 1, 0, 40)).collect();
            fading.view.rows_changed(1, &changes).unwrap();
        }
        fading.view.scrolled(id, 300.0 + by, 300.0 + by);
        fading.now += 0.016;
        fading.view.update(fading.now);
        let (shown, left) = fading.follow();
        let stays = |key: &i64| shown.iter().any(|e| fading.row_of(e.item) == Some(*key));
        let gone: Vec<i64> = was.into_iter().filter(|key| !stays(key)).collect();
        assert!(gone.len() >= 3, "{owned}, {by}: {gone:?}");
        assert!(gone.iter().all(|key| left.contains(key)), "{owned}, {by}: {left:?} fade out of {gone:?}");
    }
}

#[test]
fn a_heading_that_a_new_one_replaces_goes_with_an_animation() {
    for (added, by) in [(true, 0.0), (true, 1.0), (false, 1.0), (false, 400.0)] {
        let mut fading = Fading::open(HEADED_ROWS, false, 2000);
        let id = the_scroll(&fading.view).unwrap().1;
        let at = 479.0 * 50.0;
        fading.now += 1.0;
        fading.view.scrolled(id, at, at);
        fading.view.update(fading.now);
        fading.follow();
        let heading = |fading: &Fading| {
            let index = fading.view.items().header(fading.chats().unwrap()).unwrap();
            fading.rows()[index as usize]
        };
        assert_eq!(heading(&fading), 460);
        if added {
            fading.data.borrow_mut().get_mut(&1).unwrap().insert(470, 23_000);
            fading.view.rows_changed(1, &[(470, 0, 1)]).unwrap();
        }
        fading.view.scrolled(id, at + by, at + by);
        fading.now += 0.016;
        fading.view.update(fading.now);
        let (_, left) = fading.follow();
        let now = if added {
            23_000
        } else if by > 100.0 {
            483
        } else {
            460
        };
        assert_eq!(heading(&fading), now, "{added}, {by}");
        assert_eq!(left, if added { vec![460] } else { Vec::new() }, "{added}, {by}");
    }
}

#[test]
fn a_heading_goes_at_once_only_when_the_scroll_alone_takes_it() {
    for (added, to, stays) in [
        (1200, None, false),
        (1200, Some(1021), false),
        (900, Some(1021), true),
        (0, Some(1900), true),
        (0, Some(2100), false),
        (0, Some(500), false),
    ] {
        let mut fading = Fading::open(HEADED_ROWS, false, 0);
        let id = the_scroll(&fading.view).unwrap().1;
        let rows = |from: i64, count: i64| (from..from + count).map(|k| k * 23 + 1);
        fading.data.borrow_mut().insert(1, rows(0, 1000).chain([23]).chain(rows(1000, 2000)).collect());
        fading.view.rows_changed(1, &[(0, 0, 3001)]).unwrap();
        for _ in 0..2 {
            fading.now += 1.0;
            fading.view.update(fading.now);
            fading.view.scrolled(id, 1020.0 * 50.0, 1020.0 * 50.0);
        }
        fading.now += 1.0;
        fading.view.update(fading.now);
        fading.follow();
        let chats = fading.chats().unwrap();
        assert_eq!(fading.view.items().header(chats), Some(1000));
        if let Some(to) = to {
            fading.view.scrolled(id, to as f64 * 50.0, to as f64 * 50.0);
        }
        if added > 0 {
            fading.data.borrow_mut().get_mut(&1).unwrap().splice(1010..1010, rows(3000, added));
            fading.view.rows_changed(1, &[(1010, 0, added as u64)]).unwrap();
        }
        fading.now += 0.016;
        fading.view.update(fading.now);
        let (_, left) = fading.follow();
        assert_eq!(fading.view.items().header(chats), stays.then_some(1000), "{added}, {to:?}");
        assert_eq!(left.contains(&23), added > 0 && !stays, "{added}, {to:?}");
    }
}

#[test]
fn rows_that_come_up_without_a_scroll_come_with_an_animation() {
    for (what, slot, value, beside) in [
        ("a section above closes", "open", Value::Bool(false), false),
        ("the list gets higher while the other one scrolls", "height", Value::Int(400), true),
    ] {
        let mut fading = Fading::open(ROWS_COME_UP, false, 2000);
        let id = the_scroll(&fading.view).unwrap().1;
        for to in [100.0, 200.0] {
            fading.now += 1.0;
            fading.view.scrolled(id, to, to);
            fading.view.update(fading.now);
        }
        let known: HashSet<u64> = fading.view.drawing().unwrap().entries().iter().map(|e| e.id).collect();
        let slot = fading.view.slot(slot).unwrap();
        fading.view.set(slot, value);
        let to = if beside { 201.0 } else { 200.0 };
        fading.view.scrolled(id, to, to);
        fading.now += 0.016;
        fading.view.update(fading.now);
        let (animated, at_once) = rows_that_come(&fading, &known);
        assert!(animated >= 10 && at_once == 0, "{what}: {animated} fade in, {at_once} come at once");
    }
}

#[test]
fn a_replaced_row_comes_with_an_animation_after_the_list_changed_twice() {
    let source = r#"
type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], open: bool = false) {
    state scrolled = 0.0
    state size = Frame(width: 0, height: 0)

    VStack(alignment: .center) {
        let shown = size.height > 40 ? [Chat(id: 9000, head: false, text: "first")] + chats : chats
        Text("head").frame(height: open ? 60 : 20).geometry($size)
        ScrollView(offset: $scrolled) {
            List { for c in shown key c.id { Text(c.text).frame(height: 50) } }
        }.frame(height: shown.count() > chats.count() ? 600 : 200)
    }.justify(.center).contentAnimation(.easeOut(0.2))
}
"#;
    let mut fading = Fading::open(source, true, 200);
    let id = the_scroll(&fading.view).unwrap().1;
    for _ in 0..2 {
        fading.now += 1.0;
        fading.view.scrolled(id, 3000.0, 3000.0);
        fading.view.update(fading.now);
        fading.follow();
    }
    let known: HashSet<u64> = fading.view.drawing().unwrap().entries().iter().map(|e| e.id).collect();
    let last = fading.keys.iter().filter(|(id, _)| known.contains(id)).map(|(_, &key)| key).max().unwrap();
    {
        let mut data = fading.data.borrow_mut();
        let rows = data.get_mut(&1).unwrap();
        rows[last as usize - 1] = 8000;
        rows.insert(0, 7000);
    }
    fading.give();
    let open = fading.view.slot("open").unwrap();
    fading.view.set(open, Value::Bool(true));
    fading.view.scrolled(id, 2800.0, 2800.0);
    fading.now += 0.016;
    fading.view.update(fading.now);
    let (shown, _) = fading.follow();
    let motion = fading.view.animations();
    let fades = |e: &&Entry| motion.runs(e.item).iter().any(|r| r.start >= fading.now);
    let fresh = shown.iter().filter(|e| fading.keys.contains_key(&e.id) && !known.contains(&e.id));
    let (animated, at_once): (Vec<&Entry>, Vec<&Entry>) = fresh.partition(fades);
    assert_eq!(animated.iter().map(|e| fading.keys[&e.id]).collect::<Vec<i64>>(), [8000]);
    assert!(at_once.len() >= 3, "{} rows come at once", at_once.len());
}

#[test]
fn a_row_that_scrolled_in_leaves_with_an_animation() {
    for owned in [false, true] {
        let mut fading = Fading::open(ROWS_COME_UP, owned, 2000);
        let id = the_scroll(&fading.view).unwrap().1;
        fading.now += 1.0;
        fading.view.scrolled(id, 3000.0, 3000.0);
        fading.view.update(fading.now);
        fading.follow();
        fading.data.borrow_mut().get_mut(&1).unwrap().remove(45);
        if owned {
            fading.give();
        } else {
            fading.view.rows_changed(1, &[(45, 1, 0)]).unwrap();
        }
        fading.now += 1.0;
        fading.view.update(fading.now);
        assert_eq!(fading.follow().1, [46], "in state: {owned}");
    }
}

fn moves(fading: &Fading, text: &str) -> Vec<([f64; 4], [f64; 4])> {
    let (drawing, motion) = (fading.view.drawing().unwrap(), fading.view.animations());
    let is_text = |e: &&Entry| matches!(&drawing.look(e).content, Content::Text(t) if &*t.runs[0].text == text);
    let entry = drawing.entries().iter().find(is_text).unwrap();
    let runs = motion.runs(entry.item);
    runs.iter().filter(|r| r.start >= fading.now && r.property == FRAME).map(|r| (r.from, r.to)).collect()
}

#[test]
fn a_text_that_changes_with_a_transition_moves_what_is_beside_it() {
    for transition in [".push", ".fade"] {
        let source = format!(
            r#"
{CHAT}
component Page(chats: [Chat] = [], n: int = 9) {{
    state scrolled = 0.0

    VStack {{
        HStack {{ Text("\(n)").textTransition({transition}); Text("beside") }}
        ScrollView(offset: $scrolled) {{ List {{ for c in chats key c.id {{ Text(c.text).frame(height: 50) }} }} }}.frame(height: 600)
    }}.justify(.center).contentAnimation(.easeOut(0.2))
}}
"#
        );
        for scrolls in [false, true] {
            let mut fading = Fading::open(&source, false, 200);
            let (slot, id) = (fading.view.slot("n").unwrap(), the_scroll(&fading.view).unwrap().1);
            fading.view.set(slot, Value::Int(1000));
            if scrolls {
                fading.view.scrolled(id, 60.0, 60.0);
            }
            fading.now += 1.0;
            fading.view.update(fading.now);
            let moved = moves(&fading, "beside");
            assert!(matches!(&moved[..], [(from, to)] if to[0] > from[0]), "{transition}, {scrolls}: {moved:?}");
        }
    }
}

#[test]
fn a_change_right_after_a_scroll_moves_views_from_where_they_are() {
    let source = r#"
type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], more: bool = false) {
    state scrolled = 0.0

    VStack {
        Text("title").frame(height: 100 - scrolled / 4)
        if more { Text("more").frame(height: 30) }
        Text("under").frame(height: 20)
        ScrollView(offset: $scrolled) { List { for c in chats key c.id { Text(c.text).frame(height: 50) } } }
    }.justify(.center).contentAnimation(.easeOut(0.2))
}
"#;
    for wait in [0.016, 0.1, 1.0] {
        let mut fading = Fading::open(source, false, 200);
        let id = the_scroll(&fading.view).unwrap().1;
        for step in 1..=20 {
            fading.now += 0.016;
            fading.view.scrolled(id, f64::from(step * 10), f64::from(step * 10));
            fading.view.update(fading.now);
            assert_eq!(moves(&fading, "under"), [], "step {step}");
        }
        let more = fading.view.slot("more").unwrap();
        fading.view.set(more, Value::Bool(true));
        fading.now += wait;
        fading.view.update(fading.now);
        let moved = moves(&fading, "under");
        assert!(matches!(&moved[..], [(from, to)] if (from[1], to[1]) == (50.0, 80.0)), "after {wait}: {moved:?}");
    }
}

#[test]
fn rows_loaded_during_a_scroll_come_with_an_animation_only_when_they_are_added() {
    for (threshold, comes) in [(300, true), (2500, false)] {
        let source = format!(
            r#"
{CHAT}
component Page(chats: [Chat] = []) {{
    state loading = false
    state scrolled = 0.0

    ScrollView(offset: $scrolled) {{
        List {{ for c in chats key c.id {{ Text(c.text).frame(height: 50) }} }}
    }}
    .onLoadMore(within: {threshold}, when: !loading) {{ loading = true }}
    .contentAnimation(.easeOut(0.2))
}}
"#
        );
        let mut fading = Fading::open(&source, false, 60);
        let (loading, id) = (fading.view.slot("loading").unwrap(), the_scroll(&fading.view).unwrap().1);
        let (mut waited, mut loaded, mut came) = (0, 0, 0);
        for step in 1..=160 {
            let before = fading.rows();
            waited = if fading.view.slots()[loading] == Value::Bool(true) { waited + 1 } else { 0 };
            let adds = waited == 4 && loaded < 3;
            if adds {
                let n = before.len() as i64;
                fading.data.borrow_mut().get_mut(&1).unwrap().extend(n + 1..=n + 40);
                fading.view.rows_changed(1, &[(n as u64, 0, 40)]).unwrap();
                fading.view.set(loading, Value::Bool(false));
                loaded += 1;
            }
            fading.view.scrolled(id, f64::from(step * 40), f64::from(step * 40));
            fading.log.push(String::new());
            let (c, _) = fading.step(&before, true, true).unwrap_or_else(|e| panic!("step {step}, {threshold}: {e}"));
            assert!(adds || c == 0, "step {step}, {threshold}: {c} rows come, and none was added");
            came += c;
        }
        assert_eq!((loaded, came > 0), (3, comes), "threshold {threshold}, {came} rows came");
        assert!(
            fading.keys.values().any(|&key| key > 160),
            "threshold {threshold}: the rows added last came into view"
        );
    }
}

#[test]
fn rows_that_only_scroll_never_come_or_go_with_an_animation() {
    let rounds: usize = std::env::var("LOOM_FADED_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(24);
    let from: u64 = std::env::var("LOOM_FADED_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let (mut came, mut left, mut faults) = (0, 0, Vec::new());
    for seed in from..from + rounds as u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let list = FADING_LISTS[random.below(FADING_LISTS.len())];
        let offset = ["(offset: $scrolled)", ""][random.below(4) / 3];
        let above = ["", "if scrolled > 500 { Text(\"top\").frame(height: 30) }"][random.below(2)];
        let source = fading_page(offset, above, list);
        let mut fading = Fading::open(&source, random.below(3) == 0, [0, 5, 60, 2000][random.below(4)]);
        for step in 0..40 {
            let before = fading.rows();
            let turn = random.below(10);
            let scrolled = turn < 8 && fading.scroll(&mut random);
            if turn > 5 {
                fading.edit(&mut random);
            }
            if turn == 5 {
                let slot = fading.view.slot("other").unwrap();
                fading.view.set(slot, Value::Int(step));
                fading.restated = true;
                fading.log.push(format!("other {step}"));
            }
            let only_scrolled = turn < 5 && above.is_empty();
            match fading.step(&before, scrolled, only_scrolled) {
                Ok((c, l)) => (came, left) = (came + c, left + l),
                Err(fault) => {
                    faults.push(format!("seed {seed}, step {step}: {fault}\n{}", fading.log.join("\n")));
                    break;
                }
            }
        }
    }
    assert!(faults.is_empty(), "{} of {rounds}\n{}", faults.len(), faults[0]);
    assert!(came > rounds && left > rounds / 2, "{came} rows came and {left} left");
}

#[test]
fn rows_go_at_once_only_when_the_scroll_alone_takes_them_out_of_view() {
    let rounds: u64 = std::env::var("LOOM_GONE_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
    let from: u64 = std::env::var("LOOM_GONE_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(200);
    let (mut faded, mut scrolled_too, mut at_once) = (0, 0, 0);
    for seed in (from..from + rounds).chain([60545]) {
        let seeded = || Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut random = seeded();
        let source = fading_page("(offset: $scrolled)", "", FADING_LISTS[random.below(FADING_LISTS.len())]);
        let (owned, len, steps) = (random.below(3) == 0, [5, 60, 2000][random.below(3)], random.below(5));
        let mut pages = [Fading::open(&source, owned, len), Fading::open(&source, owned, len)];
        for fading in &mut pages {
            let mut random = seeded();
            for _ in 0..steps {
                fading.scroll(&mut random);
                if random.below(4) == 0 {
                    fading.edit(&mut random);
                }
                fading.now += 1.0;
                fading.view.update(fading.now);
                while fading.view.next_event().is_some() {}
            }
            fading.now += 1.0;
            fading.view.update(fading.now);
            fading.follow();
            fading.scroll(&mut random);
        }
        let [fading, only_scrolled] = &mut pages;
        let rows = |f: &Fading, entries: &[Entry]| -> HashSet<i64> {
            entries.iter().filter_map(|e| f.row_of(e.item)).collect()
        };
        let drawn = fading.follow().0;
        let was = rows(fading, &drawn);
        for _ in 0..random.below(3) {
            fading.edit(&mut random);
        }
        if random.below(2) == 0 {
            fading.come_between(&mut random);
        }
        fading.now += 0.016;
        fading.view.update(fading.now);
        only_scrolled.now += 0.016;
        only_scrolled.view.update(only_scrolled.now);
        let (shown, left) = fading.follow();
        let (now, listed) = (rows(fading, &shown), fading.rows());
        let drawn = only_scrolled.follow().0;
        let (alone, in_view) = (rows(only_scrolled, &drawn), only_scrolled.in_view());
        for key in listed.iter().filter(|key| was.contains(key) && !now.contains(key)) {
            if left.contains(key) {
                faded += 1;
                scrolled_too += usize::from(!alone.contains(key));
            } else {
                at_once += 1;
                let log = fading.log.join("\n");
                assert!(!in_view.contains(key), "seed {seed}: row {key} goes at once, and only others came\n{log}");
            }
        }
    }
    assert!(faded as u64 > rounds / 2 && at_once as u64 > rounds, "{faded} fade out and {at_once} go at once");
    assert!(scrolled_too * 10 <= faded, "the scroll alone takes {scrolled_too} of the {faded} that fade out");
}

const DRAGGED_PAGES: [&str; 4] = [
    r#"extern library api {
    async func confirm(title: string, text: string) -> bool
}

type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], gap: int = 0) {
    event moved(key: int, before: int?)

    ScrollView {
        List(spacing: gap) {
            for c in chats key c.id {
                if c.head {
                    Text("head \(c.id)").frame(height: 24).sticky().id("r\(c.id)")
                } else {
                    Text("row \(c.id) \(c.text)").movable(c.id % 17 != 0).id("r\(c.id)")
                }
            }.onMove { e =>
                emit moved(e.key, e.before)
                let done = await api.confirm("", "")
            }
        }.id("list")
    }
}
"#,
    r#"extern library api {
    async func confirm(title: string, text: string) -> bool
}

type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], gap: int = 2) {
    event moved(key: int, before: int?)

    ScrollView(anchor: .end) {
        List(spacing: gap) {
            for c in chats key c.id {
                Text("\(c.text) \(c.id)").movable(!c.head).id("r\(c.id)")
            }.onMove { e =>
                emit moved(e.key, e.before)
                let done = await api.confirm("", "")
            }
        }.id("list")
    }
}
"#,
    r#"extern library api {
    async func confirm(title: string, text: string) -> bool
}

type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], gap: int = 4) {
    event moved(key: int, before: int?)

    ScrollView {
        VStack(alignment: .center) {
            Text("above the list").frame(height: 120)
            List(spacing: gap) {
                for c in chats key c.id {
                    if c.head {
                        Text("head \(c.id)").frame(height: 30).sticky()
                    } else {
                        Text("row \(c.text)").frame(height: 20 + c.id % 5 * 9).id("r\(c.id)")
                    }
                }.onMove { e =>
                    emit moved(e.key, e.before)
                    let done = await api.confirm("", "")
                }
            }.id("list")
            Text("below the list").frame(height: 300)
        }
    }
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

fn places(rows: &[i64], moved: &[Value]) -> Option<(u64, u64)> {
    let place = |key: &Value| rows.iter().position(|&id| *key == Value::Int(id));
    let from = place(&moved[0])?;
    let next = if moved[1] == Value::Null { rows.len() } else { place(&moved[1])? };
    Some((from as u64, if next > from { next - 1 } else { next } as u64))
}

fn old_places(moved: &[Value]) -> Option<(u64, u64)> {
    Some((moved[0].as_int()? as u64, moved[1].as_int()? as u64))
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
        if items.lazy(at).is_some_and(|l| l.id == list || list == u64::MAX) {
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
    let mut random = Random(0xD1B5_4A32_D192_ED03);
    let (mut checked, mut dropped, mut taken, mut followed, mut kept, mut stayed) = (0, 0, 0, 0, 0, 0);
    let mut waited = 0;
    for round in 0..rounds {
        for (p, source) in DRAGGED_PAGES.iter().enumerate() {
            let is_old = p == 3;
            let document = if is_old { old_compiled(source) } else { compiled(source) };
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
            let shown_list = if owned { u64::MAX } else { list };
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
            let mut waits = false;
            for step in 0..80 {
                let len = data.borrow()[&list].len();
                let mut changes: Vec<(u64, u64, u64)> = Vec::new();
                let mut still = None;
                let above = the_order(&view, shown_list).filter(|o| o.to > 0).map(|o| {
                    let rows = &data.borrow()[&list];
                    (rows[o.listed(o.to - 1) as usize], rows[o.from as usize], o.from, o.listed(o.to - 1))
                });
                let before = dropped;
                match if waits { 6 } else { random.below(13) } {
                    0..=3 if dragged.is_none() && !built_rows(&view, shown_list).is_empty() => {
                        let built = built_ids(&view, shown_list);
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
                            Err(if p >= 2 && rows[shown as usize] % 23 == 0 {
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
                        if p >= 2 && fixed(p, id, revision(id)) {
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
                            let said = if is_old { old_places(&said) } else { places(&rows, &said) };
                            assert_eq!(said, Some((shown, to)), "{}", log.join("\n"));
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
                        if let Some(order) = the_order(&view, shown_list)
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
                waits = dropped > before && random.below(2) == 0;
                if waits {
                    log.push("not yet updated".into());
                    waited += 1;
                    continue;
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
                    && the_order(&view, shown_list).is_some()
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
                if let Some(d) = &dragged
                    && let Some(o) = the_order(&view, u64::MAX)
                    && rows.get(o.from as usize) != Some(&d.id)
                {
                    panic!("step {step}: the order {o:?} moves another row than {}\n{}", d.id, log.join("\n"));
                }
                let untouched =
                    |i: u64| moved_by(&changes, i).is_some() && !changes.iter().any(|c| c.0 == i && c.1 == 1);
                if let Some((a, id, from, at)) = above
                    && let Some(o) = the_order(&view, shown_list)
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
            && waited > rounds
            && dropped > rounds
            && taken > rounds / 2
            && followed > rounds / 2
            && kept > rounds
            && stayed > rounds
    );
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    App,
    State,
    Handler,
}

struct Pointed {
    name: &'static str,
    page: &'static str,
    source: Source,
    is_old: bool,
    sticky: bool,
    empty: i64,
    above: bool,
    below: bool,
    room: Option<(f64, f64)>,
}

const POINTED: [Pointed; 14] = [
    Pointed {
        name: "a list of the app",
        page: r#"
    ScrollView {
        List(spacing: gap) {
            for c in chats key c.id {
                Text("row \(c.text)").movable(!(heads && c.head || c.id % every == 0 || c.id == locked))
            }.onMove { e =>
                emit moved(e.key, e.before, e.key)
                let done = await api.confirm("", "")
            }
        }
    }
"#,
        source: Source::App,
        is_old: false,
        sticky: false,
        empty: 0,
        above: false,
        below: false,
        room: Some((0.0, 0.0)),
    },
    Pointed {
        name: "a list of the app with others below",
        page: r#"
    let closed = locked > 0 ? locked : -1
    ScrollView {
        List(spacing: gap) {
            for c in tab == 0 ? chats : others key c.id {
                Text("row").frame(height: 20 + c.id % 4 * 9)
                    .movable(!(heads && c.head || c.id % every == 0 || closed > 0 && c.id == closed))
            }.onMove { e =>
                emit moved(e.key, e.before, e.key)
                let done = await api.confirm("", "")
            }
            for o in range(400) { Text("other").frame(height: 30) }
        }
    }
"#,
        source: Source::App,
        is_old: false,
        sticky: false,
        empty: 0,
        above: false,
        below: true,
        room: Some((0.0, 0.0)),
    },
    Pointed {
        name: "a list of the app with rows that draw nothing",
        page: r#"
    ScrollView {
        List {
            for o in range(100) { Text("other").frame(height: 30) }
            for c in tab == 0 ? chats : others key c.id {
                if c.id % 3 != 0 {
                    Text("row").frame(height: 24 + gap)
                        .movable(!(heads && c.head || c.id % every == 0 || c.id == locked))
                }
                if c.id < 0 { Text("never") }
            }.onMove { e => emit moved(e.key, e.before, e.key) }
        }
    }
"#,
        source: Source::App,
        is_old: false,
        sticky: false,
        empty: 3,
        above: true,
        below: false,
        room: Some((0.0, 0.0)),
    },
    Pointed {
        name: "a list behind lets",
        page: r#"
    let shown = tab == 0 ? chats : others
    let closed = locked > 0 ? locked : -1
    ScrollView {
        List(spacing: gap) {
            for c in shown key c.id {
                let still = closed > 0 && c.id == closed
                if c.id % 5 != 0 {
                    Text("row \(c.text)")
                        .movable(!(heads && c.head || c.id % every == 0 || still))
                        .opacity(still ? 0.5 : 1)
                }
                if c.id < 0 { Text("never") }
            }.onMove { e =>
                emit moved(e.key, e.before, shown.findIndex(row => row.id == e.key))
                let done = await api.confirm("", "")
            }
        }
    }.opacity(shown.isEmpty() ? 0.5 : 1)
"#,
        source: Source::State,
        is_old: false,
        sticky: false,
        empty: 5,
        above: false,
        below: false,
        room: Some((0.0, 0.0)),
    },
    Pointed {
        name: "a stack in a loop",
        page: r#"
    ScrollView {
        VStack(alignment: .center) {
            for g in tab == 0 ? [Part(id: 1, rows: chats)] : [Part(id: 2, rows: []), Part(id: 1, rows: others)] key g.id {
                let closed = locked > 0 ? locked : -1
                Text("above").frame(height: 40)
                for c in g.rows key c.id {
                    if c.id % 4 != 0 {
                        Text("row").frame(height: 20 + c.id % 3 * 9 + gap)
                            .movable(!(heads && c.head || c.id % every == 0 || closed > 0 && c.id == closed))
                    }
                }.onMove { e =>
                    emit moved(e.key, e.before, g.rows.findIndex(row => row.id == e.key))
                    let done = await api.confirm("", "")
                }
            }
            for o in range(40) { Text("other").frame(height: 30) }
        }
    }
"#,
        source: Source::State,
        is_old: false,
        sticky: false,
        empty: 4,
        above: true,
        below: true,
        room: None,
    },
    Pointed {
        name: "a list of the app under a header",
        page: r#"
    ScrollView {
        VStack(alignment: .center) {
            Text("above").frame(height: 120)
            List(spacing: gap) {
                for c in chats key c.id {
                    if heads && c.head {
                        Text("head").frame(height: 30).sticky()
                    } else {
                        Text("row").frame(height: 20 + c.id % 5 * 9).movable(!(c.id % every == 0 || c.id == locked))
                    }
                }.onMove { e => emit moved(e.key, e.before, e.key) }
            }
            Text("below").frame(height: 300)
        }
    }
"#,
        source: Source::App,
        is_old: false,
        sticky: true,
        empty: 0,
        above: false,
        below: false,
        room: Some((120.0, 300.0)),
    },
    Pointed {
        name: "a list in state",
        page: r#"
    ScrollView(anchor: .end) {
        List(spacing: gap) {
            for c in chats key c.id {
                Text("row \(c.text)").movable(!(heads && c.head || c.id % every == 0 || c.id == locked))
            }.onMove { e =>
                emit moved(e.key, e.before, e.key)
                let done = await api.confirm("", "")
            }
        }
    }
"#,
        source: Source::State,
        is_old: false,
        sticky: false,
        empty: 0,
        above: false,
        below: false,
        room: Some((0.0, 0.0)),
    },
    Pointed {
        name: "a list the page moves",
        page: r#"
    ScrollView {
        List(spacing: gap) {
            for c in chats key c.id {
                Text("row").frame(height: 20 + c.id % 4 * 12)
                    .movable(!(heads && c.head || c.id % every == 0 || c.id == locked))
                    .onLongPress { emit held() }
            }.onMove { e =>
                emit moved(e.key, e.before, e.key)
                chats.move(
                    from: chats.findIndex(row => row.id == e.key),
                    before: e.before == nil ? chats.count() : chats.findIndex(row => row.id == e.before)
                )
            }
        }
    }
"#,
        source: Source::Handler,
        is_old: false,
        sticky: false,
        empty: 0,
        above: false,
        below: false,
        room: Some((0.0, 0.0)),
    },
    Pointed {
        name: "a list that an old page moves",
        page: r#"
    ScrollView {
        List(spacing: gap) {
            for c in chats key c.id {
                Text(lifted ? "up" : "row").frame(height: 20 + c.id % 4 * 12)
                    .moveDisabled(heads && c.head || c.id % every == 0 || c.id == locked)
                    .onLongPress { emit("held") }
            }.onMove {
                emit("moved", from, to)
                chats.move(from: from, to: to)
            }
        }
    }
"#,
        source: Source::Handler,
        is_old: true,
        sticky: false,
        empty: 0,
        above: false,
        below: false,
        room: Some((0.0, 0.0)),
    },
    Pointed {
        name: "a stack in a scroll view",
        page: r#"
    ScrollView {
        VStack(alignment: .center) {
            Text("above").frame(height: 40)
            VStack(spacing: gap, alignment: .center) {
                for c in chats key c.id {
                    Text("row \(c.text)").movable(!(heads && c.head || c.id % every == 0 || c.id == locked))
                }.onMove { e =>
                    emit moved(e.key, e.before, e.key)
                    let done = await api.confirm("", "")
                }
            }
            Text("below").frame(height: 60)
        }
    }
"#,
        source: Source::State,
        is_old: false,
        sticky: false,
        empty: 0,
        above: false,
        below: false,
        room: Some((40.0, 60.0)),
    },
    Pointed {
        name: "rows directly in a scroll view",
        page: r#"
    ScrollView {
        for c in chats key c.id {
            let still = heads && c.head || c.id % every == 0 || c.id == locked
            Text("row").frame(height: 16 + c.id % 3 * 14 + gap).movable(!still).opacity(still ? 0.5 : 1)
        }.onMove { e =>
            emit moved(e.key, e.before, e.key)
            let done = await api.confirm("", "")
        }
    }
"#,
        source: Source::State,
        is_old: false,
        sticky: false,
        empty: 0,
        above: false,
        below: false,
        room: Some((0.0, 0.0)),
    },
    Pointed {
        name: "a stack that doesn't scroll",
        page: r#"
    VStack(spacing: gap, alignment: .center) {
        for c in chats key c.id {
            Text("row").frame(height: 10 + c.id % 3 * 8)
                .movable(!(heads && c.head || c.id % every == 0 || c.id == locked))
        }.onMove { e =>
            emit moved(e.key, e.before, e.key)
            chats.move(
                    from: chats.findIndex(row => row.id == e.key),
                    before: e.before == nil ? chats.count() : chats.findIndex(row => row.id == e.before)
                )
        }
    }
"#,
        source: Source::Handler,
        is_old: false,
        sticky: false,
        empty: 0,
        above: false,
        below: false,
        room: None,
    },
    Pointed {
        name: "low and tall rows of the app",
        page: r#"
    ScrollView {
        VStack(alignment: .center) {
            Text("above").frame(height: 130)
            List(spacing: gap) {
                for c in chats key c.id {
                    Text("row").frame(height: [24, 40, 40, 100, 180, 300, 33][c.id % 7])
                        .movable(!(heads && c.head || c.id % every == 0 || c.id == locked))
                }.onMove { e => emit moved(e.key, e.before, e.key) }
            }
            Text("below").frame(height: 170)
        }
    }
"#,
        source: Source::App,
        is_old: false,
        sticky: false,
        empty: 0,
        above: false,
        below: false,
        room: Some((130.0, 170.0)),
    },
    Pointed {
        name: "a stack of low and tall rows",
        page: r#"
    ScrollView {
        VStack(alignment: .center) {
            Text("above").frame(height: 130)
            VStack(spacing: gap, alignment: .center) {
                for c in chats key c.id {
                    Text("row").frame(height: [24, 40, 40, 100, 180, 300, 33][c.id % 7])
                        .movable(!(heads && c.head || c.id % every == 0 || c.id == locked))
                }.onMove { e => emit moved(e.key, e.before, e.key) }
            }
            Text("below").frame(height: 170)
        }
    }
"#,
        source: Source::State,
        is_old: false,
        sticky: false,
        empty: 0,
        above: false,
        below: false,
        room: Some((130.0, 170.0)),
    },
];

fn framed(page: &Pointed, has_menu: bool) -> Document {
    let (given, own) = match page.source {
        Source::Handler => ("", "    state chats: [Chat] = []\n"),
        _ => ("chats: [Chat] = [], others: [Chat] = [], ", ""),
    };
    compiled(&format!(
        "extern library api {{ async func confirm(title: string, text: string) -> bool }}\n{CHAT}\
         type Part {{ id: int, rows: [Chat] }}\ncomponent Page({given}tab: int = 0, gap: int = 0, every: int = 17, \
         heads: bool = true, locked: int = 0, off: bool = false, shown: bool = true) {{\n{own}    \
         event moved(key: int, before: int?, row: int)\n    event held()\n    event menu()\n    \
         ZStack {{\n    if shown {{{}    }}\n}}{}.disabled(off)\n}}\n",
        page.page,
        if has_menu { ".onMenu { emit menu() }" } else { "" }
    ))
}

fn old_framed(page: &str, has_menu: bool) -> Document {
    old_compiled(&format!(
        "state chats = []\nstate tab = 0\nstate gap = 0\nstate every = 17\nstate heads = true\nstate locked = 0\n\
         state off = false\nstate shown = true\nZStack {{\n    if shown {{{page}    }}\n}}{}.disabled(off)\n",
        if has_menu { ".onMenu { emit(\"menu\") }" } else { "" }
    ))
}

const HAND: (f64, f64) = (400.0, 600.0);

#[derive(Clone, Debug)]
struct Laid {
    id: i64,
    index: u64,
    x: f64,
    top: f64,
    height: f64,
}

struct Laying {
    low: f64,
    high: f64,
    start: f64,
    end: f64,
    held: Option<(f64, f64)>,
    rows: Vec<Laid>,
}

impl Laying {
    fn touched(&self, top: f64, height: f64) -> Option<bool> {
        if top <= self.low && self.low <= self.start + 0.5 {
            Some(false)
        } else if top + height >= self.high && self.high >= self.end - 0.5 {
            Some(true)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Fixed {
    every: i64,
    heads: bool,
    locked: i64,
}

impl Fixed {
    fn has(&self, id: i64, revision: i64) -> bool {
        self.heads && (id % 23 == 0 || revision < 0) || id % self.every == 0 || id == self.locked
    }
}

struct Hold {
    id: i64,
    x: f64,
    y: f64,
    grab: f64,
    live: bool,
}

struct Landing {
    call: Option<u64>,
    done: bool,
    fixed: Fixed,
}

#[derive(Default)]
struct Tally {
    lifted: usize,
    moved: usize,
    placed: usize,
    ended: usize,
    checked: usize,
    gliding: usize,
    held: usize,
    touching: usize,
    rested: usize,
    kept: usize,
    menus: usize,
}

struct Reordering<'a> {
    page: &'a Pointed,
    random: Random,
    view: View,
    now: f64,
    list: u64,
    list_seen: u64,
    data: Shared,
    revised: Revised,
    seen: HashMap<i64, i64>,
    elsewhere: HashSet<i64>,
    edited: bool,
    resized: bool,
    fixed: Fixed,
    fixed_seen: Fixed,
    high: f64,
    off: bool,
    off_seen: bool,
    next: i64,
    shown: bool,
    glide: Option<(u64, f64, f64)>,
    ends: (f64, f64),
    on_the_way: bool,
    built: Vec<Value>,
    glided: bool,
    hold: Option<Hold>,
    dropped: Option<i64>,
    landing: Option<Landing>,
    said: Vec<(u64, u64)>,
    held_long: bool,
    hands: Random,
    kind: u32,
    kept: bool,
    has_menu: bool,
    menus: usize,
    pressed: (f64, f64),
    strayed: bool,
    log: Vec<String>,
    tally: Tally,
}

impl Reordering<'_> {
    fn open<'a>(page: &'a Pointed, seed: u64) -> Reordering<'a> {
        let mut random = Random(seed);
        let mut hands = Random(!seed | 1);
        let has_menu = hands.below(2) == 0;
        let document = if page.is_old { old_framed(page.page, has_menu) } else { framed(page, has_menu) };
        let data: Shared = Rc::default();
        let revised: Revised = Rc::default();
        let host = LongHost { data: Rc::clone(&data), revised: Rc::clone(&revised) };
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(host));
        view.set_theme(theme(false));
        let tall = page.name.contains("tall rows");
        let high = if tall { [120.0, 260.0, HAND.1][random.below(3)] } else { HAND.1 };
        view.resize(HAND.0, high, 1.0);
        let most = if page.name.starts_with("a stack that") {
            [2, 5, 9, 16]
        } else if tall || page.name.starts_with("a stack") || page.name.starts_with("rows") {
            [2, 12, 40, 60]
        } else {
            [2, 30, 400, 5000]
        };
        let len = most[random.below(4)];
        let every = [17, 7, i64::MAX][if tall { 2 } else { random.below(3) }];
        let heads = !tall && random.below(3) != 0;
        let list = 7;
        data.borrow_mut().insert(list, (1..=len).collect());
        let others = (1..=len + 3).filter(|i| page.source == Source::App || i % 7 != 0);
        data.borrow_mut().insert(list + 1, others.collect());
        let fixed = Fixed { every, heads, locked: 0 };
        let mut made = Reordering {
            page,
            random,
            view,
            now: 1_750_000_000.0,
            list,
            list_seen: list,
            data,
            revised,
            seen: HashMap::new(),
            elsewhere: HashSet::new(),
            edited: false,
            resized: false,
            fixed,
            fixed_seen: fixed,
            high,
            off: false,
            off_seen: false,
            next: len + 3,
            shown: true,
            glide: None,
            ends: (0.0, 0.0),
            on_the_way: false,
            built: Vec::new(),
            glided: false,
            hold: None,
            dropped: None,
            landing: None,
            said: Vec::new(),
            held_long: false,
            hands,
            kind: MOUSE,
            kept: false,
            has_menu,
            menus: 0,
            pressed: (0.0, 0.0),
            strayed: false,
            log: vec![format!("{}, {len} rows, every {every} fixed, heads {heads}, {high} high", page.name)],
            tally: Tally::default(),
        };
        made.set("every", Value::Int(every));
        made.set("heads", Value::Bool(heads));
        made.give();
        made
    }

    fn set(&mut self, name: &str, value: Value) {
        let slot = self.view.slot(name).unwrap();
        self.view.set(slot, value);
    }

    fn give(&mut self) {
        for (name, list) in [("chats", 7), ("others", 8)].into_iter().take(if self.swaps() { 2 } else { 1 }) {
            let value = if self.page.source == Source::App {
                long_value(list, self.data.borrow()[&list].len(), 0)
            } else {
                let revised = self.revised.borrow();
                let data = self.data.borrow();
                let rows = data[&list].iter().map(|id| revised_row(*id, revised.get(id).copied().unwrap_or(0)));
                Value::list(rows.collect())
            };
            self.set(name, value);
        }
    }

    fn rows(&self) -> Vec<i64> {
        self.data.borrow()[&self.list].clone()
    }

    fn holds(&self, id: i64, list: u64) -> bool {
        self.rows().contains(&id) && (self.page.source != Source::App || self.list == list)
    }

    fn is_empty(&self, id: i64) -> bool {
        self.page.empty != 0 && id % self.page.empty == 0
    }

    fn fixed_now(&self, id: i64) -> bool {
        !self.is_empty(id) && self.fixed.has(id, self.revised.borrow().get(&id).copied().unwrap_or(0))
    }

    fn fixed_seen(&self, id: i64) -> bool {
        !self.is_empty(id) && self.fixed_seen.has(id, self.seen.get(&id).copied().unwrap_or(0))
    }

    fn stops(&self, id: i64) -> bool {
        !self.is_empty(id) && self.fixed.has(id, self.seen.get(&id).copied().unwrap_or(0))
    }

    fn the_loop(&self) -> Option<u32> {
        let items = self.view.items();
        let rows = |at| items.lazy(at).map_or(items.children(at).len() as u64, |lazy| lazy.len);
        let mut stack = vec![items.root()];
        let mut found: Option<u32> = None;
        while let Some(at) = stack.pop() {
            if self.view.document().nodes[items.node(at) as usize].prop(PropKey::OnMove).is_none() {
                stack.extend(items.children(at));
            } else if found.is_none_or(|found| rows(at) > rows(found)) {
                found = Some(at);
            }
        }
        found
    }

    fn fix(&mut self) {
        let rows = self.rows();
        let held = self.hold.as_ref().and_then(|h| rows.iter().position(|&r| r == h.id));
        match self.random.below(6) {
            0 => self.fixed.locked = 0,
            1 => self.fixed.every = [17, 7, i64::MAX][self.random.below(3)],
            _ if rows.is_empty() => {}
            _ => {
                let near = held.unwrap_or_else(|| self.random.below(rows.len())) + self.random.below(13);
                self.fixed.locked = rows[near.saturating_sub(6).min(rows.len() - 1)];
            }
        }
        let Fixed { every, locked, .. } = self.fixed;
        self.log.push(format!("every {every} and {locked} fixed"));
        self.set("every", Value::Int(every));
        self.set("locked", Value::Int(locked));
    }

    fn swaps(&self) -> bool {
        self.page.page.contains("tab == 0")
    }

    fn row_said(&self, args: &[Value]) -> Option<i64> {
        let said = args.get(2)?.as_int()?;
        let is_place = !self.page.is_old && !self.page.page.contains("e.before, e.key)");
        if is_place { Some(self.rows().get(said as usize).copied().unwrap_or(-1)) } else { Some(said) }
    }

    fn swap(&mut self) {
        if self.swaps() {
            self.list = 15 - self.list;
            self.log.push(format!("list {}", self.list));
            self.set("tab", Value::Int(self.list as i64 - 7));
        }
    }

    fn laid(&self) -> Option<Laying> {
        let at = self.the_loop()?;
        let (items, layout, drawing) = (self.view.items(), self.view.layout()?, self.view.drawing()?);
        let entries = drawing.entries();
        let place = |mut p: u32| {
            let (mut x, mut y) = (0.0, 0.0);
            while p != u32::MAX {
                let frame = layout.exact_frame(entries[p as usize].item);
                (x, y) = (x + frame.x, y + frame.y);
                p = entries[p as usize].parent;
                if p != u32::MAX {
                    y -= layout.offset(entries[p as usize].item).unwrap_or(0.0);
                }
            }
            (x, y)
        };
        let mut found: HashMap<u32, (u32, Laid)> = HashMap::new();
        for (k, e) in entries.iter().enumerate() {
            let mut row = e.item;
            while row != u32::MAX && items.parent(row) != at {
                row = items.parent(row);
            }
            if row != u32::MAX && !drawing.leaving(e) {
                found.entry(row).or_insert_with(|| {
                    let ((x, top), frame) = (place(k as u32), layout.exact_frame(e.item));
                    let (id, index) = (items.key(row).as_int().unwrap(), items.row_index(row));
                    (e.parent, Laid { id, index, x: x + frame.width / 2.0, top, height: frame.height })
                });
            }
        }
        let rows: Vec<Laid> = items.children(at).iter().filter_map(|r| found.get(r).map(|f| f.1.clone())).collect();
        let around = found.values().next()?.0;
        let mut scroll = around;
        while scroll != u32::MAX && layout.extent(entries[scroll as usize].item).is_none() {
            scroll = entries[scroll as usize].parent;
        }
        let height = |p: u32| layout.exact_frame(entries[p as usize].item).height;
        let (mut start, mut end) = (place(around).1, place(around).1 + height(around));
        let (mut low, mut high) = (start, end);
        if scroll != u32::MAX {
            let top = place(scroll).1;
            low = low.max(top);
            high = high.min(top + height(scroll));
        }
        if scroll == around {
            let len = items.lazy(at).map_or(items.children(at).len() as u64, |l| l.len);
            start = rows.first().filter(|r| r.index == 0).map_or(f64::NEG_INFINITY, |r| r.top);
            end = rows.last().filter(|r| r.index + 1 == len).map_or(f64::INFINITY, |r| r.top + r.height);
            (low, high) = (low.max(start), high.min(end));
        }
        let held = entries.iter().find_map(|e| {
            let lift = layout.lift(e.item)?;
            let top = lift.y + place(if lift.scroll == 0 { around } else { scroll }).1;
            Some((top, top + layout.exact_frame(e.item).height))
        });
        Some(Laying { low, high, start, end, held, rows })
    }

    fn change(&mut self, changes: Vec<(u64, u64, u64)>, rows: Vec<i64>) {
        self.log.push(format!("rows {changes:?}"));
        self.data.borrow_mut().insert(self.list, rows);
        self.edited = true;
        if self.page.source == Source::App {
            self.view.rows_changed(self.list, &changes).unwrap();
        } else {
            self.give();
        }
    }

    fn edit_the_other(&mut self) {
        let list = 15 - self.list;
        let mut rows = self.data.borrow()[&list].clone();
        let at = self.random.below(rows.len() + 1);
        self.next += 1;
        rows.insert(at, self.next);
        self.log.push(format!("the other list gets {} at {at}", self.next));
        self.data.borrow_mut().insert(list, rows);
        if self.page.source == Source::App {
            self.view.rows_changed(list, &[(at as u64, 0, 1)]).unwrap();
        } else {
            self.give();
        }
    }

    fn edit(&mut self) {
        if self.swaps() && self.random.below(8) == 0 {
            self.edit_the_other();
        }
        let mut rows = self.rows();
        let held = self.hold.as_ref().map(|h| h.id);
        let mut changes = Vec::new();
        for _ in 0..1 + self.random.below(3) {
            let len = rows.len();
            let near = held.and_then(|id| rows.iter().position(|&r| r == id)).filter(|_| self.random.below(3) != 0);
            let first = match near {
                Some(i) => (i + self.random.below(9)).saturating_sub(4).min(len),
                None => self.random.below(len + 1),
            };
            match self.random.below(4) {
                0 => {
                    let count = 1 + self.random.below(3) as i64;
                    rows.splice(first..first, self.next + 1..=self.next + count);
                    self.next += count;
                    changes.push((first as u64, 0, count as u64));
                }
                1 if len > 0 => {
                    let first = first.min(len - 1);
                    let count = (1 + self.random.below(2)).min(len - first);
                    if held.is_some_and(|id| rows[first..first + count].contains(&id)) && self.random.below(4) != 0 {
                        continue;
                    }
                    rows.drain(first..first + count);
                    changes.push((first as u64, count as u64, 0));
                }
                2 if len > 0 => {
                    let first = match held.and_then(|id| rows.iter().position(|&r| r == id)) {
                        Some(i) if self.random.below(3) == 0 => i,
                        _ => first.min(len - 1),
                    };
                    let id = rows[first];
                    let mut revised = self.revised.borrow_mut();
                    let r = revised.entry(id).or_default();
                    let heads = self.random.below(if held == Some(id) { 9 } else { 4 }) == 0;
                    *r = if heads && !(self.page.sticky && held == Some(id)) { -1 } else { r.abs() + 1 };
                    changes.push((first as u64, 1, 1));
                    drop(revised);
                    let other = self.data.borrow()[&(15 - self.list)].iter().position(|&r| r == id);
                    if self.page.source == Source::App
                        && self.swaps()
                        && let Some(i) = other
                    {
                        self.view.rows_changed(15 - self.list, &[(i as u64, 1, 1)]).unwrap();
                    }
                }
                _ if len > 1 => {
                    let from = first.min(len - 1);
                    let id = rows.remove(from);
                    let to = self.random.below(len);
                    rows.insert(to, id);
                    self.elsewhere.insert(id);
                    changes.push((from as u64, 1, 0));
                    changes.push((to as u64, 0, 1));
                }
                _ => {}
            }
        }
        if !changes.is_empty() {
            self.change(changes, rows);
        }
    }

    fn events(&mut self) -> Result<(), String> {
        while let Some(event) = self.view.next_event() {
            match event {
                Event::Named { name, args } if &*name == "moved" => {
                    if let (Some(id), Some(dropped)) = (self.row_said(&args), self.dropped)
                        && id != dropped
                    {
                        return Err(format!("onMove ran for {id}, not for {dropped}"));
                    }
                    let said = if self.page.is_old { old_places(&args) } else { places(&self.rows(), &args) };
                    self.said.push(said.ok_or_else(|| format!("onMove ran with {args:?}, not two rows of the list"))?);
                }
                Event::Named { name, .. } if &*name == "held" => self.held_long = true,
                Event::Named { name, .. } if &*name == "menu" => self.menus += 1,
                Event::Await { call, .. } => {
                    if let Some(landing) = &mut self.landing {
                        landing.call = Some(call);
                    }
                }
                Event::Scroll { id, to, .. } => {
                    if std::mem::take(&mut self.on_the_way) {
                        return Err(format!("the list went to {to} while it glided elsewhere"));
                    }
                    self.glide = None;
                    self.view.scrolled(id, to, to);
                }
                Event::Glide { id, speed, until } => {
                    self.glided |= speed != 0.0;
                    self.glide = (speed != 0.0).then_some((id, speed, until));
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn scroll_to(&mut self, at: f64, rest: f64) {
        if let Some((item, id)) = the_scroll(&self.view) {
            let e = self.view.layout().unwrap().extent(item).unwrap();
            self.view.scrolled(id, at.clamp(e.min, e.max.max(e.min)), rest.clamp(e.min, e.max.max(e.min)));
        }
    }

    fn shift(&self) -> Option<f64> {
        the_scroll(&self.view).map(|(item, _)| self.view.layout().unwrap().shift(item))
    }

    fn at(&self) -> f64 {
        the_scroll(&self.view).map_or(0.0, |(item, _)| {
            let layout = self.view.layout().unwrap();
            layout.offset(item).unwrap() - layout.shift(item)
        })
    }

    fn update(&mut self, seconds: f64) -> Result<(), String> {
        self.now += seconds;
        if let Some((_, speed, until)) = self.glide.filter(|_| seconds > 0.0) {
            let to = self.at() + speed * seconds;
            self.scroll_to(if speed < 0.0 { to.max(until) } else { to.min(until) }, until);
        }
        self.on_the_way = self.glide.is_some()
            && the_scroll(&self.view).is_some_and(|(item, _)| {
                let layout = self.view.layout().unwrap();
                let extent = layout.extent(item).unwrap();
                let near = if self.edited || self.resized { 1000.0 } else { 0.5 };
                self.at() < extent.max - near && extent.max > extent.min + 0.5
            });
        if let Some((item, _)) = the_scroll(&self.view) {
            let extent = self.view.layout().unwrap().extent(item).unwrap();
            self.ends = (extent.min, extent.max);
        }
        let held = self.hold.as_ref().filter(|h| h.live).map(|h| h.id);
        let is_same = held
            .is_some_and(|id| self.shown && self.holds(id, self.list_seen) && self.list == self.list_seen)
            && !self.edited
            && !self.resized
            && !self.page.page.contains("List");
        let start = self.shift();
        let items = self.view.items();
        self.built = self
            .the_loop()
            .map_or(Vec::new(), |at| items.children(at).iter().map(|&row| items.key(row).clone()).collect());
        self.view.update(self.now);
        if is_same && self.shift() != start {
            return Err(format!("the slot's move shifts the list from {start:?} to {:?}", self.shift()));
        }
        let gone = held.is_some_and(|id| !self.shown || !self.holds(id, self.list_seen));
        self.seen = self.revised.borrow().clone();
        (self.list_seen, self.fixed_seen, self.off_seen) = (self.list, self.fixed, self.off);
        self.elsewhere.clear();
        (self.edited, self.resized) = (false, false);
        if let Some(hold) = self.hold.as_mut().filter(|_| gone) {
            hold.live = false;
            self.tally.ended += 1;
            self.log.push(format!("the held {} is gone", if self.shown { "row" } else { "list" }));
        }
        self.events()?;
        self.keeps()?;
        if self.landing.as_ref().is_some_and(|l| l.done) {
            self.landing = None;
            if let Some(order) = self.view.items().order() {
                return Err(format!("{order:?} outlived its handler"));
            }
        }
        self.check()
    }

    fn check(&mut self) -> Result<(), String> {
        self.tally.checked += 1;
        let Some(at) = self.the_loop() else {
            return if self.shown { Err("the loop isn't shown".into()) } else { Ok(()) };
        };
        let items = self.view.items();
        let data = self.rows();
        let children = items.children(at);
        let len = items.lazy(at).map_or(children.len() as u64, |l| l.len);
        if len != data.len() as u64 {
            return Err(format!("the list is {len} long, the app's {}", data.len()));
        }
        let order = items.order();
        if let Some(o) = order.filter(|o| o.at != at) {
            return Err(format!("{o:?} is of a loop that is gone, not of {at}"));
        }
        let live = self.hold.as_ref().filter(|h| h.live).map(|h| h.id);
        if let Some(o) = order.filter(|o| o.from.max(o.to) >= len) {
            return Err(format!("{o:?} in a list of {len}"));
        }
        let mut last = None;
        for &row in children {
            let index = items.row_index(row);
            if last.is_some_and(|l| l >= index) || index >= len {
                return Err(format!("row {index} after {last:?} in a list of {len}"));
            }
            last = Some(index);
            let id = data[order.map_or(index, |o| o.listed(index)) as usize];
            if *items.key(row) != Value::Int(id) {
                return Err(format!("row {index} is {:?}, the app's is {id} in the order {order:?}", items.key(row)));
            }
            let scope = items.scope(row);
            if scope[scope.len() - 2] != revised_row(id, self.revised.borrow().get(&id).copied().unwrap_or(0)) {
                return Err(format!("row {index} has {:?}", scope[scope.len() - 2]));
            }
        }
        if let Some(o) = order {
            let passed = (o.from.min(o.to)..=o.from.max(o.to)).filter(|&i| i != o.from);
            let held = (o.from != o.to && live.is_some()).then_some(o.from);
            let landed = |id: &i64| {
                let revision = self.revised.borrow().get(id).copied().unwrap_or(0);
                self.landing.as_ref().is_none_or(|l| l.fixed.has(*id, revision))
            };
            let mut passed = passed.chain(held).map(|i| data[i as usize]);
            if let Some(id) = passed.find(|id| self.fixed_now(*id) && landed(id)) {
                return Err(format!("the order {o:?} passes the fixed row {id}"));
            }
        }
        let up: Vec<Value> = children.iter().filter(|&&r| self.is_up(r)).map(|&r| items.key(r).clone()).collect();
        if up != live.map(Value::Int).into_iter().collect::<Vec<_>>() {
            return Err(format!("the rows {up:?} show as lifted, the pointer holds {live:?}"));
        }
        match (live, order) {
            (Some(id), None) => return Err(format!("the drag of {id} ended with its row in the list")),
            (Some(id), Some(o)) if data[o.from as usize] != id => {
                return Err(format!("the drag of {id} is in the order {o:?}, that is {}", data[o.from as usize]));
            }
            (None, Some(o)) if self.landing.is_none() => return Err(format!("{o:?} without a drag")),
            _ => {}
        }
        if live.is_none() && self.glide.is_some() && !self.view.needs_update() {
            return Err("the list still glides with no row held".into());
        }
        Ok(())
    }

    fn is_up(&self, row: u32) -> bool {
        let items = self.view.items();
        if !self.page.is_old {
            return items.dragged().is_some_and(|(_, up)| up == row);
        }
        let drawing = self.view.drawing().unwrap();
        let mut stack = vec![row];
        while let Some(at) = stack.pop() {
            stack.extend(items.children(at));
            if let Some(Content::Text(t)) = drawing.look_of(at).map(|l| &l.content) {
                return t.runs.iter().map(|r| &*r.text).collect::<String>().starts_with("up");
            }
        }
        false
    }

    fn centre(&self, laying: &Laying, hold: &Hold, height: f64) -> f64 {
        (hold.y - hold.grab).min(laying.high - height).max(laying.low) + height / 2.0
    }

    fn settle(&mut self) -> Result<(), String> {
        for seconds in [0.0, 0.016] {
            if seconds == 0.0 || self.glide.is_some() {
                self.update(seconds)?;
            }
            let mut passes = 0;
            while self.view.needs_update() {
                self.update(0.0)?;
                passes += 1;
                if passes > 40 {
                    return Err("the page asks for updates without end".into());
                }
            }
        }
        let (Some(hold), Some(laying)) = (self.hold.as_ref().filter(|h| h.live), self.laid()) else { return Ok(()) };
        let order = self.view.items().order().unwrap();
        let Some(me) = laying.rows.iter().position(|r| r.id == hold.id) else {
            return Err("the held row isn't laid out".into());
        };
        let centre = self.centre(&laying, hold, laying.rows[me].height);
        let data = self.rows();
        let shown = |i: u64| data[order.listed(i) as usize];
        let held_fixed = self.fixed_now(hold.id);
        let stops = |mut rows: std::ops::Range<u64>| held_fixed || rows.any(|i| self.fixed_now(shown(i)));
        let middle = |r: &Laid| r.top + r.height / 2.0;
        let passed = laying.rows.get(me + 1).filter(|r| middle(r) < centre - 0.5);
        if let Some(r) = passed.filter(|r| !stops(order.to + 1..r.index + 1)) {
            return Err(format!("{} is held at {centre} below {r:?}, but its slot is {order:?}", hold.id));
        }
        let passed = laying.rows[..me].last().filter(|r| middle(r) > centre + 0.5);
        if let Some(r) = passed.filter(|r| !stops(r.index..order.to)) {
            return Err(format!("{} is held at {centre} above {r:?}, but its slot is {order:?}", hold.id));
        }
        if let Some((top, end)) = laying.held.filter(|h| h.1 - h.0 <= laying.high - laying.low) {
            let above = laying.rows[..me].last().filter(|_| top <= laying.start + 0.01);
            if let Some(r) = above.filter(|r| !stops(r.index..order.to)) {
                return Err(format!("{} touches the start of its list, but {r:?} is above it: {order:?}", hold.id));
            }
            let below = laying.rows.get(me + 1).filter(|_| end >= laying.end - 0.01);
            if let Some(r) = below.filter(|r| !stops(order.to + 1..r.index + 1)) {
                return Err(format!("{} touches the end of its list, but {r:?} is below it: {order:?}", hold.id));
            }
        }
        let mut between = if order.to > order.from { order.from..order.to } else { order.to + 1..order.from + 1 };
        let beside = if order.to > order.from { order.to.wrapping_sub(1) } else { order.to + 1 };
        let is_known = self.view.items().row_at(order.at, beside).is_some();
        if order.to != order.from && is_known && between.all(|i| self.is_empty(shown(i))) {
            return Err(format!("{} only passed rows that draw nothing: {order:?}", hold.id));
        }
        if let Some((_, speed, until)) = self.glide {
            let (min, max) = self.ends;
            let end = self.page.room.map(|r| if speed > 0.0 { max - r.1 } else { min + r.0 });
            if end.is_some_and(|end| (until - end).abs() > 1.0) {
                return Err(format!("the list glides at {speed} to {until}, and ended at {end:?}"));
            }
            let len = data.len() as u64;
            let next = if speed > 0.0 {
                (order.to + 1..len).find(|&i| !self.is_empty(shown(i)))
            } else {
                (0..order.to).rev().find(|&i| !self.is_empty(shown(i)))
            };
            let stops = match next {
                Some(i) if i > order.to => stops(order.to + 1..i + 1),
                Some(i) => stops(i..order.to),
                None => held_fixed || if speed > 0.0 { self.page.below } else { self.page.above },
            };
            self.tally.gliding += 1;
            let place = &laying.rows[me];
            let returns = if speed > 0.0 { place.top > laying.high } else { place.top + place.height < laying.low };
            let is_known = next.is_none_or(|i| self.built.contains(&Value::Int(shown(i))));
            if stops && !returns && is_known {
                return Err(format!("the list glides at {speed}, but {} can go no further: {order:?}", hold.id));
            }
        }
        let touches = |(top, end)| top <= laying.start + 0.01 || end >= laying.end - 0.01;
        self.tally.touching += usize::from(laying.held.is_some_and(touches));
        self.tally.placed += 1;
        Ok(())
    }

    fn rest_at_both_ends(&mut self, down: bool) -> Result<(), String> {
        for down in [down, !down] {
            self.hand_to(if down { self.high + 40.0 } else { -40.0 })?;
            self.rest()?;
        }
        Ok(())
    }

    fn item_of(&self, id: i64) -> Option<u64> {
        let (items, at) = (self.view.items(), self.the_loop()?);
        items.children(at).iter().find(|&&row| *items.key(row) == Value::Int(id)).map(|&row| items.id(row))
    }

    fn to_glide(&self) -> f64 {
        self.glide.map_or(0.0, |(_, speed, until)| (until - self.at()).abs() / speed.abs())
    }

    fn rest(&mut self) -> Result<(), String> {
        const FRAME: f64 = 0.05;
        self.settle()?;
        if self.to_glide() > 10.0 {
            return Ok(());
        }
        self.log.push("rest".into());
        let mut still = 0;
        let mut slot = None;
        let mut frames = 40 + (2.0 * self.to_glide() / FRAME) as usize;
        let mut frame = 0;
        while frame < frames {
            self.update(FRAME)?;
            self.settle()?;
            frame += 1;
            if frame == 1 {
                if self.to_glide() > 10.0 {
                    return Ok(());
                }
                frames = frames.max(40 + (2.0 * self.to_glide() / FRAME) as usize);
            }
            let now = self.view.items().order().map(|o| o.to);
            still = if self.glide.is_none() && now == slot { still + 1 } else { 0 };
            slot = now;
            if still == 5 {
                self.tally.rested += 1;
                return Ok(());
            }
        }
        Err(format!("the held row never comes to rest: {:?}, {:?}", self.view.items().order(), self.glide))
    }

    fn pointer(&mut self, action: u32, id: u32, x: f64, y: f64) -> Result<u32, String> {
        self.now += 0.001;
        let p = Pointer {
            action,
            kind: self.kind,
            id,
            button: LEFT,
            clicks: 1,
            x,
            y,
            time: self.now,
            ..Pointer::default()
        };
        match action {
            DOWN if id == 1 => (self.pressed, self.strayed) = ((x, y), false),
            _ if id == 1 => self.strayed |= (x - self.pressed.0).hypot(y - self.pressed.1) >= 3.0,
            _ => {}
        }
        let flags = self.view.pointer(&p).flags;
        self.glided = false;
        self.kept &= id != 1 || action == MOVE;
        self.keeps()?;
        self.events()?;
        Ok(flags)
    }

    fn keeps(&self) -> Result<(), String> {
        let kept = self.view.pointing().kept();
        if kept != self.kept.then_some(1) {
            return Err(format!("the page keeps {kept:?}, the finger is kept: {}", self.kept));
        }
        Ok(())
    }

    fn press(&mut self) -> Result<(), String> {
        for _ in 0..3 {
            self.update(0.5)?;
        }
        let Some(laying) = self.laid() else { return Ok(()) };
        let low = laying.low.max(0.0) + if self.page.sticky { 40.0 } else { 0.0 };
        let high = laying.high.min(self.high);
        let seen: Vec<&Laid> =
            laying.rows.iter().filter(|r| r.top + r.height > low + 2.0 && r.top < high - 2.0).collect();
        if seen.is_empty() {
            return Ok(());
        }
        let row = seen[self.random.below(seen.len())].clone();
        let (top, end) = (row.top.max(low) + 1.0, (row.top + row.height).min(high) - 1.0);
        let y = top + (end - top) * self.random.below(101) as f64 / 100.0;
        let x = row.x;
        if self.random.below(4) == 0 {
            self.edit();
        }
        let finger = self.hands.below(3) == 0;
        if self.kept && !finger {
            self.pointer(UP, 1, x, y)?;
        }
        self.kind = if finger { TOUCH } else { MOUSE };
        self.log.push(format!("press {} at {y}{}", row.id, if finger { " with a finger" } else { "" }));
        let used = self.pointer(DOWN, 1, x, y)? & USED != 0;
        let pressed = self.list_seen;
        let item = self.item_of(row.id);
        let free = !self.fixed_now(row.id) && !self.fixed_seen(row.id) && !self.off_seen;
        let could = self.shown && self.holds(row.id, pressed) && free;
        let holds = self.page.page.contains(".onLongPress");
        let uses = could || finger && self.has_menu && !self.off_seen;
        if used != uses && !holds && self.fixed_now(row.id) == self.fixed_seen(row.id) {
            return Err(format!("the press on {} says it is used: {used}, it should: {uses}", row.id));
        }
        self.held_long = false;
        self.menus = 0;
        let drift = if finger { [0.0, 9.5, -9.5][self.hands.below(3)] } else { 0.0 };
        let y = y + drift;
        if drift != 0.0 {
            self.log.push(format!("drift to {y}"));
            self.pointer(MOVE, 1, x, y)?;
            (self.pressed, self.strayed) = ((x, y), false);
        }
        let maybe = self.random.below(6);
        match maybe {
            0 | 1 => self.edit(),
            2 => self.fix(),
            3 if self.random.below(4) == 0 => self.swap(),
            _ => {}
        }
        if maybe == 1 || maybe == 2 && self.random.below(2) == 0 {
            self.update(0.016)?;
        }
        if holds && self.random.below(3) == 0 {
            self.log.push("wait for the long press".into());
            self.update(0.4)?;
        }
        let there = self.holds(row.id, pressed) && !self.fixed_now(row.id) && !self.fixed_seen(row.id);
        let laying = self.laid();
        let now = laying.as_ref().and_then(|l| l.rows.iter().find(|r| r.id == row.id)).cloned();
        let is_under = |r: &Laid| (r.top..r.top + r.height).contains(&y);
        let there = there && now.as_ref().is_some_and(|r| self.item_of(row.id) == item || is_under(r));
        let (dx, dy) = [(0.0, 5.0), (0.0, -5.0), (6.0, 0.0), (0.0, 80.0), (0.0, -80.0)][self.random.below(5)];
        let dy = if finger { 0.0 } else { dy };
        self.log.push(if finger { "wait for the hold".into() } else { format!("move to {}", y + dy) });
        self.hold = Some(Hold { id: row.id, x, y: y + dy, grab: y - now.map_or(row.top, |r| r.top), live: true });
        if finger {
            self.now += 0.4;
            self.view.advance(self.now);
            self.events()?;
            let lifts = self.view.items().dragged().is_some();
            let opens = self.has_menu && !lifts && !self.held_long && !self.off_seen;
            if (self.menus == 1) != opens || self.menus > 1 {
                return Err(format!("{} menus at the hold, one is expected: {opens}", self.menus));
            }
            self.kept = lifts || opens;
            self.keeps()?;
        } else {
            self.pointer(MOVE, 1, x + dx, y + dy)?;
        }
        let lifted = self.view.items().dragged().map(|(_, r)| self.view.items().key(r).clone());
        match lifted {
            Some(id) if id != Value::Int(row.id) => return Err(format!("{id:?} lifted, not {}", row.id)),
            Some(_) if self.held_long => return Err(format!("{} lifted after its long press", row.id)),
            Some(_) if !self.holds(row.id, pressed) || self.fixed_now(row.id) || self.off_seen => {
                return Err(format!("{} lifted, that can't move", row.id));
            }
            None if self.held_long => {
                self.hold = None;
                self.tally.held += 1;
            }
            None if could && there => return Err(format!("{} didn't lift", row.id)),
            None => self.hold = None,
            Some(_) => {
                self.tally.lifted += 1;
                self.tally.kept += usize::from(finger);
            }
        }
        Ok(())
    }

    fn wanted(&self, hold: &Hold) -> Option<u64> {
        let laying = self.laid()?;
        let (items, at) = (self.view.items(), self.the_loop()?);
        let order = items.order()?;
        let mut built: Vec<(u64, i64, Option<&Laid>)> = Vec::new();
        for &row in items.children(at) {
            let id = items.key(row).as_int()?;
            let laid = laying.rows.iter().find(|l| l.id == id);
            if laid.is_none() != self.is_empty(id) {
                return None;
            }
            built.push((items.row_index(row), id, laid));
        }
        let len = items.lazy(at).map_or(built.len() as u64, |l| l.len);
        let mut me = built.iter().position(|b| b.1 == hold.id)?;
        let (top, height) = (hold.y - hold.grab, built[me].2?.height);
        let centre = self.centre(&laying, hold, height);
        let touched = laying.touched(top, height);
        if [-0.01, 0.01].iter().any(|by| laying.touched(top + by, height) != touched) {
            return None;
        }
        if self.fixed != self.fixed_seen {
            if self.edited {
                return None;
            }
            let run = order.from.min(order.to)..=order.from.max(order.to);
            if built.iter().filter(|b| run.contains(&b.0)).count() as u64 != run.end() - run.start() + 1 {
                return None;
            }
            let start = me;
            while built[me].0 != order.from {
                let next = if order.to > order.from { me - 1 } else { me + 1 };
                let (a, b) = (built[me].0, built[next].0);
                built.swap(me, next);
                (built[me].0, built[next].0) = (a, b);
                me = next;
            }
            while me != start {
                let next = if order.to > order.from { me + 1 } else { me - 1 };
                if self.stops(built[next].1) {
                    break;
                }
                let (a, b) = (built[me].0, built[next].0);
                built.swap(me, next);
                (built[me].0, built[next].0) = (a, b);
                me = next;
            }
        }
        let beyond = |to: usize, down: bool| {
            let mut k = to;
            loop {
                let next = if down { Some(k + 1) } else { k.checked_sub(1) };
                let Some(&(index, _, laid)) = next.and_then(|next| built.get(next)) else {
                    let ends = built[k].0 == if down { len - 1 } else { 0 };
                    return if ends { Ok(None) } else { Err(()) };
                };
                if index.abs_diff(built[k].0) != 1 {
                    return Err(());
                }
                k = next.unwrap();
                let Some(laid) = laid else { continue };
                let middle = laid.top + laid.height / 2.0;
                if touched.is_none() && (centre - middle).abs() < 0.01 {
                    return Err(());
                }
                let mut between = if down { to + 1..k + 1 } else { k..to };
                if between.clone().any(|i| self.fixed_now(built[i].1) && !self.stops(built[i].1)) {
                    return Err(());
                }
                let reached = touched.map_or((centre > middle) == down, |end| end == down);
                let passed = reached && !between.any(|i| self.stops(built[i].1));
                return Ok(passed.then_some(k));
            }
        };
        let mut to = me;
        if self.stops(hold.id) {
            to = built.iter().position(|b| b.0 == order.from)?;
        } else {
            while let Some(next) = beyond(to, true).ok()? {
                to = next;
            }
            while to <= me
                && let Some(next) = beyond(to, false).ok()?
            {
                to = next;
            }
        }
        let mut ids: Vec<i64> = built.iter().map(|b| b.1).collect();
        let id = ids.remove(me);
        ids.insert(to, id);
        while built[to].0 != order.from {
            let beside = if built[to].0 > order.from { to.checked_sub(1)? } else { to + 1 };
            if !self.is_empty(*ids.get(beside)?) {
                break;
            }
            ids.swap(to, beside);
            to = beside;
        }
        let mut rest = self.rows();
        let from = rest.iter().position(|&r| r == id)?;
        rest.remove(from);
        if self.fixed_now(id) {
            return Some(from as u64);
        }
        let place = |id: i64| rest.iter().position(|&r| r == id).filter(|_| !self.elsewhere.contains(&id));
        let slot = match (to.checked_sub(1).map(|k| ids[k]), ids.get(to + 1)) {
            (Some(above), _) => place(above)? + 1,
            (None, Some(&below)) => place(below)?,
            (None, None) => return None,
        };
        let stop = if slot > from {
            (from..slot).find(|&i| self.fixed_now(rest[i])).unwrap_or(slot)
        } else {
            (slot..from).rev().find(|&i| self.fixed_now(rest[i])).map_or(slot, |i| i + 1)
        };
        Some(stop as u64)
    }

    fn release(&mut self) -> Result<(), String> {
        let Some(mut hold) = self.hold.take() else { return Ok(()) };
        if self.random.below(3) == 0 {
            hold.y = (hold.y + self.random.below(200) as f64 - 100.0).clamp(-40.0, self.high + 40.0);
        }
        self.log.push(format!("release at {}", hold.y));
        let wanted = self.wanted(&hold);
        self.landing = Some(Landing { call: None, done: false, fixed: self.fixed });
        self.said.clear();
        self.dropped = Some(hold.id);
        self.menus = 0;
        self.pointer(UP, 1, hold.x, hold.y)?;
        let opens =
            self.has_menu && !self.off_seen && self.kind == TOUCH && hold.live && !self.strayed && self.said.is_empty();
        if self.menus != usize::from(opens) {
            return Err(format!("{} menus at the release, one is expected: {opens}", self.menus));
        }
        self.tally.menus += self.menus;
        if self.glided {
            return Err("a glide began with the drop".into());
        }
        let rows = self.rows();
        let here = self.shown && self.holds(hold.id, self.list_seen);
        let from = rows.iter().position(|&r| r == hold.id && here).map(|i| i as u64);
        let said = self.said.pop();
        match (said, from) {
            (Some(said), _) if !hold.live => return Err(format!("onMove ran with {said:?} after its drag ended")),
            (Some(said), None) => return Err(format!("onMove ran with {said:?} for a row not in the list")),
            (Some((f, t)), Some(from)) => {
                let (lo, hi) = (f.min(t) as usize, f.max(t) as usize);
                if f != from || f == t || hi >= rows.len() {
                    return Err(format!("onMove ran with {f} and {t} for {} at {from} of {}", hold.id, rows.len()));
                }
                if let Some(i) = (lo..=hi).find(|&i| self.fixed_now(rows[i])) {
                    return Err(format!("onMove ran with {f} and {t}, with {} fixed", rows[i]));
                }
                if wanted.is_some_and(|w| w != t) {
                    return Err(format!("onMove ran with {f} and {t}, not to {wanted:?}"));
                }
            }
            (None, Some(from)) if hold.live && wanted.is_some_and(|w| w != from) => {
                return Err(format!("onMove didn't run for {} at {from}, dropped at {wanted:?}", hold.id));
            }
            _ => {}
        }
        let waits = self.landing.as_ref().is_some_and(|l| l.call.is_some());
        if !waits {
            self.landing = Some(Landing { call: None, done: true, fixed: self.fixed });
        }
        let Some((from, to)) = said else { return Ok(()) };
        self.tally.moved += 1;
        if self.page.source == Source::Handler {
            let mut rows = self.rows();
            let id = rows.remove(from as usize);
            rows.insert(to as usize, id);
            self.data.borrow_mut().insert(self.list, rows);
            return Ok(());
        }
        if self.random.below(4) != 0 {
            let mut rows = self.rows();
            let id = rows.remove(from as usize);
            rows.insert(to as usize, id);
            if !self.swaps() && self.random.below(4) == 0 {
                self.log.push(format!("{id} changes with its move"));
                let mut revised = self.revised.borrow_mut();
                let r = revised.entry(id).or_default();
                *r = r.abs() + 1;
            }
            self.change(vec![(from, 1, 0), (to, 0, 1)], rows);
        }
        if waits && self.random.below(2) == 0 {
            self.answer();
        }
        Ok(())
    }

    fn answer(&mut self) {
        if let Some(landing) = &mut self.landing
            && let Some(call) = landing.call.take()
        {
            self.log.push("answer".into());
            assert!(self.view.answer(call, Ok(Value::Bool(true))));
            landing.done = true;
        }
    }

    fn cancel(&mut self) -> Result<(), String> {
        let Some(hold) = self.hold.take() else { return Ok(()) };
        self.said.clear();
        self.menus = 0;
        let how = self.random.below(3);
        self.log.push(format!("cancel {how}"));
        self.landing = Some(Landing { call: None, done: true, fixed: self.fixed });
        match how {
            0 => {
                let key = Key { name: "escape", modifiers: 0, field: 0, down: true, repeats: false, sends: false };
                self.view.key(&key).unwrap();
                self.pointer(UP, 1, hold.x, hold.y)?;
            }
            1 => {
                self.pointer(CANCEL, 1, hold.x, hold.y)?;
            }
            _ => {
                self.pointer(DOWN, 2, 390.0, 590.0)?;
                self.pointer(UP, 2, 390.0, 590.0)?;
                self.pointer(UP, 1, hold.x, hold.y)?;
            }
        }
        match self.said.pop() {
            Some(said) => Err(format!("onMove ran with {said:?} after a cancel")),
            None if self.menus > 0 => Err("a menu opened after a cancel".into()),
            None => Ok(()),
        }
    }

    fn hand_to(&mut self, y: f64) -> Result<(), String> {
        self.log.push(format!("move to {y}"));
        let hold = self.hold.as_mut().unwrap();
        hold.y = y;
        let x = hold.x;
        self.pointer(MOVE, 1, x, y)?;
        Ok(())
    }

    fn step(&mut self) -> Result<(), String> {
        let held = self.hold.is_some();
        match self.random.below(16) {
            0..=3 if !held && self.landing.is_none() && self.shown => self.press()?,
            0..=1 if held && self.page.name.contains("tall rows") => {
                let down = self.random.below(2) == 0;
                self.rest_at_both_ends(down)?;
            }
            0..=3 if held => {
                let y = match self.random.below(5) {
                    0 => self.random.below(680) as f64 - 40.0,
                    1 => [2.0, self.high - 10.0, self.high + 20.0][self.random.below(3)],
                    _ => self.hold.as_ref().unwrap().y + self.random.below(121) as f64 - 60.0,
                };
                self.hand_to(y)?;
            }
            4..=5 if held => self.release()?,
            6 if held && self.random.below(3) == 0 => self.cancel()?,
            4..=6 => self.answer(),
            7..=9 => self.edit(),
            10..=11 => {
                let e = the_scroll(&self.view).and_then(|(s, _)| self.view.layout().unwrap().extent(s));
                if let Some(e) = e {
                    let to = match self.random.below(3) {
                        0 => e.min + (e.max - e.min) * self.random.below(101) as f64 / 100.0,
                        _ => self.at() + self.random.below(400) as f64 - 200.0,
                    };
                    self.log.push(format!("scrolled to {to}"));
                    self.glide = None;
                    self.scroll_to(to, to);
                }
            }
            12 => {
                let width = 200.0 + self.random.below(400) as f64;
                let scale = [1.0, 1.25, 2.0][self.random.below(3)];
                self.log.push(format!("resize {width} {scale}"));
                self.view.resize(width, self.high, scale);
                self.resized = true;
            }
            13 => {
                let gap = self.random.below(3) as i64 * 3;
                self.log.push(format!("gap {gap}"));
                self.set("gap", Value::Int(gap));
                self.resized = true;
            }
            14 if held && self.random.below(2) == 0 => {
                let down = self.random.below(2) == 0;
                if self.random.below(2) == 0 {
                    return self.rest_at_both_ends(down);
                }
                let extent = the_scroll(&self.view).and_then(|(s, _)| self.view.layout().unwrap().extent(s));
                if let Some(e) = extent {
                    let to = if down { e.max } else { e.min };
                    self.log.push(format!("scrolled to {to}"));
                    self.glide = None;
                    self.scroll_to(to, to);
                }
                self.hand_to(if down { self.high + 40.0 } else { -40.0 })?;
                self.settle()?;
            }
            14 if !self.shown || self.random.below(4) == 0 => {
                self.shown = !self.shown;
                self.log.push(format!("shown {}", self.shown));
                self.set("shown", Value::Bool(self.shown));
            }
            15 => match self.random.below(6) {
                0 => self.swap(),
                1 => {
                    self.off = !self.off && self.random.below(3) == 0;
                    self.log.push(format!("off {}", self.off));
                    self.set("off", Value::Bool(self.off));
                }
                _ => self.fix(),
            },
            _ => {}
        }
        match self.random.below(6) {
            0..=2 => {
                let seconds = [0.0, 0.016, 0.3][self.random.below(3)];
                self.log.push(format!("update {seconds}"));
                self.update(seconds)
            }
            3 => {
                self.log.push("settle".into());
                self.settle()
            }
            _ => Ok(()),
        }
    }
}

#[test]
fn every_old_page_dragged_with_the_pointer_opens_with_and_without_a_menu() {
    for page in POINTED.iter().filter(|page| page.is_old) {
        for has_menu in [false, true] {
            old_framed(page.page, has_menu);
        }
    }
}

#[test]
fn rows_dragged_with_the_pointer_follow_the_app() {
    let number = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<u64>().ok());
    let iterations = number("LOOM_FUZZ_ITERATIONS").map_or(3, |n| (n / 400).max(3));
    let rounds = number("LOOM_POINTED_ROUNDS").unwrap_or(iterations);
    let first = number("LOOM_POINTED_SEED").unwrap_or(1);
    let mut all = Tally::default();
    let mut failed = Vec::new();
    for seed in first..first + rounds {
        for page in &POINTED {
            let mut r = Reordering::open(page, seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            for step in 0..120 {
                if let Err(failure) = r.step() {
                    failed.push(format!("seed {seed}, {}, step {step}: {failure}\n{}", page.name, r.log.join("\n")));
                    break;
                }
            }
            all.lifted += r.tally.lifted;
            all.moved += r.tally.moved;
            all.placed += r.tally.placed;
            all.ended += r.tally.ended;
            all.checked += r.tally.checked;
            all.gliding += r.tally.gliding;
            all.touching += r.tally.touching;
            all.rested += r.tally.rested;
            all.held += r.tally.held;
            all.kept += r.tally.kept;
            all.menus += r.tally.menus;
        }
    }
    assert!(failed.is_empty(), "{} pages fail\n{}", failed.len(), failed.join("\n\n"));
    let Tally { lifted, moved, placed, ended, checked, gliding, held, touching, rested, kept, menus } = all;
    println!(
        "{lifted} lifted, {kept} of them by a finger, {menus} menus, {moved} moved, {placed} placed, {gliding} gliding, {touching} at an end, {rested} at rest, {ended} ended, {held} held, {checked} checked"
    );
    let rounds = rounds as usize;
    assert!(lifted > rounds * 6 && moved > rounds * 2 && placed > rounds * 6 && ended > rounds / 2);
    assert!(gliding >= rounds / 2 && held >= rounds / 2 && touching >= rounds && rested >= rounds / 2);
    assert!(kept >= rounds && menus >= rounds / 4);
}

const LIFTED: &str = r#"
type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = []) {
    event moved(key: int, before: int?)

    ScrollView {
        List {
            for c in chats key c.id {
                Text("row").frame(width: 200, height: 40).movable(!c.head)
            }.onMove { e => emit moved(e.key, e.before) }
        }
    }
}
"#;

const OLD_LIFTED: &str = r#"title "Rows"
state chats = []
state others = []
state tab = 0
ScrollView {
    List(spacing: 0) {
        for c in tab == 0 ? chats : others key c.id {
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
        Lifted::with(LIFTED, rows)
    }

    fn with(source: &str, rows: Vec<i64>) -> Lifted {
        Lifted::showing(compiled(source), rows)
    }

    fn showing(document: Document, rows: Vec<i64>) -> Lifted {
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

    fn set(&mut self, name: &str, value: Value) {
        self.view.set(self.view.slot(name).unwrap(), value);
    }

    fn drop(&mut self) -> Vec<(u64, u64)> {
        self.pointer(UP);
        self.moved()
    }

    fn moved(&mut self) -> Vec<(u64, u64)> {
        let said = self.said();
        let rows = &self.data.borrow()[&1];
        said.iter().map(|args| places(rows, args).unwrap_or_else(|| panic!("{args:?} are not two rows"))).collect()
    }

    fn said(&mut self) -> Vec<Vec<Value>> {
        let mut said = Vec::new();
        while let Some(event) = self.view.next_event() {
            if let Event::Named { name, args } = event
                && &*name == "moved"
            {
                said.push(args);
            }
        }
        said
    }
}

#[test]
fn an_old_page_says_which_row_is_up_and_the_two_places_of_a_move() {
    let mut page = Lifted::showing(old_compiled(OLD_LIFTED), (1..=9).collect());
    let up = |page: &Lifted| shown_texts(&page.view).iter().position(|text| text == "up");
    assert_eq!(up(&page), None);
    page.lift(3);
    assert_eq!(up(&page), Some(2));
    page.drag(80.0);
    page.pointer(UP);
    assert_eq!(page.said(), [[Value::Int(2), Value::Int(4)]]);
    page.update();
    assert_eq!(up(&page), None);
    page.data.borrow_mut().insert(2, (1..=9).collect());
    page.set("others", long_value(2, 9, 0));
    page.update();
    page.lift(6);
    assert_eq!(up(&page), Some(5));
    page.set("tab", Value::Int(1));
    page.update();
    assert_eq!(up(&page), None, "another list has no row up");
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
fn a_held_row_far_away_stays_when_rows_change_before_the_list_has_settled() {
    const UNEVEN: &str = r#"
type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], gap: int = 0) {
    event moved(key: int, before: int?)

    ScrollView {
        List {
            for c in chats key c.id {
                if c.id % 3 != 0 { Text("row").frame(width: 200, height: 24 + gap) }
                if c.id < -9 { Text("never") }
            }.onMove { e => emit moved(e.key, e.before) }
        }
    }
}
"#;
    for (scroll_first, to, gap) in [(true, 66_810.0, 300), (false, 31_851.0, 6)] {
        let mut page = Lifted::with(UNEVEN, (1..=5000).collect());
        page.lift(4);
        let (_, scroll) = the_scroll(&page.view).unwrap();
        if scroll_first {
            page.view.scrolled(scroll, to, to);
        }
        page.set("gap", Value::Int(if scroll_first { gap } else { 60 }));
        page.change(&[(0, 0, 1)], &(0..=5000).collect::<Vec<i64>>());
        page.view.update(page.now);
        if scroll_first {
            page.change(&[(0, 0, 1)], &(-1..=5000).collect::<Vec<i64>>());
        } else {
            page.view.scrolled(scroll, to, to);
            page.set("gap", Value::Int(gap));
            page.view.update(page.now);
        }
        page.update();
        assert_eq!(page.lifted(), Some(4), "scrolled to {to}");
    }
}

#[test]
fn a_new_row_in_the_place_of_a_row_let_go_shows() {
    let mut page = Lifted::open((1..=9).collect());
    page.lift(1);
    page.pointer(CANCEL);
    page.change(&[(0, 1, 0), (0, 0, 1)], &[10, 2, 3, 4, 5, 6, 7, 8, 9]);
    page.update();
    assert_eq!(built_ids(&page.view, 1), [10, 2, 3, 4, 5, 6, 7, 8, 9]);
    page.now += 1.0;
    page.update();
    page.lift(3);
    page.drag(40.0);
    assert_eq!(page.drop(), [(2, 3)]);
    page.change(&[(2, 1, 0), (3, 0, 1)], &[10, 2, 4, 11, 5, 6, 7, 8, 9]);
    page.update();
    assert_eq!(built_ids(&page.view, 1), [10, 2, 4, 11, 5, 6, 7, 8, 9]);
}

#[test]
fn a_row_that_changes_as_the_app_moves_it_shows_its_new_content() {
    let mut page = Lifted::open((1..=9).collect());
    let shown = |page: &Lifted, place: u64| {
        let items = page.view.items();
        let list = (0..items.len() as u32).find(|&at| items.lazy(at).is_some()).unwrap();
        let scope = items.scope(items.row_at(list, place).unwrap());
        scope[scope.len() - 2].clone()
    };
    page.lift(3);
    page.drag(40.0);
    assert_eq!(page.drop(), [(2, 3)]);
    page.revised.borrow_mut().insert(3, 1);
    page.change(&[(2, 1, 0), (3, 0, 1)], &[1, 2, 4, 3, 5, 6, 7, 8, 9]);
    page.update();
    assert_eq!(shown(&page, 3), revised_row(3, 1));
    page.now += 1.0;
    page.update();
    page.lift(4);
    page.pointer(CANCEL);
    page.revised.borrow_mut().insert(4, 1);
    page.change(&[(2, 1, 0), (2, 0, 1)], &[1, 2, 4, 3, 5, 6, 7, 8, 9]);
    page.update();
    assert_eq!(shown(&page, 2), revised_row(4, 1));
}

#[test]
fn a_change_of_another_list_at_the_release_lets_no_row_pass_a_fixed_one() {
    const TWO: &str = r#"
type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = [], others: [Chat] = []) {
    event moved(key: int, before: int?)

    ScrollView {
        VStack(alignment: .center) {
            List {
                for c in chats key c.id {
                    Text("row").frame(width: 200, height: 40).movable(c.id != 301)
                }.onMove { e => emit moved(e.key, e.before) }
            }
            List {
                for o in others key o.id { Text("other").frame(width: 200, height: 40) }
            }
        }
    }
}
"#;
    for other_changes in [false, true] {
        let mut page = Lifted::with(TWO, (1..=2000).collect());
        page.data.borrow_mut().insert(2, (1..=9).collect());
        page.set("others", long_value(2, 9, 0));
        page.update();
        page.lift(4);
        let (_, scroll) = the_scroll(&page.view).unwrap();
        page.view.scrolled(scroll, 40_000.0, 40_000.0);
        if other_changes {
            page.data.borrow_mut().get_mut(&2).unwrap().push(10);
            page.view.rows_changed(2, &[(9, 0, 1)]).unwrap();
        }
        assert_eq!(page.drop(), [(3, 299)], "the other list changes: {other_changes}");
    }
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
fn the_first_update_after_a_measure_shows_where_a_dragged_row_goes() {
    let shown = |page: &Lifted| {
        let (drawing, layout) = (page.view.drawing().unwrap(), page.view.layout().unwrap());
        let word = |e: &Entry| match &drawing.look(e).content {
            Content::Text(t) => t.runs.iter().map(|r| &*r.text).collect(),
            _ => String::new(),
        };
        drawing.entries().iter().map(|e| (word(e), layout.frame(e.item))).collect::<Vec<_>>()
    };
    let [plain, measured] = [false, true].map(|measures| {
        let mut page = Lifted::open((1..=9).collect());
        page.press(3);
        page.change(&[(7, 1, 0)], &[1, 2, 3, 4, 5, 6, 7, 9]);
        [10.0, 40.0].map(|by| {
            if measures {
                page.view.measure(page.now);
            }
            page.drag(by);
            if measures && by == 40.0 {
                page.view.measure(page.now);
            }
            page.view.update(page.now);
            (built_ids(&page.view, 1), shown(&page))
        })
    });
    assert_eq!(plain[1].0, [1, 2, 4, 3, 5, 6, 7, 9]);
    assert_eq!(measured, plain);
}

#[test]
fn a_dragged_row_moves_on_in_the_first_update_when_the_rows_were_measured() {
    let mut page = Lifted::open((1..=9).collect());
    page.lift(6);
    page.drag(40.0);
    page.update();
    assert_eq!(built_ids(&page.view, 1), [1, 2, 3, 4, 5, 7, 6, 8, 9]);
    page.change(&[(0, 2, 0)], &[3, 4, 5, 6, 7, 8, 9]);
    page.view.measure(page.now);
    page.view.update(page.now);
    assert_eq!(built_ids(&page.view, 1), [3, 4, 5, 7, 8, 9, 6]);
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

#[test]
fn a_row_fixed_by_state_in_a_long_list_pushes_the_slot_back() {
    let source =
        LIFTED.replacen("[Chat] = []", "[Chat] = [], locked: int = 0", 1).replacen("!c.head", "c.id != locked", 1);
    for updated in [false, true] {
        for (locked, to) in [(0, 502), (301, 299), (3, 2)] {
            let mut page = Lifted::with(&source, (1..=1000).collect());
            page.lift(3);
            let (_, id) = the_scroll(&page.view).unwrap();
            page.view.scrolled(id, 20_000.0, 20_000.0);
            page.update();
            assert_eq!(page.view.items().order().unwrap().to, 502);
            page.set("locked", Value::Int(locked));
            if updated {
                page.update();
                assert_eq!(page.view.items().order().unwrap().to, to, "{locked} fixed");
            }
            let ran = if to == 2 { vec![] } else { vec![(2, to)] };
            assert_eq!(page.drop(), ran, "{locked} fixed, updated {updated}");
        }
    }
}

#[test]
fn thousands_of_changes_in_one_update_leave_the_rows_of_the_app() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for _ in 0..20 {
        let mut page = Lifted::open((1..=20_000).collect());
        let (_, id) = the_scroll(&page.view).unwrap();
        page.view.scrolled(id, 400_000.0, 400_000.0);
        page.update();
        let built = |page: &Lifted| {
            let items = page.view.items();
            let mut at = items.root();
            while items.lazy(at).is_none() {
                at = items.children(at)[0];
            }
            let rows = items.children(at);
            let row = |&row: &u32| (items.key(row).as_int().unwrap(), (items.id(row), items.row_index(row)));
            rows.iter().map(row).collect::<HashMap<_, _>>()
        };
        let before = built(&page);
        let mut rows = page.data.borrow()[&1].clone();
        let mut next = 20_000;
        for _ in 0..3000 {
            let first = random.below(rows.len());
            let (removed, added) = (random.below(3), random.below(4) as i64);
            let removed = removed.min(rows.len() - first);
            rows.splice(first..first + removed, next + 1..=next + added);
            next += added;
            page.change(&[(first as u64, removed as u64, added as u64)], &rows);
        }
        page.update();
        let after = built(&page);
        assert!(after.iter().all(|(&id, row)| rows[row.1 as usize] == id));
        let stayed = before.iter().filter(|(id, row)| after.get(id).is_some_and(|now| now.0 == row.0)).count();
        assert!(stayed > before.len() / 2, "{stayed} of {} rows stayed", before.len());
    }
}

#[test]
fn a_row_fixed_by_the_size_of_the_page_pushes_the_slot_back_by_the_next_update() {
    let source = LIFTED
        .replacen("    ScrollView {", "    state size = Frame(width: 0, height: 0)\n    ScrollView {", 1)
        .replacen("\n        }\n", "\n        }.geometry($size)\n", 1)
        .replacen("!c.head", "!(c.id == 5 && size.width < 150)", 1);
    let mut page = Lifted::with(&source, (1..=9).collect());
    page.lift(3);
    page.drag(150.0);
    page.update();
    assert_eq!(page.view.items().order().unwrap().to, 6);
    page.view.resize(100.0, 400.0, 1.0);
    page.now += 0.01;
    page.view.update(page.now);
    assert!(page.view.next() <= page.now, "the slot is past row 5, and no update is due");
    page.view.update(page.now);
    assert_eq!(page.view.items().order().unwrap().to, 3);
    assert_eq!(page.drop(), [(2, 3)]);
}

#[test]
fn a_long_list_swapped_for_another_moves_no_row() {
    let source = LIFTED
        .replacen("[Chat] = []", "[Chat] = [], others: [Chat] = [], tab: int = 0", 1)
        .replacen("in chats key", "in tab == 0 ? chats : others key", 1)
        .replacen(".movable(!c.head)", ".id(\"row-\\(c.id)\")", 1);
    for others in [vec![101, 102, 103, 104], (1..=9).collect(), (1..=10).collect()] {
        let open = || {
            let page = &mut Lifted::with(&source, (1..=9).collect());
            page.data.borrow_mut().insert(2, others.clone());
            page.set("others", long_value(2, others.len(), 0));
            page.update();
            std::mem::replace(page, Lifted::open(vec![]))
        };
        for updated in [false, true] {
            let swap = |page: &mut Lifted| {
                page.set("tab", Value::Int(1));
                if updated {
                    page.update();
                }
            };
            let mut page = open();
            page.lift(3);
            page.drag(200.0);
            swap(&mut page);
            if updated {
                assert_eq!(page.lifted(), None, "after the swap for {others:?}");
            }
            assert_eq!(page.drop(), [], "at the drop, {others:?}, updated {updated}");
        }
        let mut page = open();
        page.lift(3);
        page.drag(200.0);
        page.change(&[(0, 0, 1)], &[vec![200], (1..=9).collect()].concat());
        page.set("tab", Value::Int(1));
        assert_eq!(page.drop(), [], "at the drop with a new row in the old list, {others:?}");

        let mut page = open();
        page.press(3);
        page.set("tab", Value::Int(1));
        page.drag(10.0);
        page.drag(40.0);
        assert_eq!((page.lifted(), page.drop()), (None, vec![]), "at the lift, {others:?}");

        let mut page = open();
        page.set("tab", Value::Int(1));
        assert!(page.view.move_row("row-3", 5).is_err(), "list.move, {others:?}");
        assert_eq!(page.moved(), []);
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
    let source = r#"
component Page {
    state rows = [1, 2, 3]
    public func add() { rows = [0] + rows }

    HStack(spacing: 8) {
        List { for m, i in rows key m { Text("\(i):\(m)") } }
        List { for m, i in rows key m { VStack(spacing: 8, alignment: .center) { let n = i * 10; Text("\(n):\(m)").opacity(n < 0 ? 0.5 : 1) } } }
        List { for m in rows key m { Text("\(m)") } }
    }.justify(.center)
}
"#;
    let document = compiled(source);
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
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(3, |n: usize| (n / 4000).max(3));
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
                let history = settled_by_history(view.items(), view.document(), height.is_infinite().then_some(layout));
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
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

fn old_compiled(source: &str) -> Document {
    older::page("items", source).unwrap()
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
            let unnamed = || {
                let kept: Vec<&str> = source.lines().filter(|line| !line.contains("scroll.to(")).collect();
                kept.join("\n").replace(".id(\"list\")", "")
            };
            let source = if round % 4 < 2 { source.to_string() } else { unnamed() };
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

const HEADED_PAGE: &str = r#"
type Chat { id: int, head: bool, text: string }

component Named(c: Chat) {
    let name = "row \(c.id)"
    Text(name).frame(height: 20 + c.id % 5 * 9).tooltip(name)
}

component Page(chats: [Chat] = []) {
    public func jump(id: string) { scroll.to(id, .start) }

    ScrollView {
        List {
            for c in chats key c.id {
                ROW
            }
        }
    }
}
"#;

const PLAIN_ROW: &str = r#"if c.head { Text("head \(c.id)").frame(height: 24).id("r\(c.id)").sticky() }
                else if c.id % 31 == 0 { Text("row \(c.id)").frame(height: 20 + c.id % 5 * 9).id("r\(c.id)").sticky() }
                else { Text("row \(c.id)").frame(height: 20 + c.id % 5 * 9).id("r\(c.id)") }"#;

const ROWS_BEHIND_A_LET: [&str; 3] = [
    r#"let head = c.head && c.id >= 0
                let name = "r\(c.id)"
                if head { Text(name).frame(height: 24).opacity(head ? 1 : 0).id(name).sticky() }
                else if c.id % 31 == 0 { Text(name).frame(height: 20 + c.id % 5 * 9).id(name).sticky() }
                else { Text(name).frame(height: 20 + c.id % 5 * 9).id(name) }"#,
    r#"if c.head { let head = c.id + 1; let name = "r\(head - 1)"; Text(name).frame(height: 24).opacity(head < 0 ? 0 : 1).id(name).sticky() }
                else {
                    let left = c.id % 31
                    let name = "r\(c.id)"
                    if left == 0 { Text(name).frame(height: 20 + c.id % 5 * 9).id(name).sticky() }
                    else { Text(name).frame(height: 20 + c.id % 5 * 9).opacity(left > 0 ? 1 : 0).id(name) }
                }"#,
    r#"let name = "r\(c.id)"
                if c.head { let head = c.id + 1; Text("\(name) \(head)").frame(height: 24).opacity(head < 0 ? 0 : 1).id(name).sticky() }
                else if c.id % 31 == 0 { Named(c: c).accessibility(label: name).id(name).sticky() }
                else { Named(c: c).accessibility(label: name).id(name) }"#,
];

const OLD_HEADED_PAGE: &str = r#"import scroll
state chats = []
on jump(id) { scroll.to(id, "top") }
ScrollView {
    List(spacing: 0) {
        for c in chats key c.id {
            ROW
        }
    }
}
"#;

const OLD_ROWS: [&str; 2] = [
    r#"if c.head { Text("head \(c.id)").frame(height: 24).id("r\(c.id)").sticky(c.head) }
            else { Text("row \(c.id)").frame(height: 20 + c.id % 5 * 9).id("r\(c.id)").sticky(c.id % 31 == 0) }"#,
    r#"let head = c.head
            let left = c.id % 31
            let name = "r\(c.id)"
            if head { Text("head \(c.id)").frame(height: 24).id(name).sticky(head) }
            else { Text("row \(c.id)").frame(height: 20 + c.id % 5 * 9).id(name).sticky(left == 0) }"#,
];

#[test]
fn a_list_with_lets_shows_what_it_shows_without() {
    let rounds: usize =
        std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|s| s.parse().ok()).map_or(4, |n: usize| (n / 200).max(4));
    let mut random = Random(0xBB67_AE85_84CA_A73B);
    let (mut headers, mut jumps) = ([0; 4], 0);
    for round in 0..rounds * 4 {
        let (pair, len) = (round % 4, [1, 40, 1500, 20_000][round / 4 % 4]);
        let is_old = pair == 3;
        let [plain, behind] = if is_old { OLD_ROWS } else { [PLAIN_ROW, ROWS_BEHIND_A_LET[pair]] };
        let data: Shared = Rc::default();
        data.borrow_mut().insert(1, (0..len).collect());
        let owned = random.below(2) == 0;
        let mut views = [plain, behind].map(|row| {
            let document = if is_old {
                old_compiled(&OLD_HEADED_PAGE.replace("ROW", row))
            } else {
                compiled(&HEADED_PAGE.replace("ROW", row))
            };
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
            headers[pair] += usize::from(shown[0].1.is_some());
            assert_eq!(shown[1], shown[0], "\n{}", log.join("\n"));
        }
    }
    println!("{headers:?} headers, {jumps} jumps");
    assert!(headers.iter().all(|&headers| headers > rounds), "only {headers:?} headers");
    assert!(jumps > rounds * 4, "only {jumps} jumps");
}

const KEPT_PAGE: &str = r#"
type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = []) {
    state word = ""
    state opened: [int] = []
    public func jump() { ui.focus("word") }

    VStack(spacing: 8, alignment: .center) {
        HStack(spacing: 8) { Text("new") }.hidden()
        ScrollView(.horizontal) { HStack(spacing: 8) { for i in range(40) { Text("tab \(i)").frame(width: 50, height: 20) } } }.frame(height: 20)
        TextField($word, placeholder: "Search").id("word")
        ScrollView {
            List {
                for c in chats key c.id { Text("row \(c.id)").frame(height: 30).id("row \(c.id)").onTap { opened.append(c.id) } }
            }
        }.frame(height: 500)
    }.justify(.center)
}
"#;

#[test]
fn a_reloaded_page_keeps_its_focus_and_strips() {
    let data: Shared = Rc::default();
    data.borrow_mut().insert(1, (0..1000).collect());
    let host = || Box::new(LongHost { data: Rc::clone(&data), revised: Rc::default() });
    let document = compiled(KEPT_PAGE);
    let edited = compiled(&KEPT_PAGE.replace(".hidden()", "").replace("height: 30", "height: 36"));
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
    let (fixed, old_fixed) =
        ["Rectangle()", "Rect()"].map(|shape| format!("{shape}.frame(width: 30, height: 10)")).into();
    let page = |alternatives: &str| {
        compiled(&format!(
            "extern color accent\n\ncomponent Page(stretches: bool = false) {{\nVStack(alignment: .center) {{\n\
             ViewThatFits {{\n{alternatives}\n}}\nRectangle().grow(1).foreground(.accent)\n}}.justify(.center)\n}}"
        ))
    };
    let old_page = |alternatives: &str| {
        old_compiled(&format!(
            "state stretches = false\nVStack(spacing: 0) {{\nViewThatFits {{\n{alternatives}\n}}\n\
             Rect().grow(1).color(.accent)\n}}"
        ))
    };
    for (alternatives, grows, page) in [
        (format!("{fixed}.grow(stretches ? 1 : 0)"), true, &page as &dyn Fn(&str) -> Document),
        (format!("{fixed}\nRectangle().grow(1).hidden(!stretches)"), false, &page),
        (format!("{fixed}\nif stretches {{ Rectangle().grow(1) }}"), false, &page),
        (format!("{fixed}\nViewThatFits {{ Rectangle().grow(stretches ? 1 : 0) }}"), false, &page),
        (format!("{old_fixed}.frame(maxHeight: stretches ? .infinity : nil)"), true, &old_page),
        (format!("{old_fixed}\nSpacer().frame(height: stretches ? nil : 5)"), false, &old_page),
    ] {
        let document = page(&alternatives);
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
        r#"
type Chat { id: int, head: bool, text: string }

component Page(chats: [Chat] = []) {
    VStack(spacing: 8, alignment: .center) {
        for c in chats key c.id { Text("row \(c.text)") }
    }.justify(.center)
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
