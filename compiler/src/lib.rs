//! Turns Loom source into a compiled page.

mod codegen;
pub mod contract;
pub mod dump;
mod error;
pub mod features;
mod lexer;
pub mod libraries;
pub mod next;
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
    if next::is_converted(source) {
        return Err(CompileError::new("The contract of a converted file has another form", 1, 1));
    }
    only_old_prelude(options)?;
    let resolver = options.resolver.map(only_old);
    codegen::contract(
        source,
        options.prelude,
        options.libraries,
        resolver.as_ref().map(|resolver| resolver as Resolver),
        options.source_id,
        options.pixels,
    )
}

pub fn compile(source: &str, options: &Options) -> Result<Compiled, CompileError> {
    if next::is_converted(source) {
        return next::compile(source, &next::Options::of(options, None)?);
    }
    only_old_prelude(options)?;
    let resolver = options.resolver.map(only_old);
    codegen::compile(
        source,
        options.prelude,
        options.libraries,
        resolver.as_ref().map(|resolver| resolver as Resolver),
        options.source_id,
        options.lints,
        options.pixels,
    )
}

fn only_old_prelude(options: &Options) -> Result<(), CompileError> {
    if options.prelude.is_some_and(|prelude| prelude.converted.is_some()) {
        return Err(CompileError::new("The app's shared file is converted, and this page isn't", 1, 1));
    }
    Ok(())
}

fn only_old(resolver: Resolver) -> impl Fn(&str, Option<&str>) -> Result<ModuleSource, String> {
    move |path, importer| {
        let source = resolver(path, importer)?;
        if next::is_converted(&source.text) {
            return Err(format!("`{}` is converted, and this file isn't", source.id));
        }
        Ok(source)
    }
}
