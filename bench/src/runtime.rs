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
use loom_page::drawing::{Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::view::{Logic, View};
use loom_page::{Value, json};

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

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, _: &Text, _: f64) -> TextSize {
        TextSize::default()
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }
}

struct Run {
    view: View,
    now: f64,
    sources: Rc<RefCell<Vec<(String, u64)>>>,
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

fn time(root: &Path, libraries: &Libraries, script: &Script, rounds: usize) -> Result<(u128, String), String> {
    let source = fs::read_to_string(root.join(&script.page)).map_err(|e| format!("{}: {e}", script.page))?;
    let options = Options { prelude: None, libraries, resolver: None, source_id: None, lints: false };
    let document = compile(&source, &options).map_err(|e| format!("{}: {e}", script.page))?.document;
    let logic = Arc::new(Logic::prepare(&document));
    let names: Vec<String> = document.functions.iter().map(|f| f.to_string()).collect();
    let mut times = Vec::with_capacity(rounds);
    let mut check = String::new();
    for round in 0..=rounds {
        let sources = Rc::new(RefCell::new(Vec::new()));
        let app = App { names: names.clone(), returns: script.returns.clone(), sources: sources.clone() };
        let view = View::with_host(logic.clone(), document.clone(), Box::new(app));
        let mut run = Run { view, now: START, sources };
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
            check = fnv(&value(&Value::list(run.view.slots().to_vec())));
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
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    while args.first().is_some_and(|a| a.starts_with("--")) && args.len() > 1 {
        match args[0].as_str() {
            "--rounds" => rounds = args[1].parse().unwrap_or(rounds),
            "--only" => only = Some(args[1].clone()),
            _ => break,
        }
        args.drain(..2);
    }
    let Some((root, paths)) = args.split_first() else {
        eprintln!("usage: loom-runtime-bench [--rounds n] [--only name] root scenario...");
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
        let outcome = script(&path).and_then(|s| time(&root, &libraries, &s, rounds.max(1)).map(|t| (s, t)));
        match outcome {
            Ok((script, (median, check))) => {
                println!("{name}\trust-runtime\t{median}\t{check}");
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
