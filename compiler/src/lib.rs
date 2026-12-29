//! Turns Loom source into a compiled page.

pub mod dump;
mod error;
pub mod next;

use loom_page::Document;

pub use error::{CompileError, excerpt};

pub struct Compiled {
    pub document: Document,
    pub warnings: Vec<CompileError>,
}

#[derive(Clone, Debug)]
pub struct ModuleSource {
    pub id: String,
    pub text: String,
}

pub type Resolver<'r> = &'r dyn Fn(&str, Option<&str>) -> Result<ModuleSource, String>;
