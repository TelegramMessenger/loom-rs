use std::fs;
use std::path::{Path, PathBuf};

use loom_page::file;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests")
}

fn files(kind: &str) -> Vec<PathBuf> {
    let folders = fs::read_dir(root().join("compiler/older")).unwrap().map(|entry| entry.unwrap().path());
    let files = folders.filter(|path| path.is_dir()).flat_map(|folder| fs::read_dir(folder).unwrap());
    files.map(|entry| entry.unwrap().path()).filter(|path| path.extension().is_some_and(|x| x == kind)).collect()
}

#[test]
fn every_older_page_has_its_text_beside_it() {
    let (pages, texts) = (files("page"), files("loom"));
    assert_eq!((pages.len(), texts.len()), (258, 258));
    assert!(pages.iter().all(|page| page.with_extension("loom").exists()));
}

#[test]
fn an_older_page_is_written_back_byte_for_byte() {
    for page in files("page") {
        let bytes = fs::read(&page).unwrap();
        assert!(file::write(&file::read(&bytes).unwrap()) == bytes, "{}", page.display());
    }
}
