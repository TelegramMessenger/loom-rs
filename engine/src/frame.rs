use core::ops::Deref;
use core::ptr::NonNull;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::drawn::PortItem;
use crate::ffi::*;

pub struct Fixed<T>(NonNull<T>);

impl<T> From<Box<T>> for Fixed<T> {
    fn from(made: Box<T>) -> Fixed<T> {
        Fixed(NonNull::from(Box::leak(made)))
    }
}

impl<T> Deref for Fixed<T> {
    type Target = T;

    fn deref(&self) -> &T {
        unsafe { self.0.as_ref() }
    }
}

impl<T> Drop for Fixed<T> {
    fn drop(&mut self) {
        drop(unsafe { Box::from_raw(self.0.as_ptr()) });
    }
}

#[derive(Default)]
struct Left {
    items: Vec<Fixed<PortItem>>,
    texts: Vec<u64>,
    app: Option<Rc<LoomApp>>,
}

impl Drop for Left {
    fn drop(&mut self) {
        self.items.clear();
        if let Some(app) = &self.app
            && let Some(forget) = app.forget_text
        {
            for &layout in &self.texts {
                unsafe { forget(app.context, layout) };
            }
        }
    }
}

#[derive(Default)]
struct UntilOlderGo {
    left: RefCell<Left>,
    next: OnceCell<Rc<UntilOlderGo>>,
}

impl Drop for UntilOlderGo {
    fn drop(&mut self) {
        let mut next = self.next.take();
        while let Some(mut last) = next.and_then(Rc::into_inner) {
            next = last.next.take();
        }
    }
}

#[derive(Default)]
pub struct Picture {
    places: Vec<LoomPlace>,
    after: Rc<UntilOlderGo>,
}

impl Picture {
    pub fn places(&self) -> &[LoomPlace] {
        &self.places
    }

    pub fn followed_by(&self, places: Vec<LoomPlace>, left: Vec<Fixed<PortItem>>) -> Rc<Picture> {
        let next = Picture { places, after: Rc::default() };
        self.leave_items(left);
        _ = self.after.next.set(next.after.clone());
        Rc::new(next)
    }

    pub fn leave_items(&self, mut items: Vec<Fixed<PortItem>>) {
        let mut left = self.after.left.borrow_mut();
        if left.items.is_empty() { left.items = items } else { left.items.append(&mut items) }
    }

    pub fn leave_texts(&self, app: &Rc<LoomApp>, mut texts: Vec<u64>) {
        if !texts.is_empty() {
            let mut left = self.after.left.borrow_mut();
            left.texts.append(&mut texts);
            left.app.get_or_insert_with(|| app.clone());
        }
    }

    pub fn outermost(&self) -> impl Iterator<Item = LoomId> {
        self.places.iter().filter(|p| p.parent == LOOM_NO_INDEX).map(|p| unsafe { (*p.item).id })
    }

    pub fn size(&self) -> LoomPoint {
        self.places.first().map_or(LoomPoint { x: 0.0, y: 0.0 }, |first| {
            let frame = unsafe { (*first.item).frame };
            LoomPoint { x: frame.width, y: frame.height }
        })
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
