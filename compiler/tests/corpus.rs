use std::fs;
use std::path::Path;

fn pages(folder: &str) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/compiler/pages").join(folder);
    let mut pages: Vec<(String, String)> = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "loom"))
        .map(|path| (path.file_name().unwrap().to_string_lossy().into_owned(), fs::read_to_string(&path).unwrap()))
        .collect();
    pages.sort();
    pages
}

fn parse_all(folder: &str) {
    let failures: Vec<String> = pages(folder)
        .into_iter()
        .filter_map(|(name, source)| loom_compiler::parse(&source).err().map(|e| format!("{name}:{e}")))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn swift_pages_parse() {
    parse_all("swift");
}

#[test]
fn prototype_pages_parse() {
    parse_all("prototype");
}
