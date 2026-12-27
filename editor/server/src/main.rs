mod answers;
mod check;
mod message;
mod names;
mod next;
mod project;
mod words;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use loom_compiler::next::check::told_once;
use loom_compiler::next::is_converted;
use loom_page::{Record, Value};

use answers::{Around, Item};
use check::Mistake;
use message::{list, number, record, text};
use project::{Files, key, path_of, uri_of};

const STACK: usize = 256 << 20;
const INVALID_REQUEST: i64 = -32600;
const UNKNOWN_METHOD: i64 = -32601;

#[derive(Default)]
struct Server {
    files: Files,
    addresses: HashMap<PathBuf, String>,
    mistakes: HashMap<PathBuf, BTreeMap<PathBuf, Vec<Mistake>>>,
    shown: BTreeSet<PathBuf>,
    unchecked: BTreeSet<PathBuf>,
    stopping: bool,
}

struct Lines {
    units: Vec<u16>,
    starts: Vec<usize>,
}

impl Lines {
    fn new(text: &str) -> Lines {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut starts = vec![0];
        for (i, unit) in units.iter().enumerate() {
            let next = units.get(i + 1);
            if *unit == b'\n' as u16 || *unit == b'\r' as u16 && next != Some(&(b'\n' as u16)) {
                starts.push(i + 1);
            }
        }
        Lines { units, starts }
    }

    fn offset(&self, line: usize, character: usize) -> usize {
        let Some(start) = self.starts.get(line) else { return self.units.len() };
        let end = self.starts.get(line + 1).copied().unwrap_or(self.units.len());
        (start + character).min(end)
    }

    fn word_start(&self, offset: usize) -> usize {
        let in_word =
            |unit: &&u16| char::from_u32(u32::from(**unit)).is_none_or(|c| c.is_alphanumeric() || c == '_' || c == '@');
        offset - self.units[..offset].iter().rev().take_while(in_word).count()
    }

    fn position(&self, offset: usize) -> Value {
        let line = self.starts.partition_point(|s| *s <= offset) - 1;
        place(line, offset - self.starts[line])
    }

    fn range(&self, start: u64, end: u64) -> Value {
        record([("start", self.position(start as usize)), ("end", self.position(end as usize))])
    }
}

fn place(line: usize, character: usize) -> Value {
    record([("line", number(line)), ("character", number(character))])
}

fn between(start: (usize, usize), end: (usize, usize)) -> Value {
    record([("start", place(start.0, start.1)), ("end", place(end.0, end.1))])
}

fn field<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(value, |value, name| value.as_record()?.get(name))
}

impl Server {
    fn path(&mut self, parameters: &Value) -> Option<PathBuf> {
        let uri = field(parameters, &["textDocument", "uri"])?.as_str()?;
        let path = path_of(uri)?;
        self.addresses.insert(key(&path), uri.to_owned());
        Some(path)
    }

    fn address(&self, path: &Path) -> String {
        self.addresses.get(&key(path)).cloned().unwrap_or_else(|| uri_of(path))
    }

    fn check_all(&mut self) {
        self.unchecked.extend(self.files.open.keys().cloned());
    }

    fn notified(&mut self, method: &str, parameters: &Value) {
        match method {
            "textDocument/didOpen" | "textDocument/didChange" => {
                let opened = field(parameters, &["textDocument", "text"]);
                let changes = field(parameters, &["contentChanges"]).and_then(Value::as_list);
                let changed = changes.and_then(<[Value]>::last).and_then(|c| field(c, &["text"]));
                if let (Some(path), Some(text)) = (self.path(parameters), opened.or(changed).and_then(Value::as_str)) {
                    self.files.open.insert(key(&path), text.to_owned());
                    self.check_all();
                }
            }
            "textDocument/didClose" => {
                if let Some(path) = self.path(parameters) {
                    self.files.open.remove(&key(&path));
                    self.mistakes.remove(&key(&path));
                    self.check_all();
                    if self.files.open.is_empty() {
                        self.show();
                    }
                }
            }
            "textDocument/didSave" | "workspace/didChangeWatchedFiles" => self.check_all(),
            _ => {}
        }
    }

    fn check_one(&mut self) {
        if let Some(path) = self.unchecked.pop_first()
            && let Some(source) = self.files.open.get(&path)
        {
            let place = self.addresses.get(&path).and_then(|uri| path_of(uri)).unwrap_or_else(|| path.clone());
            let project = self.files.project(&place);
            let mut found: BTreeMap<PathBuf, Vec<Mistake>> = BTreeMap::new();
            for mistake in check::check(&self.files, &project, &place, source) {
                found.entry(key(&mistake.path)).or_default().push(mistake);
            }
            self.mistakes.insert(path, found);
        }
        if self.unchecked.is_empty() {
            self.show();
        }
    }

    fn show(&mut self) {
        let mut all: BTreeMap<PathBuf, Vec<&Mistake>> = BTreeMap::new();
        let place = |one: &Mistake| (one.start, one.end, one.warning);
        for path in self.shown.iter().chain(self.files.open.keys()) {
            all.entry(path.clone()).or_default();
        }
        for (path, mistakes) in self.mistakes.values().flatten() {
            let own = all.entry(path.clone()).or_default();
            for mistake in mistakes {
                let same = own
                    .iter_mut()
                    .filter(|one| place(one) == place(mistake) && one.notes == mistake.notes)
                    .find_map(|known| {
                        let kept = told_once(&known.message, &mistake.message)?;
                        Some((kept == mistake.message, known))
                    });
                match same {
                    Some((true, known)) => *known = mistake,
                    Some((false, _)) => {}
                    None => own.push(mistake),
                }
            }
        }
        for (path, mistakes) in &all {
            let uri = self.address(mistakes.first().map_or(path, |m| &m.path));
            let shown = |m: &&Mistake| {
                let severity = number(if m.warning { 2 } else { 1 });
                let mut parts = vec![
                    ("range", between(m.start, m.end)),
                    ("severity", severity),
                    ("source", text("loom")),
                    ("message", text(&m.message)),
                ];
                if !m.notes.is_empty() {
                    let notes = m.notes.iter().map(|note| {
                        let uri = text(&self.address(&note.path));
                        let location = record([("uri", uri), ("range", between(note.start, note.end))]);
                        record([("location", location), ("message", text(&note.message))])
                    });
                    parts.push(("relatedInformation", list(notes.collect())));
                }
                record(parts)
            };
            let diagnostics = list(mistakes.iter().map(shown).collect());
            let parameters = record([("uri", text(&uri)), ("diagnostics", diagnostics)]);
            send(&[("method", text("textDocument/publishDiagnostics")), ("params", parameters)]);
        }
        self.shown = all.into_iter().filter(|(_, m)| !m.is_empty()).map(|(path, _)| path).collect();
    }

    fn asked(&mut self, method: &str, parameters: &Value) -> Result<Value, (i64, String)> {
        match method {
            "initialize" => {
                let on = || Value::Bool(true);
                let characters = list([".", "$", "\"", "("].map(text).to_vec());
                let sync = record([("openClose", on()), ("change", number(1)), ("save", on())]);
                let capabilities = record([
                    ("positionEncoding", text("utf-16")),
                    ("textDocumentSync", sync),
                    ("completionProvider", record([("triggerCharacters", characters)])),
                    ("hoverProvider", on()),
                    ("definitionProvider", on()),
                ]);
                let about = record([("name", text("loom-server")), ("version", text(env!("CARGO_PKG_VERSION")))]);
                Ok(record([("capabilities", capabilities), ("serverInfo", about)]))
            }
            "shutdown" => {
                self.stopping = true;
                Ok(Value::Null)
            }
            "textDocument/completion" | "textDocument/hover" | "textDocument/definition" => {
                Ok(self.about_place(method, parameters).unwrap_or_default())
            }
            _ => Err((UNKNOWN_METHOD, format!("{method} isn't supported"))),
        }
    }

    fn about_place(&mut self, method: &str, parameters: &Value) -> Option<Value> {
        let path = self.path(parameters)?;
        let source = self.files.read(&path)?;
        let at = |name: &str| field(parameters, &["position", name])?.as_int().map(|v| v.max(0) as usize);
        let lines = Lines::new(&source);
        let offset = lines.offset(at("line")?, at("character")?);
        let project = self.files.project(&path);
        let at = offset as u64;
        if is_converted(&source) {
            let around = next::Around::new(&self.files, &path, &source, &project);
            return match method {
                "textDocument/completion" => {
                    let (start, items) = around.complete(at);
                    Some(completed(&lines, start, at, items))
                }
                "textDocument/hover" => around.hover(at).map(|found| hovered(&lines, found)),
                _ => self.defined(around.definition(at)?),
            };
        }
        let around = Around::new(&self.files, &path, &source, &project);
        match method {
            "textDocument/completion" => {
                let start = lines.word_start(offset) as u64;
                Some(completed(&lines, start, at, around.complete(at)))
            }
            "textDocument/hover" => around.hover(at).map(|found| hovered(&lines, found)),
            _ => self.defined(around.definition(at)?),
        }
    }

    fn defined(&self, (there, start, end): (PathBuf, u64, u64)) -> Option<Value> {
        let lines = Lines::new(&self.files.read(&there)?);
        Some(record([("uri", text(&self.address(&there))), ("range", lines.range(start, end))]))
    }

    fn handle(&mut self, message: &Value) -> Option<bool> {
        let method = field(message, &["method"]).and_then(Value::as_str)?;
        let nothing = Value::Null;
        let parameters = field(message, &["params"]).unwrap_or(&nothing);
        let Some(id) = field(message, &["id"]) else {
            if method == "exit" {
                return Some(self.stopping);
            }
            self.notified(method, parameters);
            return None;
        };
        let answer = if self.stopping && method != "shutdown" {
            Err((INVALID_REQUEST, "the server is stopping".to_owned()))
        } else {
            self.asked(method, parameters)
        };
        match answer {
            Ok(result) => send(&[("id", id.clone()), ("result", result)]),
            Err((code, why)) => {
                let error = record([("code", Value::Int(code)), ("message", text(&why))]);
                send(&[("id", id.clone()), ("error", error)]);
            }
        }
        None
    }

    fn run(&mut self, messages: &Receiver<Vec<u8>>) -> bool {
        loop {
            let next = if self.unchecked.is_empty() {
                messages.recv().map_err(|_| TryRecvError::Disconnected)
            } else {
                messages.try_recv()
            };
            match next {
                Ok(bytes) => {
                    if let Some(message) = message::parse(&bytes)
                        && let Some(orderly) = self.handle(&message)
                    {
                        return orderly;
                    }
                }
                Err(TryRecvError::Empty) => self.check_one(),
                Err(TryRecvError::Disconnected) => return self.stopping,
            }
        }
    }
}

fn completed(lines: &Lines, start: u64, end: u64, items: Vec<Item>) -> Value {
    let range = lines.range(start, end);
    let shown = |(order, item): (usize, Item)| {
        let edit = record([("range", range.clone()), ("newText", text(&item.label))]);
        let mut parts = vec![
            ("label", text(&item.label)),
            ("kind", number(item.icon as usize)),
            ("sortText", text(&format!("{order:05}"))),
            ("textEdit", edit),
        ];
        if let Some(name) = item.label.strip_prefix('.') {
            parts.push(("filterText", text(name)));
        }
        if !item.detail.is_empty() {
            parts.push(("detail", text(&item.detail)));
        }
        if !item.notes.is_empty() {
            parts.push(("documentation", text(&item.notes)));
        }
        record(parts)
    };
    list(items.into_iter().enumerate().map(shown).collect())
}

fn hovered(lines: &Lines, (words, start, end): (String, u64, u64)) -> Value {
    let contents = record([("kind", text("markdown")), ("value", text(&words))]);
    record([("contents", contents), ("range", lines.range(start, end))])
}

fn send(parts: &[(&'static str, Value)]) {
    let mut message = Record::empty();
    message.set("jsonrpc", text("2.0"));
    for (name, value) in parts {
        message.set(name, value.clone());
    }
    let body = message::encode(&Value::Record(message));
    let mut out = io::stdout().lock();
    let written = write!(out, "Content-Length: {}\r\n\r\n{body}", body.len()).and_then(|()| out.flush());
    if written.is_err() {
        std::process::exit(1);
    }
}

fn main() -> ExitCode {
    let (sender, messages) = mpsc::channel();
    thread::spawn(move || {
        let mut input = BufReader::new(io::stdin());
        while let Some(bytes) = message::read(&mut input) {
            if sender.send(bytes).is_err() {
                return;
            }
        }
    });
    let server = thread::Builder::new().stack_size(STACK).spawn(move || Server::default().run(&messages));
    let orderly = server.expect("the server's thread starts").join().unwrap_or(false);
    if orderly { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_count_utf16() {
        let lines = Lines::new("a\r\n😀b\rc\n");
        assert_eq!(lines.offset(1, 2), 5);
        assert_eq!(lines.position(5), place(1, 2));
        assert_eq!(lines.position(7), place(2, 0));
        assert_eq!((lines.offset(0, 99), lines.offset(9, 0)), (3, 9));
    }
}
