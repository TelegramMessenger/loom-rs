//! What a compiled page is made of: values, and the page itself.

pub mod limits;
mod number;
mod ops;
mod record;
mod value;

pub use number::{double_text, parse_double, parse_int};
pub use ops::{BinaryOp, Builtin, EachOp, TimerKind, UnaryOp};
pub use record::{Record, Shape};
pub use value::Value;
