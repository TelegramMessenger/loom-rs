#![cfg(windows)]

pub use loom_engine;

#[global_allocator]
static ALLOCATOR: loom_engine::Allocator = loom_engine::Allocator;

static CHOICES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/Choices.loomp"));

#[unsafe(no_mangle)]
pub extern "C" fn loom_presenter_choices(size: &mut usize) -> *const u8 {
    *size = CHOICES.len();
    CHOICES.as_ptr()
}
