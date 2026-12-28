use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::mem;
use std::ops::Sub;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use loom_compiler::dump::{fnv, value};
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_engine::Drawn;
use loom_page::drawing::{Content, Kind, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::keys::Key;
use loom_page::layout::TextSize;
use loom_page::look::{Font, NamedFont, Theme};
use loom_page::pointer::{DOWN, LEFT, MOUSE, MOVE, Pointer, UP};
use loom_page::view::{Event, Logic, View, Work};
use loom_page::{LongList, Record, Value, file, json};

const START: f64 = 1_750_000_000.0;
const FRAME: f64 = 1.0 / 60.0;

pub(crate) struct Step {
    pub(crate) verb: String,
    pub(crate) name: String,
    pub(crate) value: Value,
}

pub struct Script {
    pub page: String,
    pub check: Option<String>,
    pub(crate) runs: usize,
    returns: HashMap<String, Value>,
    theme: Theme,
    pub(crate) setup: Vec<Step>,
    pub(crate) measured: Vec<Step>,
}

pub fn script(path: &Path) -> Result<Script, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut script = Script {
        page: String::new(),
        check: None,
        runs: 1,
        returns: HashMap::new(),
        theme: theme(),
        setup: vec![],
        measured: vec![],
    };
    let mut measuring = false;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (times, line) = match line.strip_prefix("repeat ").and_then(|r| r.split_once(' ')) {
            Some((times, rest)) => (times.parse().map_err(|_| format!("{}: {line}", path.display()))?, rest),
            None => (1, line),
        };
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
            "color" => {
                let mut words = rest.split(' ');
                let hex = words.next().and_then(|w| w.strip_prefix('#')).filter(|h| h.len() == 6);
                let rgb = hex.and_then(|h| u32::from_str_radix(h, 16).ok());
                let rgb = rgb.ok_or_else(|| format!("{}: {line}", path.display()))?;
                script.theme.colors.insert(name.as_str().into(), 0xff00_0000 | rgb);
                if let Some(material) = words.next() {
                    script.theme.materials.insert(name.into(), material.into());
                }
            }
            _ => {
                let value = if rest.is_empty() { Value::Null } else { parsed()? };
                let steps = if measuring { &mut script.measured } else { &mut script.setup };
                for _ in 0..times {
                    steps.push(Step { verb: verb.to_string(), name: name.clone(), value: value.clone() });
                }
            }
        }
    }
    Ok(script)
}

pub trait Measure {
    fn measure(&self, text: &Text, max_width: f64) -> TextSize;
    fn forget(&self, layout: u64);
}

pub type Texts = Option<Rc<dyn Measure>>;

struct App {
    names: Vec<String>,
    returns: HashMap<String, Value>,
    sources: Rc<RefCell<Vec<(String, u64)>>>,
    rows: Rc<RefCell<Vec<i64>>>,
    given: Rc<RefCell<Rc<[Value]>>>,
    read: Rc<Cell<u64>>,
    texts: Texts,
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
        self.read.set(self.read.get() + 1);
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
        self.read.set(self.read.get() + count);
        let rows = self.rows.borrow();
        let given = self.given.borrow();
        let numbers = (first..first + count).map(|i| rows.get(i as usize).copied().unwrap_or(-1));
        if given.is_empty() {
            return numbers.map(row).collect();
        }
        numbers.map(|n| given.get(n as usize).cloned().unwrap_or_default()).collect()
    }

    fn forget_text(&mut self, layout: u64) {
        if let Some(texts) = &self.texts {
            texts.forget(layout);
        }
    }

    fn measure_text(&mut self, text: &Text, max_width: f64) -> TextSize {
        if let Some(texts) = &self.texts {
            return texts.measure(text, max_width);
        }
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
    theme: Theme,
    view: View,
    now: f64,
    sources: Rc<RefCell<Vec<(String, u64)>>>,
    rows: Rc<RefCell<Vec<i64>>>,
    given: Rc<RefCell<Rc<[Value]>>>,
    read: Rc<Cell<u64>>,
    folder: PathBuf,
    long: Option<usize>,
    scrolled: f64,
    glide: Option<(u64, f64, f64)>,
    logic: Arc<Logic>,
    page: Vec<u8>,
    names: Vec<String>,
    returns: HashMap<String, Value>,
    size: Option<(f64, f64)>,
    closed: Counts,
    earlier: Vec<View>,
    texts: Texts,
    drawn: Option<Drawn>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub described: u64,
    pub measured: u64,
    pub texts: u64,
    pub rows: u64,
    pub read: u64,
}

impl Counts {
    fn with(self, work: Work) -> Counts {
        Counts {
            described: self.described + work.described,
            measured: self.measured + work.measured,
            texts: self.texts + work.texts,
            rows: self.rows + work.rows,
            read: self.read,
        }
    }
}

impl Sub for Counts {
    type Output = Counts;

    fn sub(self, before: Counts) -> Counts {
        Counts {
            described: self.described - before.described,
            measured: self.measured - before.measured,
            texts: self.texts - before.texts,
            rows: self.rows - before.rows,
            read: self.read - before.read,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Steps {
    pub median: u64,
    pub most: u64,
    pub longest: u64,
    pub at: usize,
}

impl Steps {
    pub(crate) fn of(rounds: &[Vec<u64>]) -> Steps {
        let count = rounds.iter().map(Vec::len).min().unwrap_or(0);
        let mut each: Vec<(u64, usize)> = (0..count)
            .map(|step| {
                let mut times: Vec<u64> = rounds.iter().map(|r| r[step]).collect();
                times.sort_unstable();
                (times[times.len() / 2], step)
            })
            .collect();
        each.sort_unstable();
        let Some(&(longest, at)) = each.last() else { return Steps::default() };
        Steps { median: each[count / 2].0, most: each[(count - 1) * 95 / 100].0, longest, at }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Ways {
    pub still: bool,
    pub reader: bool,
    pub stepped: bool,
    pub written: bool,
    pub right_to_left: bool,
}

pub struct Outcome {
    pub median: u128,
    pub steps: Steps,
    pub check: String,
    pub work: Counts,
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
        if let (Some(drawn), Some(drawing)) = (&mut self.drawn, self.view.drawing()) {
            drawn.update(drawing, self.view.layout(), self.view.animations());
        }
        while let Some(event) = self.view.next_event() {
            if let Event::Glide { id, speed, until } = event {
                self.glide = (speed != 0.0).then_some((id, speed, until));
            }
        }
    }

    fn glide(&mut self, (id, speed, until): (u64, f64, f64)) -> Result<(), String> {
        let drawing = self.view.drawing().ok_or("nothing drawn")?;
        let item = drawing.entries().iter().find(|e| e.id == id).ok_or("no list to glide")?.item;
        let extent = self.view.layout().and_then(|l| l.extent(item)).ok_or("the list doesn't scroll")?;
        let to = self.scrolled + speed * FRAME;
        let to = if speed < 0.0 { to.max(until) } else { to.min(until) };
        self.scrolled = to.clamp(extent.min, extent.max);
        let rest = until.clamp(extent.min, extent.max);
        self.view.scrolled(id, self.scrolled, rest);
        Ok(())
    }

    fn work(&self) -> Counts {
        Counts { read: self.read.get(), ..self.closed.with(self.view.work()) }
    }

    fn open(&mut self) -> Result<(), String> {
        let slots = self.view.slots().to_vec();
        let document = file::read(&self.page).map_err(|e| e.to_string())?;
        let app = App {
            names: self.names.clone(),
            returns: self.returns.clone(),
            sources: self.sources.clone(),
            rows: self.rows.clone(),
            given: self.given.clone(),
            read: self.read.clone(),
            texts: self.texts.clone(),
        };
        let mut view = View::drawn(self.logic.clone(), document, Box::new(app), self.theme.clone());
        if let Some((width, height)) = self.size {
            view.resize(width, height, 1.0);
        }
        for (slot, value) in slots.into_iter().enumerate() {
            view.set(slot, value);
        }
        self.closed = self.work();
        self.earlier.push(mem::replace(&mut self.view, view));
        self.drawn = self.drawn.take().map(|_| Drawn::default());
        Ok(())
    }

    fn play(&mut self, step: &Step) -> Result<(), String> {
        match step.verb.as_str() {
            "time" | "wait" => {
                let target = self.now + step.name.parse::<f64>().map_err(|_| format!("no time: {}", step.name))?;
                while let Some(glide) = self.glide.filter(|_| self.now + FRAME <= target) {
                    while self.view.next() <= self.now + FRAME {
                        let next = self.view.next();
                        self.update(next);
                    }
                    self.now += FRAME;
                    self.glide(glide)?;
                    self.update(self.now);
                }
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
                self.size = Some((width, height));
            }
            "open" => self.open()?,
            "long" => {
                let slot = self.view.slot(&step.name).ok_or_else(|| format!("no state: {}", step.name))?;
                let len = match step.value.as_list() {
                    Some([path, len]) => {
                        let path = self.folder.join(path.as_str().ok_or("no file")?);
                        let text = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                        let rows = json::read(&text, usize::MAX, 64, false);
                        let rows = rows.as_ref().and_then(Value::as_list).ok_or("the file isn't a list")?;
                        *self.given.borrow_mut() = rows.into();
                        len.as_int()
                    }
                    _ => step.value.as_int(),
                };
                let len = len.ok_or("no length")?;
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
            "append" => {
                let count = step.value.as_int().ok_or("no count")?;
                for _ in 0..count {
                    let mut rows = self.rows.borrow_mut();
                    let n = rows.len();
                    rows.push(n as i64);
                    drop(rows);
                    self.view.rows_changed(1, &[(n as u64, 0, 1)])?;
                }
            }
            "give" => {
                let n: usize = step.name.parse().map_err(|_| format!("no index: {}", step.name))?;
                let more = step.value.as_record().ok_or("no fields")?;
                let mut given = self.given.borrow_mut();
                if given.is_empty() {
                    *given = self.rows.borrow().iter().map(|&n| row(n)).collect();
                }
                let given = Rc::get_mut(&mut given).ok_or("the rows are read")?;
                let Some(Value::Record(old)) = given.get(n) else { return Err(format!("no row {n}")) };
                let kept = old.iter().filter(|(name, _)| more.get(name).is_none()).chain(more.iter());
                given[n] = Value::Record(Record::from_pairs(kept.map(|(name, value)| (name.clone(), value.clone()))));
                self.view.rows_changed(1, &[(n as u64, 1, 1)])?;
            }
            "move" => {
                let to = step.value.as_int().ok_or("no index")?;
                self.view.move_row(&step.name, to as u64)?;
                return Ok(());
            }
            "moved" => {
                let from: u64 = step.name.parse().map_err(|_| format!("no index: {}", step.name))?;
                let to = step.value.as_int().ok_or("no index")? as u64;
                let (lo, hi) = (from.min(to) as usize, from.max(to) as usize);
                let mut rows = self.rows.borrow_mut();
                if from < to {
                    rows[lo..=hi].rotate_left(1)
                } else {
                    rows[lo..=hi].rotate_right(1)
                }
                drop(rows);
                self.view.rows_changed(1, &[(from, 1, 0), (to, 0, 1)])?;
            }
            "scroll" | "scrollby" | "scrollup" => {
                let by: f64 = step.name.parse().map_err(|_| format!("no distance: {}", step.name))?;
                let drawing = self.view.drawing().ok_or("nothing drawn")?;
                let scroll = drawing.entries().iter().find(|e| drawing.look(e).kind == Kind::Scroll);
                let scroll = scroll.ok_or("nothing to scroll")?;
                self.scrolled = match step.verb.as_str() {
                    "scroll" => by,
                    "scrollby" => self.scrolled + by,
                    _ => self.view.layout().and_then(|l| l.position(scroll.item)).ok_or("no position")? - by,
                };
                self.view.scrolled(scroll.id, self.scrolled, self.scrolled);
            }
            "key" => {
                self.view.key(&Key {
                    name: &step.name,
                    modifiers: 0,
                    field: 0,
                    down: true,
                    repeats: false,
                    sends: false,
                })?;
                while self.view.needs_update() {
                    self.view.update(self.now);
                    while let Some(event) = self.view.next_event() {
                        if let Event::Scroll { id, to, .. } = event {
                            self.view.scrolled(id, to, to);
                        }
                    }
                }
                return Ok(());
            }
            "down" | "drag" | "up" => {
                let x = step.name.parse().map_err(|_| format!("no x: {}", step.name))?;
                let y = step.value.as_double().ok_or("no y")?;
                let action = match step.verb.as_str() {
                    "down" => DOWN,
                    "up" => UP,
                    _ => MOVE,
                };
                let pointer = Pointer {
                    action,
                    kind: MOUSE,
                    button: LEFT,
                    clicks: 1,
                    x,
                    y,
                    time: self.now,
                    ..Pointer::default()
                };
                self.view.pointer(&pointer);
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

pub fn libraries(root: &Path) -> Result<Libraries, String> {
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

pub fn time(
    root: &Path,
    libraries: &Libraries,
    script: &Script,
    rounds: usize,
    ways: Ways,
    texts: Texts,
) -> Result<Outcome, String> {
    let Ways { still, reader, stepped, written, right_to_left } = ways;
    let source = fs::read_to_string(root.join(&script.page)).map_err(|e| format!("{}: {e}", script.page))?;
    let options = Options {
        prelude: None,
        libraries,
        resolver: None,
        source_id: Some(&script.page),
        lints: false,
        pixels: false,
    };
    let mut document = compile(&source, &options).map_err(|e| format!("{}: {e}", script.page))?.document;
    if still {
        let kept =
            document.meta.iter().filter(|(k, _)| &***k != "structuralAnimation").map(|(k, v)| (k.clone(), v.clone()));
        document.meta = Record::from_pairs(kept.collect::<Vec<_>>());
    }
    let logic = Arc::new(Logic::prepare(&document));
    let names: Vec<String> = document.functions.iter().map(|f| f.to_string()).collect();
    let page = file::write(&document);
    let mut times = Vec::with_capacity(rounds);
    let mut steps = Vec::with_capacity(rounds);
    let mut check = String::new();
    let mut work = Counts::default();
    let mut theme = Theme { screen_reader: reader, ..script.theme.clone() };
    theme.right_to_left |= right_to_left;
    for round in 0..=rounds {
        let sources = Rc::new(RefCell::new(Vec::new()));
        let rows = Rc::new(RefCell::new(Vec::new()));
        let given = Rc::new(RefCell::new(Rc::from([])));
        let read = Rc::new(Cell::new(0));
        let app = App {
            names: names.clone(),
            returns: script.returns.clone(),
            sources: sources.clone(),
            rows: rows.clone(),
            given: given.clone(),
            read: read.clone(),
            texts: texts.clone(),
        };
        let mut view = View::drawn(logic.clone(), document.clone(), Box::new(app), theme.clone());
        if still && let Some(slot) = view.slot("animated") {
            view.set(slot, Value::Bool(false));
        }
        let mut run = Run {
            view,
            now: START,
            sources,
            rows,
            given,
            read,
            folder: root.to_path_buf(),
            long: None,
            scrolled: 0.0,
            glide: None,
            logic: logic.clone(),
            page: page.clone(),
            names: names.clone(),
            returns: script.returns.clone(),
            size: None,
            closed: Counts::default(),
            earlier: Vec::new(),
            texts: texts.clone(),
            theme: theme.clone(),
            drawn: written.then(Drawn::default),
        };
        run.update(START);
        for step in &script.setup {
            run.play(step)?;
        }
        let before = run.work();
        let mut each = Vec::with_capacity(if stepped { script.runs * script.measured.len() } else { 0 });
        let start = Instant::now();
        for _ in 0..script.runs {
            for step in &script.measured {
                if stepped {
                    let start = Instant::now();
                    run.play(step)?;
                    each.push(start.elapsed().as_nanos() as u64);
                } else {
                    run.play(step)?;
                }
            }
        }
        let elapsed = start.elapsed().as_nanos();
        if round == 0 {
            work = run.work() - before;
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
            steps.push(each);
        }
    }
    times.sort_unstable();
    let median = times.get(times.len() / 2).copied().unwrap_or(0);
    Ok(Outcome { median, steps: Steps::of(&steps), check, work })
}
