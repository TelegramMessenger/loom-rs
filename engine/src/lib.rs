//! The engine. Its interface is `include/loom.h`, and [`ffi`] has its types.

#![allow(clippy::missing_safety_doc, reason = "loom.h says what each call expects")]

pub mod ffi;

use core::ffi::c_void;
use core::ptr;
use std::cell::Cell;

use ffi::*;

thread_local! {
    static ERROR: Cell<&'static str> = const { Cell::new("") };
}

const NOT_YET: &str = "the engine can't do this yet";
const OTHER_INTERFACE: &str = "the app and the engine were built with different versions of loom.h";

fn fail(error: &'static str) -> LoomStatus {
    ERROR.with(|last| last.set(error));
    LOOM_BAD_CALL
}

fn string(text: &'static str) -> LoomString {
    LoomString { data: text.as_ptr().cast(), size: text.len() }
}

unsafe fn clear<T>(out: *mut *mut T) {
    if !out.is_null() {
        unsafe { *out = ptr::null_mut() };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_answer(_answer: *mut LoomAnswer, _value: *const LoomValue) {}

#[unsafe(no_mangle)]
pub extern "C" fn loom_error() -> LoomString {
    string(ERROR.with(Cell::get))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_page_load(_data: *const c_void, _size: usize, page: *mut *mut LoomPage) -> LoomStatus {
    unsafe { clear(page) };
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_page_free(_page: *mut LoomPage) {}

#[unsafe(no_mangle)]
pub extern "C" fn loom_page_meta(_page: *const LoomPage, _name: LoomString, _value: *mut LoomValue) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_create(
    interface_version: u32,
    _page: *mut LoomPage,
    _app: *const LoomApp,
    view: *mut *mut LoomView,
) -> LoomStatus {
    unsafe { clear(view) };
    if interface_version != LOOM_INTERFACE {
        return fail(OTHER_INTERFACE);
    }
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_free(_view: *mut LoomView) {}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_theme(_view: *mut LoomView, _theme: *const LoomTheme) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_language(_view: *mut LoomView) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_resize(_view: *mut LoomView, _width: f64, _height: f64, _scale: f64) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_reload(_view: *mut LoomView, _page: *mut LoomPage) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_view_update(
    _view: *mut LoomView,
    _now: f64,
    update: *mut *const LoomUpdate,
) -> LoomStatus {
    if !update.is_null() {
        unsafe { *update = ptr::null() };
    }
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_next_event(_view: *mut LoomView) -> *const LoomEvent {
    ptr::null()
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_set(_view: *mut LoomView, _name: LoomString, _value: *const LoomValue) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_send(
    _view: *mut LoomView,
    _event: LoomString,
    _arguments: *const LoomValue,
    _count: usize,
) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_deliver(_view: *mut LoomView, _subscription: u64, _value: *const LoomValue) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_rows_changed(
    _view: *mut LoomView,
    _list: u64,
    _changes: *const LoomRowChange,
    _count: usize,
) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_pointer(
    _view: *mut LoomView,
    _pointer: *const LoomPointer,
    _result: *mut LoomPointerResult,
) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_key(_view: *mut LoomView, _key: *const LoomKey, _result: *mut LoomKeyResult) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_focus(_view: *mut LoomView, _focus: LoomFocus, _item: LoomId) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_scrolled(_view: *mut LoomView, _scroll: LoomId, _at: f64, _rest: f64) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_changed(
    _view: *mut LoomView,
    _item: LoomId,
    _value: *const LoomValue,
    _done: bool,
) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_do(
    _view: *mut LoomView,
    _item: LoomId,
    _action: LoomSpokenAction,
    _index: u32,
) -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_find(_view: *mut LoomView, _name: LoomString) -> LoomId {
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_at(_view: *mut LoomView, _now: f64, _point: LoomPoint) -> LoomId {
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_corners(_view: *mut LoomView, _now: f64, _item: LoomId, _corners: *mut LoomPoint) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_page_compile(
    _source: LoomString,
    _library: LoomString,
    page: *mut *mut LoomPage,
) -> LoomStatus {
    unsafe { clear(page) };
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_saved_open(
    interface_version: u32,
    _json: LoomString,
    _app: *const LoomApp,
    view: *mut *mut LoomView,
) -> LoomStatus {
    unsafe { clear(view) };
    if interface_version != LOOM_INTERFACE {
        return fail(OTHER_INTERFACE);
    }
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_saved_next(_view: *mut LoomView) -> bool {
    false
}

#[unsafe(no_mangle)]
pub extern "C" fn loom_view_save(_view: *mut LoomView) -> LoomString {
    string("")
}
