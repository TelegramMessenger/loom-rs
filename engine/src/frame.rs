use core::mem::MaybeUninit;
use core::{ptr, slice};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use loom_page::drawing::Look;

use crate::ffi::{self, *};

const WORD: usize = size_of::<u64>();
const CHUNK: usize = 512;

#[derive(Default)]
struct Arena {
    chunks: Vec<Box<[MaybeUninit<u64>]>>,
    used: usize,
}

impl Arena {
    fn copy<T: Copy>(&mut self, from: &[T]) -> *const T {
        const { assert!(align_of::<T>() <= WORD) };
        if from.is_empty() {
            return ptr::null();
        }
        let words = size_of_val(from).div_ceil(WORD);
        let room = self.chunks.last().map_or(0, |c| c.len() - self.used);
        if room < words {
            let next = self.chunks.last().map_or(CHUNK, |c| c.len() * 2);
            self.chunks.push(Box::new_uninit_slice(next.max(words)));
            self.used = 0;
        }
        let Some(chunk) = self.chunks.last_mut() else { return ptr::null() };
        let at = chunk[self.used..].as_mut_ptr().cast::<T>();
        self.used += words;
        unsafe { ptr::copy_nonoverlapping(from.as_ptr(), at, from.len()) };
        at
    }

    fn copy_one<T: Copy>(&mut self, from: T) -> *const T {
        self.copy(slice::from_ref(&from))
    }

    unsafe fn copy_at<T: Copy>(&mut self, from: *const T, change: impl FnOnce(&mut Arena, &mut T)) -> *const T {
        if from.is_null() {
            return from;
        }
        let mut copied = unsafe { *from };
        change(self, &mut copied);
        self.copy_one(copied)
    }

    unsafe fn copy_list<T: Copy>(&mut self, from: *const T, count: usize) -> *const T {
        self.copy(unsafe { list(from, count) })
    }

    unsafe fn string(&mut self, from: LoomString) -> LoomString {
        LoomString { data: unsafe { self.copy_list(from.data, from.size) }, size: from.size }
    }

    unsafe fn value(&mut self, from: &LoomValue) -> LoomValue {
        let as_ = match from.kind {
            LOOM_VALUE_STRING => LoomValueAs { string: unsafe { self.string(from.as_.string) } },
            LOOM_VALUE_ITEMS => {
                let items = unsafe { from.as_.items };
                let copied: Vec<_> =
                    unsafe { list(items.data, items.size) }.iter().map(|v| unsafe { self.value(v) }).collect();
                LoomValueAs { items: LoomValueItems { data: self.copy(&copied), size: items.size } }
            }
            LOOM_VALUE_RECORD => {
                let record = unsafe { from.as_.record };
                let field =
                    |f: &LoomField| unsafe { LoomField { name: self.string(f.name), value: self.value(&f.value) } };
                let copied: Vec<_> = unsafe { list(record.data, record.size) }.iter().map(field).collect();
                LoomValueAs { record: LoomValueRecord { data: self.copy(&copied), size: record.size } }
            }
            _ => from.as_,
        };
        LoomValue { kind: from.kind, as_ }
    }

    unsafe fn edge_gradient(&mut self, from: *const LoomEdgeGradient) -> *const LoomEdgeGradient {
        unsafe { self.copy_at(from, |a, g| g.stops = a.copy_list(g.stops, g.stop_count)) }
    }

    unsafe fn style(&mut self, from: *const LoomStyle) -> *const LoomStyle {
        let change = |a: &mut Arena, s: &mut LoomStyle| unsafe {
            if !s.matrix.is_null() {
                s.matrix = a.copy_list(s.matrix, 16);
            }
            s.gradient = a.copy_at(s.gradient, |a, g| g.stops = a.copy_list(g.stops, g.stop_count));
            s.border = a.copy_at(s.border, |a, b| b.gradient = a.edge_gradient(b.gradient));
            s.shadow = a.copy_at(s.shadow, |_, _| {});
        };
        unsafe { self.copy_at(from, change) }
    }

    unsafe fn content(&mut self, kind: LoomItemKind, from: ffi::views::LoomItemAs) -> LoomItemAs {
        unsafe {
            match kind {
                LOOM_ITEM_TEXT => {
                    let mut text = LoomText::from(&*from.text);
                    text.runs = self.copy_list(text.runs, text.run_count);
                    LoomItemAs { text: self.copy_one(text) }
                }
                LOOM_ITEM_IMAGE => LoomItemAs { image: self.copy_at(from.image, |_, _| {}) },
                LOOM_ITEM_PATH => {
                    let change = |a: &mut Arena, p: &mut LoomPath| {
                        p.steps = a.copy_list(p.steps, p.step_count);
                        p.points = a.copy_list(p.points, p.point_count);
                    };
                    LoomItemAs { path: self.copy_at(from.path, change) }
                }
                LOOM_ITEM_CONTROL => {
                    let mut control = LoomControl::from(&*from.control);
                    control.titles = self.copy_list(control.titles, control.title_count);
                    LoomItemAs { control: self.copy_one(control) }
                }
                LOOM_ITEM_FIELD => LoomItemAs { field: self.copy_one(LoomFieldItem::from(&*from.field)) },
                LOOM_ITEM_CONTENT => LoomItemAs { content: self.copy_one(LoomContent::from(&*from.content)) },
                LOOM_ITEM_SCROLL => LoomItemAs { scroll: self.copy_at(from.scroll, |_, _| {}) },
                _ => LoomItemAs { text: ptr::null() },
            }
        }
    }

    unsafe fn item(&mut self, from: &ffi::views::LoomItem) -> LoomItem {
        unsafe {
            let swipe = |a: &mut Arena, s: &mut LoomSwipe| {
                s.leading = a.copy_list(s.leading, s.leading_count);
                s.trailing = a.copy_list(s.trailing, s.trailing_count);
            };
            let mut animations = list(from.animations, from.animation_count).to_vec();
            for animation in &mut animations {
                animation.keys = self.copy_list(animation.keys, animation.key_count);
            }
            LoomItem {
                id: from.id,
                kind: from.kind,
                flags: from.flags,
                frame: from.frame,
                name: from.name,
                style: self.style(from.style),
                sticky: self.copy_at(from.sticky, |_, _| {}),
                lift: self.copy_at(from.lift, |_, _| {}),
                swipe: self.copy_at(from.swipe, swipe),
                animations: self.copy(&animations),
                animation_count: animations.len(),
                modifiers: self.copy_at(from.modifiers, |a, v| *v = a.value(v)),
                as_: self.content(from.kind, from.as_),
            }
        }
    }
}

unsafe fn list<'a, T>(from: *const T, count: usize) -> &'a [T] {
    if count == 0 { &[] } else { unsafe { slice::from_raw_parts(from, count) } }
}

#[derive(Default)]
pub struct Picture {
    places: Vec<LoomPlace>,
    _items: Box<[LoomItem]>,
    _arena: Arena,
    _looks: Vec<Rc<Look>>,
}

impl Picture {
    pub unsafe fn copy(items: &[ffi::views::LoomItem], looks: Vec<Rc<Look>>) -> Picture {
        let mut arena = Arena::default();
        let copied: Box<[LoomItem]> = items.iter().map(|i| unsafe { arena.item(i) }).collect();
        let first = copied.as_ptr();
        let place = |(at, i): (usize, &ffi::views::LoomItem)| LoomPlace {
            parent: i.parent,
            end: i.end,
            item: first.wrapping_add(at),
        };
        let places = items.iter().enumerate().map(place).collect();
        Picture { places, _items: copied, _arena: arena, _looks: looks }
    }

    pub fn places(&self) -> &[LoomPlace] {
        &self.places
    }

    pub fn outermost(&self) -> impl Iterator<Item = LoomId> {
        self.places.iter().filter(|p| p.parent == LOOM_NO_INDEX).map(|p| unsafe { (*p.item).id })
    }
}

#[repr(C)]
pub struct Frame {
    seen: LoomFrame,
    holds: AtomicUsize,
    is_latest: Cell<bool>,
    _ports: Vec<LoomPortFrame>,
    _pictures: Vec<Rc<Picture>>,
    _reasons: Vec<Rc<str>>,
}

impl Frame {
    pub fn new(seen: LoomFrame, parts: impl Iterator<Item = (LoomPortFrame, Rc<Picture>, Rc<str>)>) -> *mut Frame {
        let (mut ports, mut pictures, mut reasons) = (Vec::new(), Vec::new(), Vec::new());
        for (port, picture, reason) in parts {
            ports.push(port);
            pictures.push(picture);
            reasons.push(reason);
        }
        let seen = LoomFrame { ports: ports.as_ptr(), port_count: ports.len(), ..seen };
        Box::into_raw(Box::new(Frame {
            seen,
            holds: AtomicUsize::new(0),
            is_latest: Cell::new(true),
            _ports: ports,
            _pictures: pictures,
            _reasons: reasons,
        }))
    }

    pub fn hold(&self) {
        self.holds.fetch_add(1, Ordering::Relaxed);
    }

    pub fn let_go(&self) {
        _ = self.holds.try_update(Ordering::Release, Ordering::Relaxed, |holds| holds.checked_sub(1));
    }
}

#[derive(Default)]
pub struct Frames(Vec<*mut Frame>);

impl Frames {
    pub fn keep(&mut self, frame: *mut Frame) {
        self.0.push(frame);
    }

    pub fn is_held(&self) -> bool {
        self.0.iter().any(|&f| unsafe { &*f }.holds.load(Ordering::Acquire) > 0)
    }

    pub fn retire(&mut self, frame: *mut Frame) {
        if !frame.is_null() {
            unsafe { &*frame }.is_latest.set(false);
        }
    }

    pub fn sweep(&mut self) {
        self.0.retain(|&f| {
            let frame = unsafe { &*f };
            let is_kept = frame.is_latest.get() || frame.holds.load(Ordering::Acquire) > 0;
            if !is_kept {
                drop(unsafe { Box::from_raw(f) });
            }
            is_kept
        });
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        for &frame in &self.0 {
            drop(unsafe { Box::from_raw(frame) });
        }
    }
}
