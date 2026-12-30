use core::ffi::c_void;
use core::ptr;
use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::rc::Rc;

use loom_page::look::Theme;
use loom_page::motion::Flight;
use loom_page::numbers::Counter;
use loom_page::view::{Crossing, View};

use crate::drawn::Shared;
use crate::environment::Level;
use crate::ffi::{views, *};
use crate::frame::Picture;
use crate::free;
use crate::page::Page;
use crate::panics::{NOWHERE, Panic, attempt, trip, words};
use crate::queue::Slip;
use crate::view::{self, Asked, Lists, Offered, Opened, Refusal};

pub type Handle = view::Handle<Shared>;

const NO_SIZE: &str = "the port has no size yet";
const NOT_SHOWN: &str = "the port hasn't been shown yet";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Working,
    Measuring,
}

#[derive(Clone)]
pub struct Common {
    pub app: Rc<LoomApp>,
    pub offered: Offered,
    pub asked: Asked,
    pub counter: Counter,
}

struct Caller {
    app: Rc<LoomApp>,
    caller: LoomCaller,
    phase: Rc<Cell<Phase>>,
    page: RefCell<Rc<str>>,
    language: RefCell<Rc<str>>,
    forgotten: RefCell<Vec<u64>>,
}

impl Caller {
    fn tell(&self, panic: &Panic) {
        let page = self.page.borrow().clone();
        panic.tell(&self.app, self.caller, &page);
    }
}

unsafe fn caller<'a>(context: *mut c_void) -> &'a Caller {
    unsafe { &*context.cast::<Caller>() }
}

unsafe extern "C" fn measure_text(at: *mut c_void, text: *const views::LoomText, size: *mut views::LoomTextSize) {
    let app = unsafe { &caller(at).app };
    let Some(ask) = app.measure_text else { return };
    let mut measured =
        LoomTextSize { width: 0.0, height: 0.0, baseline: 0.0, last_baseline: 0.0, lines: 0, line_end: 0.0 };
    unsafe { ask(app.context, text.cast(), &mut measured) };
    let LoomTextSize { width, height, baseline, last_baseline, lines, .. } = measured;
    unsafe { *size = views::LoomTextSize { width, height, baseline, last_baseline, lines } };
}

unsafe extern "C" fn text_at(at: *mut c_void, text: *const views::LoomText, size: LoomPoint, point: LoomPoint) -> u32 {
    let app = unsafe { &caller(at).app };
    app.text_at.map_or(LOOM_NO_INDEX, |ask| unsafe { ask(app.context, text.cast(), size, point) })
}

unsafe extern "C" fn forget_text(at: *mut c_void, layout: u64) {
    unsafe { caller(at) }.forgotten.borrow_mut().push(layout);
}

unsafe extern "C" fn measure(at: *mut c_void, what: *const views::LoomMeasure, size: *mut LoomPoint) -> bool {
    let Caller { app, caller, phase, .. } = unsafe { caller(at) };
    let Some(ask) = app.measure else { return false };
    let mut measured =
        LoomTextSize { width: 0.0, height: 0.0, baseline: 0.0, last_baseline: 0.0, lines: 0, line_end: 0.0 };
    let what = unsafe { &*what };
    let mut asked = |as_| {
        let what = LoomMeasure { kind: what.kind, as_, max_width: what.max_width, max_height: what.max_height };
        let before = phase.replace(Phase::Measuring);
        let has_wish = unsafe { ask(app.context, caller, &what, &mut measured) };
        phase.set(before);
        has_wish
    };
    let has_wish = unsafe {
        match what.kind {
            LOOM_ITEM_CONTROL => asked(LoomMeasureAs { control: what.as_.control.cast() }),
            LOOM_ITEM_FIELD => asked(LoomMeasureAs { field: what.as_.field.cast() }),
            LOOM_ITEM_CONTENT => asked(LoomMeasureAs { content: what.as_.content.cast() }),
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
    let Caller { app, language, .. } = unsafe { caller(at) };
    if let Some(ask) = app.string {
        let language = language.borrow().clone();
        unsafe { ask(app.context, words(&language), key, arguments, count, answer) };
    }
}

unsafe extern "C" fn format(
    at: *mut c_void,
    format: LoomFormat,
    arguments: *const LoomValue,
    count: usize,
    answer: *mut LoomAnswer,
) {
    let Caller { app, language, .. } = unsafe { caller(at) };
    if let Some(ask) = app.format {
        let language = language.borrow().clone();
        unsafe { ask(app.context, words(&language), format, arguments, count, answer) };
    }
}

unsafe extern "C" fn fault(at: *mut c_void, fault: *const views::LoomFault) {
    let Caller { app, caller, page, .. } = unsafe { caller(at) };
    let Some(tell) = app.fault else { return };
    let fault = unsafe { &*fault };
    let page = page.borrow().clone();
    let told = LoomFault {
        kind: match fault.kind & !view::STOPS_BOUNDARY {
            views::LOOM_FAULT_STEPS => LOOM_FAULT_STEPS,
            view::RECURSION => LOOM_FAULT_RECURSION,
            view::APP => LOOM_FAULT_APP,
            view::NUMBER => LOOM_FAULT_NUMBER,
            _ => LOOM_FAULT_INDEX,
        },
        stops: if fault.kind & view::STOPS_BOUNDARY != 0 { LOOM_STOPS_BOUNDARY } else { LOOM_STOPS_ACTION },
        root: caller.root,
        port: caller.port,
        tag: caller.tag,
        page: words(&page),
        component: fault.component,
        at: fault.at,
        used: NOWHERE,
        engine: NOWHERE,
        message: fault.message,
        details: fault.details,
    };
    unsafe { tell(app.context, &told) };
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
    pub largest: LoomPoint,
    handle: Box<Handle>,
    caller: Box<Caller>,
    failure: Option<Rc<str>>,
    size: Option<LoomPoint>,
    is_shown: bool,
    arrives: bool,
    has_matched: bool,
    is_refused: bool,
    owes_update: bool,
    seen: Option<Seen>,
    coming: Option<Coming>,
    heard: Vec<LoomSpokenGone>,
    outermost: Vec<LoomId>,
}

#[derive(Clone)]
struct Seen {
    state: LoomPortState,
    why: Rc<str>,
    size: LoomPoint,
    picture: Rc<Picture>,
    update: views::LoomUpdate,
    flying_until: f64,
}

struct Coming {
    seen: Seen,
    is_respoken: bool,
}

fn is_later(old: f64, new: f64, now: f64) -> bool {
    old != new && (old >= now || new >= now)
}

impl Seen {
    fn new() -> Seen {
        Seen {
            state: LOOM_PORT_WAITS,
            why: "".into(),
            size: LoomPoint { x: 0.0, y: 0.0 },
            picture: Rc::default(),
            update: crate::view::empty_update(),
            flying_until: f64::NEG_INFINITY,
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
            || is_later(a.moving_until, b.moving_until, at)
            || is_later(self.flying_until, now.flying_until, at)
    }
}

#[derive(Default)]
pub struct Work {
    pub events: Vec<Slip>,
    pub lost_keyboard: Option<LoomId>,
    pub undrawn: Vec<LoomId>,
}

impl Port {
    pub fn open(
        who: LoomCaller,
        page: &Page,
        Common { app, offered, asked, counter }: Common,
        theme: Theme,
        phase: &Rc<Cell<Phase>>,
    ) -> Result<Box<Port>, Refusal> {
        let page_name = RefCell::new(page.name().into());
        let caller = Box::new(Caller {
            app,
            caller: who,
            phase: phase.clone(),
            page: page_name,
            language: RefCell::new(theme.language().into()),
            forgotten: RefCell::default(),
        });
        let make = |logic, document, host, theme| View::counted(counter, logic, document, host, theme);
        let handle = attempt(|| {
            trip!("a new port");
            Handle::over(page, &answers(&caller), offered, asked, ptr::null_mut(), make, theme)
        });
        let handle = match handle {
            Ok(opened) => opened.map_err(|(status, error)| (status, page.about(&error)))?,
            Err(panic) => {
                caller.tell(&panic);
                return Err((LOOM_FAILED, panic.error));
            }
        };
        Ok(Box::new(Port {
            number: who.port,
            root: who.root,
            level: None,
            next: f64::INFINITY,
            has_matched: handle.has_matched(),
            handle: Box::new(handle),
            caller,
            failure: None,
            size: None,
            largest: LoomPoint { x: 0.0, y: 0.0 },
            is_shown: true,
            arrives: true,
            is_refused: false,
            owes_update: false,
            seen: None,
            coming: None,
            heard: Vec::new(),
            outermost: Vec::new(),
        }))
    }

    pub fn attempt<R>(&mut self, body: impl FnOnce(&mut Handle) -> R) -> Result<R, Rc<str>> {
        if let Some(why) = &self.failure {
            return Err(why.clone());
        }
        attempt(|| body(&mut self.handle)).map_err(|panic| self.fail(&panic))
    }

    fn fail(&mut self, panic: &Panic) -> Rc<str> {
        let why: Rc<str> = panic.error.as_str().into();
        self.failure = Some(why.clone());
        self.caller.tell(panic);
        why
    }

    fn work<R>(&mut self, body: impl FnOnce(&mut Port) -> R) -> (Result<R, Rc<str>>, Work) {
        if let Some(why) = &self.failure {
            return (Err(why.clone()), Work::default());
        }
        let mut had_keyboard = None;
        let worked = attempt(|| {
            had_keyboard = self.handle.focused_in_app();
            let result = body(self);
            trip!("the end of a port's work");
            let mut work = Work::default();
            while let Some(slip) = self.next_event() {
                work.events.push(slip);
            }
            work.lost_keyboard = had_keyboard.filter(|_| self.handle.focused_in_app() != had_keyboard);
            self.owes_update = self.handle.needs_update() || !self.is_refused && self.handle.tooltip_changed();
            self.show_new();
            (result, work)
        });
        match worked {
            Ok((result, work)) => (Ok(result), work),
            Err(panic) => (Err(self.fail(&panic)), Work { lost_keyboard: had_keyboard, ..Work::default() }),
        }
    }

    pub fn run<R>(&mut self, now: Option<f64>, body: impl FnOnce(&mut Handle) -> R) -> (Result<R, Rc<str>>, Work) {
        self.work(|port| {
            if let Some(now) = now
                && port.is_shown
            {
                port.handle.advance(now);
            }
            body(&mut port.handle)
        })
    }

    pub fn misfit(&self, theme: impl FnOnce() -> Option<Theme>) -> Option<String> {
        let why = self.handle.misfit(theme)?;
        let page = self.caller.page.borrow();
        Some(if page.is_empty() { why } else { format!("{page}: {why}") })
    }

    pub fn speak(&self, language: &str) {
        if **self.caller.language.borrow() != *language {
            self.caller.language.replace(language.into());
        }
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

    pub fn takes_its_content_s_size(&self) -> bool {
        self.size.is_some_and(|size| size.x.is_infinite() || size.y.is_infinite())
    }

    pub fn needs_update(&self) -> bool {
        let can_update = self.failure.is_none() && self.is_shown && self.size.is_some();
        can_update && (self.owes_update || self.is_refused && self.is_resized())
    }

    fn is_resized(&self) -> bool {
        self.seen.as_ref().is_some_and(|seen| {
            let size = taken(self.size, seen.picture.size());
            (size.x, size.y) != (seen.size.x, seen.size.y)
        })
    }

    pub fn show(&mut self, shown: bool) -> bool {
        let is_new = core::mem::replace(&mut self.is_shown, shown) != shown;
        self.arrives |= is_new && shown;
        if is_new && !shown && !self.arrives {
            self.handle.hide();
        }
        is_new
    }

    pub fn has_matched(&self) -> bool {
        self.has_matched
    }

    pub fn is_shown(&self) -> bool {
        self.is_shown
    }

    pub fn may_cross(&self, now: f64) -> bool {
        let is_laid_out = self.failure.is_none() && self.is_shown && self.size.is_some();
        let is_due = self.arrives || self.owes_update || self.next <= now;
        self.has_matched && is_laid_out && is_due && (!self.is_refused || self.handle.needs_update())
    }

    pub fn crossing(&mut self, now: f64, utc: f64) -> (Result<Crossing, Rc<str>>, Work) {
        let arrives = self.arrives;
        self.run(None, |handle| handle.crossing(now, utc, arrives))
    }

    pub fn send_off(&mut self, name: Rc<str>) {
        self.handle.send_off(name);
    }

    pub fn fly(&mut self, flight: Flight) {
        self.handle.fly(flight);
    }

    pub fn forget_flights(&mut self) {
        self.handle.forget_flights();
    }

    pub fn shows(&self, page: &Page) -> bool {
        self.failure.is_none() && self.handle.shows(page)
    }

    pub fn reopen(&mut self, page: &Page) -> Result<Opened, Refusal> {
        match self.attempt(|handle| handle.open(page)) {
            Ok(opened) => opened.map_err(|(status, error)| (status, page.about(&error))),
            Err(why) => Err((LOOM_FAILED, why.as_ref().into())),
        }
    }

    pub fn replace(&mut self, page: &Page, opened: Opened) -> Work {
        self.is_refused = false;
        self.caller.page.replace(page.name().into());
        let (replaced, work) = self.run(None, |handle| {
            handle.replace(page, opened, ptr::null_mut());
            handle.has_matched()
        });
        self.has_matched = replaced == Ok(true);
        work
    }

    fn next_event(&mut self) -> Option<Slip> {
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
        Some(Slip { event, storage })
    }

    pub fn update(&mut self, now: f64, utc: f64, scrolled: Vec<LoomId>, is_held: bool) -> (bool, Work) {
        self.next = f64::INFINITY;
        self.handle.hold(is_held);
        let (updated, work) = self.work(|port| {
            let is_new = port.renew(now, utc);
            let is_undrawn = |item: &LoomId| is_new && !port.handle.draws(*item);
            let undrawn = scrolled.iter().copied().filter(is_undrawn).collect();
            (is_new, undrawn)
        });
        let (is_new, undrawn) = updated.unwrap_or_else(|_| (self.bury(), scrolled));
        (is_new, Work { undrawn, ..work })
    }

    fn renew(&mut self, now: f64, utc: f64) -> bool {
        if !self.is_shown {
            return self.seen.is_none() && self.wait(NOT_SHOWN);
        }
        if self.size.is_none() {
            return self.wait(NO_SIZE);
        }
        if self.is_refused && !self.handle.needs_update() {
            let why = self.seen.as_ref().map(|seen| seen.why.clone());
            return why.is_some_and(|why| self.wait(&why));
        }
        let update = match self.handle.update(now, utc) {
            Err(missing) => {
                self.is_refused = true;
                return self.wait(&missing);
            }
            Ok(update) => unsafe { *update },
        };
        self.is_refused = false;
        self.arrives = false;
        self.next = update.next;
        self.see(update, now)
    }

    pub fn measure(&mut self, now: f64, utc: f64) -> (Result<Result<LoomPoint, String>, Rc<str>>, Work) {
        let size = self.size;
        if size.is_none() {
            return (Ok(Err(NO_SIZE.into())), Work::default());
        }
        self.run(None, |handle| handle.measure(now, utc).map(|natural| taken(size, natural)))
    }

    fn see(&mut self, update: views::LoomUpdate, now: f64) -> bool {
        let is_new = self.seen.is_none();
        let seen = self.seen.get_or_insert_with(Seen::new);
        let picture = self.handle.picture();
        let is_redrawn = !Rc::ptr_eq(picture, &seen.picture);
        let is_silenced = update.spoken_count == 0 && !self.heard.is_empty();
        let is_respoken = is_silenced || self.handle.speech_changed();
        if is_redrawn {
            seen.picture.leave_texts(&self.caller.app, self.caller.forgotten.take());
        } else {
            picture.leave_undrawn_texts(&self.caller.app, self.caller.forgotten.take());
        }
        trip!("a new picture");
        let new = Seen {
            state: LOOM_PORT_READY,
            why: loom_page::drawing::empty(),
            size: taken(self.size, self.handle.natural_size()),
            picture: picture.clone(),
            update,
            flying_until: self.handle.flying_until(),
        };
        let is_removed = update.removed_count > 0;
        let is_changed = is_new || is_redrawn || is_removed || is_respoken || seen.differs(&new, now);
        if is_changed {
            self.coming = Some(Coming { seen: new, is_respoken });
        }
        is_changed
    }

    fn show_new(&mut self) {
        let Some(Coming { seen, is_respoken }) = self.coming.take() else { return };
        if is_respoken {
            let (from, count) = (seen.update.spoken, seen.update.spoken_count);
            let spoken: &[LoomSpoken] =
                if count == 0 { &[] } else { unsafe { core::slice::from_raw_parts(from, count) } };
            self.heard.clear();
            self.heard.extend(spoken.iter().map(|s| LoomSpokenGone { item: s.item, part: s.part }));
        }
        self.outermost.clear();
        self.outermost.extend(seen.picture.outermost());
        self.seen = Some(seen);
    }

    fn wait(&mut self, why: &str) -> bool {
        let is_same = !self.is_resized();
        let seen = self.seen.get_or_insert_with(Seen::new);
        if is_same && seen.state == LOOM_PORT_WAITS && *seen.why == *why {
            return false;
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
        true
    }

    fn bury(&mut self) -> bool {
        let Some(why) = self.failure.clone() else { return false };
        self.coming = None;
        let seen = self.seen.get_or_insert_with(Seen::new);
        if seen.state == LOOM_PORT_FAILED {
            return false;
        }
        *seen = Seen {
            state: LOOM_PORT_FAILED,
            why,
            size: seen.size,
            update: views::LoomUpdate {
                removed: self.outermost.as_ptr(),
                removed_count: self.outermost.len(),
                spoken_removed: self.heard.as_ptr(),
                spoken_removed_count: self.heard.len(),
                ..crate::view::empty_update()
            },
            ..Seen::new()
        };
        true
    }

    pub fn told(&self) -> LoomPortUpdate {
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
            flying_until: seen.flying_until,
        };
        (frame, seen.picture, seen.why)
    }

    pub fn free(self) -> Remains {
        let Port { handle, caller, seen, outermost, heard, .. } = self;
        let (mut handle, caller) = (ManuallyDrop::new(handle), ManuallyDrop::new(caller));
        let mut lists = None;
        let freed = attempt(|| {
            trip!("a freed port");
            lists = Some(handle.take_lists());
            let last = handle.picture().clone();
            let is_freed = unsafe { free(Box::into_raw(ManuallyDrop::take(&mut handle))) };
            last.leave_texts(&caller.app, caller.forgotten.take());
            drop(seen);
            is_freed
        });
        match freed.flatten() {
            Ok(()) => drop(ManuallyDrop::into_inner(caller)),
            Err(panic) => caller.tell(&panic),
        }
        Remains { _lists: lists, _removed: outermost, _heard: heard }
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
    _lists: Option<Lists>,
    _removed: Vec<LoomId>,
    _heard: Vec<LoomSpokenGone>,
}
