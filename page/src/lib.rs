//! What a compiled page is made of: values, and the page itself.

mod awaits;
mod builtins;
mod color;
pub mod curve;
pub mod date;
pub mod declared;
mod document;
pub mod drawing;
mod expr;
pub mod faults;
pub mod file;
mod handlers;
mod hash;
mod headings;
mod heights;
pub mod host;
pub mod items;
pub mod json;
pub mod keyframes;
pub mod keys;
pub mod layout;
mod library;
pub mod limits;
pub mod look;
pub mod machine;
pub mod motion;
mod number;
pub mod numbers;
mod ops;
pub mod path;
pub mod pointer;
mod record;
pub mod regex;
mod standard;
pub mod text;
mod time;
pub mod transition;
mod unicode;
mod value;
pub mod view;
pub mod vm;

pub use color::ColorRef;
pub use document::{
    Action, ActionOp, AwaitBranch, AwaitSite, Change, Component, ComponentValue, Document, Extra, FaultCode,
    FaultPlace, FirstOf, FirstValue, Handler, Node, NodeKind, Overlap, Prop, PropKey, PropValue, Source, StateSlot,
    TimerTarget,
};
pub use expr::{CALL_DEPTH_LIMIT, Expr, Instr};
pub use number::{double_text, parse_double, parse_int};
pub use ops::{BinaryOp, Builtin, EachOp, TimerKind, UnaryOp};
pub use record::{Record, Shape};
pub use value::{LongList, Value};
