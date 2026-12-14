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

fn runs_across(session: &Session, name: &str, y: f64, from: f64, to: f64) -> Vec<Option<u32>> {
    let mut seen: Vec<Option<u32>> = Vec::new();
    let mut x = from;
    while x < to {
        let run = session.text_at(name, x, y);
        if seen.last() != Some(&run) {
            seen.push(run);
        }
        x += 0.5;
    }
    seen
}

#[test]
fn points_find_the_run_under_them() {
    let page = "title \"Links\"\n\nVStack(spacing: 8) {\n    \
        Text { Span(\"go to \"); Span(\"site\").link(\"https://a.b\"); Span(\" now\") }.id(\"line\")\n    \
        Text { Span(\"first \"); Span(\"second\").link(\"https://c.d\") }.frame(width: 60).id(\"wrapped\")\n    \
        Text { Span(\"padded \"); Span(\"link\").link(\"https://e.f\") }.padding(10).textAlign(.center).frame(width: 200).id(\"centred\")\n    \
        Text { Span(\"שלום \"); Span(\"עולם\").link(\"https://g.h\") }.id(\"backwards\")\n}\n";
    for scale in [1.0, 1.5] {
        let mut session = Session::open(page, 360.0, 640.0, scale).unwrap();
        session.update(NOW).unwrap();
        assert_eq!(runs_across(&session, "line", 8.0, 0.5, 200.0), [Some(0), Some(1), Some(2), None], "along one line");
        assert_eq!(session.text_at("line", 4.0, -2.0), None, "above the line");
        assert_eq!(session.text_at("line", 4.0, 40.0), None, "below it");
        assert_eq!(runs_across(&session, "wrapped", 8.0, 0.5, 60.0), [Some(0), None], "the first line");
        assert_eq!(runs_across(&session, "wrapped", 28.0, 0.5, 60.0), [Some(1), None], "the second line");
        let centred = runs_across(&session, "centred", 20.0, 0.5, 200.0);
        assert_eq!(centred, [None, Some(0), Some(1), None], "inside its padding, centred");
        assert_eq!(session.text_at("centred", 100.0, 5.0), None, "in the padding above it");
        let first =
            (1..400).map(|i| f64::from(i) * 0.5).find(|&x| session.text_at("centred", x, 20.0).is_some()).unwrap();
        assert!(first > 40.0, "the centred text starts at {first}");
        assert_eq!(runs_across(&session, "backwards", 8.0, 0.5, 200.0), [Some(1), Some(0), None], "right to left");
    }
}
