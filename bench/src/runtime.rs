use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use loom_compiler::dump::{fnv, value};
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_page::drawing::{Content, Kind, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::look::{Font, NamedFont, Theme};
use loom_page::view::{Logic, View};
use loom_page::{LongList, Record, Value, json};

#[global_allocator]
static ALLOCATOR: loom_engine::Allocator = loom_engine::Allocator;

const START: f64 = 1_750_000_000.0;

struct Step {
    verb: String,
    name: String,
    value: Value,
}

struct Script {
    page: String,
    check: Option<String>,
    runs: usize,
    returns: HashMap<String, Value>,
    setup: Vec<Step>,
    measured: Vec<Step>,
}

fn script(path: &Path) -> Result<Script, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut script =
        Script { page: String::new(), check: None, runs: 1, returns: HashMap::new(), setup: vec![], measured: vec![] };
    let mut measuring = false;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut parts = line.splitn(3, ' ');
        let verb = parts.next().unwrap_or("");
        let name = parts.next().unwrap_or("").to_string();
        let rest = parts.next().unwrap_or("");
        let parsed = || {
            json::read(rest.as_bytes(), usize::MAX, 64, false).ok_or_else(|| format!("{}: bad {verb}", path.display()))
        };
        match verb {
            "page" => script.page = name,
            "check" => script.check = Some(name),
            "runs" => script.runs = name.parse().map_err(|_| format!("{}: {line}", path.display()))?,
            "measure" => measuring = true,
            "returns" => _ = script.returns.insert(name, parsed()?),
            _ => {
                let value = if rest.is_empty() { Value::Null } else { parsed()? };
                let step = Step { verb: verb.to_string(), name, value };
                if measuring { script.measured.push(step) } else { script.setup.push(step) }
            }
        }
    }
    Ok(script)
}

struct App {
    names: Vec<String>,
    returns: HashMap<String, Value>,
    sources: Rc<RefCell<Vec<(String, u64)>>>,
    rows: Rc<RefCell<Vec<i64>>>,
}

fn row(n: i64) -> Value {
    let pairs = [("id", Value::Int(1_000_000 + n)), ("n", Value::Int(n))];
    Value::Record(Record::from_pairs(pairs.into_iter().map(|(k, v)| (Rc::from(k), v))))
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

impl Host for App {
    fn subscribe(&mut self, subscription: u64, function: u32, _: &[Value]) -> Option<Value> {
        self.sources.borrow_mut().push((self.names[function as usize].clone(), subscription));
        None
    }

    fn unsubscribe(&mut self, subscription: u64) {
        self.sources.borrow_mut().retain(|s| s.1 != subscription);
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

    fn read_rows(&mut self, _: u64, first: u64, count: u64) -> Vec<Value> {
        let rows = self.rows.borrow();
        (first..first + count).map(|i| row(rows.get(i as usize).copied().unwrap_or(-1))).collect()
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

struct Run {
    view: View,
    now: f64,
    sources: Rc<RefCell<Vec<(String, u64)>>>,
    rows: Rc<RefCell<Vec<i64>>>,
    long: Option<usize>,
    scrolled: f64,
}

fn theme() -> Theme {
    let body = Font { family: "".into(), size: 16.0, weight: 400, flags: 0 };
    let mut theme = Theme::default();
    theme.fonts.insert("body".into(), NamedFont { font: body, line_height: 0.0 });
    theme
}

impl Run {
    fn update(&mut self, now: f64) {
        self.view.update(now);
        while self.view.next_event().is_some() {}
    }

    fn play(&mut self, step: &Step) -> Result<(), String> {
        match step.verb.as_str() {
            "time" | "wait" => {
                let target = self.now + step.name.parse::<f64>().map_err(|_| format!("no time: {}", step.name))?;
                while self.view.next() <= target {
                    let next = self.view.next();
                    self.update(next);
                }
                self.now = target;
            }
            "send" => _ = self.view.send(&step.name, step.value.as_list().unwrap_or(&[])),
            "set" => {
                let slot = self.view.slot(&step.name).ok_or_else(|| format!("no state: {}", step.name))?;
                self.view.set(slot, step.value.clone());
            }
            "size" => {
                let width = step.name.parse().map_err(|_| format!("no width: {}", step.name))?;
                let height = step.value.as_double().ok_or("no height")?;
                self.view.resize(width, height, 1.0);
            }
            "long" => {
                let slot = self.view.slot(&step.name).ok_or_else(|| format!("no state: {}", step.name))?;
                let len = step.value.as_int().ok_or("no length")?;
                *self.rows.borrow_mut() = (0..len).collect();
                self.view.set(slot, Value::LongList(Rc::new(LongList { id: 1, len: len as u64, version: 0 })));
                self.long = Some(slot);
            }
            "insert" => {
                let count = step.value.as_int().ok_or("no count")?;
                for _ in 0..count {
                    let mut rows = self.rows.borrow_mut();
                    let n = 1_000_000 - rows.len() as i64;
                    rows.insert(0, n);
                    drop(rows);
                    self.view.rows_changed(1, &[(0, 0, 1)])?;
                }
            }
            "scroll" | "scrollby" => {
                let by: f64 = step.name.parse().map_err(|_| format!("no distance: {}", step.name))?;
                self.scrolled = if step.verb == "scroll" { by } else { self.scrolled + by };
                let drawing = self.view.drawing().ok_or("nothing drawn")?;
                let scroll = drawing.entries().iter().find(|e| drawing.look(e).kind == Kind::Scroll);
                let id = scroll.ok_or("nothing to scroll")?.id;
                self.view.scrolled(id, self.scrolled, self.scrolled);
            }
            "deliver" => {
                let found = self.sources.borrow().iter().rev().find(|s| s.0 == step.name).map(|s| s.1);
                let subscription = found.ok_or_else(|| format!("no source: {}", step.name))?;
                self.view.deliver(subscription, step.value.clone());
            }
            verb => return Err(format!("can't {verb}")),
        }
        self.update(self.now);
        Ok(())
    }
}

fn libraries(root: &Path) -> Result<Libraries, String> {
    let mut libraries = Libraries::standard();
    for folder in ["tests/compiler/libraries", "tests/runtime/libraries"] {
        let mut manifests: Vec<PathBuf> = fs::read_dir(root.join(folder))
            .map_err(|e| format!("{folder}: {e}"))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        manifests.sort();
        for path in manifests {
            let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            libraries.declare(Library::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))?);
        }
    }
    Ok(libraries)
}

fn time(
    root: &Path,
    libraries: &Libraries,
    script: &Script,
    rounds: usize,
    still: bool,
) -> Result<(u128, String), String> {
    let source = fs::read_to_string(root.join(&script.page)).map_err(|e| format!("{}: {e}", script.page))?;
    let options = Options { prelude: None, libraries, resolver: None, source_id: None, lints: false };
    let mut document = compile(&source, &options).map_err(|e| format!("{}: {e}", script.page))?.document;
    if still {
        let kept =
            document.meta.iter().filter(|(k, _)| &***k != "structuralAnimation").map(|(k, v)| (k.clone(), v.clone()));
        document.meta = Record::from_pairs(kept.collect::<Vec<_>>());
    }
    let logic = Arc::new(Logic::prepare(&document));
    let names: Vec<String> = document.functions.iter().map(|f| f.to_string()).collect();
    let mut times = Vec::with_capacity(rounds);
    let mut check = String::new();
    for round in 0..=rounds {
        let sources = Rc::new(RefCell::new(Vec::new()));
        let rows = Rc::new(RefCell::new(Vec::new()));
        let app =
            App { names: names.clone(), returns: script.returns.clone(), sources: sources.clone(), rows: rows.clone() };
        let mut view = View::with_host(logic.clone(), document.clone(), Box::new(app));
        view.set_theme(theme());
        if still && let Some(slot) = view.slot("animated") {
            view.set(slot, Value::Bool(false));
        }
        let mut run = Run { view, now: START, sources, rows, long: None, scrolled: 0.0 };
        run.update(START);
        for step in &script.setup {
            run.play(step)?;
        }
        let start = Instant::now();
        for _ in 0..script.runs {
            for step in &script.measured {
                run.play(step)?;
            }
        }
        let elapsed = start.elapsed().as_nanos();
        if round == 0 {
            let mut slots = run.view.slots().to_vec();
            if let Some(long) = run.long {
                slots[long] = Value::Null;
            }
            if let Some(animated) = run.view.slot("animated") {
                slots[animated] = Value::Null;
            }
            check = fnv(&value(&Value::list(slots)));
        } else {
            times.push(elapsed);
        }
    }
    times.sort_unstable();
    Ok((times[times.len() / 2], check))
}

fn main() -> ExitCode {
    let mut rounds = 5;
    let mut only = None;
    let mut still = false;
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    while args.first().is_some_and(|a| a.starts_with("--")) && args.len() > 1 {
        if args[0] == "--still" {
            still = true;
            args.remove(0);
            continue;
        }
        match args[0].as_str() {
            "--rounds" => rounds = args[1].parse().unwrap_or(rounds),
            "--only" => only = Some(args[1].clone()),
            _ => break,
        }
        args.drain(..2);
    }
    let Some((root, paths)) = args.split_first() else {
        eprintln!("usage: loom-runtime-bench [--rounds n] [--only name] [--still] root scenario...");
        return ExitCode::from(2);
    };
    let root = PathBuf::from(root);
    let libraries = match libraries(&root) {
        Ok(libraries) => libraries,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let mut status = ExitCode::SUCCESS;
    for path in paths.iter().map(PathBuf::from) {
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if only.as_ref().is_some_and(|o| *o != name) {
            continue;
        }
        let outcome = script(&path).and_then(|s| time(&root, &libraries, &s, rounds.max(1), still).map(|t| (s, t)));
        match outcome {
            Ok((script, (median, check))) => {
                println!("{name}\t{}\t{median}\t{check}", if still { "rust-still" } else { "rust-runtime" });
                if script.check.as_ref().is_some_and(|c| *c != check) {
                    println!("{name}: RESULTS DIFFER, {check} instead of {}", script.check.unwrap_or_default());
                    status = ExitCode::FAILURE;
                }
            }
            Err(error) => {
                eprintln!("{name}: {error}");
                status = ExitCode::FAILURE;
            }
        }
    }
    status
}
