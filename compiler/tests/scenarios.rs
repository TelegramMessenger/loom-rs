use std::fs;
use std::path::{Path, PathBuf};

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn libraries() -> Libraries {
    let mut libraries = Libraries::standard();
    for folder in ["tests/compiler/libraries", "tests/runtime/libraries"] {
        let mut manifests: Vec<PathBuf> = fs::read_dir(root().join(folder))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        manifests.sort();
        for path in manifests {
            libraries.declare(Library::from_json(&fs::read_to_string(&path).unwrap()).unwrap());
        }
    }
    libraries
}

fn scenarios(folder: &str) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(root().join(folder))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "scenario"))
        .collect();
    paths.sort();
    paths
}

fn header<'a>(script: &'a str, key: &str) -> Option<&'a str> {
    script.lines().find_map(|line| line.trim().strip_prefix(key)?.strip_prefix(' ').map(str::trim))
}

#[test]
fn every_scenario_page_compiles() {
    let libraries = libraries();
    let mut failures = Vec::new();
    let mut count = 0;
    for folder in ["tests/runtime", "tests/benchmarks"] {
        for path in scenarios(folder) {
            let script = fs::read_to_string(&path).unwrap();
            let page = header(&script, "page").expect("a scenario names its page");
            let prelude = header(&script, "prelude")
                .map(|p| Prelude::parse(&fs::read_to_string(root().join(p)).unwrap()).unwrap());
            let source = fs::read_to_string(root().join(page)).unwrap();
            let options = Options {
                prelude: prelude.as_ref(),
                libraries: &libraries,
                resolver: None,
                source_id: None,
                lints: false,
            };
            if let Err(error) = compile(&source, &options) {
                failures.push(format!("{}: {error}", path.display()));
            }
            count += 1;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(count >= 20, "only {count} scenarios");
}
