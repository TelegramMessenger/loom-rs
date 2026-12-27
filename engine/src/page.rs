use std::sync::Arc;

use loom_page::view::Logic;
use loom_page::{Value, file};

use crate::ffi::views::*;

#[derive(Default)]
pub(crate) struct Storage {
    strings: Vec<Box<str>>,
    items: Vec<Box<[LoomValue]>>,
    fields: Vec<Box<[LoomField]>>,
}

impl Storage {
    pub(crate) fn clear(&mut self) {
        self.strings.clear();
        self.items.clear();
        self.fields.clear();
    }

    pub(crate) fn string(&mut self, text: &str) -> LoomString {
        let owned: Box<str> = text.into();
        let string = LoomString { data: owned.as_ptr().cast(), size: owned.len() };
        self.strings.push(owned);
        string
    }

    pub(crate) fn value(&mut self, value: &Value) -> LoomValue {
        match value {
            Value::Null => LoomValue { kind: LOOM_VALUE_NONE, as_: LoomValueAs { integer: 0 } },
            Value::Bool(b) => LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: *b } },
            Value::Int(i) => LoomValue { kind: LOOM_VALUE_INT, as_: LoomValueAs { integer: *i } },
            Value::Double(d) => LoomValue { kind: LOOM_VALUE_NUMBER, as_: LoomValueAs { number: *d } },
            Value::String(s) => LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: self.string(s) } },
            Value::List(list) => {
                let items: Box<[LoomValue]> = list.iter().map(|v| self.value(v)).collect();
                let as_ = LoomValueAs { items: LoomValueItems { data: items.as_ptr(), size: items.len() } };
                self.items.push(items);
                LoomValue { kind: LOOM_VALUE_ITEMS, as_ }
            }
            Value::Record(record) => {
                let fields: Box<[LoomField]> =
                    record.iter().map(|(k, v)| LoomField { name: self.string(k), value: self.value(v) }).collect();
                let as_ = LoomValueAs { record: LoomValueRecord { data: fields.as_ptr(), size: fields.len() } };
                self.fields.push(fields);
                LoomValue { kind: LOOM_VALUE_RECORD, as_ }
            }
            Value::LongList(l) => LoomValue {
                kind: LOOM_VALUE_LONG_LIST,
                as_: LoomValueAs { long_list: LoomValueLongList { id: l.id, size: l.len } },
            },
        }
    }
}

pub struct Page {
    name: Box<str>,
    bytes: Box<[u8]>,
    logic: Arc<Logic>,
    meta: Vec<(Box<str>, LoomValue)>,
    _storage: Storage,
}

unsafe impl Send for Page {}
unsafe impl Sync for Page {}

impl Page {
    pub fn load(bytes: &[u8], name: &str) -> Result<Page, String> {
        let document = file::read(bytes).map_err(|e| e.to_string())?;
        let mut storage = Storage::default();
        let meta = document.meta.iter().map(|(k, v)| (Box::from(&**k), storage.value(v))).collect();
        let logic = Arc::new(Logic::prepare(&document));
        Ok(Page { name: name.into(), bytes: bytes.into(), logic, meta, _storage: storage })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn about(&self, error: &str) -> String {
        if self.name.is_empty() { error.to_owned() } else { format!("{}: {error}", self.name) }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn logic(&self) -> Arc<Logic> {
        self.logic.clone()
    }

    pub fn logic_of(&self) -> &Arc<Logic> {
        &self.logic
    }

    pub fn meta(&self, name: &[u8]) -> Option<LoomValue> {
        self.meta.iter().find(|(k, _)| k.as_bytes() == name).map(|(_, v)| *v)
    }
}

#[cfg(feature = "compiler")]
pub struct Sources {
    pub source: String,
    pub name: String,
    pub prelude: String,
    pub libraries: Vec<String>,
    pub modules: bool,
    pub pixels: bool,
}

#[cfg(feature = "compiler")]
pub type Found = Result<(String, String), String>;

#[cfg(feature = "compiler")]
const STACK: usize = if usize::BITS == 32 { 128 << 20 } else { 256 << 20 };

#[cfg(feature = "compiler")]
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(feature = "compiler")]
thread_local! {
    static COMPILING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(feature = "compiler")]
pub fn compiling() -> bool {
    COMPILING.get()
}

#[cfg(feature = "compiler")]
pub fn compile(sources: Sources, module: &mut dyn FnMut(&str, &str) -> Found) -> Result<Vec<u8>, String> {
    use std::sync::{PoisonError, mpsc};

    COMPILING.set(true);
    let alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let (ask, asked) = mpsc::channel::<(String, String)>();
    let (answer, answers) = mpsc::channel::<Found>();
    let worker = std::thread::Builder::new().stack_size(STACK).spawn(move || work(sources, ask, answers));
    let outcome = match worker {
        Ok(worker) => {
            for (path, from) in asked {
                if answer.send(module(&path, &from)).is_err() {
                    break;
                }
            }
            worker.join().unwrap_or_else(|_| Err("the compiler stopped".to_string()))
        }
        Err(error) => Err(error.to_string()),
    };
    drop(alone);
    COMPILING.set(false);
    outcome
}

#[cfg(feature = "compiler")]
fn work(
    sources: Sources,
    ask: std::sync::mpsc::Sender<(String, String)>,
    answers: std::sync::mpsc::Receiver<Found>,
) -> Result<Vec<u8>, String> {
    use loom_compiler::libraries::{Libraries, Library};
    use loom_compiler::{CompileError, ModuleSource, Options, Prelude, compile};

    let mut libraries = Libraries::standard();
    for (k, library) in sources.libraries.iter().enumerate() {
        if !library.trim().is_empty() {
            libraries.declare(Library::from_json(library).map_err(|e| format!("library {k}: {e}"))?);
        }
    }
    let prelude = match sources.prelude.trim() {
        "" => None,
        _ => Some(
            Prelude::parse(&sources.prelude)
                .map_err(|e| format!("the prelude:{}:{} {}", e.line, e.column, e.message))?,
        ),
    };
    let resolve = |path: &str, from: Option<&str>| -> Result<ModuleSource, String> {
        ask.send((path.to_owned(), from.unwrap_or("").to_owned())).map_err(|e| e.to_string())?;
        let (id, text) = answers.recv().map_err(|e| e.to_string())??;
        Ok(ModuleSource { id, text })
    };
    let name = (!sources.name.is_empty()).then_some(sources.name.as_str());
    let options = Options {
        prelude: prelude.as_ref(),
        libraries: &libraries,
        resolver: if sources.modules { Some(&resolve) } else { None },
        source_id: name,
        lints: false,
        pixels: sources.pixels,
    };
    let compiled = compile(&sources.source, &options);
    let file_of = |e: &CompileError| if e.in_prelude { Some("the prelude".to_owned()) } else { e.file.clone() };
    compiled.map(|c| file::write(&c.document)).map_err(|e| match file_of(&e).as_deref().or(name) {
        Some(file) => format!("{file}:{}:{} {}", e.line, e.column, e.message),
        None => format!("{}:{} {}", e.line, e.column, e.message),
    })
}
