use core::ptr;
use std::cell::RefCell;
use std::rc::Rc;
use std::thread::{self, ThreadId};

use loom_page::look::Theme;
use loom_page::numbers::Counter;

use crate::environment::{self, Level};
use crate::ffi::*;
use crate::frame::{Frame, Frames};
use crate::input::{self, Read};
use crate::page::Page;
use crate::port::{Handle, Port};
use crate::queue::{Given, Queue};
use crate::root::Root;
use crate::view::{self, Offered};
use crate::{OTHER_INTERFACE, attempt, caught, clear, fail, free, report};

const NO_CONTEXT: &str = "no context";
const OTHER_THREAD: &str = "a context belongs to the thread that made it";
const INSIDE: &str = "the app called the context from inside one of its own callbacks";

type Act = Box<dyn FnOnce(&mut Handle)>;
type Done<T = ()> = Result<T, LoomStatus>;

struct Shell {
    thread: ThreadId,
    failure: RefCell<Option<Box<str>>>,
    given: RefCell<Given>,
    context: RefCell<Context>,
}

pub(crate) struct Context {
    app: Rc<LoomApp>,
    offered: Offered,
    counter: Counter,
    last: u64,
    level: Option<Level>,
    roots: Vec<Root>,
    ports: Vec<Port>,
    queue: Queue,
    frames: Frames,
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

unsafe fn enter<T>(context: *mut LoomContext, body: impl FnOnce(&mut Context) -> Done<T>) -> Done<T> {
    let shell = unsafe { shell(context) }?;
    if let Some(error) = shell.failure.borrow().as_deref() {
        return Err(report(LOOM_FAILED, error));
    }
    let Ok(mut inside) = shell.context.try_borrow_mut() else { return Err(fail(INSIDE)) };
    let run = || {
        inside.frames.sweep();
        body(&mut inside)
    };
    attempt(run).unwrap_or_else(|error| {
        shell.failure.replace(Some(error.as_str().into()));
        Err(report(LOOM_FAILED, &error))
    })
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

    fn port_at(&self, port: LoomPort) -> Done<usize> {
        self.ports.binary_search_by_key(&port, |p| p.number).map_err(|_| gone())
    }

    fn live_at(&self, port: LoomPort) -> Done<usize> {
        let at = self.port_at(port)?;
        match self.ports[at].failure() {
            Some(why) => Err(report(LOOM_FAILED, why)),
            None => Ok(at),
        }
    }

    fn wake(&mut self, root: LoomRoot, is_stale: bool) {
        if let Ok(at) = self.root_at(root) {
            self.roots[at].is_stale |= is_stale;
            self.roots[at].wake(&self.app);
        }
    }

    fn settle(&mut self, at: usize, had_keyboard: Option<LoomId>) {
        let port = &mut self.ports[at];
        self.queue.follow(port, had_keyboard);
        let has_failed = port.failure().is_some();
        if has_failed || port.needs_update() {
            let root = port.root;
            self.wake(root, has_failed);
        }
    }

    fn run_at<T>(&mut self, at: usize, now: Option<f64>, body: impl FnOnce(&mut Handle) -> Read<T>) -> Done<T> {
        let port = &mut self.ports[at];
        let had_keyboard = port.focused_in_app();
        let ran = port.run(now, body);
        self.settle(at, had_keyboard);
        match ran {
            Ok(done) => done.map_err(fail),
            Err(error) => Err(report(LOOM_FAILED, &error)),
        }
    }

    pub(crate) fn run<T>(
        &mut self,
        port: LoomPort,
        now: Option<f64>,
        body: impl FnOnce(&mut Handle) -> Read<T>,
    ) -> Done<T> {
        let at = self.live_at(port)?;
        if now.is_some_and(|now| !now.is_finite()) {
            return Err(fail("now isn't a finite number"));
        }
        self.run_at(at, now, body)
    }

    fn measure(&mut self, port: LoomPort, now: f64, utc: f64) -> Done<LoomPoint> {
        let at = self.live_at(port)?;
        if !now.is_finite() || !utc.is_finite() {
            return Err(fail("now or utc isn't a finite number"));
        }
        if self.level.is_none() {
            return Err(fail("the context has no environment yet"));
        }
        let had_keyboard = self.ports[at].focused_in_app();
        let measured = self.ports[at].measure(now, utc);
        self.settle(at, had_keyboard);
        match measured {
            Ok(Ok(size)) => Ok(size),
            Ok(Err(why)) => Err(report(LOOM_NOT_READY, &why)),
            Err(error) => Err(report(LOOM_FAILED, &error)),
        }
    }

    fn each(&mut self, which: impl Fn(&Port) -> bool, act: impl Fn(&Context, &Port) -> Act) {
        for at in 0..self.ports.len() {
            let port = &self.ports[at];
            if port.failure().is_none() && which(port) {
                let act = act(self, port);
                _ = self.run_at(at, None, |handle| {
                    act(handle);
                    Ok(())
                });
            }
        }
    }

    fn theme(&self, port: &Port) -> Option<Theme> {
        let root = self.roots.iter().find(|r| r.number == port.root)?;
        let levels = [self.level.as_ref(), root.level.as_ref(), port.level.as_ref()];
        Some(environment::theme(levels, &root.settings))
    }

    fn surround(&mut self, which: impl Fn(&Port) -> bool) {
        self.each(which, |context, port| {
            let Some(theme) = context.theme(port) else { return Box::new(|_| ()) };
            Box::new(|handle| {
                handle.set_theme(theme);
                handle.call_again();
            })
        });
    }

    fn open(&mut self, root: LoomRoot, page: &Page, tag: u64) -> Done<LoomPort> {
        let at = self.root_at(root)?;
        let port = self.number();
        let settings = &self.roots[at].settings;
        let theme = environment::theme([self.level.as_ref(), self.roots[at].level.as_ref(), None], settings);
        let who = LoomCaller { root, port, tag };
        let opened = attempt(|| Port::open(who, page, &self.app, &self.offered, &self.counter, theme));
        match opened {
            Ok(Ok(opened)) => self.ports.push(opened),
            Ok(Err((status, error))) => return Err(report(status, &error)),
            Err(error) => return Err(report(LOOM_FAILED, &error)),
        }
        self.settle(self.ports.len() - 1, None);
        self.wake(root, true);
        Ok(port)
    }

    fn close(&mut self, at: usize) {
        let port = self.ports.remove(at);
        self.queue.drop_port(port.number);
        if let Ok(root) = self.root_at(port.root) {
            self.roots[root].bury(port, &mut self.frames);
        }
    }

    fn close_root(&mut self, root: LoomRoot) -> Done {
        let at = self.root_at(root)?;
        while let Some(port) = self.ports.iter().position(|p| p.root == root) {
            self.close(port);
        }
        let mut root = self.roots.remove(at);
        root.close(&mut self.frames);
        self.frames.sweep();
        Ok(())
    }

    fn set_up(&mut self, root: LoomRoot, settings: LoomRootSettings) -> Done {
        let at = self.root_at(root)?;
        let old = core::mem::replace(&mut self.roots[at].settings, settings);
        let feel = |s: &LoomRootSettings| {
            let hover = (s.hover_keeps_press, s.hover_includes_parents);
            (s.halves_up, s.hold_time.to_bits(), s.drag_distance.to_bits(), hover, s.screen_reader)
        };
        if feel(&old) != feel(&settings) {
            self.each(
                |p| p.root == root,
                |context, port| {
                    let theme = context.theme(port);
                    Box::new(|handle| _ = theme.map(|theme| handle.set_theme(theme)))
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
            self.wake(root, true);
        }
        Ok(())
    }

    fn reload(&mut self, root: LoomRoot, pages: &[(&Page, &Page)]) -> Done {
        self.root_at(root)?;
        let mut opened = Vec::new();
        for (at, port) in self.ports.iter().enumerate().filter(|(_, p)| p.root == root) {
            if let Some((_, to)) = pages.iter().find(|(from, _)| port.shows(from)) {
                match port.reopen(to) {
                    Ok(page) => opened.push((at, *to, page)),
                    Err((status, error)) => return Err(report(status, &error)),
                }
            }
        }
        for (at, page, document) in opened {
            self.queue.drop_moves(self.ports[at].number);
            self.ports[at].replace(page, document);
            self.settle(at, None);
        }
        Ok(())
    }
}

unsafe fn environment(from: *const LoomEnvironment) -> Done<Option<Level>> {
    if from.is_null() {
        return Ok(None);
    }
    match unsafe { Level::read(&from.read_unaligned()) } {
        Some(level) => Ok(Some(level)),
        None => Err(fail("a color or a font of the environment isn't valid")),
    }
}

unsafe fn settings(from: *const LoomRootSettings) -> Done<LoomRootSettings> {
    if from.is_null() {
        return Err(fail("no settings"));
    }
    let settings = unsafe { from.read_unaligned() };
    if !(settings.scale.is_finite() && settings.scale > 0.0) {
        return Err(fail("the scale isn't a scale"));
    }
    Ok(settings)
}

unsafe fn run<T>(
    context: *mut LoomContext,
    port: LoomPort,
    now: Option<f64>,
    body: impl FnOnce(&mut Handle) -> Read<T>,
) -> Done<T> {
    unsafe { enter(context, |c| c.run(port, now, body)) }
}

unsafe fn ask<T>(context: *mut LoomContext, port: LoomPort, body: impl FnOnce(&mut Handle) -> T) -> Done<T> {
    let ask = |c: &mut Context| {
        let at = c.live_at(port)?;
        let had_keyboard = c.ports[at].focused_in_app();
        c.ports[at].attempt(body).map_err(|error| {
            c.settle(at, had_keyboard);
            report(LOOM_FAILED, &error)
        })
    };
    unsafe { enter(context, ask) }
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
            failure: RefCell::default(),
            given: RefCell::default(),
            context: RefCell::new(Context {
                app: Rc::new(LoomApp { functions: ptr::null(), function_count: 0, ..app }),
                offered,
                counter: Counter::default(),
                last: 0,
                level: None,
                roots: Vec::new(),
                ports: Vec::new(),
                queue: Queue::default(),
                frames: Frames::default(),
            }),
        });
        unsafe { *context = Box::into_raw(shell).cast() };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_free(context: *mut LoomContext) -> LoomStatus {
    answered(|| {
        let shell = unsafe { shell(context) }?;
        let Ok(mut inside) = shell.context.try_borrow_mut() else { return Err(fail(INSIDE)) };
        if inside.frames.is_held() {
            return Err(fail("the app still holds a frame"));
        }
        while let Some(port) = inside.ports.pop() {
            port.free();
        }
        inside.roots.clear();
        inside.frames = Frames::default();
        drop(inside);
        unsafe { free(context.cast::<Shell>()) };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_locale(context: *mut LoomContext) -> LoomStatus {
    answered(|| unsafe {
        enter(context, |c| {
            c.each(|_| true, |_, _| Box::new(Handle::locale));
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
        let set = |c: &mut Context| {
            let is_first = c.level.replace(level).is_none();
            c.surround(|_| true);
            if is_first {
                c.roots.iter_mut().for_each(|r| r.wake(&c.app));
            }
            Ok(())
        };
        unsafe { enter(context, set) }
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
        let set = |c: &mut Context| {
            let at = c.root_at(root)?;
            c.roots[at].level = level;
            c.surround(|p| p.root == root);
            Ok(())
        };
        unsafe { enter(context, set) }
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
        let set = |c: &mut Context| {
            let at = c.live_at(port)?;
            c.ports[at].level = level;
            c.surround(|p| p.number == port);
            Ok(())
        };
        unsafe { enter(context, set) }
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
            Ok(number)
        };
        unsafe { root.write_unaligned(enter(context, create)?) };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_free(context: *mut LoomContext, root: LoomRoot) -> LoomStatus {
    answered(|| unsafe { enter(context, |c| c.close_root(root)) })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_root_settings(
    context: *mut LoomContext,
    root: LoomRoot,
    settings: *const LoomRootSettings,
) -> LoomStatus {
    answered(|| {
        let settings = unsafe { self::settings(settings) }?;
        unsafe { enter(context, |c| c.set_up(root, settings)) }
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
        unsafe { enter(context, |c| c.reload(root, &pages)) }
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
        let run = |c: &mut Context| {
            let at = c.root_at(root)?;
            c.roots[at].rest();
            if !now.is_finite() || !utc.is_finite() {
                return Err(fail("now or utc isn't a finite number"));
            }
            if c.level.is_none() {
                return Err(fail("the context has no environment yet"));
            }
            Ok(c.roots[at].update(&mut c.ports, &mut c.queue, &mut c.frames, now, utc))
        };
        unsafe { *update = enter(context, run)? };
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
pub unsafe extern "C" fn loom_answer_failed(_: *mut LoomAnswer, _: LoomString) {
    caught(ptr::null_mut(), (), || ())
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
        unsafe { port.write_unaligned(enter(context, |c| c.open(root, page, tag))?) };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_free(context: *mut LoomContext, port: LoomPort) -> LoomStatus {
    answered(|| unsafe {
        enter(context, |c| {
            let at = c.port_at(port)?;
            let root = c.ports[at].root;
            c.close(at);
            c.wake(root, true);
            Ok(())
        })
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
        let resize = |c: &mut Context| {
            let at = c.live_at(port)?;
            let scale = c.roots[c.root_at(c.ports[at].root)?].settings.scale;
            c.ports[at].set_size(LoomPoint { x: width, y: height });
            c.run_at(at, None, |handle| {
                handle.resize(width, height, scale);
                Ok(())
            })
        };
        unsafe { enter(context, resize) }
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
        let measured = unsafe { enter(context, |c| c.measure(port, now, utc)) }?;
        unsafe { size.write_unaligned(measured) };
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_port_show(context: *mut LoomContext, port: LoomPort, shown: bool) -> LoomStatus {
    answered(|| unsafe {
        enter(context, |c| {
            let at = c.live_at(port)?;
            if c.ports[at].show(shown) && shown {
                c.wake(c.ports[at].root, false);
            }
            Ok(())
        })
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loom_context_next_event(context: *mut LoomContext) -> *const LoomEvent {
    caught(ptr::null_mut(), ptr::null(), || {
        let Ok(Some(slip)) = (unsafe { enter(context, |c| Ok(c.queue.next())) }) else { return ptr::null() };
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
        let set = |c: &mut Context| {
            c.run(port, Some(now), |handle| {
                if handle.set(name, value) { Ok(()) } else { Err("the page has no state of that name") }
            })?;
            c.queue.drop_last_states(port, Some(name));
            Ok(())
        };
        unsafe { enter(context, set) }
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
        let watch = |c: &mut Context| {
            c.run(port, None, |handle| {
                handle.watch(names);
                Ok(())
            })?;
            c.queue.drop_last_states(port, None);
            Ok(())
        };
        unsafe { enter(context, watch) }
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
        let answer = |c: &mut Context| {
            let Some(at) = c.ports.iter().position(|p| p.waits_for(call)) else { return Ok(()) };
            c.run_at(at, Some(now), |handle| {
                handle.answer(call, if failed { Err(value) } else { Ok(value) });
                Ok(())
            })
        };
        unsafe { enter(context, answer) }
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
        let deliver = |c: &mut Context| {
            let Some(at) = c.ports.iter().position(|p| p.hears(subscription)) else { return Ok(()) };
            c.run_at(at, Some(now), |handle| {
                handle.deliver(subscription, value);
                Ok(())
            })
        };
        unsafe { enter(context, deliver) }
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
            source: text("title \"T\"\nVStack { Text(\"a\"); Text(\"b\") }\n"),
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
            let status = answered(|| enter(context, |_| -> Done { panic!("on purpose") }));
            assert_eq!((status, error()), (LOOM_FAILED, "the engine failed: on purpose".into()));
            let mut update = ptr::null();
            assert_eq!(loom_root_update(context, root, 1.0, 1.0, &mut update), LOOM_FAILED);
            assert!(loom_context_next_event(context).is_null());
            assert_eq!(loom_context_free(context), LOOM_OK, "{}", error());
        }
    }
}
