use std::panic;
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};

use loom_engine::ffi::*;
use loom_engine::{loom_context_create, loom_context_free};

#[test]
fn a_hook_that_was_there_before_a_context_goes_on_being_called_once_for_each_panic() {
    static CALLED: AtomicU32 = AtomicU32::new(0);
    panic::set_hook(Box::new(|_| _ = CALLED.fetch_add(1, Ordering::Relaxed)));
    let app = unsafe { core::mem::zeroed() };
    let contexts = [(); 2].map(|()| {
        let mut context = ptr::null_mut();
        assert_eq!(unsafe { loom_context_create(LOOM_INTERFACE, &app, &mut context) }, LOOM_OK);
        context
    });
    for panics in 1..3 {
        assert!(panic::catch_unwind(|| panic!("of other code")).is_err());
        assert_eq!(CALLED.load(Ordering::Relaxed), panics);
        assert_eq!(unsafe { loom_context_free(contexts[panics as usize - 1]) }, LOOM_OK);
    }
    drop(panic::take_hook());
}
