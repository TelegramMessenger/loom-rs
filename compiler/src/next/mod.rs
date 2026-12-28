pub mod check;
pub mod checked;
pub mod contract;
pub mod files;
pub mod keys;
pub mod lexer;
pub mod mistake;
pub mod output;
pub mod parser;
pub mod place;
pub mod print;
pub mod refused;
pub mod show;
pub mod syntax;
pub mod table;
pub mod types;

use crate::{CompileError, Compiled, ModuleSource, Resolver};
use checked::Page;
use contract::Contract;
use files::Files;
use mistake::Mistake;

#[derive(Clone, Copy, Default)]
pub struct Options<'a> {
    pub component: Option<&'a str>,
    pub shared: Option<&'a ModuleSource>,
    pub resolver: Option<Resolver<'a>>,
    pub id: Option<&'a str>,
    pub root: Option<&'a str>,
    pub lints: bool,
}

impl<'a> Options<'a> {
    pub fn of(old: &crate::Options<'a>, component: Option<&'a str>) -> Result<Options<'a>, CompileError> {
        let shared = old.prelude.map(|prelude| {
            let problem = || CompileError::new("This page is converted, and the app's shared file isn't", 1, 1);
            prelude.converted.as_ref().ok_or_else(problem)
        });
        Ok(Options {
            component,
            shared: shared.transpose()?,
            resolver: old.resolver,
            id: old.source_id,
            root: None,
            lints: old.lints,
        })
    }
}

pub const CONVERTED: &str = "// converted";

pub fn is_converted(source: &str) -> bool {
    source.trim_start_matches('\u{feff}').lines().next() == Some(CONVERTED)
}

pub fn contract(source: &str, options: &Options) -> Result<Contract, CompileError> {
    let (_, (_, contract), _) = checked(source, options, check::check_with_contract).map_err(first)?;
    Ok(contract)
}

pub fn compile(source: &str, options: &Options) -> Result<Compiled, CompileError> {
    compile_or_tell_all(source, options).map_err(first)
}

fn first(mut errors: Vec<CompileError>) -> CompileError {
    errors.swap_remove(0)
}

pub fn compile_or_tell_all(source: &str, options: &Options) -> Result<Compiled, Vec<CompileError>> {
    let (files, page, mistakes) = checked(source, options, check::check)?;
    compiled(&page, &files, mistakes, options)
}

pub fn compile_with_contract(source: &str, options: &Options) -> Result<(Compiled, Contract), Vec<CompileError>> {
    let (files, (page, contract), mistakes) = checked(source, options, check::check_with_contract)?;
    Ok((compiled(&page, &files, mistakes, options)?, contract))
}

fn compiled(
    page: &Page,
    files: &Files,
    mut mistakes: Vec<Mistake>,
    options: &Options,
) -> Result<Compiled, Vec<CompileError>> {
    let document = output::document(page, files, &mut mistakes);
    let document = without_errors(document, files, &mistakes)?;
    let warnings = mistakes.iter().filter(|_| options.lints).map(|mistake| files.error(mistake)).collect();
    Ok(Compiled { document, warnings })
}

type Check<T> = fn(&Files, Option<&str>, &mut Vec<Mistake>) -> Option<T>;

fn checked<T>(source: &str, options: &Options, check: Check<T>) -> Result<(Files, T, Vec<Mistake>), Vec<CompileError>> {
    let mut mistakes = Vec::new();
    let files = Files::load(source, options, &mut mistakes);
    without_errors(Some(()), &files, &mistakes)?;
    let checked = check(&files, options.component, &mut mistakes);
    let checked = without_errors(checked, &files, &mistakes)?;
    Ok((files, checked, mistakes))
}

fn without_errors<T>(made: Option<T>, files: &Files, mistakes: &[Mistake]) -> Result<T, Vec<CompileError>> {
    let errors = mistakes.iter().filter(|mistake| mistake.is_error());
    let errors: Vec<_> = errors.take(parser::MOST_MISTAKES).map(|one| files.error(one)).collect();
    if !errors.is_empty() {
        return Err(errors);
    }
    made.ok_or_else(|| vec![CompileError::new("The page can't be compiled", 0, 0)])
}
