//! Turns Loom source into a compiled page.

mod codegen;
pub mod contract;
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
pub use parser::{Parser, parse, syntax_errors};
pub use text::utf16_column;

pub struct Options<'a> {
    pub prelude: Option<&'a Prelude>,
    pub libraries: &'a libraries::Libraries,
    pub resolver: Option<Resolver<'a>>,
    pub source_id: Option<&'a str>,
    pub lints: bool,
    pub pixels: bool,
}

pub fn contract(source: &str, options: &Options) -> Result<contract::Contract, CompileError> {
    codegen::contract(source, options.prelude, options.libraries, options.resolver, options.source_id, options.pixels)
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
