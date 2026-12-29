use core::ptr;
use std::rc::Rc;

use crate::environment::Level;
use crate::ffi::*;
use crate::flights::Left;
use crate::frame::{Frame, Frames};
use crate::panics::trip;
use crate::port::{Port, Remains};

pub struct Root {
    pub number: LoomRoot,
    pub settings: LoomRootSettings,
    pub largest: Vec<(LoomPort, LoomPoint)>,
    pub level: Option<Level>,
    pub is_stale: bool,
    pub failure: Option<Rc<str>>,
    pub left: Option<Vec<Left>>,
    pub is_crossing: bool,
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
            largest: Vec::new(),
            level: None,
            is_stale: true,
            failure: None,
            left: None,
            is_crossing: false,
            is_woken: false,
            frame: ptr::null_mut(),
            ports: Vec::new(),
            update: Box::new(LoomUpdate { frame: ptr::null(), ports: ptr::null(), port_count: 0, next: f64::INFINITY }),
            remains: Vec::new(),
        }
    }

    pub fn largest(&self, port: LoomPort) -> LoomPoint {
        let own = self.largest.iter().find(|(number, _)| *number == port).map(|(_, largest)| *largest);
        let or_all = |own: f64, all: f64| if own > 0.0 { own } else { all };
        let all = self.settings.largest;
        own.map_or(all, |own| LoomPoint { x: or_all(own.x, all.x), y: or_all(own.y, all.y) })
    }

    pub fn set_largest(&mut self, port: LoomPort, largest: Option<LoomPoint>) {
        self.largest.retain(|(number, _)| *number != port);
        self.largest.extend(largest.map(|largest| (port, largest)));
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

    pub fn keep(&mut self, remains: Remains) {
        self.remains.push(remains);
    }

    pub fn close(&mut self, frames: &mut Frames) {
        self.is_stale = true;
        frames.retire(self.frame);
        self.frame = ptr::null_mut();
    }

    pub fn begin(&mut self) {
        self.remains.clear();
        self.ports.clear();
        self.update.next = f64::INFINITY;
    }

    pub fn add(&mut self, port: &Port, is_new: bool) {
        if is_new {
            self.ports.push(port.told());
        }
        self.update.next = self.update.next.min(port.next);
    }

    pub fn finish<'a>(
        &mut self,
        ports: impl Iterator<Item = &'a Port> + Clone,
        has_newer: bool,
        frames: &mut Frames,
        now: f64,
        assets: u64,
    ) -> *const LoomUpdate {
        let mut numbers = ports.clone().map(|p| p.number).zip(0..).peekable();
        self.ports.retain_mut(|update| {
            while numbers.next_if(|&(number, _)| number < update.port).is_some() {}
            let at = numbers.peek().filter(|&&(number, _)| number == update.port);
            update.index = at.map_or(LOOM_NO_INDEX, |&(_, index)| index);
            at.is_some()
        });
        trip!("a new frame");
        if self.is_stale || !self.ports.is_empty() {
            let seen = LoomFrame {
                root: self.number,
                now,
                scale: self.settings.scale,
                assets,
                ports: ptr::null(),
                port_count: 0,
            };
            let frame = Frame::new(seen, ports.clone().map(Port::frame));
            frames.keep(frame);
            frames.retire(self.frame);
            self.frame = frame;
        }
        if self.is_woken {
            self.update.next = self.update.next.min(now);
        }
        self.is_stale = has_newer;
        self.is_woken = has_newer || ports.clone().any(Port::needs_update);
        unsafe { &*self.frame }.hold();
        self.update.frame = self.frame.cast_const().cast();
        self.update.ports = self.ports.as_ptr();
        self.update.port_count = self.ports.len();
        &raw const *self.update
    }
}
