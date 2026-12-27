use std::cell::{Cell, RefCell};
use std::mem;
use std::panic::{self, AssertUnwindSafe, PanicHookInfo};
use std::sync::Once;
use std::thread;

use crate::ffi::*;

const FAILED: &str = "the engine failed";
const BEFORE_DETAILS: &str = "the engine failed: ";

thread_local! {
    static IS_INSIDE: Cell<bool> = const { Cell::new(false) };
    static BEGAN: RefCell<Option<Place>> = const { RefCell::new(None) };
}

struct Place {
    file: Box<str>,
    line: u32,
}

pub struct Panic {
    pub error: String,
    began: Option<Place>,
}

pub fn attempt<T>(body: impl FnOnce() -> T) -> Result<T, Panic> {
    panic::catch_unwind(AssertUnwindSafe(body)).map_err(|payload| {
        let text = payload.downcast_ref::<&str>().copied();
        let said = text.or_else(|| payload.downcast_ref::<String>().map(String::as_str));
        let error = format!("{BEFORE_DETAILS}{}", said.unwrap_or("a panic"));
        mem::forget(payload);
        Panic { error, began: BEGAN.take() }
    })
}

pub fn inside<T>(body: impl FnOnce() -> T) -> T {
    let was_inside = IS_INSIDE.replace(true);
    let result = body();
    IS_INSIDE.set(was_inside);
    result
}

pub fn watch() {
    static WATCH: Once = Once::new();
    if !thread::panicking() {
        WATCH.call_once(|| {
            let before = panic::take_hook();
            panic::set_hook(Box::new(move |info| {
                note(info);
                before(info);
            }));
        });
    }
}

fn note(info: &PanicHookInfo) {
    if IS_INSIDE.try_with(Cell::get).unwrap_or(false)
        && let Some(at) = info.location()
    {
        let place = Place { file: at.file().into(), line: at.line() };
        _ = BEGAN.try_with(|began| began.replace(Some(place)));
    }
}

pub fn words(text: &str) -> LoomString {
    LoomString { data: text.as_ptr().cast(), size: text.len() }
}

pub const NOTHING: LoomString = LoomString { data: "".as_ptr().cast(), size: 0 };
pub const NOWHERE: LoomSource = LoomSource { file: NOTHING, line: 0 };

impl Panic {
    pub fn tell(&self, app: &LoomApp, about: LoomCaller, page: &str) {
        let Some(tell) = app.fault else { return };
        let engine = self.began.as_ref().map_or(NOWHERE, |at| LoomSource { file: words(&at.file), line: at.line });
        let told = LoomFault {
            kind: LOOM_FAULT_ENGINE,
            stops: if about.port == 0 { LOOM_STOPS_ROOT } else { LOOM_STOPS_PORT },
            root: about.root,
            port: about.port,
            tag: about.tag,
            page: words(page),
            component: NOTHING,
            at: NOWHERE,
            used: NOWHERE,
            engine,
            message: words(FAILED),
            details: words(&self.error[BEFORE_DETAILS.len()..]),
        };
        unsafe { tell(app.context, &told) };
    }
}

#[cfg(all(test, feature = "compiler"))]
pub mod trips {
    use std::cell::Cell;

    thread_local! {
        static LEFT: Cell<Option<u32>> = const { Cell::new(None) };
        static PLACE: Cell<&'static str> = const { Cell::new("") };
    }

    pub fn after(passes: u32) {
        LEFT.set(Some(passes));
        PLACE.set("");
    }

    pub fn end() -> &'static str {
        LEFT.set(None);
        PLACE.get()
    }

    #[track_caller]
    pub fn pass(place: &'static str) {
        let left = LEFT.get();
        LEFT.set(left.and_then(|n| n.checked_sub(1)));
        if left == Some(0) {
            PLACE.set(place);
            panic!("on purpose, {place}");
        }
    }
}

macro_rules! trip {
    ($place:literal) => {
        #[cfg(all(test, feature = "compiler"))]
        $crate::panics::trips::pass($place);
    };
}
pub(crate) use trip;

#[cfg(test)]
mod tests {
    use super::*;

    fn place(panic: Panic) -> Option<(String, u32)> {
        panic.began.map(|at| (at.file.into(), at.line))
    }

    #[test]
    fn a_place_is_noted_only_inside_a_call_of_the_engine() {
        watch();
        watch();
        let fails = || -> (Panic, u32) {
            let line = line!() + 1;
            let Err(panic) = attempt(|| panic!("a {}", "reason"));
            (panic, line)
        };
        let (outside, _) = fails();
        assert_eq!(outside.error, "the engine failed: a reason");
        assert_eq!(place(outside), None);
        let (panic, line) = inside(|| {
            let Err(elsewhere) = thread::spawn(|| attempt(|| panic!("of other code"))).join().unwrap();
            assert_eq!(place(elsewhere), None);
            fails()
        });
        assert_eq!(place(panic), Some((file!().into(), line)));
        assert_eq!(place(fails().0), None);
    }
}
