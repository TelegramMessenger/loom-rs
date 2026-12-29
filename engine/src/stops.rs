use core::ffi::c_void;
use core::{mem, ptr};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use crate::ffi::*;
use crate::panics::trips;
use crate::{bytes, context::*, loom_page_compile, loom_page_free};

const SIBLING: u64 = 1;
const FREED: u64 = 2;
const HOLDER: u64 = 3;
const FAR: u64 = 4;
const INNER: u64 = 9;

const HOLDS: &str = r#"// converted
extern image box

component Page {
    state n = 1
    public func grow() { n += 1 }

    VStack {
        Image(.box).id("box")
        Text("n \(n)")
        if n > 1 { Text("more") }
    }
}
"#;
const COUNTS: &str = r#"// converted
component Page {
    event grown()
    state n = 1

    public func grow() {
        n += 1
        emit grown()
    }

    VStack { Text("n \(n)") }
}
"#;

struct Told {
    stops: LoomFaultStops,
    root: LoomRoot,
    port: LoomPort,
    tag: u64,
    page: String,
    engine: (String, u32),
    details: String,
}

#[derive(Default)]
struct App {
    context: Cell<*mut LoomContext>,
    holds: Cell<LoomPort>,
    sibling: Cell<LoomPort>,
    freed: Cell<LoomPort>,
    inner: Cell<LoomPort>,
    page: Cell<*mut LoomPage>,
    root: Cell<LoomRoot>,
    told: RefCell<Vec<Told>>,
    woken: RefCell<Vec<LoomRoot>>,
}

fn text(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

unsafe fn string(s: LoomString) -> String {
    String::from_utf8_lossy(unsafe { bytes(s) }.unwrap()).into_owned()
}

unsafe extern "C" fn wake(context: *mut c_void, root: LoomRoot) {
    unsafe { &*context.cast::<App>() }.woken.borrow_mut().push(root);
}

unsafe extern "C" fn fault(context: *mut c_void, fault: *const LoomFault) {
    let (app, f) = unsafe { (&*context.cast::<App>(), &*fault) };
    assert_eq!(f.kind, LOOM_FAULT_ENGINE);
    let mut size = LoomPoint { x: 0.0, y: 0.0 };
    unsafe {
        assert_eq!(string(f.message), "the engine failed");
        assert_eq!(loom_port_measure(app.context.get(), app.sibling.get(), 1.0, 1.0, &mut size), LOOM_BAD_CALL);
        app.told.borrow_mut().push(Told {
            stops: f.stops,
            root: f.root,
            port: f.port,
            tag: f.tag,
            page: string(f.page),
            engine: (string(f.engine.file), f.engine.line),
            details: string(f.details),
        });
    }
}

unsafe extern "C" fn port_at(_: *mut c_void, _: LoomRoot, _: LoomPort, at: *mut LoomPoint) -> bool {
    unsafe { *at = LoomPoint { x: 0.0, y: 0.0 } };
    true
}

unsafe extern "C" fn measure(
    context: *mut c_void,
    caller: *const LoomCaller,
    _: *const LoomMeasure,
    size: *mut LoomTextSize,
) -> bool {
    let app = unsafe { &*context.cast::<App>() };
    let context = app.context.get();
    let mut inside = LoomPoint { x: 0.0, y: 0.0 };
    unsafe {
        if (*caller).port == app.holds.get() {
            if app.inner.get() == 0 {
                let mut inner = 0;
                loom_port_create(context, app.root.get(), app.page.get(), INNER, &mut inner);
                loom_port_resize(context, inner, 100.0, f64::INFINITY);
                app.inner.set(inner);
            }
            loom_port_send(context, app.sibling.get(), 2.0, text("grow"), ptr::null(), 0);
            loom_port_measure(context, app.inner.get(), 1.0, 1.0, &mut inside);
            loom_port_free(context, app.freed.get());
        }
        *size = LoomTextSize { width: 10.0, height: 10.0 + inside.y, ..*size };
    }
    true
}

unsafe fn compiled(source: &str, name: &str) -> *mut LoomPage {
    let mut page = ptr::null_mut();
    let compile = LoomCompile {
        source: text(source),
        name: text(name),
        prelude: text(""),
        libraries: ptr::null(),
        library_count: 0,
        context: ptr::null_mut(),
        module: None,
        flags: 0,
    };
    assert_eq!(unsafe { loom_page_compile(&compile, &mut page) }, LOOM_OK);
    page
}

unsafe fn updated(context: *mut LoomContext, root: LoomRoot, now: f64) -> Option<*const LoomFrame> {
    let mut update = ptr::null();
    match unsafe { loom_root_update(context, root, now, now, &mut update) } {
        LOOM_OK => Some(unsafe { (*update).frame }),
        LOOM_FAILED => None,
        other => panic!("{other}"),
    }
}

unsafe fn states(frame: *const LoomFrame) -> BTreeMap<LoomPort, (LoomPortState, usize)> {
    let frame = unsafe { &*frame };
    let ports = unsafe { list(frame.ports, frame.port_count) };
    ports.iter().map(|p| (p.port, (p.state, p.place_count))).collect()
}

struct Stage {
    app: Box<App>,
    context: *mut LoomContext,
    holds: *mut LoomPage,
    counts: *mut LoomPage,
    settings: LoomRootSettings,
    root: LoomRoot,
    other: LoomRoot,
}

impl Stage {
    unsafe fn new() -> Stage {
        unsafe {
            let app = Box::<App>::default();
            let (holds, counts) = (compiled(HOLDS, "holds"), compiled(COUNTS, "counts"));
            app.page.set(counts);
            let given = LoomApp {
                context: ptr::from_ref(&*app).cast_mut().cast(),
                measure: Some(measure),
                port_at: Some(port_at),
                fault: Some(fault),
                wake: Some(wake),
                ..mem::zeroed()
            };
            let black = LoomNamedColor { name: text("text"), color: 1, gradient: ptr::null(), material: text("") };
            let environment = LoomEnvironment { colors: &black, color_count: 1, ..mem::zeroed() };
            let settings = LoomRootSettings { scale: 1.0, ..mem::zeroed() };
            let (mut context, mut root, mut other) = (ptr::null_mut(), 0, 0);
            assert_eq!(loom_context_create(LOOM_INTERFACE, &given, &mut context), LOOM_OK);
            app.context.set(context);
            assert_eq!(loom_context_environment(context, &environment), LOOM_OK);
            assert_eq!(loom_root_create(context, &settings, &mut root), LOOM_OK);
            assert_eq!(loom_root_create(context, &settings, &mut other), LOOM_OK);
            app.root.set(root);
            Stage { app, context, holds, counts, settings, root, other }
        }
    }

    unsafe fn open(&self, root: LoomRoot, page: *mut LoomPage, tag: u64) -> LoomPort {
        let mut port = 0;
        unsafe {
            loom_port_create(self.context, root, page, tag, &mut port);
            loom_port_resize(self.context, port, 100.0, 100.0);
        }
        port
    }

    unsafe fn end(self) {
        unsafe {
            assert!(self.app.told.borrow().is_empty());
            assert_eq!(loom_context_free(self.context), LOOM_OK);
            loom_page_free(self.holds);
            loom_page_free(self.counts);
        }
    }
}

type Ids = (Vec<LoomId>, Vec<(LoomId, u32)>);

unsafe fn list<'a, T>(from: *const T, count: usize) -> &'a [T] {
    if count == 0 { &[] } else { unsafe { core::slice::from_raw_parts(from, count) } }
}

unsafe fn changed<'a>(update: *const LoomUpdate, port: LoomPort) -> &'a LoomPortUpdate {
    let ports = unsafe { list((*update).ports, (*update).port_count) };
    ports.iter().find(|p| p.port == port).unwrap()
}

unsafe fn outermost(frame: *const LoomFrame, port: LoomPort) -> Vec<LoomId> {
    unsafe {
        let port = list((*frame).ports, (*frame).port_count).iter().find(|p| p.port == port).unwrap();
        let outermost = list(port.places, port.place_count).iter().filter(|p| p.parent == LOOM_NO_INDEX);
        outermost.map(|p| (*p.item).id).collect()
    }
}

unsafe fn shown(update: *const LoomUpdate, port: LoomPort) -> Ids {
    unsafe {
        let changed = changed(update, port);
        let spoken = list(changed.spoken, changed.spoken_count).iter().map(|s| (s.item, s.part));
        (outermost((*update).frame, port), spoken.collect())
    }
}

unsafe fn gone(update: *const LoomUpdate, port: LoomPort) -> Ids {
    unsafe {
        let changed = changed(update, port);
        let spoken = list(changed.spoken_removed, changed.spoken_removed_count).iter().map(|s| (s.item, s.part));
        (list(changed.removed, changed.removed_count).to_vec(), spoken.collect())
    }
}

unsafe fn run(passes: u32) -> Option<(&'static str, LoomFaultStops, u64)> {
    unsafe {
        let stage = Stage::new();
        let Stage { ref app, context, holds, counts, settings, root, other } = stage;
        trips::after(passes);
        app.sibling.set(stage.open(root, counts, SIBLING));
        app.freed.set(stage.open(root, counts, FREED));
        app.holds.set(stage.open(root, holds, HOLDER));
        let far = stage.open(other, counts, FAR);
        let mut held = Vec::new();
        for now in 1..4 {
            loom_port_send(context, app.holds.get(), f64::from(now), text("grow"), ptr::null(), 0);
            for root in [root, other] {
                held.extend(updated(context, root, f64::from(now)));
            }
            loom_event_free(context, loom_context_next_event(context));
        }
        let swap = LoomPageSwap { from: counts, to: holds };
        loom_root_reload(context, root, &swap, 1);
        held.drain(..).for_each(|frame| loom_frame_free(frame));
        held.extend(updated(context, root, 4.0));
        loom_port_free(context, app.inner.get());
        let place = trips::end();

        let mut told = app.told.take();
        let ports = [app.sibling.get(), app.holds.get(), app.inner.get(), far];
        app.woken.take();
        for port in ports {
            loom_port_send(context, port, 5.0, text("grow"), ptr::null(), 0);
        }
        let after = [root, other].map(|root| updated(context, root, 5.0));
        let result = told.pop().map(|t| {
            assert!(told.is_empty(), "{place}");
            assert_eq!(t.details, format!("on purpose, {place}"));
            let (file, line) = t.engine;
            assert!(
                file.contains("src") && file.ends_with(".rs") && !file.ends_with("panics.rs") && line > 0,
                "{file}"
            );
            for (k, stopped) in [root, other].into_iter().enumerate() {
                let is_stopped = t.stops == LOOM_STOPS_ROOT && t.root == stopped;
                assert_eq!(after[k].is_none(), is_stopped, "{place}");
            }
            for (&port, (state, count)) in
                after.iter().flatten().flat_map(|&f| states(f)).collect::<BTreeMap<_, _>>().iter()
            {
                let is_stopped = t.stops == LOOM_STOPS_PORT && t.port == port;
                assert_eq!((*state == LOOM_PORT_FAILED, *count == 0), (is_stopped, is_stopped), "{place}");
            }
            if t.stops == LOOM_STOPS_ROOT {
                assert_eq!((t.port, t.tag, t.page.as_str()), (0, 0, ""));
                let mut port = 0;
                assert_eq!(loom_port_create(context, t.root, counts, 0, &mut port), LOOM_FAILED);
                assert_eq!(loom_root_settings(context, t.root, &settings), LOOM_FAILED);
                assert_eq!(loom_root_free(context, t.root), LOOM_OK);
                assert_eq!(loom_root_free(context, t.root), LOOM_GONE);
            } else {
                assert!(t.tag > 0 && ["holds", "counts"].contains(&t.page.as_str()), "{place}");
                let status = loom_port_resize(context, t.port, 1.0, 1.0);
                assert!([LOOM_FAILED, LOOM_GONE].contains(&status), "{place}: {status}");
                loom_port_free(context, t.port);
                assert_eq!(loom_port_resize(context, t.port, 1.0, 1.0), LOOM_GONE);
            }
            (place, t.stops, t.tag)
        });
        assert_eq!(result.is_none(), place.is_empty(), "{place}");
        let mut new = 0;
        assert_eq!(loom_root_create(context, &settings, &mut new), LOOM_OK);
        let port = stage.open(new, counts, 5);
        let frame = updated(context, new, 6.0).unwrap();
        assert_eq!(states(frame)[&port], (LOOM_PORT_READY, 2));
        loom_frame_free(frame);
        held.extend(after.into_iter().flatten());
        held.into_iter().for_each(|frame| loom_frame_free(frame));
        stage.end();
        result
    }
}

#[test]
fn a_panic_at_any_place_stops_one_port_or_one_root() {
    let mut stopped: BTreeMap<_, BTreeSet<u64>> = BTreeMap::new();
    for passes in 0.. {
        let Some((place, stops, tag)) = (unsafe { run(passes) }) else { break };
        stopped.entry((stops, place)).or_default().insert(tag);
    }
    let at = |stops, place, tags: &[u64]| ((stops, place), tags.iter().copied().collect());
    let every = [SIBLING, FREED, HOLDER, FAR, INNER];
    let expected = [
        at(LOOM_STOPS_PORT, "a new port", &every),
        at(LOOM_STOPS_PORT, "a measure", &[SIBLING, HOLDER, INNER]),
        at(LOOM_STOPS_PORT, "after the layout", &every),
        at(LOOM_STOPS_PORT, "after the items", &every),
        at(LOOM_STOPS_PORT, "a changed item", &every),
        at(LOOM_STOPS_PORT, "a place", &every),
        at(LOOM_STOPS_PORT, "a new picture", &every),
        at(LOOM_STOPS_PORT, "the end of a port's work", &every),
        at(LOOM_STOPS_PORT, "a reload", &[SIBLING, INNER]),
        at(LOOM_STOPS_PORT, "a freed port", &[FREED, INNER]),
        at(LOOM_STOPS_ROOT, "the end of a port's update", &[0]),
        at(LOOM_STOPS_ROOT, "a new frame", &[0]),
        at(LOOM_STOPS_ROOT, "an old frame", &[0]),
        at(LOOM_STOPS_ROOT, "an event", &[0]),
        at(LOOM_STOPS_ROOT, "the end of a call", &[0]),
    ];
    assert_eq!(stopped, BTreeMap::from(expected));
}

unsafe fn stopped_in_an_update(reloads: bool, holds: bool) -> BTreeSet<&'static str> {
    let mut places = BTreeSet::new();
    for passes in 0.. {
        unsafe {
            let stage = Stage::new();
            let ports = [SIBLING, FAR].map(|tag| stage.open(stage.root, stage.counts, tag));
            let settings = LoomRootSettings { screen_reader: true, ..stage.settings };
            assert_eq!(loom_root_settings(stage.context, stage.root, &settings), LOOM_OK);
            let mut update = ptr::null();
            assert_eq!(loom_root_update(stage.context, stage.root, 1.0, 1.0, &mut update), LOOM_OK);
            let shown = ports.map(|port| shown(update, port));
            assert!(shown.iter().all(|(items, spoken)| !items.is_empty() && !spoken.is_empty()));
            let first = (*update).frame;
            let before = states(first);
            if !holds {
                loom_frame_free(first);
            }
            if reloads {
                let swap = LoomPageSwap { from: stage.counts, to: stage.holds };
                assert_eq!(loom_root_reload(stage.context, stage.root, &swap, 1), LOOM_OK);
            } else {
                for port in ports {
                    assert_eq!(loom_port_send(stage.context, port, 2.0, text("grow"), ptr::null(), 0), LOOM_OK);
                    loom_event_free(stage.context, loom_context_next_event(stage.context));
                }
            }
            trips::after(passes);
            let status = loom_root_update(stage.context, stage.root, 2.0, 2.0, &mut update);
            let place = trips::end();
            let told = stage.app.told.borrow_mut().pop();
            if let Some(t) = told.as_ref().filter(|t| t.stops == LOOM_STOPS_PORT) {
                assert_eq!(status, LOOM_OK, "{place}");
                let states = states((*update).frame);
                for (port, shown) in ports.into_iter().zip(shown.clone()) {
                    let (state, count) = states[&port];
                    assert_eq!((state == LOOM_PORT_FAILED, count == 0), (port == t.port, port == t.port), "{place}");
                    let is_gone = reloads || port == t.port;
                    assert_eq!(gone(update, port), if is_gone { shown } else { Ids::default() }, "{place}");
                }
                places.insert(place);
            }
            if status == LOOM_OK {
                loom_frame_free((*update).frame);
            }
            if holds {
                assert_eq!(states(first), before, "{place}");
                for (port, (ids, _)) in ports.into_iter().zip(shown) {
                    assert_eq!(outermost(first, port), ids, "{place}");
                }
                loom_frame_free(first);
            }
            stage.end();
            if told.is_none() {
                break;
            }
        }
    }
    places
}

#[test]
fn a_panic_in_the_middle_of_an_update_shows_in_that_update() {
    let always = ["a changed item", "a new picture", "after the items", "after the layout", "the end of a port's work"];
    for holds in [true, false] {
        assert_eq!(unsafe { stopped_in_an_update(false, holds) }, BTreeSet::from(always));
        let expected = always.into_iter().chain(["a measure", "a place"]).collect();
        assert_eq!(unsafe { stopped_in_an_update(true, holds) }, expected);
    }
}

#[test]
fn a_panic_while_an_item_goes_to_another_port_stops_one_port_or_the_root() {
    let source = |on| {
        format!(
            r#"// converted
component Page {{
    state on = {on}
    public func turn() {{ on = !on }}

    VStack {{
        Text("a")
        if on {{ Rectangle().frame(width: 9, height: 9).matchedGeometry("m").animation(.linear(1), for: .all) }}
    }}
}}
"#
        )
    };
    let mut places = BTreeSet::new();
    for passes in 0.. {
        unsafe {
            let stage = Stage::new();
            let pages = [compiled(&source(true), "goes"), compiled(&source(false), "comes")];
            let ports = pages.map(|page| stage.open(stage.root, page, 1));
            loom_frame_free(updated(stage.context, stage.root, 1.0).unwrap());
            for port in ports {
                assert_eq!(loom_port_send(stage.context, port, 2.0, text("turn"), ptr::null(), 0), LOOM_OK);
            }
            trips::after(passes);
            let frame = updated(stage.context, stage.root, 2.0);
            let place = trips::end();
            let told = stage.app.told.borrow_mut().pop();
            match (&told, frame) {
                (Some(t), Some(frame)) => {
                    let states = states(frame);
                    let failed = ports.map(|port| states[&port].0 == LOOM_PORT_FAILED);
                    assert_eq!(failed, ports.map(|port| port == t.port), "{place}");
                }
                (told, frame) => assert_eq!(told.is_some(), frame.is_none(), "{place}"),
            }
            frame.into_iter().for_each(|frame| loom_frame_free(frame));
            places.insert(place);
            pages.into_iter().for_each(|page| loom_page_free(page));
            stage.end();
            if told.is_none() {
                break;
            }
        }
    }
    assert!(places.contains("the end of a port's crossing"));
}
