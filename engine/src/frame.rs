use core::mem;
use core::ops::Deref;
use core::ptr::NonNull;
use std::cell::{Cell, RefCell};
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

impl<T> Fixed<T> {
    pub fn as_ptr(&self) -> *const T {
        self.0.as_ptr()
    }

    pub unsafe fn unshared(&mut self) -> &mut T {
        unsafe { self.0.as_mut() }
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

fn split<T>(all: &mut Vec<T>, is_in: impl Fn(&T) -> bool) -> Vec<T> {
    if all.iter().all(&is_in) { mem::take(all) } else { all.extract_if(.., |one| is_in(one)).collect() }
}

fn join<T>(all: &mut Vec<T>, more: &mut Vec<T>) {
    if all.is_empty() {
        mem::swap(all, more);
    } else {
        all.append(more);
    }
}

impl Left {
    fn split_for(&mut self, older: &Living) -> Left {
        Left {
            items: split(&mut self.items, |item| item.first_picture() <= older.picture),
            texts: split(&mut self.texts, |text| *text <= older.last_text),
            app: self.app.clone(),
        }
    }

    fn append(&mut self, mut other: Left) {
        join(&mut self.items, &mut other.items);
        join(&mut self.texts, &mut other.texts);
        self.app = self.app.take().or_else(|| other.app.take());
    }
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

struct Living {
    picture: u64,
    last_text: u64,
    left_after: Left,
}

#[derive(Default)]
struct Pictures(RefCell<Vec<Living>>);

impl Pictures {
    fn leave(&self, picture: u64, mut left: Left) {
        let mut living = self.0.borrow_mut();
        let older = living.partition_point(|l| l.picture <= picture);
        if let Some(older) = older.checked_sub(1).map(|at| &mut living[at]) {
            let kept = left.split_for(older);
            older.left_after.append(kept);
        }
        drop(living);
        drop(left);
    }

    fn end(&self, picture: u64) {
        let mut living = self.0.borrow_mut();
        let Ok(at) = living.binary_search_by_key(&picture, |l| l.picture) else { return };
        let ended = living.remove(at);
        drop(living);
        if let Some(before) = picture.checked_sub(1) {
            self.leave(before, ended.left_after);
        }
    }
}

#[derive(Default)]
pub struct Picture {
    places: Rc<Vec<LoomPlace>>,
    number: u64,
    all: Rc<Pictures>,
}

impl Drop for Picture {
    fn drop(&mut self) {
        self.all.end(self.number);
    }
}

impl Picture {
    pub fn places(&self) -> &Rc<Vec<LoomPlace>> {
        &self.places
    }

    pub fn next_number(&self) -> u64 {
        self.number + 1
    }

    pub fn followed_by(&self, places: Rc<Vec<LoomPlace>>, last_text: u64, left: Vec<Fixed<PortItem>>) -> Rc<Picture> {
        let number = self.next_number();
        self.all.0.borrow_mut().push(Living { picture: number, last_text, left_after: Left::default() });
        self.leave_items(left);
        Rc::new(Picture { places, number, all: self.all.clone() })
    }

    pub fn leave_items(&self, items: Vec<Fixed<PortItem>>) {
        self.all.leave(self.number, Left { items, texts: Vec::new(), app: None });
    }

    pub fn leave_texts(&self, app: &Rc<LoomApp>, texts: Vec<u64>) {
        if !texts.is_empty() {
            self.all.leave(self.number, Left { items: Vec::new(), texts, app: Some(app.clone()) });
        }
    }

    pub fn leave_undrawn_texts(&self, app: &Rc<LoomApp>, texts: Vec<u64>) {
        if !texts.is_empty() {
            let before = self.number.saturating_sub(1);
            self.all.leave(before, Left { items: Vec::new(), texts, app: Some(app.clone()) });
        }
    }

    pub fn outermost(&self) -> impl Iterator<Item = LoomId> {
        let at = |at: usize| self.places.get(at);
        let outermost = core::iter::successors(at(0), move |last| at(last.end as usize));
        outermost.map(|p| unsafe { (*p.item).id })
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
    ports: Vec<LoomPortFrame>,
    _shown: Vec<(Rc<Picture>, Rc<str>)>,
}

impl Frame {
    pub fn new(seen: LoomFrame, parts: impl Iterator<Item = (LoomPortFrame, Rc<Picture>, Rc<str>)>) -> *mut Frame {
        let (ports, shown): (Vec<_>, Vec<_>) = parts.map(|(port, picture, why)| (port, (picture, why))).unzip();
        let seen = LoomFrame { ports: ports.as_ptr(), port_count: ports.len(), ..seen };
        Box::into_raw(Box::new(Frame {
            seen,
            holds: AtomicUsize::new(0),
            is_latest: Cell::new(true),
            ports,
            _shown: shown,
        }))
    }

    pub fn root(&self) -> LoomRoot {
        self.seen.root
    }

    pub fn hold(&self) {
        self.holds.fetch_add(1, Ordering::Relaxed);
    }

    fn is_held(&self) -> bool {
        self.holds.load(Ordering::Acquire) > 0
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
        self.0.iter().any(|&f| unsafe { &*f }.is_held())
    }

    pub fn hold_items_of(&self, port: LoomPort) -> bool {
        let has_items = |ports: &[LoomPortFrame]| {
            let at = ports.binary_search_by_key(&port, |p| p.port);
            at.is_ok_and(|at| ports[at].place_count > 0)
        };
        self.0.iter().map(|&f| unsafe { &*f }).any(|frame| frame.is_held() && has_items(&frame.ports))
    }

    pub fn retire(&mut self, frame: *mut Frame) {
        if !frame.is_null() {
            unsafe { &*frame }.is_latest.set(false);
        }
    }

    pub fn take_unused(&mut self) -> Option<Box<Frame>> {
        let is_unused = |&f: &*mut Frame| {
            let frame = unsafe { &*f };
            !frame.is_latest.get() && !frame.is_held()
        };
        let at = self.0.iter().position(is_unused)?;
        Some(unsafe { Box::from_raw(self.0.remove(at)) })
    }

    pub fn retire_all(&mut self) {
        self.0.iter().for_each(|&f| unsafe { &*f }.is_latest.set(false));
    }
}
