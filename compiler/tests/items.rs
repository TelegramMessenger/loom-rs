use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::dump::value as print;
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile};
use loom_page::items::{ADDED, CHILDREN, Items, PROPS};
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
    folders.extend(["interpreter/pages", "runtime/pages", "benchmarks"].map(|f| root().join(f)));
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
            view.language();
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
