#![cfg(windows)]

pub use loom_engine;

#[global_allocator]
static ALLOCATOR: loom_engine::Allocator = loom_engine::Allocator;
