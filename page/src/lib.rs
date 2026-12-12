//! What a compiled page is made of: values, and the page itself.

pub mod limits;
mod number;
mod record;
mod value;

pub use number::{double_text, parse_double, parse_int};
pub use record::{Record, Shape};
pub use value::Value;
