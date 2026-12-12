//! Turns Loom source into a compiled page.

mod error;
mod lexer;
mod parser;
pub mod syntax;
mod text;

pub use error::{CompileError, excerpt};
pub use lexer::{Lexer, Token, TokenKind};
pub use parser::{Parser, parse};
