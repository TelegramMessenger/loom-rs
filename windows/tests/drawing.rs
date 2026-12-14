#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};

use loom_engine::ffi::{LOOM_VALUE_BOOL, LOOM_VALUE_INT, LoomValue, LoomValueAs};
use loom_windows::{Picture, Session, compare};

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 640.0;
const SCALES: [f64; 4] = [1.0, 1.25, 1.5, 2.0];
const NOW: f64 = 1_750_000_000.0;
const TOLERANCE: u8 = 2;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn pages() -> Vec<PathBuf> {
    let mut pages: Vec<PathBuf> = fs::read_dir(root().join("tests/drawing/pages"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "loom"))
        .collect();
    pages.sort();
    pages
}

fn output() -> PathBuf {
    let folder = root().join("target/loom-windows");
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn boolean(value: bool) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: value } }
}

fn integer(value: i64) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_INT, as_: LoomValueAs { integer: value } }
}

fn check(session: &mut Session, name: &str, failures: &mut Vec<String>) {
    let drawn = session.capture().unwrap_or_else(|e| panic!("{name}: the capture failed: {e}"));
    let reference = session.reference().unwrap_or_else(|e| panic!("{name}: the reference failed: {e}"));
    let save = |picture: &Picture, kind: &str| {
        let path = output().join(format!("{name}.{kind}.png"));
        picture.save_png(&path).unwrap();
        path
    };
    if std::env::var_os("LOOM_WINDOWS_PICTURES").is_some() {
        save(&drawn, "drawn");
        save(&reference, "reference");
    }
    if let Some(difference) = compare(&drawn, &reference, TOLERANCE) {
        let drawn = save(&drawn, "drawn");
        save(&reference, "reference");
        failures.push(format!(
            "{name}: {} pixels differ, by up to {}, in {}",
            difference.pixels,
            difference.largest,
            drawn.display()
        ));
    }
}

#[test]
fn pictures_match_the_reference() {
    let mut failures = Vec::new();
    for page in pages() {
        let source = fs::read_to_string(&page).unwrap();
        let stem = page.file_stem().unwrap().to_string_lossy().into_owned();
        for scale in SCALES {
            let name = format!("{stem}@{scale}");
            let mut session = Session::open(&source, WIDTH, HEIGHT, scale).unwrap_or_else(|e| panic!("{name}: {e}"));
            check(&mut session, &name, &mut failures);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn changes_draw_what_a_new_view_draws() {
    let source = fs::read_to_string(root().join("tests/drawing/pages/rectangles.loom")).unwrap();
    let steps: [(&str, LoomValue); 6] = [
        ("flip", boolean(true)),
        ("rows", integer(5)),
        ("wide", boolean(true)),
        ("rows", integer(1)),
        ("flip", boolean(false)),
        ("rows", integer(4)),
    ];
    let mut failures = Vec::new();
    for scale in SCALES {
        let mut session = Session::open(&source, WIDTH, HEIGHT, scale).unwrap();
        for (k, (name, value)) in steps.iter().enumerate() {
            session.set(name, value).unwrap();
            session.update(NOW + k as f64 + 1.0).unwrap();
            check(&mut session, &format!("changes@{scale}.{k}"), &mut failures);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_closed_view_frees_its_visuals_and_brushes() {
    let source = fs::read_to_string(root().join("tests/drawing/pages/rectangles.loom")).unwrap();
    let mut session = Session::open(&source, WIDTH, HEIGHT, 1.0).unwrap();
    let visuals = session.visual_count();
    let brushes = session.brush_count();
    assert!(visuals > 10 && brushes > 5, "{visuals} visuals and {brushes} brushes");
    session.set("rows", &integer(0)).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert!(session.visual_count() < visuals);
    assert!(session.brush_count() < brushes);
}
