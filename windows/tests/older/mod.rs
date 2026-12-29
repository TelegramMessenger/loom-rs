#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use loom_windows::Session;

pub fn pages(folder: &str) -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/compiler/older").join(folder);
    let files = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let mut pages: Vec<PathBuf> = files.filter(|path| path.extension().is_some_and(|e| e == "page")).collect();
    pages.sort();
    pages
}

pub fn open(folder: &str, source: &str, size: [f64; 2], scale: f64) -> Result<Session, String> {
    let is_it = |page: &PathBuf| fs::read_to_string(page.with_extension("loom")).unwrap() == source;
    let page =
        pages(folder).into_iter().find(is_it).ok_or_else(|| format!("no compiled page has this text:\n{source}"))?;
    Session::load(&fs::read(page).unwrap(), size[0], size[1], scale)
}
