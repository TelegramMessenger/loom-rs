use core::fmt::Write;
use core::mem::{self, ManuallyDrop, MaybeUninit};
use core::{ptr, slice};
use std::cell::{Cell, RefCell, UnsafeCell};
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::thread::{self, ThreadId};

use loom_page::curve::Curve;
use loom_page::drawing::{self, Look, Text};
use loom_page::faults::{Fault, FaultKind, Stops};
use loom_page::host::{DateStyle, Format, Host, RowPlace};
use loom_page::keys::{Key, Taken};
use loom_page::layout::{Motion, Rect, TextSize};
use loom_page::limits::{COLLECTION_ITEMS, LONG_LIST_ROWS, STRING_BYTES, VALUE_DEPTH, VALUE_NODES};
use loom_page::look::{ENVIRONMENT_SLOT, Theme};
use loom_page::motion::Flight;
use loom_page::pointer::Pointer;
use loom_page::view::{Act, Crossing, Event, Goer, Logic, To, View};
use loom_page::{Document, LongList, Record, Value, file};

use crate::drawn::{self, Drawn, ForPort, Shared, Sheet};
use crate::ffi::views::*;
use crate::frame::Picture;
use crate::page::{Page, Storage};
use crate::panics::trip;
use crate::spoken::Said;

const STANDARD: [&str; 11] =
    ["audio", "events", "format", "g3d", "haptic", "journal", "motion", "p2d", "scroll", "text", "time"];
const ENGINE: [&str; 3] = ["ui.pass", "ui.focus", "ui.returnFocus"];
const NO_FUNCTION: u32 = u32::MAX;

pub struct Shell {
    thread: ThreadId,
    busy: Cell<bool>,
    failure: RefCell<Option<Box<str>>>,
    made: Cell<bool>,
    handle: UnsafeCell<MaybeUninit<Handle>>,
}

pub struct Guard<'a>(&'a Shell);

impl Shell {
    pub fn open(make: impl FnOnce(*mut LoomView) -> Result<Handle, Refusal>) -> Result<*mut LoomView, Refusal> {
        let opening = Opening(Box::into_raw(Box::new(Shell {
            thread: thread::current().id(),
            busy: Cell::new(true),
            failure: RefCell::new(None),
            made: Cell::new(false),
            handle: UnsafeCell::new(MaybeUninit::uninit()),
        })));
        let handle = make(opening.0.cast())?;
        let shell = unsafe { &*opening.0 };
        unsafe { (*shell.handle.get()).write(handle) };
        shell.made.set(true);
        shell.busy.set(false);
        Ok(ManuallyDrop::new(opening).0.cast())
    }

    pub fn is_home(&self) -> bool {
        self.thread == thread::current().id()
    }

    pub fn can_free(&self) -> bool {
        self.is_home() && !self.busy.get()
    }

    pub fn fail(&self, error: &str) {
        self.failure.replace(Some(error.into()));
    }

    pub fn failure(&self) -> Option<String> {
        self.failure.borrow().as_deref().map(str::to_owned)
    }

    pub fn enter(&self) -> Option<Guard<'_>> {
        if self.busy.replace(true) {
            return None;
        }
        Some(Guard(self))
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        if self.made.get() {
            unsafe { self.handle.get_mut().assume_init_drop() };
        }
    }
}

struct Opening(*mut Shell);

impl Drop for Opening {
    fn drop(&mut self) {
        drop(unsafe { Box::from_raw(self.0) });
    }
}

impl Deref for Guard<'_> {
    type Target = Handle;

    fn deref(&self) -> &Handle {
        unsafe { (*self.0.handle.get()).assume_init_ref() }
    }
}

impl DerefMut for Guard<'_> {
    fn deref_mut(&mut self) -> &mut Handle {
        unsafe { (*self.0.handle.get()).assume_init_mut() }
    }
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.0.busy.set(false);
    }
}

#[derive(Default)]
pub struct Answer {
    pub value: Option<Value>,
    pub failure: Option<Box<Failure>>,
}

#[derive(Default)]
pub struct Failure {
    pub whole: Option<Rc<str>>,
    pub rows: Vec<(u64, Rc<str>)>,
}

pub const RECURSION: views::LoomFaultKind = 16;
pub const APP: views::LoomFaultKind = 17;
pub const NUMBER: views::LoomFaultKind = 18;
pub const STOPS_BOUNDARY: views::LoomFaultKind = 1 << 8;

fn needs(names: &[&str]) -> Option<String> {
    let (last, others) = names.split_last()?;
    let others = others.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
    let and = if others.is_empty() { "" } else { " and " };
    Some(format!("the page needs a value for {others}{and}`{last}`"))
}

const STRINGS: usize = 4096;

#[derive(Default)]
pub struct Texts {
    strings: HashMap<Box<str>, Option<Rc<str>>>,
    formats: HashMap<Box<str>, Option<Value>>,
}

pub type Asked = Option<Rc<RefCell<Texts>>>;

struct AppHost {
    app: LoomApp,
    view: *mut LoomView,
    functions: Box<[u32]>,
    storage: Storage,
    asked: Asked,
    dated: HashMap<Box<str>, Option<Value>>,
    language: Box<str>,
    key: String,
    runs: Vec<LoomRun>,
    refused: Option<Box<Failure>>,
}

fn write_key(out: &mut String, v: &Value) {
    match v {
        Value::Null => out.push('n'),
        Value::Bool(b) => out.push(if *b { 't' } else { 'f' }),
        Value::Int(i) => _ = write!(out, "i{i};"),
        Value::Double(d) => _ = write!(out, "d{};", d.to_bits()),
        Value::String(s) => {
            _ = write!(out, "s{}:", s.len());
            out.push_str(s);
        }
        Value::List(list) => {
            _ = write!(out, "l{}:", list.len());
            for x in list.iter() {
                write_key(out, x);
            }
        }
        Value::Record(record) => {
            _ = write!(out, "r{}:", record.len());
            for (k, x) in record.iter() {
                _ = write!(out, "{}:", k.len());
                out.push_str(k);
                write_key(out, x);
            }
        }
        Value::LongList(l) => _ = write!(out, "L{}:{}:{};", l.id, l.len, l.version),
    }
}

impl AppHost {
    fn new(app: LoomApp, view: *mut LoomView, functions: Box<[u32]>, asked: Asked) -> AppHost {
        AppHost {
            app,
            view,
            functions,
            storage: Storage::default(),
            asked,
            dated: HashMap::new(),
            language: "".into(),
            key: String::new(),
            runs: Vec::new(),
            refused: None,
        }
    }

    fn function(&self, function: u32) -> Option<u32> {
        self.functions.get(function as usize).copied().filter(|&f| f != NO_FUNCTION)
    }

    fn arguments(&mut self, args: &[Value]) -> Vec<LoomValue> {
        self.storage.clear();
        args.iter().map(|a| self.storage.value(a)).collect()
    }

    fn asked(&self) -> Option<&RefCell<Texts>> {
        self.asked.as_deref()
    }

    fn keep(&mut self, body: impl FnOnce(&mut Texts, Box<str>, usize)) {
        let asked = self.asked.get_or_insert_default();
        let pages = (Rc::strong_count(asked) / 2).max(1);
        body(&mut asked.borrow_mut(), self.key.as_str().into(), STRINGS * pages);
    }
}

fn insert<T>(texts: &mut HashMap<Box<str>, T>, key: Box<str>, value: T, most: usize) {
    if texts.len() >= most {
        texts.clear();
    }
    texts.insert(key, value);
}

impl Host for AppHost {
    fn fault(&mut self, fault: &Fault) {
        let Some(tell) = self.app.fault else { return };
        let text = |s: &str| LoomString { data: s.as_ptr().cast(), size: s.len() };
        let told = LoomFault {
            kind: match fault.kind {
                FaultKind::Index => LOOM_FAULT_INDEX,
                FaultKind::Steps | FaultKind::Expression => LOOM_FAULT_STEPS,
                FaultKind::Recursion => RECURSION,
                FaultKind::App => APP,
                FaultKind::Number => NUMBER,
            } | if fault.stops == Stops::Boundary { STOPS_BOUNDARY } else { 0 },
            view: self.view,
            component: text(fault.component),
            at: LoomSource { file: text(fault.file), line: fault.line },
            message: text(fault.kind.message()),
            details: text(fault.details),
        };
        unsafe { tell(self.app.context, &told) };
    }

    fn subscribe(&mut self, subscription: u64, function: u32, args: &[Value]) -> Option<Value> {
        let to = self.function(function)?;
        let subscribe = self.app.subscribe?;
        let values = self.arguments(args);
        let mut answer = Answer::default();
        let out = ptr::from_mut(&mut answer).cast::<LoomAnswer>();
        unsafe { subscribe(self.app.context, subscription, to, values.as_ptr(), values.len(), out) };
        self.storage.clear();
        self.refused = answer.failure;
        answer.value
    }

    fn refused(&mut self) -> Option<Rc<str>> {
        self.refused.as_mut()?.whole.take()
    }

    fn refused_rows(&mut self) -> Vec<(u64, Rc<str>)> {
        self.refused.take().map(|refused| refused.rows).unwrap_or_default()
    }

    fn unsubscribe(&mut self, subscription: u64) {
        if let Some(unsubscribe) = self.app.unsubscribe {
            unsafe { unsubscribe(self.app.context, subscription) };
        }
    }

    fn call(&mut self, function: u32, args: &[Value]) -> Value {
        let (Some(to), Some(call)) = (self.function(function), self.app.call) else { return Value::Null };
        let values = self.arguments(args);
        let mut answer = Answer::default();
        let out = ptr::from_mut(&mut answer).cast::<LoomAnswer>();
        unsafe { call(self.app.context, to, values.as_ptr(), values.len(), out) };
        self.storage.clear();
        self.refused = answer.failure;
        answer.value.unwrap_or_default()
    }

    fn read_rows(&mut self, list: u64, first: u64, count: u64) -> Vec<Value> {
        let Some(read) = self.app.read_rows else { return Vec::new() };
        let mut answer = Answer::default();
        let out = ptr::from_mut(&mut answer).cast::<LoomAnswer>();
        unsafe { read(self.app.context, list, first, count, out) };
        self.refused = answer.failure;
        match answer.value {
            Some(Value::List(rows)) => Rc::unwrap_or_clone(rows),
            _ => Vec::new(),
        }
    }

    fn row_with_key(&mut self, list: u64, key: &Value) -> RowPlace {
        let Some(find) = self.app.row_with_key else { return RowPlace::Unknown };
        let key = self.arguments(slice::from_ref(key));
        let mut row = u64::MAX;
        let place = unsafe { find(self.app.context, list, key.as_ptr(), &raw mut row) };
        self.storage.clear();
        match place {
            LOOM_ROW_FOUND => RowPlace::At(row),
            LOOM_ROW_NOWHERE => RowPlace::Nowhere,
            _ => RowPlace::Unknown,
        }
    }

    fn string(&mut self, key: &str, args: &[Value]) -> Option<Rc<str>> {
        let ask = self.app.string?;
        self.key.clear();
        self.key.push_str(&self.language);
        _ = write!(self.key, "{}:", key.len());
        self.key.push_str(key);
        for a in args {
            write_key(&mut self.key, a);
        }
        if let Some(found) = self.asked().and_then(|a| a.borrow().strings.get(self.key.as_str()).cloned()) {
            return found;
        }
        let values = self.arguments(args);
        let name = self.storage.string(key);
        let mut answer = Answer::default();
        let out = ptr::from_mut(&mut answer).cast::<LoomAnswer>();
        unsafe { ask(self.app.context, name, values.as_ptr(), values.len(), out) };
        self.storage.clear();
        let text = match answer.value {
            Some(Value::String(s)) => Some(s),
            _ => None,
        };
        self.keep(|texts, key, most| insert(&mut texts.strings, key, text.clone(), most));
        text
    }

    fn format(&mut self, format: Format, args: &[Value]) -> Option<Value> {
        let ask = self.app.format?;
        let kind = match format {
            Format::Number => LOOM_FORMAT_NUMBER,
            Format::Percent => LOOM_FORMAT_PERCENT,
            Format::Currency => LOOM_FORMAT_CURRENCY,
            Format::Date => LOOM_FORMAT_DATE,
            Format::RelativeDate => LOOM_FORMAT_RELATIVE_DATE,
            Format::FileSize => LOOM_FORMAT_FILE_SIZE,
            Format::Duration => LOOM_FORMAT_DURATION,
            Format::UtcOffset => LOOM_FORMAT_UTC_OFFSET,
        };
        let now = format == Format::UtcOffset && args.first().is_none_or(Value::is_null);
        let dated = format == Format::Date && args.get(1) == Some(&Value::Int(DateStyle::RelativeDateTime as i64));
        self.key.clear();
        self.key.push_str(&self.language);
        _ = write!(self.key, "{kind}#");
        for a in args {
            write_key(&mut self.key, a);
        }
        let key = self.key.as_str();
        let found = match (now, dated) {
            (true, _) => None,
            (_, true) => self.dated.get(key).cloned(),
            _ => self.asked().and_then(|a| a.borrow().formats.get(key).cloned()),
        };
        if let Some(found) = found {
            return found;
        }
        let values = self.arguments(args);
        let mut answer = Answer::default();
        let out = ptr::from_mut(&mut answer).cast::<LoomAnswer>();
        unsafe { ask(self.app.context, kind, values.as_ptr(), values.len(), out) };
        self.storage.clear();
        let value = answer.value.clone();
        if dated {
            insert(&mut self.dated, self.key.as_str().into(), value, STRINGS);
        } else if !now {
            self.keep(|texts, key, most| insert(&mut texts.formats, key, value, most));
        }
        answer.value
    }

    fn locale(&mut self) {
        if let Some(asked) = self.asked() {
            asked.take();
        }
        self.dated.clear();
    }

    fn speak(&mut self, language: &str) {
        self.language = if language.is_empty() { "".into() } else { format!("{}@{language}", language.len()).into() };
    }

    fn new_day(&mut self) {
        self.dated.clear();
    }

    fn measure_text(&mut self, text: &Text, max_width: f64) -> TextSize {
        unsafe { measure_text(&self.app, &mut self.runs, text, max_width) }
    }

    fn measure(&mut self, look: &Look, max_width: f64, max_height: f64) -> Option<(f64, f64)> {
        trip!("a measure");
        let ask = self.app.measure?;
        let mut size = LoomPoint { x: 0.0, y: 0.0 };
        let context = self.app.context;
        drawn::measure(look, max_width, max_height, |what| unsafe { ask(context, what, &mut size) })
            .then_some((size.x, size.y))
    }

    fn text_at(&mut self, text: &Text, within: Rect, size: (f64, f64), point: (f64, f64)) -> Option<u32> {
        let ask = self.app.text_at?;
        let mut runs = mem::take(&mut self.runs);
        let text = drawn::text::<ForPort>(text, within.width, Some(within), &mut runs);
        let size = LoomPoint { x: size.0, y: size.1 };
        let point = LoomPoint { x: point.0, y: point.1 };
        let run = unsafe { ask(self.app.context, text.as_plain(), size, point) };
        self.runs = runs;
        (run != LOOM_NO_INDEX).then_some(run)
    }

    fn forget_text(&mut self, layout: u64) {
        if let Some(forget) = self.app.forget_text {
            unsafe { forget(self.app.context, layout) };
        }
    }
}

pub struct Handle<S = Drawn> {
    view: View,
    app: LoomApp,
    offered: Offered,
    asked: Asked,
    functions: Box<[u32]>,
    event: LoomEvent,
    update: LoomUpdate,
    drawn: S,
    said: Option<Box<Said>>,
    tooltip: Rc<str>,
    storage: Storage,
    logic: Arc<Logic>,
}

pub struct Lists {
    _drawn: (Vec<LoomChange>, Vec<LoomId>),
    _said: Option<Box<Said>>,
    _tooltip: Rc<str>,
}

pub unsafe fn measure_text(app: &LoomApp, runs: &mut Vec<LoomRun>, text: &Text, max_width: f64) -> TextSize {
    let Some(ask) = app.measure_text else { return TextSize::default() };
    let text = drawn::text::<ForPort>(text, max_width, None, runs);
    let mut size = LoomTextSize { width: 0.0, height: 0.0, baseline: 0.0, last_baseline: 0.0, lines: 0 };
    unsafe { ask(app.context, text.as_plain(), &mut size) };
    TextSize {
        width: size.width,
        height: size.height,
        baseline: size.baseline,
        last_baseline: size.last_baseline,
        lines: size.lines,
    }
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
            let mut out = Vec::with_capacity(items.size);
            for i in 0..items.size {
                let item = unsafe { items.data.add(i).read_unaligned() };
                out.push(unsafe { value(&item, nodes, depth + 1) }?);
            }
            Value::list(out)
        }
        LOOM_VALUE_RECORD => {
            let fields = unsafe { v.as_.record };
            if depth >= VALUE_DEPTH || fields.size > COLLECTION_ITEMS || (fields.size > 0 && fields.data.is_null()) {
                return None;
            }
            let mut out = Vec::with_capacity(fields.size);
            for i in 0..fields.size {
                let field = unsafe { fields.data.add(i).read_unaligned() };
                let name: Rc<str> = Rc::from(unsafe { text(field.name) }?);
                out.push((name, unsafe { value(&field.value, nodes, depth + 1) }?));
            }
            Value::Record(Record::from_pairs(out))
        }
        LOOM_VALUE_LONG_LIST => {
            let l = unsafe { v.as_.long_list };
            if l.size > LONG_LIST_ROWS || l.id >= 1 << 63 {
                return None;
            }
            Value::LongList(Rc::new(LongList { id: l.id, len: l.size, version: 0 }))
        }
        _ => return None,
    })
}

pub unsafe fn from_app(v: *const LoomValue) -> Option<Value> {
    if v.is_null() {
        return Some(Value::Null);
    }
    let mut nodes = VALUE_NODES;
    unsafe { value(&v.read_unaligned(), &mut nodes, 0) }
}

pub unsafe fn arguments(values: *const LoomValue, count: usize) -> Option<Vec<Value>> {
    if count == 0 {
        return Some(Vec::new());
    }
    if values.is_null() || count > COLLECTION_ITEMS {
        return None;
    }
    let mut nodes = VALUE_NODES;
    (0..count).map(|i| unsafe { value(&values.add(i).read_unaligned(), &mut nodes, 1) }).collect()
}

pub fn empty_update() -> LoomUpdate {
    LoomUpdate {
        items: core::ptr::null(),
        item_count: 0,
        changes: core::ptr::null(),
        change_count: 0,
        removed: core::ptr::null(),
        removed_count: 0,
        spoken: core::ptr::null(),
        spoken_count: 0,
        spoken_changes: core::ptr::null(),
        spoken_change_count: 0,
        spoken_removed: core::ptr::null(),
        spoken_removed_count: 0,
        next: f64::INFINITY,
        moving_until: f64::NEG_INFINITY,
        cursor: LOOM_CURSOR_ARROW,
        keeps_pointer: false,
        kept_pointer: 0,
        focused: 0,
        focused_part: LOOM_NO_INDEX,
        tooltip_item: 0,
        tooltip: LoomString { data: "".as_ptr().cast(), size: 0 },
    }
}

fn glide(motion: Motion) -> (f64, LoomCurve) {
    let spring = || LoomCurve::from(Curve::spring(3.0, 1000.0, 500.0).shape);
    match motion {
        Motion::Jump => (0.0, LoomCurve { kind: LOOM_CURVE_LINEAR, values: [0.0; 4] }),
        Motion::Ease => (0.35, LoomCurve { kind: LOOM_CURVE_BEZIER, values: [0.5, 1.0 + 0.4 / 3.0, 1.0, 1.0] }),
        Motion::Spring => (0.35, spring()),
        Motion::Page => (0.4, spring()),
        Motion::Line => (0.25, LoomCurve { kind: LOOM_CURVE_BEZIER, values: [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0, 1.0] }),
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
        until: 0.0,
    }
}

pub type Offered = Rc<[Box<str>]>;
pub type Refusal = (LoomStatus, String);
pub type Opened = (Document, Box<[u32]>);

thread_local! {
    static OFFERED: RefCell<Vec<Weak<[Box<str>]>>> = const { RefCell::new(Vec::new()) };
}

fn shared(names: &[&str]) -> Offered {
    OFFERED.with_borrow_mut(|lists| {
        lists.retain(|l| l.strong_count() > 0);
        let is_same = |l: &Offered| l.iter().map(|n| &**n).eq(names.iter().copied());
        lists.iter().filter_map(Weak::upgrade).find(is_same).unwrap_or_else(|| {
            let list: Offered = names.iter().map(|&n| n.into()).collect();
            lists.push(Rc::downgrade(&list));
            list
        })
    })
}

pub unsafe fn offered(names: *const LoomString, count: usize) -> Result<Offered, Refusal> {
    if count == 0 {
        return Ok(shared(&[]));
    }
    if names.is_null() {
        return Err((LOOM_BAD_CALL, "no functions".into()));
    }
    let names = unsafe { core::slice::from_raw_parts(names, count) };
    let names = names.iter().map(|n| unsafe { text(*n) }).collect::<Option<Vec<_>>>();
    Ok(shared(&names.ok_or((LOOM_BAD_CALL, "a function's name isn't UTF-8".to_string()))?))
}

fn open(page: &Page, offered: &[Box<str>]) -> Result<Opened, Refusal> {
    let document = file::read(page.bytes()).map_err(|e| (LOOM_BAD_PAGE, e.to_string()))?;
    let is_standard = |name: &str| name.split_once('.').is_some_and(|(library, _)| STANDARD.contains(&library));
    let function = |name: &Rc<str>| match offered.iter().position(|o| **o == **name) {
        _ if ENGINE.contains(&&**name) => Ok(NO_FUNCTION),
        Some(i) => Ok(i as u32),
        None if is_standard(name) => Ok(NO_FUNCTION),
        None => Err((LOOM_BAD_PAGE, format!("the page uses {name}, which the app doesn't have"))),
    };
    let functions = document.functions.iter().map(function).collect::<Result<_, _>>()?;
    Ok((document, functions))
}

impl Handle {
    pub unsafe fn create(page: &Page, app: &LoomApp, at: *mut LoomView) -> Result<Handle, Refusal> {
        let offered = unsafe { offered(app.functions, app.function_count) }?;
        Handle::over(page, app, offered, None, at, View::drawn, Theme::default())
    }
}

impl Handle<Shared> {
    pub fn picture(&self) -> &Rc<Picture> {
        self.drawn.picture()
    }

    pub fn hold(&mut self, is_held: bool) {
        self.drawn.hold(is_held);
    }

    pub fn take_lists(&mut self) -> Lists {
        Lists { _drawn: self.drawn.take_lists(), _said: self.said.take(), _tooltip: self.tooltip.clone() }
    }
}

fn fits(document: &Document, theme: &Theme) -> Result<(), Refusal> {
    theme.misfit(document).map_or(Ok(()), |why| Err((LOOM_BAD_PAGE, why)))
}

impl<S: Sheet> Handle<S> {
    pub fn over(
        page: &Page,
        app: &LoomApp,
        offered: Offered,
        asked: Asked,
        at: *mut LoomView,
        make: impl FnOnce(Arc<Logic>, Document, Box<dyn Host>, Theme) -> View,
        theme: Theme,
    ) -> Result<Handle<S>, Refusal> {
        let (document, functions) = open(page, &offered)?;
        fits(&document, &theme)?;
        let logic = page.logic();
        let app = LoomApp { functions: core::ptr::null(), function_count: 0, ..*app };
        let host = AppHost::new(app, at, functions.clone(), asked.clone());
        let view = make(logic.clone(), document, Box::new(host), theme);
        Ok(Handle {
            view,
            app,
            offered,
            asked,
            functions,
            event: empty_event(),
            update: empty_update(),
            drawn: S::default(),
            said: None,
            tooltip: drawing::empty(),
            storage: Storage::default(),
            logic,
        })
    }

    pub fn reload(&mut self, page: &Page, at: *mut LoomView) -> Result<(), Refusal> {
        let opened = self.open(page)?;
        self.replace(page, opened, at);
        Ok(())
    }

    pub fn open(&self, page: &Page) -> Result<Opened, Refusal> {
        let opened = open(page, &self.offered)?;
        self.view.theme().map_or(Ok(()), |theme| fits(&opened.0, theme))?;
        Ok(opened)
    }

    pub fn misfit(&self, theme: impl FnOnce() -> Option<Theme>) -> Option<String> {
        let document = self.view.document();
        let is_reader = document.state.iter().any(|s| s.name.starts_with(ENVIRONMENT_SLOT));
        if is_reader { theme()?.misfit(document) } else { None }
    }

    pub fn replace(&mut self, page: &Page, (document, functions): Opened, at: *mut LoomView) {
        let logic = page.logic();
        let host = AppHost::new(self.app(), at, functions.clone(), self.asked.clone());
        self.view.reload(logic.clone(), document, Box::new(host));
        trip!("a reload");
        self.functions =
            if self.view.has_events() { functions.iter().chain(&self.functions).copied().collect() } else { functions };
        self.drawn.reload();
        if let Some(said) = &mut self.said {
            said.reload();
        }
        self.logic = logic;
    }

    pub fn shows(&self, page: &Page) -> bool {
        Arc::ptr_eq(&self.logic, page.logic_of())
    }

    pub fn speech_changed(&self) -> bool {
        self.said.as_ref().is_some_and(|said| said.changed())
    }

    pub fn draws(&self, item: LoomId) -> bool {
        self.view.drawing().is_some_and(|d| d.entries().iter().any(|e| e.id == item))
    }

    pub fn focused_in_app(&self) -> Option<LoomId> {
        self.view.focused_in_app()
    }

    pub fn waits_for(&self, call: u64) -> bool {
        self.view.waits_for(call)
    }

    pub fn hears(&self, subscription: u64) -> bool {
        self.view.hears(subscription)
    }

    pub fn take_event(&mut self) -> Option<(LoomEvent, Storage)> {
        let event = self.next_event();
        (!event.is_null()).then(|| (self.event, mem::take(&mut self.storage)))
    }

    pub fn app(&self) -> LoomApp {
        LoomApp { ..self.app }
    }

    pub fn needs_update(&self) -> bool {
        self.view.needs_update()
    }

    pub fn advance(&mut self, now: f64) {
        self.view.advance(now);
    }

    pub fn update(&mut self, now: f64, utc: f64) -> Result<*const LoomUpdate, String> {
        let missing = needs(&self.view.missing());
        if missing.is_none() {
            self.view.time_of_day(now, utc);
        }
        self.view.update(now);
        trip!("after the layout");
        if let Some(missing) = missing {
            return Err(missing);
        }
        self.view.take_shown_animation();
        let moving_until = self.view.animations().moving_until();
        self.update = LoomUpdate { next: self.view.next(), moving_until, ..empty_update() };
        if let Some(drawing) = self.view.drawing() {
            self.drawn.update(drawing, self.view.layout(), self.view.animations());
        }
        trip!("after the items");
        self.drawn.fill(&mut self.update);
        match self.view.spoken() {
            Some(speech) => {
                let said = self.said.get_or_insert_default();
                said.update(speech);
                said.fill(&mut self.update);
            }
            None => self.said = None,
        }
        if let Some(spot) = self.view.focused() {
            self.update.focused = spot.id;
            self.update.focused_part = spot.part;
        }
        let pointing = self.view.pointing();
        self.update.cursor = pointing.cursor();
        self.update.keeps_pointer = pointing.kept().is_some();
        self.update.kept_pointer = pointing.kept().unwrap_or(0);
        match pointing.tooltip() {
            Some((_, text)) if **text == *self.tooltip => {}
            Some((_, text)) => self.tooltip = text.clone(),
            None if self.tooltip.is_empty() => {}
            None => self.tooltip = drawing::empty(),
        }
        self.update.tooltip_item = pointing.tooltip().map_or(0, |t| t.0);
        self.update.tooltip = LoomString { data: self.tooltip.as_ptr().cast(), size: self.tooltip.len() };
        Ok(&self.update)
    }

    pub fn measure(&mut self, now: f64, utc: f64) -> Result<LoomPoint, String> {
        if let Some(missing) = needs(&self.view.missing()) {
            return Err(missing);
        }
        if !self.view.has_started() {
            self.view.time_of_day(now, utc);
        }
        let (x, y) = self.view.measure(now);
        Ok(LoomPoint { x, y })
    }

    pub fn has_matched(&self) -> bool {
        self.view.has_matched()
    }

    pub fn crossing(&mut self, now: f64, utc: f64, arrives: bool) -> Crossing {
        if needs(&self.view.missing()).is_some() {
            return Default::default();
        }
        self.view.time_of_day(now, utc);
        self.view.advance(now);
        self.view.measure(now);
        self.view.crossing(arrives)
    }

    pub fn standing(&mut self) -> Vec<Goer> {
        self.view.standing()
    }

    pub fn send_off(&mut self, name: Rc<str>) {
        self.view.send_off(name);
    }

    pub fn fly(&mut self, flight: Flight) {
        self.view.fly(flight);
    }

    pub fn hide(&mut self) {
        self.view.hide();
    }

    pub fn forget_flights(&mut self) {
        self.view.forget_flights();
    }

    pub fn flying_until(&self) -> f64 {
        self.view.flying_until()
    }

    pub fn natural_size(&self) -> LoomPoint {
        let (x, y) = self.view.natural_size();
        LoomPoint { x, y }
    }

    pub fn pointer(&mut self, p: &LoomPointer) -> LoomPointerResult {
        let p = Pointer {
            action: p.action,
            kind: p.kind,
            id: p.id,
            button: p.button,
            modifiers: p.modifiers,
            clicks: p.clicks,
            x: p.position.x,
            y: p.position.y,
            dx: p.wheel.x,
            dy: p.wheel.y,
            phase: p.phase,
            momentum: p.momentum,
            precise: p.precise,
            taken: p.taken,
            amount: p.amount,
            time: p.time,
        };
        let r = self.view.pointer(&p);
        LoomPointerResult { flags: r.flags, item: r.item, scroll: r.scroll, cursor: self.view.pointing().cursor() }
    }

    pub fn key(&mut self, key: &Key) -> Result<LoomKeyResult, &'static str> {
        Ok(match self.view.key(key)? {
            Taken::Unused => LOOM_KEY_UNUSED,
            Taken::Used => LOOM_KEY_USED,
            Taken::LeavesForward => LOOM_KEY_LEAVES_FORWARD,
            Taken::LeavesBack => LOOM_KEY_LEAVES_BACK,
        })
    }

    pub fn focus(&mut self, to: To) -> LoomId {
        self.view.focus(to)
    }

    pub fn act(&mut self, item: LoomId, part: u32, act: Act) {
        self.view.act(item, part, act);
    }

    pub fn changed(&mut self, item: LoomId, value: Value, done: bool) -> Result<(), &'static str> {
        self.view.changed(item, value, done)
    }

    pub fn item_at(&mut self, x: f64, y: f64, now: f64) -> LoomId {
        self.view.item_at(x, y, now)
    }

    pub fn corners(&mut self, item: LoomId, now: f64) -> Option<[LoomPoint; 4]> {
        self.view.corners(item, now).map(|c| c.map(|(x, y)| LoomPoint { x, y }))
    }

    pub fn find(&self, name: &str) -> LoomId {
        let Some(drawing) = self.view.drawing() else { return 0 };
        drawing.entries().iter().find(|e| &*drawing.look(e).name == name && !drawing.leaving(e)).map_or(0, |e| e.id)
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.view.set_theme(theme);
    }

    pub fn surround(&mut self, theme: Theme) {
        self.view.surround(theme);
    }

    pub fn resize(&mut self, width: f64, height: f64, scale: f64) {
        self.view.resize(width, height, scale);
    }

    pub fn set_largest(&mut self, largest: LoomPoint) -> bool {
        self.view.set_largest(largest.x, largest.y)
    }

    pub fn scrolled(&mut self, scroll: u64, at: f64, rest: f64) -> bool {
        self.view.scrolled(scroll, at, rest)
    }

    pub fn rows_changed(&mut self, list: u64, changes: &[(u64, u64, u64)]) -> Result<(), &'static str> {
        self.view.rows_changed(list, changes)
    }

    pub fn rows_held(&self, list: u64, from: u64) -> Option<(u64, u64)> {
        self.view.rows_held(list, from)
    }

    pub fn answer(&mut self, call: u64, result: Result<Value, Value>) {
        self.view.answer(call, result);
    }

    pub fn locale(&mut self) {
        self.view.locale();
    }

    pub fn call_again(&mut self) {
        self.view.call_again();
    }

    pub fn tooltip_changed(&self) -> bool {
        let now = self.view.pointing().tooltip().map_or((0, ""), |(item, text)| (*item, &**text));
        now != (self.update.tooltip_item, &*self.tooltip)
    }

    pub fn size_changed(&mut self, item: LoomId) {
        self.view.size_changed(item);
    }

    pub fn deliver(&mut self, subscription: u64, value: Value) {
        self.view.deliver(subscription, value);
    }

    pub fn send(&mut self, name: &str, args: &[Value]) {
        self.view.send(name, args);
    }

    pub fn set(&mut self, name: &str, value: Value) -> bool {
        let Some(slot) = self.view.slot(name) else { return false };
        self.view.give(slot, value);
        true
    }

    pub fn watch(&mut self, names: Box<[Rc<str>]>) {
        self.view.watch(names);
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
                Event::State { name, value } => {
                    out.kind = LOOM_EVENT_STATE;
                    out.name = self.storage.string(&name);
                    vec![value]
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
                Event::Scroll { id, to, motion } => {
                    out.kind = LOOM_EVENT_SCROLL;
                    out.item = id;
                    out.to = to;
                    (out.duration, out.curve) = glide(motion);
                    Vec::new()
                }
                Event::Focus { id, args } => {
                    out.kind = LOOM_EVENT_FOCUS;
                    out.item = id;
                    args
                }
                Event::Choose { id } => {
                    out.kind = LOOM_EVENT_CHOOSE;
                    out.item = id;
                    Vec::new()
                }
                Event::Glide { id, speed, until } => {
                    out.kind = LOOM_EVENT_GLIDE;
                    out.item = id;
                    out.to = speed;
                    out.until = until;
                    Vec::new()
                }
                Event::Failed { function, error } => {
                    out.kind = LOOM_EVENT_FAILED;
                    out.function = self
                        .functions
                        .get(function as usize)
                        .copied()
                        .filter(|&f| f != NO_FUNCTION)
                        .unwrap_or(LOOM_NO_INDEX);
                    vec![error]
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
