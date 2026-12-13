//! Stands in for each app's combined Rust library, which is how the engine reaches an app.

pub use loom_engine;

#[global_allocator]
static ALLOCATOR: loom_engine::Allocator = loom_engine::Allocator;
