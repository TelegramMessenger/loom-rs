use std::fs;
use std::path::{Path, PathBuf};

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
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
    assert_eq!((pages.len(), texts.len()), (252, 252));
    assert!(pages.iter().all(|page| page.with_extension("loom").exists()));
}

#[test]
fn an_older_page_is_written_back_byte_for_byte() {
    for page in files("page") {
        let bytes = fs::read(&page).unwrap();
        assert!(file::write(&file::read(&bytes).unwrap()) == bytes, "{}", page.display());
    }
}

#[test]
fn an_older_page_is_what_its_text_compiles_to() {
    let mut libraries = Libraries::standard();
    for path in ["runtime/libraries/api.json", "compiler/older/app.json", "compiler/older/look.json"] {
        libraries.declare(Library::from_json(&fs::read_to_string(root().join(path)).unwrap()).unwrap());
    }
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let compiled = move |path: &Path| {
        let made = compile(&fs::read_to_string(path).unwrap(), &options);
        file::write(&made.unwrap_or_else(|e| panic!("{}: {e}", path.display())).document)
    };
    for path in files("loom") {
        assert!(compiled(&path) == fs::read(path.with_extension("page")).unwrap(), "{}", path.display());
    }
}
