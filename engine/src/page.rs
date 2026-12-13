use std::sync::Arc;

use loom_page::view::Logic;
use loom_page::{Value, file};

use crate::ffi::*;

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
    bytes: Box<[u8]>,
    logic: Arc<Logic>,
    meta: Vec<(Box<str>, LoomValue)>,
    _storage: Storage,
}

unsafe impl Send for Page {}
unsafe impl Sync for Page {}

impl Page {
    pub fn load(bytes: &[u8]) -> Result<Page, String> {
        let document = file::read(bytes).map_err(|e| e.to_string())?;
        let mut storage = Storage::default();
        let meta = document.meta.iter().map(|(k, v)| (Box::from(&**k), storage.value(v))).collect();
        let logic = Arc::new(Logic::prepare(&document));
        Ok(Page { bytes: bytes.into(), logic, meta, _storage: storage })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn logic(&self) -> Arc<Logic> {
        self.logic.clone()
    }

    pub fn meta(&self, name: &[u8]) -> Option<LoomValue> {
        self.meta.iter().find(|(k, _)| k.as_bytes() == name).map(|(_, v)| *v)
    }
}

#[cfg(feature = "compiler")]
pub fn compile(source: &[u8], library: &[u8]) -> Result<Vec<u8>, String> {
    use loom_compiler::libraries::{Libraries, Library};
    use loom_compiler::{Options, compile};

    let source = std::str::from_utf8(source).map_err(|_| "the page isn't UTF-8".to_string())?.to_owned();
    let library = std::str::from_utf8(library).map_err(|_| "the library isn't UTF-8".to_string())?.to_owned();
    let work = move || {
        let mut libraries = Libraries::standard();
        if !library.trim().is_empty() {
            libraries.declare(Library::from_json(&library).map_err(|e| format!("the library: {e}"))?);
        }
        let options = Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false };
        compile(&source, &options)
            .map(|c| file::write(&c.document))
            .map_err(|e| format!("{}:{} {}", e.line, e.column, e.message))
    };
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(work)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "the compiler stopped".to_string())?
}
