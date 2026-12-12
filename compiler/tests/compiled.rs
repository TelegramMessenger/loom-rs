use std::fs;
use std::path::{Path, PathBuf};

use loom_compiler::dump::{dump, fnv};
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile};

const REFUSED: [(&str, &str); 6] = [
    ("bubble-letters", "error 9:1 `Physics` is left out of this engine: Physics."),
    ("demos-games-mossling", "error 186:9 `Voxels` is left out of this engine: Games."),
    ("demos-games-pebblemill", "error 49:57 `body3d` is left out of this engine: Physics and games."),
    ("message-finder", "error 314:9 `Physics` is left out of this engine: Physics."),
    ("recipes-chat.recipe", "error 120:54 `aboveNatives` is planned for later and isn't supported yet"),
    ("recipes-profile.recipe", "error 109:36 `aboveNatives` is planned for later and isn't supported yet"),
];

const UNFINISHED: [&str; 1] = ["recipes-media.recipe"];

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/compiler")
}

fn libraries() -> Libraries {
    let mut libraries = Libraries::standard();
    let mut manifests: Vec<PathBuf> = fs::read_dir(corpus().join("libraries"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    manifests.sort();
    for path in manifests {
        libraries.declare(Library::from_json(&fs::read_to_string(&path).unwrap()).unwrap());
    }
    libraries
}

fn compiled(source: &str, prelude: Option<&Prelude>, libraries: &Libraries) -> Result<String, String> {
    let options = Options { prelude, libraries, resolver: None, source_id: None, lints: true };
    match compile(source, &options) {
        Ok(c) => Ok(dump(&c.document, &c.warnings)),
        Err(e) => Err(format!("{}:{} {}", e.line, e.column, e.message)),
    }
}

fn outcome(source: &str, prelude: Option<&Prelude>, libraries: &Libraries) -> String {
    match compiled(source, prelude, libraries) {
        Ok(text) => format!("ok {}", fnv(&text)),
        Err(e) => e,
    }
}

fn page(source: &str, prelude: Option<&Prelude>, libraries: &Libraries) -> String {
    let mut out = vec![match compiled(source, prelude, libraries) {
        Ok(text) => text,
        Err(e) => format!("error {e}"),
    }];
    let lines: Vec<&str> = source.split('\n').collect();
    for n in 0..lines.len() {
        let head = lines[..n].join("\n");
        let chars: Vec<char> = lines[n].chars().collect();
        let half: String = chars[..chars.len() / 2].iter().collect();
        let cut = format!("{head}{}{half}", if n > 0 { "\n" } else { "" });
        out.push(format!("half {n}: {}", outcome(&cut, prelude, libraries)));
        let mut rest = lines.clone();
        rest.remove(n);
        out.push(format!("drop {n}: {}", outcome(&rest.join("\n"), prelude, libraries)));
    }
    out.join("\n") + "\n"
}

fn run() -> Vec<String> {
    let libraries = libraries();
    let written = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("compiled");
    fs::create_dir_all(&written).unwrap();
    let mut failures = Vec::new();
    let mut folders: Vec<PathBuf> = fs::read_dir(corpus().join("pages")).unwrap().map(|e| e.unwrap().path()).collect();
    folders.sort();
    for folder in folders {
        let prelude_path = folder.join("prelude.loom");
        let prelude =
            prelude_path.exists().then(|| Prelude::parse(&fs::read_to_string(&prelude_path).unwrap()).unwrap());
        let mut pages: Vec<PathBuf> = fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "loom"))
            .collect();
        pages.sort();
        for path in pages {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let source = fs::read_to_string(&path).unwrap();
            let actual = page(&source, prelude.as_ref(), &libraries);
            fs::write(written.join(format!("{name}.dump")), &actual).unwrap();
            if let Some((_, refusal)) = REFUSED.iter().find(|r| r.0 == name) {
                let first = actual.lines().next().unwrap_or("");
                if first != *refusal {
                    failures.push(format!("{name}: expected the refusal {refusal}, got {first}"));
                }
                continue;
            }
            let expected = fs::read_to_string(corpus().join("compiled").join(format!("{name}.dump")))
                .unwrap()
                .replace("\r\n", "\n");
            if actual == expected {
                if UNFINISHED.contains(&name.as_str()) {
                    failures.push(format!("{name}: matches Swift now; take it off UNFINISHED"));
                }
            } else if !UNFINISHED.contains(&name.as_str()) {
                let a: Vec<&str> = actual.lines().collect();
                let e: Vec<&str> = expected.lines().collect();
                let differing = a.iter().zip(&e).filter(|(x, y)| x != y).count() + a.len().abs_diff(e.len());
                let first = a.iter().zip(&e).position(|(x, y)| x != y).unwrap_or(a.len().min(e.len()));
                failures.push(format!(
                    "{name}: {differing} of {} lines differ; first at {}\n  swift: {}\n  rust:  {}",
                    e.len(),
                    first + 1,
                    e.get(first).copied().unwrap_or("<end>"),
                    a.get(first).copied().unwrap_or("<end>")
                ));
            }
        }
    }
    failures
}

#[test]
fn matches_swift() {
    let failures = std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
    assert!(failures.is_empty(), "{} pages differ from Swift:\n{}", failures.len(), failures.join("\n"));
}
