#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;

use loom_engine::ffi::{LOOM_VALUE_BOOL, LOOM_VALUE_NUMBER, LoomValue, LoomValueAs};
use loom_windows::{Session, TextCase, compare_near, measure_texts, text_cases, use_fonts};

const TOLERANCE: u8 = 2;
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

fn case(family: &str, text: &str, size: f64, text_scale: f64) -> TextCase {
    let line = format!("size={size} | {text}");
    TextCase { family: family.into(), text_scale, ..TextCase::parse(&line).unwrap() }
}

fn widths(cases: &[TextCase]) -> Vec<f64> {
    measure_texts(cases).unwrap().iter().map(|size| size.width).collect()
}

#[test]
fn fonts_come_from_files() {
    let fonts = root().join("tests/fonts");
    use_fonts(&fonts, &["icons.ttf"]).unwrap();
    assert!(use_fonts(&fonts, &["missing.ttf"]).is_err(), "a missing file is no error");

    let icon = measure_texts(&[case("Loom Icons", "\u{e001}", 20.0, 1.0)]).unwrap()[0];
    assert_eq!((icon.width, icon.height, icon.baseline), (20.0, 20.0, 16.0), "the icon's size");

    let sizes = widths(&[
        case("", "Ab", 20.0, 1.0),
        case("Loom Icons, Segoe UI", "Ab\u{e002}", 20.0, 1.0),
        case("Segoe UI, Loom Icons", "Ab\u{e002}", 20.0, 1.0),
        case("No Such Font, Segoe UI, Loom Icons", "Ab\u{e002}", 20.0, 1.0),
    ]);
    for (i, width) in sizes[1..].iter().enumerate() {
        assert!((width - sizes[0] - 40.0).abs() < 0.01, "list {i} is {width} wide, and the letters are {}", sizes[0]);
    }

    let heading = |family: &str| TextCase { weight: 600, ..case(family, "Notifications", 20.0, 1.0) };
    let sizes =
        widths(&[heading("Segoe UI"), heading("Loom Icons, Segoe UI"), case("Segoe UI", "Notifications", 20.0, 1.0)]);
    assert!((sizes[0] - sizes[1]).abs() < 0.01, "semibold is {} wide, and {} after another font", sizes[0], sizes[1]);
    assert!(sizes[0] > sizes[2] + 1.0, "semibold is as wide as regular");

    for (name, icon, part) in [("bell", "\u{e001}", 0.391), ("picture", "\u{e003}", 1.0)] {
        for scale in [1.0, 1.5] {
            let page = format!(
                "title \"Icons\"\n\nHStack(spacing: 8) {{ Text(\"{icon}\").font(.icon).color(\"#ff0000\"); Text(\"Icon\") }}\n"
            );
            let mut session = Session::open(&page, 200.0, 60.0, scale).unwrap();
            session.update(NOW).unwrap();
            let drawn = session.capture().unwrap();
            assert!(compare_near(&drawn, &session.reference().unwrap(), TOLERANCE).is_none(), "the reference differs");
            let red = drawn
                .pixels()
                .iter()
                .map(|pixel| f64::from((pixel >> 16 & 0xff) as u8) - f64::from((pixel >> 8 & 0xff) as u8))
                .sum::<f64>()
                / 255.0;
            let whole = 24.0 * 24.0 * scale * scale * part;
            assert!((red - whole).abs() < whole * 0.1, "{red} pixels of red at {scale}, and the {name} has {whole}");
        }
    }
}

#[test]
fn images_draw_the_apps_glyphs() {
    use_fonts(&root().join("tests/fonts"), &["icons.ttf"]).unwrap();
    let page = "title \"Glyphs\"\n\nHStack(spacing: 8) {\n    Image(\"glyph-e003\").foreground(\"#ff0000\")\n    \
                Image(\"glyph-e003\").frame(width: 48, height: 30).foreground(\"#ff0000\")\n    Image(\"glyph-e001\")\n}\n";
    for scale in [1.0, 1.5] {
        let mut session = Session::open(page, 200.0, 60.0, scale).unwrap();
        session.update(NOW).unwrap();
        let drawn = session.capture().unwrap();
        assert!(compare_near(&drawn, &session.reference().unwrap(), TOLERANCE).is_none(), "the reference differs");
        let red = drawn
            .pixels()
            .iter()
            .map(|pixel| f64::from((pixel >> 16 & 0xff) as u8) - f64::from((pixel >> 8 & 0xff) as u8))
            .sum::<f64>()
            / 255.0;
        let whole = (24.0 * 24.0 + 30.0 * 30.0) * 0.8 * scale * scale;
        assert!((red - whole).abs() < whole * 0.1, "{red} pixels of red at {scale}, and the glyphs have {whole}");
        let dark = drawn.pixels().iter().filter(|pixel| (*pixel & 0xff_ffff) < 0x40_4040).count() as f64;
        assert!(dark > 24.0 * 24.0 * scale * scale * 0.25, "the untinted glyph is {dark} pixels");
    }
}

fn soft_edge(page: &str, scale: f64) -> f64 {
    let mut session = Session::open(page, 120.0, 120.0, scale).unwrap();
    session.update(NOW).unwrap();
    let drawn = session.capture().unwrap();
    assert!(compare_near(&drawn, &session.reference().unwrap(), TOLERANCE).is_none(), "the reference differs");
    let (soft, full) = drawn
        .pixels()
        .iter()
        .map(|pixel| (f64::from((pixel >> 16 & 0xff) as u8) - f64::from((pixel >> 8 & 0xff) as u8)) / 255.0)
        .fold((0.0, 0.0), |(soft, full), red| {
            if red > 0.9 {
                (soft, full + 1.0)
            } else if red > 0.1 {
                (soft + 1.0, full)
            } else {
                (soft, full)
            }
        });
    soft / full
}

#[test]
fn glyphs_are_drawn_at_the_size_they_are_shown() {
    use_fonts(&root().join("tests/fonts"), &["icons.ttf"]).unwrap();
    for scale in [1.0, 1.5] {
        let own = soft_edge("title \"Glyph\"\n\nHStack { Image(\"glyph-e001\").foreground(\"#ff0000\") }\n", scale);
        let larger = soft_edge(
            "title \"Glyph\"\n\nHStack { Image(\"glyph-e001\").frame(width: 48, height: 48).foreground(\"#ff0000\") }\n",
            scale,
        );
        assert!(
            larger < own * 0.75,
            "at {scale} the glyph at 48 has {larger} soft pixels to a full one, and at its own size {own}"
        );
    }
    let page = "title \"Glyph\"\n\nstate side = 24\n\nHStack { Image(\"glyph-e001\").frame(width: side, height: side).foreground(\"#ff0000\") }\n";
    let mut session = Session::open(page, 120.0, 120.0, 1.5).unwrap();
    session.update(NOW).unwrap();
    session.set("side", &number(48.0)).unwrap();
    session.update(NOW).unwrap();
    session.check_against_fresh().unwrap();
}

#[test]
fn texts_draw_the_apps_glyphs_in_their_lines() {
    use_fonts(&root().join("tests/fonts"), &["icons.ttf"]).unwrap();
    let page = "title \"Line\"\n\nText {\n    Span(\"a \").color(\"#000000\")\n    Span(\"\").image(\"glyph-e003\")\n}.font(size: 24).color(\"#ff0000\")\n";
    for scale in [1.0, 1.5] {
        let mut session = Session::open(page, 120.0, 60.0, scale).unwrap();
        session.update(NOW).unwrap();
        let drawn = session.capture().unwrap();
        assert!(compare_near(&drawn, &session.reference().unwrap(), TOLERANCE).is_none(), "the reference differs");
        let red = drawn
            .pixels()
            .iter()
            .map(|pixel| (f64::from((pixel >> 16 & 0xff) as u8) - f64::from((pixel >> 8 & 0xff) as u8)).max(0.0))
            .sum::<f64>()
            / 255.0;
        let whole = 24.0 * 24.0 * 0.8 * scale * scale;
        assert!(red > whole * 0.5, "{red} pixels of red at {scale}, and the glyph has {whole}");
    }
}

#[test]
fn larger_text_follows_the_system() {
    let cases = |text_scale| {
        [1.0, 8.0, 12.0, 14.0, 15.0, 20.0, 46.0, 900.0].map(|size: f64| {
            let grown = size + (18.0 - std::f64::consts::E * size.ln()).max(0.0) * (text_scale - 1.0);
            (case("", "Telegram", size, text_scale), case("", "Telegram", grown, 1.0))
        })
    };
    for text_scale in [1.0, 1.5, 2.25] {
        for (larger, plain) in cases(text_scale) {
            let sizes = widths(&[larger.clone(), plain]);
            assert!((sizes[0] - sizes[1]).abs() < 0.01, "{} at {text_scale} is {sizes:?}", larger.size);
        }
    }
    let tall = |text_scale| {
        let line = TextCase { line_height: 20.0, ..case("", "Telegram", 14.0, text_scale) };
        measure_texts(&[line]).unwrap()[0].height
    };
    assert_eq!(tall(1.0), 20.0);
    assert!((tall(1.5) - 27.73).abs() < 0.01, "a line of 20 is {} at 150%", tall(1.5));
}

#[test]
fn a_page_changes_with_the_text_size() {
    let page = "title \"Sizes\"\n\nVStack(spacing: 4) {\n    Text(\"Notifications and Sounds\")\n    \
        Text(\"A longer text that needs a second line when it grows\").fontSize(12)\n    \
        Button(\"Reset\") { }\n}\n";
    for scale in [1.0, 1.5] {
        let mut session = Session::open(page, 260.0, 200.0, scale).unwrap();
        session.update(NOW).unwrap();
        let before = session.capture().unwrap();
        session.enlarge(1.5).unwrap();
        let larger = session.capture().unwrap();
        assert!(compare_near(&before, &larger, TOLERANCE).is_some(), "nothing grew");
        assert!(compare_near(&larger, &session.reference().unwrap(), TOLERANCE).is_none(), "the reference differs");
        session.check_against_fresh().unwrap();
        session.enlarge(1.0).unwrap();
        assert!(compare_near(&before, &session.capture().unwrap(), TOLERANCE).is_none(), "it doesn't go back");
        session.check_against_fresh().unwrap();
    }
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

fn ink_across(picture: &loom_windows::Picture, rows: std::ops::Range<u32>) -> Option<(u32, u32)> {
    let inked = |x: &u32| rows.clone().any(|y| (picture.pixels()[(y * picture.width() + x) as usize] as u8) < 160);
    (0..picture.width()).find(inked).zip((0..picture.width()).rev().find(inked))
}

#[test]
fn every_line_goes_to_the_side_of_its_text() {
    const WIDE: f64 = 200.0;
    const LINE: f64 = 24.0;
    let texts = [("Notifications\\nall", 'l'), ("הגדרות התראות\\nכן", 'r'), ("1234567\\n89", 'n')];
    let mut wrong = Vec::new();
    for direction in ["leftToRight", "rightToLeft"] {
        let (start, end) = if direction == "leftToRight" { ('l', 'r') } else { ('r', 'l') };
        for (align, side) in [("leading", start), ("trailing", end), ("center", 'c'), ("natural", 'n')] {
            for (text, own) in texts {
                let source = format!(
                    "Text(\"{text}\").font(size: 16).lineHeight(points: {LINE}).foreground(\"#000000\").textAlign(.{align})\
                    .frame(width: {WIDE}, height: {}).background(\"#ffffff\").layoutDirection(.{direction})",
                    2.0 * LINE
                );
                let mut session = Session::open(&source, WIDE, 2.0 * LINE, 1.0).unwrap();
                session.update(NOW).unwrap();
                let picture = session.capture().unwrap();
                let expected = match (side, own) {
                    ('n', 'n') => start,
                    ('n', own) => own,
                    (side, _) => side,
                };
                for line in 0..2 {
                    let rows = line * LINE as u32..(line + 1) * LINE as u32;
                    let Some((left, right)) = ink_across(&picture, rows) else {
                        wrong.push(format!("{direction} {align} {text} line {line}: nothing is drawn"));
                        continue;
                    };
                    let right = WIDE as u32 - 1 - right;
                    let fits = match expected {
                        'l' => left < 5,
                        'r' => right < 5,
                        _ => left.abs_diff(right) < 5,
                    };
                    if !fits {
                        wrong.push(format!("{direction} {align} {text} line {line}: {left} left, {right} right"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn wrapped_lines_stand_where_a_short_line_does() {
    for word in ["הגדרות", "Settings", "12345"] {
        for direction in ["leftToRight", "rightToLeft"] {
            for align in ["leading", "trailing", "center"] {
                let source = format!(
                    "VStack(spacing: 0) {{\n    Text(\"{word}\").textAlign(.{align}).fillWidth()\n    \
                    Text(\"{word} {word} {word} {word} {word} {word}\").textAlign(.{align}).fillWidth()\n}}\
                    .foreground(\"#000000\").padding(20).frame(width: 200, height: 160, alignment: .top)\
                    .background(\"#ffffff\").layoutDirection(.{direction})"
                );
                let mut session = Session::open(&source, 200.0, 160.0, 2.0).unwrap();
                session.update(NOW).unwrap();
                let picture = session.capture().unwrap();
                let rows: Vec<u32> =
                    (0..picture.height()).filter(|&y| ink_across(&picture, y..y + 1).is_some()).collect();
                let lines: Vec<_> = rows.chunk_by(|a, b| a + 1 == *b).filter(|l| l.len() > 8).collect();
                assert!(lines.len() > 2, "{word} {direction} {align}: {lines:?}");
                let places: Vec<u32> = lines
                    .iter()
                    .map(|l| ink_across(&picture, l[0]..l[l.len() - 1] + 1).unwrap())
                    .map(|(left, right)| match (align, direction) {
                        ("center", _) => (left + right) / 2,
                        ("leading", "leftToRight") | ("trailing", "rightToLeft") => left,
                        _ => right,
                    })
                    .collect();
                let apart = places.iter().max().unwrap() - places.iter().min().unwrap();
                assert!(apart <= 2, "{word} {direction} {align}: {places:?}");
            }
        }
    }
}

#[test]
fn a_text_without_letters_reads_in_its_parts_direction() {
    let page = "VStack(spacing: 8, alignment: .leading) {\n    \
        Text { Span(\"123\"); Span(\"!\") }.id(\"left\")\n    \
        Text { Span(\"123\"); Span(\"!\") }.layoutDirection(.rightToLeft).id(\"right\")\n    \
        Text { Span(\"abc\"); Span(\"!\") }.layoutDirection(.rightToLeft).id(\"latin\")\n}\n";
    let mut session = Session::open(page, 360.0, 200.0, 1.0).unwrap();
    session.update(NOW).unwrap();
    assert_eq!(runs_across(&session, "left", 8.0, 0.5, 100.0), [Some(0), Some(1), None]);
    assert_eq!(runs_across(&session, "right", 8.0, 0.5, 100.0), [Some(1), Some(0), None]);
    assert_eq!(runs_across(&session, "latin", 8.0, 0.5, 100.0), [Some(0), Some(1), None]);
}

#[test]
fn an_emoji_says_nothing_about_the_direction_of_its_text() {
    let texts = [
        ("hebrew", "Span(\"👍\"); Span(\"הגד\")", "leftToRight", true),
        ("digits", "Span(\"👍\"); Span(\"123\")", "rightToLeft", true),
        ("latin", "Span(\"👍\"); Span(\"abc\")", "rightToLeft", false),
        ("adlam", "Span(\"𞤀𞤣\"); Span(\"!\")", "leftToRight", true),
        ("bold", "Span(\"𝐀𝐛\"); Span(\"!\")", "rightToLeft", false),
    ];
    for (name, spans, direction, backwards) in texts {
        let page = format!("VStack {{ Text {{ {spans} }}.layoutDirection(.{direction}).id(\"text\") }}\n");
        let mut session = Session::open(&page, 360.0, 200.0, 1.0).unwrap();
        session.update(NOW).unwrap();
        let runs: Vec<u32> = runs_across(&session, "text", 8.0, 0.5, 100.0).into_iter().flatten().collect();
        assert_eq!(runs, if backwards { [1, 0] } else { [0, 1] }, "{name}");
    }
}

#[test]
fn a_text_turns_with_its_part() {
    let page = "state turned = false\n\
        Text(\"one two three four five six\\nseven\").textAlign(.trailing).frame(width: 120, height: 100)\
        .layoutDirection(turned ? .rightToLeft : .leftToRight)\n";
    let mut session = Session::open(page, 120.0, 100.0, 1.0).unwrap();
    session.update(NOW).unwrap();
    let before = session.capture().unwrap();
    let turned = LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: true } };
    session.set("turned", &turned).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert!(session.capture().unwrap().pixels() != before.pixels(), "it stays where it was");
    session.check_against_fresh().unwrap();
}
