//! What a compiled page is made of: values, and the page itself.

mod builtins;
mod document;
mod expr;
pub mod limits;
mod number;
mod ops;
mod record;
pub mod text;
mod value;
pub mod vm;

pub use document::{
    Action, ActionOp, AwaitBranch, AwaitSite, Document, Handler, Node, NodeKind, Prop, PropKey, PropValue, Source,
    StateSlot, TimerTarget,
};
pub use expr::{CALL_DEPTH_LIMIT, Expr, Instr, SlotField};
pub use number::{double_text, parse_double, parse_int};
pub use ops::{BinaryOp, Builtin, EachOp, TimerKind, UnaryOp};
pub use record::{Record, Shape};
pub use value::Value;
