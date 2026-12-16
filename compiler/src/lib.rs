//! Turns Loom source into a compiled page.

mod codegen;
pub mod dump;
mod error;
pub mod features;
mod lexer;
pub mod libraries;
mod parser;
pub mod syntax;
mod text;

pub use codegen::{Compiled, ModuleSource, Prelude, Resolver};
pub use error::{CompileError, excerpt};
pub use lexer::{Lexer, Token, TokenKind};
pub use parser::{Parser, parse};

pub struct Options<'a> {
    pub prelude: Option<&'a Prelude>,
    pub libraries: &'a libraries::Libraries,
    pub resolver: Option<Resolver<'a>>,
    pub source_id: Option<&'a str>,
    pub lints: bool,
    /// Pixel lengths, `12px`, for apps whose pages calculate in whole pixels as their widgets do.
    pub pixels: bool,
}

pub fn compile(source: &str, options: &Options) -> Result<Compiled, CompileError> {
    codegen::compile(
        source,
        options.prelude,
        options.libraries,
        options.resolver,
        options.source_id,
        options.lints,
        options.pixels,
    )
}
