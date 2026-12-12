use core::ptr;
use std::cell::{Cell, UnsafeCell};
use std::ops::{Deref, DerefMut};
use std::rc::Rc;
use std::sync::Arc;
use std::thread::{self, ThreadId};

use loom_page::host::Host;
use loom_page::limits::{COLLECTION_ITEMS, STRING_BYTES, VALUE_DEPTH, VALUE_NODES};
use loom_page::view::{Event, Logic, View};
use loom_page::{Record, Value, file};

use crate::ffi::*;
use crate::page::{Page, Storage};

const STANDARD: [&str; 11] =
    ["audio", "events", "format", "g3d", "haptic", "journal", "motion", "p2d", "scroll", "text", "time"];
const NO_FUNCTION: u32 = u32::MAX;

pub struct Shell {
    thread: ThreadId,
    busy: Cell<bool>,
    handle: UnsafeCell<Handle>,
}

pub struct Guard<'a>(&'a Shell);

impl Shell {
    pub fn new(handle: Handle) -> Shell {
        Shell { thread: thread::current().id(), busy: Cell::new(false), handle: UnsafeCell::new(handle) }
    }

    pub fn is_home(&self) -> bool {
        self.thread == thread::current().id()
    }

    pub fn can_free(&self) -> bool {
        self.is_home() && !self.busy.get()
    }

    pub fn enter(&self) -> Option<Guard<'_>> {
        if self.busy.replace(true) {
            return None;
        }
        Some(Guard(self))
    }
}

impl Deref for Guard<'_> {
    type Target = Handle;

    fn deref(&self) -> &Handle {
        unsafe { &*self.0.handle.get() }
    }
}

impl DerefMut for Guard<'_> {
    fn deref_mut(&mut self) -> &mut Handle {
        unsafe { &mut *self.0.handle.get() }
    }
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.0.busy.set(false);
    }
}

pub struct Answer {
    pub value: Option<Value>,
}

struct AppHost {
    app: LoomApp,
    functions: Box<[u32]>,
    storage: Storage,
}

impl AppHost {
    fn function(&self, function: u32) -> Option<u32> {
        self.functions.get(function as usize).copied().filter(|&f| f != NO_FUNCTION)
    }

    fn arguments(&mut self, args: &[Value]) -> Vec<LoomValue> {
        self.storage.clear();
        args.iter().map(|a| self.storage.value(a)).collect()
    }
}

impl Host for AppHost {
    fn subscribe(&mut self, subscription: u64, function: u32, args: &[Value]) -> Option<Value> {
        let to = self.function(function)?;
        let subscribe = self.app.subscribe?;
        let values = self.arguments(args);
        let mut answer = Answer { value: None };
        let out = ptr::from_mut(&mut answer).cast::<LoomAnswer>();
        unsafe { subscribe(self.app.context, subscription, to, values.as_ptr(), values.len(), out) };
        self.storage.clear();
        answer.value
    }

    fn unsubscribe(&mut self, subscription: u64) {
        if let Some(unsubscribe) = self.app.unsubscribe {
            unsafe { unsubscribe(self.app.context, subscription) };
        }
    }
}

pub struct Handle {
    view: View,
    app: LoomApp,
    functions: Box<[u32]>,
    event: LoomEvent,
    update: LoomUpdate,
    storage: Storage,
    _logic: Arc<Logic>,
}

unsafe fn text<'a>(s: LoomString) -> Option<&'a str> {
    let bytes: &[u8] = if s.size == 0 {
        &[]
    } else if s.data.is_null() {
        return None;
    } else {
        unsafe { core::slice::from_raw_parts(s.data.cast(), s.size) }
    };
    core::str::from_utf8(bytes).ok()
}

unsafe fn value(v: &LoomValue, nodes: &mut usize, depth: usize) -> Option<Value> {
    *nodes = nodes.checked_sub(1)?;
    Some(match v.kind {
        LOOM_VALUE_NONE => Value::Null,
        LOOM_VALUE_BOOL => Value::Bool(unsafe { v.as_.boolean }),
        LOOM_VALUE_INT => Value::Int(unsafe { v.as_.integer }),
        LOOM_VALUE_NUMBER => Value::Double(unsafe { v.as_.number }),
        LOOM_VALUE_STRING => {
            let s = unsafe { text(v.as_.string) }?;
            if s.len() > STRING_BYTES {
                return None;
            }
            Value::String(Rc::from(s))
        }
        LOOM_VALUE_ITEMS => {
            let items = unsafe { v.as_.items };
            if depth >= VALUE_DEPTH || items.size > COLLECTION_ITEMS || (items.size > 0 && items.data.is_null()) {
                return None;
            }
            let items =
                if items.size == 0 { &[] } else { unsafe { core::slice::from_raw_parts(items.data, items.size) } };
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(unsafe { value(item, nodes, depth + 1) }?);
            }
            Value::list(out)
        }
        LOOM_VALUE_RECORD => {
            let fields = unsafe { v.as_.record };
            if depth >= VALUE_DEPTH || fields.size > COLLECTION_ITEMS || (fields.size > 0 && fields.data.is_null()) {
                return None;
            }
            let fields =
                if fields.size == 0 { &[] } else { unsafe { core::slice::from_raw_parts(fields.data, fields.size) } };
            let mut out = Vec::with_capacity(fields.len());
            for field in fields {
                let name: Rc<str> = Rc::from(unsafe { text(field.name) }?);
                out.push((name, unsafe { value(&field.value, nodes, depth + 1) }?));
            }
            Value::Record(Record::from_pairs(out))
        }
        _ => return None,
    })
}

pub unsafe fn from_app(v: *const LoomValue) -> Option<Value> {
    if v.is_null() {
        return Some(Value::Null);
    }
    let mut nodes = VALUE_NODES;
    unsafe { value(&*v, &mut nodes, 0) }
}

pub unsafe fn arguments(values: *const LoomValue, count: usize) -> Option<Vec<Value>> {
    if count == 0 {
        return Some(Vec::new());
    }
    if values.is_null() || count > COLLECTION_ITEMS {
        return None;
    }
    let mut nodes = VALUE_NODES;
    let values = unsafe { core::slice::from_raw_parts(values, count) };
    values.iter().map(|v| unsafe { value(v, &mut nodes, 1) }).collect()
}

fn empty_update() -> LoomUpdate {
    LoomUpdate {
        items: core::ptr::null(),
        item_count: 0,
        changes: core::ptr::null(),
        change_count: 0,
        removed: core::ptr::null(),
        removed_count: 0,
        spoken: core::ptr::null(),
        spoken_count: 0,
        next: f64::INFINITY,
        moving_until: f64::NEG_INFINITY,
        cursor: LOOM_CURSOR_ARROW,
        focused: 0,
        tooltip_item: 0,
        tooltip: LoomString { data: "".as_ptr().cast(), size: 0 },
    }
}

fn empty_event() -> LoomEvent {
    LoomEvent {
        kind: LOOM_EVENT_NAMED,
        function: 0,
        call: 0,
        name: LoomString { data: "".as_ptr().cast(), size: 0 },
        arguments: core::ptr::null(),
        argument_count: 0,
        item: 0,
        to: 0.0,
        duration: 0.0,
        curve: LoomCurve { kind: 0, values: [0.0; 4] },
    }
}

impl Handle {
    pub unsafe fn create(page: &Page, app: &LoomApp) -> Result<Handle, (LoomStatus, String)> {
        let offered: Vec<&str> = if app.function_count == 0 {
            Vec::new()
        } else if app.functions.is_null() {
            return Err((LOOM_BAD_CALL, "no functions".into()));
        } else {
            let names = unsafe { core::slice::from_raw_parts(app.functions, app.function_count) };
            names
                .iter()
                .map(|n| unsafe { text(*n) })
                .collect::<Option<_>>()
                .ok_or((LOOM_BAD_CALL, "a function's name isn't UTF-8".to_string()))?
        };
        let document = file::read(page.bytes()).map_err(|e| (LOOM_BAD_PAGE, e.to_string()))?;
        let mut functions = Vec::with_capacity(document.functions.len());
        for name in &document.functions {
            match offered.iter().position(|o| *o == &**name) {
                Some(i) => functions.push(i as u32),
                None if STANDARD.iter().any(|l| name.split_once('.').is_some_and(|(library, _)| library == *l)) => {
                    functions.push(NO_FUNCTION)
                }
                None => return Err((LOOM_BAD_PAGE, format!("the page uses {name}, which the app doesn't have"))),
            }
        }
        let logic = page.logic();
        let app = LoomApp { functions: core::ptr::null(), function_count: 0, ..*app };
        let functions: Box<[u32]> = functions.into();
        let mut view = View::new(logic.clone(), document);
        view.set_host(Box::new(AppHost { app, functions: functions.clone(), storage: Storage::default() }));
        Ok(Handle {
            view,
            app,
            functions,
            event: empty_event(),
            update: empty_update(),
            storage: Storage::default(),
            _logic: logic,
        })
    }

    pub fn app(&self) -> LoomApp {
        LoomApp { ..self.app }
    }

    pub fn needs_update(&self) -> bool {
        self.view.needs_update()
    }

    pub fn update(&mut self, now: f64) -> *const LoomUpdate {
        self.view.update(now);
        self.view.take_animation();
        self.update = LoomUpdate { next: self.view.next(), moving_until: f64::NEG_INFINITY, ..empty_update() };
        &self.update
    }

    pub fn answer(&mut self, call: u64, result: Result<Value, Value>) {
        self.view.answer(call, result);
    }

    pub fn deliver(&mut self, subscription: u64, value: Value) {
        self.view.deliver(subscription, value);
    }

    pub fn send(&mut self, name: &str, args: &[Value]) {
        self.view.send(name, args);
    }

    pub fn set(&mut self, name: &str, value: Value) -> bool {
        let Some(slot) = self.view.slot(name) else { return false };
        self.view.set(slot, value);
        true
    }

    pub fn next_event(&mut self) -> *const LoomEvent {
        self.storage.clear();
        loop {
            let Some(event) = self.view.next_event() else { return core::ptr::null() };
            let mut out = empty_event();
            let args = match event {
                Event::Call { function, args } => {
                    let Some(&to) = self.functions.get(function as usize).filter(|&&f| f != NO_FUNCTION) else {
                        continue;
                    };
                    out.kind = LOOM_EVENT_CALL;
                    out.function = to;
                    args
                }
                Event::Named { name, args } => {
                    out.kind = LOOM_EVENT_NAMED;
                    out.name = self.storage.string(&name);
                    args
                }
                Event::Await { call, function, args } => {
                    let Some(&to) = self.functions.get(function as usize).filter(|&&f| f != NO_FUNCTION) else {
                        continue;
                    };
                    out.kind = LOOM_EVENT_CALL;
                    out.function = to;
                    out.call = call;
                    args
                }
                Event::Cancel { call, function } => {
                    let Some(&to) = self.functions.get(function as usize).filter(|&&f| f != NO_FUNCTION) else {
                        continue;
                    };
                    out.kind = LOOM_EVENT_CANCEL;
                    out.function = to;
                    out.call = call;
                    Vec::new()
                }
            };
            let items = self.storage.value(&Value::list(args));
            unsafe {
                out.arguments = items.as_.items.data;
                out.argument_count = items.as_.items.size;
            }
            self.event = out;
            return &self.event;
        }
    }
}
