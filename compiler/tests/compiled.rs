use std::fs;
use std::path::{Path, PathBuf};

use loom_compiler::dump::{dump, fnv};
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile};

const REFUSED: [(&str, &str); 6] = [
    ("bubble-letters", "error 9:1 `Physics` isn't supported yet"),
    ("demos-games-mossling", "error 186:9 `Voxels` isn't supported yet"),
    ("demos-games-pebblemill", "error 49:57 `body3d` isn't supported yet"),
    ("message-finder", "error 311:65 `loading` isn't supported yet"),
    ("recipes-chat.recipe", "error 120:54 `aboveNatives` isn't supported yet"),
    ("recipes-profile.recipe", "error 109:36 `aboveNatives` isn't supported yet"),
];

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/compiler")
}

fn as_the_engine_says(swift: String) -> String {
    let differences = fs::read_to_string(corpus().join("differences.txt")).unwrap();
    differences.lines().filter_map(|l| l.split_once('\t')).fold(swift, |text, (from, to)| text.replace(from, to))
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

const CLEAR_IN_SWIFT: (&str, &str) =
    ("\"accent@0.25|secondary@0.25\" \"#00000000\"", "\"accent@0.25|secondary@0.25\" null");

fn as_swift_writes_it(dumped: String) -> String {
    dumped.replace(CLEAR_IN_SWIFT.0, CLEAR_IN_SWIFT.1)
}

fn compiled(source: &str, prelude: Option<&Prelude>, libraries: &Libraries) -> Result<String, String> {
    let options = Options { prelude, libraries, resolver: None, source_id: None, lints: true, pixels: false };
    match compile(source, &options) {
        Ok(c) => Ok(as_swift_writes_it(dump(&c.document, &c.warnings))),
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
            let expected = as_the_engine_says(
                fs::read_to_string(corpus().join("compiled").join(format!("{name}.dump")))
                    .unwrap()
                    .replace("\r\n", "\n"),
            );
            if actual != expected {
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
