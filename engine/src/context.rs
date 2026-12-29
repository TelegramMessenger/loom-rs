use core::ptr;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::thread::{self, ThreadId};

use loom_page::look::Theme;
use loom_page::numbers::Counter;

use crate::environment::{self, Level};
use crate::ffi::*;
use crate::flights::{self, Came, Left};
use crate::frame::{Frame, Frames};
use crate::input::{self, Read};
use crate::page::Page;
use crate::panics::{self, Panic, attempt, trip};
use crate::port::{Common, Handle, Phase, Port, Work};
use crate::queue::{Given, Queue};
use crate::root::Root;
use crate::view;
use crate::{OTHER_INTERFACE, bytes, caught, clear, fail, free, report};

const NO_CONTEXT: &str = "no context";
const OTHER_THREAD: &str = "a context belongs to the thread that made it";
const INSIDE: &str = "the app called the context from inside one of its own callbacks";
const WAITING: &str = "the port waits for an answer of the app itself";
const NOT_FINITE: &str = "now or utc isn't a finite number";
const NO_ENVIRONMENT: &str = "the context has no environment yet";

type Act = Box<dyn FnOnce(&mut Handle)>;
type Done<T = ()> = Result<T, LoomStatus>;

struct Shell {
    thread: ThreadId,
    phase: Rc<Cell<Phase>>,
    given: RefCell<Given>,
    shared: RefCell<Context>,
}

struct Context {
    common: Common,
    last: u64,
    level: Option<Level>,
    roots: Vec<Root>,
    ports: Vec<Place>,
    leaving: Vec<Port>,
    queue: Queue,
    frames: Frames,
}

struct Place {
    number: LoomPort,
    root: LoomRoot,
    port: Option<Box<Port>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum About {
    Port,
    Others,
}

fn gone() -> LoomStatus {
    report(LOOM_GONE, "there is no such root or port any more")
}

fn done<T>(read: Read<T>) -> Done<T> {
    read.map_err(fail)
}

unsafe fn shell<'a>(context: *mut LoomContext) -> Done<&'a Shell> {
    if context.is_null() {
        return Err(fail(NO_CONTEXT));
    }
    let shell = unsafe { &*context.cast::<Shell>() };
    if shell.thread != thread::current().id() {
        return Err(fail(OTHER_THREAD));
    }
    Ok(shell)
}

unsafe fn enter<T>(context: *mut LoomContext, about: About, body: impl FnOnce(&Shell) -> Done<T>) -> Done<T> {
    let shell = unsafe { shell(context) }?;
    let phase = shell.phase.get();
    if phase == Phase::Working || phase == Phase::Measuring && about != About::Port {
        return Err(fail(INSIDE));
    }
    let is_outermost = phase == Phase::Idle;
    shell.phase.set(Phase::Working);
    let result = panics::inside(|| {
        let run = || {
            if is_outermost {
                shell.sweep();
            }
            body(shell)
        };
        let result = attempt(run).unwrap_or_else(|panic| Err(shell.stop_all(&panic)));
        if is_outermost
            && shell.with(|c| !c.leaving.is_empty())
            && let Err(panic) = attempt(|| shell.free_leaving())
        {
            shell.stop_all(&panic);
        }
        result
    });
    shell.phase.set(phase);
    result
}

fn answered(body: impl FnOnce() -> Done) -> LoomStatus {
    caught(ptr::null_mut(), LOOM_FAILED, || match body() {
        Ok(()) => report(LOOM_OK, ""),
        Err(status) => status,
    })
}

impl Context {
    fn number(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    fn root_at(&self, root: LoomRoot) -> Done<usize> {
        self.roots.binary_search_by_key(&root, |r| r.number).map_err(|_| gone())
    }

    fn live_root_at(&self, root: LoomRoot) -> Done<usize> {
        let at = self.root_at(root)?;
        match &self.roots[at].failure {
            Some(why) => Err(report(LOOM_FAILED, why)),
            None => Ok(at),
        }
    }

    fn place_at(&self, port: LoomPort) -> Done<usize> {
        self.ports.binary_search_by_key(&port, |p| p.number).map_err(|_| gone())
    }

    fn live(&mut self, port: LoomPort) -> Done<&mut Option<Box<Port>>> {
        let at = self.place_at(port)?;
        self.live_root_at(self.ports[at].root)?;
        let place = &mut self.ports[at].port;
        match place.as_ref().map(|p| p.failure()) {
            None => Err(fail(WAITING)),
            Some(Some(why)) => Err(report(LOOM_FAILED, why)),
            Some(None) => Ok(place),
        }
    }

    fn change<T>(&mut self, port: LoomPort, body: impl FnOnce(&mut Port) -> T) -> Done<T> {
        self.live(port)?.as_mut().map(|port| body(port)).ok_or_else(|| fail(WAITING))
    }

    fn lend(&mut self, port: LoomPort, problem: Option<&str>) -> Done<Box<Port>> {
        let place = self.live(port)?;
        match problem {
            Some(problem) => Err(fail(problem)),
            None => place.take().ok_or_else(|| fail(WAITING)),
        }
    }

    fn shows(&self, port: LoomPort) -> bool {
        self.place_at(port).is_ok_and(|at| self.ports[at].port.as_ref().is_some_and(|p| p.is_shown()))
    }

    fn lend_shown(&mut self, port: LoomPort) -> Done<Box<Port>> {
        let problem = (!self.shows(port)).then_some(WAITING);
        self.lend(port, problem)
    }

    fn take_back(&mut self, port: Box<Port>) {
        let at = self.ports.partition_point(|p| p.number < port.number);
        match self.ports.get_mut(at) {
            Some(place) if place.number == port.number => place.port = Some(port),
            _ => self.ports.insert(at, Place { number: port.number, root: port.root, port: Some(port) }),
        }
    }

    fn after(&self, last: LoomPort) -> &[Place] {
        &self.ports[self.ports.partition_point(|p| p.number <= last)..]
    }

    fn wake(&mut self, root: LoomRoot, is_stale: bool) {
        if let Ok(at) = self.root_at(root) {
            self.roots[at].is_stale |= is_stale;
            self.roots[at].wake(&self.common.app);
        }
    }

    fn largest(&self, port: &Port) -> LoomPoint {
        let root = self.roots.iter().find(|r| r.number == port.root);
        root.map_or(LoomPoint { x: 0.0, y: 0.0 }, |root| root.largest(port.number))
    }

    fn theme(&self, root: LoomRoot, port: Option<&Level>) -> Option<Theme> {
        let root = self.roots.iter().find(|r| r.number == root)?;
        let levels = [self.level.as_ref(), root.level.as_ref(), port];
        Some(environment::theme(levels, &root.settings))
    }

    fn check(&self, which: impl Fn(&Port) -> bool) -> Done {
        let ports = self.ports.iter().filter_map(|p| p.port.as_deref()).filter(|p| p.failure().is_none() && which(p));
        let mut misfits = ports.filter_map(|p| p.misfit(|| self.theme(p.root, p.level.as_ref())));
        misfits.next().map_or(Ok(()), |why| Err(fail(&why)))
    }

    fn note_matched(&mut self, port: &Port) {
        if self.common.app.port_at.is_some()
            && port.has_matched()
            && let Ok(at) = self.root_at(port.root)
        {
            self.roots[at].left.get_or_insert_default();
        }
    }

    fn may_leave(&self, port: LoomPort) -> Option<LoomRoot> {
        let place = &self.ports[self.place_at(port).ok()?];
        let has_matched = place.port.as_ref().is_some_and(|p| p.failure().is_none() && p.has_matched());
        (has_matched && self.roots[self.root_at(place.root).ok()?].left.is_some()).then_some(place.root)
    }

    fn problem(&self, now: f64, utc: f64) -> Option<&'static str> {
        if now.is_finite() && utc.is_finite() {
            self.level.is_none().then_some(NO_ENVIRONMENT)
        } else {
            Some(NOT_FINITE)
        }
    }

    fn close(&mut self, port: LoomPort) -> Done {
        let at = self.place_at(port)?;
        if self.ports[at].port.is_none() {
            return Err(fail(WAITING));
        }
        let Place { root, port: closed, .. } = self.ports.remove(at);
        self.leaving.extend(closed.map(|port| *port));
        self.queue.drop_port(port);
        let at = self.root_at(root)?;
        self.roots[at].set_largest(port, None);
        self.roots[at].close(&mut self.frames);
        self.wake(root, true);
        Ok(())
    }
}

impl Shell {
    fn with<T>(&self, body: impl FnOnce(&mut Context) -> T) -> T {
        body(&mut self.shared.borrow_mut())
    }

    fn try_with<T>(&self, body: impl FnOnce(&mut Context) -> Done<T>) -> Done<T> {
        self.with(body)
    }

    fn stop(&self, root: LoomRoot, panic: &Panic) -> LoomStatus {
        let app = self.with(|c| {
            if let Ok(at) = c.root_at(root) {
                c.roots[at].failure = Some(panic.error.as_str().into());
            }
            c.wake(root, true);
            c.common.app.clone()
        });
        panic.tell(&app, LoomCaller { root, port: 0, tag: 0 }, "");
        report(LOOM_FAILED, &panic.error)
    }

    fn stop_all(&self, panic: &Panic) -> LoomStatus {
        let live = |c: &mut Context| c.roots.iter().filter(|r| r.failure.is_none()).map(|r| r.number).collect();
        let roots: Vec<LoomRoot> = self.with(live);
        for root in roots {
            self.stop(root, panic);
        }
        report(LOOM_FAILED, &panic.error)
    }

    fn guard<T>(&self, root: LoomRoot, body: impl FnOnce() -> T) -> Done<T> {
        attempt(body).map_err(|panic| self.stop(root, &panic))
    }

    fn sweep(&self) {
        while let Some(frame) = self.with(|c| c.frames.take_unused()) {
            let root = frame.root();
            _ = self.guard(root, || {
                trip!("an old frame");
                drop(frame);
            });
        }
    }

    fn free_leaving(&self) {
        while let Some(port) = self.with(|c| c.leaving.pop()) {
            let root = port.root;
            let remains = port.free();
            self.with(|c| {
                if let Ok(at) = c.root_at(root) {
                    c.roots[at].keep(remains);
                }
            });
            self.sweep();
        }
    }

    fn settle(&self, port: Box<Port>, work: Work) -> Done {
        let (number, root) = (port.number, port.root);
        self.guard(root, || {
            self.with(|c| {
                let has_failed = port.failure().is_some();
                let needs_update = port.needs_update();
                c.take_back(port);
                trip!("the end of a call");
                c.queue.follow(number, work);
                if has_failed || needs_update {
                    c.wake(root, has_failed);
                }
            });
        })
    }

    fn give_back(&self, port: Box<Port>) -> Done {
        if port.failure().is_some() {
            return self.settle(port, Work::default());
        }
        self.with(|c| c.take_back(port));
        Ok(())
    }

    fn run<T>(&self, port: LoomPort, now: Option<f64>, body: impl FnOnce(&mut Handle) -> Read<T>) -> Done<T> {
        let problem = now.filter(|now| !now.is_finite()).map(|_| "now isn't a finite number");
        let mut port = self.with(|c| c.lend(port, problem))?;
        let (ran, work) = port.run(now, body);
        self.settle(port, work)?;
        ran.map_err(|why| report(LOOM_FAILED, &why))?.map_err(fail)
    }

    fn ask<T>(&self, port: LoomPort, body: impl FnOnce(&mut Handle) -> T) -> Done<T> {
        let mut port = self.with(|c| c.lend(port, None))?;
        let answer = port.attempt(body);
        self.give_back(port)?;
        answer.map_err(|why| report(LOOM_FAILED, &why))
    }

    fn measure(&self, port: LoomPort, now: f64, utc: f64) -> Done<LoomPoint> {
        let mut port = self.with(|c| {
            let problem = c.problem(now, utc);
            c.lend(port, problem)
        })?;
        let (measured, work) = port.measure(now, utc);
        self.settle(port, work)?;
        match measured {
            Ok(Ok(size)) => Ok(size),
            Ok(Err(why)) => Err(report(LOOM_NOT_READY, &why)),
            Err(why) => Err(report(LOOM_FAILED, &why)),
        }
    }

    fn each(&self, which: impl Fn(&Port) -> bool, act: impl Fn(&Context, &Port) -> Act) {
        let mut last = 0;
        let next = |c: &mut Context, last| {
            let live = |r: &Root| r.failure.is_none();
            let is_next =
                |p: &&Port| p.failure().is_none() && c.root_at(p.root).is_ok_and(|at| live(&c.roots[at])) && which(p);
            let port = c.after(last).iter().filter_map(|p| p.port.as_deref()).find(is_next)?;
            Some((port.number, act(c, port)))
        };
        while let Some((port, act)) = self.with(|c| next(c, last)) {
            last = port;
            _ = self.run(port, None, |handle| {
                act(handle);
                Ok(())
            });
        }
    }

    fn surround(&self, which: impl Fn(&Port) -> bool) {
        self.each(which, |context, port| {
            let Some(theme) = context.theme(port.root, port.level.as_ref()) else { return Box::new(|_| ()) };
            port.speak(theme.language());
            Box::new(|handle| {
                handle.surround(theme);
                handle.call_again();
            })
        });
    }

    fn first(&self, is_it: impl Fn(&Handle) -> bool) -> Option<LoomPort> {
        let mut last = 0;
        loop {
            last = self.with(|c| c.after(last).first().map(|p| p.number))?;
            if self.ask(last, |handle| is_it(handle)) == Ok(true) {
                return Some(last);
            }
        }
    }

    fn open(&self, root: LoomRoot, page: &Page, tag: u64) -> Done<LoomPort> {
        let (number, common, theme) = self.try_with(|c| {
            c.live_root_at(root)?;
            let theme = c.theme(root, None).ok_or_else(gone)?;
            Ok((c.number(), c.common.clone(), theme))
        })?;
        let who = LoomCaller { root, port: number, tag };
        let opened = Port::open(who, page, common, theme, &self.phase);
        let mut port = opened.map_err(|(status, error)| report(status, &error))?;
        let (_, work) = port.run(None, |_| ());
        self.with(|c| c.note_matched(&port));
        self.settle(port, work)?;
        self.with(|c| c.wake(root, true));
        Ok(number)
    }

    fn show(&self, port: LoomPort, shown: bool) -> Done {
        let (root, is_new) = self.try_with(|c| c.change(port, |port| (port.root, port.show(shown))))?;
        if is_new && !shown {
            self.leave(port);
            _ = self.with(|c| c.change(port, Port::forget_flights));
        } else if is_new {
            self.with(|c| {
                if let Ok(at) = c.root_at(root) {
                    c.roots[at].left.iter_mut().for_each(|left| left.retain(|l| l.port != port));
                }
                c.wake(root, false);
            });
        }
        Ok(())
    }

    fn leave(&self, port: LoomPort) {
        let Some(root) = self.with(|c| c.may_leave(port)) else { return };
        let Ok(goers) = self.ask(port, Handle::standing) else { return };
        if goers.is_empty() {
            return;
        }
        let Some(corner) = self.corner_of(root, port) else { return };
        self.with(|c| {
            if let Ok(at) = c.root_at(root) {
                let is_late = c.roots[at].is_crossing;
                let left = goers.into_iter().map(|goer| Left { port, goer, corner: Some(corner), is_late });
                c.roots[at].left.get_or_insert_default().extend(left);
            }
        });
    }

    fn corner_of(&self, root: LoomRoot, port: LoomPort) -> Option<LoomPoint> {
        let app = self.with(|c| c.common.app.clone());
        let mut at = LoomPoint { x: 0.0, y: 0.0 };
        let is_known = unsafe { app.port_at?(app.context, root, port, &mut at) };
        (is_known && at.x.is_finite() && at.y.is_finite()).then_some(at)
    }

    fn cross(&self, root: LoomRoot, now: f64, utc: f64, newest: LoomPort) {
        let waiting = self.with(|c| {
            let at = c.root_at(root).ok()?;
            let left = core::mem::take(c.roots[at].left.as_mut()?);
            let of_root = c.ports.iter().filter(|p| p.root == root && p.number <= newest);
            let due = of_root.filter(|p| p.port.as_ref().is_some_and(|port| port.may_cross(now)));
            let due: Vec<_> = due.map(|p| p.number).collect();
            c.roots[at].is_crossing = due.len() > 1 || due.len() == 1 && !left.is_empty();
            c.roots[at].is_crossing.then_some((left, due))
        });
        let Some((mut left, due)) = waiting else { return };
        let mut came = Vec::new();
        for number in due {
            let Ok(mut port) = self.with(|c| c.lend_shown(number)) else { continue };
            let (crossing, work) = port.crossing(now, utc);
            self.with(|c| {
                c.take_back(port);
                trip!("the end of a port's crossing");
                c.queue.follow(number, work);
            });
            let Ok((comes, goes)) = crossing else { continue };
            came.extend(comes.into_iter().map(|comer| Came { port: number, comer }));
            left.extend(goes.into_iter().map(|goer| Left { port: number, goer, corner: None, is_late: false }));
        }
        self.with(|c| {
            let Ok(at) = c.root_at(root) else { return };
            c.roots[at].is_crossing = false;
            let late = c.roots[at].left.as_mut().map(core::mem::take).unwrap_or_default();
            came.retain(|came: &Came| c.shows(came.port));
            left.retain(|left| c.shows(left.port) == left.corner.is_none());
            left.splice(0..0, late);
        });
        flights::pair(
            &came,
            &mut left,
            now,
            |port| self.corner_of(root, port),
            |sent| {
                self.with(|c| {
                    if let Some(from) = sent.from {
                        _ = c.change(from, |port| port.send_off(sent.name));
                    }
                    _ = c.change(sent.to, |port| port.fly(sent.flight));
                })
            },
        );
        left.retain(|left| left.is_late);
        self.with(|c| {
            if let Ok(at) = c.root_at(root) {
                left.iter_mut().for_each(|left| left.is_late = false);
                c.roots[at].left.get_or_insert_default().append(&mut left);
            }
        });
    }

    fn close(&self, port: LoomPort) -> Done {
        let (root, is_shown) = self.try_with(|c| {
            let at = c.place_at(port)?;
            Ok((c.ports[at].root, c.ports[at].port.as_ref().is_some_and(|p| p.is_shown())))
        })?;
        if is_shown {
            self.guard(root, || self.leave(port))?;
        }
        self.guard(root, || self.with(|c| c.close(port)))?
    }

    fn close_root(&self, root: LoomRoot) -> Done {
        let (closed, ports) = self.try_with(|c| {
            let at = c.root_at(root)?;
            let ports: Vec<Place> = c.ports.extract_if(.., |p| p.root == root).collect();
            for port in &ports {
                c.queue.drop_port(port.number);
            }
            c.roots[at].close(&mut c.frames);
            Ok((c.roots.remove(at), ports))
        })?;
        let remains: Vec<_> = ports.into_iter().filter_map(|p| p.port).map(|port| port.free()).collect();
        self.sweep();
        drop((closed, remains));
        Ok(())
    }

    fn empty(&self) {
        while let Some(place) = self.with(|c| c.ports.pop()) {
            place.port.map(|port| port.free());
        }
        let roots = self.with(|c| {
            c.frames.retire_all();
            core::mem::take(&mut c.roots)
        });
        self.sweep();
        drop(roots);
    }

    fn set_up(&self, root: LoomRoot, settings: LoomRootSettings) -> Done {
        let old = self.try_with(|c| {
            let at = c.live_root_at(root)?;
            Ok(core::mem::replace(&mut c.roots[at].settings, settings))
        })?;
        let feel = |s: &LoomRootSettings| {
            let hover = (s.hover_keeps_press, s.hover_includes_parents);
            (s.halves_up, s.hold_time.to_bits(), s.drag_distance.to_bits(), hover, s.screen_reader, s.active)
        };
        if feel(&old) != feel(&settings) {
            self.each(
                |p| p.root == root,
                |context, port| {
                    let theme = context.theme(port.root, port.level.as_ref());
                    Box::new(|handle| _ = theme.map(|theme| handle.surround(theme)))
                },
            );
        }
        if old.scale != settings.scale {
            self.each(
                |p| p.root == root,
                move |_, port| {
                    let size = port.size();
                    Box::new(move |handle| _ = size.map(|s| handle.resize(s.x, s.y, settings.scale)))
                },
            );
            self.with(|c| c.wake(root, true));
        }
        if (old.largest.x, old.largest.y) != (settings.largest.x, settings.largest.y) {
            self.limit(|p| p.root == root);
        }
        Ok(())
    }

    fn limit(&self, which: impl Fn(&Port) -> bool) {
        self.each(
            |p| which(p) && p.takes_its_content_s_size(),
            |context, port| {
                let largest = context.largest(port);
                Box::new(move |handle| _ = handle.set_largest(largest))
            },
        );
    }

    fn reload(&self, root: LoomRoot, pages: &[(&Page, &Page)]) -> Done {
        let shown: Vec<_> = self.try_with(|c| {
            c.live_root_at(root)?;
            let ports = c.ports.iter().filter(|p| p.root == root).filter_map(|p| p.port.as_ref());
            let to = |port: &Port| pages.iter().find(|(from, _)| port.shows(from)).map(|(_, to)| *to);
            Ok(ports.filter_map(|p| Some((p.number, to(p)?))).collect())
        })?;
        let mut opened = Vec::with_capacity(shown.len());
        for (number, page) in shown {
            let mut port = self.with(|c| c.lend(number, None))?;
            let reopened = port.reopen(page);
            self.give_back(port)?;
            opened.push((number, page, reopened.map_err(|(status, error)| report(status, &error))?));
        }
        for (number, page, document) in opened {
            let mut port = self.with(|c| {
                c.queue.drop_moves(number);
                c.lend(number, None)
            })?;
            let work = port.replace(page, document);
            self.with(|c| c.note_matched(&port));
            self.settle(port, work)?;
        }
        Ok(())
    }

    fn update(&self, root: LoomRoot, now: f64, utc: f64) -> Done<*const LoomUpdate> {
        let (newest, may_cross) = self.try_with(|c| {
            let at = c.live_root_at(root)?;
            c.roots[at].rest();
            if let Some(problem) = c.problem(now, utc) {
                return Err(fail(problem));
            }
            c.roots[at].begin();
            Ok((c.last, c.roots[at].left.is_some()))
        })?;
        if may_cross {
            self.guard(root, || self.cross(root, now, utc, newest))?;
        }
        let mut last = 0;
        while let Some((mut port, scrolled, is_held)) = self.try_with(|c| {
            c.live_root_at(root)?;
            let next = c.after(last).iter().take_while(|p| p.number <= newest).find(|p| p.root == root);
            let Some(number) = next.map(|p| p.number) else { return Ok(None) };
            let scrolled = c.queue.scrolled(number);
            let at = c.place_at(number)?;
            let port = c.ports[at].port.take().ok_or_else(|| fail(WAITING))?;
            let is_held = c.frames.hold_items_of(number);
            Ok(Some((port, scrolled, is_held)))
        })? {
            last = port.number;
            let (is_new, work) = port.update(now, utc, scrolled, is_held);
            self.try_with(|c| {
                let at = c.root_at(root)?;
                c.roots[at].add(&port, is_new);
                c.take_back(port);
                trip!("the end of a port's update");
                c.queue.follow(last, work);
                Ok(())
            })?;
        }
        self.with(|c| {
            let at = c.live_root_at(root)?;
            let all = c.ports.iter().filter(|p| p.root == root);
            let has_newer = all.clone().any(|p| p.number > newest);
            let ports = all.filter(|p| p.number <= newest).filter_map(|p| p.port.as_deref());
            let assets = c.level.as_ref().map_or(0, Level::assets);
            Ok(c.roots[at].finish(ports, has_newer, &mut c.frames, now, assets))
        })
        .inspect(|_| self.sweep())
    }
}

unsafe fn environment(from: *const LoomEnvironment) -> Done<Option<Level>> {
    if from.is_null() {
        return Ok(None);
    }
    done(unsafe { Level::read(&from.read_unaligned()) }).map(Some)
}

fn is_a_limit(width: f64, height: f64) -> bool {
    [width, height].iter().all(|v| v.is_finite() && *v >= 0.0)
}

unsafe fn settings(from: *const LoomRootSettings) -> Done<LoomRootSettings> {
    if from.is_null() {
        return Err(fail("no settings"));
    }
    let settings = unsafe { from.read_unaligned() };
    if !(settings.scale.is_finite() && settings.scale > 0.0) {
        return Err(fail("the scale isn't a scale"));
    }
    if !is_a_limit(settings.largest.x, settings.largest.y) {
        return Err(fail("the largest size isn't a size"));
    }
    Ok(settings)
}

unsafe fn run<T>(
    context: *mut LoomContext,
    port: LoomPort,
    now: Option<f64>,
    body: impl FnOnce(&mut Handle) -> Read<T>,
) -> Done<T> {
    unsafe { enter(context, About::Port, |s| s.run(port, now, body)) }
}

unsafe fn ask<T>(context: *mut LoomContext, port: LoomPort, body: impl FnOnce(&mut Handle) -> T) -> Done<T> {
    unsafe { enter(context, About::Port, |s| s.ask(port, body)) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_create(
    interface_version: u32,
    app: *const LoomApp,
    context: *mut *mut LoomContext,
) -> LoomStatus {
    answered(|| {
        if context.is_null() {
            return Err(fail("no place for the context"));
        }
        unsafe { clear(context) };
        if interface_version != LOOM_INTERFACE {
            return Err(fail(OTHER_INTERFACE));
        }
        if app.is_null() {
            return Err(fail("no app"));
        }
        let app = unsafe { *app };
        let offered = unsafe { view::offered(app.functions, app.function_count) };
        let offered = offered.map_err(|(status, error)| report(status, &error))?;
        let shell = Box::new(Shell {
            thread: thread::current().id(),
            phase: Rc::new(Cell::new(Phase::Idle)),
            given: RefCell::default(),
            shared: RefCell::new(Context {
                common: Common {
                    app: Rc::new(LoomApp { functions: ptr::null(), function_count: 0, ..app }),
                    offered,
                    asked: Some(Rc::default()),
                    counter: Counter::default(),
                },
                last: 0,
                level: None,
                roots: Vec::new(),
                ports: Vec::new(),
                leaving: Vec::new(),
                queue: Queue::default(),
                frames: Frames::default(),
            }),
        });
        panics::watch();
        unsafe { *context = Box::into_raw(shell).cast() };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_free(context: *mut LoomContext) -> LoomStatus {
    answered(|| {
        let shell = unsafe { shell(context) }?;
        if shell.phase.get() != Phase::Idle {
            return Err(fail(INSIDE));
        }
        if shell.with(|c| c.frames.is_held()) {
            return Err(fail("the app still holds a frame"));
        }
        shell.phase.set(Phase::Working);
        panics::inside(|| attempt(|| shell.empty())).map_err(|panic| report(LOOM_FAILED, &panic.error))?;
        unsafe { free(context.cast::<Shell>()) }.map_err(|panic| report(LOOM_FAILED, &panic.error))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_locale(context: *mut LoomContext) -> LoomStatus {
    answered(|| unsafe {
        enter(context, About::Others, |s| {
            if let Some(asked) = s.with(|c| c.common.asked.clone()) {
                asked.take();
            }
            s.each(|_| true, |_, _| Box::new(Handle::locale));
            Ok(())
        })
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_environment(
    context: *mut LoomContext,
    environment: *const LoomEnvironment,
) -> LoomStatus {
    answered(|| {
        let Some(level) = (unsafe { self::environment(environment) })? else {
            return Err(fail("no environment"));
        };
        if !level.has_color("text") {
            return Err(fail("the context's environment has no `text` color"));
        }
        let set = |s: &Shell| {
            let assets = level.assets();
            let old = s.try_with(|c| {
                let old = c.level.replace(level);
                match c.check(|_| true) {
                    Ok(()) => Ok(old),
                    Err(status) => {
                        c.level = old;
                        Err(status)
                    }
                }
            })?;
            s.surround(|_| true);
            let has_new_assets = old.as_ref().is_some_and(|old| old.assets() != assets);
            if old.is_none() || has_new_assets {
                s.with(|c| {
                    for root in &mut c.roots {
                        root.is_stale |= has_new_assets;
                        root.wake(&c.common.app);
                    }
                });
            }
            Ok(())
        };
        unsafe { enter(context, About::Others, set) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_environment(
    context: *mut LoomContext,
    root: LoomRoot,
    environment: *const LoomEnvironment,
) -> LoomStatus {
    answered(|| {
        let level = unsafe { self::environment(environment) }?;
        let set = |s: &Shell| {
            s.try_with(|c| {
                let at = c.live_root_at(root)?;
                let old = core::mem::replace(&mut c.roots[at].level, level);
                c.check(|p| p.root == root).inspect_err(|_| c.roots[at].level = old)
            })?;
            s.surround(|p| p.root == root);
            Ok(())
        };
        unsafe { enter(context, About::Others, |s| s.guard(root, || set(s))?) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_environment(
    context: *mut LoomContext,
    port: LoomPort,
    environment: *const LoomEnvironment,
) -> LoomStatus {
    answered(|| {
        let level = unsafe { self::environment(environment) }?;
        let set = |s: &Shell| {
            s.try_with(|c| {
                let old = c.change(port, |p| core::mem::replace(&mut p.level, level))?;
                let checked = c.check(|p| p.number == port);
                if checked.is_err() {
                    c.change(port, |p| p.level = old)?;
                }
                checked
            })?;
            s.surround(|p| p.number == port);
            Ok(())
        };
        unsafe { enter(context, About::Port, set) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_create(
    context: *mut LoomContext,
    settings: *const LoomRootSettings,
    root: *mut LoomRoot,
) -> LoomStatus {
    answered(|| {
        if root.is_null() {
            return Err(fail("no place for the root"));
        }
        unsafe { root.write_unaligned(0) };
        let settings = unsafe { self::settings(settings) }?;
        let create = |c: &mut Context| {
            let number = c.number();
            c.roots.push(Root::new(number, settings));
            number
        };
        unsafe { root.write_unaligned(enter(context, About::Others, |s| Ok(s.with(create)))?) };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_free(context: *mut LoomContext, root: LoomRoot) -> LoomStatus {
    answered(|| unsafe { enter(context, About::Others, |s| s.guard(root, || s.close_root(root))?) })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_settings(
    context: *mut LoomContext,
    root: LoomRoot,
    settings: *const LoomRootSettings,
) -> LoomStatus {
    answered(|| {
        let settings = unsafe { self::settings(settings) }?;
        unsafe { enter(context, About::Others, |s| s.guard(root, || s.set_up(root, settings))?) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_reload(
    context: *mut LoomContext,
    root: LoomRoot,
    pages: *const LoomPageSwap,
    count: usize,
) -> LoomStatus {
    answered(|| {
        if pages.is_null() && count > 0 {
            return Err(fail("no pages"));
        }
        let read = |i| {
            let LoomPageSwap { from, to } = unsafe { pages.add(i).read_unaligned() };
            let is_whole = !from.is_null() && !to.is_null();
            is_whole.then(|| unsafe { (&*from.cast::<Page>(), &*to.cast::<Page>()) })
        };
        let Some(pages) = (0..count).map(read).collect::<Option<Vec<_>>>() else {
            return Err(fail("one of the pages is missing"));
        };
        unsafe { enter(context, About::Others, |s| s.guard(root, || s.reload(root, &pages))?) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_update(
    context: *mut LoomContext,
    root: LoomRoot,
    now: f64,
    utc: f64,
    update: *mut *const LoomUpdate,
) -> LoomStatus {
    answered(|| {
        if update.is_null() {
            return Err(fail("no place for the update"));
        }
        unsafe { *update = ptr::null() };
        let run = |s: &Shell| s.guard(root, || s.update(root, now, utc))?;
        unsafe { *update = enter(context, About::Others, run)? };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_frame_free(frame: *const LoomFrame) {
    caught(ptr::null_mut(), (), || {
        if !frame.is_null() {
            unsafe { &*frame.cast::<Frame>() }.let_go();
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_frame_sample(_: *const LoomFrame, _: f64, _: *mut LoomSample, _: usize) -> usize {
    caught(ptr::null_mut(), 0, || 0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_answer_failed(answer: *mut LoomAnswer, message: LoomString) {
    caught(ptr::null_mut(), (), || {
        if answer.is_null() {
            return;
        }
        let words = unsafe { bytes(message) }.map_or_else(Default::default, String::from_utf8_lossy);
        let answer = unsafe { &mut *answer.cast::<view::Answer>() };
        answer.value = None;
        answer.failure.get_or_insert_default().whole = Some(words.into());
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_answer_row_failed(answer: *mut LoomAnswer, index: u64, message: LoomString) {
    caught(ptr::null_mut(), (), || {
        if answer.is_null() {
            return;
        }
        let words = unsafe { bytes(message) }.map_or_else(Default::default, String::from_utf8_lossy);
        let answer = unsafe { &mut *answer.cast::<view::Answer>() };
        answer.failure.get_or_insert_default().rows.push((index, words.into()));
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_create(
    context: *mut LoomContext,
    root: LoomRoot,
    page: *const LoomPage,
    tag: u64,
    port: *mut LoomPort,
) -> LoomStatus {
    answered(|| {
        if port.is_null() {
            return Err(fail("no place for the port"));
        }
        unsafe { port.write_unaligned(0) };
        if page.is_null() {
            return Err(fail("no page"));
        }
        let page = unsafe { &*page.cast::<Page>() };
        let open = |s: &Shell| s.guard(root, || s.open(root, page, tag))?;
        unsafe { port.write_unaligned(enter(context, About::Port, open)?) };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_free(context: *mut LoomContext, port: LoomPort) -> LoomStatus {
    answered(|| unsafe { enter(context, About::Port, |s| s.close(port)) })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_largest(
    context: *mut LoomContext,
    port: LoomPort,
    width: f64,
    height: f64,
) -> LoomStatus {
    answered(|| {
        if !is_a_limit(width, height) {
            return Err(fail("the size is not a size"));
        }
        let limit = |s: &Shell| {
            s.try_with(|c| {
                let root = c.change(port, |port| port.root)?;
                let at = c.root_at(root)?;
                let largest = LoomPoint { x: width, y: height };
                let is_given = width > 0.0 || height > 0.0;
                c.roots[at].set_largest(port, is_given.then_some(largest));
                Ok(())
            })?;
            s.limit(|p| p.number == port);
            Ok(())
        };
        unsafe { enter(context, About::Port, limit) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_resize(
    context: *mut LoomContext,
    port: LoomPort,
    width: f64,
    height: f64,
) -> LoomStatus {
    answered(|| {
        if !(width >= 0.0 && height >= 0.0) {
            return Err(fail("the size is not a size"));
        }
        let resize = |s: &Shell| {
            let (scale, largest) = s.try_with(|c| {
                let set = |port: &mut Port| {
                    port.set_size(LoomPoint { x: width, y: height });
                    (port.root, port.takes_its_content_s_size())
                };
                let (root, is_limited) = c.change(port, set)?;
                let root = &c.roots[c.root_at(root)?];
                Ok((root.settings.scale, is_limited.then(|| root.largest(port))))
            })?;
            s.run(port, None, |handle| {
                handle.resize(width, height, scale);
                largest.map(|largest| handle.set_largest(largest));
                Ok(())
            })
        };
        unsafe { enter(context, About::Port, resize) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_measure(
    context: *mut LoomContext,
    port: LoomPort,
    now: f64,
    utc: f64,
    size: *mut LoomPoint,
) -> LoomStatus {
    answered(|| {
        if size.is_null() {
            return Err(fail("no place for the size"));
        }
        let measured = unsafe { enter(context, About::Port, |s| s.measure(port, now, utc)) }?;
        unsafe { size.write_unaligned(measured) };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_show(context: *mut LoomContext, port: LoomPort, shown: bool) -> LoomStatus {
    answered(|| unsafe { enter(context, About::Port, |s| s.show(port, shown)) })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_next_event(context: *mut LoomContext) -> *const LoomEvent {
    caught(ptr::null_mut(), ptr::null(), || {
        let Ok(Some(slip)) = (unsafe { enter(context, About::Others, |s| Ok(s.with(|c| c.queue.next()))) }) else {
            return ptr::null();
        };
        unsafe { shell(context) }.map_or(ptr::null(), |shell| shell.given.borrow_mut().give(slip))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_event_free(context: *mut LoomContext, event: *const LoomEvent) {
    caught(ptr::null_mut(), (), || {
        if let Ok(shell) = unsafe { shell(context) } {
            shell.given.borrow_mut().take_back(event);
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_set(
    context: *mut LoomContext,
    port: LoomPort,
    now: f64,
    name: LoomString,
    value: *const LoomValue,
) -> LoomStatus {
    answered(|| {
        let name = done(unsafe { input::text(name, "the name isn't UTF-8") })?;
        let value = done(unsafe { input::value(value) })?;
        let set = |s: &Shell| {
            s.run(port, Some(now), |handle| {
                if handle.set(name, value) { Ok(()) } else { Err("the page has no state of that name") }
            })?;
            s.with(|c| c.queue.drop_last_states(port, Some(name)));
            Ok(())
        };
        unsafe { enter(context, About::Port, set) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_watch(
    context: *mut LoomContext,
    port: LoomPort,
    names: *const LoomString,
    count: usize,
) -> LoomStatus {
    answered(|| {
        let names = done(unsafe { input::names(names, count) })?;
        let watch = |s: &Shell| {
            s.run(port, None, |handle| {
                handle.watch(names);
                Ok(())
            })?;
            s.with(|c| c.queue.drop_last_states(port, None));
            Ok(())
        };
        unsafe { enter(context, About::Port, watch) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_send(
    context: *mut LoomContext,
    port: LoomPort,
    now: f64,
    event: LoomString,
    arguments: *const LoomValue,
    count: usize,
) -> LoomStatus {
    answered(|| {
        let name = done(unsafe { input::text(event, "the event's name isn't UTF-8") })?;
        let arguments = done(unsafe { input::arguments(arguments, count) })?;
        unsafe {
            run(context, port, Some(now), |handle| {
                handle.send(name, &arguments);
                Ok(())
            })
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_answer(
    context: *mut LoomContext,
    now: f64,
    call: u64,
    value: *const LoomValue,
    failed: bool,
) -> LoomStatus {
    answered(|| {
        let value = done(unsafe { input::value(value) })?;
        let now = done(input::time(now))?;
        let answer = |s: &Shell| {
            let Some(port) = s.first(|handle| handle.waits_for(call)) else { return Ok(()) };
            s.run(port, Some(now), |handle| {
                handle.answer(call, if failed { Err(value) } else { Ok(value) });
                Ok(())
            })
        };
        unsafe { enter(context, About::Others, answer) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_deliver(
    context: *mut LoomContext,
    now: f64,
    subscription: u64,
    value: *const LoomValue,
) -> LoomStatus {
    answered(|| {
        let value = done(unsafe { input::value(value) })?;
        let now = done(input::time(now))?;
        let deliver = |s: &Shell| {
            let Some(port) = s.first(|handle| handle.hears(subscription)) else { return Ok(()) };
            s.run(port, Some(now), |handle| {
                handle.deliver(subscription, value);
                Ok(())
            })
        };
        unsafe { enter(context, About::Others, deliver) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_rows_changed(
    context: *mut LoomContext,
    port: LoomPort,
    now: f64,
    list: u64,
    changes: *const LoomRowChange,
    count: usize,
) -> LoomStatus {
    answered(|| {
        let edits = done(unsafe { input::edits(changes, count) })?;
        unsafe { run(context, port, Some(now), |handle| handle.rows_changed(list, &edits)) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_rows_held(
    context: *mut LoomContext,
    port: LoomPort,
    list: u64,
    from: u64,
    first: *mut u64,
    count: *mut u64,
) -> bool {
    caught(ptr::null_mut(), false, || {
        let held = unsafe { ask(context, port, |handle| handle.rows_held(list, from)) }.ok().flatten();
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
pub unsafe extern "C" fn loom_port_size_changed(context: *mut LoomContext, port: LoomPort, item: LoomId) -> LoomStatus {
    answered(|| {
        if item == 0 {
            return Err(fail("no item has the id 0"));
        }
        unsafe {
            run(context, port, None, |handle| {
                handle.size_changed(item);
                Ok(())
            })
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_pointer(
    context: *mut LoomContext,
    port: LoomPort,
    pointer: *const LoomPointer,
    result: *mut LoomPointerResult,
) -> LoomStatus {
    answered(|| {
        let p = done(unsafe { input::pointer(pointer, result) })?;
        let used = unsafe { run(context, port, Some(p.time), |handle| Ok(handle.pointer(&p))) }?;
        unsafe { result.write_unaligned(used) };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_key(
    context: *mut LoomContext,
    port: LoomPort,
    key: *const LoomKey,
    result: *mut LoomKeyResult,
) -> LoomStatus {
    answered(|| {
        let (key, time) = done(unsafe { input::key(key, result) })?;
        let used = unsafe { run(context, port, Some(time), |handle| handle.key(&key)) }?;
        unsafe { result.write_unaligned(used) };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_focus(
    context: *mut LoomContext,
    port: LoomPort,
    now: f64,
    focus: LoomFocus,
    item: LoomId,
    part: u32,
    focused: *mut LoomId,
) -> LoomStatus {
    answered(|| {
        let to = done(input::focus(focus, item, part))?;
        let took = unsafe { run(context, port, Some(now), |handle| Ok(handle.focus(to))) }?;
        if !focused.is_null() {
            unsafe { focused.write_unaligned(took) };
        }
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_scrolled(
    context: *mut LoomContext,
    port: LoomPort,
    now: f64,
    scroll: LoomId,
    at: f64,
    rest: f64,
) -> LoomStatus {
    answered(|| {
        if !at.is_finite() || !rest.is_finite() {
            return Err(fail("a scroll position is not a number"));
        }
        let scrolled =
            |handle: &mut Handle| if handle.scrolled(scroll, at, rest) { Ok(()) } else { Err("no scroll has that id") };
        unsafe { run(context, port, Some(now), scrolled) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_changed(
    context: *mut LoomContext,
    port: LoomPort,
    now: f64,
    item: LoomId,
    value: *const LoomValue,
    is_done: bool,
) -> LoomStatus {
    answered(|| {
        let value = done(unsafe { input::value(value) })?;
        unsafe { run(context, port, Some(now), |handle| handle.changed(item, value, is_done)) }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_do(
    context: *mut LoomContext,
    port: LoomPort,
    now: f64,
    item: LoomId,
    part: u32,
    action: LoomSpokenAction,
    index: u32,
) -> LoomStatus {
    answered(|| {
        let act = done(input::act(action, index))?;
        unsafe {
            run(context, port, Some(now), |handle| {
                handle.act(item, part, act);
                Ok(())
            })
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_find(context: *mut LoomContext, port: LoomPort, name: LoomString) -> LoomId {
    caught(ptr::null_mut(), 0, || match unsafe { input::text(name, "") } {
        Ok(name) if !name.is_empty() => unsafe { ask(context, port, |handle| handle.find(name)) }.unwrap_or(0),
        _ => 0,
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_at(context: *mut LoomContext, port: LoomPort, now: f64, point: LoomPoint) -> LoomId {
    caught(ptr::null_mut(), 0, || {
        unsafe { ask(context, port, |handle| handle.item_at(point.x, point.y, now)) }.unwrap_or(0)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_corners(
    context: *mut LoomContext,
    port: LoomPort,
    now: f64,
    item: LoomId,
    corners: *mut LoomPoint,
) -> bool {
    caught(ptr::null_mut(), false, || {
        if corners.is_null() {
            return false;
        }
        let Ok(Some(found)) = (unsafe { ask(context, port, |handle| handle.corners(item, now)) }) else {
            return false;
        };
        for (k, corner) in found.into_iter().enumerate() {
            unsafe { corners.add(k).write_unaligned(corner) };
        }
        true
    })
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use core::ffi::c_void;
    use core::mem;

    use super::*;
    use crate::{loom_error, loom_page_compile, loom_page_free};

    fn text(s: &str) -> LoomString {
        LoomString { data: s.as_ptr().cast(), size: s.len() }
    }

    fn error() -> String {
        let e = loom_error();
        String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(e.data.cast::<u8>(), e.size) }).into_owned()
    }

    unsafe extern "C" fn wake(woken: *mut c_void, _: LoomRoot) {
        unsafe { *woken.cast::<u32>() += 1 };
    }

    unsafe fn opened(woken: &mut u32) -> (*mut LoomContext, LoomRoot, [LoomPort; 2]) {
        let none = ptr::null();
        let (mut page, mut context, mut root, mut ports) = (ptr::null_mut(), ptr::null_mut(), 0, [0; 2]);
        let compile = LoomCompile {
            source: text("// converted\ncomponent Page { VStack { Text(\"a\"); Text(\"b\") } }\n"),
            name: text(""),
            prelude: text(""),
            libraries: none,
            library_count: 0,
            context: ptr::null_mut(),
            module: None,
            flags: 0,
        };
        let black = LoomNamedColor { name: text("text"), color: 1, gradient: ptr::null(), material: text("") };
        unsafe {
            let app = LoomApp { context: ptr::from_mut(woken).cast(), wake: Some(wake), ..mem::zeroed() };
            let environment = LoomEnvironment { colors: &black, color_count: 1, ..mem::zeroed() };
            let settings = LoomRootSettings { scale: 1.0, screen_reader: true, ..mem::zeroed() };
            assert_eq!(loom_page_compile(&compile, &mut page), LOOM_OK, "{}", error());
            assert_eq!(loom_context_create(LOOM_INTERFACE, &app, &mut context), LOOM_OK, "{}", error());
            assert_eq!(loom_context_environment(context, &environment), LOOM_OK);
            assert_eq!(loom_root_create(context, &settings, &mut root), LOOM_OK);
            for port in &mut ports {
                assert_eq!(loom_port_create(context, root, page, 0, port), LOOM_OK);
                assert_eq!(loom_port_resize(context, *port, 100.0, 100.0), LOOM_OK);
            }
            loom_page_free(page);
        }
        (context, root, ports)
    }

    #[test]
    fn a_panic_stops_its_port_for_good_and_no_other() {
        let mut woken = 0;
        unsafe {
            let (context, root, [bad, good]) = opened(&mut woken);
            let mut update = ptr::null();
            assert_eq!(loom_root_update(context, root, 1.0, 1.0, &mut update), LOOM_OK);
            let (first, spoken) = ((*(*(*(*update).frame).ports).places).item, (*(*update).ports).spoken_count);
            let first = (*first).id;
            assert_eq!(spoken, 2);
            loom_frame_free((*update).frame);
            woken = 0;
            let status = answered(|| run(context, bad, Some(2.0), |_| -> Read<()> { panic!("on purpose") }));
            assert_eq!((status, error()), (LOOM_FAILED, "the engine failed: on purpose".into()));
            assert_eq!(woken, 1);
            assert_eq!(loom_port_resize(context, bad, 50.0, 50.0), LOOM_FAILED);
            assert_eq!(error(), "the engine failed: on purpose");
            assert_eq!(loom_port_at(context, bad, 2.0, LoomPoint { x: 1.0, y: 1.0 }), 0);
            assert_eq!(loom_port_resize(context, good, 50.0, 50.0), LOOM_OK);

            assert_eq!(loom_root_update(context, root, 3.0, 3.0, &mut update), LOOM_OK);
            let frame = &*(*update).frame;
            let ports = core::slice::from_raw_parts(frame.ports, frame.port_count);
            assert_eq!((ports[0].state, ports[0].place_count), (LOOM_PORT_FAILED, 0));
            assert_eq!((ports[1].state, ports[1].width), (LOOM_PORT_READY, 50.0));
            let told = &*(*update).ports;
            assert_eq!((told.port, told.removed_count, *told.removed), (bad, 1, first));
            assert_eq!((told.spoken_count, told.spoken_removed_count), (0, spoken));
            loom_frame_free(frame);
            assert_eq!(loom_root_update(context, root, 4.0, 4.0, &mut update), LOOM_OK);
            assert_eq!(((*update).frame, (*update).port_count), (ptr::from_ref(frame), 0));
            loom_frame_free(frame);
            assert_eq!(loom_port_free(context, bad), LOOM_OK);
            assert_eq!(loom_context_free(context), LOOM_OK, "{}", error());
        }
    }

    #[test]
    fn a_panic_in_a_question_about_a_port_wakes_its_root_once() {
        let mut woken = 0;
        unsafe {
            let (context, root, [bad, _]) = opened(&mut woken);
            let mut update = ptr::null();
            assert_eq!(loom_root_update(context, root, 1.0, 1.0, &mut update), LOOM_OK);
            loom_frame_free((*update).frame);
            woken = 0;
            for _ in 0..2 {
                assert!(ask(context, bad, |_| -> LoomId { panic!("on purpose") }).is_err());
                assert_eq!((woken, error()), (1, "the engine failed: on purpose".into()));
            }
            assert_eq!(loom_root_update(context, root, 2.0, 2.0, &mut update), LOOM_OK);
            assert_eq!((*(*(*update).frame).ports).state, LOOM_PORT_FAILED);
            loom_frame_free((*update).frame);
            assert_eq!(loom_port_find(context, bad, text("a")), 0);
            assert_eq!(woken, 1);
            assert_eq!(loom_context_free(context), LOOM_OK, "{}", error());
        }
    }

    #[test]
    fn a_panic_outside_a_port_stops_the_context_and_it_can_be_freed() {
        let mut woken = 0;
        unsafe {
            let (context, root, _) = opened(&mut woken);
            let status = answered(|| enter(context, About::Others, |_| -> Done { panic!("on purpose") }));
            assert_eq!((status, error()), (LOOM_FAILED, "the engine failed: on purpose".into()));
            let mut update = ptr::null();
            assert_eq!(loom_root_update(context, root, 1.0, 1.0, &mut update), LOOM_FAILED);
            assert!(loom_context_next_event(context).is_null());
            assert_eq!(loom_context_free(context), LOOM_OK, "{}", error());
        }
    }
}
