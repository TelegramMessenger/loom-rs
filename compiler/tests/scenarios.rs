use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::dump::{fnv, value};
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile, next};
use loom_page::curve::{Curve, Shape};
use loom_page::drawing::{Content, Entry, Look, Text};
use loom_page::host::{Format, Host, RowPlace};
use loom_page::items::NO_ITEM;
use loom_page::keyframes::Track;
use loom_page::layout::{Motion, TextSize};
use loom_page::look::{Font, NamedFont, Theme};
use loom_page::motion::{self, Running};
use loom_page::pointer::{DOWN, LEFT, MOUSE, MOVE, Pointer, UP};
use loom_page::transition;
use loom_page::view::{Event, Logic, To, View, WHOLE};
use loom_page::{Document, LongList, Node, NodeKind, Prop, PropKey, PropValue, Record, Value, file, json};

const RUN: [&str; 16] = [
    "actions",
    "await",
    "call",
    "corpus-recipes-media.recipe",
    "counter",
    "cycle",
    "emit",
    "dateparts",
    "text",
    "limit",
    "locals",
    "move",
    "shapes",
    "sources",
    "timers",
    "tree",
];
const TIMED: [&str; 6] = ["counter", "debounce", "feed", "frames", "list", "typing"];
const START: f64 = 1_750_000_000.0;
const DIFFERENCES: [(&str, &str); 1] = [("emit", "emit deep [9]")];
const CHANGED: [(&str, &str, &str); 1] = [("call", "  2 text: text=\"apples_other\"", "  2 text: text=\"apples\"")];
const ENGINE_S_OWN: [&str; 3] = ["call ui.pass ", "call ui.focus ", "call ui.returnFocus "];
const COMPARED: [&str; 9] =
    ["-- ", "state ", "call ", "emit ", "animation ", "subscribe ", "unsubscribe ", "await ", "cancel "];

fn changed<'a>(name: &str, line: &'a str) -> &'a str {
    CHANGED.iter().find(|c| c.0 == name && c.1 == line).map_or(line, |c| c.2)
}

fn compared(line: &str) -> bool {
    !ENGINE_S_OWN.iter().any(|p| line.starts_with(p)) && COMPARED.iter().any(|p| line.starts_with(p))
        || line.starts_with(|c: char| c == ' ' || c.is_ascii_digit())
}

fn number_timers(lines: &mut [String]) {
    const PREFIX: &str = "loom-timer:";
    let mut seen: Vec<String> = Vec::new();
    for line in lines {
        let mut out = String::new();
        let mut rest = line.as_str();
        while let Some(at) = rest.find(PREFIX) {
            let start = at + PREFIX.len();
            let end = rest[start..].find(|c: char| !c.is_ascii_digit()).map_or(rest.len(), |e| start + e);
            let handle = &rest[start..end];
            let number = match seen.iter().position(|h| h == handle) {
                Some(i) => i + 1,
                None => {
                    seen.push(handle.to_string());
                    seen.len()
                }
            };
            out.push_str(&rest[..start]);
            out.push_str(&number.to_string());
            rest = &rest[end..];
        }
        out.push_str(rest);
        *line = out;
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn libraries() -> Libraries {
    let mut libraries = Libraries::standard();
    for folder in ["tests/compiler/libraries", "tests/runtime/libraries"] {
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
    libraries
}

fn scenarios(folder: &str) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(root().join(folder))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "scenario"))
        .collect();
    paths.sort();
    paths
}

fn header<'a>(script: &'a str, key: &str) -> Option<&'a str> {
    script.lines().find_map(|line| line.trim().strip_prefix(key)?.strip_prefix(' ').map(str::trim))
}

#[test]
fn every_scenario_page_compiles() {
    let libraries = libraries();
    let mut failures = Vec::new();
    let mut count = 0;
    for folder in ["tests/runtime", "tests/benchmarks", "tests/layout"] {
        for path in scenarios(folder) {
            let script = fs::read_to_string(&path).unwrap();
            let page = header(&script, "page").expect("a scenario names its page");
            let prelude = header(&script, "prelude")
                .map(|p| Prelude::parse(&fs::read_to_string(root().join(p)).unwrap()).unwrap());
            let source = fs::read_to_string(root().join(page)).unwrap();
            let options = Options {
                prelude: prelude.as_ref(),
                libraries: &libraries,
                resolver: None,
                source_id: None,
                lints: false,
                pixels: false,
            };
            if let Err(error) = compile(&source, &options) {
                failures.push(format!("{}: {error}", path.display()));
            }
            count += 1;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(count >= 20, "only {count} scenarios");
}

#[derive(Clone)]
struct Step {
    line: String,
    verb: String,
    name: String,
    value: Value,
}

#[derive(Clone)]
struct Script {
    page: String,
    prelude: Option<String>,
    check: Option<String>,
    runs: usize,
    returns: HashMap<String, Value>,
    setup: Vec<Step>,
    measured: Vec<Step>,
}

fn script(path: &Path) -> Script {
    let mut script = Script {
        page: String::new(),
        prelude: None,
        check: None,
        runs: 1,
        returns: HashMap::new(),
        setup: vec![],
        measured: vec![],
    };
    let mut measuring = false;
    for line in fs::read_to_string(path).unwrap().lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(3, ' ');
        let verb = parts.next().unwrap();
        let name = parts.next().unwrap_or("").to_string();
        let rest = parts.next().unwrap_or("");
        match verb {
            "page" => script.page = name,
            "prelude" => script.prelude = Some(name),
            "check" => script.check = Some(name),
            "runs" => script.runs = name.parse().unwrap(),
            "measure" => measuring = true,
            "returns" => {
                _ = script.returns.insert(name, json::read(rest.as_bytes(), usize::MAX, 64, false).expect(line))
            }
            _ => {
                let value = if rest.is_empty() {
                    Value::Null
                } else {
                    json::read(rest.as_bytes(), usize::MAX, 64, false).expect(line)
                };
                let step = Step { line: line.to_string(), verb: verb.to_string(), name, value };
                if measuring { script.measured.push(step) } else { script.setup.push(step) }
            }
        }
    }
    script
}

#[derive(Default)]
struct Calls {
    log: Vec<String>,
    subscriptions: Vec<(String, u64, usize)>,
    count: usize,
    awaits: Vec<(String, u64, usize)>,
    pending: Vec<(String, u64, usize)>,
}

struct Recorder {
    calls: Rc<RefCell<Calls>>,
    names: Vec<String>,
    returns: HashMap<String, Value>,
    rows: Reads,
    data: Data,
    finds: Finds,
}

type Data = Rc<RefCell<HashMap<u64, Vec<i64>>>>;
type Finds = Box<dyn FnMut(&Data, u64, &Value) -> RowPlace>;

fn row(list: u64, n: i64) -> Value {
    let pairs = [("id", Value::Int(list as i64 * 1_000_000 + n)), ("n", Value::Int(n))];
    Value::Record(Record::from_pairs(pairs.into_iter().map(|(k, v)| (Rc::from(k), v))))
}

impl Host for Recorder {
    fn subscribe(&mut self, subscription: u64, function: u32, args: &[Value]) -> Option<Value> {
        let mut calls = self.calls.borrow_mut();
        calls.count += 1;
        let (name, number) = (self.names[function as usize].clone(), calls.count);
        calls.log.push(format!("subscribe {name} #{number} {}", value(&Value::list(args.to_vec()))));
        calls.subscriptions.push((name, subscription, number));
        None
    }

    fn unsubscribe(&mut self, subscription: u64) {
        let mut calls = self.calls.borrow_mut();
        if let Some(&(ref name, _, number)) = calls.subscriptions.iter().find(|s| s.1 == subscription) {
            let line = format!("unsubscribe {name} #{number}");
            calls.log.push(line);
        }
    }

    fn call(&mut self, function: u32, _: &[Value]) -> Value {
        self.returns.get(&self.names[function as usize]).cloned().unwrap_or_default()
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, list: u64, first: u64, count: u64) -> Vec<Value> {
        self.rows.borrow_mut().push((list, first, count));
        let data = self.data.borrow();
        (first..first + count)
            .map(|i| row(list, data.get(&list).map_or(i as i64, |d| d.get(i as usize).copied().unwrap_or(-1))))
            .collect()
    }

    fn row_with_key(&mut self, list: u64, key: &Value) -> RowPlace {
        (self.finds)(&self.data, list, key)
    }

    fn measure_text(&mut self, text: &Text, max_width: f64) -> TextSize {
        let size = text.runs.first().map_or(16.0, |r| r.font.size);
        let advance = size / 2.0;
        let fit = max_width / advance.max(0.001);
        let most = if fit.is_finite() && fit < 1e9 { (fit.floor() as usize).max(1) } else { usize::MAX };
        let content: String = text.runs.iter().map(|r| &*r.text).collect();
        let mut lines = lines(&content, most);
        if text.max_lines > 0 && lines.len() > text.max_lines as usize {
            lines.truncate(text.max_lines as usize);
        }
        let height = lines.len() as f64 * size * 1.2;
        TextSize {
            width: lines.iter().max().copied().unwrap_or(0) as f64 * advance,
            height,
            baseline: size,
            last_baseline: height - size * 1.2 + size,
            lines: lines.len() as u32,
        }
    }

    fn measure(&mut self, look: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        matches!(look.content, Content::Image { .. }).then_some((20.0, 20.0))
    }
}

fn lines(text: &str, most: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        let mut line: isize = -1;
        for word in paragraph.split(' ') {
            let mut w = word.chars().count();
            if line >= 0 && line as usize + 1 + w <= most {
                line += 1 + w as isize;
                continue;
            }
            if line >= 0 {
                out.push(line as usize);
            }
            while w > most {
                out.push(most);
                w -= most;
            }
            line = w as isize;
        }
        out.push(line.max(0) as usize);
    }
    out
}

fn theme() -> Theme {
    let body = Font { family: "".into(), size: 16.0, weight: 400, flags: 0 };
    let mut theme = Theme::default();
    theme.fonts.insert("body".into(), NamedFont { font: body, line_height: 0.0 });
    theme
}

fn number(v: f64) -> String {
    if v == v.round() {
        return format!("{}", v as i64);
    }
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn frames(view: &View) -> String {
    frames_on(view, false)
}

fn frames_on(view: &View, visible: bool) -> String {
    let (items, document) = (view.items(), view.document());
    let layout = view.layout().unwrap();
    let transparent = |i: u32| items.is_row(i) || document.nodes[items.node(i) as usize].kind.is_transparent();
    let hidden =
        |i: u32| !items.is_row(i) && items.value_of(document, i, PropKey::Hidden).is_some_and(|v| v.is_truthy());
    let absolute = |item: u32| {
        let f = layout.exact_frame(item);
        let (mut x, mut y) = (f.x, f.y);
        let mut at = items.parent(item);
        while at != NO_ITEM {
            if !transparent(at) || at == items.root() {
                let p = layout.exact_frame(at);
                x += p.x;
                y += p.y;
            }
            at = items.parent(at);
        }
        (x, y)
    };
    let offscreen = |row: u32| {
        if !visible || !items.is_row(row) || items.lazy(items.parent(row)).is_none() {
            return false;
        }
        let mut scroll = items.parent(row);
        while scroll != NO_ITEM && !document.nodes[items.node(scroll) as usize].kind.is_scroll() {
            scroll = items.parent(scroll);
        }
        let Some(at) = layout.target(scroll) else { return false };
        let top = absolute(scroll).1 + at;
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut inside = vec![row];
        while let Some(i) = inside.pop() {
            if !transparent(i) {
                let y = absolute(i).1;
                lo = lo.min(y);
                hi = hi.max(y + layout.exact_frame(i).height);
            }
            inside.extend_from_slice(items.children(i));
        }
        hi <= top || lo >= top + layout.exact_frame(scroll).height
    };
    let mut lines = Vec::new();
    let mut stack = vec![(items.root(), 0)];
    while let Some((item, depth)) = stack.pop() {
        if offscreen(item) {
            continue;
        }
        let mut line = "  ".repeat(depth);
        let node = &document.nodes[items.node(item) as usize];
        if items.is_row(item) {
            line.push_str("row");
        } else {
            line.push_str(&format!("{} {}", items.node(item), node.kind.name()));
        }
        if !items.key(item).is_null() && !matches!(items.key(item), Value::LongList(_)) {
            line.push_str(&format!(" key {}", value(items.key(item))));
        }
        if !transparent(item) && !hidden(item) {
            let f = layout.exact_frame(item);
            let (x, y) = absolute(item);
            line.push_str(&format!(": {} {} {} {}", number(x), number(y), number(f.width), number(f.height)));
            if node.kind.is_scroll()
                && let (Some(to), Some(length)) = (layout.target(item), layout.length(item))
            {
                line.push_str(&format!(" @ {} {}", number(to), number(length)));
            }
        }
        lines.push(line);
        stack.extend(items.children(item).iter().rev().map(|&c| (c, depth + 1)));
    }
    lines.join("\n")
}

fn frame(line: &str) -> Option<(&str, [f64; 4])> {
    let (name, numbers) = line.split_once(": ")?;
    let mut out = [0.0; 4];
    let mut parts = numbers.split(' ');
    for v in &mut out {
        *v = parts.next()?.parse().ok()?;
    }
    Some((name, out))
}

struct Parents(Vec<(usize, [f64; 2], [f64; 2])>);

impl Parents {
    fn close(&mut self, swift: &str, engine: &str) -> bool {
        let (Some((a, s)), Some((b, e))) = (frame(swift), frame(engine)) else { return swift == engine };
        let depth = a.len() - a.trim_start().len();
        while self.0.last().is_some_and(|p| p.0 >= depth) {
            self.0.pop();
        }
        let (ps, pe) = self.0.last().map_or(([0.0; 2], [0.0; 2]), |p| (p.1, p.2));
        self.0.push((depth, [s[0], s[1]], [e[0], e[1]]));
        let near = |x: f64, y: f64| (x - y).abs() <= 1.0 + 1e-9;
        let scrolled = |line: &str| -> Option<[f64; 2]> {
            let mut parts = line.split_once(" @ ")?.1.split(' ').map(|v| v.parse::<f64>().ok());
            Some([parts.next()??, parts.next()??])
        };
        let same_scroll = match (scrolled(swift), scrolled(engine)) {
            (Some(s), Some(e)) => near(s[0], e[0]) && near(s[1], e[1]),
            (s, e) => s.is_none() && e.is_none(),
        };
        a == b
            && same_scroll
            && near(s[0] - ps[0], e[0] - pe[0])
            && near(s[1] - ps[1], e[1] - pe[1])
            && near(s[2], e[2])
            && near(s[3], e[3])
    }
}

struct Run {
    view: View,
    now: f64,
    calls: Rc<RefCell<Calls>>,
}

impl Run {
    fn load(script: &Script, libraries: &Libraries) -> Run {
        Run::load_source(script, &fs::read_to_string(root().join(&script.page)).unwrap(), libraries)
    }

    fn load_source(script: &Script, source: &str, libraries: &Libraries) -> Run {
        let prelude =
            script.prelude.as_ref().map(|p| Prelude::parse(&fs::read_to_string(root().join(p)).unwrap()).unwrap());
        let options = Options {
            prelude: prelude.as_ref(),
            libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let document: Document = compile(source, &options).unwrap().document;
        let names = document.functions.iter().map(|f| f.to_string()).collect();
        let calls = Rc::new(RefCell::new(Calls::default()));
        let recorder = Recorder {
            calls: calls.clone(),
            names,
            returns: script.returns.clone(),
            rows: Rc::default(),
            data: Rc::default(),
            finds: Box::new(|_, _, _| RowPlace::Unknown),
        };
        let view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(recorder));
        Run { view, now: START, calls }
    }

    fn drain(&mut self) {
        let mut calls = self.calls.borrow_mut();
        while let Some(event) = self.view.next_event() {
            let functions = &self.view.document().functions;
            let line = match event {
                Event::Call { function, args } => {
                    format!("call {} {}", functions[function as usize], value(&Value::list(args)))
                }
                Event::Named { name, args } => format!("emit {name} {}", value(&Value::list(args))),
                Event::Await { call, function, args } => {
                    let number = calls.awaits.len() + 1;
                    let name = functions[function as usize].to_string();
                    calls.awaits.push((name.clone(), call, number));
                    calls.pending.push((name.clone(), call, number));
                    format!("await {name} #{number} {}", value(&Value::list(args)))
                }
                Event::Cancel { call, .. } => {
                    let found = calls.awaits.iter().find(|a| a.1 == call).map(|a| (a.0.clone(), a.2));
                    let (name, number) = found.unwrap_or_else(|| panic!("cancel of an unknown call {call}"));
                    format!("cancel {name} #{number}")
                }
                Event::State { .. }
                | Event::Failed { .. }
                | Event::Scroll { .. }
                | Event::Focus { .. }
                | Event::Choose { .. }
                | Event::Glide { .. } => continue,
            };
            calls.log.push(line);
        }
    }

    fn update(&mut self, now: f64) {
        self.view.update(now);
        self.drain();
    }

    fn play(&mut self, step: &Step) {
        match step.verb.as_str() {
            "time" | "wait" => {
                let target = self.now + step.name.parse::<f64>().unwrap_or_else(|_| panic!("no time: {}", step.line));
                while self.view.next() <= target {
                    let next = self.view.next();
                    self.update(next);
                }
                self.now = target;
            }
            "send" => {
                let args = step.value.as_list().unwrap_or(&[]).to_vec();
                self.view.send(&step.name, &args);
            }
            "set" => {
                let slot = self.view.slot(&step.name).unwrap_or_else(|| panic!("no state: {}", step.line));
                self.view.set(slot, step.value.clone());
            }
            "tap" => assert!(self.view.tap(&step.name), "nothing to tap: {}", step.line),
            "move" => {
                let to = step.value.as_int().unwrap_or_else(|| panic!("no index: {}", step.line));
                if let Err(problem) = self.view.move_row(&step.name, to as u64) {
                    panic!("cannot move: {problem}: {}", step.line);
                }
            }
            "long" => {
                let slot = self.view.slot(&step.name).unwrap_or_else(|| panic!("no state: {}", step.line));
                let len = step.value.as_int().unwrap_or_else(|| panic!("no length: {}", step.line));
                self.view.set(slot, long(1, len as u64));
            }
            "rows" => {
                let slot = self.view.slot(&step.name).unwrap_or_else(|| panic!("no state: {}", step.line));
                let len = step.value.as_int().unwrap_or_else(|| panic!("no length: {}", step.line));
                self.view.set(slot, Value::list((0..len).map(|n| row(1, n)).collect()));
            }
            "scroll" => {
                let y = step.name.parse().unwrap_or_else(|_| panic!("nothing to scroll: {}", step.line));
                self.view.scrolled(scroll_id(&self.view), y, y);
            }
            "size" => self.view.resize(step.name.parse().unwrap(), step.value.as_double().unwrap(), 1.0),
            "deliver" => {
                let found = self.calls.borrow().subscriptions.iter().rev().find(|s| s.0 == step.name).map(|s| s.1);
                let subscription = found.unwrap_or_else(|| panic!("no source: {}", step.line));
                self.view.deliver(subscription, step.value.clone());
            }
            "answer" | "fail" => {
                let (name, number) = match step.name.split_once('#') {
                    Some((name, number)) => (name, number.parse::<usize>().ok()),
                    None => (step.name.as_str(), None),
                };
                let mut calls = self.calls.borrow_mut();
                let at = calls.pending.iter().position(|p| p.0 == name && number.is_none_or(|n| p.2 == n));
                let call = calls.pending.remove(at.unwrap_or_else(|| panic!("no call: {}", step.line))).1;
                drop(calls);
                let answer = step.value.clone();
                self.view.answer(call, if step.verb == "fail" { Err(answer) } else { Ok(answer) });
            }
            verb => panic!("can't {verb} yet: {}", step.line),
        }
        self.drain();
        self.update(self.now);
    }
}

struct Report {
    last: Vec<Value>,
    tree: String,
    out: Vec<String>,
    frames: bool,
    visible: bool,
}

fn tree(view: &View) -> String {
    let (items, document) = (view.items(), view.document());
    let mut lines = Vec::new();
    let mut stack = vec![(items.root(), 0)];
    while let Some((item, depth)) = stack.pop() {
        let mut line = "  ".repeat(depth);
        let node = &document.nodes[items.node(item) as usize];
        if items.is_row(item) {
            line.push_str("row");
        } else {
            line.push_str(&format!("{} {}", items.node(item), node.kind.name()));
        }
        if !items.key(item).is_null() {
            line.push_str(&format!(" key {}", value(items.key(item))));
        }
        if !items.is_row(item) {
            let mut shown = Vec::new();
            let mut k = 0;
            for p in &node.props {
                let text = match &p.value {
                    PropValue::Constant(c) => value(c),
                    PropValue::Expr(_) => {
                        k += 1;
                        value(&items.values(item)[k - 1])
                    }
                    PropValue::Binding(s) => {
                        k += 1;
                        format!("${}", document.state[*s as usize].name)
                    }
                    PropValue::Action(a) => format!("action {a}"),
                };
                shown.push(format!("{}={text}", p.key.name()));
            }
            if !shown.is_empty() {
                line.push_str(": ");
                line.push_str(&shown.join(" "));
            }
        }
        lines.push(line);
        stack.extend(items.children(item).iter().rev().map(|&c| (c, depth + 1)));
    }
    lines.join("\n")
}

impl Report {
    fn record(&mut self, run: &mut Run, heading: &str) {
        let view = &mut run.view;
        self.out.push(format!("-- {heading}"));
        self.out.append(&mut run.calls.borrow_mut().log);
        for (i, v) in view.slots().iter().enumerate() {
            if self.last.get(i) != Some(v) {
                self.out.push(format!("state {} = {}", view.document().state[i].name, value(v)));
            }
        }
        self.last = view.slots().to_vec();
        let animation = view.take_animation();
        if animation > 0.0 {
            self.out.push(format!("animation {}", value(&Value::Double(animation))));
        }
        let now = if self.frames { frames_on(view, self.visible) } else { tree(view) };
        if now != self.tree {
            self.out.extend(now.lines().map(String::from));
            self.tree = now;
        }
    }
}

#[test]
fn scenarios_give_swift_answers() {
    let libraries = libraries();
    let mut failures = Vec::new();
    for name in RUN {
        let script = script(&root().join(format!("tests/runtime/{name}.scenario")));
        let mut run = Run::load(&script, &libraries);
        let mut report =
            Report { last: Vec::new(), tree: String::new(), out: Vec::new(), frames: false, visible: false };
        run.update(START);
        report.record(&mut run, "load");
        for step in script.setup.iter().chain(&script.measured) {
            run.play(step);
            report.record(&mut run, &step.line);
        }
        number_timers(&mut report.out);
        let answers = fs::read_to_string(root().join(format!("tests/runtime/answers/{name}.txt"))).unwrap();
        let expected: Vec<&str> = answers
            .lines()
            .filter(|l| compared(l))
            .filter(|l| !DIFFERENCES.contains(&(name, l)))
            .map(|l| changed(name, l))
            .collect();
        if let Some(at) = (0..expected.len().max(report.out.len()))
            .find(|&i| expected.get(i).copied() != report.out.get(i).map(String::as_str))
        {
            failures.push(format!(
                "{name}, line {at}: Swift {:?}, the engine {:?}",
                expected.get(at),
                report.out.get(at)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn benchmarks_end_where_swift_does() {
    let libraries = libraries();
    for name in TIMED {
        let script = script(&root().join(format!("tests/benchmarks/{name}.scenario")));
        let mut run = Run::load(&script, &libraries);
        run.update(START);
        for step in &script.setup {
            run.play(step);
        }
        for _ in 0..script.runs {
            for step in &script.measured {
                run.play(step);
            }
        }
        let hash = fnv(&value(&Value::list(run.view.slots().to_vec())));
        assert_eq!(Some(hash.as_str()), script.check.as_deref(), "{name}");
    }
}

#[test]
fn handlers_run_in_a_small_stack() {
    let mut nested = String::from("count += 1");
    for i in 0..14 {
        nested = format!("if count > {i} {{ {nested} }} else {{ count += 1 }}");
    }
    let mut tree = String::from("Text(\"\\(count + i + j)\")");
    for depth in 0..24 {
        tree = if depth % 2 == 0 {
            format!("for i in range(count % 3 + 1) {{ VStack {{ {tree} }} }}")
        } else {
            format!("if count % 2 == {} {{ let j = count {tree} }} else {{ HStack {{ {tree} }} }}", depth % 4 / 2)
        };
    }
    let tree = format!("VStack {{ let i = 0\n let j = 1\n {tree} }}");
    let source = format!(
        "title \"Stack\"\nstate count = 0\non deep(n) {{\n    {nested}\n    if n < 20 {{ emit(\"deep\", n + 1) }}\n}}\n\
         on spin() {{ for i in range(200000) {{ emit(\"deep\", 0) }} }}\n{tree}\n"
    );
    let libraries = libraries();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(&source, &options).unwrap().document;
    let logic = Arc::new(Logic::prepare(&document));
    let bytes = loom_page::file::write(&document);
    let count = std::thread::Builder::new()
        .stack_size(256 << 10)
        .spawn(move || {
            let mut view = View::new(logic, loom_page::file::read(&bytes).unwrap());
            view.send("deep", &[Value::Int(0)]);
            view.update(0.0);
            view.send("spin", &[]);
            view.update(0.0);
            assert!(view.items().len() > 50);
            view.slots()[0].as_int()
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(count.is_some_and(|c| c > 9), "{count:?}");
}

fn layout_differences(
    name: &str,
    script: &Script,
    libraries: &Libraries,
    visible: bool,
    failures: &mut Vec<String>,
) -> String {
    let mut run = Run::load(script, libraries);
    run.view.set_theme(theme());
    let mut steps = script.setup.iter().chain(&script.measured).peekable();
    if let Some(first) = steps.next_if(|s| s.verb == "size") {
        run.play(first);
    }
    let mut report = Report { last: Vec::new(), tree: String::new(), out: Vec::new(), frames: true, visible };
    run.update(START);
    report.record(&mut run, "load");
    for step in steps {
        run.play(step);
        report.record(&mut run, &step.line);
    }
    let document = run.view.document();
    let long = script.setup.iter().chain(&script.measured).filter(|s| s.verb == "long" || visible && s.verb == "rows");
    let bound: Vec<String> = document
        .nodes
        .iter()
        .flat_map(|n| &n.props)
        .filter(|p| p.key.is_slot_target())
        .filter_map(|p| match &p.value {
            PropValue::Constant(Value::Int(s)) => Some(format!("state {} = ", document.state[*s as usize].name)),
            _ => None,
        })
        .chain(long.map(|s| format!("state {} = ", s.name)))
        .collect();
    let unbound = |l: &&str| !bound.iter().any(|b| l.starts_with(b.as_str()));
    let answers = fs::read_to_string(root().join(format!("tests/layout/answers/{name}.txt"))).unwrap();
    let swift = sections(answers.lines().filter(|l| compared(l)).filter(unbound));
    let engine = sections(report.out.iter().map(String::as_str).filter(unbound));
    let mut found = String::new();
    let (mut swift_tree, mut engine_tree): (&[&str], &[&str]) = (&[], &[]);
    for i in 0..swift.len().max(engine.len()) {
        let (Some(s), Some(e)) = (swift.get(i), engine.get(i)) else {
            failures.push(format!("{name}: Swift has {} steps, the engine {}", swift.len(), engine.len()));
            break;
        };
        if s.0 != e.0 {
            failures.push(format!("{name} {}: the engine has {:?}", s.0.join(" / "), e.0.join(" / ")));
            continue;
        }
        swift_tree = s.1.as_deref().unwrap_or(swift_tree);
        engine_tree = e.1.as_deref().unwrap_or(engine_tree);
        let mut parents = Parents(Vec::new());
        for k in 0..swift_tree.len().max(engine_tree.len()) {
            let (a, b) = (swift_tree.get(k).copied().unwrap_or(""), engine_tree.get(k).copied().unwrap_or(""));
            if !parents.close(a, b) {
                found.push_str(&format!("{}\n- {a}\n+ {b}\n", s.0[0]));
            }
        }
    }
    found
}

#[test]
fn layout_gives_swift_frames() {
    let libraries = libraries();
    let mut failures = Vec::new();
    for path in scenarios("tests/layout") {
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        let script = script(&path);
        let visible = script.setup.iter().chain(&script.measured).any(|s| s.verb == "long");
        let found = layout_differences(&name, &script, &libraries, visible, &mut failures);
        if visible {
            let mut state = script.clone();
            for step in state.setup.iter_mut().chain(&mut state.measured) {
                if step.verb == "long" {
                    step.verb = "rows".into();
                }
            }
            let rows = layout_differences(&name, &state, &libraries, true, &mut failures);
            if rows != found {
                failures.push(format!("{name}: rows in state differ from Swift's otherwise than the app's:\n{rows}"));
            }
        }
        let path = root().join(format!("tests/layout/differences/{name}.txt"));
        if std::env::var_os("LOOM_LAYOUT_WRITE").is_some() {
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

fn unmirrored(ltr: &View, rtl: &View, at: &str) -> Vec<String> {
    let (items, document) = (ltr.items(), ltr.document());
    let (left, right) = (ltr.layout().unwrap(), rtl.layout().unwrap());
    let transparent = |i: u32| items.is_row(i) || document.nodes[items.node(i) as usize].kind.is_transparent();
    let hidden =
        |i: u32| !items.is_row(i) && items.value_of(document, i, PropKey::Hidden).is_some_and(|v| v.is_truthy());
    let mut faults = Vec::new();
    let mut stack = vec![(items.root(), NO_ITEM)];
    while let Some((item, parent)) = stack.pop() {
        if hidden(item) {
            continue;
        }
        if rtl.items().id(item) != items.id(item) {
            faults.push(format!("{at}: item {item} is another item from right to left"));
            continue;
        }
        let laid = parent == NO_ITEM || !transparent(item);
        if laid {
            let (l, r) = (left.exact_frame(item), right.exact_frame(item));
            let x = if parent == NO_ITEM { l.x } else { right.exact_frame(parent).width - l.x - l.width };
            if (r.x, r.y, r.width, r.height) != (x, l.y, l.width, l.height) {
                let kind = document.nodes[items.node(item) as usize].kind.name();
                faults.push(format!("{at}: {kind} {item} is at {r:?} from right to left, not x {x} of {l:?}"));
            }
            for (what, l, r) in [
                ("text", left.text_box(item), right.text_box(item)),
                ("content", left.content_box(item), right.content_box(item)),
            ] {
                let x = if l.width.is_finite() { right.exact_frame(item).width - l.x - l.width } else { l.x };
                if (r.x, r.y, r.width, r.height) != (x, l.y, l.width, l.height) {
                    faults
                        .push(format!("{at}: the {what} of {item} is at {r:?} from right to left, not x {x} of {l:?}"));
                }
            }
        }
        let inner = if laid { item } else { parent };
        stack.extend(items.children(item).iter().map(|&c| (c, inner)));
    }
    faults
}

#[test]
fn right_to_left_frames_mirror_left_to_right_ones() {
    let libraries = libraries();
    let mut faults = Vec::new();
    for path in scenarios("tests/layout") {
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        let script = script(&path);
        let mut runs = [Run::load(&script, &libraries), Run::load(&script, &libraries)];
        runs[0].view.set_theme(theme());
        runs[1].view.set_theme(Theme { right_to_left: true, ..theme() });
        let mut steps = script.setup.iter().chain(&script.measured).peekable();
        let first = steps.next_if(|s| s.verb == "size");
        for run in &mut runs {
            if let Some(first) = first {
                run.play(first);
            }
            run.update(START);
        }
        faults.extend(unmirrored(&runs[0].view, &runs[1].view, &format!("{name} load")));
        for step in steps {
            for run in &mut runs {
                run.play(step);
            }
            faults.extend(unmirrored(&runs[0].view, &runs[1].view, &format!("{name} {}", step.line)));
        }
    }
    faults.truncate(40);
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn rows_that_scroll_in_never_animate() {
    for offset in ["", "(offset: $at)"] {
        scroll_in_rows(&format!(
            "title \"Long\"\nmeta structuralAnimation = 0.3\nstate rows = 0\nstate at = 0.0\nScrollView{offset} {{\n    \
             List {{\n        for r in rows key r.id {{ Text(\"row \\(r.n)\").frame(height: 30 + r.n % 7 * 9) }}\n    \
             }}\n}}\n"
        ));
    }
}

fn scroll_in_rows(page: &str) {
    let script = Script {
        page: String::new(),
        prelude: None,
        check: None,
        runs: 1,
        returns: HashMap::new(),
        setup: vec![],
        measured: vec![],
    };
    let step = |line: &str, verb: &str, name: &str, value: Value| Step {
        line: line.to_string(),
        verb: verb.to_string(),
        name: name.to_string(),
        value,
    };
    let mut run = Run::load_source(&script, page, &libraries());
    run.view.set_theme(theme());
    run.play(&step("size 400 800", "size", "400", Value::Double(800.0)));
    run.update(START);
    run.play(&step("long rows 300", "long", "rows", Value::Int(300)));
    let moving = |run: &Run| {
        let drawing = run.view.drawing().unwrap();
        drawing
            .entries()
            .iter()
            .filter(|e| run.view.animations().runs(e.item).iter().any(|r| r.start >= run.now))
            .count()
    };
    for y in [600, 1200, 1800] {
        run.now += 10.0;
        run.play(&step(&format!("scroll {y}"), "scroll", &y.to_string(), Value::Null));
        assert_eq!((run.view.animations().animation(), moving(&run)), (0.0, 0), "scrolled to {y} in\n{page}");
    }
    run.now += 10.0;
    run.play(&step("long rows 290", "long", "rows", Value::Int(290)));
    assert_eq!(run.view.animations().animation(), 0.3, "a change to the rows animates");
}

const MOTION: [&str; 8] =
    ["basics", "curves", "properties", "structure", "transitions", "matched", "keyframes", "move"];

fn swift_curve(tail: &str) -> String {
    let words: Vec<&str> = tail.split(' ').collect();
    let after = |key: &str| words.iter().position(|w| *w == key).and_then(|i| words.get(i + 1)).copied();
    if let Some(mass) = after("mass") {
        let spring = format!("spring({mass} {} {})", after("stiffness").unwrap(), after("damping").unwrap());
        return match after("speed") {
            Some(speed) => {
                let length: f64 = after("duration").unwrap().parse().unwrap();
                format!("{spring} {} in {}", number(length), number(length / speed.parse::<f64>().unwrap()))
            }
            None => spring,
        };
    }
    let shape = match words.iter().find(|w| w.starts_with("bezier(")) {
        None => "linear".to_string(),
        Some(_) if tail.contains("bezier(0 0 1 1)") => "linear".to_string(),
        Some(_) => tail[tail.find("bezier(").unwrap()..].split(')').next().unwrap().to_string() + ")",
    };
    let mut out = format!("{} {shape}", after("duration").unwrap());
    if let Some(begin) = after("begin") {
        out.push_str(&format!(" after {begin}"));
    }
    out
}

struct SwiftItem<'a> {
    name: String,
    frame: [f64; 4],
    animations: Vec<(&'a str, &'a str)>,
}

fn swift_keyframes(name: &str, key: &str, rest: &str) -> Option<String> {
    let track = key.strip_prefix("loom.kf.")?;
    if track.ends_with(".edge") {
        return Some(String::new());
    }
    let body = match rest.strip_prefix("group [") {
        Some(inner) => inner.rsplit_once("] ")?.0,
        None => rest,
    };
    let (values, tail) = body.split_once('[')?.1.split_once("] ")?;
    let values: Vec<String> = values
        .split(", ")
        .map(|v| match v.parse::<f64>() {
            Ok(n) => number(n),
            Err(_) => v.to_string(),
        })
        .collect();
    let words: Vec<&str> = tail.split(' ').collect();
    let after = |w: &str| words.iter().position(|x| *x == w).and_then(|i| words.get(i + 1)).copied();
    let at = tail.strip_prefix("at [").and_then(|t| t.split_once(']')).map(|(a, _)| format!(" at [{a}]"));
    let curves: Vec<String> = tail
        .split("curves ")
        .nth(1)
        .map(|c| c.split(" duration").next().unwrap_or(""))
        .unwrap_or("")
        .split(", ")
        .map(|c| if c == "bezier(0 0 1 1)" { "linear".to_string() } else { c.to_string() })
        .collect();
    let repeat = match after("repeat") {
        Some("inf") => f64::INFINITY,
        Some(r) => r.parse().unwrap(),
        None => 1.0,
    };
    let reverses = words.contains(&"autoreverses");
    let times = repeat * if reverses { 2.0 } else { 1.0 };
    let begin = after("begin").map(|b| format!(" after {b}")).unwrap_or_default();
    Some(format!(
        "#{name} keyframes {track} [{}]{} curves [{}] {}{begin} times {}{}",
        values.join(", "),
        at.unwrap_or_default(),
        curves.join(", "),
        after("duration")?,
        if times.is_infinite() { "inf".to_string() } else { number(times) },
        if reverses { " reverses" } else { "" }
    ))
}

fn engine_keyframes(name: &str, track: &Track, frame: [f64; 4], now: f64, out: &mut Vec<String>) {
    let keys = &track.keys;
    let n = keys.len();
    let even = keys.iter().enumerate().all(|(i, k)| (k.at - i as f64 / (n - 1) as f64).abs() < 1e-9);
    let at = if even {
        String::new()
    } else {
        format!(" at [{}]", keys.iter().map(|k| number(k.at)).collect::<Vec<_>>().join(", "))
    };
    let curves: Vec<String> = keys[..n - 1]
        .iter()
        .map(|k| match k.curve {
            Shape::Bezier(a, b, c, d) => format!("bezier({} {} {} {})", number(a), number(b), number(c), number(d)),
            _ => "linear".to_string(),
        })
        .collect();
    let rgba = |v: [f64; 4]| format!("rgba({} {} {} {})", number(v[1]), number(v[2]), number(v[3]), number(v[0]));
    let (name_of, values): (&str, Vec<String>) = match (track.property, track.components) {
        (motion::BACKGROUND, _) => ("background", keys.iter().map(|k| rgba(k.value)).collect()),
        (motion::ROTATION, _) => ("rotation", keys.iter().map(|k| number(k.value[0].to_radians())).collect()),
        (property, mask) => {
            let c = mask.trailing_zeros() as usize;
            let name = match (property, mask) {
                (motion::OPACITY, _) => "opacity",
                (motion::SCALE, 0b11) => "scale",
                (motion::SCALE, 0b1) => "scaleX",
                (motion::SCALE, _) => "scaleY",
                (motion::OFFSET, 0b1) => "x",
                (motion::OFFSET, _) => "y",
                (motion::FRAME, 0b100) => "width",
                (motion::FRAME, _) => "height",
                _ => "property",
            };
            let base = if property == motion::FRAME { frame[c] } else { 0.0 };
            (name, keys.iter().map(|k| number(k.value[c] + base)).collect())
        }
    };
    let times = if track.times.is_infinite() { "inf".to_string() } else { number(track.times) };
    let reverses = if track.reverses { " reverses" } else { "" };
    let delay = track.start - now;
    let after = if delay > 0.0 { format!(" after {}", number(delay)) } else { String::new() };
    {
        out.push(format!(
            "#{name} keyframes {name_of} [{}]{at} curves [{}] {}{after} times {times}{reverses}",
            values.join(", "),
            curves.join(", "),
            number(track.duration),
        ));
    }
}

fn swift_item(SwiftItem { name, frame, animations }: SwiftItem, out: &mut Vec<String>) {
    let (mut moved, mut sized, mut curve) = ([0.0; 2], [0.0; 2], None);
    for (key, rest) in animations {
        if let Some(line) = swift_keyframes(&name, key, rest) {
            if !line.is_empty() {
                out.push(line);
            }
            continue;
        }
        let rest = match rest.strip_prefix("group [") {
            Some(inner) => inner.split_once("] ").unwrap().0,
            None => rest,
        };
        let (left, right) = rest.split_once(" -> ").unwrap();
        let mut words = left.splitn(3, ' ');
        let (_, path, from) = (words.next().unwrap(), words.next().unwrap(), words.next().unwrap());
        let (to, tail) = match right.strip_prefix('(') {
            Some(inner) => {
                let (v, t) = inner.split_once(") ").unwrap_or((inner.trim_end_matches(')'), ""));
                (format!("({v})"), t)
            }
            None => right.split_once(' ').map_or((right.to_string(), ""), |(v, t)| (v.to_string(), t)),
        };
        let numbers = || -> Vec<f64> { from.trim_matches(['(', ')']).split(' ').map(|v| v.parse().unwrap()).collect() };
        match key {
            k if k.starts_with("appear") || k.starts_with("retire") => {
                let leaving = k.starts_with("retire");
                let value = if leaving { to.as_str() } else { from };
                let (what, value) = match path {
                    "opacity" => ("fade", value.to_string()),
                    "transform.scale" => ("grow", value.to_string()),
                    "transform.translation.x" => ("shift", format!("({value} 0)")),
                    "transform.translation.y" => ("shift", format!("(0 {value})")),
                    "position" => ("shift", value.to_string()),
                    other => (other, value.to_string()),
                };
                let side = if leaving { "leave" } else { "appear" };
                out.push(format!("#{name} {side} {what} {value} {}", swift_curve(tail)));
            }
            "loom.matched.size" => {
                let b = numbers();
                sized = [b[0] - frame[2], b[1] - frame[3]];
                curve.get_or_insert_with(|| swift_curve(tail));
            }
            "position" | "loom.matched.position" => {
                let p = numbers();
                moved = [p[0] - (frame[0] + frame[2] / 2.0), p[1] - (frame[1] + frame[3] / 2.0)];
                curve = Some(swift_curve(tail));
            }
            "bounds" => {
                let b = numbers();
                sized = [b[2] - frame[2], b[3] - frame[3]];
                curve.get_or_insert_with(|| swift_curve(tail));
            }
            "loom.blur" => out.push(format!("#{name} blur {from} {}", swift_curve(tail))),
            "transform" => out.push(format!("#{name} {path} {from} {}", swift_curve(tail))),
            _ => out.push(format!("#{name} {key} {from} {}", swift_curve(tail))),
        }
    }
    if let Some(curve) = curve {
        let d = [moved[0] - sized[0] / 2.0, moved[1] - sized[1] / 2.0, sized[0], sized[1]];
        out.push(format!("#{name} frame ({}) {curve}", d.map(|v| number(v + 0.0)).join(" ")));
    }
}

fn swift_motion(answers: &str) -> Vec<(String, Vec<String>)> {
    let mut steps: Vec<(String, Vec<String>)> = Vec::new();
    let mut item: Option<SwiftItem> = None;
    let lines: Vec<&str> = answers.lines().collect();
    for line in lines.iter().copied().chain(["-- end"]) {
        if !line.starts_with("  ")
            && let Some(item) = item.take()
        {
            swift_item(item, &mut steps.last_mut().unwrap().1);
        }
        if let Some(step) = line.strip_prefix("-- ") {
            steps.push((step.to_string(), Vec::new()));
        } else if let Some(animation) = line.strip_prefix("animation ") {
            steps.last_mut().unwrap().1.push(format!("animation {animation}"));
        } else if let Some(animation) = line.strip_prefix("  ") {
            let (key, rest) = animation.split_once(": ").unwrap();
            item.as_mut().unwrap().animations.push((key, rest));
        } else {
            let (name, numbers) = line[line.find('#').unwrap() + 1..].split_once(": ").unwrap();
            let n: Vec<f64> = numbers.split(' ').take(4).map(|v| v.parse().unwrap()).collect();
            let name = if line.starts_with("leaving ") { format!("{name} leaving") } else { name.to_string() };
            item = Some(SwiftItem { name, frame: [n[0], n[1], n[2], n[3]], animations: Vec::new() });
        }
    }
    steps.pop();
    steps
}

fn engine_curve(curve: &Curve) -> String {
    let mut out = match curve.shape {
        Shape::Spring { mass, stiffness, damping, length } => {
            let spring = format!("spring({} {} {})", number(mass), number(stiffness), number(damping));
            if (length - curve.duration).abs() > 1e-9 {
                format!("{spring} {} in {}", number(length), number(curve.duration))
            } else {
                spring
            }
        }
        Shape::Bezier(x1, y1, x2, y2) if (x1, y1, x2, y2) != (0.0, 0.0, 1.0, 1.0) => {
            format!("{} bezier({} {} {} {})", number(curve.duration), number(x1), number(y1), number(x2), number(y2))
        }
        Shape::Hold => format!("{} hold", number(curve.duration)),
        _ => format!("{} linear", number(curve.duration)),
    };
    if curve.delay > 0.0 {
        out.push_str(&format!(" after {}", number(curve.delay)));
    }
    out
}

fn engine_motion(view: &View, now: f64) -> Vec<String> {
    let mut out = Vec::new();
    let drawing = view.drawing().unwrap();
    let list = |v: &[f64]| v.iter().map(|x| number(*x + 0.0)).collect::<Vec<_>>().join(" ");
    let rgba = |c: [f64; 4]| format!("rgba({} {} {} {})", number(c[1]), number(c[2]), number(c[3]), number(c[0]));
    for entry in drawing.entries() {
        let runs = view.animations().runs(entry.item);
        let runs: Vec<&Running> = runs.iter().filter(|r| r.start >= now).collect();
        let tracks: Vec<&Track> = view.animations().tracks(entry.item).iter().filter(|t| t.start >= now).collect();
        if runs.is_empty() && tracks.is_empty() {
            continue;
        }
        let look = drawing.look(entry);
        let leaving = drawing.leaving(entry);
        let name = if leaving { format!("{} leaving", look.name) } else { look.name.to_string() };
        let f = view.layout().unwrap().frame(entry.item);
        for t in tracks {
            engine_keyframes(&name, t, [f.x, f.y, f.width, f.height], now, &mut out);
        }
        let side = if leaving { "leave" } else { "appear" };
        let style = look.style.as_deref().cloned().unwrap_or_default();
        let (mut offset, mut scale, mut rotation, mut transform) = (style.offset, style.scale, style.rotation, None);
        for r in &runs {
            let (from, to) = r.keys();
            let curve = engine_curve(&r.curve);
            match r.property {
                motion::FRAME => out.push(format!("#{name} frame ({}) {curve}", list(&from))),
                motion::OPACITY => out.push(format!("#{name} opacity {} {curve}", number(from[0]))),
                motion::OFFSET => (offset, transform) = ((from[0], from[1]), Some((curve, r))),
                motion::SCALE => (scale, transform) = ((from[0], from[1]), Some((curve, r))),
                motion::ROTATION => (rotation, transform) = (from[0], Some((curve, r))),
                motion::TILT => out.push(format!("#{name} tilt ({}) {curve}", list(&from[..2]))),
                motion::CORNERS => out.push(format!("#{name} cornerRadius {} {curve}", number(from[0]))),
                motion::BACKGROUND => out.push(format!("#{name} backgroundColor {} {curve}", rgba(from))),
                motion::BORDER_COLOR => out.push(format!("#{name} borderColor {} {curve}", rgba(from))),
                motion::BORDER_WIDTH => out.push(format!("#{name} borderWidth {} {curve}", number(from[0]))),
                motion::SHADOW => {
                    if from[0] != to[0] {
                        out.push(format!("#{name} shadowOpacity {} {curve}", number(from[0])));
                    }
                    if from[1] != to[1] {
                        out.push(format!("#{name} shadowRadius {} {curve}", number(from[1])));
                    }
                    if from[2..] != to[2..] {
                        out.push(format!("#{name} shadowOffset ({}) {curve}", list(&from[2..])));
                    }
                }
                motion::BLUR => out.push(format!("#{name} blur {} {curve}", number(from[0]))),
                transition::FADE | transition::GROW | transition::SHIFT => {
                    let v = if leaving { to } else { from };
                    let (what, value) = match r.property {
                        transition::FADE => ("fade", number(v[0])),
                        transition::GROW => ("grow", number(v[0])),
                        _ => ("shift", format!("({})", list(&v[..2]))),
                    };
                    out.push(format!("#{name} {side} {what} {value} {curve}"));
                }
                p => out.push(format!("#{name} property {p} {curve}")),
            }
        }
        if let Some((curve, run)) = transform {
            let only_x = runs.len() == 1 && run.property == motion::SCALE && run.from[1] == run.to[1];
            if only_x {
                out.push(format!("#{name} transform.scale.x {} {curve}", number(run.from[0])));
            } else {
                let (sin, cos) = rotation.to_radians().sin_cos();
                let m = [scale.0 * cos, scale.0 * sin, -scale.1 * sin, scale.1 * cos, offset.0, offset.1];
                out.push(format!("#{name} transform [{}] {curve}", list(&m)));
            }
        }
    }
    out
}

fn motion_theme() -> Theme {
    let mut theme = theme();
    for (name, color) in [("accent", 0xff24_81cc), ("secondary", 0xff8e_8e93), ("text", 0xff00_0000)] {
        theme.colors.insert(name.into(), color);
    }
    theme
}

#[test]
fn animations_give_swift_answers() {
    let libraries = libraries();
    let mut failures = Vec::new();
    for name in MOTION {
        let script = script(&root().join(format!("tests/motion/{name}.scenario")));
        let page = fs::read_to_string(root().join(&script.page)).unwrap();
        let supported: Vec<&str> = page.lines().filter(|l| !l.contains(".blur(")).collect();
        let mut run = Run::load_source(&script, &supported.join("\n"), &libraries);
        run.view.set_theme(motion_theme());
        let mut steps = script.setup.iter().chain(&script.measured).peekable();
        if let Some(first) = steps.next_if(|s| s.verb == "size") {
            run.play(first);
        }
        run.update(START);
        let mut engine = vec![("load".to_string(), engine_motion(&run.view, START))];
        for step in steps {
            run.now += 10.0;
            run.update(run.now);
            _ = run.view.take_animation();
            run.play(step);
            let mut lines = Vec::new();
            _ = run.view.take_animation();
            let animation = run.view.animations().animation();
            if animation > 0.0 {
                lines.push(format!("animation {}", number(animation)));
            }
            lines.extend(engine_motion(&run.view, run.now));
            engine.push((step.line.clone(), lines));
        }
        let answers = fs::read_to_string(root().join(format!("tests/motion/answers/{name}.txt"))).unwrap();
        let swift = swift_motion(&answers.replace("\r\n", "\n"));
        let mut found = String::new();
        for (i, (heading, lines)) in swift.iter().enumerate() {
            let Some((_, mine)) = engine.get(i).filter(|e| &e.0 == heading) else {
                failures.push(format!("{name}: Swift's step {heading} isn't the engine's {:?}", engine.get(i)));
                break;
            };
            let (mut a, mut b) = (lines.clone(), mine.clone());
            a.sort();
            b.sort();
            let only = |x: &[String], y: &[String]| x.iter().filter(|l| !y.contains(l)).cloned().collect::<Vec<_>>();
            let (gone, added) = (only(&a, &b), only(&b, &a));
            if !gone.is_empty() || !added.is_empty() {
                found.push_str(&format!("-- {heading}\n"));
                gone.iter().for_each(|l| found.push_str(&format!("- {l}\n")));
                added.iter().for_each(|l| found.push_str(&format!("+ {l}\n")));
            }
        }
        let path = root().join(format!("tests/motion/differences/{name}.txt"));
        if std::env::var_os("LOOM_MOTION_WRITE").is_some() {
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

type Section<'a> = (Vec<&'a str>, Option<Vec<&'a str>>);

fn sections<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<Section<'a>> {
    let mut out: Vec<Section<'a>> = Vec::new();
    for line in lines {
        if line.starts_with("-- ") {
            out.push((vec![line], None));
        } else if let Some(last) = out.last_mut() {
            match &mut last.1 {
                Some(tree) => tree.push(line),
                None if line.starts_with(|c: char| c.is_ascii_digit()) => last.1 = Some(vec![line]),
                None => last.0.push(line),
            }
        }
    }
    out
}

const FOLLOWING: &str = r#"import scroll
title "Following"
state y = 0
state g = 0
state seen = 0
state page = 0
state moved = []
state count = 5
state locked = 0
state tries = 0
state bounces = []

on jump(id, anchor) { scroll.to(id, anchor) }
on offset(id, o) { scroll.toOffset(id, o, false) }

VStack(spacing: 0) {
    ScrollView(offset: $y) {
        VStack(spacing: 0) {
            for i in range(count) key i {
                if i % 4 == 0 { Text("head \(i)").frame(height: 20).sticky().id("h\(i)") }
                Text("row \(i)").frame(height: 30).id("r\(i)")
            }
        }
    }.geometry($g).onChange { seen = seen + 1 }.contentInsets(top: 10).frame(height: 100).id("feed")
    ScrollView(anchor: .bottom) {
        VStack(spacing: 0) {
            for i in range(count) key i { Text("m \(i)").frame(height: 40) }
        }
    }.frame(height: 100).id("chat")
    Pager(selection: $page) {
        Text("a")
        Text("b")
        Text("c")
    }.onPage { moved = moved + [[position, animated]] }.frame(width: 200, height: 40).id("pages")
    Pager(selection: locked) {
        Text("a")
        Text("b")
    }.onChange { tries = tries + 1 }.onPage { bounces = bounces + [position] }.frame(width: 200, height: 40).id("fixed")
}
"#;

struct Following {
    view: View,
    now: f64,
}

impl Following {
    fn item(&self, name: &str) -> u32 {
        named(&self.view, name)
    }

    fn id(&self, name: &str) -> u64 {
        self.view.items().id(self.item(name))
    }

    fn slot(&self, name: &str) -> String {
        value(&self.view.slots()[self.view.slot(name).unwrap()])
    }

    fn scrolls(&mut self) -> Vec<String> {
        self.now += 1.0;
        self.view.update(self.now);
        let mut out = Vec::new();
        while let Some(event) = self.view.next_event() {
            if let Event::Scroll { id, to, motion } = event {
                let name = ["feed", "chat", "pages", "fixed"].into_iter().find(|n| self.id(n) == id).unwrap();
                out.push(format!("{name} {to} {motion:?}"));
            }
        }
        out
    }

    fn scrolled(&mut self, name: &str, at: f64, rest: f64) {
        assert!(self.view.scrolled(self.id(name), at, rest));
    }
}

#[test]
fn scrolls_follow_the_page_and_the_app() {
    let libraries = libraries();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(FOLLOWING, &options).unwrap().document;
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.resize(400.0, 800.0, 1.0);
    view.set_theme(theme());
    let mut f = Following { view, now: START };

    assert_eq!(f.scrolls(), ["chat 100 Jump"]);
    assert_eq!(f.slot("y"), "0");
    assert_eq!(f.slot("seen"), "1");
    assert_eq!(
        f.slot("g"),
        r#"{"contentHeight": 200 "contentWidth": 0 "fromBottom": 100 "fromTrailing": 0 "height": 100 "rootX": 0 "rootY": 260 "width": 400 "x": 0 "y": 0}"#
    );
    let layout = f.view.layout().unwrap();
    let extent = layout.extent(f.item("feed")).unwrap();
    assert_eq!((extent.min, extent.max, extent.ready_to), (0.0, 100.0, 200.0));
    let sticky = layout.sticky(f.item("h0")).unwrap();
    assert_eq!((sticky.scroll, sticky.inset, sticky.limit), (f.id("feed"), 10.0, 120.0));
    assert_eq!(layout.sticky(f.item("h4")).unwrap().limit, 170.0);
    assert_eq!(layout.sticky(f.item("r0")), None);

    f.view.send("jump", &[Value::string("r4"), Value::string("top")]);
    assert_eq!(f.scrolls(), ["feed 100 Ease"]);
    assert_eq!(f.slot("y"), "0");
    f.scrolled("feed", 35.5, 100.0);
    assert_eq!(f.slot("y"), "d4041c00000000000");
    assert_eq!(f.slot("seen"), "2");
    f.view.send("jump", &[Value::string("r1"), Value::Null]);
    assert_eq!(f.scrolls(), ["feed 50 Ease"]);
    f.view.send("jump", &[Value::string("r2"), Value::string("center")]);
    assert!(f.scrolls().is_empty());
    f.view.send("jump", &[Value::string("r3"), Value::string("center")]);
    assert_eq!(f.scrolls(), ["feed 80 Ease"]);
    f.view.send("offset", &[Value::string("feed"), Value::Int(12)]);
    assert_eq!(f.scrolls(), ["feed 12 Jump"]);
    assert_eq!(f.slot("y"), "12");

    f.view.set(f.view.slot("count").unwrap(), Value::Int(8));
    assert_eq!(f.scrolls(), ["chat 220 Jump"]);
    assert_eq!(f.view.layout().unwrap().sticky(f.item("h4")).unwrap().limit, 260.0);
    f.scrolled("chat", 100.0, 100.0);
    f.view.set(f.view.slot("count").unwrap(), Value::Int(9));
    assert!(f.scrolls().is_empty());
    f.view.send("jump", &[Value::string("chat"), Value::string("bottom")]);
    assert_eq!(f.scrolls(), ["chat 260 Ease"]);
    f.view.set(f.view.slot("count").unwrap(), Value::Int(10));
    assert_eq!(f.scrolls(), ["chat 300 Jump"]);
    f.scrolled("chat", 250.0, 300.0);
    assert!(f.scrolls().is_empty());

    f.scrolled("pages", 50.0, 50.0);
    f.scrolled("pages", 120.0, 200.0);
    assert_eq!(f.slot("page"), "1");
    assert_eq!(f.slot("moved"), "[[d3fd0000000000000 false] [d3ff0000000000000 true]]");
    assert!(f.scrolls().is_empty());
    f.view.set(f.view.slot("page").unwrap(), Value::Int(2));
    assert_eq!(f.scrolls(), ["pages 400 Page"]);
    f.scrolled("pages", 0.0, 0.0);
    assert_eq!(f.slot("page"), "0");
    f.scrolled("fixed", 200.0, 200.0);
    assert_eq!((f.slot("tries"), f.slot("locked")), ("1".into(), "0".into()));
    assert_eq!(f.scrolls(), ["fixed 0 Page"]);
    assert_eq!(f.slot("bounces"), "[d3ff0000000000000 d0]");
    assert!(!f.view.scrolled(1 << 40, 0.0, 0.0));
}

#[test]
fn geometry_that_keeps_changing_settles() {
    let source = r#"title "Bouncing"
state g = 0
state flips = 0
state other = 0
VStack {
    Text("x").frame(width: g.width == 100 ? 50 : 100, height: 10).geometry($g).onChange { flips = flips + 1 }
}
"#;
    let libraries = libraries();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(source, &options).unwrap().document;
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.resize(400.0, 800.0, 1.0);
    view.set_theme(theme());
    let (flips, other) = (view.slot("flips").unwrap(), view.slot("other").unwrap());
    view.update(START);
    assert_eq!(view.slots()[flips], Value::Int(2));
    view.set(other, Value::Int(1));
    view.update(START + 0.1);
    assert_eq!(view.slots()[flips], Value::Int(2));
    view.set(other, Value::Int(2));
    view.update(START + 1.0);
    assert_eq!(view.slots()[flips], Value::Int(3));
}

fn document(source: &str) -> Document {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

type Reads = Rc<RefCell<Vec<(u64, u64, u64)>>>;

fn long_view(source: &str) -> (View, Reads) {
    let (view, rows, _) = long_view_with(source);
    (view, rows)
}

fn long_view_with(source: &str) -> (View, Reads, Data) {
    long_view_that_finds(source, |_, _, _| RowPlace::Unknown)
}

fn long_view_that_finds(
    source: &str,
    finds: impl FnMut(&Data, u64, &Value) -> RowPlace + 'static,
) -> (View, Reads, Data) {
    seen(document(source), finds)
}

fn old_view(source: &str) -> (View, Reads, Data) {
    seen(compiled(source).unwrap(), |_, _, _| RowPlace::Unknown)
}

fn seen(document: Document, finds: impl FnMut(&Data, u64, &Value) -> RowPlace + 'static) -> (View, Reads, Data) {
    let rows = Rc::default();
    let data = Data::default();
    let host = Recorder {
        calls: Rc::default(),
        names: Vec::new(),
        returns: HashMap::new(),
        rows: Rc::clone(&rows),
        data: Rc::clone(&data),
        finds: Box::new(finds),
    };
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(host));
    view.resize(400.0, 600.0, 1.0);
    view.set_theme(theme());
    (view, rows, data)
}

fn long(id: u64, len: u64) -> Value {
    Value::LongList(Rc::new(LongList { id, len, version: 0 }))
}

fn shown_texts(view: &View) -> Vec<String> {
    let drawing = view.drawing().unwrap();
    drawing
        .entries()
        .iter()
        .filter_map(|e| match &drawing.look(e).content {
            Content::Text(t) => Some(t.runs.iter().map(|r| &*r.text).collect()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_long_list_outside_a_list_builds_every_row() {
    let (mut view, rows) = long_view(
        r#"type Chat { id: int, n: int }

component Page {
    state chats: [Chat] = []

    VStack {
        for c in chats key c.id { Text("row \(c.n)") }
        Text("\(chats.count()) \(chats.count()) \(chats.isEmpty())")
    }
}"#,
    );
    let chats = view.slot("chats").unwrap();
    view.set(chats, long(7, 3));
    view.update(START);
    assert_eq!(shown_texts(&view), ["row 0", "row 1", "row 2", "3 3 false"]);
    assert_eq!(*rows.borrow(), [(7, 0, 3)]);
    view.set(chats, long(7, 0));
    view.update(START + 1.0);
    assert_eq!(shown_texts(&view), ["0 0 true"]);
}

fn scroll_id(view: &View) -> u64 {
    let drawing = view.drawing().unwrap();
    drawing.entries().iter().find(|e| drawing.look(e).kind == loom_page::drawing::Kind::Scroll).unwrap().id
}

fn scroll_extent(view: &View) -> loom_page::layout::Extent {
    let drawing = view.drawing().unwrap();
    let e = drawing.entries().iter().find(|e| drawing.look(e).kind == loom_page::drawing::Kind::Scroll).unwrap();
    view.layout().unwrap().extent(e.item).unwrap()
}

const CHATS: &str = r##"type Chat { id: int, n: int }

component Page {
    state chats: [Chat] = []

    ScrollView {
        List {
            for c in chats key c.id {
                Text("row \(c.n)").frame(height: 50)
            }
        }
    }
}"##;

#[test]
fn a_long_list_builds_the_rows_near_where_it_rests() {
    let (mut view, reads) = long_view(CHATS);
    let chats = view.slot("chats").unwrap();
    view.set(chats, long(9, 1000));
    view.update(START);
    let texts = shown_texts(&view);
    assert_eq!((texts.len(), texts[0].as_str(), texts[30].as_str()), (31, "row 0", "row 30"));
    assert_eq!(*reads.borrow(), [(9, 0, 1), (9, 1, 30)]);
    let e = scroll_extent(&view);
    assert_eq!((e.min, e.max, e.ready_from, e.ready_to), (0.0, 49400.0, 0.0, 1550.0));
    let id = scroll_id(&view);
    assert!(!view.needs_update());
    view.scrolled(id, 100.0, 100.0);
    assert!(!view.needs_update());
    view.scrolled(id, 10000.0, 10000.0);
    assert!(view.needs_update());
    view.update(START + 1.0);
    let texts = shown_texts(&view);
    assert_eq!((texts.len(), texts[0].as_str(), texts[48].as_str()), (49, "row 182", "row 230"));
    let e = scroll_extent(&view);
    assert_eq!((e.ready_from, e.ready_to), (9100.0, 11550.0));
    let frames = frames(&view);
    assert!(frames.contains("0 text: 0 9100 400 50"), "{frames}");
}

fn fills_the_page(view: &View) -> bool {
    let (document, items) = (view.document(), view.items());
    let mut at = items.root();
    while let &[inside] = items.children(at) {
        at = inside;
        if items.is_row(at) {
            break;
        }
        if !document.nodes[items.node(at) as usize].kind.is_transparent() {
            return items.value_of(document, at, PropKey::Alone).is_some();
        }
    }
    false
}

fn boxes(view: &View) -> Vec<String> {
    let frames = frames(view);
    frames
        .lines()
        .skip(usize::from(fills_the_page(view)))
        .filter_map(|l| l.trim().split_once(' ').filter(|l| l.1.contains(": ")))
        .map(|l| l.1.to_string())
        .collect()
}

fn root_page(page: &str) -> View {
    let (mut view, _, _) = old_view(&format!(
        r#"title "Root"
state tab = 0
state one = [7]
state chats = 0
state rows = 40
state at = 0.0
state more = false
state loads = 0
state turn = 0
on loadMore(id) {{ loads = loads + 1 }}
{page}
"#
    ));
    let chats = view.slot("chats").unwrap();
    view.set(chats, long(9, 60));
    view
}

fn set(view: &mut View, name: &str, value: Value) {
    let slot = view.slot(name).unwrap();
    view.set(slot, value);
}

fn loads(view: &View) -> i64 {
    let Value::Int(loads) = view.slots()[view.slot("loads").unwrap()] else { panic!() };
    loads
}

fn scroll_if_any(view: &mut View, to: f64) {
    let drawing = view.drawing().unwrap();
    if drawing.entries().iter().any(|e| drawing.look(e).kind == loom_page::drawing::Kind::Scroll) {
        let (id, to) = (scroll_id(view), scroll_extent(view).max.min(to));
        view.scrolled(id, to, to);
    }
}

const ALONE: [&str; 15] = [
    r#"Text("one").margin(20)"#,
    r#"VStack { Text("one").margin(6) }.margin(left: 12, top: 30).frame(width: 100, height: 40)"#,
    r#"Text("one")"#,
    r#"Text("one").padding(8).background(.primary).frame(width: 100, height: 40)"#,
    r#"VStack(alignment: .leading) { Text("one"); Spacer() }.padding(8)"#,
    r#"VStack { Text("one"); if tab == 5 { Text("two") } }.frame(width: 90)"#,
    r#"HStack { Text("one"); Rect().frame(maxWidth: .infinity) }.padding(8)"#,
    r#"ScrollView { List { for c in chats key c.id { Text("row \(c.n)").frame(height: 50) } } }"#,
    r#"ScrollView { List { for i in range(rows) key i { Text("row \(i)").frame(height: 50) } } }"#,
    r#"ScrollView { VStack(spacing: 0) { for i in range(rows) key i { Text("row \(i)").frame(height: 50) } } }"#,
    r#"ScrollView(anchor: .bottom) { List { for i in range(rows) key i { Text("row \(i)").frame(height: 50) } } }"#,
    r#"ScrollView { List { for i in range(rows) key i { Text("row \(i)").frame(height: 50) } } }.contentInsets(top: 20, bottom: 30)"#,
    r#"ScrollView(offset: $at) { LazyGrid(columns: 3) { for c in chats key c.id { Text("\(c.n)").frame(height: 90) } } }"#,
    r#"ScrollView(.horizontal) { LazyHStack { for i in range(rows) key i { Text("row \(i)").frame(width: 50) } } }"#,
    r#"ScrollView { VStack { Text("row").frame(height: 900) } }.loadMore(id: "feed", token: "\(rows) \(turn)").hidden(rows == 50)"#,
];

const SEVERAL: [&str; 7] = [
    "Text(\"one\").margin(20).frame(width: 90, height: 30)\nText(\"two\").margin(top: 4)",
    "Text(\"one\").frame(height: 50)\nText(\"two\").frame(width: 90, height: 30)",
    "Text(\"one\")\nif tab == 5 { Text(\"two\") }",
    "if rows > 0 { Text(\"one\").frame(width: 90, height: 30) }\nif tab == 5 { Text(\"two\") }",
    "Text(\"one\")\nSpacer()",
    "Text(\"one\")\nScrollView { List { for i in range(rows) key i { Text(\"row \\(i)\").frame(height: 50) } } }.frame(maxHeight: .infinity)",
    "for i in range(rows / 10) key i { Text(\"row \\(i)\").frame(height: 50) }",
];

#[test]
fn a_branch_at_the_root_is_laid_out_as_if_it_were_written_there() {
    let statements: [fn(&str) -> String; 10] = [
        |body| format!("if tab == 0 {{\n{body}\n}}"),
        |body| format!("if tab == 0 {{ Group {{\n{body}\n}} }}"),
        |body| format!("Group {{ if tab == 0 {{\n{body}\n}} else {{ Text(\"other\") }} }}"),
        |body| format!("component Page() {{\nlet first = tab\nGroup {{\n{body}\n}}\n}}\nif tab == 0 {{ Page() }}"),
        |body| format!("if tab == 1 {{ Text(\"other\") }} else {{\n{body}\n}}"),
        |body| format!("if tab == 1 {{ Text(\"other\") }} else if tab == 0 {{\n{body}\n}}"),
        |body| format!("if rows > 0 {{ if tab == 0 {{\n{body}\n}} }}"),
        |body| format!("component Page() {{\nlet first = tab == 0\nif first {{\n{body}\n}}\n}}\nPage()"),
        |body| format!("component Page() {{\nlet first = tab\n{body}\n}}\nif tab == 0 {{ Page() }}"),
        |body| format!("component Page() {{\n{body}\n}}\nif tab == 0 {{ Page() }} else {{ Text(\"a\"); Text(\"b\") }}"),
    ];
    let stacked = SEVERAL.map(|body| format!("VStack {{\n{body}\n}}"));
    let twins = ALONE.iter().map(|b| (*b, *b)).chain(SEVERAL.into_iter().zip(stacked.iter().map(String::as_str)));
    for (body, alone) in twins {
        for statement in statements {
            let page = statement(body);
            let (mut view, mut twin) = (root_page(&page), root_page(alone));
            let (mut rows, mut size, mut before) = (40, (400.0, 600.0, 1.0), 0);
            for step in 0..15_i64 {
                let now = START + step as f64;
                match step {
                    3 | 8 => set(&mut view, "tab", Value::Int(1)),
                    4 | 9 => {
                        set(&mut view, "tab", Value::Int(0));
                        twin = root_page(alone);
                        twin.resize(size.0, size.1, size.2);
                        set(&mut twin, "rows", Value::Int(rows));
                        set(&mut view, "at", Value::Double(0.0));
                        set(&mut view, "turn", Value::Int(step));
                        before = loads(&view);
                    }
                    6 | 12 => rows = if step == 6 { 50 } else { 20 },
                    11 => size = (300.0, 500.0, 1.5),
                    14 => size.1 = f64::INFINITY,
                    _ => {}
                }
                for view in [&mut view, &mut twin] {
                    match step {
                        2 | 5 | 10 => scroll_if_any(view, 700.0),
                        6 | 12 => set(view, "rows", Value::Int(rows)),
                        11 | 14 => view.resize(size.0, size.1, size.2),
                        _ => {}
                    }
                    view.update(now);
                }
                if [3, 8].contains(&step) {
                    assert!(!shown_texts(&view).iter().any(|t| t.contains("one") || t.contains("row")), "{page}");
                    continue;
                }
                assert_eq!(boxes(&view), boxes(&twin), "{page}\nafter step {step}");
                assert_eq!(shown_texts(&view), shown_texts(&twin), "{page}\nafter step {step}");
                assert_eq!(loads(&view) - before, loads(&twin), "{page}\nafter step {step}");
            }
        }
    }
}

#[test]
fn a_group_at_the_root_is_laid_out_as_what_it_holds() {
    let stacked = SEVERAL.map(|body| format!("VStack {{\n{body}\n}}"));
    let twins = ALONE.iter().map(|b| (*b, *b)).chain(SEVERAL.into_iter().zip(stacked.iter().map(String::as_str)));
    for (body, alone) in twins {
        for page in [format!("Group {{\n{body}\n}}"), format!("Group {{ Group {{\n{body}\n}} }}")] {
            let (mut view, mut twin) = (root_page(&page), root_page(alone));
            for step in 0..4 {
                for view in [&mut view, &mut twin] {
                    match step {
                        1 => scroll_if_any(view, 700.0),
                        2 => set(view, "rows", Value::Int(20)),
                        3 => view.resize(300.0, 500.0, 1.5),
                        _ => {}
                    }
                    view.update(START + step as f64);
                }
                assert_eq!(boxes(&view), boxes(&twin), "{page}\nafter step {step}");
                assert_eq!(shown_texts(&view), shown_texts(&twin), "{page}\nafter step {step}");
            }
        }
    }
}

#[test]
fn a_loop_at_the_root_is_a_stack_with_one_row_too() {
    let row = "Text(\"row \\(i)\").frame(width: 90, height: 50)";
    for page in [
        format!("for i in range(rows) key i {{ {row} }}"),
        format!("if tab == 0 {{ for i in range(rows) key i {{ {row} }} }}"),
        format!("if tab == 0 {{ Group {{ for i in range(rows) key i {{ {row} }} }} }}"),
        format!("Group {{ for i in range(rows) key i {{ if tab == 0 {{ {row} }} }} }}"),
    ] {
        let mut view = root_page(&page);
        for (rows, expected) in [
            (1, vec!["text: 155 275 90 50"]),
            (2, vec!["text: 155 246 90 50", "text: 155 304 90 50"]),
            (0, vec![]),
            (1, vec!["text: 155 275 90 50"]),
        ] {
            set(&mut view, "rows", Value::Int(rows));
            view.update(START + rows as f64);
            let shown: Vec<String> = boxes(&view).into_iter().filter(|b| b.contains("text")).collect();
            assert_eq!(shown, expected, "{page}\n{}", frames(&view));
        }
    }
}

fn page_size(view: &View) -> (f64, f64) {
    let page = view.layout().unwrap().frame(view.drawing().unwrap().entries()[0].item);
    (page.width, page.height)
}

#[test]
fn a_page_without_a_height_takes_the_height_of_the_branch_it_shows() {
    let mut view = root_page(
        "if tab == 0 { VStack { Text(\"a\") }.frame(height: 300) } else if tab == 1 { Text(\"b\").frame(height: 90); if more { Text(\"c\").frame(height: 50) } }",
    );
    view.resize(400.0, f64::INFINITY, 1.0);
    for (step, (tab, more, height)) in
        [(0, false, 300.0), (1, false, 90.0), (1, true, 148.0), (2, true, 0.0), (0, true, 300.0), (1, true, 148.0)]
            .into_iter()
            .chain([(0, false, 300.0)])
            .enumerate()
    {
        set(&mut view, "tab", Value::Int(tab));
        set(&mut view, "more", Value::Bool(more));
        view.update(START + step as f64);
        assert_eq!(page_size(&view), (400.0, height), "tab {tab}, more: {more}\n{}", frames(&view));
    }
}

#[test]
fn a_branch_at_the_root_is_measured_as_if_it_were_written_there() {
    let rows = r#"for i in range(100) key i { Text("row \(i)").frame(height: 50) }"#;
    let views = [
        (r#"VStack { Text("a") }.frame(height: 300)"#.to_string(), None, Some(300.0)),
        (format!("List {{ {rows} }}.frame(maxHeight: 300)"), None, Some(300.0)),
        (format!("ScrollView {{ List {{ {rows} }} }}.frame(maxHeight: 300)"), None, Some(300.0)),
        (r#"VStack { Text("a") }.frame(width: 120, height: 40).margin(10)"#.to_string(), Some(140.0), Some(60.0)),
        (r#"VStack { Text("a") }.frame(minWidth: 90, minHeight: 70)"#.to_string(), Some(90.0), Some(70.0)),
        (r#"Rect().frame(width: 200).aspect(2)"#.to_string(), Some(200.0), None),
        (r#"Text("a").margin(top: 9, left: 4)"#.to_string(), None, None),
        (r#"HStack { Text("a"); Spacer(); Text("b") }.padding(8)"#.to_string(), None, None),
    ];
    let statements: [fn(&str) -> String; 7] = [
        |body| format!("if tab == 0 {{ {body} }}"),
        |body| format!("Group {{ {body} }}"),
        |body| format!("if tab == 0 {{ Group {{ {body} }} }}"),
        |body| format!("if tab == 0 {{ if rows > 0 {{ {body} }} }}"),
        |body| format!("component Page() {{\n{body}\n}}\nif tab == 0 {{ Page() }}"),
        |body| format!("component Page() {{\nlet first = tab\n{body}\n}}\nPage()"),
        |body| format!("component Page() {{\nlet first = tab == 0\nif first {{ {body} }}\n}}\nPage()"),
    ];
    const FREE: f64 = f64::INFINITY;
    for (body, width, height) in &views {
        for statement in statements {
            let page = statement(body);
            let (mut view, mut twin) = (root_page(&page), root_page(body));
            for (step, size) in
                [(400.0, FREE), (FREE, 500.0), (FREE, FREE), (400.0, 600.0), (400.0, FREE)].into_iter().enumerate()
            {
                for view in [&mut view, &mut twin] {
                    view.resize(size.0, size.1, 1.0);
                    view.update(START + step as f64);
                }
                let (w, h) = page_size(&view);
                assert_eq!((w, h), page_size(&twin), "{page}\n{size:?}");
                assert_eq!(boxes(&view), boxes(&twin), "{page}\n{size:?}");
                let own = |limit: f64, own: Option<f64>| if limit.is_finite() { Some(limit) } else { own };
                assert!(own(size.0, *width).is_none_or(|own| own == w), "{page}\n{size:?} gives {w}");
                assert!(own(size.1, *height).is_none_or(|own| own == h), "{page}\n{size:?} gives {h}");
            }
        }
    }
}

#[test]
fn a_branch_that_shows_nothing_is_an_empty_page() {
    let body = r#"ScrollView { List { for i in range(rows) key i { Text("row \(i)").frame(height: 50) } } }"#;
    for page in [
        format!("if tab == 1 {{ {body} }}"),
        format!("if tab == 0 {{ }} else {{ {body} }}"),
        format!("if tab == 0 {{ if more {{ Text(\"never\") }} }} else {{ {body} }}"),
        format!("if tab == 0 {{ for i in range(0) key i {{ Text(\"never\") }} }} else {{ {body} }}"),
        format!("component Page() {{\nlet second = tab == 1\nif second {{ {body} }}\n}}\nPage()"),
    ] {
        let mut view = root_page(&page);
        for step in 0..6 {
            set(&mut view, "tab", Value::Int(step % 2));
            view.update(START + step as f64);
            if step % 2 == 0 {
                assert!(shown_texts(&view).is_empty(), "{page}\n{}", frames(&view));
                view.resize(400.0, 600.0 + step as f64, 1.0);
                continue;
            }
            let mut twin = root_page(body);
            twin.resize(400.0, 600.0 + (step - 1) as f64, 1.0);
            twin.update(START);
            assert_eq!(boxes(&view), boxes(&twin), "{page}");
            assert_eq!(scroll_extent(&view).max, 1400.0 - (step - 1) as f64, "{page}");
        }
    }
}

#[test]
fn a_view_at_the_root_keeps_its_state_when_another_comes_beside_it() {
    let list = r#"ScrollView { List { for i in range(rows) key i { Button("row \(i)") {}.frame(height: 50) } } }"#;
    let beside = "if more { Text(\"more\").frame(height: 60) }";
    for (scroll, max, with_more) in [(".frame(maxHeight: .infinity)", 1400.0, 1468.0), ("", 0.0, 0.0)] {
        for page in [format!("{list}{scroll}\n{beside}"), format!("if tab == 0 {{ {list}{scroll}\n{beside} }}")] {
            let mut view = root_page(&page);
            view.update(START);
            let id = scroll_id(&view);
            assert_eq!(scroll_extent(&view).max, max, "{page}\n{}", frames(&view));
            scroll_if_any(&mut view, 700.0);
            view.update(START + 1.0);
            let drawing = view.drawing().unwrap();
            let layout = view.layout().unwrap();
            let button = drawing
                .entries()
                .iter()
                .find(|e| drawing.look(e).name.as_ref() == "" && layout.exact_frame(e.item).height == 50.0)
                .unwrap()
                .id;
            assert_ne!(view.focus(To::Item(button, WHOLE)), 0, "{page}");
            let at = view.layout().unwrap().offset(scroll_item(&view)).unwrap();
            assert_eq!(at, if max > 0.0 { 700.0 } else { 0.0 }, "{page}");
            for (step, more) in [true, false, true].into_iter().enumerate() {
                set(&mut view, "more", Value::Bool(more));
                view.update(START + 2.0 + step as f64);
                assert_eq!(scroll_id(&view), id, "{page}");
                assert_eq!(scroll_extent(&view).max, if more { with_more } else { max }, "{page}\n{}", frames(&view));
                assert_eq!(view.layout().unwrap().offset(scroll_item(&view)), Some(at), "{page}\nmore: {more}");
                assert_eq!(view.focused().map(|s| s.id), Some(button), "{page}\nmore: {more}");
            }
        }
    }
}

#[test]
fn a_row_of_a_loop_never_fills_the_page() {
    let (mut plain, _) = long_view(
        r"component Page {
    VStack(spacing: 8, alignment: .center) {
        for i in range(1) {
            Rectangle().frame(width: 90, height: 50)
        }
    }.justify(.center)
}",
    );
    let mut document = plain.document().clone();
    let row = document.nodes.iter_mut().find(|n| n.kind == NodeKind::Rect).unwrap();
    row.props.push(Prop::new(PropKey::Alone, PropValue::Constant(Value::Bool(true))));
    let mut marked = View::new(Arc::new(Logic::prepare(&document)), document);
    marked.resize(400.0, 600.0, 1.0);
    marked.set_theme(theme());
    for view in [&mut plain, &mut marked] {
        view.update(START);
    }
    assert_eq!(boxes(&marked), boxes(&plain));
}

#[test]
fn a_root_whose_branch_was_given_no_stack_is_drawn_as_a_zstack() {
    let source = r#"component Page(tab: int = 0) {
    VStack(spacing: 8, alignment: .center) {
        if tab == 0 {
            Text("a").frame(width: 90, height: 50)
            Text("b").frame(height: 30)
        } else {
            Text("c").frame(width: 70, height: 40)
        }
    }.justify(.center)
}"#;
    let (plain, _) = long_view(source);
    let mut document = plain.document().clone();
    document.root = document.nodes[document.root as usize].children[0];
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.resize(400.0, 600.0, 1.0);
    view.set_theme(theme());
    for step in 0..6 {
        set(&mut view, "tab", Value::Int(step % 2));
        view.resize(400.0, 600.0, 1.0 + (step / 2) as f64);
        view.update(START + step as f64);
        let (drawing, layout) = (view.drawing().unwrap(), view.layout().unwrap());
        let shown: Vec<_> = drawing.entries()[1..]
            .iter()
            .map(|e| layout.frame(e.item))
            .map(|f| (f.x, f.y, f.width, f.height))
            .collect();
        if step % 2 == 0 {
            assert_eq!(shown[0], (155.0, 275.0, 90.0, 50.0));
            assert_eq!((shown.len(), shown[1].1, shown[1].3), (2, 285.0, 30.0));
        } else {
            assert_eq!(shown, [(165.0, 280.0, 70.0, 40.0)]);
        }
    }
}

#[test]
fn a_hidden_branch_at_the_root_loads_nothing() {
    let list = r#"ScrollView { Rect().frame(height: 900) }.loadMore(id: "feed", token: turn)"#;
    let pages = [list.to_string(), format!("if tab == 0 {{ {list} }}")]
        .map(|body| format!("component Page() {{\n{body}\n}}\nPage().hidden(more)"));
    let groups = [
        format!("Group {{ {list} }}.hidden(more)"),
        format!("if tab == 0 {{ Group {{ {list} }}.hidden(more) }}"),
        format!("Group {{ if tab == 0 {{ {list} }} }}.hidden(more)"),
        format!("Group {{ Text(\"above\"); {list}.frame(height: 90) }}.hidden(more)"),
    ];
    for body in pages.into_iter().chain(groups) {
        let mut view = root_page(&body);
        view.update(START);
        assert_eq!(loads(&view), 1, "{body}");
        for (turn, hidden, expected) in [(1, true, 1), (2, true, 1), (2, false, 2), (3, false, 3)] {
            set(&mut view, "turn", Value::Int(turn));
            set(&mut view, "more", Value::Bool(hidden));
            view.update(START + 1.0);
            view.update(START + 2.0);
            assert_eq!(loads(&view), expected, "{body}, turn {turn}, hidden: {hidden}");
        }
    }
}

fn moves(view: &View) -> Vec<String> {
    let (drawing, layout, motion) = (view.drawing().unwrap(), view.layout().unwrap(), view.animations());
    let name = |e: &Entry| match &drawing.look(e).content {
        Content::Text(t) => t.runs.iter().map(|r| &*r.text).collect(),
        _ => format!("{:?}", drawing.look(e).kind),
    };
    drawing
        .entries()
        .iter()
        .map(|e| {
            let f = layout.exact_frame(e.item);
            let (leaving, runs) = (drawing.leaving(e), motion.runs(e.item).to_vec());
            format!(
                "{} in {} at {} {} {} {}, leaving: {leaving}, {runs:?}",
                name(e),
                e.parent,
                f.x,
                f.y,
                f.width,
                f.height
            )
        })
        .collect()
}

const TURNS: &str = "on turn(to) { tab = to }\non glide(to) { withAnimation(0.5) { tab = to } }";

const SIDES: [&str; 2] = [
    "Text(\"a\").frame(width: 90, height: 50).transition(.fade)\nText(\"b\").frame(width: 60, height: 30).transition(\"slideBottom|slideBottom\")",
    "Text(\"c\").frame(height: 40).transition(.scale)\nif rows > 0 { Text(\"d\").frame(height: 20).transition(.fade) }\nText(\"e\")",
];

#[test]
fn several_views_of_a_branch_at_the_root_come_and_leave_as_in_a_stack() {
    let [first, second] = SIDES;
    for page in [
        format!("if tab == 0 {{\n{first}\n}}"),
        format!("if tab == 0 {{\n{first}\n}} else {{\n{second}\n}}"),
        format!("if tab == 0 {{ Group {{\n{first}\n}} }} else if tab == 1 {{\n{second}\n}}"),
        format!("Group {{ if tab == 0 {{\n{first}\n}} else {{\n{second}\n}} }}"),
        format!("if rows > 0 {{ if tab == 0 {{\n{first}\n}} else {{\n{second}\n}} }}"),
    ] {
        let pages = [page.clone(), format!("VStack {{\n{page}\n}}")];
        let [mut view, mut twin] = pages.map(|page| root_page(&format!("{TURNS}\n{page}")));
        let (mut faded, mut slid) = (0, 0);
        let events = [("", 0), ("turn", 1), ("turn", 0), ("glide", 1), ("glide", 0), ("glide", 1), ("turn", 0)];
        for (step, (event, to)) in events.into_iter().enumerate() {
            for later in [0.0, 0.05, 0.1, if step % 2 == 0 { 2.0 } else { 0.2 }] {
                for view in [&mut view, &mut twin] {
                    if later == 0.0 && !event.is_empty() {
                        assert!(view.send(event, &[Value::Int(to)]));
                    }
                    view.update(START + step as f64 * 3.0 + later);
                }
                let moves = moves(&view);
                assert_eq!(moves, self::moves(&twin), "{page}\nstep {step}, {later} later");
                let runs = |name: &str, property: u32| {
                    let found = moves.iter().filter(|m| m.starts_with(name) && m.contains("leaving: true"));
                    found.filter(|m| m.contains(&format!("property: {property},"))).count()
                };
                faded += runs("a in 0 ", transition::FADE);
                slid += runs("b in 0 ", transition::SHIFT);
            }
        }
        assert!(faded > 3 && slid > 3, "{page}\na fades {faded} times and b slides {slid} times");
    }
}

#[test]
fn a_branch_that_replaces_another_at_the_root_has_its_place_at_once() {
    const WHOLE_PAGE: &str = "0 0 400 600";
    let (faded, slid) = (vec![transition::FADE], vec![transition::SHIFT]);
    let branches = [
        ("Text(\"one\").background(.primary).transition(.opacity)", vec![(WHOLE_PAGE, &faded)]),
        (
            "ScrollView { VStack(spacing: 0) { for i in range(rows) key i { Rect().frame(height: 50) } } }.transition(.fade)",
            vec![(WHOLE_PAGE, &faded)],
        ),
        ("Group { VStack { Text(\"loading\") }.transition(\"slideTop|slideTop\") }", vec![(WHOLE_PAGE, &slid)]),
        (SIDES[0], vec![("155 256 90 50", &faded), ("170 314 60 30", &slid)]),
        ("if more { Text(\"never\") }", vec![]),
    ];
    for (first, before) in &branches {
        for (second, after) in &branches {
            let page = format!("if tab == 0 {{\n{first}\n}} else {{\n{second}\n}}");
            for (page, event) in
                [(page.clone(), "turn"), (page.clone(), "glide"), (format!("Group {{ {page} }}"), "turn")]
            {
                let mut view = root_page(&format!("{TURNS}\n{page}"));
                view.update(START);
                let sides = [(1, before, after), (0, after, before)];
                for (step, (to, old, new)) in sides.into_iter().enumerate() {
                    let now = START + 1.0 + step as f64 * 3.0;
                    assert!(view.send(event, &[Value::Int(to)]));
                    for (later, moving) in [(0.0, true), (0.05, true), (2.0, false)] {
                        view.update(now + later);
                        view.update(now + later);
                        let (drawing, layout, motion) =
                            (view.drawing().unwrap(), view.layout().unwrap(), view.animations());
                        let shown = |leaving: bool| -> Vec<(String, Vec<u32>)> {
                            let own = drawing.entries().iter().filter(|e| e.parent == 0);
                            own.filter(|e| drawing.leaving(e) == leaving)
                                .map(|e| {
                                    let f = layout.exact_frame(e.item);
                                    let runs = motion.runs(e.item).iter().map(|r| r.property).collect();
                                    (format!("{} {} {} {}", f.x, f.y, f.width, f.height), runs)
                                })
                                .collect()
                        };
                        let expected = |side: &[(&str, &Vec<u32>)]| -> Vec<(String, Vec<u32>)> {
                            let runs = |r: &Vec<u32>| if moving { r.clone() } else { Vec::new() };
                            side.iter().map(|(place, r)| (place.to_string(), runs(r))).collect()
                        };
                        assert_eq!(shown(false), expected(new), "{page}\n{event} to {to}, {later} later");
                        let old = if moving { &old[..] } else { &[] };
                        assert_eq!(shown(true), expected(old), "{page}\n{event} to {to}, {later} later");
                    }
                }
            }
        }
    }
}

#[test]
fn a_branch_that_fills_the_page_comes_and_leaves_as_a_view_of_that_size() {
    let transitions = ["slideLeading|fade", "slideLeft|slideRight", "slideTop|slideBottom", "fade", "pop|shrink+x20"];
    let own = "background(.primary).offset(x: rows)";
    for (n, first) in transitions.iter().enumerate() {
        let second = transitions[(n + 1) % transitions.len()];
        let views = |size: &str| {
            format!(
                "if tab == 0 {{ Text(\"a\").{own}.transition(\"{first}\"){size} }} else {{ Text(\"b\").{own}.transition(\"{second}\"){size} }}"
            )
        };
        let filled = views(".frame(maxWidth: .infinity, maxHeight: .infinity)");
        let pages = [format!("{TURNS}\n{}", views("")), format!("{TURNS}\nZStack {{ {filled} }}")];
        for right_to_left in [false, true] {
            let [mut view, mut twin] = pages.each_ref().map(|page| {
                let mut view = root_page(page);
                view.set_theme(Theme { right_to_left, ..theme() });
                view
            });
            let mut left = 0;
            for step in 0..16_i64 {
                for view in [&mut view, &mut twin] {
                    match step % 8 {
                        1 | 5 => assert!(view.send("turn", &[Value::Int(1 - step / 4 % 2)])),
                        2 | 6 => view.resize(400.0 - 20.0 * step as f64, 500.0, 1.0),
                        7 => set(view, "rows", Value::Int(step)),
                        _ => {}
                    }
                    view.update(START + step as f64 * 0.06 + (step / 4) as f64);
                }
                let moves = moves(&view);
                left += moves.iter().filter(|m| m.contains("leaving: true")).count();
                assert_eq!(moves, self::moves(&twin), "{}\nright to left: {right_to_left}, step {step}", pages[0]);
                let frames = |view: &View| -> Vec<_> {
                    let (drawing, layout) = (view.drawing().unwrap(), view.layout().unwrap());
                    drawing.entries().iter().map(|e| layout.frame(e.item)).collect()
                };
                assert_eq!(frames(&view), frames(&twin), "{}\nright to left: {right_to_left}, step {step}", pages[0]);
            }
            assert!(left > 3, "{}: only {left} seen leaving", pages[0]);
        }
    }
}

#[test]
fn a_page_without_a_height_follows_its_branch_while_the_old_one_leaves() {
    let mut view = root_page(&format!(
        "{TURNS}\nif tab == 0 {{ Text(\"a\").frame(height: 300).transition(.fade) }} else {{\n{}\n}}",
        SIDES[0]
    ));
    view.resize(400.0, f64::INFINITY, 1.0);
    view.update(START);
    assert_eq!(page_size(&view), (400.0, 300.0));
    for (step, (to, height, left)) in
        [(1, 88.0, vec![300.0]), (0, 300.0, vec![50.0, 30.0]), (1, 88.0, vec![300.0])].into_iter().enumerate()
    {
        assert!(view.send("turn", &[Value::Int(to)]));
        view.update(START + 1.0 + step as f64);
        view.update(START + 1.05 + step as f64);
        assert_eq!(page_size(&view), (400.0, height), "{to}");
        let (drawing, layout) = (view.drawing().unwrap(), view.layout().unwrap());
        let leaving = drawing.entries().iter().filter(|e| drawing.leaving(e));
        assert_eq!(leaving.map(|e| layout.exact_frame(e.item).height).collect::<Vec<_>>(), left, "{to}");
    }
}

#[test]
fn a_group_gives_its_modifiers_to_the_view_that_is_the_root() {
    let looks = |view: &View| -> Vec<Look> {
        let drawing = view.drawing().unwrap();
        let mut looks: Vec<Look> = drawing.entries()[1..].iter().map(|e| drawing.look(e).clone()).collect();
        for look in &mut looks {
            if let Content::Text(text) = &mut look.content {
                text.layout = 0;
            }
        }
        looks
    };
    let line = "HStack { Button(\"one\") { tab = 0 }; Text(\"two\") }";
    let modifiers = [
        "hidden(more)",
        "disabled(more)",
        "foreground(more ? \"#ff0000\" : \"#0000ff\")",
        "font(size: more ? 30 : 10)",
    ];
    for modifier in modifiers {
        for page in [
            format!("Group {{ {line} }}.{modifier}"),
            format!("if tab == 0 {{ Group {{ {line} }}.{modifier} }}"),
            format!("Group {{ if tab == 0 {{ {line} }} }}.{modifier}"),
        ] {
            let pages = [page.clone(), format!("VStack {{ {page} }}")];
            let [mut view, mut twin] = pages.map(|page| root_page(&page));
            let mut seen = Vec::new();
            for step in 0..4 {
                for view in [&mut view, &mut twin] {
                    set(view, "more", Value::Bool(step % 2 == 1));
                    view.update(START + step as f64);
                }
                let shown = looks(&view);
                assert_eq!(shown, looks(&twin), "{page}\nstep {step}");
                assert_eq!(shown.is_empty(), modifier == "hidden(more)" && step % 2 == 1, "{page}\nstep {step}");
                if !shown.is_empty() {
                    let line = view.drawing().unwrap().entries()[1].item;
                    let f = view.layout().unwrap().exact_frame(line);
                    assert_eq!((f.x, f.y, f.width, f.height), (0.0, 0.0, 400.0, 600.0), "{page}\nstep {step}");
                }
                seen.push(shown);
            }
            assert!(seen[0] == seen[2] && seen[1] == seen[3] && seen[0] != seen[1], "{page} changes nothing");
        }
    }
}

fn compiled(source: &str) -> Result<Document, String> {
    let libraries = libraries();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(source, &options).map(|page| page.document).map_err(|e| e.to_string())
}

#[test]
fn only_a_view_alone_where_it_is_written_can_be_the_root() {
    let pages: [(&str, &[&str]); 24] = [
        ("Text(\"a\")", &[]),
        ("Text(\"a\"); Text(\"b\")", &[]),
        ("Text(\"a\"); if on { Text(\"b\") }", &[]),
        ("VStack { if on { Text(\"a\") } }", &[]),
        ("if on { Text(\"a\") }\nif tab > 0 { Text(\"b\") }", &[]),
        ("Group { if on { Text(\"a\") }\nif tab > 0 { Text(\"b\") } }", &[]),
        ("if on { List { Text(\"a\") } } else { ScrollView { List { Text(\"b\") } } }", &["list", "scroll"]),
        ("if on { Text(\"a\") }", &["a"]),
        ("if on { VStack { Text(\"a\") } } else { Text(\"b\") }", &["vstack", "b"]),
        ("if on { Text(\"a\"); Text(\"b\") } else { Text(\"c\") }", &["c"]),
        ("if on { Text(\"a\"); if tab > 0 { Text(\"b\") } } else if tab > 1 { Text(\"c\") }", &["c"]),
        ("if on { if tab > 0 { Text(\"a\") } else { Text(\"b\") } } else { Text(\"c\"); Text(\"d\") }", &["a", "b"]),
        ("Group { Text(\"a\") }", &["a"]),
        ("Group { Text(\"a\"); Text(\"b\") }", &[]),
        ("Group { if on { Group { Text(\"a\") } } else { Group { Text(\"b\"); Text(\"c\") } } }", &["a"]),
        ("for i in range(1) { Text(\"a\") }", &[]),
        ("for i in range(1) { if on { Text(\"a\") } }", &[]),
        ("if on { for i in range(1) { Text(\"a\") } } else { Text(\"b\") }", &["b"]),
        ("if on { Text(\"a\"); if false { Text(\"b\") } }", &["a"]),
        ("if on { Text(\"a\"); if true { Text(\"b\") } }", &[]),
        ("if on { if false { Text(\"a\") } else { Text(\"b\") } }", &["b"]),
        ("component Page() {\nlet next = tab + 1\nText(\"a\")\n}\nPage()", &["a"]),
        ("component Page() {\nlet next = tab + 1\nText(\"a\")\nText(\"b\")\n}\nPage()", &[]),
        ("component Page() {\nText(\"a\")\nif on { Text(\"b\") }\n}\nif tab == 0 { Page() }", &[]),
    ];
    for (page, expected) in pages {
        let document = compiled(&format!("state on = true\nstate tab = 0\n{page}")).unwrap();
        let mut alone = Vec::new();
        let mut stack = vec![document.root];
        while let Some(at) = stack.pop() {
            let node = &document.nodes[at as usize];
            if node.prop(PropKey::Alone).is_some() {
                let text = node.prop(PropKey::Text).and_then(|p| match p {
                    PropValue::Constant(text) => text.as_str(),
                    _ => None,
                });
                alone.push(text.unwrap_or(node.kind.name()).to_string());
            }
            stack.extend(node.children.iter().rev());
        }
        assert_eq!(alone, expected, "{page}");
        let format = if expected.is_empty() { 3 } else { 4 };
        assert_eq!(file::write(&document)[4], format, "{page}");
    }
    assert!(compiled("Text(\"a\").alone()").is_err(), "a page can't say it itself");
}

fn scroll_item(view: &View) -> u32 {
    let drawing = view.drawing().unwrap();
    drawing.entries().iter().find(|e| drawing.look(e).kind == loom_page::drawing::Kind::Scroll).unwrap().item
}

#[test]
fn a_long_grid_builds_whole_lines() {
    let (mut view, reads) = long_view(
        r#"type Media { id: int, n: int }

component Page {
    state media: [Media] = []

    ScrollView {
        List(columns: 3, spacing: 2) {
            for m in media key m.id { Text("\(m.n)").frame(height: 100) }
        }
    }
}"#,
    );
    let media = view.slot("media").unwrap();
    view.set(media, long(4, 1000));
    view.update(START);
    let texts = shown_texts(&view);
    assert_eq!((texts.len(), texts[44].as_str()), (45, "44"));
    assert_eq!(*reads.borrow(), [(4, 0, 1), (4, 1, 44)]);
    let e = scroll_extent(&view);
    assert_eq!((e.max, e.ready_to), (33466.0, 1528.0));
    let frames = frames(&view);
    assert!(frames.contains("0 text: 268 102 132 100"), "{frames}");
    view.scrolled(scroll_id(&view), 20000.0, 20000.0);
    view.update(START + 1.0);
    let texts = shown_texts(&view);
    assert_eq!((texts.first().map(String::as_str), texts.len() % 3), (Some("561"), 0));
}

#[test]
fn a_fling_keeps_the_rows_it_passes() {
    let (mut view, _) = long_view(CHATS);
    let chats = view.slot("chats").unwrap();
    view.set(chats, long(9, 1000));
    view.update(START);
    let id = scroll_id(&view);
    let viewport = view.layout().unwrap().frame(view.layout().unwrap().scroll_item(id).unwrap()).height;
    for (from, rest) in [(0.0, 30000.0), (30000.0, 200.0), (200.0, 1400.0)] {
        for step in 0..=100 {
            let at = from + (rest - from) * step as f64 / 100.0;
            view.scrolled(id, at, rest);
            view.update(START + 1.0);
            let e = scroll_extent(&view);
            assert!(
                e.ready_from <= at && e.ready_to >= at + viewport,
                "at {at}, resting at {rest}: {} to {}",
                e.ready_from,
                e.ready_to
            );
            assert!(shown_texts(&view).len() < 80, "{} rows at {at}", shown_texts(&view).len());
        }
    }
}

#[test]
fn what_is_on_screen_stays_still() {
    let (mut view, _) = long_view(
        r#"component Page(top: number = 0) {
    state y: number = 0

    ScrollView(offset: $y) {
        VStack(alignment: .center) {
            Rectangle().frame(height: top)
            for i in range(30) {
                Text("\(i)").frame(height: 50).id("r\(i)")
            }
        }.id("content")
    }
}"#,
    );
    let (top, y) = (view.slot("top").unwrap(), view.slot("y").unwrap());
    view.update(START);
    let id = scroll_id(&view);
    view.scrolled(id, 500.0, 500.0);
    view.update(START + 1.0);
    view.set(top, Value::Int(100));
    view.update(START + 2.0);
    let e = scroll_extent(&view);
    assert_eq!((e.min, e.max), (-100.0, 900.0));
    assert!(frames(&view).contains("text: 192 600 16 50"), "{}", frames(&view));
    assert_eq!(view.layout().unwrap().frame(named(&view, "content")).y, -100.0);
    assert_eq!(view.slots()[y], Value::Int(600));
    assert!(view.next_event().is_none());
    view.scrolled(id, -100.0, -100.0);
    view.update(START + 3.0);
    view.set(top, Value::Int(200));
    view.update(START + 4.0);
    let e = scroll_extent(&view);
    assert_eq!((e.min, e.max), (-100.0, 1000.0));
    assert!(frames(&view).contains("text: 196 200 8 50"), "{}", frames(&view));
    assert_eq!(view.layout().unwrap().frame(named(&view, "content")).y, -100.0);
}

fn named(view: &View, name: &str) -> u32 {
    let (items, document) = (view.items(), view.document());
    let mut stack = vec![items.root()];
    while let Some(item) = stack.pop() {
        if items.value_of(document, item, PropKey::Id).is_some_and(|v| v.as_str() == Some(name)) {
            return item;
        }
        stack.extend(items.children(item));
    }
    panic!("no {name}")
}

fn text_id(view: &View, text: &str) -> Option<u64> {
    let drawing = view.drawing().unwrap();
    drawing.entries().iter().find_map(|e| match &drawing.look(e).content {
        Content::Text(t) if t.runs.iter().map(|r| &*r.text).collect::<String>() == text => Some(e.id),
        _ => None,
    })
}

#[test]
fn the_app_edits_a_long_list_in_place() {
    let (mut view, reads, data) = long_view_with(CHATS);
    data.borrow_mut().insert(9, (0..1000).collect());
    let chats = view.slot("chats").unwrap();
    view.set(chats, long(9, 1000));
    view.update(START);
    let twenty = text_id(&view, "row 20");
    data.borrow_mut().get_mut(&9).unwrap().remove(20);
    data.borrow_mut().get_mut(&9).unwrap().insert(0, 20);
    reads.borrow_mut().clear();
    assert!(view.rows_changed(9, &[(20, 1, 0), (0, 0, 1)]).is_ok());
    assert!(view.needs_update());
    view.update(START + 1.0);
    let texts = shown_texts(&view);
    assert_eq!(&texts[..4], ["row 20", "row 0", "row 1", "row 2"]);
    assert_eq!(texts[21], "row 21");
    assert_eq!(text_id(&view, "row 20"), twenty);
    assert_eq!(*reads.borrow(), [(9, 0, 1)]);
    assert_eq!(view.rows_changed(9, &[(1001, 0, 1)]), Err("a change is outside the list"));
    assert_eq!(view.rows_changed(8, &[(0, 0, 1)]), Err("no long list has that id"));

    let id = scroll_id(&view);
    view.scrolled(id, 10000.0, 10000.0);
    view.update(START + 2.0);
    let before = shown_texts(&view);
    data.borrow_mut().get_mut(&9).unwrap().splice(0..0, 1000..1005);
    view.rows_changed(9, &[(0, 0, 5)]).unwrap();
    view.update(START + 3.0);
    assert_eq!(shown_texts(&view), before);
    let e = scroll_extent(&view);
    assert_eq!((e.min, e.max), (-250.0, 49400.0));
    assert!(view.next_event().is_none());
    assert_eq!(view.slots()[chats], Value::LongList(Rc::new(LongList { id: 9, len: 1005, version: 2 })));
}

#[test]
fn a_move_sent_in_two_calls_keeps_its_row() {
    let (mut view, reads, data) = long_view_with(CHATS);
    data.borrow_mut().insert(9, (0..1000).collect());
    let chats = view.slot("chats").unwrap();
    view.set(chats, long(9, 1000));
    view.update(START);
    let twenty = text_id(&view, "row 20");
    data.borrow_mut().get_mut(&9).unwrap().remove(20);
    data.borrow_mut().get_mut(&9).unwrap().insert(0, 20);
    reads.borrow_mut().clear();
    view.rows_changed(9, &[(20, 1, 0)]).unwrap();
    view.rows_changed(9, &[(0, 0, 1)]).unwrap();
    view.update(START + 1.0);
    let texts = shown_texts(&view);
    assert_eq!(&texts[..4], ["row 20", "row 0", "row 1", "row 2"]);
    assert_eq!(texts[21], "row 21");
    assert_eq!(text_id(&view, "row 20"), twenty);
    assert_eq!(*reads.borrow(), [(9, 0, 1)]);
    assert_eq!(view.rows_changed(9, &[(1001, 0, 1)]), Err("a change is outside the list"));
}

const MOVES: &str = r##"extern library api { async func confirm(title: string, text: string) -> bool }

type Row { id: int }

component Page {
    state rows = [Row(id: 1), Row(id: 2), Row(id: 3), Row(id: 4), Row(id: 5)]
    state chats = [Row(id: 1), Row(id: 2), Row(id: 3), Row(id: 4)]
    state kept = true
    state ran: [[int]] = []

    func place(rows: [Row], id: int?) -> int = id == nil ? rows.count() : rows.findIndex(row => row.id == id)

    VStack {
        for r in rows key r.id {
            Text("row \(r.id)").frame(height: 20).movable(r.id != 4).id("row-\(r.id)")
        }.onMove { e =>
            let from = place(rows, e.key)
            let before = place(rows, e.before)
            ran.append([from, before > from ? before - 1 : before])
            if !kept { return }
            let done = await api.confirm("Move", "")
            if done { rows.move(from: from, before: before) }
        }
        Text("after").frame(height: 20).id("after")
        ScrollView {
            List {
                for c in chats key c.id {
                    Text("chat \(c.id)").frame(height: 30).id("chat-\(c.id)")
                }.onMove { e =>
                    let done = await api.confirm("Move", "")
                    if done { chats.move(from: place(chats, e.key), before: place(chats, e.before)) }
                }
            }
        }.frame(height: 200)
    }
}"##;

fn moves_view() -> View {
    let (mut view, _) = long_view(MOVES);
    view.update(START);
    view
}

fn confirm(view: &mut View, answer: bool) {
    let mut call = None;
    while let Some(event) = view.next_event() {
        if let Event::Await { call: c, .. } = event {
            call = Some(c);
        }
    }
    assert!(view.answer(call.expect("no call to answer"), Ok(Value::Bool(answer))));
}

fn shown(view: &View, prefix: &str) -> Vec<String> {
    shown_texts(view).into_iter().filter(|t| t.starts_with(prefix)).collect()
}

#[test]
fn a_moved_row_holds_its_place_until_the_handler_ends() {
    let mut view = moves_view();
    let three = text_id(&view, "row 3");
    view.move_row("row-3", 0).unwrap();
    view.update(START + 1.0);
    assert_eq!(shown(&view, "row"), ["row 3", "row 1", "row 2", "row 4", "row 5"]);
    assert_eq!(text_id(&view, "row 3"), three);
    assert_eq!(view.move_row("row-1", 2), Err("a move is still landing"));
    confirm(&mut view, true);
    view.update(START + 2.0);
    assert_eq!(shown(&view, "row"), ["row 3", "row 1", "row 2", "row 4", "row 5"]);
    assert_eq!(text_id(&view, "row 3"), three);
    assert!(!view.needs_update());
}

#[test]
fn a_row_the_handler_does_not_move_goes_back() {
    let mut view = moves_view();
    view.move_row("row-1", 2).unwrap();
    view.update(START + 1.0);
    assert_eq!(shown(&view, "row"), ["row 2", "row 3", "row 1", "row 4", "row 5"]);
    confirm(&mut view, false);
    assert!(view.needs_update());
    view.update(START + 2.0);
    assert_eq!(shown(&view, "row"), ["row 1", "row 2", "row 3", "row 4", "row 5"]);
    assert!(!view.needs_update());
    let kept = view.slot("kept").unwrap();
    view.set(kept, Value::Bool(false));
    view.update(START + 3.0);
    view.move_row("row-2", 0).unwrap();
    view.update(START + 4.0);
    assert_eq!(shown(&view, "row"), ["row 1", "row 2", "row 3", "row 4", "row 5"]);
    assert_eq!(view.slots()[view.slot("ran").unwrap()], json::parse("[[0, 2], [1, 0]]").unwrap());
}

#[test]
fn a_row_moves_only_within_its_run() {
    let mut view = moves_view();
    assert_eq!(view.move_row("row-4", 0), Err("its row can't move"));
    assert_eq!(view.move_row("row-5", 2), Err("a row that can't move is in the way"));
    assert_eq!(view.move_row("row-1", 5), Err("the index is outside the list"));
    assert_eq!(view.move_row("after", 0), Err("neither it nor a row around it is in a loop with .onMove { … }"));
    assert_eq!(view.move_row("nothing", 0), Err("no item has that id"));
    view.move_row("row-2", 2).unwrap();
    view.move_row("row-1", 0).unwrap_err();
    assert_eq!(view.slots()[view.slot("ran").unwrap()], json::parse("[[1, 2]]").unwrap());
    assert!(view.move_row("row-1", 0).is_err());
}

#[test]
fn a_row_landing_where_it_started_runs_nothing() {
    let mut view = moves_view();
    view.move_row("row-2", 1).unwrap();
    assert!(!view.needs_update());
    assert_eq!(view.slots()[view.slot("ran").unwrap()], json::parse("[]").unwrap());
}

#[test]
fn a_lazy_list_in_state_keeps_its_moved_rows() {
    let mut view = moves_view();
    let four = text_id(&view, "chat 4");
    view.move_row("chat-4", 1).unwrap();
    view.update(START + 1.0);
    assert_eq!(shown(&view, "chat"), ["chat 1", "chat 4", "chat 2", "chat 3"]);
    assert_eq!(text_id(&view, "chat 4"), four);
    confirm(&mut view, true);
    view.update(START + 2.0);
    assert_eq!(shown(&view, "chat"), ["chat 1", "chat 4", "chat 2", "chat 3"]);
    assert_eq!(text_id(&view, "chat 4"), four);
    view.move_row("chat-1", 3).unwrap();
    view.update(START + 3.0);
    assert_eq!(shown(&view, "chat"), ["chat 4", "chat 2", "chat 3", "chat 1"]);
    confirm(&mut view, false);
    view.update(START + 4.0);
    assert_eq!(shown(&view, "chat"), ["chat 1", "chat 4", "chat 2", "chat 3"]);
}

#[test]
fn a_list_changed_while_a_row_lands_follows_its_row() {
    for (name, row) in [("rows", "row"), ("chats", "chat")] {
        let mut view = moves_view();
        view.move_row(&format!("{row}-1"), 2).unwrap();
        view.update(START + 1.0);
        let slot = view.slot(name).unwrap();
        let ids = if name == "rows" { "[9, 1, 2, 3, 4, 5]" } else { "[9, 1, 2, 3, 4]" };
        let list: Vec<Value> = json::parse(ids)
            .unwrap()
            .as_list()
            .unwrap()
            .iter()
            .map(|id| json::parse(&format!(r#"{{"id": {}}}"#, id.as_int().unwrap())).unwrap())
            .collect();
        view.set(slot, Value::list(list));
        view.update(START + 2.0);
        let texts = |ids: &[i64]| ids.iter().map(|i| format!("{row} {i}")).collect::<Vec<_>>();
        let tail: &[i64] = if name == "rows" { &[4, 5] } else { &[4] };
        assert_eq!(shown(&view, row), texts(&[&[9, 2, 3, 1][..], tail].concat()), "{name}");
        confirm(&mut view, false);
        view.update(START + 3.0);
        assert_eq!(shown(&view, row), texts(&[&[9, 1, 2, 3][..], tail].concat()), "{name}");
        assert!(!view.needs_update());
    }
}

fn changing(rows: &str, around: &str, answers: &str) -> View {
    let source = format!(
        r#"extern library api {{ async func confirm(title: string, text: string) -> bool }}

component Page {{
    event moved()
    state rows: [int] = {rows}

    {around}
        for r in rows {{
            Text("row \(r)").frame(width: 300, height: 20 + r * 9).onTap {{ }}.id("r\(r)")
        }}.onMove {{ e => {answers} }}
    }} }}
}}"#
    );
    let (mut view, _) = long_view(&source);
    for k in 0..3 {
        view.update(START + f64::from(k));
    }
    view
}

fn give(view: &mut View, name: &str, rows: &str) {
    let slot = view.slot(name).unwrap();
    view.set(slot, json::parse(rows).unwrap());
}

fn tops(view: &mut View, rows: &[String]) -> Vec<(f64, f64)> {
    let ids: Vec<u64> = rows.iter().map(|r| text_id(view, r).unwrap()).collect();
    ids.iter().map(|&id| view.corners(id, f64::INFINITY).unwrap()).map(|c| (c[0].1, c[2].1)).collect()
}

const AROUND: [&str; 3] = ["ScrollView { List {", "ScrollView { VStack {", "VStack { VStack {"];

const PLACES: &str = "rows.move(from: rows.findIndex(r => r == e.key), before: e.before == nil ? rows.count() : rows.findIndex(r => r == e.before))";

#[test]
fn a_list_that_changes_right_after_a_move_shows_the_app_s_rows() {
    for around in AROUND {
        for answers in ["emit moved()", PLACES] {
            for (row, to) in [(3, 0), (3, 1), (1, 2)] {
                for given in ["[7, 8]", "[1, 2]", "[1]", "[]", "[3]", "[3, 1, 2, 4]", "[7, 8, 9]", "[2, 3]"] {
                    let name = format!("{around} {answers}, {row} to {to}, then {given}");
                    let mut view = changing("[1, 2, 3]", around, answers);
                    let ids = [1, 2, 3].map(|r| text_id(&view, &format!("row {r}")).unwrap());
                    assert_ne!(view.focus(To::Item(ids[1], WHOLE)), 0);
                    view.move_row(&format!("r{row}"), to).unwrap();
                    give(&mut view, "rows", given);
                    for k in 4..7 {
                        view.update(START + f64::from(k));
                    }
                    let mut fresh = changing(given, around, answers);
                    let rows = shown(&view, "row");
                    assert_eq!(rows, shown(&fresh, "row"), "{name}");
                    assert_eq!(tops(&mut view, &rows), tops(&mut fresh, &rows), "{name}");
                    for (r, id) in (1..).zip(ids) {
                        let now = text_id(&view, &format!("row {r}"));
                        assert!(now.is_none_or(|now| now == id), "{name}: row {r} was built again");
                    }
                    let kept = rows.contains(&"row 2".into());
                    let focused = view.focused().map(|s| s.id);
                    assert_eq!(focused == Some(ids[1]), kept, "{name}: {focused:?}");
                    assert_eq!((view.items().order(), view.needs_update()), (None, false), "{name}");
                }
            }
        }
    }
}

#[test]
fn a_waiting_move_follows_its_row_when_the_list_changes_before_it_shows() {
    let cases: [(&str, &[&str]); 5] = [
        ("[9, 1, 2, 3]", &["row 9", "row 3", "row 1", "row 2"]),
        ("[3, 1, 2, 4]", &["row 3", "row 1", "row 2", "row 4"]),
        ("[2, 3]", &["row 3", "row 2"]),
        ("[1, 2]", &["row 1", "row 2"]),
        ("[7, 8, 9]", &["row 7", "row 8", "row 9"]),
    ];
    for around in AROUND {
        for (given, wanted) in cases {
            let mut view = changing("[1, 2, 3]", around, "let done = await api.confirm(\"\", \"\")");
            view.move_row("r3", 0).unwrap();
            give(&mut view, "rows", given);
            for k in 4..7 {
                view.update(START + f64::from(k));
                assert_eq!(shown(&view, "row"), wanted, "{around} {given}, update {k}");
            }
            assert_eq!(view.items().order().is_some(), given.contains('3'), "{around} {given}");
            confirm(&mut view, true);
            view.update(START + 8.0);
            let rows: Vec<String> = given.trim_matches(['[', ']']).split(", ").map(|r| format!("row {r}")).collect();
            assert_eq!(shown(&view, "row"), rows, "{around} {given}");
        }
    }
}

#[test]
fn a_list_that_changes_back_before_a_move_shows_has_its_rows() {
    let given = "[1, 2, 3, 4, 5]";
    for around in AROUND {
        for changed in ["[9, 8, 1, 2, 3, 4, 5]", "[1, 2, 3]", "[2]", "[5, 4, 3, 2, 1]"] {
            for to in [0, 1, 2, 6] {
                let mut view = changing(given, around, "emit moved()");
                give(&mut view, "rows", changed);
                _ = view.move_row("r2", to);
                give(&mut view, "rows", given);
                for k in 4..7 {
                    view.update(START + f64::from(k));
                }
                let mut fresh = changing(given, around, "emit moved()");
                let rows = shown(&view, "row");
                assert_eq!(rows, shown(&fresh, "row"), "{around} {changed} to {to}");
                assert_eq!(tops(&mut view, &rows), tops(&mut fresh, &rows), "{around} {changed} to {to}");
            }
        }
    }
}

#[test]
fn a_move_ends_when_its_loop_changes_between_the_app_s_list_and_the_state_s() {
    let source = r#"extern library api { async func confirm(title: string, text: string) -> bool }

type Chat { id: int, n: int }

component Page {
    state chats: [Chat] = []
    state rows: [Chat] = []
    state tab = 0

    ScrollView {
        List {
            for c in tab == 0 ? chats : rows key c.id {
                Text("row \(c.n)").frame(height: 40).id("r\(c.n)")
            }.onMove { e =>
                let done = await api.confirm("", "")
            }
        }
    }
}"#;
    for first in [0, 1] {
        for updated in [false, true] {
            for (name, to) in [("r1", 0), ("r2", 3), ("r2", 0)] {
                let (mut view, _, data) = long_view_with(source);
                let ids = if first == 0 { 1..3 } else { 1..5 };
                let rows: Vec<String> = ids.rev().map(|i| format!(r#"{{"id": {i}, "n": {i}}}"#)).collect();
                let len = if first == 0 { 6 } else { 1 };
                data.borrow_mut().insert(9, (0..len).collect());
                let (chats, tab) = (view.slot("chats").unwrap(), view.slot("tab").unwrap());
                view.set(chats, long(9, len as u64));
                give(&mut view, "rows", &format!("[{}]", rows.join(", ")));
                view.set(tab, Value::Int(first));
                view.update(START);
                view.update(START + 1.0);
                view.move_row(name, to).unwrap();
                if updated {
                    view.update(START + 2.0);
                }
                view.set(tab, Value::Int(1 - first));
                view.update(START + 3.0);
                let wanted: &[&str] = if first == 0 { &["row 2", "row 1"] } else { &["row 0"] };
                let case = format!("{name} to {to} from {first}, updated {updated}");
                assert_eq!(shown(&view, "row"), wanted, "{case}");
                assert_eq!(view.items().order(), None, "{case}");
                confirm(&mut view, true);
                view.update(START + 4.0);
                assert_eq!(shown(&view, "row"), wanted, "{case}");
            }
        }
    }
}

#[test]
fn only_the_moved_loop_slides() {
    let mut view = moves_view();
    let item = |view: &View, id: &str| named(view, id);
    view.move_row("row-1", 2).unwrap();
    view.update(START + 1.0);
    let slides = |view: &View, id: &str| view.animations().runs(item(view, id)).len();
    assert_eq!((slides(&view, "row-2"), slides(&view, "row-1")), (1, 1));
    assert_eq!(slides(&view, "row-5"), 0);
    let mut theme = theme();
    theme.less_motion = true;
    view.set_theme(theme);
    view.update(START + 2.0);
    confirm(&mut view, false);
    view.update(START + 3.0);
    assert_eq!((slides(&view, "row-2"), slides(&view, "row-1")), (0, 0));
}

const LONG_MOVES: &str = r##"extern library api { async func confirm(title: string, text: string) -> bool }

type Chat { id: int, n: int }

component Page {
    state chats: [Chat] = []

    ScrollView {
        List {
            for c in chats key c.id {
                Text("row \(c.n)").frame(height: 50).movable(c.n != 900).id("r\(c.n)")
            }.onMove {
                let done = await api.confirm("Move", "")
            }
        }
    }
}"##;

fn long_moves(len: i64) -> (View, Reads, Data) {
    let (mut view, reads, data) = long_view_with(LONG_MOVES);
    data.borrow_mut().insert(9, (0..len).collect());
    let chats = view.slot("chats").unwrap();
    view.set(chats, long(9, len as u64));
    view.update(START);
    (view, reads, data)
}

fn app_moves(view: &mut View, data: &Data, from: u64, to: u64) {
    let mut data = data.borrow_mut();
    let rows = data.get_mut(&9).unwrap();
    let n = rows.remove(from as usize);
    rows.insert(to as usize, n);
    view.rows_changed(9, &[(from, 1, 0), (to, 0, 1)]).unwrap();
}

#[test]
fn a_long_list_row_lands_where_the_app_moves_it() {
    let (mut view, reads, data) = long_moves(1000);
    let two = text_id(&view, "row 2");
    view.move_row("r2", 0).unwrap();
    reads.borrow_mut().clear();
    view.update(START + 1.0);
    assert_eq!(&shown_texts(&view)[..4], ["row 2", "row 0", "row 1", "row 3"]);
    assert_eq!(text_id(&view, "row 2"), two);
    assert!(reads.borrow().is_empty());
    assert_eq!(view.rows_held(9, 0), Some((0, 31)));
    confirm(&mut view, true);
    app_moves(&mut view, &data, 2, 0);
    view.update(START + 2.0);
    assert_eq!(&shown_texts(&view)[..4], ["row 2", "row 0", "row 1", "row 3"]);
    assert_eq!(text_id(&view, "row 2"), two);
    assert_eq!(*reads.borrow(), [(9, 0, 1)], "only the row in the slot is read again, once");
    view.update(START + 3.0);
    assert!(!view.needs_update());
}

#[test]
fn a_long_list_row_moved_by_the_app_from_an_emit_never_goes_back() {
    let (mut view, reads, data) = long_view_with(MOVES_SENT);
    data.borrow_mut().insert(9, (0..1000).collect());
    let chats = view.slot("chats").unwrap();
    view.set(chats, long(9, 1000));
    view.update(START);
    let two = text_id(&view, "row 2");
    view.move_row("r2", 0).unwrap();
    let mut moved = None;
    while let Some(event) = view.next_event() {
        if let Event::Named { name, args } = event
            && &*name == "moved"
        {
            moved = Some((args[0].as_int().unwrap() as u64, args[1].as_int().unwrap() as u64));
        }
    }
    assert_eq!(moved, Some((9_000_002, 9_000_000)));
    app_moves(&mut view, &data, 2, 0);
    reads.borrow_mut().clear();
    view.update(START + 1.0);
    assert_eq!(&shown_texts(&view)[..4], ["row 2", "row 0", "row 1", "row 3"]);
    assert_eq!(text_id(&view, "row 2"), two);
    assert_eq!(*reads.borrow(), [(9, 0, 1)], "only the row in the slot is read again, once");
    assert!(!view.needs_update());
}

const MOVES_SENT: &str = r#"type Chat { id: int, n: int }

component Page {
    state chats: [Chat] = []
    event moved(key: int, before: int?)

    ScrollView {
        List {
            for c in chats key c.id { Text("row \(c.n)").frame(height: 50).id("r\(c.n)") }.onMove { e =>
                var first = 4
                first += 1
                emit moved(e.key, e.before)
            }
        }
    }
}"#;

const MOVES_TOLD: &str = r#"title "Moves told"
state chats = 0
ScrollView {
    List {
        for c in chats key c.id { Text("row \(c.n)").frame(height: 50).id("r\(c.n)") }.onMove {
            let first = "own"
            let second = "names"
            emit("moved", from, to, first, second)
        }
    }
}
"#;

fn asking_for_keys(source: &str) -> (View, Reads, Data) {
    let mut document = compiled(source).unwrap();
    let is_loop = |n: &&mut Node| n.prop(PropKey::OnMove).is_some();
    let looped = document.nodes.iter_mut().find(is_loop).unwrap();
    looped.props.push(Prop::new(PropKey::MoveKeys, PropValue::Constant(Value::Bool(true))));
    seen(document, |_, _, _| RowPlace::Unknown)
}

fn with_rows(view: &mut View, data: &Data, len: u64) {
    data.borrow_mut().insert(9, (0..len as i64).collect());
    let chats = view.slot("chats").unwrap();
    view.set(chats, long(9, len));
    view.update(START);
}

fn told(view: &mut View) -> Vec<String> {
    let mut told = Vec::new();
    while let Some(event) = view.next_event() {
        if let Event::Named { name, args } = event
            && &*name == "moved"
        {
            told.push(args.iter().map(value).collect::<Vec<_>>().join(" "));
        }
    }
    told
}

#[test]
fn a_page_that_asks_for_them_gets_the_keys_of_a_moved_row_and_of_the_next() {
    let cases = [
        ("r2", 0, "2 0 9000002 9000000"),
        ("r0", 2, "0 2 9000000 9000003"),
        ("r3", 4, "3 4 9000003 9000005"),
        ("r3", 500, "3 500 9000003 9000501"),
        ("r3", 999, "3 999 9000003 null"),
    ];
    for (row, to, wanted) in cases {
        let (mut view, reads, data) = asking_for_keys(MOVES_TOLD);
        with_rows(&mut view, &data, 1000);
        reads.borrow_mut().clear();
        view.move_row(row, to).unwrap();
        assert_eq!(told(&mut view), [wanted], "{row} to {to}");
        let read: u64 = reads.borrow().iter().map(|r| r.2).sum();
        assert_eq!(read, u64::from(to != 999), "{row} to {to}");
    }
}

#[test]
fn an_action_of_a_page_that_asks_for_no_keys_has_its_own_names_there() {
    let (mut view, reads, data) = old_view(MOVES_TOLD);
    with_rows(&mut view, &data, 1000);
    reads.borrow_mut().clear();
    view.move_row("r2", 0).unwrap();
    assert_eq!(told(&mut view), ["2 0 \"own\" \"names\""]);
    assert!(reads.borrow().is_empty());
}

type DuringDrag = (&'static str, &'static [i64], [(u64, u64, u64); 1], [&'static str; 2]);

#[test]
fn a_moved_row_s_keys_count_in_the_list_the_app_has_when_it_drops() {
    let changes: [DuringDrag; 4] = [
        ("one comes in before", &[7000, 0, 1, 2, 3, 4, 5], [(0, 0, 1)], ["3 1 9000002 9000000", "3 0 9000002 9007000"]),
        ("one comes in at the slot", &[0, 7000, 1, 2, 3, 4, 5], [(1, 0, 1)], ["3 0 9000002 9000000"; 2]),
        ("the first one goes", &[1, 2, 3, 4, 5], [(0, 1, 0)], ["1 0 9000002 9000001"; 2]),
        ("one comes in behind", &[0, 1, 2, 7000, 3, 4, 5], [(3, 0, 1)], ["2 0 9000002 9000000"; 2]),
    ];
    for (name, rows, change, both) in changes {
        for (updated, wanted) in [false, true].into_iter().zip(both) {
            let (mut view, _, data) = asking_for_keys(MOVES_TOLD);
            with_rows(&mut view, &data, 6);
            let send = |view: &mut View, action, y, time| {
                let at =
                    Pointer { action, kind: MOUSE, button: LEFT, clicks: 1, x: 40.0, y, time, ..Pointer::default() };
                view.pointer(&at);
            };
            send(&mut view, DOWN, 125.0, START + 0.1);
            for step in 1..=12 {
                send(&mut view, MOVE, 125.0 - 10.0 * f64::from(step), START + 0.1);
                view.update(START + 0.1);
            }
            assert!(view.items().dragged().is_some(), "{name}");
            data.borrow_mut().insert(9, rows.to_vec());
            view.rows_changed(9, &change).unwrap();
            if updated {
                view.update(START + 0.2);
            }
            send(&mut view, UP, 5.0, START + 0.3);
            assert_eq!(told(&mut view), [wanted], "{name}, updated {updated}");
        }
    }
}

#[test]
fn a_page_of_the_new_language_reads_the_keys_of_rows_that_the_app_holds() {
    let cases = [("r2", 0, "9000002 9000000"), ("r0", 500, "9000000 9000501"), ("r3", 999, "9000003 null")];
    for (row, to, wanted) in cases {
        let (mut view, _, data) = long_view_with(MOVES_SENT);
        with_rows(&mut view, &data, 1000);
        view.move_row(row, to).unwrap();
        assert_eq!(told(&mut view), [wanted], "{row} to {to}");
    }
}

#[test]
fn the_keys_of_a_moved_row_count_in_the_rows_the_page_was_given_right_before() {
    let (mut view, _, _) = long_view_with(MOVES_SENT);
    let rows = |all: &[i64]| Value::list(all.iter().map(|&n| row(9, n)).collect());
    let chats = view.slot("chats").unwrap();
    view.set(chats, rows(&[0, 1, 2]));
    view.update(START);
    view.set(chats, rows(&[7, 0, 1, 2]));
    view.move_row("r0", 2).unwrap();
    assert_eq!(told(&mut view), ["9000000 9000002"]);
}

#[test]
fn a_row_moved_in_an_inner_list_has_keys_with_its_own_outer_row() {
    for around in ["List", "VStack"] {
        for (outer, wanted) in [(7, "9000007 9000009"), (8, "9000008 9000010")] {
            let source = format!(
                r#"type Chat {{ id: int, n: int }}

component Page {{
    state chats: [Chat] = []
    event moved(key: int, before: int?)

    ScrollView {{
        {around} {{
            for g in [7, 8] {{
                for c in chats key c.id + g {{ Text("row \(c.n)").frame(height: 50).id("\(g) \(c.n)") }}.onMove {{ e =>
                    emit moved(e.key, e.before)
                }}
            }}
        }}
    }}
}}"#
            );
            let (mut view, _, _) = long_view_with(&source);
            let chats = view.slot("chats").unwrap();
            view.set(chats, Value::list((0..4).map(|n| row(9, n)).collect()));
            view.update(START);
            view.move_row(&format!("{outer} 0"), 1).unwrap();
            assert_eq!(told(&mut view), [wanted], "{around}, {outer}");
        }
    }
}

#[test]
fn a_list_in_state_gives_the_keys_of_a_moved_row_too() {
    let source = MOVES_TOLD.replace("key c.id", "key \"k\\(c.id)\"");
    for list in ["List", "VStack"] {
        let (mut view, _, _) = asking_for_keys(&source.replace("List", list));
        give(&mut view, "chats", r#"[{"id": 4, "n": 0}, {"id": 5, "n": 1}, {"id": 6, "n": 2}]"#);
        view.update(START);
        for (row, to, wanted) in [("r0", 1, r#"0 1 "k4" "k6""#), ("r1", 0, r#"1 0 "k5" "k4""#)] {
            view.move_row(row, to).unwrap();
            assert_eq!(told(&mut view), [wanted], "{list}, {row} to {to}");
            for later in 1..4 {
                view.update(START + f64::from(later));
            }
        }
    }
}

#[test]
fn a_long_list_row_the_app_does_not_move_goes_back() {
    let (mut view, _, _) = long_moves(1000);
    view.move_row("r2", 0).unwrap();
    view.update(START + 1.0);
    confirm(&mut view, false);
    view.update(START + 2.0);
    assert_eq!(&shown_texts(&view)[..4], ["row 0", "row 1", "row 2", "row 3"]);
}

#[test]
fn a_long_list_changed_while_a_row_lands_follows_the_row() {
    let (mut view, _, data) = long_moves(1000);
    view.move_row("r2", 0).unwrap();
    view.update(START + 1.0);
    data.borrow_mut().get_mut(&9).unwrap().insert(0, 5000);
    view.rows_changed(9, &[(0, 0, 1)]).unwrap();
    view.update(START + 2.0);
    assert_eq!(&shown_texts(&view)[..5], ["row 5000", "row 2", "row 0", "row 1", "row 3"]);
    app_moves(&mut view, &data, 3, 1);
    view.update(START + 3.0);
    assert_eq!(&shown_texts(&view)[..5], ["row 5000", "row 2", "row 0", "row 1", "row 3"]);
    confirm(&mut view, true);
    view.update(START + 4.0);
    assert_eq!(&shown_texts(&view)[..5], ["row 5000", "row 2", "row 0", "row 1", "row 3"]);
}

#[test]
fn a_drop_counts_from_the_list_the_app_has_changed_since_the_last_update() {
    let (mut view, _, data) = long_moves(1000);
    data.borrow_mut().get_mut(&9).unwrap().insert(0, 5000);
    view.rows_changed(9, &[(0, 0, 1)]).unwrap();
    view.move_row("r2", 0).unwrap();
    data.borrow_mut().get_mut(&9).unwrap().insert(0, 6000);
    view.rows_changed(9, &[(0, 0, 1)]).unwrap();
    view.update(START + 1.0);
    assert_eq!(&shown_texts(&view)[..6], ["row 6000", "row 2", "row 5000", "row 0", "row 1", "row 3"]);
    confirm(&mut view, true);
    app_moves(&mut view, &data, 4, 1);
    view.update(START + 2.0);
    assert_eq!(&shown_texts(&view)[..6], ["row 6000", "row 2", "row 5000", "row 0", "row 1", "row 3"]);

    let mut view = moves_view();
    let rows = view.slot("rows").unwrap();
    view.set(rows, json::parse(r#"[{"id": 9}, {"id": 1}, {"id": 2}, {"id": 3}, {"id": 4}, {"id": 5}]"#).unwrap());
    view.move_row("row-2", 0).unwrap();
    view.update(START + 1.0);
    assert_eq!(shown(&view, "row"), ["row 2", "row 9", "row 1", "row 3", "row 4", "row 5"]);
    assert_eq!(value(&view.slots()[view.slot("ran").unwrap()]), "[[2 0]]");

    let mut view = moves_view();
    let chats = view.slot("chats").unwrap();
    view.set(chats, json::parse(r#"[{"id": 9}, {"id": 1}, {"id": 2}, {"id": 3}]"#).unwrap());
    view.move_row("chat-3", 0).unwrap();
    view.update(START + 1.0);
    assert_eq!(shown(&view, "chat"), ["chat 3", "chat 9", "chat 1", "chat 2"]);
}

#[test]
fn a_long_list_row_moves_only_within_its_run() {
    let (mut view, _, _) = long_moves(1000);
    let id = scroll_id(&view);
    view.scrolled(id, 44000.0, 44000.0);
    view.update(START + 1.0);
    assert_eq!(view.move_row("r899", 950), Err("a row that can't move is in the way"));
    assert_eq!(view.move_row("r900", 0), Err("its row can't move"));
    assert_eq!(view.move_row("r899", 1000), Err("the index is outside the list"));
    view.move_row("r899", 0).unwrap();
}

#[test]
fn a_row_dragged_across_a_long_list_reads_only_what_it_shows() {
    let (mut view, reads, data) = long_moves(100_000);
    let id = scroll_id(&view);
    view.scrolled(id, 2_500_000.0, 2_500_000.0);
    view.update(START + 1.0);
    let before = shown_texts(&view);
    let built = view.work().rows;
    reads.borrow_mut().clear();
    view.move_row("r50010", 49710).unwrap();
    let checked: u64 = reads.borrow().iter().map(|r| r.2).sum();
    reads.borrow_mut().clear();
    view.update(START + 2.0);
    let read: u64 = reads.borrow().iter().map(|r| r.2).sum();
    assert_eq!((checked, read, view.work().rows - built), (272, 0, 0));
    confirm(&mut view, true);
    app_moves(&mut view, &data, 50010, 49710);
    view.update(START + 3.0);
    let texts = shown_texts(&view);
    assert_eq!(texts[..5], before[..5]);
    let at = texts.iter().position(|t| t == "row 50000").unwrap();
    assert_eq!(texts[at + 1], "row 50001");
}

#[test]
fn a_list_moves_an_item_to_an_index() {
    let (mut view, _, _) = old_view(
        "state xs = [1, 2, 3, 4]\nstate rows = [[tags: [1, 2, 3]]]\non go(a, b) { xs.move(from: a, to: b) }\non tag(i, a, b) { rows[i].tags.move(from: a, to: b) }\nText(\"a\")",
    );
    view.update(START);
    let xs = view.slot("xs").unwrap();
    for (from, to, after) in [
        (0, 2, "[2, 3, 1, 4]"),
        (3, 0, "[4, 2, 3, 1]"),
        (1, 1, "[4, 2, 3, 1]"),
        (4, 0, "[4, 2, 3, 1]"),
        (0, -1, "[4, 2, 3, 1]"),
    ] {
        view.send("go", &[Value::Int(from), Value::Int(to)]);
        assert_eq!(view.slots()[xs], json::parse(after).unwrap(), "{from} {to}");
    }
    view.send("tag", &[Value::Int(0), Value::Int(2), Value::Int(0)]);
    assert_eq!(view.slots()[view.slot("rows").unwrap()], json::parse(r#"[{"tags": [3, 1, 2]}]"#).unwrap());
}

#[test]
fn a_header_far_above_is_read_back() {
    let source = r#"type Chat { id: int, n: int }

component Page {
    state chats: [Chat] = []

    ScrollView {
        List {
            for c in chats key c.id {
                if c.n % 1500 == 0 {
                    Text("head \(c.n)").frame(height: 30).sticky()
                } else {
                    Text("row \(c.n)").frame(height: 50)
                }
            }
        }
    }
}
"#;
    let (mut view, reads, _) = long_view_with(source);
    let chats = view.slot("chats").unwrap();
    view.set(chats, long(9, 5000));
    view.update(START);
    let id = scroll_id(&view);
    assert_eq!(shown_texts(&view)[0], "head 0");
    reads.borrow_mut().clear();
    view.scrolled(id, 117000.0, 117000.0);
    view.update(START + 1.0);
    let texts = shown_texts(&view);
    assert_eq!(texts[0], "head 1500", "{texts:?}");
    assert!(texts[1].starts_with("row 23"), "{texts:?}");
    let back: u64 = reads.borrow().iter().filter(|r| r.1 < 2300).map(|r| r.2).sum();
    assert!(back <= 1000, "{:?}", reads.borrow());
    assert_eq!(reads.borrow().len(), 2, "{:?}", reads.borrow());
    let layout = view.layout().unwrap();
    let head = view.drawing().unwrap().entries().iter().find(|e| layout.sticky(e.item).is_some()).map(|e| e.item);
    assert!(head.is_some());

    reads.borrow_mut().clear();
    view.scrolled(id, 64000.0, 64000.0);
    view.update(START + 2.0);
    assert!(shown_texts(&view)[0].starts_with("row "), "{:?}", shown_texts(&view));
}

fn text_item(view: &View, text: &str) -> Option<u32> {
    let drawing = view.drawing().unwrap();
    drawing.entries().iter().find_map(|e| match &drawing.look(e).content {
        Content::Text(t) if t.runs.iter().map(|r| &*r.text).collect::<String>() == text => Some(e.item),
        _ => None,
    })
}

#[test]
fn sizes_never_depend_on_where_an_item_is() {
    let source = r#"type Chat { id: int, n: int }

component Page {
    state chats: [Chat] = []

    ScrollView {
        List(spacing: 3) {
            for c in chats key c.id {
                VStack(spacing: 1.5) {
                    Text("row \(c.n)").padding(3)
                    Text("under \(c.n)").font(size: 13.3)
                }
            }
        }
    }
}
"#;
    let (mut view, _, _) = long_view_with(source);
    view.resize(400.0, 600.0, 1.25);
    let chats = view.slot("chats").unwrap();
    view.set(chats, rows_of(0..12));
    view.update(START);
    let sizes = |view: &View| -> Vec<(u32, f64, f64)> {
        let layout = view.layout().unwrap();
        (0..12)
            .flat_map(|n| [format!("row {n}"), format!("under {n}")])
            .map(|t| {
                let item = text_item(view, &t).unwrap();
                let row = view.items().parent(item);
                let (f, r) = (layout.frame(item), layout.frame(row));
                (item, f.height, r.height)
            })
            .collect()
    };
    let before = sizes(&view);
    let whole = |v: f64| ((v * 1.25) - (v * 1.25).round()).abs() < 1e-9;
    assert!(before.iter().all(|s| whole(s.1) && whole(s.2)), "{before:?}");
    view.set(chats, Value::list((0..12).rev().map(|n| row(1, n)).collect()));
    view.update(START + 1.0);
    let after = sizes(&view);
    let heights = |s: &[(u32, f64, f64)]| s.iter().map(|s| (s.1, s.2)).collect::<Vec<_>>();
    assert_eq!(heights(&before), heights(&after));
    let changes = view.drawing().unwrap().changes().len();
    assert!(changes <= 48, "{changes} changes");
}

#[test]
fn scrolling_to_a_row_lands_on_it() {
    let source = r#"type Chat { id: int, n: int }

component Page {
    state chats: [Chat] = []
    public func jump(id: int, edge: ScrollPlace) { scroll.to("chats", row: id, edge) }
    public func leap(id: int) { scroll.to("chats", row: id, animated: false) }
    public func land(id: int) { scroll.to("chats", row: id, .start, animated: false) }

    ScrollView {
        List {
            for c in chats key c.id {
                Text("row \(c.n)").frame(height: 30 + c.n % 3 * 20)
            }
        }.id("chats")
    }
}
"#;
    let (mut view, _, _) = long_view_with(source);
    let chats = view.slot("chats").unwrap();
    view.set(chats, long(9, 1000));
    view.update(START);
    while view.next_event().is_some() {}
    view.send("jump", &[key_of(9, 500), Value::string("start")]);
    view.update(START + 1.0);
    let mut scrolls = Vec::new();
    while let Some(e) = view.next_event() {
        if let Event::Scroll { to, motion, .. } = e {
            scrolls.push((to, motion));
        }
    }
    let item = text_item(&view, "row 500").expect("row 500 is built");
    let y = view.layout().unwrap().exact_frame(item).y;
    assert_eq!(scrolls, [(y, Motion::Ease)]);
    view.send("leap", &[key_of(9, 20)]);
    view.update(START + 1.5);
    let mut scrolls = Vec::new();
    while let Some(e) = view.next_event() {
        if let Event::Scroll { to, motion, .. } = e {
            scrolls.push((to, motion));
        }
    }
    let y = view.layout().unwrap().exact_frame(text_item(&view, "row 20").unwrap()).y;
    assert_eq!(scrolls, [(y, Motion::Jump)]);
    view.send("land", &[key_of(9, 300)]);
    view.update(START + 1.7);
    let mut motions = Vec::new();
    while let Some(e) = view.next_event() {
        if let Event::Scroll { motion, .. } = e {
            motions.push(motion);
        }
    }
    assert_eq!(motions, [Motion::Jump], "an edge and then animated");
    assert!(shown_texts(&view).contains(&"row 300".to_string()));

    view.send("jump", &[key_of(9, 999), Value::string("end")]);
    view.update(START + 2.0);
    let mut last = None;
    while let Some(e) = view.next_event() {
        if let Event::Scroll { to, .. } = e {
            last = Some(to);
        }
    }
    assert_eq!(last, scroll_extent(&view).max.into());
    assert!(shown_texts(&view).contains(&"row 999".to_string()));
}

fn rows_of(n: std::ops::Range<i64>) -> Value {
    Value::list(n.map(|n| row(1, n)).collect())
}

#[test]
fn a_list_in_state_builds_the_rows_near_where_it_rests() {
    let (mut view, reads) = long_view(CHATS);
    let chats = view.slot("chats").unwrap();
    view.set(chats, rows_of(0..1000));
    view.update(START);
    let texts = shown_texts(&view);
    assert_eq!((texts.len(), texts[0].as_str(), texts[30].as_str()), (35, "row 0", "row 30"));
    assert!(reads.borrow().is_empty());
    assert_eq!(scroll_extent(&view).max, 49400.0);
    let id = scroll_id(&view);
    view.scrolled(id, 10000.0, 10000.0);
    view.update(START + 1.0);
    let texts = shown_texts(&view);
    assert!(texts.contains(&"row 200".to_string()) && !texts.contains(&"row 0".to_string()), "{texts:?}");
    view.set(chats, Value::list((0..1000).rev().map(|n| row(1, n)).collect()));
    view.update(START + 2.0);
    let texts = shown_texts(&view);
    assert!(texts.len() < 80 && texts.contains(&"row 799".to_string()), "{texts:?}");
    assert!(view.rows_changed(1 << 63, &[(0, 1, 0)]).is_err());
}

#[test]
fn a_list_in_state_with_section_rows_is_lazy_unless_they_span_a_grid() {
    let page = |list: &str| {
        format!(
            "title \"Sections\"\nstate chats = []\nScrollView {{\n    {list} {{\n        for c in chats key c.id {{\n            Text(\"row \\(c.n)\").frame(height: 40).section(c.n % 10 == 0)\n        }}\n    }}\n}}\n"
        )
    };
    for (list, lazy) in [("List(spacing: 0)", true), ("LazyGrid(columns: 2)", false)] {
        let (mut view, _, _) = old_view(&page(list));
        let chats = view.slot("chats").unwrap();
        view.set(chats, rows_of(0..1000));
        view.update(START);
        let built = view.items().len();
        assert_eq!(built < 200, lazy, "{list} built {built} items");
        assert!(text_item(&view, "row 0").is_some(), "{list}");
    }
}

#[test]
fn scrolling_to_an_id_in_a_row_not_built_lands_on_it() {
    let source = r#"type Chat { id: int, n: int }

component Page {
    state chats: [Chat] = []
    public func look(n: int) { scroll.to("r\(n)", .start) }

    ScrollView {
        List {
            for c in chats key c.id {
                HStack { Text("row \(c.n)").id("r\(c.n)") }.frame(height: 30 + c.n % 3 * 20)
            }
        }
    }
}
"#;
    let (mut view, _, _) = long_view_with(source);
    let chats = view.slot("chats").unwrap();
    view.set(chats, rows_of(0..1000));
    view.update(START);
    while view.next_event().is_some() {}
    assert!(text_item(&view, "row 700").is_none());
    view.send("look", &[Value::Int(700)]);
    view.update(START + 1.0);
    let mut scrolls = Vec::new();
    while let Some(e) = view.next_event() {
        if let Event::Scroll { to, .. } = e {
            scrolls.push(to);
        }
    }
    let item = text_item(&view, "row 700").expect("row 700 is built");
    let layout = view.layout().unwrap();
    let y = layout.exact_frame(view.items().parent(item)).y + layout.exact_frame(item).y;
    assert_eq!(scrolls.last().copied(), Some(y));
}

const NAMED: [(&str, &str); 7] = [
    ("no let", r#"Text("row \(n)").frame(height: 50).id("r\(n)")"#),
    ("a let", r#"let name = "r\(n)"; Text("row \(n)").frame(height: 50).id(name)"#),
    (
        "a let in a let",
        r#"let name = "r\(n)"
            Group { let again = name; Text("row \(n)").frame(height: 50).id(again) }"#,
    ),
    (
        "a let in an if",
        r#"if n >= 0 { let name = "r\(n)"; Text("row \(n)").frame(height: 50).id(name) } else { Text("none") }"#,
    ),
    ("a component", r#"Row(n: n).id("r\(n)")"#),
    ("a let deeper in the row", r#"VStack { let name = "r\(n)"; Text("row \(n)").frame(height: 50).id(name) }"#),
    (
        "a let after another view's",
        r#"Group { let name = "r\(n)"; Text("row \(n)").frame(height: 50).id(name) }
            Group { let none = n < 0; if none { Text("none").id("none") } }"#,
    ),
];

#[test]
fn scrolling_to_an_id_behind_a_let_lands_on_it() {
    for (what, row) in NAMED {
        let source = format!(
            r#"component Page {{
    state rows = range(3000)
    public func look(id: string) {{ scroll.to(id, .start) }}

    ScrollView {{
        List {{
            for n in rows {{
                {row}
            }}
        }}
    }}
}}

component Row(n: int) {{
    let title = "row \(n)"
    Text(title).frame(height: 50)
}}"#
        );
        let (mut view, _, _) = long_view_with(&source);
        view.update(START);
        while view.next_event().is_some() {}
        view.send("look", &[Value::string("r2000")]);
        view.update(START + 1.0);
        let mut scrolls = Vec::new();
        while let Some(e) = view.next_event() {
            if let Event::Scroll { to, .. } = e {
                scrolls.push(to);
            }
        }
        assert!(text_item(&view, "row 2000").is_some(), "{what}: row 2000 isn't built");
        assert_eq!(scrolls, [100_000.0], "{what}");
    }
}

const HEADED: [(&str, &str); 8] = [
    ("no let", r#"Text("row \(c.n)").frame(height: 50).sticky(c.n % 1500 == 0)"#),
    ("a let", r#"let head = c.n % 1500 == 0; Text("row \(c.n)").frame(height: 50).sticky(head)"#),
    (
        "a let in a let",
        r#"let left = c.n % 1500
                Group { let head = left == 0; Text("row \(c.n)").frame(height: 50).sticky(head) }"#,
    ),
    (
        "a let in an if",
        r#"if c.n % 1500 == 0 { let head = c.n % 1500 == 0; Text("row \(c.n)").frame(height: 50).sticky(head) }
                else { let head = c.n < 0; Text("row \(c.n)").frame(height: 50).sticky(head) }"#,
    ),
    ("a component", r#"Row(c).sticky(c.n % 1500 == 0)"#),
    ("a component that sticks", r#"Header(c)"#),
    (
        "a let beside a let",
        r#"let n = c.n
                let head = n % 1500 == 0
                Text("row \(n)").frame(height: 50).sticky(head)"#,
    ),
    (
        "a let after another view's",
        r#"Group { let head = c.n % 1500 == 0; Text("row \(c.n)").frame(height: 50).sticky(head) }
                Group { let none = c.n < 0; if none { Text("none").sticky(none) } }"#,
    ),
];

#[test]
fn a_header_behind_a_let_stays_in_sight() {
    for (what, row) in HEADED {
        let source = format!(
            r#"title "Headers"
state chats = []
component Row(c) {{
    let title = "row \(c.n)"
    Text(title).frame(height: 50)
}}
component Header(c) {{
    let head = c.n % 1500 == 0
    Text("row \(c.n)").frame(height: 50).sticky(head)
}}
ScrollView {{
    List(spacing: 0) {{
        for c in chats key c.id {{
                {row}
        }}
    }}
}}
"#
        );
        for in_state in [false, true] {
            let (mut view, _, data) = old_view(&source);
            data.borrow_mut().insert(9, (0..500).collect());
            view.set(view.slot("chats").unwrap(), if in_state { rows_of(0..500) } else { long(9, 500) });
            view.update(START);
            let scroll = scroll_id(&view);
            view.scrolled(scroll, 10_000.0, 10_000.0);
            view.update(START + 1.0);
            let texts = shown_texts(&view);
            assert!(texts.contains(&"row 200".to_string()), "{what}, in state {in_state}: {texts:?}");
            let layout = view.layout().unwrap();
            let header = text_item(&view, "row 0").and_then(|item| layout.sticky(item));
            assert!(header.is_some(), "{what}, in state {in_state}: {texts:?}");
        }
    }
}

#[test]
fn load_more_runs_once_per_page() {
    let source = r#"title "More"
state rows = 20
state loading = false
state calls = 0
state last = ""
on loadMore(id) { calls = calls + 1; last = id; loading = true }
on landed() { rows = rows + 40; loading = false }
ScrollView {
    VStack(spacing: 0) {
        for i in range(rows) key i { Text("\(i)").frame(height: 50) }
    }.loadMore(id: "feed", hasMore: rows < 100, loading: loading, token: rows)
}
"#;
    let (mut view, _, _) = old_view(source);
    let (calls, last) = (view.slot("calls").unwrap(), view.slot("last").unwrap());
    view.update(START);
    assert_eq!(view.slots()[calls], Value::Int(1));
    assert_eq!(view.slots()[last], Value::string("feed"));
    view.update(START + 1.0);
    assert_eq!(view.slots()[calls], Value::Int(1));
    view.send("landed", &[]);
    view.update(START + 2.0);
    assert_eq!(view.slots()[calls], Value::Int(1));
    let id = scroll_id(&view);
    view.scrolled(id, 850.0, 850.0);
    assert_eq!(view.slots()[calls], Value::Int(1));
    view.scrolled(id, 1100.0, 1100.0);
    assert_eq!(view.slots()[calls], Value::Int(2));
    view.update(START + 3.0);
    view.scrolled(id, 1200.0, 1200.0);
    assert_eq!(view.slots()[calls], Value::Int(2));
    view.send("landed", &[]);
    view.update(START + 4.0);
    view.scrolled(id, 4400.0, 4400.0);
    view.update(START + 5.0);
    assert_eq!(view.slots()[calls], Value::Int(2));
}

fn asks_of(source: &str, steps: &[&str]) -> Vec<usize> {
    let (mut view, _, _) = old_view(source);
    let mut now = START;
    let mut asked = 0;
    let mut told = |view: &mut View| {
        for _ in 0..3 {
            now += 1.0;
            view.update(now);
            asked += std::iter::from_fn(|| view.next_event()).filter(is_ask).count();
        }
        asked
    };
    let mut counts = vec![told(&mut view)];
    for step in steps {
        let (name, value) = step.split_once(' ').unwrap_or((step, ""));
        let value = match value {
            "" => vec![],
            "on" | "off" => vec![Value::Bool(value == "on")],
            n => vec![Value::Int(n.parse().unwrap())],
        };
        view.send(name, &value);
        counts.push(told(&mut view));
    }
    counts
}

fn is_ask(event: &Event) -> bool {
    matches!(event, Event::Named { name, .. } if &**name == "asked")
}

const ASKS: &str = "title \"Asks\"
state rows = 3
state hasMore = true
state loading = false
state shown = true
state unread = 0
state error = nil
state tabs = [[id: 1, busy: false]]
on atOnce(n) { loading = true rows = n loading = false }
on nothing() { loading = true loading = false }
on fail() { loading = true error = nil error = \"offline\" loading = false }
on count() { loading = true unread = unread + 1 loading = false }
on busy() { loading = true }
on newTabs(n) { tabs = [[id: 1, busy: true]] rows = n tabs = [[id: 1, busy: false]] }
on answer(n) { rows = n loading = false }
on show(on) { shown = on }
on more(on) { hasMore = on }
on grow(n) { rows = n }
on other() { unread = unread + 1 }
";

const ROWS: &str = "for i in range(rows) key i { Text(\"\\(i)\").frame(height: 50) }";

fn asks(states: &str, more: &str, steps: &[&str]) -> Vec<usize> {
    asks_in("", states, more, steps)
}

fn asks_in(handler: &str, states: &str, more: &str, steps: &[&str]) -> Vec<usize> {
    let source = format!(
        "{ASKS}{states}
on loadMore(id) {{ emit(\"asked\") {handler} }}
VStack {{
    if error != nil {{ Text(error) }}
    if !hasMore {{ Text(\"End\") }}
    if tabs[0].busy {{ Text(\"Loading\") }}
    if shown {{ ScrollView {{ {ROWS} }}.frame(height: 400).loadMore({more}) }}
}}
"
    );
    asks_of(&source, steps)
}

const PLAIN: &str = "threshold: 100, hasMore: hasMore, loading: loading";

#[test]
fn load_more_asks_again_after_an_answer_that_was_there_at_once() {
    assert_eq!(asks("", PLAIN, &["atOnce 6", "atOnce 7", "busy", "answer 9"]), [1, 2, 3, 3, 4]);
    assert_eq!(asks("", PLAIN, &["grow 4", "other"]), [1, 1, 1]);
    assert_eq!(asks("", PLAIN, &["atOnce 60", "atOnce 6"]), [1, 1, 2]);
    assert_eq!(asks("", PLAIN, &["more off", "atOnce 6", "more on"]), [1, 1, 1, 2]);
    assert_eq!(asks("", PLAIN, &["show off", "atOnce 6", "show on"]), [1, 1, 1, 2]);
    assert_eq!(asks("", PLAIN, &["show off", "show on"]), [1, 1, 1]);
    assert_eq!(asks("", "threshold: 100, loading: !hasMore || loading", &["atOnce 6", "grow 4"]), [1, 2, 2]);
    assert_eq!(asks("", "threshold: 100, hasMore: rows < 9, loading: loading", &["atOnce 6", "atOnce 9"]), [1, 2, 2]);
    assert_eq!(asks("state busy = nil", "threshold: 100, loading: busy || loading", &["atOnce 6"]), [1, 2]);
}

#[test]
fn load_more_waits_where_a_state_that_it_reads_changes_and_nothing_answers() {
    let counted = "threshold: 100, hasMore: page < 1000, loading: loading";
    assert_eq!(asks_in("page = page + 1", "state page = 0", counted, &["other", "grow 4", "atOnce 5"]), [1, 1, 1, 2]);
    let moving = "state near = 0\non nearer() { near = near + 1 }";
    let steps = ["nearer", "nearer", "nearer", "atOnce 6"];
    assert_eq!(asks(moving, "threshold: 100 + near, loading: loading", &steps), [1, 1, 1, 1, 2]);
    let rows = "threshold: 100, hasMore: rows < 100, loading: loading";
    assert_eq!(asks("", rows, &["grow 4", "grow 5", "grow 6", "atOnce 7"]), [1, 1, 1, 1, 2]);
    let steps = ["more off", "more on", "more off", "more on"];
    assert_eq!(asks("", PLAIN, &steps), [1; 5]);
}

#[test]
fn load_more_ends_when_an_answer_at_once_brings_nothing_new() {
    assert_eq!(asks("", PLAIN, &["nothing", "nothing", "other", "grow 4", "atOnce 5"]), [1, 1, 1, 1, 1, 2]);
    assert_eq!(asks("", PLAIN, &["fail", "fail", "fail", "atOnce 6"]), [1, 2, 2, 2, 3]);
    assert_eq!(asks("", PLAIN, &["count", "count", "atOnce 6"]), [1, 1, 1, 2]);
    assert_eq!(asks_in("loading = true loading = false", "", PLAIN, &["other", "other"]), [1; 3]);
    let fails = "loading = true error = nil error = \"offline\" loading = false";
    assert_eq!(asks_in(fails, "", PLAIN, &["other", "other"]), [2; 3]);
    let counts = format!("page = page + 1 {fails}");
    let counted = "threshold: 100, hasMore: page < 1000, loading: loading";
    assert_eq!(asks_in(&counts, "state page = 0", counted, &["other", "other"]), [2; 3]);
    let grows = "loading = true if rows < 6 { rows = rows + 1 } loading = false";
    assert_eq!(asks_in(grows, "", PLAIN, &["other", "other"]), [3, 4, 4]);
}

#[test]
fn load_more_ends_where_the_page_clears_a_failure_that_comes_back() {
    assert_eq!(asks_in("error = nil", "", PLAIN, &["fail", "fail", "fail", "atOnce 6"]), [1, 2, 2, 2, 3]);
}

#[test]
fn load_more_follows_a_local_to_the_states_behind_it() {
    let around = |before: &str, busy: &str, after: &str| {
        format!(
            "{ASKS}on loadMore(id) {{ emit(\"asked\") }}
VStack {{ {before} ScrollView {{ {ROWS} }}.frame(height: 400).loadMore(threshold: 100, loading: {busy}) {after} }}
"
        )
    };
    for (before, busy, after) in [
        ("let busy = loading", "busy", ""),
        ("let busy = loading let still = busy || !hasMore", "still", ""),
        ("for busy in [loading] key 1 {", "busy", "}"),
        ("for tab in [[id: 1, busy: loading]] key tab.id {", "tab.busy", "}"),
    ] {
        let source = around(before, busy, after);
        assert_eq!(asks_of(&source, &["atOnce 6", "other", "atOnce 7", "nothing"]), [1, 2, 2, 3, 3], "{before}");
    }
}

#[test]
fn load_more_doesnt_notice_an_answer_at_once_in_a_list() {
    let states = "state last = [1]\non lists(n) { last = [2] rows = n last = [1] }";
    assert_eq!(asks("", "threshold: 100, loading: tabs[0].busy", &["newTabs 6", "newTabs 7"]), [1; 3]);
    assert_eq!(asks(states, "threshold: 100, loading: count(last) > 1", &["lists 6"]), [1; 2]);
}

#[test]
fn load_more_notices_only_the_states_that_it_reads() {
    let many: Vec<String> = (0..200).map(|i| format!("state s{i} = 0\non set{i}() {{ s{i} = s{i} + 1 }}")).collect();
    let steps: Vec<String> = (0..200).map(|i| format!("set{i}")).collect();
    let steps: Vec<&str> = steps.iter().map(String::as_str).chain(["atOnce 6"]).collect();
    let counts = asks(&many.join("\n"), "threshold: 100, loading: loading", &steps);
    assert_eq!(counts[..201], [1; 201]);
    assert_eq!(counts[201], 2);
}

#[test]
fn load_more_without_loading_or_with_a_token_asks_as_before() {
    assert_eq!(asks("", "threshold: 100, hasMore: hasMore", &["more off", "grow 4", "more on", "atOnce 6"]), [1; 5]);
    let more = "threshold: 100, loading: loading, token: unread";
    assert_eq!(asks("", more, &["atOnce 6", "other"]), [1, 1, 2]);
}

fn first_loads(views: &str) -> Vec<(String, f64)> {
    let source = format!(
        "title \"Loads\"\nstate asked = []\non loadMore(id) {{ asked = asked + [id] }}\n{}",
        views.replace("ROWS", "for i in range(40) key i { Text(\"\\(i)\").frame(height: 50) }")
    );
    let (mut view, _, _) = old_view(&source);
    let asked = view.slot("asked").unwrap();
    view.update(START);
    let id = scroll_id(&view);
    let max = scroll_extent(&view).max;
    let mut found: Vec<(String, f64)> = Vec::new();
    let mut at = 0.0;
    while at <= max {
        view.scrolled(id, at, at);
        view.update(START + at);
        let Value::List(names) = view.slots()[asked].clone() else { panic!() };
        for name in names.iter().skip(found.len()) {
            found.push((name.text(), at));
        }
        at += 50.0;
    }
    found
}

#[test]
fn load_more_measures_to_the_end_of_the_view_that_it_is_on() {
    let loads = |views: &str| {
        let found = first_loads(views);
        found.iter().map(|(id, at)| format!("{id} {at}")).collect::<Vec<_>>().join(", ")
    };
    let below = "Rect().frame(height: 2000)";
    let on = |view: &str, id: &str| format!("{view} {{ ROWS }}.loadMore(id: \"{id}\", threshold: 100)");
    for list in ["List", "VStack(spacing: 0)"] {
        let (a, b) = (on(list, "a"), on(list, "b"));
        assert_eq!(loads(&format!("ScrollView {{ VStack(spacing: 0) {{ {a} }} }}")), "a 1300");
        assert_eq!(loads(&format!("ScrollView {{ VStack(spacing: 0) {{ {a} {below} }} }}")), "a 1300");
        assert_eq!(loads(&format!("ScrollView {{ VStack(spacing: 0) {{ {below} {a} }} }}")), "a 3300");
        assert_eq!(loads(&format!("ScrollView {{ VStack(spacing: 0) {{ {a} {b} }} }}")), "a 1300, b 3300");
    }
    let whole = format!("VStack(spacing: 0) {{ List {{ ROWS }} {below} }}");
    assert_eq!(loads(&format!("ScrollView {{ {whole} }}.loadMore(id: \"all\", threshold: 100)")), "all 3300");
    let few = "VStack(spacing: 0) { Text(\"One\").frame(height: 50) }.loadMore(id: \"few\", threshold: 100)";
    assert_eq!(loads(&format!("ScrollView {{ VStack(spacing: 0) {{ {few} {below} }} }}")), "few 0");
}

#[test]
fn a_list_above_what_is_visible_loads_nothing_until_it_is_back() {
    let source = r#"title "Two lists"
state first = 40
state asked = 0
state asked2 = 0
on loadMore(id) { if id == "a" { asked = asked + 1 first = first + 30 } else { asked2 = asked2 + 1 } }
ScrollView {
    VStack(spacing: 0) {
        List { for i in range(first) key i { Text("\(i)").frame(height: 50) } }.loadMore(id: "a", threshold: 100, token: first)
        List { for i in range(100) key i { Text("\(i)").frame(height: 50) } }.loadMore(id: "b", threshold: 100)
    }
}
"#;
    let loads = |at: f64| {
        let (mut view, _, _) = old_view(source);
        view.update(START);
        let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
        let mut now = START;
        let mut scroll = |view: &mut View, at: f64| {
            for _ in 0..30 {
                now += 1.0;
                view.scrolled(id, at, at);
                view.update(now);
            }
        };
        scroll(&mut view, at);
        let there = view.slots()[asked].clone();
        scroll(&mut view, 1500.0);
        (there, view.slots()[asked].clone())
    };
    let (none, one) = (Value::Int(0), Value::Int(1));
    for at in [2000.0, 2050.0, 2700.0, 6350.0] {
        assert_eq!(loads(at), (none.clone(), one.clone()), "at {at}");
    }
    for at in [1500.0, 1950.0] {
        assert_eq!(loads(at).0, one, "at {at}");
    }
}

#[test]
fn an_empty_list_asks_for_its_first_rows() {
    let asks = |views: &str| {
        let views = views.replace("ROWS", "for i in range(rows) key i { Text(\"\\(i)\").frame(height: 50) }");
        let views = views.replace("MORE", "loadMore(threshold: 600, token: rows)");
        let head = "title \"Empty\"\nstate rows = 0\nstate asked = 0\non fill(n) { rows = n }";
        let source = format!("{head}\non loadMore(id) {{ asked = asked + 1 }}\n{views}");
        let (mut view, _, _) = old_view(&source);
        let asked = view.slot("asked").unwrap();
        let mut now = START;
        [0, 5, 0].map(|rows| {
            view.send("fill", &[Value::Int(rows)]);
            for _ in 0..4 {
                now += 1.0;
                view.update(now);
            }
            view.slots()[asked].clone()
        })
    };
    let below = "Rect().frame(height: 2000)";
    for list in ["List { ROWS }.MORE", "VStack(spacing: 0) { ROWS }.MORE", "List { ROWS }.padding(8).MORE"] {
        let pages = [
            format!("ScrollView {{ {list} }}"),
            format!("ScrollView {{ VStack(spacing: 0) {{ {list} {below} }} }}"),
            format!("ScrollView {{ VStack(spacing: 0) {{ Text(\"Title\") {list} }} }}"),
            format!("ScrollView {{ {list} }}.contentInsets(top: 48)"),
            format!("ScrollView(anchor: .bottom) {{ {list} }}"),
        ];
        for page in pages {
            assert_eq!(asks(&page), [1, 2, 3].map(Value::Int), "{page}");
        }
        assert_eq!(asks(&format!("ScrollView(.horizontal) {{ {list} }}")), [0, 0, 0].map(Value::Int));
    }
}

#[test]
fn a_list_that_ends_at_the_top_edge_asks_no_more() {
    for past in [0.0, 0.1, 0.25, 0.4, 0.5] {
        let source = r#"title "Edge"
state rows = 40
state asked = 0
on loadMore(id) { asked = asked + 1 rows = rows + 30 }
ScrollView {
    VStack(spacing: 0) {
        List { for i in range(rows) key i { Text("\(i)").frame(height: 50) } }.loadMore(threshold: 100, token: rows)
        List { for i in range(100) key i { Text("\(i)").frame(height: 50) } }
    }
}
"#;
        let (mut view, _, _) = old_view(source);
        view.update(START);
        let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
        view.scrolled(id, 2000.0 - past, 2000.0 - past);
        for step in 1..30 {
            view.update(START + f64::from(step));
        }
        assert_eq!(view.slots()[asked], Value::Int(0), "{past} below the edge");
    }
}

#[test]
fn a_list_that_loads_while_it_is_above_asks_again() {
    let source = r#"title "Late"
state rows = 40
state loading = false
state asked = 0
on busy(b) { loading = b }
on land() { rows = rows + 30 loading = false }
on loadMore(id) { asked = asked + 1 }
ScrollView {
    VStack(spacing: 0) {
        List { for i in range(rows) key i { Text("\(i)").frame(height: 50) } }.loadMore(threshold: 100, loading: loading)
        List { for i in range(100) key i { Text("\(i)").frame(height: 50) } }
    }
}
"#;
    let (mut view, _, _) = old_view(source);
    view.update(START);
    let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
    let mut now = START;
    let scroll = view.drawing().unwrap().entries().iter().find(|e| e.id == id).unwrap().item;
    let mut to = |view: &mut View, offset: f64| {
        now += 1.0;
        let layout = view.layout().unwrap();
        let at = offset - (layout.offset(scroll).unwrap() - layout.position(scroll).unwrap());
        view.scrolled(id, at, at);
        view.update(now);
    };
    to(&mut view, 1400.0);
    assert_eq!(view.slots()[asked], Value::Int(1));
    to(&mut view, 3000.0);
    view.send("busy", &[Value::Bool(true)]);
    to(&mut view, 3000.0);
    view.send("land", &[]);
    to(&mut view, 4500.0);
    assert_eq!(view.slots()[asked], Value::Int(1));
    to(&mut view, 2900.0);
    assert_eq!(view.slots()[asked], Value::Int(2));
}

#[test]
fn an_empty_list_that_fills_above_others_stops_at_the_edge() {
    let source = r#"title "Fills"
state rows = 0
state asked = 0
on loadMore(id) { asked = asked + 1 rows = rows + 20 }
ScrollView {
    VStack(spacing: 0) {
        List { for i in range(rows) key i { Text("\(i)").frame(height: 50) } }.loadMore(threshold: 100, token: rows)
        List { for i in range(100) key i { Text("\(i)").frame(height: 50) } }
    }
}
"#;
    let (mut view, _, _) = old_view(source);
    let asked = view.slot("asked").unwrap();
    for step in 0..30 {
        view.update(START + f64::from(step));
    }
    assert_eq!(view.slots()[asked], Value::Int(1));
}

#[test]
fn many_rows_of_one_name_each_ask_once() {
    let source = r#"title "Many"
state asked = 0
state name = "row"
state from = 0
on loadMore(id) { asked = asked + 1 }
on call(n) { name = n }
on start(n) { from = n }
ScrollView {
    VStack(spacing: 0) {
        for i in range(from, from + 100) key i { Text("\(i)").frame(height: 50).loadMore(id: name, token: 1) }
    }
}
"#;
    let (mut view, _, _) = old_view(source);
    view.update(START);
    let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
    let mut now = START;
    let mut through = |view: &mut View| {
        for step in (0..100).chain((0..100).rev()) {
            now += 1.0;
            let at = f64::from(step) * 40.0;
            view.scrolled(id, at, at);
            view.update(now);
        }
        view.slots()[asked].clone()
    };
    assert_eq!(through(&mut view), Value::Int(100));
    view.send("call", &[Value::string("other")]);
    assert_eq!(through(&mut view), Value::Int(200));
    view.send("call", &[Value::string("row")]);
    assert_eq!(through(&mut view), Value::Int(200));
    view.send("start", &[Value::Int(100)]);
    assert_eq!(through(&mut view), Value::Int(300));
    view.send("start", &[Value::Int(0)]);
    assert_eq!(through(&mut view), Value::Int(400));
}

fn asked_through(source: &str, there_and_back: bool) -> Value {
    let (mut view, _, _) = old_view(source);
    view.update(START);
    let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
    let back = (0..500).rev().filter(|_| there_and_back);
    for (n, step) in (0..500).chain(back).enumerate() {
        let at = f64::from(step) * 100.0;
        view.scrolled(id, at, at);
        view.update(START + n as f64);
    }
    view.slots()[asked].clone()
}

#[test]
fn each_row_of_a_list_asks_as_it_comes_into_view() {
    let page = |key: &str, id: &str| {
        format!(
            "title \"Rows\"\nstate asked = 0\non loadMore(id) {{ asked = asked + 1 }}\nScrollView {{ List {{ \
             for i in range(1000) key {key} {{ Text(\"\\(i)\").frame(height: 50).loadMore({id}threshold: 100) }} }} }}\n"
        )
    };
    for key in ["i", "i - i % 2", "\"row \\(i)\""] {
        assert_eq!(asked_through(&page(key, ""), false), Value::Int(1000), "key {key}");
    }
    assert_eq!(asked_through(&page("i", "id: \"row \\(i)\", "), true), Value::Int(1000));
}

#[test]
fn a_last_row_that_loads_more_does_so_for_each_page_and_again_after_a_refresh() {
    let text = "Text(\"\\(i)\").frame(height: 50)";
    let last = "i == count(rows) - 1";
    let mut found = Vec::new();
    for token in ["", ", token: count(rows)", ", loading: loading"] {
        let more = format!("loadMore(threshold: 100{token}");
        let rows = [
            format!("if {last} {{ {text}.{more}) }} else {{ {text} }}"),
            format!("{text}.{more}, enabled: {last})"),
            format!("{text}.{more}, hasMore: {last})"),
        ];
        for (row, list) in rows.iter().flat_map(|row| [(row, "List"), (row, "VStack(spacing: 0)")]) {
            let source = format!(
                "title \"Rows\"\nstate rows = range(40)\nstate loading = false\nstate asked = 0\n\
                 on refresh() {{ rows = range(40) }}\n\
                 on loadMore(id) {{ asked = asked + 1 rows = range(count(rows) + 40) }}\n\
                 ScrollView {{ {list} {{ for i in rows key i {{ {row} }} }} }}\n"
            );
            let (mut view, _, _) = old_view(&source);
            view.update(START);
            let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
            let mut now = START;
            for _ in 0..3 {
                view.send("refresh", &[]);
                for at in [0.0, 1400.0, 3400.0, 5400.0] {
                    for _ in 0..4 {
                        now += 1.0;
                        view.scrolled(id, at, at);
                        view.update(now);
                    }
                }
            }
            if view.slots()[asked] != Value::Int(9) {
                found.push(format!("{list} {row}: {:?}", view.slots()[asked]));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_last_row_asks_again_after_a_refresh_to_fewer_rows() {
    for list in ["List", "VStack(spacing: 0)"] {
        let source = format!(
            "title \"Fewer\"\nstate rows = 20\nstate asked = 0\n\
             on fill(n) {{ rows = n }}\n\
             on loadMore(id) {{ asked = asked + 1 }}\n\
             ScrollView {{ {list} {{ for i in range(rows) key i {{ \
             if i == rows - 1 {{ Text(\"\\(i)\").frame(height: 50).loadMore(threshold: 100) }} \
             else {{ Text(\"\\(i)\").frame(height: 50) }} }} }} }}\n"
        );
        let (mut view, _, _) = old_view(&source);
        view.update(START);
        let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
        let mut now = START;
        for (n, (rows, end)) in [(20, 400.0), (40, 1400.0), (20, 400.0)].into_iter().enumerate() {
            view.send("fill", &[Value::Int(rows)]);
            for at in [0.0, end, end] {
                now += 1.0;
                view.scrolled(id, at, at);
                view.update(now);
            }
            assert_eq!(view.slots()[asked], Value::Int(n as i64 + 1), "{list}, {rows} rows");
        }
    }
}

#[test]
fn two_lists_of_one_name_each_ask_once() {
    let source = r#"title "Two lists"
state asked = 0
state hasFirst = true
on loadMore(id) { asked = asked + 1 }
on turn() { hasFirst = !hasFirst }
ScrollView {
    VStack(spacing: 0) {
        if hasFirst { List { for i in range(40) key i { Text("\(i)").frame(height: 50) } }.loadMore(token: "a") }
        List { for i in range(40) key i { Text("\(i)").frame(height: 50) } }.loadMore(token: "b")
    }
}
"#;
    let (mut view, _, _) = old_view(source);
    view.update(START);
    let (asked, id) = (view.slot("asked").unwrap(), scroll_id(&view));
    for step in 0..40 {
        let at = 1400.0 + f64::from(step) * 20.0;
        view.scrolled(id, at, at);
        view.update(START + f64::from(step));
    }
    assert_eq!(view.slots()[asked], Value::Int(2));
    for step in 0..4 {
        view.send("turn", &[]);
        view.update(START + 100.0 + f64::from(step));
    }
    assert_eq!(view.slots()[asked], Value::Int(2));
}

#[test]
fn load_more_leaves_out_what_covers_the_ends_of_the_scroll() {
    let rows = "List { ROWS }.loadMore(id: \"a\", threshold: 100) Rect().frame(height: 2000)";
    let page = |insets: &str| first_loads(&format!("ScrollView {{ VStack(spacing: 0) {{ {rows} }} }}{insets}"));
    assert_eq!(page(".contentInsets(top: 50, bottom: 100)"), [("a".to_string(), 1350.0)]);
    let whole = "ScrollView { List { ROWS } }.contentInsets(top: 50, bottom: 100)";
    assert_eq!(first_loads(&format!("{whole}.loadMore(id: \"a\", threshold: 100)")), [("a".to_string(), 1350.0)]);
}

const OFFSETS: &str = r#"component Page(rows: [int] = range(200)) {
    public func offset(id: string, o: number) { scroll.to(id, offset: o, animated: false) }

    ScrollView {
        VStack(alignment: .center) {
            Rectangle().frame(height: 100)
            List {
                for i in range(rows.count()) {
                    VStack(alignment: .center) {
                        Text("\(i)").frame(height: 20).id("row \(i)")
                        ScrollView(.horizontal) { Rectangle().frame(width: 900, height: 30) }
                            .frame(height: 30)
                            .id("strip \(i)")
                    }
                }
            }.id("rows")
        }
    }.contentInsets(top: 20).id("page")
}"#;

#[test]
fn an_offset_counts_from_the_start_of_what_it_names() {
    let (mut view, _, _) = long_view_with(OFFSETS);
    view.update(START);
    let mut to = |id: &str, offset: f64| {
        view.send("offset", &[Value::string(id), Value::Double(offset)]);
        view.update(START);
        std::iter::from_fn(|| view.next_event())
            .filter_map(|event| match event {
                Event::Scroll { to, .. } => Some(to),
                _ => None,
            })
            .last()
    };
    assert_eq!(to("page", 300.0), Some(300.0));
    assert_eq!(to("rows", 0.0), Some(100.0));
    assert_eq!(to("rows", 300.0), Some(400.0));
    assert_eq!(to("rows", -50.0), Some(50.0));
    assert_eq!(to("rows", -500.0), Some(0.0));
    assert_eq!(to("row 2", 10.0), Some(210.0));
    assert_eq!(to("row 150", 10.0), Some(7610.0));
    assert_eq!(to("rows", 1e9), Some(9520.0));
    assert_eq!(to("strip 199", 150.0), Some(150.0));
    assert_eq!(to("strip 20", 150.0), None);
    assert_eq!(to("nothing", 10.0), None);
}

#[test]
fn a_view_in_a_row_that_is_not_built_is_aimed_at_once_it_is() {
    let source = r#"component Page {
    public func offset(id: string, o: number, animated: bool) { scroll.to(id, offset: o, animated: animated) }
    public func edge(id: string, edge: ScrollPlace, animated: bool) { scroll.to(id, edge, animated: animated) }
    public func twice(id: string, edge: ScrollPlace, animated: bool) {
        scroll.to(id, edge, animated: animated)
        scroll.to("page", offset: 4900, animated: animated)
    }

    ScrollView {
        List {
            for i in range(200) {
                VStack {
                    Rectangle().frame(height: 10)
                    Text("\(i)").frame(height: 40).id("text \(i)")
                }.id("row \(i)")
            }
        }
    }.id("page")
}"#;
    for animated in [false, true] {
        let to = |name: &str, id: &str, how: Value| {
            let (mut view, _, _) = long_view_with(source);
            view.update(START);
            view.send(name, &[Value::string(id), how, Value::Bool(animated)]);
            view.update(START);
            let ends = std::iter::from_fn(|| view.next_event()).filter_map(|event| match event {
                Event::Scroll { to, .. } => Some(to),
                _ => None,
            });
            ends.collect::<Vec<_>>()
        };
        for row in [2.0, 100.0] {
            let (id, whole) = (format!("text {row}"), format!("row {row}"));
            assert_eq!(to("offset", &id, Value::Double(5.0)), [row * 50.0 + 15.0], "animated {animated}");
            assert_eq!(to("offset", &id, Value::Double(4000.0)), [row * 50.0 + 4010.0], "animated {animated}");
            assert_eq!(to("offset", &whole, Value::Double(5.0)), [row * 50.0 + 5.0], "animated {animated}");
            assert_eq!(to("edge", &id, Value::string("start")), [row * 50.0 + 10.0], "animated {animated}");
            assert_eq!(to("edge", &whole, Value::string("start")), [row * 50.0], "animated {animated}");
        }
        assert_eq!(to("edge", "text 100", Value::string("end")), [4450.0], "animated {animated}");
        assert_eq!(to("twice", "text 100", Value::string("start")), [4900.0], "animated {animated}");
        assert_eq!(to("edge", "text 100", Value::string("center")), [4730.0], "animated {animated}");
    }
}

#[test]
fn an_offset_in_a_row_that_is_not_built_counts_once() {
    let source = r#"component Page {
    public func offset(id: string, o: number, animated: bool) {
        scroll.to(id, offset: o, animated: animated)
    }

    ScrollView {
        List {
            for i in range(400) {
                VStack(alignment: .center) {
                    Rectangle().frame(width: 50, height: 10).id("head \(i)")
                    ScrollView(.horizontal) {
                        HStack {
                            Rectangle().frame(width: 700, height: 40)
                            Rectangle().frame(width: 900, height: 40).id("second \(i)")
                        }
                    }.frame(height: 40)
                }
            }
        }
    }
}"#;
    for animated in [false, true] {
        let ends = |id: &str, offset: f64| {
            let (mut view, _, _) = long_view_with(source);
            view.update(START);
            let list = scroll_id(&view);
            view.send("offset", &[Value::string(id), Value::Double(offset), Value::Bool(animated)]);
            view.update(START);
            let (mut down, mut across) = (0.0, 0.0);
            while let Some(event) = view.next_event() {
                match event {
                    Event::Scroll { id, to, .. } if id == list => down = to,
                    Event::Scroll { to, .. } => across = to,
                    _ => {}
                }
            }
            (down, across)
        };
        for (offset, across) in [(0.0, 700.0), (100.0, 800.0), (400.0, 1100.0), (-300.0, 400.0), (5000.0, 1200.0)] {
            assert_eq!(ends("second 200", offset), (10000.0, across), "{offset}, animated {animated}");
            assert_eq!(ends("second 2", offset), (0.0, across), "{offset}, animated {animated}");
        }
        for offset in [0.0, 400.0, 5000.0, -5000.0] {
            assert_eq!(ends("head 200", offset), (10000.0 + offset, 0.0), "{offset}, animated {animated}");
        }
    }
}

#[test]
fn an_offset_from_a_row_that_is_not_built_may_end_among_built_rows() {
    let source = r#"component Page {
    public func offset(id: string, o: number, animated: bool) {
        scroll.to(id, offset: o, animated: animated)
    }

    ScrollView {
        List {
            for i in range(400) {
                VStack(alignment: .center) {
                    Rectangle().frame(width: 50, height: 10)
                    ScrollView(.horizontal) {
                        HStack {
                            Rectangle().frame(width: 700, height: 30)
                            Rectangle().frame(width: 900, height: 30).id("second \(i)")
                        }
                    }.frame(height: 30)
                    Rectangle().frame(width: 50, height: 10).id("v \(i)")
                }
            }
        }
    }
}"#;
    for animated in [false, true] {
        for (from, offset, row, across) in [(4000.0, 1000.0, 3000.0, 1200.0), (0.0, -3000.0, 3000.0, 0.0)] {
            let ends = |id: &str| {
                let (mut view, _, _) = long_view_with(source);
                view.update(START);
                let list = scroll_id(&view);
                view.scrolled(list, from, from);
                view.update(START + 1.0);
                while view.next_event().is_some() {}
                view.send("offset", &[Value::string(id), Value::Double(offset), Value::Bool(animated)]);
                view.update(START + 2.0);
                let (mut down, mut across) = (from, 0.0);
                while let Some(event) = view.next_event() {
                    match event {
                        Event::Scroll { id, to, .. } if id == list => down = to,
                        Event::Scroll { to, .. } => across = to,
                        _ => {}
                    }
                }
                (down, across)
            };
            assert_eq!(ends("second 60"), (row, across), "{offset}, animated {animated}");
            assert_eq!(ends("v 60"), (row + offset + 40.0, 0.0), "{offset}, animated {animated}");
        }
    }
}

fn keyed(rows: &str) -> String {
    format!(
        r#"type Chat {{ id: int, n: int }}

component Page {{
    state chats: [Chat] = []
    state others: [Chat] = []
    state first = false
    public func search(id: string, key: number, edge: ScrollPlace) {{ scroll.to(id, row: key, edge, animated: false) }}
    public func add(more: [Chat], key: int) {{
        chats = more + chats
        scroll.to("list", row: key, .start, animated: false)
    }}
    public func often(key: int) {{
        for i in range(10) {{ scroll.to("list", row: key, .start, animated: false) }}
    }}
    public func third(animated: bool) {{ scroll.to("list", row: 1000500, animated: animated) }}
    public func none() {{ scroll.to("list", row: 1000500) }}

    ScrollView {{ {rows} }}.id("page")
}}"#
    )
}

const KEYED: &str = r#"List {
    for c in chats key c.id { Text("row \(c.n)").frame(height: 30 + c.n % 3 * 20) }
}.id("list")"#;

fn found(view: &mut View, id: &str, key: Value, edge: &str) -> Option<f64> {
    view.send("search", &[Value::string(id), key, Value::string(edge)]);
    view.update(START + 1.0);
    let mut to = None;
    while let Some(event) = view.next_event() {
        if let Event::Scroll { to: at, .. } = event {
            to = Some(at);
        }
    }
    to
}

fn key_of(list: u64, n: i64) -> Value {
    Value::Int(list as i64 * 1_000_000 + n)
}

#[test]
fn a_row_of_a_list_in_state_is_found_by_its_key() {
    for id in ["list", "page"] {
        let (mut view, _, _) = long_view_with(&keyed(KEYED));
        let chats = view.slot("chats").unwrap();
        view.set(chats, rows_of(0..1000));
        view.update(START);
        assert_eq!(found(&mut view, id, key_of(1, 5), "nearest"), None, "it shows already");
        assert_eq!(found(&mut view, id, Value::Int(700), "start"), None, "a place in the list is no key");
        assert_eq!(found(&mut view, id, Value::string("none"), "start"), None);
        assert_eq!(found(&mut view, "none", key_of(1, 700), "start"), None);
        let to = found(&mut view, id, key_of(1, 700), "start").unwrap();
        let item = text_item(&view, "row 700").expect("row 700 is built");
        assert_eq!(view.layout().unwrap().exact_frame(item).y + scroll_extent(&view).min, to);
        let to = found(&mut view, id, key_of(1, 0), "start");
        assert_eq!(to, Some(scroll_extent(&view).min));
    }
}

#[test]
fn a_row_that_the_same_handler_adds_is_found_by_its_key() {
    let (mut view, _, _) = long_view_with(&keyed(KEYED));
    let chats = view.slot("chats").unwrap();
    view.set(chats, rows_of(0..1000));
    view.update(START);
    view.send("add", &[rows_of(2000..2300), key_of(1, 2200)]);
    view.update(START + 1.0);
    let item = text_item(&view, "row 2200").expect("the new row is built");
    let y = view.layout().unwrap().exact_frame(item).y + scroll_extent(&view).min;
    let to = std::iter::from_fn(|| view.next_event()).filter_map(|event| match event {
        Event::Scroll { to, .. } => Some(to),
        _ => None,
    });
    assert_eq!(to.last(), Some(y));
}

#[test]
fn a_row_that_the_app_holds_is_found_by_its_key() {
    let (mut view, reads, data) = long_view_with(&keyed(&KEYED.replace("c.n % 3 * 20", "20")));
    data.borrow_mut().insert(9, (0..1000).rev().collect());
    view.set(view.slot("chats").unwrap(), long(9, 1000));
    view.update(START);
    reads.borrow_mut().clear();
    assert_eq!(found(&mut view, "list", key_of(9, 997), "start"), Some(100.0));
    assert!(reads.borrow().is_empty(), "a built row: {:?}", reads.borrow());
    assert_eq!(found(&mut view, "list", key_of(9, 399), "start"), Some(30000.0));
    assert_eq!(reads.borrow()[..3], [(9, 0, 256), (9, 256, 256), (9, 512, 256)]);
    assert_eq!(found(&mut view, "list", key_of(9, 5000), "start"), None);
}

#[test]
fn a_whole_number_finds_a_key_with_a_fraction_part() {
    for (rows, held) in
        [(KEYED.to_string(), false), (KEYED.to_string(), true), (KEYED.replace("List", "VStack"), false)]
    {
        for (written, key) in [("c.n * 1.0", Value::Int(500)), ("c.n", Value::Double(500.0))] {
            let rows = rows.replace("key c.id", &format!("key {written}")).replace("c.n % 3 * 20", "20");
            let (mut view, _, _) = long_view_with(&keyed(&rows));
            view.set(view.slot("chats").unwrap(), if held { long(9, 1000) } else { rows_of(0..1000) });
            view.update(START);
            assert_eq!(found(&mut view, "list", key, "start"), Some(25000.0), "{written}, held: {held}");
            assert_eq!(found(&mut view, "list", Value::Double(500.5), "start"), None);
        }
    }
}

#[test]
fn a_row_outside_a_list_is_found_by_its_key() {
    let inner = r#"for c in chats key c.id {
        VStack { for i in range(1000100, 1000103) { Text("part \(i)").frame(height: 20) } }
    }"#;
    for around in ["VStack", "List", "List(columns: 1)"] {
        let (mut view, _, _) = long_view_with(&keyed(&format!("{around} {{ {inner} }}.id(\"list\")")));
        let chats = view.slot("chats").unwrap();
        view.set(chats, rows_of(0..200));
        view.update(START);
        for id in ["list", "page"] {
            let to = found(&mut view, id, key_of(1, 100), "start");
            assert_eq!(to, Some(6000.0), "{around}: the row, not what stands in an earlier one");
            assert_eq!(found(&mut view, id, key_of(1, 100), "end"), Some(5460.0), "{around}");
        }
    }
}

#[test]
fn a_row_of_a_strip_is_found_by_its_key() {
    for strip in ["HStack", "List(.horizontal)"] {
        let source = format!(
            r#"component Page {{
    state names = range(60).map(i => "n\(i)")
    public func search(id: string, key: string, edge: ScrollPlace) {{ scroll.to(id, row: key, edge, animated: false) }}

    ScrollView(.horizontal) {{
        {strip} {{ for name in names {{ Text(name).frame(width: 100, height: 40) }} }}
    }}.id("strip")
}}"#
        );
        let (mut view, _, _) = long_view_with(&source);
        view.update(START);
        assert_eq!(found(&mut view, "strip", Value::string("n30"), "center"), Some(2850.0), "{strip}");
        assert_eq!(found(&mut view, "strip", Value::string("n30"), "nearest"), None, "{strip}");
        assert_eq!(found(&mut view, "strip", Value::string("n2"), "nearest"), Some(200.0), "{strip}");
    }
}

#[test]
fn a_row_outside_a_list_is_aimed_at_by_all_that_it_shows() {
    let rows = [
        "if c.n % 2 == 0 { Text(\"even\").frame(height: 50) } else { Text(\"odd\").frame(height: 50) }",
        "if c.n < 0 { Text(\"never\") } Text(\"row\").frame(height: 50)",
        "Group { Text(\"row\").frame(height: 50) }",
        "Row(n: c.n)",
        "Text(\"a\").frame(height: 20) Text(\"b\").frame(height: 30)",
        "Text(\"gone\").hidden(true) Text(\"row\").frame(height: 50)",
        "ScrollView { Text(\"tall\").frame(height: 500) }.frame(height: 50)",
        "for i in range(1000300, 1000302) { Text(\"part\").frame(height: 25) }",
    ];
    for row in rows {
        let page = keyed(&format!(
            r#"VStack {{
                Text("head").frame(height: 1000)
                VStack {{ for c in chats key c.id {{ {row} }} }}.id("list")
            }}"#
        ));
        let page = format!(
            "{page}\n\ncomponent Row(n: int) {{\n    let x = n + 1\n    Text(\"row \\(x)\").frame(height: 50)\n}}"
        );
        let (mut view, _, _) = long_view_with(&page);
        view.set(view.slot("chats").unwrap(), rows_of(0..300));
        view.update(START);
        for id in ["list", "page"] {
            assert_eq!(found(&mut view, id, key_of(1, 200), "start"), Some(11000.0), "{row}");
            assert_eq!(found(&mut view, id, key_of(1, 200), "end"), Some(10450.0), "{row}");
        }
    }
}

#[test]
fn a_row_that_shows_nothing_is_passed_for_the_next_with_its_key() {
    let (mut view, _, _) = long_view_with(&keyed(
        r#"VStack {
            for c in chats key c.id { if c.n != 200 { Text("a").frame(height: 50) } }
            for c in chats key c.id { Text("b").frame(height: 50) }
        }.id("list")"#,
    ));
    view.set(view.slot("chats").unwrap(), rows_of(0..300));
    view.update(START);
    assert_eq!(found(&mut view, "list", key_of(1, 200), "start"), Some(299.0 * 50.0 + 200.0 * 50.0));
}

#[test]
fn every_list_below_the_view_is_searched_for_a_key() {
    let list = r#"List { for c in chats key c.id { Text("x").frame(height: 50) } }"#;
    for (inside, top) in [
        (format!("VStack {{ Text(\"head\").frame(height: 50) {list} }}.id(\"list\")"), 10050.0),
        (
            format!(
                "VStack {{ VStack(spacing: 8) {{ Text(\"head\").frame(height: 50) VStack {{ {list} }} }} }}.id(\"list\")"
            ),
            10058.0,
        ),
        (format!("VStack {{ ScrollView {{ {list} }}.frame(height: 300) }}.id(\"list\")"), 10000.0),
    ] {
        for held in [false, true] {
            for id in ["list", "page"] {
                let (mut view, _, _) = long_view_with(&keyed(&inside));
                view.set(view.slot("chats").unwrap(), if held { long(1, 300) } else { rows_of(0..300) });
                view.update(START);
                assert_eq!(found(&mut view, id, key_of(1, 200), "start"), Some(top), "{inside}, held: {held}");
            }
        }
    }
}

#[test]
fn the_first_of_two_lists_with_a_key_is_the_first_in_the_page() {
    let page = keyed(
        r#"VStack {
            if first { List { for c in chats key c.id { Text("a").frame(height: 50) } } }
            List { for c in chats key c.id { Text("b").frame(height: 40) } }
        }.id("list")"#,
    );
    let (mut view, _, _) = long_view_with(&page);
    let first = view.slot("first").unwrap();
    view.set(view.slot("chats").unwrap(), rows_of(0..100));
    view.update(START);
    assert_eq!(found(&mut view, "list", key_of(1, 50), "start"), Some(2000.0));
    for _ in 0..2 {
        view.set(first, Value::Bool(true));
        view.update(START + 1.0);
        found(&mut view, "list", key_of(1, 0), "start");
        let to = found(&mut view, "list", key_of(1, 50), "start").unwrap();
        assert_eq!(to - scroll_extent(&view).min, 2500.0);
        view.set(first, Value::Bool(false));
        view.update(START + 1.0);
    }
}

#[test]
fn a_key_is_looked_for_once_in_an_update() {
    let (mut view, reads, _) = long_view_with(&even_rows());
    view.set(view.slot("chats").unwrap(), long(9, 1000));
    view.update(START);
    reads.borrow_mut().clear();
    view.send("often", &[key_of(9, 5000)]);
    view.update(START + 1.0);
    assert_eq!(reads.borrow().iter().map(|r| r.2).sum::<u64>(), 1000);
}

fn even_rows() -> String {
    keyed(&KEYED.replace("c.n % 3 * 20", "20"))
}

fn held(len: u64, finds: impl FnMut(&Data, u64, &Value) -> RowPlace + 'static) -> (View, Reads) {
    let (mut view, reads, _) = long_view_that_finds(&even_rows(), finds);
    view.set(view.slot("chats").unwrap(), long(9, len));
    view.update(START);
    reads.borrow_mut().clear();
    (view, reads)
}

#[test]
fn an_app_that_says_where_a_row_is_has_only_that_row_read() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&asked);
    let (mut view, reads) = held(1_000_000, move |_, list, key| {
        log.borrow_mut().push((list, key.clone()));
        RowPlace::At(900_000)
    });
    assert_eq!(found(&mut view, "list", key_of(9, 3), "start"), Some(150.0));
    assert!(asked.borrow().is_empty() && reads.borrow().is_empty(), "a row that is built needs no answer");
    assert_eq!(found(&mut view, "list", key_of(9, 900_000), "start"), Some(45_000_000.0));
    assert_eq!(*asked.borrow(), [(9, key_of(9, 900_000))]);
    assert_eq!(reads.borrow()[0], (9, 900_000, 1));
    assert!(reads.borrow()[1..].iter().all(|r| r.1 > 899_900), "{:?}", reads.borrow());
}

#[test]
fn an_app_that_says_no_row_has_the_key_has_none_read() {
    let (mut view, reads) = held(1000, |_, _, _| RowPlace::Nowhere);
    assert_eq!(found(&mut view, "list", key_of(9, 500), "start"), None);
    assert!(reads.borrow().is_empty(), "{:?}", reads.borrow());
}

#[test]
fn a_wrong_answer_is_as_good_as_none() {
    for place in [RowPlace::At(499), RowPlace::At(1000), RowPlace::At(u64::MAX), RowPlace::Unknown] {
        let (mut view, reads) = held(1000, move |_, _, _| place);
        assert_eq!(found(&mut view, "list", key_of(9, 500), "start"), Some(25_000.0), "{place:?}");
        let tried = usize::from(place == RowPlace::At(499));
        assert_eq!(reads.borrow()[tried..tried + 2], [(9, 0, 256), (9, 256, 256)], "{place:?}");
        reads.borrow_mut().clear();
        assert_eq!(found(&mut view, "list", key_of(9, 5000), "start"), None, "{place:?}");
        assert_eq!(reads.borrow().iter().map(|r| r.2).sum::<u64>(), 1000 + tried as u64, "{place:?}");
    }
}

#[test]
fn at_most_ten_thousand_rows_are_read_for_a_key() {
    let (mut view, reads) = held(100_000, |_, _, _| RowPlace::Unknown);
    assert_eq!(found(&mut view, "list", key_of(9, 9_999), "start"), Some(499_950.0));
    reads.borrow_mut().clear();
    assert_eq!(found(&mut view, "list", key_of(9, 20_000), "start"), None);
    assert_eq!(reads.borrow().iter().map(|r| r.2).sum::<u64>(), 10_000);

    let two =
        keyed(&format!("VStack {{ {KEYED} {} }}", KEYED.replace("chats", "others").replace("\"list\"", "\"second\"")));
    let (mut view, reads, _) = long_view_with(&two);
    view.set(view.slot("chats").unwrap(), long(8, 6_000));
    view.set(view.slot("others").unwrap(), long(9, 6_000));
    view.update(START);
    reads.borrow_mut().clear();
    assert_eq!(found(&mut view, "page", key_of(9, 5_000), "start"), None);
    let of = |list| reads.borrow().iter().filter(|r| r.0 == list).map(|r| r.2).sum::<u64>();
    assert_eq!((of(8), of(9)), (6_000, 4_000), "for all the lists of a call");
    assert!(found(&mut view, "second", key_of(9, 5_000), "start").is_some());
}

#[test]
fn an_app_may_change_its_list_while_it_says_where_a_row_is() {
    for (rows, place, to) in [
        (1020, RowPlace::At(520), Some(26_000.0)),
        (1020, RowPlace::At(500), Some(26_000.0)),
        (1020, RowPlace::Unknown, Some(26_000.0)),
        (0, RowPlace::At(500), None),
    ] {
        let (mut view, _, data) = long_view_that_finds(&even_rows(), move |data, _, _| {
            data.borrow_mut().insert(9, (-20..rows - 20).collect());
            place
        });
        data.borrow_mut().insert(9, (0..1000).collect());
        view.set(view.slot("chats").unwrap(), long(9, 1000));
        view.update(START);
        assert_eq!(found(&mut view, "list", key_of(9, 500), "start"), to, "{rows} rows, {place:?}");
        view.rows_changed(9, &[(0, 1000, rows as u64)]).unwrap();
        view.update(START + 2.0);
        found(&mut view, "list", key_of(9, 0), "start");
        let at = found(&mut view, "list", key_of(9, 500), "start").map(|at| at - scroll_extent(&view).min);
        assert_eq!(at, to, "{rows} rows, {place:?}, once the engine knows");
    }
}

#[test]
fn an_app_is_asked_once_for_a_key_in_an_update() {
    let count = Rc::new(RefCell::new(0));
    let asked = Rc::clone(&count);
    let (mut view, reads, _) = long_view_that_finds(&even_rows(), move |_, _, _| {
        *asked.borrow_mut() += 1;
        RowPlace::At(700)
    });
    view.set(view.slot("chats").unwrap(), long(9, 1000));
    view.update(START);
    reads.borrow_mut().clear();
    view.send("often", &[key_of(9, 700)]);
    view.update(START + 1.0);
    assert_eq!(*count.borrow(), 1);
    assert_eq!(reads.borrow().iter().filter(|r| **r == (9, 700, 1)).count(), 1);
}

#[test]
fn a_true_or_false_after_the_key_says_whether_it_animates() {
    for (name, args, moves_at_once) in
        [("third", vec![Value::Bool(false)], true), ("third", vec![Value::Bool(true)], false), ("none", vec![], false)]
    {
        let (mut view, _, _) = long_view_with(&keyed(KEYED));
        view.set(view.slot("chats").unwrap(), rows_of(0..1000));
        view.update(START);
        view.send(name, &args);
        view.update(START + 1.0);
        let animated = std::iter::from_fn(|| view.next_event()).find_map(|event| match event {
            Event::Scroll { motion, .. } => Some(motion != Motion::Jump),
            _ => None,
        });
        assert_eq!(animated, Some(!moves_at_once), "{name} {args:?}");
    }
}

fn work_in_a_list_of(len: i64) -> Vec<String> {
    let (mut view, reads, data) = long_view_with(
        r#"type Row { id: int, n: int }

component Page {
    state rows: [Row] = []

    ScrollView {
        List {
            for r in rows key r.id {
                Text("row \(r.n)").frame(height: r.n % 3 == 0 ? 40 : r.n % 3 == 1 ? 60 : 90)
            }
        }
    }
}"#,
    );
    data.borrow_mut().insert(9, (0..len).collect());
    view.set(view.slot("rows").unwrap(), long(9, len as u64));
    view.update(START);
    let id = scroll_id(&view);
    let mut work = Vec::new();
    let mut note = |view: &View, what: &str| {
        let rows: Vec<String> = reads.borrow().iter().map(|r| format!("{} {}", r.1, r.2)).collect();
        work.push(format!("{what}: read {rows:?}, {} items", view.drawing().unwrap().entries().len()));
        reads.borrow_mut().clear();
    };
    note(&view, "start");
    view.scrolled(id, 3000.0, 3000.0);
    view.update(START + 1.0);
    note(&view, "scrolled");
    data.borrow_mut().get_mut(&9).unwrap().insert(0, -1);
    view.rows_changed(9, &[(0, 0, 1)]).unwrap();
    view.update(START + 2.0);
    note(&view, "a row above");
    data.borrow_mut().get_mut(&9).unwrap()[40] = 2;
    view.rows_changed(9, &[(40, 1, 1)]).unwrap();
    view.update(START + 3.0);
    note(&view, "a row taller");
    work
}

#[test]
fn a_long_list_costs_what_is_on_screen_not_its_length() {
    assert_eq!(work_in_a_list_of(100), work_in_a_list_of(1_000_000));
}

#[test]
fn a_list_removed_after_its_rows_changed_is_laid_out_without_it() {
    let (mut view, _) = long_view(
        r#"type Chat { id: int, n: int }

component Page {
    state chats: [Chat] = []
    state shown = true

    VStack(spacing: 8) {
        if shown {
            ScrollView {
                List {
                    for c in chats key c.id { Text("row \(c.n)") }
                }
            }
        }
        Text("end")
    }
}"#,
    );
    view.set(view.slot("chats").unwrap(), long(9, 3));
    view.update(START);
    view.rows_changed(9, &[(0, 0, 1)]).unwrap();
    view.set(view.slot("shown").unwrap(), Value::Bool(false));
    view.update(START + 1.0);
    assert_eq!(shown_texts(&view), ["end"]);
}

#[test]
fn an_item_resized_and_removed_with_its_parent_is_laid_out_without_it() {
    let (mut view, _) = long_view(
        r#"extern color text

component Page(shown: bool = true) {
    VStack(spacing: 8, alignment: .center) {
        if shown {
            VStack(spacing: 8, alignment: .center) {
                Text("a")
                Text("b")
                Text("c")
            }.background(.text).id("box")
        }
        Text("end")
    }.justify(.center)
}"#,
    );
    view.update(START);
    let drawing = view.drawing().unwrap();
    let id = drawing.entries().iter().find(|e| &*drawing.look(e).name == "box").unwrap().id;
    view.size_changed(id);
    view.set(view.slot("shown").unwrap(), Value::Bool(false));
    view.update(START + 1.0);
    assert_eq!(shown_texts(&view), ["end"]);
}

#[test]
fn a_list_that_needs_more_passes_asks_for_another_update() {
    let (mut view, _) = long_view(
        r"type Row { id: int }

component Page(rows: [Row] = range(4000).map(i => Row(id: i))) {
    ScrollView {
        List {
            for r in rows key r.id {
                Rectangle().frame(width: 10, height: r.id == 0 ? 1000 : 1)
            }
        }
    }
}",
    );
    view.resize(400.0, 2000.0, 1.0);
    view.update(START);
    assert!(view.needs_update());
    assert_eq!(view.next(), START);
    let mut now = START;
    for _ in 0..10 {
        if !view.needs_update() {
            break;
        }
        now += 0.01;
        view.update(now);
    }
    assert_eq!(view.next(), f64::INFINITY);
    let (drawing, layout) = (view.drawing().unwrap(), view.layout().unwrap());
    let bottom = drawing.entries().iter().map(|e| layout.frame(e.item)).map(|f| f.y + f.height).fold(0.0, f64::max);
    assert!(bottom >= 2000.0, "the rows end at {bottom}");
}

#[test]
fn key_frames_leave_out_numbers_that_are_not_finite() {
    let (mut view, _) = long_view(
        r#"component Page {
    state xs: [number] = []
    state ts: [number] = []
    state r: number = 0

    VStack {
        Rectangle().frame(width: 10, height: 10).keyframes(x: xs, times: ts, duration: 1, repeat: round(r)).id("r")
    }
}"#,
    );
    let numbers = |v: [f64; 4]| Value::list(v.into_iter().map(Value::Double).collect());
    view.set(view.slot("xs").unwrap(), numbers([0.0, f64::NAN, f64::INFINITY, 10.0]));
    view.set(view.slot("ts").unwrap(), numbers([0.0, f64::NAN, 0.5, 1.0]));
    view.set(view.slot("r").unwrap(), Value::Double(f64::NAN));
    view.update(START);
    let tracks = view.animations().tracks(named(&view, "r"));
    assert!(!tracks.is_empty());
    assert!(tracks.iter().all(|t| !t.times.is_nan() && t.duration.is_finite()));
    for k in tracks.iter().flat_map(|t| &t.keys) {
        assert!(k.at.is_finite() && k.value.iter().all(|v| v.is_finite()), "{} {:?}", k.at, k.value);
    }
}

#[test]
fn the_drawing_stops_moving_when_its_last_animated_item_goes() {
    for modifiers in
        [".animation(.ease(0.3), for: .all)", ".animation(.ease(0.3), for: .all).transition(.fade, .linear(0.3))"]
    {
        let (mut view, _) = long_view(&format!(
            r#"component Page {{
    state shown = true

    VStack {{
        if shown {{ Rectangle().frame(width: 10, height: 10){modifiers} }}
        Text("end")
    }}
}}"#
        ));
        view.update(START);
        assert!(view.drawing().unwrap().moving());
        view.set(view.slot("shown").unwrap(), Value::Bool(false));
        view.update(START + 0.1);
        view.update(START + 1.0);
        view.update(START + 2.0);
        assert_eq!(shown_texts(&view), ["end"]);
        assert!(!view.drawing().unwrap().moving(), "{modifiers}");
    }
}

#[test]
fn an_item_leaving_after_one_that_left_stays_until_its_exit_ends() {
    let (mut view, _) = long_view(
        r#"component Page {
    state a = true
    state b = true
    public func hideA() { withAnimation(.ease(0.3)) { a = false } }
    public func hideB() { withAnimation(.ease(1)) { b = false } }

    VStack(alignment: .center) {
        if a { Rectangle().frame(width: 10, height: 10).transition(.fade, .linear(0.2)).id("a") }
        if b { Rectangle().frame(width: 10, height: 10).transition(.fade, .linear(0.2)).id("b") }
        Text("end")
    }.justify(.center)
}"#,
    );
    let names = |view: &View| {
        let drawing = view.drawing().unwrap();
        drawing.entries().iter().map(|e| drawing.look(e).name.to_string()).filter(|n| !n.is_empty()).collect::<Vec<_>>()
    };
    view.update(START);
    view.send("hideA", &[]);
    view.update(START + 0.1);
    view.send("hideB", &[]);
    view.update(START + 0.2);
    assert_eq!(names(&view), ["a", "b"]);
    view.update(START + 0.5);
    assert_eq!(names(&view), ["b"]);
    view.update(START + 1.3);
    assert!(names(&view).is_empty());
}

#[test]
fn an_item_that_left_as_the_one_around_it_starts_to_is_gone() {
    let (mut view, _) = long_view(
        r#"component Page(n: int = 0) {
    state a = true
    state b = true
    public func hideA() { withAnimation(.ease(0.3)) { a = false } }
    public func hideB() { withAnimation(.ease(1)) { b = false } }

    VStack(alignment: .center) {
        if b {
            VStack(alignment: .center) {
                if a {
                    VStack(spacing: 8, alignment: .center) { Text("a") }
                        .transition(.fade, .linear(0.2))
                }
                Text("b")
            }.transition(.fade, .linear(0.2))
        }
        for i in range(n) {
            Text("new")
        }
    }.justify(.center)
}"#,
    );
    view.update(START);
    view.send("hideA", &[]);
    view.update(START + 0.1);
    assert_eq!(shown_texts(&view), ["a", "b"]);
    view.send("hideB", &[]);
    view.update(START + 0.5);
    assert_eq!(shown_texts(&view), ["b"]);
    view.set(view.slot("n").unwrap(), Value::Int(4));
    view.update(START + 0.6);
    assert_eq!(shown_texts(&view), ["b", "new", "new", "new", "new"]);
    view.update(START + 2.0);
    assert_eq!(shown_texts(&view), ["new"; 4]);
}

#[test]
fn an_item_shown_again_while_it_leaves_turns_back() {
    let (mut view, _) = long_view(
        r#"component Page {
    state off = false
    state inner = true
    public func flip() { withAnimation(.ease(1)) { off = !off } }
    public func part() { withAnimation(.ease(1)) { inner = false } }

    VStack(alignment: .center) {
        VStack(alignment: .center) {
            Text("a")
            if inner { Text("b").transition(.fade, .linear(0.2)) }
        }.transition(.fade, .linear(0.2)).hidden(off).id("box")
        Text("end")
    }.justify(.center)
}"#,
    );
    view.update(START);
    let item = named(&view, "box");
    let id = view.items().id(item);
    view.send("part", &[]);
    view.update(START + 0.1);
    view.send("flip", &[]);
    view.update(START + 0.2);
    assert_eq!(shown_texts(&view), ["a", "b", "end"]);
    let run =
        |view: &View| *view.animations().runs(item).iter().find(|r| r.property == loom_page::transition::FADE).unwrap();
    assert_eq!((run(&view).from[0], run(&view).to[0]), (1.0, 0.0));
    let faded = run(&view).value(START + 0.5)[0];
    view.send("flip", &[]);
    view.update(START + 0.5);
    assert_eq!(shown_texts(&view), ["a", "end"]);
    assert_eq!((run(&view).from[0], run(&view).to[0], run(&view).start), (faded, 1.0, START + 0.5));
    let drawing = view.drawing().unwrap();
    assert!(drawing.entries().iter().any(|e| e.id == id && !drawing.leaving(e)));
    assert!(!drawing.removed().contains(&id));
    view.update(START + 3.0);
    assert_eq!(shown_texts(&view), ["a", "end"]);
    assert!(view.animations().runs(item).is_empty());
}

#[test]
fn an_item_shown_again_as_its_exit_ends_keeps_its_look() {
    let (mut view, _) = long_view(
        r#"component Page(n: int = 0) {
    state off = false
    public func flip() { withAnimation(.ease(0.3)) { off = !off } }

    VStack(alignment: .center) {
        VStack(alignment: .center) { Text("a") }
            .transition(.fade, .linear(0.2))
            .hidden(off)
            .id("box")
        Text("end \(n)")
    }.justify(.center)
}"#,
    );
    view.update(START);
    let id = view.items().id(named(&view, "box"));
    view.send("flip", &[]);
    view.update(START + 0.1);
    view.send("flip", &[]);
    view.update(START + 1.0);
    view.set(view.slot("n").unwrap(), Value::Int(1));
    view.update(START + 1.1);
    let drawing = view.drawing().unwrap();
    assert!(drawing.entries().iter().all(|e| drawing.look_of(e.item).is_some()), "an item has no look");
    assert!(drawing.entries().iter().any(|e| e.id == id && !drawing.leaving(e)));
    assert_eq!(shown_texts(&view), ["a", "end 1"]);
}

#[test]
fn a_choice_that_comes_back_after_its_exit_draws_all_of_it() {
    let (mut view, _) = long_view(
        r#"component Page(wide: bool = false) {
    VStack(alignment: .center) {
        ViewThatFits {
            VStack(alignment: .center) { Rectangle().frame(width: wide ? 1000 : 10, height: 10) }
                .id("box")
            Text("short")
        }
        Text("end")
    }.justify(.center).contentAnimation(.easeOut(0.2))
}"#,
    );
    view.update(START);
    let id = view.items().id(named(&view, "box"));
    view.set(view.slot("wide").unwrap(), Value::Bool(true));
    view.update(START + 0.1);
    view.update(START + 1.0);
    assert_eq!(shown_texts(&view), ["short", "end"]);
    view.set(view.slot("wide").unwrap(), Value::Bool(false));
    view.update(START + 1.1);
    view.update(START + 2.0);
    let drawing = view.drawing().unwrap();
    assert!(drawing.entries().iter().all(|e| drawing.look_of(e.item).is_some()), "an item has no look");
    assert!(drawing.entries().iter().any(|e| e.id == id), "the box is gone");
    assert_eq!(shown_texts(&view), ["end"]);
}

#[test]
fn a_view_that_appears_stays_where_it_lands_while_its_parent_moves() {
    let (mut view, _) = long_view(
        r#"component Page(shown: bool = false) {
    VStack(spacing: 8, alignment: .center) {
        VStack(alignment: .center) { if shown { Rectangle().frame(height: 40).id("card") } }
            .padding(h: 24)
            .frame(maxWidth: 600)
            .id("column")
    }.justify(.center).fillWidth().contentAnimation(.easeOut(0.2))
}"#,
    );
    view.update(START);
    view.set(view.slot("shown").unwrap(), Value::Bool(true));
    view.update(START + 1.0);
    let (card, column) = (named(&view, "card"), named(&view, "column"));
    let x = |item: u32, now: f64| {
        let frame = view.layout().unwrap().frame(item);
        view.animations().runs(item).iter().find(|r| r.property == motion::FRAME).map_or(frame.x, |r| r.value(now)[0])
    };
    assert_ne!(x(column, START + 1.0), x(column, START + 1.2), "the column doesn't move");
    for now in [START + 1.0, START + 1.05, START + 1.1, START + 1.2] {
        assert_eq!(
            x(column, now) + x(card, now),
            x(column, START + 1.2) + x(card, START + 1.2),
            "the card moved at {now}"
        );
    }
}

#[test]
fn an_item_that_finishes_leaving_animates_nothing_else() {
    let (mut view, _) = long_view(
        r#"component Page(w: number = 10) {
    state shown = true
    public func hide() { withAnimation(.ease(0.3)) { shown = false } }

    VStack(alignment: .center) {
        if shown {
            Rectangle().frame(width: 10, height: 10).transition(.fade, .linear(0.2)).id("a")
        }
        Rectangle().frame(width: w, height: 10).id("grows")
    }.justify(.center).contentAnimation(.easeOut(0.2))
}"#,
    );
    view.update(START);
    view.send("hide", &[]);
    view.update(START + 0.1);
    view.update(START + 0.2);
    view.set(view.slot("w").unwrap(), Value::Int(50));
    view.update(START + 0.5);
    let grows = named(&view, "grows");
    assert_eq!(view.layout().unwrap().frame(grows).width, 50.0);
    assert!(view.animations().runs(grows).iter().all(|r| r.start < START + 0.5), "the width jumps");
}

#[test]
fn a_stack_hidden_as_one_of_its_children_goes_is_laid_out_without_it() {
    let (mut view, _) = long_view(
        r#"component Page(shown: bool = true) {
    VStack(spacing: 8, alignment: .center) {
        VStack(spacing: 8, alignment: .center) {
            if shown { Text("gone") }
            Text("kept")
        }.hidden(!shown)
        Text("end")
    }.justify(.center)
}"#,
    );
    view.update(START);
    assert_eq!(shown_texts(&view), ["gone", "kept", "end"]);
    view.set(view.slot("shown").unwrap(), Value::Bool(false));
    view.update(START + 0.1);
    assert_eq!(shown_texts(&view), ["end"]);
    view.set(view.slot("shown").unwrap(), Value::Bool(true));
    view.update(START + 0.2);
    assert_eq!(shown_texts(&view), ["gone", "kept", "end"]);
}

#[test]
fn a_text_that_changed_and_hid_leaves_no_ghost() {
    for page in [
        r#"Text(msg).textTransition(.push).hidden(msg == "")"#,
        r#"VStack { Text(msg).textTransition(.push) }.hidden(msg == "")"#,
    ] {
        a_text_that_changed_and_hid(page);
    }
}

fn a_text_that_changed_and_hid(text: &str) {
    let (mut view, _) = long_view(&format!(
        r#"component Page {{
    state msg = "hello"
    public func clear() {{ msg = "" }}

    VStack {{
        {text}
        Text("end")
    }}
}}"#
    ));
    view.update(START);
    assert_eq!(shown_texts(&view), ["hello", "end"]);
    view.send("clear", &[]);
    view.update(START + 0.1);
    assert_eq!(shown_texts(&view), ["end"]);
    assert_eq!(view.next(), f64::INFINITY);
    view.update(START + 100.0);
    assert_eq!(shown_texts(&view), ["end"]);
}

#[test]
fn a_view_with_more_than_64_computed_properties_restyles() {
    let (mut view, _, _) = old_view(
        r#"title "Many"
state m = 1
state n = 1
VStack {
    Text("many")
        .padding(m + 1)
        .paddingH(m + 1)
        .paddingV(m + 1)
        .paddingTop(m + 1)
        .paddingBottom(m + 1)
        .paddingLeading(m + 1)
        .paddingTrailing(m + 1)
        .width(m + 1)
        .height(m + 1)
        .minWidth(m + 1)
        .maxWidth(m + 1)
        .minHeight(m + 1)
        .maxHeight(m + 1)
        .grow(m + 1)
        .cornerRadius(m + 1)
        .borderWidth(m + 1)
        .opacity(n > 1 ? 0.5 : 1)
        .fontSize(m + 1)
        .lineLimit(m + 1)
        .offsetX(m + 1)
        .offsetY(m + 1)
        .scale(m + 1)
        .rotation(m + 1)
        .aspect(m + 1)
        .priority(m + 1)
        .margin(m + 1)
        .marginH(m + 1)
        .marginV(m + 1)
        .marginTop(m + 1)
        .marginBottom(m + 1)
        .marginLeading(m + 1)
        .marginTrailing(m + 1)
        .lineHeight(m + 1)
        .lineHeightPoints(m + 1)
        .minValue(m + 1)
        .scaleX(m + 1)
        .scaleY(m + 1)
        .pressScale(m + 1)
        .pressOpacity(m + 1)
        .spacing(m + 1)
        .step(m + 1)
        .rowSpacing(m + 1)
        .minCellWidth(m + 1)
        .cellHeight(m + 1)
        .background(m > 0 ? "text" : "text")
        .foreground(m > 0 ? "text" : "text")
        .borderColor(m > 0 ? "text" : "text")
        .tint(m > 0 ? "text" : "text")
        .hoverColor(m > 0 ? "text" : "text")
        .hoverTint(m > 0 ? "text" : "text")
        .pressTint(m > 0 ? "text" : "text")
        .maxValue(m + 1)
        .accessibilityLabel("a\(m)")
        .accessibilityValue("a\(m)")
        .accessibilityHelp("a\(m)")
        .tooltip("a\(m)")
        .cursor("a\(m)")
        .accessibilityRole("a\(m)")
        .clip(m > 9)
        .disabled(m > 9)
        .monospaced(m > 9)
        .strikethrough(m > 9)
        .underline(m > 9)
        .compact(m > 9)
        .hidden(m > 9)
        .pressColor(m > 0 ? "text" : "text")
        .id("many")
}
"#,
    );
    view.update(START);
    let item = named(&view, "many");
    let node = &view.document().nodes[view.items().node(item) as usize];
    assert!(node.props.iter().filter(|p| matches!(p.value, PropValue::Expr(_))).count() > 64);
    let before = view.drawing().unwrap().look_of(item).unwrap().style.clone();
    view.set(view.slot("n").unwrap(), Value::Int(2));
    view.update(START + 0.1);
    assert_eq!(shown_texts(&view), ["many"]);
    assert_ne!(view.drawing().unwrap().look_of(item).unwrap().style, before);
}

#[test]
fn an_edit_far_from_the_sticky_header_leaves_it_alone() {
    let source = r#"type Chat { id: int, n: int }

component Page {
    state chats: [Chat] = []

    ScrollView {
        List {
            for c in chats key c.id {
                if c.n % 1500 == 0 {
                    Text("head \(c.n)").frame(height: 30).sticky()
                } else {
                    Text("row \(c.n)").frame(height: 50)
                }
            }
        }
    }
}
"#;
    let (mut view, _, data) = long_view_with(source);
    data.borrow_mut().insert(9, (0..500).collect());
    view.set(view.slot("chats").unwrap(), long(9, 500));
    view.update(START);
    let scroll = scroll_id(&view);
    view.scrolled(scroll, 10_000.0, 10_000.0);
    view.update(START + 1.0);
    let head = text_id(&view, "head 0");
    assert!(head.is_some(), "{:?}", shown_texts(&view));
    let row = text_id(&view, "row 200");
    assert!(row.is_some());
    data.borrow_mut().get_mut(&9).unwrap().push(500);
    view.rows_changed(9, &[(500, 0, 1)]).unwrap();
    view.update(START + 2.0);
    assert_eq!(text_id(&view, "head 0"), head, "an append");
    data.borrow_mut().get_mut(&9).unwrap()[210] = 210;
    view.rows_changed(9, &[(210, 1, 1)]).unwrap();
    view.update(START + 3.0);
    assert_eq!(text_id(&view, "head 0"), head, "a row replaced");
    assert_eq!(text_id(&view, "row 200"), row);
    data.borrow_mut().get_mut(&9).unwrap().insert(150, 1500);
    view.rows_changed(9, &[(150, 0, 1)]).unwrap();
    view.update(START + 4.0);
    assert!(text_id(&view, "head 1500").is_some(), "{:?}", shown_texts(&view));
    assert_eq!(text_id(&view, "head 0"), None);
}

#[test]
fn an_edit_far_from_the_sticky_header_of_a_list_in_state_leaves_it_alone() {
    let (mut view, _) = long_view(
        r#"type Chat { id: int, n: int }

component Page {
    state chats = range(500).map(i => Chat(id: i, n: i))
    public func add() { chats = chats + [Chat(id: 500, n: 500)] }

    ScrollView {
        List {
            for c in chats key c.id {
                if c.n % 1500 == 0 {
                    Text("head \(c.n)").frame(height: 30).sticky()
                } else {
                    Text("row \(c.n)").frame(height: 50)
                }
            }
        }
    }
}"#,
    );
    view.update(START);
    let scroll = scroll_id(&view);
    view.scrolled(scroll, 10_000.0, 10_000.0);
    view.update(START + 1.0);
    let head = text_id(&view, "head 0");
    assert!(head.is_some(), "{:?}", shown_texts(&view));
    view.send("add", &[]);
    view.update(START + 2.0);
    assert_eq!(text_id(&view, "head 0"), head);
}

#[test]
fn an_item_leaving_goes_with_a_parent_that_changes_kind() {
    let (mut view, _, _) = old_view(
        r#"title "Replaced"
state path = "M0 0L10 0L10 10Z"
state shown = true
on hide() { withAnimation(1) { shown = false } }
on plain() { path = "" }
VStack(spacing: 0) {
    Rect(path) {
        if shown { Rect().frame(width: 10, height: 10).transition("opacity").id("child") }
        Text("kept")
    }.frame(width: 20, height: 20).id("parent")
}
"#,
    );
    let names = |view: &View| {
        let drawing = view.drawing().unwrap();
        drawing.entries().iter().map(|e| drawing.look(e).name.to_string()).filter(|n| !n.is_empty()).collect::<Vec<_>>()
    };
    view.update(START);
    let parent = view
        .drawing()
        .unwrap()
        .entries()
        .iter()
        .find(|e| &*view.drawing().unwrap().look(e).name == "parent")
        .unwrap()
        .id;
    view.send("hide", &[]);
    view.update(START + 0.1);
    assert_eq!(names(&view), ["parent", "child"]);
    view.send("plain", &[]);
    view.update(START + 0.2);
    assert!(view.drawing().unwrap().removed().contains(&parent));
    assert_eq!(names(&view), ["parent"]);
    assert_eq!(shown_texts(&view), ["kept"]);
    view.update(START + 2.0);
    assert_eq!(names(&view), ["parent"]);
}

#[test]
fn an_exit_lasts_ten_seconds_at_most_whatever_it_asks_for() {
    for modifiers in
        [r#".transition("grow|shrink/1e9")"#, r#".transition("opacity").animation([duration: 0.3, delay: 1000000])"#]
    {
        let (mut view, _, _) = old_view(&format!(
            r#"title "For ever"
state shown = true
on hide() {{ withAnimation(0.3) {{ shown = false }} }}
VStack(spacing: 0) {{
    if shown {{ Rect().frame(width: 10, height: 10){modifiers}.id("card") }}
    Text("end")
}}
"#
        ));
        let cards = |view: &View| {
            let drawing = view.drawing().unwrap();
            drawing.entries().iter().filter(|e| &*drawing.look(e).name == "card").count()
        };
        view.update(START);
        view.send("hide", &[]);
        view.update(START + 0.1);
        assert_eq!(cards(&view), 1, "{modifiers}");
        assert!(view.next() <= START + 20.2, "{modifiers}");
        view.update(START + 20.2);
        assert_eq!(cards(&view), 0, "{modifiers}");
    }
}

#[test]
fn a_list_replaced_whole_while_scrolled_builds_the_rows_on_screen() {
    let (mut view, reads, data) = long_view_with(CHATS);
    data.borrow_mut().insert(9, (0..1000).collect());
    view.set(view.slot("chats").unwrap(), long(9, 1000));
    view.update(START);
    let id = scroll_id(&view);
    view.scrolled(id, 10000.0, 10000.0);
    view.update(START + 1.0);
    let top = |view: &mut View, text: &str| {
        text_id(view, text).and_then(|id| view.corners(id, f64::INFINITY)).map(|c| c[0].1)
    };
    let on_screen = |view: &mut View| {
        shown_texts(view).iter().filter(|t| top(view, t).is_some_and(|y| (0.0..600.0).contains(&y))).count()
    };
    let before = text_id(&view, "row 200");
    assert_eq!(top(&mut view, "row 200"), Some(0.0));
    reads.borrow_mut().clear();
    view.rows_changed(9, &[(0, 1000, 1000)]).unwrap();
    view.update(START + 2.0);
    assert!(!view.needs_update());
    assert_eq!(text_id(&view, "row 200"), before);
    assert_eq!(top(&mut view, "row 200"), Some(0.0));
    assert_eq!(on_screen(&mut view), 12);
    data.borrow_mut().insert(9, (5000..6000).collect());
    view.rows_changed(9, &[(0, 1000, 1000)]).unwrap();
    let mut now = START + 3.0;
    while view.needs_update() && now < START + 4.0 {
        view.update(now);
        now += 0.1;
    }
    assert!(!view.needs_update());
    assert_eq!(text_id(&view, "row 200"), None);
    assert_eq!(on_screen(&mut view), 12);
}

#[test]
fn scrolling_to_a_row_past_taller_ones_lands_on_it() {
    let source = r#"component Page {
    public func jump(n: int, edge: ScrollPlace) { scroll.to("rows", row: n, edge) }

    ScrollView {
        List {
            for n in range(1000) {
                Text("row \(n)").frame(height: 40 + n % 7 * 13 + (n > 500 ? 60 : 0))
            }
        }.id("rows")
    }
}"#;
    for (row, edge) in [(700, "start"), (20, "start"), (970, "start"), (998, "start"), (990, "end"), (510, "center")] {
        let (mut view, _, _) = long_view_with(source);
        view.update(START);
        while view.next_event().is_some() {}
        view.send("jump", &[Value::Int(row), Value::string(edge)]);
        view.update(START + 1.0);
        let mut to = None;
        while let Some(e) = view.next_event() {
            if let Event::Scroll { to: target, .. } = e {
                to = Some(target);
            }
        }
        let to = to.unwrap();
        let item = text_item(&view, &format!("row {row}")).unwrap_or_else(|| panic!("row {row} isn't built"));
        let frame = view.layout().unwrap().exact_frame(item);
        let extent = scroll_extent(&view);
        let want = match edge {
            "start" => frame.y.min(extent.max),
            "center" => frame.y - (600.0 - frame.height) / 2.0,
            _ => frame.y + frame.height - 600.0,
        };
        assert!((to - want).abs() < 0.01, "to {to}, and row {row} is at {frame:?}");
        assert!(
            extent.ready_from <= to - 600.0 && extent.ready_to >= (to + 1200.0).min(extent.max + 600.0),
            "{extent:?} for {to}"
        );
    }
}

#[test]
fn a_pager_moves_only_between_pages_that_are_there() {
    let source = r#"title "Pages"
state page = 0
state n = 4
Pager(selection: $page) { for i in range(n) key i { Text("p \(i)") } }.frame(height: 40).id("pages")
"#;
    let opened = |page: i64| {
        let mut view = opened_at(source, 200.0);
        view.set(view.slot("page").unwrap(), Value::Int(page));
        view.update(START);
        while view.next_event().is_some() {}
        Following { view, now: START }
    };
    let set = |f: &mut Following, name: &str, to: i64| f.view.set(f.view.slot(name).unwrap(), Value::Int(to));

    let moved = |f: &mut Following| {
        f.now += 1.0;
        f.view.update(f.now);
        let scrolls = std::iter::from_fn(|| f.view.next_event()).filter_map(|e| match e {
            Event::Scroll { to, motion, .. } => Some((to, motion)),
            _ => None,
        });
        scrolls.collect::<Vec<_>>()
    };

    let mut f = opened(3);
    f.scrolled("pages", 500.0, 500.0);
    set(&mut f, "n", 2);
    assert_eq!(moved(&mut f), [(200.0, Motion::Jump)]);

    let mut f = opened(2);
    set(&mut f, "n", 0);
    moved(&mut f);
    set(&mut f, "n", 4);
    assert_eq!(moved(&mut f), [(400.0, Motion::Jump)]);

    let mut f = opened(2);
    set(&mut f, "page", 3);
    f.view.resize(300.0, 800.0, 1.0);
    assert_eq!(moved(&mut f), [(900.0, Motion::Jump)]);
    set(&mut f, "page", 1);
    assert_eq!(moved(&mut f), [(300.0, Motion::Page)]);
}

fn opened_at(source: &str, width: f64) -> View {
    let document = compiled(source).unwrap();
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    view.resize(width, 800.0, 1.0);
    view.set_theme(theme());
    view
}
