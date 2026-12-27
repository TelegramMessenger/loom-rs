use core::ptr;

use crate::ffi::*;
use crate::{NOT_YET, OTHER_INTERFACE, clear, fail};

fn not_yet() -> LoomStatus {
    fail(NOT_YET)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_create(
    interface_version: u32,
    _: *const LoomApp,
    context: *mut *mut LoomContext,
) -> LoomStatus {
    unsafe { clear(context) };
    if interface_version != LOOM_INTERFACE {
        return fail(OTHER_INTERFACE);
    }
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_frame_free(_: *const LoomFrame) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_frame_sample(_: *const LoomFrame, _: f64, _: *mut LoomSample, _: usize) -> usize {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_answer_failed(_: *mut LoomAnswer, _: LoomString) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_free(_: *mut LoomContext) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_locale(_: *mut LoomContext) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_environment(_: *mut LoomContext, _: *const LoomEnvironment) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_environment(
    _: *mut LoomContext,
    _: LoomRoot,
    _: *const LoomEnvironment,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_environment(
    _: *mut LoomContext,
    _: LoomPort,
    _: *const LoomEnvironment,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_create(
    _: *mut LoomContext,
    _: *const LoomRootSettings,
    _: *mut LoomRoot,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_free(_: *mut LoomContext, _: LoomRoot) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_settings(
    _: *mut LoomContext,
    _: LoomRoot,
    _: *const LoomRootSettings,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_reload(
    _: *mut LoomContext,
    _: LoomRoot,
    _: *const LoomPageSwap,
    _: usize,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_update(
    _: *mut LoomContext,
    _: LoomRoot,
    _: f64,
    _: f64,
    _: *mut *const LoomUpdate,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_create(
    _: *mut LoomContext,
    _: LoomRoot,
    _: *const LoomPage,
    _: u64,
    _: *mut LoomPort,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_free(_: *mut LoomContext, _: LoomPort) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_resize(_: *mut LoomContext, _: LoomPort, _: f64, _: f64) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_measure(
    _: *mut LoomContext,
    _: LoomPort,
    _: f64,
    _: f64,
    _: *mut LoomPoint,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_show(_: *mut LoomContext, _: LoomPort, _: bool) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_next_event(_: *mut LoomContext) -> *const LoomEvent {
    ptr::null()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_event_free(_: *mut LoomContext, _: *const LoomEvent) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_set(
    _: *mut LoomContext,
    _: LoomPort,
    _: f64,
    _: LoomString,
    _: *const LoomValue,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_watch(
    _: *mut LoomContext,
    _: LoomPort,
    _: *const LoomString,
    _: usize,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_send(
    _: *mut LoomContext,
    _: LoomPort,
    _: f64,
    _: LoomString,
    _: *const LoomValue,
    _: usize,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_answer(
    _: *mut LoomContext,
    _: f64,
    _: u64,
    _: *const LoomValue,
    _: bool,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_deliver(_: *mut LoomContext, _: f64, _: u64, _: *const LoomValue) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_rows_changed(
    _: *mut LoomContext,
    _: LoomPort,
    _: f64,
    _: u64,
    _: *const LoomRowChange,
    _: usize,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_rows_held(
    _: *mut LoomContext,
    _: LoomPort,
    _: u64,
    _: u64,
    _: *mut u64,
    _: *mut u64,
) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_size_changed(_: *mut LoomContext, _: LoomPort, _: LoomId) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_pointer(
    _: *mut LoomContext,
    _: LoomPort,
    _: *const LoomPointer,
    _: *mut LoomPointerResult,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_key(
    _: *mut LoomContext,
    _: LoomPort,
    _: *const LoomKey,
    _: *mut LoomKeyResult,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_focus(
    _: *mut LoomContext,
    _: LoomPort,
    _: f64,
    _: LoomFocus,
    _: LoomId,
    _: u32,
    _: *mut LoomId,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_scrolled(
    _: *mut LoomContext,
    _: LoomPort,
    _: f64,
    _: LoomId,
    _: f64,
    _: f64,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_changed(
    _: *mut LoomContext,
    _: LoomPort,
    _: f64,
    _: LoomId,
    _: *const LoomValue,
    _: bool,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_do(
    _: *mut LoomContext,
    _: LoomPort,
    _: f64,
    _: LoomId,
    _: u32,
    _: LoomSpokenAction,
    _: u32,
) -> LoomStatus {
    not_yet()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_find(_: *mut LoomContext, _: LoomPort, _: LoomString) -> LoomId {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_at(_: *mut LoomContext, _: LoomPort, _: f64, _: LoomPoint) -> LoomId {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_corners(
    _: *mut LoomContext,
    _: LoomPort,
    _: f64,
    _: LoomId,
    _: *mut LoomPoint,
) -> bool {
    false
}
