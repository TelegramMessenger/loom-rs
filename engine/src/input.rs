use std::rc::Rc;

use loom_page::Value;
use loom_page::keys::Key;
use loom_page::view::{Act, To};

use crate::ffi::*;
use crate::{bytes, view};

pub type Read<T> = Result<T, &'static str>;

pub fn time(now: f64) -> Read<f64> {
    if now.is_finite() { Ok(now) } else { Err("now isn't a finite number") }
}

pub unsafe fn text<'a>(text: LoomString, problem: &'static str) -> Read<&'a str> {
    unsafe { bytes(text) }.and_then(|b| str::from_utf8(b).ok()).ok_or(problem)
}

pub unsafe fn value(value: *const LoomValue) -> Read<Value> {
    unsafe { view::from_app(value) }.ok_or("the value is too big, too deep or not UTF-8")
}

pub unsafe fn arguments(values: *const LoomValue, count: usize) -> Read<Vec<Value>> {
    unsafe { view::arguments(values, count) }.ok_or("an argument is too big, too deep or not UTF-8")
}

pub unsafe fn names(names: *const LoomString, count: usize) -> Read<Box<[Rc<str>]>> {
    if names.is_null() && count != 0 {
        return Err("no names");
    }
    let given = if count == 0 { &[] } else { unsafe { core::slice::from_raw_parts(names, count) } };
    given.iter().map(|&name| unsafe { text(name, "a name isn't UTF-8") }.map(Rc::from)).collect()
}

pub unsafe fn edits(changes: *const LoomRowChange, count: usize) -> Read<Vec<(u64, u64, u64)>> {
    if count > 0 && changes.is_null() {
        return Err("the changes are missing");
    }
    let edit = |i| {
        let c = unsafe { changes.add(i).read_unaligned() };
        (c.first, c.removed, c.added)
    };
    Ok((0..count).map(edit).collect())
}

pub unsafe fn pointer(pointer: *const LoomPointer, result: *mut LoomPointerResult) -> Read<LoomPointer> {
    if pointer.is_null() || result.is_null() {
        return Err("no pointer, or no place for the result");
    }
    let p = unsafe { pointer.read_unaligned() };
    let numbers = [p.position.x, p.position.y, p.wheel.x, p.wheel.y, p.amount, p.time];
    if numbers.iter().any(|n| !n.is_finite()) {
        return Err("a pointer's position, wheel, amount or time is not a number");
    }
    if p.action > LOOM_POINTER_ROTATE || p.phase > LOOM_PHASE_CANCELLED {
        return Err("no such pointer action or phase");
    }
    Ok(p)
}

pub unsafe fn key<'a>(key: *const LoomKey, result: *mut LoomKeyResult) -> Read<(Key<'a>, f64)> {
    if key.is_null() || result.is_null() {
        return Err("no key, or no place for the result");
    }
    let k = unsafe { key.read_unaligned() };
    if !k.time.is_finite() {
        return Err("a key's time is not a number");
    }
    let name = unsafe { text(k.name, "a key's name isn't UTF-8") }?;
    let key = Key { name, modifiers: k.modifiers, field: k.field, down: k.down, repeats: k.repeats, sends: k.sends };
    Ok((key, k.time))
}

pub fn focus(focus: LoomFocus, item: LoomId, part: u32) -> Read<To> {
    match focus {
        LOOM_FOCUS_NONE => Ok(To::Nothing),
        LOOM_FOCUS_ITEM => Ok(To::Item(item, part)),
        LOOM_FOCUS_FIRST => Ok(To::First),
        LOOM_FOCUS_LAST => Ok(To::Last),
        LOOM_FOCUS_PRESSED => Ok(To::Pressed),
        _ => Err("no such focus"),
    }
}

pub fn act(action: LoomSpokenAction, index: u32) -> Read<Act> {
    match action {
        LOOM_DO_PRESS => Ok(Act::Press),
        LOOM_DO_MENU => Ok(Act::Menu),
        LOOM_DO_SHOW => Ok(Act::Show),
        LOOM_DO_OTHER => Ok(Act::Other(index)),
        _ => Err("no such action"),
    }
}
