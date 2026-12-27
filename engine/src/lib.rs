//! The engine. Its interface is `include/loom.h`, and [`ffi`] has its types. The functions of a view are here, with the
//! types of `include/views/loom.h`.

#![allow(clippy::missing_safety_doc, reason = "loom.h says what each call expects")]

mod allocator;
mod context;
mod drawn;
pub mod ffi;
mod page;
mod spoken;
mod view;

use core::ffi::c_void;
use core::mem::{self, ManuallyDrop};
use core::ptr;
use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;

use ffi::views::*;
use loom_page::curve::Shape;
use loom_page::keys::Key;
use loom_page::look::{Edge, EdgeGradient, Font, NamedFont, Theme};
use loom_page::view::{Act, To};
use page::Page;
use view::{Guard, Handle, Shell};

pub use allocator::Allocator;
pub use context::*;
pub use drawn::Drawn;
pub use view::measure_text;

thread_local! {
    static ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

const NOT_YET: &str = "the engine can't do this yet";
const OTHER_INTERFACE: &str = "the app and the engine were built with different versions of loom.h";

fn report(status: LoomStatus, error: &str) -> LoomStatus {
    ERROR.with(|last| {
        let mut last = last.borrow_mut();
        last.clear();
        last.push_str(error);
    });
    status
}

fn fail(error: &str) -> LoomStatus {
    report(LOOM_BAD_CALL, error)
}

fn caught<T>(view: *mut LoomView, otherwise: T, body: impl FnOnce() -> T) -> T {
    let payload = match panic::catch_unwind(AssertUnwindSafe(body)) {
        Ok(result) => return result,
        Err(payload) => payload,
    };
    let said = payload.downcast_ref::<&str>().copied().or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    let error = format!("the engine failed: {}", said.unwrap_or("a panic"));
    mem::forget(payload);
    if !view.is_null() {
        let shell = unsafe { &*view.cast::<Shell>() };
        if shell.is_home() {
            shell.fail(&error);
        }
    }
    report(LOOM_PAGE_FAILED, &error);
    otherwise
}

unsafe fn free<T>(object: *mut T) {
    if panic::catch_unwind(AssertUnwindSafe(|| unsafe { ptr::drop_in_place(object) })).is_ok() {
        drop(unsafe { Box::from_raw(object.cast::<ManuallyDrop<T>>()) });
    }
}

unsafe fn bytes<'a>(text: LoomString) -> Option<&'a [u8]> {
    if text.size == 0 {
        Some(&[])
    } else if text.data.is_null() {
        None
    } else {
        Some(unsafe { core::slice::from_raw_parts(text.data.cast(), text.size) })
    }
}

fn publish(page: Page, out: *mut *mut LoomPage) -> LoomStatus {
    unsafe { *out = Box::into_raw(Box::new(page)).cast() };
    report(LOOM_OK, "")
}

unsafe fn clear<T>(out: *mut *mut T) {
    if !out.is_null() {
        unsafe { *out = ptr::null_mut() };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_answer(answer: *mut LoomAnswer, value: *const LoomValue) {
    caught(ptr::null_mut(), (), || {
        if answer.is_null() {
            return;
        }
        let answer = unsafe { &mut *answer.cast::<view::Answer>() };
        answer.value = unsafe { view::from_app(value) };
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_error() -> LoomString {
    ERROR.with(|last| {
        let last = last.borrow();
        LoomString { data: last.as_ptr().cast(), size: last.len() }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_page_load(
    data: *const c_void,
    size: usize,
    name: LoomString,
    page: *mut *mut LoomPage,
) -> LoomStatus {
    caught(ptr::null_mut(), LOOM_PAGE_FAILED, || {
        if page.is_null() {
            return fail("no place for the page");
        }
        unsafe { clear(page) };
        if data.is_null() && size > 0 {
            return fail("no data");
        }
        let Some(name) = unsafe { bytes(name) }.and_then(|name| str::from_utf8(name).ok()) else {
            return fail("the name of the page must be UTF-8");
        };
        let data: &[u8] = if size == 0 { &[] } else { unsafe { core::slice::from_raw_parts(data.cast(), size) } };
        match Page::load(data) {
            Ok(loaded) => publish(loaded, page),
            Err(error) if name.is_empty() => report(LOOM_BAD_PAGE, &error),
            Err(error) => report(LOOM_BAD_PAGE, &format!("{name}: {error}")),
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_page_free(page: *mut LoomPage) {
    if !page.is_null() {
        unsafe { free(page.cast::<Page>()) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_page_meta(page: *const LoomPage, name: LoomString, value: *mut LoomValue) -> bool {
    caught(ptr::null_mut(), false, || {
        if page.is_null() || value.is_null() {
            return false;
        }
        let page = unsafe { &*page.cast::<Page>() };
        let Some(found) = unsafe { bytes(name) }.and_then(|name| page.meta(name)) else { return false };
        unsafe { *value = found };
        true
    })
}

const OTHER_THREAD: &str = "a view belongs to the thread that made it";

const INSIDE: &str = "the app called the view from inside one of its own callbacks";

unsafe fn handle<'a>(view: *mut LoomView) -> Result<Guard<'a>, LoomStatus> {
    if view.is_null() {
        return Err(fail("no view"));
    }
    let shell = unsafe { &*view.cast::<Shell>() };
    if !shell.is_home() {
        return Err(fail(OTHER_THREAD));
    }
    if let Some(error) = shell.failure() {
        return Err(report(LOOM_PAGE_FAILED, &error));
    }
    shell.enter().ok_or_else(|| fail(INSIDE))
}

fn wake(app: LoomApp) {
    if let Some(wake) = app.wake {
        unsafe { wake(app.context) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_create(
    interface_version: u32,
    page: *mut LoomPage,
    app: *const LoomApp,
    view: *mut *mut LoomView,
) -> LoomStatus {
    caught(ptr::null_mut(), LOOM_PAGE_FAILED, || {
        if view.is_null() {
            return fail("no place for the view");
        }
        unsafe { clear(view) };
        if interface_version != LOOM_INTERFACE {
            return fail(OTHER_INTERFACE);
        }
        if page.is_null() || app.is_null() {
            return fail("no page or no app");
        }
        match Shell::open(|at| unsafe { Handle::create(&*page.cast::<Page>(), &*app, at) }) {
            Ok(created) => {
                unsafe { *view = created };
                report(LOOM_OK, "")
            }
            Err((status, error)) => report(status, &error),
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_free(view: *mut LoomView) {
    if !view.is_null() && unsafe { &*view.cast::<Shell>() }.can_free() {
        unsafe { free(view.cast::<Shell>()) };
    }
}

unsafe fn edge_gradient(from: &LoomEdgeGradient) -> Option<EdgeGradient> {
    let edge = match from.from {
        LOOM_EDGE_TOP => Edge::Top,
        LOOM_EDGE_BOTTOM => Edge::Bottom,
        LOOM_EDGE_LEFT => Edge::Left,
        LOOM_EDGE_RIGHT => Edge::Right,
        _ => return None,
    };
    if from.stops.is_null() || from.stop_count == 0 || !(from.length.is_finite() && from.length > 0.0) {
        return None;
    }
    let stops = (0..from.stop_count).map(|i| {
        let stop = unsafe { from.stops.add(i).read_unaligned() };
        stop.at.is_finite().then_some((stop.at.clamp(0.0, 1.0), stop.color))
    });
    Some(EdgeGradient { from: edge, length: from.length, share: from.share, stops: stops.collect::<Option<_>>()? })
}

unsafe fn theme(theme: &LoomTheme) -> Option<Theme> {
    let positive = |value: f64| if value.is_finite() && value > 0.0 { value } else { 0.0 };
    let mut out = Theme {
        dark: theme.dark,
        right_to_left: theme.right_to_left,
        less_motion: theme.less_motion,
        screen_reader: theme.screen_reader,
        hold_time: positive(theme.hold_time),
        drag_distance: positive(theme.drag_distance),
        hover_keeps_press: theme.hover_keeps_press,
        hover_includes_parents: theme.hover_includes_parents,
        halves_up: theme.halves_up,
        ..Theme::default()
    };
    if theme.color_count > 0 {
        if theme.colors.is_null() {
            return None;
        }
        for i in 0..theme.color_count {
            let c = unsafe { theme.colors.add(i).read_unaligned() };
            let name = core::str::from_utf8(unsafe { bytes(c.name) }?).ok()?;
            out.colors.insert(name.into(), c.color);
            if !c.gradient.is_null() {
                let gradient = unsafe { edge_gradient(&c.gradient.read_unaligned()) }?;
                out.gradients.insert(name.into(), Rc::new(gradient));
            }
            let material = core::str::from_utf8(unsafe { bytes(c.material) }?).ok()?;
            if material.is_empty() {
                out.materials.remove(name);
            } else {
                out.materials.insert(name.into(), material.into());
            }
        }
    }
    if theme.font_count > 0 {
        if theme.fonts.is_null() {
            return None;
        }
        for i in 0..theme.font_count {
            let f = unsafe { theme.fonts.add(i).read_unaligned() };
            let name = core::str::from_utf8(unsafe { bytes(f.name) }?).ok()?;
            let family = core::str::from_utf8(unsafe { bytes(f.font.family) }?).ok()?;
            let size = if f.font.size.is_finite() && f.font.size > 0.0 { f.font.size } else { return None };
            let font = Font { family: family.into(), size, weight: f.font.weight.clamp(100, 900), flags: f.font.flags };
            let line_height = if f.line_height.is_finite() { f.line_height.max(0.0) } else { 0.0 };
            out.fonts.insert(name.into(), NamedFont { font, line_height });
        }
    }
    Some(out)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_theme(view: *mut LoomView, theme: *const LoomTheme) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        if theme.is_null() {
            return fail("no theme");
        }
        let Some(theme) = (unsafe { self::theme(&theme.read_unaligned()) }) else {
            return fail("a color or a font of the theme isn't valid");
        };
        if !theme.colors.contains_key("text") {
            return fail("the theme has no `text` color");
        }
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let quiet = !handle.needs_update();
        handle.set_theme(theme);
        let app = handle.app();
        drop(handle);
        if quiet {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_locale(view: *mut LoomView) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let quiet = !handle.needs_update();
        handle.locale();
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_resize(view: *mut LoomView, width: f64, height: f64, scale: f64) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        let valid = width >= 0.0 && height >= 0.0 && scale.is_finite() && scale > 0.0;
        if !valid {
            return fail("the size is not a size");
        }
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let quiet = !handle.needs_update();
        handle.resize(width, height, scale);
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_reload(view: *mut LoomView, page: *mut LoomPage) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        if page.is_null() {
            return fail("no page");
        }
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let quiet = !handle.needs_update();
        if let Err((status, error)) = handle.reload(unsafe { &*page.cast::<Page>() }, view) {
            return report(status, &error);
        }
        let app = handle.app();
        drop(handle);
        if quiet {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_update(
    view: *mut LoomView,
    now: f64,
    utc: f64,
    update: *mut *const LoomUpdate,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        if update.is_null() {
            return fail("no place for the update");
        }
        unsafe { *update = ptr::null() };
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        if !now.is_finite() || !utc.is_finite() {
            return fail("now or utc isn't a finite number");
        }
        match handle.update(now, utc) {
            Ok(made) => {
                unsafe { *update = made };
                report(LOOM_OK, "")
            }
            Err(missing) => report(LOOM_NOT_READY, &missing),
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_next_event(view: *mut LoomView) -> *const LoomEvent {
    caught(view, ptr::null(), || match unsafe { handle(view) } {
        Ok(mut handle) => handle.next_event(),
        Err(_) => ptr::null(),
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_watch(view: *mut LoomView, names: *const LoomString, count: usize) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        if names.is_null() && count != 0 {
            return fail("no names");
        }
        let given = if count == 0 { &[] } else { unsafe { core::slice::from_raw_parts(names, count) } };
        let read = |name: &LoomString| {
            let bytes = unsafe { bytes(*name) }?;
            core::str::from_utf8(bytes).ok().map(std::rc::Rc::from)
        };
        let Some(names) = given.iter().map(read).collect() else { return fail("a name isn't UTF-8") };
        handle.watch(names);
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_set(
    view: *mut LoomView,
    now: f64,
    name: LoomString,
    value: *const LoomValue,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let Some(name) = (unsafe { bytes(name) }).and_then(|b| core::str::from_utf8(b).ok()) else {
            return fail("the name isn't UTF-8");
        };
        let Some(value) = (unsafe { view::from_app(value) }) else {
            return fail("the value is too big, too deep or not UTF-8");
        };
        if !now.is_finite() {
            return fail("now isn't a finite number");
        }
        let quiet = !handle.needs_update();
        handle.advance(now);
        if !handle.set(name, value) {
            return fail("the page has no state of that name");
        }
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_send(
    view: *mut LoomView,
    now: f64,
    event: LoomString,
    arguments: *const LoomValue,
    count: usize,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let Some(name) = (unsafe { bytes(event) }).and_then(|b| core::str::from_utf8(b).ok()) else {
            return fail("the event's name isn't UTF-8");
        };
        let Some(args) = (unsafe { view::arguments(arguments, count) }) else {
            return fail("an argument is too big, too deep or not UTF-8");
        };
        if !now.is_finite() {
            return fail("now isn't a finite number");
        }
        let quiet = !handle.needs_update();
        handle.advance(now);
        handle.send(name, &args);
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_answer(
    view: *mut LoomView,
    now: f64,
    call: u64,
    value: *const LoomValue,
    failed: bool,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let Some(value) = (unsafe { view::from_app(value) }) else {
            return fail("the value is too big, too deep or not UTF-8");
        };
        if !now.is_finite() {
            return fail("now isn't a finite number");
        }
        let quiet = !handle.needs_update();
        handle.advance(now);
        handle.answer(call, if failed { Err(value) } else { Ok(value) });
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_deliver(
    view: *mut LoomView,
    now: f64,
    subscription: u64,
    value: *const LoomValue,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let Some(value) = (unsafe { view::from_app(value) }) else {
            return fail("the value is too big, too deep or not UTF-8");
        };
        if !now.is_finite() {
            return fail("now isn't a finite number");
        }
        let quiet = !handle.needs_update();
        handle.advance(now);
        handle.deliver(subscription, value);
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_rows_changed(
    view: *mut LoomView,
    now: f64,
    list: u64,
    changes: *const LoomRowChange,
    count: usize,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        if count > 0 && changes.is_null() {
            return fail("the changes are missing");
        }
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let edits: Vec<(u64, u64, u64)> = (0..count)
            .map(|i| {
                let c = unsafe { changes.add(i).read_unaligned() };
                (c.first, c.removed, c.added)
            })
            .collect();
        if !now.is_finite() {
            return fail("now isn't a finite number");
        }
        let quiet = !handle.needs_update();
        handle.advance(now);
        if let Err(problem) = handle.rows_changed(list, &edits) {
            return fail(problem);
        }
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_rows_held(
    view: *mut LoomView,
    list: u64,
    from: u64,
    first: *mut u64,
    count: *mut u64,
) -> bool {
    caught(view, false, || {
        let held = match unsafe { handle(view) } {
            Ok(handle) => handle.rows_held(list, from),
            Err(_) => None,
        };
        let (at, many) = held.unwrap_or((0, 0));
        if !first.is_null() {
            unsafe { first.write_unaligned(at) };
        }
        if !count.is_null() {
            unsafe { count.write_unaligned(many) };
        }
        held.is_some()
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_size_changed(view: *mut LoomView, item: LoomId) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        if item == 0 {
            return fail("no item has the id 0");
        }
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let quiet = !handle.needs_update();
        handle.size_changed(item);
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_pointer(
    view: *mut LoomView,
    pointer: *const LoomPointer,
    result: *mut LoomPointerResult,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        if pointer.is_null() || result.is_null() {
            return fail("no pointer, or no place for the result");
        }
        let p = unsafe { pointer.read_unaligned() };
        let numbers = [p.position.x, p.position.y, p.wheel.x, p.wheel.y, p.amount, p.time];
        if numbers.iter().any(|n| !n.is_finite()) {
            return fail("a pointer's position, wheel, amount or time is not a number");
        }
        if p.action > LOOM_POINTER_ROTATE || p.phase > LOOM_PHASE_CANCELLED {
            return fail("no such pointer action or phase");
        }
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let quiet = !handle.needs_update();
        handle.advance(p.time);
        let r = handle.pointer(&p);
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        unsafe { result.write_unaligned(r) };
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_key(
    view: *mut LoomView,
    key: *const LoomKey,
    result: *mut LoomKeyResult,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        if key.is_null() || result.is_null() {
            return fail("no key, or no place for the result");
        }
        let k = unsafe { key.read_unaligned() };
        if !k.time.is_finite() {
            return fail("a key's time is not a number");
        }
        let Some(name) = unsafe { bytes(k.name) }.and_then(|b| str::from_utf8(b).ok()) else {
            return fail("a key's name isn't UTF-8");
        };
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let quiet = !handle.needs_update();
        handle.advance(k.time);
        let key =
            Key { name, modifiers: k.modifiers, field: k.field, down: k.down, repeats: k.repeats, sends: k.sends };
        let used = match handle.key(&key) {
            Ok(used) => used,
            Err(problem) => return fail(problem),
        };
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        unsafe { result.write_unaligned(used) };
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_focus(
    view: *mut LoomView,
    now: f64,
    focus: LoomFocus,
    item: LoomId,
    part: u32,
    focused: *mut LoomId,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        let to = match focus {
            LOOM_FOCUS_NONE => To::Nothing,
            LOOM_FOCUS_ITEM => To::Item(item, part),
            LOOM_FOCUS_FIRST => To::First,
            LOOM_FOCUS_LAST => To::Last,
            LOOM_FOCUS_PRESSED => To::Pressed,
            _ => return fail("no such focus"),
        };
        if !now.is_finite() {
            return fail("now isn't a finite number");
        }
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let quiet = !handle.needs_update();
        handle.advance(now);
        let took = handle.focus(to);
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if !focused.is_null() {
            unsafe { focused.write_unaligned(took) };
        }
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_scrolled(
    view: *mut LoomView,
    now: f64,
    scroll: LoomId,
    at: f64,
    rest: f64,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        if !at.is_finite() || !rest.is_finite() {
            return fail("a scroll position is not a number");
        }
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        if !now.is_finite() {
            return fail("now isn't a finite number");
        }
        let quiet = !handle.needs_update();
        handle.advance(now);
        if !handle.scrolled(scroll, at, rest) {
            return fail("no scroll has that id");
        }
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_changed(
    view: *mut LoomView,
    now: f64,
    item: LoomId,
    value: *const LoomValue,
    done: bool,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let Some(value) = (unsafe { view::from_app(value) }) else {
            return fail("the value is too big, too deep or not UTF-8");
        };
        if !now.is_finite() {
            return fail("now isn't a finite number");
        }
        let quiet = !handle.needs_update();
        handle.advance(now);
        if let Err(why) = handle.changed(item, value, done) {
            return fail(why);
        }
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_do(
    view: *mut LoomView,
    now: f64,
    item: LoomId,
    part: u32,
    action: LoomSpokenAction,
    index: u32,
) -> LoomStatus {
    caught(view, LOOM_PAGE_FAILED, || {
        let act = match action {
            LOOM_DO_PRESS => Act::Press,
            LOOM_DO_MENU => Act::Menu,
            LOOM_DO_SHOW => Act::Show,
            LOOM_DO_OTHER => Act::Other(index),
            _ => return fail("no such action"),
        };
        if !now.is_finite() {
            return fail("now isn't a finite number");
        }
        let mut handle = match unsafe { handle(view) } {
            Ok(handle) => handle,
            Err(status) => return status,
        };
        let quiet = !handle.needs_update();
        handle.advance(now);
        handle.act(item, part, act);
        let woken = quiet && handle.needs_update();
        let app = handle.app();
        drop(handle);
        if woken {
            wake(app);
        }
        report(LOOM_OK, "")
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_find(view: *mut LoomView, name: LoomString) -> LoomId {
    caught(view, 0, || {
        let Some(name) = unsafe { bytes(name) }.and_then(|b| str::from_utf8(b).ok()) else { return 0 };
        if name.is_empty() {
            return 0;
        }
        match unsafe { handle(view) } {
            Ok(handle) => handle.find(name),
            Err(_) => 0,
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_curve_at(curve: *const LoomCurve, x: f64) -> f64 {
    caught(ptr::null_mut(), x, || {
        if curve.is_null() {
            return Shape::Linear.at(x);
        }
        Shape::from(unsafe { curve.read_unaligned() }).at(x)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_at(view: *mut LoomView, now: f64, point: LoomPoint) -> LoomId {
    caught(view, 0, || match unsafe { handle(view) } {
        Ok(mut handle) => handle.item_at(point.x, point.y, now),
        Err(_) => 0,
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_corners(
    view: *mut LoomView,
    now: f64,
    item: LoomId,
    corners: *mut LoomPoint,
) -> bool {
    caught(view, false, || {
        if corners.is_null() {
            return false;
        }
        let found = match unsafe { handle(view) } {
            Ok(mut handle) => handle.corners(item, now),
            Err(_) => return false,
        };
        let Some(found) = found else { return false };
        for (k, corner) in found.into_iter().enumerate() {
            unsafe { corners.add(k).write_unaligned(corner) };
        }
        true
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_page_compile(compile: *const LoomCompile, page: *mut *mut LoomPage) -> LoomStatus {
    caught(ptr::null_mut(), LOOM_PAGE_FAILED, || {
        if page.is_null() {
            return fail("no place for the page");
        }
        unsafe { clear(page) };
        if compile.is_null() {
            return fail("nothing to compile");
        }
        compile_page(unsafe { &*compile }, page)
    })
}

#[cfg(feature = "compiler")]
fn compile_page(what: &LoomCompile, page: *mut *mut LoomPage) -> LoomStatus {
    if page::compiling() {
        return fail("loom_page_compile was called from inside its own module callback");
    }
    let text = |s: LoomString| unsafe { bytes(s) }.and_then(|b| str::from_utf8(b).ok()).map(str::to_owned);
    let (Some(source), Some(name), Some(prelude)) = (text(what.source), text(what.name), text(what.prelude)) else {
        return fail("the source, its name and the prelude must be UTF-8");
    };
    if what.libraries.is_null() && what.library_count > 0 {
        return fail("no libraries");
    }
    let listed: &[LoomString] = if what.library_count == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(what.libraries, what.library_count) }
    };
    let mut libraries = Vec::with_capacity(listed.len());
    for &library in listed {
        let Some(library) = text(library) else { return fail("a library must be UTF-8") };
        libraries.push(library);
    }
    let sources = page::Sources {
        source,
        name,
        prelude,
        libraries,
        modules: what.module.is_some(),
        pixels: what.flags & LOOM_COMPILE_PIXELS != 0,
    };
    let string = |s: &str| LoomString { data: s.as_ptr().cast(), size: s.len() };
    let mut module = |path: &str, from: &str| -> page::Found {
        let missing = || format!("no module {path}");
        let callback = what.module.ok_or_else(missing)?;
        let none = LoomString { data: ptr::null(), size: 0 };
        let mut found = LoomModule { id: none, text: none };
        if !unsafe { callback(what.context, string(path), string(from), &mut found) } {
            return Err(missing());
        }
        match (text(found.id), text(found.text)) {
            (Some(id), Some(source)) => Ok((if id.is_empty() { path.to_owned() } else { id }, source)),
            _ => Err(format!("the module {path} must be UTF-8")),
        }
    };
    match page::compile(sources, &mut module).and_then(|bytes| Page::load(&bytes)) {
        Ok(compiled) => publish(compiled, page),
        Err(error) => report(LOOM_BAD_PAGE, &error),
    }
}

#[cfg(not(feature = "compiler"))]
fn compile_page(_: &LoomCompile, _: *mut *mut LoomPage) -> LoomStatus {
    fail("this engine was built without the compiler")
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_saved_open(
    interface_version: u32,
    _json: LoomString,
    _app: *const LoomApp,
    view: *mut *mut LoomView,
) -> LoomStatus {
    caught(ptr::null_mut(), LOOM_PAGE_FAILED, || {
        unsafe { clear(view) };
        if interface_version != LOOM_INTERFACE {
            return fail(OTHER_INTERFACE);
        }
        fail(NOT_YET)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_saved_next(_view: *mut LoomView) -> bool {
    caught(ptr::null_mut(), false, || false)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_save(_view: *mut LoomView) -> LoomString {
    LoomString { data: "".as_ptr().cast(), size: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[cfg(feature = "compiler")]
    fn text(s: &str) -> LoomString {
        LoomString { data: s.as_ptr().cast(), size: s.len() }
    }

    #[cfg(feature = "compiler")]
    fn error() -> String {
        let e = loom_error();
        String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(e.data.cast::<u8>(), e.size) }).into_owned()
    }

    struct Loud(Rc<()>);

    impl Drop for Loud {
        fn drop(&mut self) {
            panic!("dropping one of {}", Rc::strong_count(&self.0));
        }
    }

    #[test]
    fn freeing_what_panics_keeps_its_memory() {
        let kept = Rc::new(());
        unsafe { free(Box::into_raw(Box::new(Loud(kept.clone())))) };
        assert_eq!(Rc::strong_count(&kept), 1);
        unsafe { free(Box::into_raw(Box::new(kept.clone()))) };
        assert_eq!(Rc::strong_count(&kept), 1);
    }

    #[test]
    fn every_export_catches_panics() {
        let source = include_str!("lib.rs").replace("\r\n", "\n");
        let mut exports = 0;
        for (at, _) in source.match_indices("extern \"C\" fn loom_") {
            let name = &source[at + 14..][..source[at + 14..].find('(').unwrap()];
            let body = &source[at..][source[at..].find("{\n").unwrap()..];
            let first = body.lines().nth(1).unwrap().trim();
            let plain = ["loom_error", "loom_view_save", "loom_page_free", "loom_view_free"].contains(&name);
            assert!(plain || first.starts_with("caught("), "{name} doesn't catch panics");
            exports += 1;
        }
        assert!(exports > 30, "{exports}");
    }

    #[cfg(feature = "compiler")]
    #[test]
    fn a_panic_fails_the_view_for_good() {
        let mut page = ptr::null_mut();
        let mut view = ptr::null_mut();
        let app: LoomApp = unsafe { mem::zeroed() };
        unsafe {
            let compile = LoomCompile {
                source: text("title \"T\"\nText(\"a\").id(\"a\")\n"),
                name: text(""),
                prelude: text(""),
                libraries: ptr::null(),
                library_count: 0,
                context: ptr::null_mut(),
                module: None,
                flags: 0,
            };
            assert_eq!(loom_page_compile(&compile, &mut page), LOOM_OK);
            assert_eq!(loom_view_create(LOOM_INTERFACE, page, &app, &mut view), LOOM_OK, "{}", error());
            loom_page_free(page);
            assert_eq!(loom_view_resize(view, 100.0, 100.0, 1.0), LOOM_OK);

            let status = caught(view, LOOM_PAGE_FAILED, || -> LoomStatus {
                let _inside = handle(view).unwrap();
                panic!("on purpose");
            });
            assert_eq!(status, LOOM_PAGE_FAILED);
            assert_eq!(error(), "the engine failed: on purpose");

            let mut update = ptr::null();
            assert_eq!(loom_view_update(view, 1.0, 1.0, &mut update), LOOM_PAGE_FAILED);
            assert_eq!(error(), "the engine failed: on purpose", "a later call says why, not that the view is busy");
            assert_eq!(loom_view_resize(view, 100.0, 100.0, 1.0), LOOM_PAGE_FAILED);
            assert!(loom_view_next_event(view).is_null());
            loom_view_free(view);
        }
        assert_eq!(caught(ptr::null_mut(), 7, || panic!("{}", String::from("owned"))), 7);
        assert_eq!(error(), "the engine failed: owned");
    }
}
