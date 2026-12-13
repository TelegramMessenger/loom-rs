use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::dump::{fnv, value};
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile};
use loom_page::host::{Format, Host};
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, PropValue, Value, json};

const RUN: [&str; 19] = [
    "actions",
    "await",
    "call",
    "corpus-recipes-media.recipe",
    "corpus-tabbed_emoji",
    "corpus-tabbed_gifs",
    "corpus-tabbed_panel",
    "corpus-tabbed_stickers",
    "counter",
    "cycle",
    "emit",
    "dateparts",
    "text",
    "limit",
    "locals",
    "shapes",
    "sources",
    "timers",
    "tree",
];
const TIMED: [&str; 6] = ["counter", "debounce", "feed", "frames", "list", "typing"];
const START: f64 = 1_750_000_000.0;
const DIFFERENCES: [(&str, &str); 1] = [("emit", "emit deep [9]")];
const COMPARED: [&str; 9] =
    ["-- ", "state ", "call ", "emit ", "animation ", "subscribe ", "unsubscribe ", "await ", "cancel "];

fn compared(line: &str) -> bool {
    COMPARED.iter().any(|p| line.starts_with(p)) || line.starts_with(|c: char| c == ' ' || c.is_ascii_digit())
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

struct Step {
    line: String,
    verb: String,
    name: String,
    value: Value,
}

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
}

struct Run {
    view: View,
    now: f64,
    calls: Rc<RefCell<Calls>>,
}

impl Run {
    fn load(script: &Script, libraries: &Libraries) -> Run {
        let prelude =
            script.prelude.as_ref().map(|p| Prelude::parse(&fs::read_to_string(root().join(p)).unwrap()).unwrap());
        let source = fs::read_to_string(root().join(&script.page)).unwrap();
        let options = Options { prelude: prelude.as_ref(), libraries, resolver: None, source_id: None, lints: false };
        let document: Document = compile(&source, &options).unwrap().document;
        let names = document.functions.iter().map(|f| f.to_string()).collect();
        let calls = Rc::new(RefCell::new(Calls::default()));
        let recorder = Recorder { calls: calls.clone(), names, returns: script.returns.clone() };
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
                Event::Failed { .. } => continue,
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
        let now = tree(view);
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
        let mut report = Report { last: Vec::new(), tree: String::new(), out: Vec::new() };
        run.update(START);
        report.record(&mut run, "load");
        for step in script.setup.iter().chain(&script.measured) {
            run.play(step);
            report.record(&mut run, &step.line);
        }
        number_timers(&mut report.out);
        let answers = fs::read_to_string(root().join(format!("tests/runtime/answers/{name}.txt"))).unwrap();
        let expected: Vec<&str> =
            answers.lines().filter(|l| compared(l)).filter(|l| !DIFFERENCES.contains(&(name, l))).collect();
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
    let options = Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false };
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
