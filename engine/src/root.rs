use core::ptr;

use crate::environment::Level;
use crate::ffi::*;
use crate::frame::{Frame, Frames};
use crate::port::{Port, Remains};
use crate::queue::Queue;

pub struct Root {
    pub number: LoomRoot,
    pub settings: LoomRootSettings,
    pub level: Option<Level>,
    pub is_stale: bool,
    is_woken: bool,
    frame: *mut Frame,
    ports: Vec<LoomPortUpdate>,
    update: Box<LoomUpdate>,
    remains: Vec<Remains>,
}

impl Root {
    pub fn new(number: LoomRoot, settings: LoomRootSettings) -> Root {
        Root {
            number,
            settings,
            level: None,
            is_stale: true,
            is_woken: false,
            frame: ptr::null_mut(),
            ports: Vec::new(),
            update: Box::new(LoomUpdate { frame: ptr::null(), ports: ptr::null(), port_count: 0, next: f64::INFINITY }),
            remains: Vec::new(),
        }
    }

    pub fn wake(&mut self, app: &LoomApp) {
        if !self.is_woken {
            self.is_woken = true;
            if let Some(wake) = app.wake {
                unsafe { wake(app.context, self.number) };
            }
        }
    }

    pub fn rest(&mut self) {
        self.is_woken = false;
    }

    pub fn bury(&mut self, port: Port, frames: &mut Frames) {
        self.remains.push(port.free());
        self.is_stale = true;
        self.close(frames);
        frames.sweep();
    }

    pub fn close(&mut self, frames: &mut Frames) {
        frames.retire(self.frame);
        self.frame = ptr::null_mut();
    }

    pub fn update(
        &mut self,
        all: &mut [Port],
        queue: &mut Queue,
        frames: &mut Frames,
        now: f64,
        utc: f64,
    ) -> *const LoomUpdate {
        self.remains.clear();
        self.ports.clear();
        self.update.next = f64::INFINITY;
        for (index, port) in all.iter_mut().filter(|p| p.root == self.number).enumerate() {
            let had_keyboard = port.focused_in_app();
            if let Some(update) = port.update(now, utc) {
                self.ports.push(LoomPortUpdate { index: index as u32, ..update });
                queue.drop_undrawn(port);
            }
            queue.follow(port, had_keyboard);
            self.update.next = self.update.next.min(port.next);
        }
        if self.is_stale || !self.ports.is_empty() {
            self.is_stale = false;
            frames.retire(self.frame);
            let seen = LoomFrame {
                root: self.number,
                now,
                scale: self.settings.scale,
                assets: 0,
                ports: ptr::null(),
                port_count: 0,
            };
            self.frame = Frame::new(seen, all.iter().filter(|p| p.root == self.number).map(Port::frame));
            frames.keep(self.frame);
        }
        frames.sweep();
        self.is_woken = all.iter().any(|p| p.root == self.number && p.needs_update());
        unsafe { &*self.frame }.hold();
        self.update.frame = self.frame.cast_const().cast();
        self.update.ports = self.ports.as_ptr();
        self.update.port_count = self.ports.len();
        &raw const *self.update
    }
}
