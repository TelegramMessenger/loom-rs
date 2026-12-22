#[cfg(all(windows, feature = "directwrite"))]
pub mod drawn;
pub mod scenario;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use loom_compiler::dump::{fnv, value as print};
use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::machine::{Machine, Program};
use loom_page::{ActionOp, Document, NodeKind, PropKey, PropValue, Value, json, vm};

pub enum Kind {
    Rows,
    Change { slot: usize, values: Vec<Value> },
    Handler { action: usize, runs: i64 },
}

pub struct Benchmark {
    pub name: String,
    pub check: Option<String>,
    document: Document,
    setup: Option<(usize, i64)>,
    kind: Kind,
    items: usize,
    row: Vec<usize>,
}

pub trait Engine {
    fn name(&self) -> &'static str;
    fn load(&mut self, _document: &Document) {}
    fn eval(&mut self, document: &Document, expr: usize, slots: &[Value], locals: &[Value]) -> Value;
}

#[derive(Default)]
pub struct StackMachine {
    stack: Vec<Value>,
}

impl Engine for StackMachine {
    fn name(&self) -> &'static str {
        "rust-vm"
    }

    fn eval(&mut self, document: &Document, expr: usize, slots: &[Value], locals: &[Value]) -> Value {
        let mut work = 0;
        vm::eval_in(&document.exprs[expr], slots, locals, &document.exprs, &mut work, &mut self.stack)
    }
}

#[derive(Default)]
pub struct RegisterMachine {
    loaded: Option<(Program, Machine)>,
}

impl Engine for RegisterMachine {
    fn name(&self) -> &'static str {
        "rust-machine"
    }

    fn load(&mut self, document: &Document) {
        let program = Program::prepare(&document.exprs);
        let machine = Machine::new(&program);
        self.loaded = Some((program, machine));
    }

    fn eval(&mut self, document: &Document, expr: usize, slots: &[Value], locals: &[Value]) -> Value {
        let (program, machine) = self.loaded.as_mut().expect("loaded");
        let mut work = 0;
        machine.eval(program, &document.exprs, expr, slots, locals, &mut work)
    }
}

fn field<'a>(record: &'a Value, name: &str) -> Option<&'a Value> {
    record.as_record()?.get(name)
}

fn text(record: &Value, name: &str) -> Option<String> {
    field(record, name).and_then(Value::as_str).map(str::to_owned)
}

fn handler(document: &Document, name: &str) -> Result<usize, String> {
    document
        .handlers
        .iter()
        .find(|h| &*h.name == name)
        .map(|h| h.action as usize)
        .ok_or_else(|| format!("no handler {name}"))
}

fn collect(document: &Document, node: usize, row: &mut Vec<usize>) {
    for prop in &document.nodes[node].props {
        if let PropValue::Expr(e) = prop.value {
            row.push(e as usize);
        }
    }
    for &child in &document.nodes[node].children {
        collect(document, child as usize, row);
    }
}

fn rows(document: &Document) -> Option<(usize, Vec<usize>)> {
    let node = document.nodes.iter().position(|n| n.kind == NodeKind::ForEach)?;
    let mut items = None;
    let mut row = Vec::new();
    for prop in &document.nodes[node].props {
        if let PropValue::Expr(e) = prop.value {
            if prop.key == PropKey::Items { items = Some(e as usize) } else { row.push(e as usize) }
        }
    }
    for &child in &document.nodes[node].children {
        collect(document, child as usize, &mut row);
    }
    Some((items?, row))
}

pub fn load(folder: &Path) -> Result<Vec<Benchmark>, String> {
    let list = fs::read_to_string(folder.join("benchmarks.json")).map_err(|e| e.to_string())?;
    let list = json::parse(&list).ok_or("benchmarks.json isn't JSON")?;
    let libraries = Libraries::standard();
    let mut benchmarks = Vec::new();
    for entry in list.as_list().ok_or("benchmarks.json isn't a list")? {
        let name = text(entry, "name").ok_or("a benchmark has no name")?;
        let page = text(entry, "page").ok_or(format!("{name}: no page"))?;
        let source = fs::read_to_string(folder.join(&page)).map_err(|e| format!("{page}: {e}"))?;
        let options = Options {
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let document = compile(&source, &options).map_err(|e| format!("{page}: {e}"))?.document;
        let parts = field(entry, "parts").and_then(Value::as_int).unwrap_or(1);
        let setup = text(entry, "setup").map(|h| handler(&document, &h).map(|a| (a, parts))).transpose()?;
        let slot = |name: &str| document.state.iter().position(|s| &*s.name == name).ok_or(format!("no state {name}"));
        let kind = match text(entry, "kind").as_deref() {
            Some("rows") => Kind::Rows,
            Some("change") => Kind::Change {
                slot: slot(&text(entry, "slot").ok_or("no slot")?)?,
                values: field(entry, "values").and_then(Value::as_list).ok_or("no values")?.to_vec(),
            },
            Some("handler") => Kind::Handler {
                action: handler(&document, &text(entry, "handler").ok_or("no handler")?)?,
                runs: field(entry, "runs").and_then(Value::as_int).ok_or("no runs")?,
            },
            other => return Err(format!("{name}: unknown kind {other:?}")),
        };
        let (items, row) = rows(&document).unwrap_or_default();
        let check = text(entry, "check");
        benchmarks.push(Benchmark { name, check, document, setup, kind, items, row });
    }
    Ok(benchmarks)
}

fn run_action(engine: &mut dyn Engine, document: &Document, action: usize, slots: &mut [Value], args: &[Value]) {
    for op in &document.actions[action].ops {
        let ActionOp::Set { slot, expr } = op else { panic!("only `set` runs in a benchmark: {op:?}") };
        let value = engine.eval(document, *expr as usize, slots, args);
        slots[*slot as usize] = value;
    }
}

pub struct Outcome {
    pub nanoseconds: Vec<u128>,
    pub check: String,
}

impl Benchmark {
    fn start(&self, engine: &mut dyn Engine) -> (Vec<Value>, Vec<Value>) {
        let mut slots: Vec<Value> = self.document.state.iter().map(|s| s.initial.clone()).collect();
        if let Some((setup, parts)) = self.setup {
            for part in 0..parts {
                run_action(engine, &self.document, setup, &mut slots, &[Value::Int(part)]);
            }
        }
        let items = match self.kind {
            Kind::Handler { .. } => Vec::new(),
            _ => engine.eval(&self.document, self.items, &slots, &[]).as_list().unwrap_or(&[]).to_vec(),
        };
        (slots, items)
    }

    fn work(&self, engine: &mut dyn Engine, slots: &mut [Value], items: &[Value], seen: &mut dyn FnMut(&Value)) {
        let document = &self.document;
        match &self.kind {
            Kind::Rows => {
                for (index, item) in items.iter().enumerate() {
                    let locals = [item.clone(), Value::Int(index as i64)];
                    for &e in &self.row {
                        seen(&engine.eval(document, e, slots, &locals));
                    }
                }
            }
            Kind::Change { slot, values } => {
                let changed: Vec<usize> =
                    self.row.iter().copied().filter(|&e| document.exprs[e].deps().contains(slot)).collect();
                for value in values {
                    slots[*slot] = value.clone();
                    for (index, item) in items.iter().enumerate() {
                        let locals = [item.clone(), Value::Int(index as i64)];
                        for &e in &changed {
                            seen(&engine.eval(document, e, slots, &locals));
                        }
                    }
                }
            }
            Kind::Handler { action, runs } => {
                for n in 0..*runs {
                    run_action(engine, document, *action, slots, &[Value::Int(n)]);
                }
                for slot in slots.iter() {
                    seen(slot);
                }
            }
        }
    }

    pub fn run(&self, engine: &mut dyn Engine, rounds: usize) -> Outcome {
        let mut printed = String::new();
        engine.load(&self.document);
        let (mut slots, items) = self.start(engine);
        self.work(engine, &mut slots, &items, &mut |v| {
            printed.push_str(&print(v));
            printed.push('\n');
        });
        let mut nanoseconds = Vec::with_capacity(rounds);
        for _ in 0..rounds {
            let (mut slots, items) = self.start(engine);
            let start = Instant::now();
            self.work(engine, &mut slots, &items, &mut |v| {
                std::hint::black_box(v);
            });
            nanoseconds.push(start.elapsed().as_nanos());
        }
        nanoseconds.sort_unstable();
        Outcome { nanoseconds, check: fnv(&printed) }
    }
}

pub fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/benchmarks")
}
