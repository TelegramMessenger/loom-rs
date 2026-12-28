use loom_compiler::next::is_converted;
use std::path::{Path, PathBuf};

const FOLDERS: [&str; 5] = ["tests", "manual/examples", "compiler/modules", "windows/harness", "windows/presenter"];

pub fn top() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

pub fn old() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for folder in FOLDERS {
        collect(&top().join(folder), &mut found);
    }
    found.sort();
    let pages = found.into_iter().filter_map(|path| {
        let name = path.strip_prefix(top()).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&path).ok()?;
        (!name.starts_with("tests/language/") && !is_converted(&text)).then_some((name, text))
    });
    pages.collect()
}

fn collect(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy();
        if path.is_dir() && !["bin", "obj", "target", "node_modules"].contains(&&*name) {
            collect(&path, found);
        } else if path.extension().is_some_and(|kind| kind == "loom") {
            found.push(path);
        }
    }
}
