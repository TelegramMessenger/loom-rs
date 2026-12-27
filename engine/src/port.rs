use core::ffi::c_void;
use core::ptr;
use std::cell::RefCell;
use std::rc::Rc;

use loom_page::look::Theme;
use loom_page::numbers::Counter;
use loom_page::view::View;

use crate::drawn::Shared;
use crate::environment::Level;
use crate::ffi::{views, *};
use crate::frame::Picture;
use crate::page::Page;
use crate::queue::Slip;
use crate::view::{self, Lists, Offered, Opened, Refusal};
use crate::{attempt, free};

pub type Handle = view::Handle<Shared>;

const NO_SIZE: &str = "the port has no size yet";
const NOT_SHOWN: &str = "the port hasn't been shown yet";
const NOTHING: LoomString = LoomString { data: "".as_ptr().cast(), size: 0 };

struct Caller {
    app: Rc<LoomApp>,
    caller: LoomCaller,
    page: RefCell<Rc<str>>,
    forgotten: RefCell<Vec<u64>>,
}

unsafe fn caller<'a>(context: *mut c_void) -> &'a Caller {
    unsafe { &*context.cast::<Caller>() }
}

unsafe extern "C" fn measure_text(at: *mut c_void, text: *const views::LoomText, size: *mut views::LoomTextSize) {
    let app = unsafe { &caller(at).app };
    let Some(ask) = app.measure_text else { return };
    let mut measured =
        LoomTextSize { width: 0.0, height: 0.0, baseline: 0.0, last_baseline: 0.0, lines: 0, line_end: 0.0 };
    unsafe { ask(app.context, &LoomText::from(&*text), &mut measured) };
    let LoomTextSize { width, height, baseline, last_baseline, lines, .. } = measured;
    unsafe { *size = views::LoomTextSize { width, height, baseline, last_baseline, lines } };
}

unsafe extern "C" fn text_at(at: *mut c_void, text: *const views::LoomText, size: LoomPoint, point: LoomPoint) -> u32 {
    let app = unsafe { &caller(at).app };
    app.text_at.map_or(LOOM_NO_INDEX, |ask| unsafe { ask(app.context, &LoomText::from(&*text), size, point) })
}

unsafe extern "C" fn forget_text(at: *mut c_void, layout: u64) {
    unsafe { caller(at) }.forgotten.borrow_mut().push(layout);
}

unsafe extern "C" fn measure(at: *mut c_void, what: *const views::LoomMeasure, size: *mut LoomPoint) -> bool {
    let Caller { app, caller, .. } = unsafe { caller(at) };
    let Some(ask) = app.measure else { return false };
    let mut measured =
        LoomTextSize { width: 0.0, height: 0.0, baseline: 0.0, last_baseline: 0.0, lines: 0, line_end: 0.0 };
    let what = unsafe { &*what };
    let mut asked = |as_| {
        let what = LoomMeasure { kind: what.kind, as_, max_width: what.max_width, max_height: what.max_height };
        unsafe { ask(app.context, caller, &what, &mut measured) }
    };
    let has_wish = unsafe {
        match what.kind {
            LOOM_ITEM_CONTROL => asked(LoomMeasureAs { control: &LoomControl::from(&*what.as_.control) }),
            LOOM_ITEM_FIELD => asked(LoomMeasureAs { field: &LoomFieldItem::from(&*what.as_.field) }),
            LOOM_ITEM_CONTENT => asked(LoomMeasureAs { content: &LoomContent::from(&*what.as_.content) }),
            _ => asked(LoomMeasureAs { image: what.as_.image }),
        }
    };
    unsafe { *size = LoomPoint { x: measured.width, y: measured.height } };
    has_wish
}

unsafe extern "C" fn call(
    at: *mut c_void,
    function: u32,
    arguments: *const LoomValue,
    count: usize,
    answer: *mut LoomAnswer,
) {
    let Caller { app, caller, .. } = unsafe { caller(at) };
    if let Some(call) = app.call {
        unsafe { call(app.context, caller, function, arguments, count, answer) };
    }
}

unsafe extern "C" fn subscribe(
    at: *mut c_void,
    subscription: u64,
    function: u32,
    arguments: *const LoomValue,
    count: usize,
    answer: *mut LoomAnswer,
) {
    let Caller { app, caller, .. } = unsafe { caller(at) };
    if let Some(subscribe) = app.subscribe {
        unsafe { subscribe(app.context, caller, subscription, function, arguments, count, answer) };
    }
}

unsafe extern "C" fn unsubscribe(at: *mut c_void, subscription: u64) {
    let app = unsafe { &caller(at).app };
    if let Some(unsubscribe) = app.unsubscribe {
        unsafe { unsubscribe(app.context, subscription) };
    }
}

unsafe extern "C" fn read_rows(at: *mut c_void, list: u64, first: u64, count: u64, answer: *mut LoomAnswer) {
    let Caller { app, caller, .. } = unsafe { caller(at) };
    if let Some(read) = app.read_rows {
        unsafe { read(app.context, caller, list, first, count, answer) };
    }
}

unsafe extern "C" fn row_with_key(at: *mut c_void, list: u64, key: *const LoomValue, row: *mut u64) -> LoomRowPlace {
    let Caller { app, caller, .. } = unsafe { caller(at) };
    app.row_with_key.map_or(LOOM_ROW_UNKNOWN, |find| unsafe { find(app.context, caller, list, key, row) })
}

unsafe extern "C" fn string(
    at: *mut c_void,
    key: LoomString,
    arguments: *const LoomValue,
    count: usize,
    answer: *mut LoomAnswer,
) {
    let app = unsafe { &caller(at).app };
    if let Some(ask) = app.string {
        unsafe { ask(app.context, NOTHING, key, arguments, count, answer) };
    }
}

unsafe extern "C" fn format(
    at: *mut c_void,
    format: LoomFormat,
    arguments: *const LoomValue,
    count: usize,
    answer: *mut LoomAnswer,
) {
    let app = unsafe { &caller(at).app };
    if let Some(ask) = app.format {
        unsafe { ask(app.context, NOTHING, format, arguments, count, answer) };
    }
}

unsafe extern "C" fn fault(at: *mut c_void, fault: *const views::LoomFault) {
    let Caller { app, caller, page, .. } = unsafe { caller(at) };
    let Some(tell) = app.fault else { return };
    let fault = unsafe { &*fault };
    let page = page.borrow().clone();
    let nowhere = LoomSource { file: NOTHING, line: 0 };
    let told = LoomFault {
        kind: if fault.kind == views::LOOM_FAULT_STEPS { LOOM_FAULT_STEPS } else { LOOM_FAULT_INDEX },
        stops: LOOM_STOPS_ACTION,
        root: caller.root,
        port: caller.port,
        tag: caller.tag,
        page: words(&page),
        component: fault.component,
        at: fault.at,
        used: nowhere,
        engine: nowhere,
        message: fault.message,
        details: fault.details,
    };
    unsafe { tell(app.context, &told) };
}

fn words(text: &str) -> LoomString {
    LoomString { data: text.as_ptr().cast(), size: text.len() }
}

fn answers(caller: &Caller) -> views::LoomApp {
    let app = &caller.app;
    views::LoomApp {
        context: ptr::from_ref(caller).cast_mut().cast(),
        measure_text: app.measure_text.map(|_| measure_text as _),
        text_at: app.text_at.map(|_| text_at as _),
        forget_text: app.forget_text.map(|_| forget_text as _),
        measure: app.measure.map(|_| measure as _),
        call: app.call.map(|_| call as _),
        subscribe: app.subscribe.map(|_| subscribe as _),
        unsubscribe: app.unsubscribe.map(|_| unsubscribe as _),
        read_rows: app.read_rows.map(|_| read_rows as _),
        row_with_key: app.row_with_key.map(|_| row_with_key as _),
        string: app.string.map(|_| string as _),
        format: app.format.map(|_| format as _),
        wake: None,
        fault: app.fault.map(|_| fault as _),
        functions: ptr::null(),
        function_count: 0,
    }
}

pub struct Port {
    pub number: LoomPort,
    pub root: LoomRoot,
    pub level: Option<Level>,
    pub next: f64,
    handle: Box<Handle>,
    caller: Box<Caller>,
    failure: Option<Rc<str>>,
    size: Option<LoomPoint>,
    is_shown: bool,
    is_refused: bool,
    seen: Option<Seen>,
    heard: Vec<LoomSpokenGone>,
    removed: Vec<LoomId>,
}

#[derive(Clone)]
struct Seen {
    state: LoomPortState,
    why: Rc<str>,
    size: LoomPoint,
    picture: Rc<Picture>,
    update: views::LoomUpdate,
}

impl Seen {
    fn new() -> Seen {
        Seen {
            state: LOOM_PORT_WAITS,
            why: "".into(),
            size: LoomPoint { x: 0.0, y: 0.0 },
            picture: Rc::default(),
            update: crate::view::empty_update(),
        }
    }

    fn differs(&self, now: &Seen, at: f64) -> bool {
        let (a, b) = (&self.update, &now.update);
        self.state != now.state
            || *self.why != *now.why
            || (self.size.x, self.size.y) != (now.size.x, now.size.y)
            || (a.focused, a.focused_part) != (b.focused, b.focused_part)
            || a.spoken_count != b.spoken_count
            || (a.cursor, a.keeps_pointer, a.kept_pointer) != (b.cursor, b.keeps_pointer, b.kept_pointer)
            || a.tooltip_item != b.tooltip_item
            || a.tooltip.data != b.tooltip.data
            || a.moving_until != b.moving_until && (a.moving_until >= at || b.moving_until >= at)
    }
}

impl Port {
    pub fn open(
        who: LoomCaller,
        page: &Page,
        app: &Rc<LoomApp>,
        offered: &Offered,
        counter: &Counter,
        theme: Theme,
    ) -> Result<Port, Refusal> {
        let page_name = RefCell::new(page.name().into());
        let caller = Box::new(Caller { app: app.clone(), caller: who, page: page_name, forgotten: RefCell::default() });
        let make = |logic, document, host, theme| View::counted(counter.clone(), logic, document, host, theme);
        let handle = Handle::over(page, &answers(&caller), offered.clone(), ptr::null_mut(), make, theme)
            .map_err(|(status, error)| (status, page.about(&error)))?;
        Ok(Port {
            number: who.port,
            root: who.root,
            level: None,
            next: f64::INFINITY,
            handle: Box::new(handle),
            caller,
            failure: None,
            size: None,
            is_shown: true,
            is_refused: false,
            seen: None,
            heard: Vec::new(),
            removed: Vec::new(),
        })
    }

    pub fn attempt<R>(&mut self, body: impl FnOnce(&mut Handle) -> R) -> Result<R, Rc<str>> {
        if let Some(why) = &self.failure {
            return Err(why.clone());
        }
        attempt(|| body(&mut self.handle)).map_err(|error| self.failure.insert(error.into()).clone())
    }

    pub fn run<R>(&mut self, now: Option<f64>, body: impl FnOnce(&mut Handle) -> R) -> Result<R, Rc<str>> {
        let is_shown = self.is_shown;
        self.attempt(|handle| {
            if let Some(now) = now
                && is_shown
            {
                handle.advance(now);
            }
            body(handle)
        })
    }

    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    pub fn size(&self) -> Option<LoomPoint> {
        self.size
    }

    pub fn set_size(&mut self, size: LoomPoint) {
        self.size = Some(size);
    }

    pub fn needs_update(&self) -> bool {
        let can_update = self.failure.is_none() && self.is_shown && self.size.is_some();
        let is_due = || {
            if self.is_refused { self.is_resized() } else { self.handle.tooltip_changed() }
        };
        can_update && (self.handle.needs_update() || is_due())
    }

    fn is_resized(&self) -> bool {
        self.seen.as_ref().is_some_and(|seen| {
            let size = taken(self.size, seen.picture.size());
            (size.x, size.y) != (seen.size.x, seen.size.y)
        })
    }

    pub fn focused_in_app(&self) -> Option<LoomId> {
        if self.failure.is_some() { None } else { self.handle.focused_in_app() }
    }

    pub fn draws(&self, item: LoomId) -> bool {
        self.handle.draws(item)
    }

    pub fn waits_for(&self, call: u64) -> bool {
        self.failure.is_none() && self.handle.waits_for(call)
    }

    pub fn hears(&self, subscription: u64) -> bool {
        self.failure.is_none() && self.handle.hears(subscription)
    }

    pub fn show(&mut self, shown: bool) -> bool {
        core::mem::replace(&mut self.is_shown, shown) != shown
    }

    pub fn shows(&self, page: &Page) -> bool {
        self.failure.is_none() && self.handle.shows(page)
    }

    pub fn reopen(&self, page: &Page) -> Result<Opened, Refusal> {
        self.handle.open(page).map_err(|(status, error)| (status, page.about(&error)))
    }

    pub fn replace(&mut self, page: &Page, opened: Opened) {
        self.is_refused = false;
        self.caller.page.replace(page.name().into());
        _ = self.attempt(|handle| handle.replace(page, opened, ptr::null_mut()));
    }

    pub fn next_event(&mut self) -> Option<Box<Slip>> {
        if self.failure.is_some() {
            return None;
        }
        let (e, storage) = self.handle.take_event()?;
        let LoomCaller { root, port, tag } = self.caller.caller;
        let event = LoomEvent {
            kind: e.kind,
            function: e.function,
            root,
            port,
            tag,
            call: e.call,
            name: e.name,
            arguments: e.arguments,
            argument_count: e.argument_count,
            item: e.item,
            to: e.to,
            duration: e.duration,
            curve: e.curve,
            until: e.until,
        };
        Some(Box::new(Slip { event, storage }))
    }

    pub fn update(&mut self, now: f64, utc: f64) -> Option<LoomPortUpdate> {
        self.next = f64::INFINITY;
        if self.failure.is_some() {
            return self.bury();
        }
        if !self.is_shown {
            return if self.seen.is_none() { self.wait(NOT_SHOWN) } else { None };
        }
        if self.size.is_none() {
            return self.wait(NO_SIZE);
        }
        if self.is_refused && !self.handle.needs_update() {
            let why = self.seen.as_ref()?.why.clone();
            return self.wait(&why);
        }
        let made = self.attempt(|handle| handle.update(now, utc).map(|update| unsafe { *update }));
        let update = match made {
            Err(_) => return self.bury(),
            Ok(Err(missing)) => {
                self.is_refused = true;
                return self.wait(&missing);
            }
            Ok(Ok(update)) => update,
        };
        self.is_refused = false;
        self.next = update.next;
        self.see(update, now)
    }

    pub fn measure(&mut self, now: f64, utc: f64) -> Result<Result<LoomPoint, String>, Rc<str>> {
        let size = self.size;
        if size.is_none() {
            return Ok(Err(NO_SIZE.into()));
        }
        self.attempt(|handle| handle.measure(now, utc).map(|natural| taken(size, natural)))
    }

    fn see(&mut self, update: views::LoomUpdate, now: f64) -> Option<LoomPortUpdate> {
        let is_new = self.seen.is_none();
        let seen = self.seen.get_or_insert_with(Seen::new);
        let picture = self.handle.picture();
        let is_redrawn = !Rc::ptr_eq(picture, &seen.picture);
        let is_silenced = update.spoken_count == 0 && !self.heard.is_empty();
        let is_respoken = is_silenced || self.handle.speech_changed();
        if is_redrawn {
            seen.picture.leave_texts(&self.caller.app, self.caller.forgotten.take());
            seen.picture = picture.clone();
        } else {
            picture.leave_undrawn_texts(&self.caller.app, self.caller.forgotten.take());
        }
        if is_respoken {
            let spoken: &[LoomSpoken] = if update.spoken_count == 0 {
                &[]
            } else {
                unsafe { core::slice::from_raw_parts(update.spoken, update.spoken_count) }
            };
            self.heard.clear();
            self.heard.extend(spoken.iter().map(|s| LoomSpokenGone { item: s.item, part: s.part }));
        }
        let now_seen = Seen {
            state: LOOM_PORT_READY,
            why: loom_page::drawing::empty(),
            size: taken(self.size, self.handle.natural_size()),
            picture: seen.picture.clone(),
            update,
        };
        let is_removed = update.removed_count > 0;
        let is_changed = is_new || is_redrawn || is_removed || is_respoken || seen.differs(&now_seen, now);
        if !is_changed {
            return None;
        }
        *seen = now_seen;
        Some(self.told())
    }

    fn wait(&mut self, why: &str) -> Option<LoomPortUpdate> {
        let is_same = !self.is_resized();
        let seen = self.seen.get_or_insert_with(Seen::new);
        if is_same && seen.state == LOOM_PORT_WAITS && *seen.why == *why {
            return None;
        }
        seen.state = LOOM_PORT_WAITS;
        if *seen.why != *why {
            seen.why = why.into();
        }
        seen.size = taken(self.size, seen.picture.size());
        seen.update = views::LoomUpdate {
            changes: ptr::null(),
            change_count: 0,
            removed: ptr::null(),
            removed_count: 0,
            spoken_changes: ptr::null(),
            spoken_change_count: 0,
            spoken_removed: ptr::null(),
            spoken_removed_count: 0,
            ..seen.update
        };
        Some(self.told())
    }

    fn bury(&mut self) -> Option<LoomPortUpdate> {
        let why = self.failure.clone()?;
        let seen = self.seen.get_or_insert_with(Seen::new);
        if seen.state == LOOM_PORT_FAILED {
            return None;
        }
        self.removed = seen.picture.outermost().collect();
        *seen = Seen {
            state: LOOM_PORT_FAILED,
            why,
            size: seen.size,
            update: views::LoomUpdate {
                removed: self.removed.as_ptr(),
                removed_count: self.removed.len(),
                spoken_removed: self.heard.as_ptr(),
                spoken_removed_count: self.heard.len(),
                ..crate::view::empty_update()
            },
            ..Seen::new()
        };
        Some(self.told())
    }

    fn told(&self) -> LoomPortUpdate {
        let u = self.seen.as_ref().map_or_else(crate::view::empty_update, |s| s.update);
        LoomPortUpdate {
            port: self.number,
            index: 0,
            changes: u.changes,
            change_count: u.change_count,
            removed: u.removed,
            removed_count: u.removed_count,
            spoken: u.spoken,
            spoken_count: u.spoken_count,
            spoken_changes: u.spoken_changes,
            spoken_change_count: u.spoken_change_count,
            spoken_removed: u.spoken_removed,
            spoken_removed_count: u.spoken_removed_count,
            cursor: u.cursor,
            keeps_pointer: u.keeps_pointer,
            kept_pointer: u.kept_pointer,
            tooltip_item: u.tooltip_item,
            tooltip: u.tooltip,
        }
    }

    pub fn frame(&self) -> (LoomPortFrame, Rc<Picture>, Rc<str>) {
        let seen = self.seen.clone().unwrap_or_else(Seen::new);
        let places = seen.picture.places();
        let frame = LoomPortFrame {
            port: self.number,
            state: seen.state,
            why: words(&seen.why),
            width: seen.size.x,
            height: seen.size.y,
            places: places.as_ptr(),
            place_count: places.len(),
            focused: seen.update.focused,
            focused_part: seen.update.focused_part,
            moving_until: seen.update.moving_until,
        };
        (frame, seen.picture, seen.why)
    }

    pub fn free(mut self) -> Remains {
        let lists = self.handle.take_lists();
        let last = self.handle.picture().clone();
        let is_freed = unsafe { free(Box::into_raw(self.handle)) };
        last.leave_texts(&self.caller.app, self.caller.forgotten.take());
        if !is_freed {
            core::mem::forget(self.caller);
        }
        Remains { _lists: lists, _removed: self.removed, _heard: self.heard }
    }
}

fn taken(given: Option<LoomPoint>, natural: LoomPoint) -> LoomPoint {
    let given = given.unwrap_or(LoomPoint { x: 0.0, y: 0.0 });
    LoomPoint {
        x: if given.x.is_finite() { given.x } else { natural.x },
        y: if given.y.is_finite() { given.y } else { natural.y },
    }
}

pub struct Remains {
    _lists: Lists,
    _removed: Vec<LoomId>,
    _heard: Vec<LoomSpokenGone>,
}
