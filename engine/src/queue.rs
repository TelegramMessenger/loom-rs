use core::slice;
use std::collections::VecDeque;

use crate::ffi::*;
use crate::page::Storage;
use crate::panics::trip;
use crate::port::Work;

#[repr(C)]
pub struct Slip {
    pub event: LoomEvent,
    pub storage: Storage,
}

#[derive(Default)]
pub struct Queue(VecDeque<Box<Slip>>);

fn name(event: &LoomEvent) -> &[u8] {
    if event.name.size == 0 { &[] } else { unsafe { slice::from_raw_parts(event.name.data.cast(), event.name.size) } }
}

impl Queue {
    pub fn next(&mut self) -> Option<Box<Slip>> {
        self.0.pop_front()
    }

    pub fn follow(&mut self, port: LoomPort, work: Work) {
        for item in work.undrawn {
            self.drop_about(port, LOOM_EVENT_SCROLL, item);
        }
        if let Some(item) = work.lost_keyboard {
            self.drop_about(port, LOOM_EVENT_FOCUS, item);
        }
        for slip in work.events {
            trip!("an event");
            self.push(Box::new(slip));
        }
    }

    fn push(&mut self, slip: Box<Slip>) {
        let event = &slip.event;
        match event.kind {
            LOOM_EVENT_SCROLL => self.drop_about(event.port, LOOM_EVENT_SCROLL, event.item),
            LOOM_EVENT_STATE => {
                let same = self.last_states().find(|s| s.event.port == event.port && name(&s.event) == name(event));
                if let Some(same) = same {
                    *same = slip;
                    return;
                }
            }
            _ => {}
        }
        self.0.push_back(slip);
    }

    fn last_states(&mut self) -> impl Iterator<Item = &mut Box<Slip>> {
        self.0.iter_mut().rev().take_while(|s| s.event.kind == LOOM_EVENT_STATE)
    }

    fn drop_about(&mut self, port: LoomPort, kind: LoomEventKind, item: LoomId) {
        self.0.retain(|s| (s.event.port, s.event.kind, s.event.item) != (port, kind, item));
    }

    pub fn drop_last_states(&mut self, port: LoomPort, named: Option<&str>) {
        let others = self.0.len() - self.last_states().count();
        let mut at = 0;
        self.0.retain(|s| {
            at += 1;
            let is_named = named.is_none_or(|n| n.as_bytes() == name(&s.event));
            at <= others || s.event.port != port || !is_named
        });
    }

    pub fn scrolled(&self, port: LoomPort) -> Vec<LoomId> {
        let is_scroll = |e: &LoomEvent| e.port == port && e.kind == LOOM_EVENT_SCROLL;
        self.0.iter().filter(|s| is_scroll(&s.event)).map(|s| s.event.item).collect()
    }

    pub fn drop_moves(&mut self, port: LoomPort) {
        let is_move = |kind| matches!(kind, LOOM_EVENT_SCROLL | LOOM_EVENT_FOCUS | LOOM_EVENT_CHOOSE);
        self.0.retain(|s| s.event.port != port || !is_move(s.event.kind));
    }

    pub fn drop_port(&mut self, port: LoomPort) {
        self.0.retain(|s| s.event.port != port);
    }
}

#[derive(Default)]
pub struct Given(Vec<*mut Slip>);

impl Given {
    pub fn give(&mut self, slip: Box<Slip>) -> *const LoomEvent {
        let slip = Box::into_raw(slip);
        self.0.push(slip);
        slip.cast()
    }

    pub fn take_back(&mut self, event: *const LoomEvent) {
        if let Some(at) = self.0.iter().position(|&s| ptr_eq(s, event)) {
            drop(unsafe { Box::from_raw(self.0.swap_remove(at)) });
        }
    }
}

fn ptr_eq(slip: *mut Slip, event: *const LoomEvent) -> bool {
    core::ptr::eq(slip.cast_const().cast(), event)
}

impl Drop for Given {
    fn drop(&mut self) {
        for &slip in &self.0 {
            drop(unsafe { Box::from_raw(slip) });
        }
    }
}
