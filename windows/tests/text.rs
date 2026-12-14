#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;

use loom_engine::ffi::{LOOM_VALUE_NUMBER, LoomValue, LoomValueAs};
use loom_windows::{Session, measure_texts, text_cases};

const NOW: f64 = 1_750_000_000.0;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn number(value: f64) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_NUMBER, as_: LoomValueAs { number: value } }
}

#[test]
fn texts_measure_as_xaml_does() {
    let output = Command::new(env!("CARGO_BIN_EXE_loom-cost")).args(["texts", "--check"]).output().unwrap();
    let report = String::from_utf8_lossy(&output.stdout);
    println!("{report}");
    assert!(output.status.success(), "{}{report}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn truncated_texts_fit_their_line() {
    let source = std::fs::read_to_string(root().join("tests/text/sizes.txt")).unwrap();
    let cases: Vec<_> = text_cases(&source).unwrap().into_iter().filter(|c| c.max_lines > 0).collect();
    assert!(!cases.is_empty());
    for (case, size) in cases.iter().zip(measure_texts(&cases).unwrap()) {
        assert!(size.width <= case.max_width + 1e-3, "{} is {} wide, past {}", case.text, size.width, case.max_width);
        assert!(size.lines >= 1 && size.lines <= case.max_lines, "{} has {} lines", case.text, size.lines);
    }
}

#[test]
fn forgotten_texts_are_freed() {
    let page = "title \"Texts\"\nstate n = 0\n\nVStack(spacing: 2) {\n    for i in range(40) key i {\n        Text(\"Row \\(i) of \\(n)\")\n    }\n}\n";
    let mut session = Session::open(page, 360.0, 640.0, 1.5).unwrap();
    let mut now = NOW;
    session.update(now).unwrap();
    let first = session.text_count();
    assert!(first >= 40, "{first} layouts kept for 40 texts");
    for n in 1..30 {
        session.set("n", &number(f64::from(n))).unwrap();
        now += 0.1;
        session.update(now).unwrap();
    }
    assert_eq!(session.text_count(), first, "layouts of texts that changed are kept");
}
