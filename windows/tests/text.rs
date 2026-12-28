#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;

use loom_engine::ffi::{
    LOOM_CONTROL_SEGMENTS, LOOM_CONTROL_SWITCH, LOOM_ITEM_CONTROL, LOOM_ITEM_IMAGE, LOOM_VALUE_BOOL, LOOM_VALUE_NUMBER,
    LoomControl, LoomImage, LoomMeasure, LoomMeasureAs, LoomString, LoomTextSize, LoomValue, LoomValueAs,
};
use loom_windows::{Controls, Session, TextCase, Texts, compare_near, measure_texts, text_cases, text_font, use_fonts};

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

fn open(page: &str, width: f64, height: f64, scale: f64) -> Session {
    Session::open(&format!("// converted\n{page}"), width, height, scale).unwrap()
}

#[test]
fn forgotten_texts_are_freed() {
    let page = r#"component Page(n: number = 0) {
    VStack(spacing: 2) {
        for i in range(40) {
            Text("Row \(i) of \(n)")
        }
    }
}"#;
    let mut session = open(page, 360.0, 640.0, 1.5);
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
                r#"extern font icon
component Page {{ HStack(spacing: 8) {{ Text("{icon}").font(.icon).foreground(#ff0000); Text("Icon") }} }}"#
            );
            let mut session = open(&page, 200.0, 60.0, scale);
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
    let page = r#"component Page {
    HStack(spacing: 8) {
        Image("glyph-e003").foreground(#ff0000)
        Image("glyph-e003").frame(width: 48, height: 30).foreground(#ff0000)
        Image("glyph-e001")
    }
}"#;
    for scale in [1.0, 1.5] {
        let mut session = open(page, 200.0, 60.0, scale);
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
    let mut session = open(page, 120.0, 120.0, scale);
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
        let own = soft_edge(r#"component Page { HStack { Image("glyph-e001").foreground(#ff0000) } }"#, scale);
        let larger = soft_edge(
            r#"component Page { HStack { Image("glyph-e001").frame(width: 48, height: 48).foreground(#ff0000) } }"#,
            scale,
        );
        assert!(
            larger < own * 0.75,
            "at {scale} the glyph at 48 has {larger} soft pixels to a full one, and at its own size {own}"
        );
    }
    let page = r#"component Page(side: number = 24) {
    HStack { Image("glyph-e001").frame(width: side, height: side).foreground(#ff0000) }
}"#;
    let mut session = open(page, 120.0, 120.0, 1.5);
    session.update(NOW).unwrap();
    session.set("side", &number(48.0)).unwrap();
    session.update(NOW).unwrap();
    session.check_against_fresh().unwrap();
}

#[test]
fn texts_draw_the_apps_glyphs_in_their_lines() {
    use_fonts(&root().join("tests/fonts"), &["icons.ttf"]).unwrap();
    let page = r#"component Page {
    Text {
        Span("a ").foreground(#000000)
        Span(image: "glyph-e003")
    }.font(size: 24).foreground(#ff0000)
}"#;
    for scale in [1.0, 1.5] {
        let mut session = open(page, 120.0, 60.0, scale);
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
    let page = r#"component Page {
    VStack(spacing: 4, alignment: .center) {
        Text("Notifications and Sounds")
        Text("A longer text that needs a second line when it grows").font(size: 12)
        Button("Reset").onTap { }
    }.justify(.center)
}"#;
    for scale in [1.0, 1.5] {
        let mut session = open(page, 260.0, 200.0, scale);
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
    let page = r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        Text { Span("go to "); Span("site").link("https://a.b"); Span(" now") }.id("line")
        Text { Span("first "); Span("second").link("https://c.d") }.frame(width: 60).id("wrapped")
        Text { Span("padded "); Span("link").link("https://e.f") }
            .padding(10)
            .textAlign(.center)
            .frame(width: 200)
            .id("centred")
        Text { Span("שלום "); Span("עולם").link("https://g.h") }.id("backwards")
    }
}"#;
    for scale in [1.0, 1.5] {
        let mut session = open(page, 360.0, 640.0, scale);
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
                    r#"component Page {{
    Text("{text}")
        .font(size: 16)
        .lineHeight({LINE})
        .foreground(#000000)
        .textAlign(.{align})
        .frame(width: {WIDE}, height: {})
        .background(#ffffff)
        .direction(.{direction})
}}"#,
                    2.0 * LINE
                );
                let mut session = open(&source, WIDE, 2.0 * LINE, 1.0);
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
                    r#"component Page {{
    VStack {{
        Text("{word}").textAlign(.{align}).fillWidth()
        Text("{word} {word} {word} {word} {word} {word}").textAlign(.{align}).fillWidth()
    }}
    .foreground(#000000)
    .padding(20)
    .frame(width: 200, height: 160)
    .background(#ffffff)
    .direction(.{direction})
}}"#
                );
                let mut session = open(&source, 200.0, 160.0, 2.0);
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
    let page = r#"component Page {
    VStack(spacing: 8) {
        Text { Span("123"); Span("!") }.id("left")
        Text { Span("123"); Span("!") }.direction(.rightToLeft).id("right")
        Text { Span("abc"); Span("!") }.direction(.rightToLeft).id("latin")
    }
}"#;
    let mut session = open(page, 360.0, 200.0, 1.0);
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
        let page = format!("component Page {{ VStack {{ Text {{ {spans} }}.direction(.{direction}).id(\"text\") }} }}");
        let mut session = open(&page, 360.0, 200.0, 1.0);
        session.update(NOW).unwrap();
        let runs: Vec<u32> = runs_across(&session, "text", 8.0, 0.5, 100.0).into_iter().flatten().collect();
        assert_eq!(runs, if backwards { [1, 0] } else { [0, 1] }, "{name}");
    }
}

#[test]
fn a_text_turns_with_its_part() {
    let page = r#"component Page(turned: bool = false) {
    Text("one two three four five six\nseven")
        .textAlign(.trailing)
        .frame(width: 120, height: 100)
        .direction(turned ? .rightToLeft : .leftToRight)
}"#;
    let mut session = open(page, 120.0, 100.0, 1.0);
    session.update(NOW).unwrap();
    let before = session.capture().unwrap();
    let turned = LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: true } };
    session.set("turned", &turned).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert!(session.capture().unwrap().pixels() != before.pixels(), "it stays where it was");
    session.check_against_fresh().unwrap();
}

enum End {
    After(&'static str),
    Cut,
    Empty,
    Elsewhere,
}

const LAST_LINES: [(&str, &str, &str, End); 31] = [
    ("left to right", "", "Notifications and all the sounds", End::After("all the sounds")),
    ("one line", "", "Sounds", End::After("Sounds")),
    ("right to left in its own direction", "rtl", "הגדרות התראות וצלילים של כולם", End::After("וצלילים של כולם")),
    ("the same, at its own side", "rtl natural", "הגדרות התראות וצלילים של כולם", End::After("וצלילים של כולם")),
    ("right to left at the item's side", "", "הגדרות התראות וצלילים של כולם", End::After("וצלילים של כולם")),
    ("right to left at its own side", "natural", "הגדרות התראות וצלילים של כולם", End::Elsewhere),
    ("one line of it", "natural", "הגדרות", End::Elsewhere),
    ("left to right at the item's side", "rtl", "Notifications and all the sounds", End::After("all the sounds")),
    ("left to right at its own side", "rtl natural", "Notifications and all the sounds", End::Elsewhere),
    ("digits in an item from right to left", "rtl natural", "1234567\n89", End::After("89")),
    ("centred", "centred", "Notifications and all the sounds", End::Elsewhere),
    ("one line, centred", "centred", "Sounds", End::Elsewhere),
    ("at the end", "end", "Notifications and all the sounds", End::Elsewhere),
    ("at the end, from right to left", "rtl end", "הגדרות התראות וצלילים של כולם", End::Elsewhere),
    ("empty", "", "Notifications\n", End::Empty),
    ("only spaces", "", "Notifications\n   ", End::Empty),
    ("empty, from right to left", "rtl", "הגדרות\n", End::Empty),
    ("empty, centred", "centred", "Notifications\n", End::Elsewhere),
    ("spaces at the end", "", "Notifications and all the sounds   ", End::After("all the sounds")),
    ("spaces at the end, from right to left", "rtl", "הגדרות התראות וצלילים של כולם   ", End::After("וצלילים של כולם")),
    ("spaces after another direction", "", "Notifications and all שלום   ", End::After("all שלום")),
    ("another direction at the end", "", "Notifications\nabc שלום עולם", End::After("abc שלום עולם")),
    ("another direction at the end, in an item from right to left", "rtl", "הגדרות\nשלום abc", End::After("שלום abc")),
    ("cut", "lines=2", "Notifications and sounds of all the chats and more", End::Cut),
    ("cut after one line", "lines=1", "Notifications and sounds of all the chats", End::Cut),
    ("the first of two paragraphs", "lines=1", "Chats\nNotifications and more", End::After("Chats")),
    ("cut in the middle", "lines=2 middle", "Notifications and sounds of all the chats and more", End::Cut),
    ("cut at the start", "lines=2 start", "Notifications and sounds of all the chats and more", End::Cut),
    ("cut after a whole line", "lines=2", "Chats\nNotifications and sounds of all the chats", End::Cut),
    ("cut, from right to left", "rtl lines=2", "הגדרות התראות וצלילים של כל הצאטים שלך עכשיו", End::Cut),
    ("cut in another direction", "lines=2", "Notifications שלום עולם הגדרות התראות וצלילים", End::Cut),
];

#[test]
fn a_text_says_where_its_last_line_ends() {
    const WIDE: f64 = 130.0;
    const HIGH: f64 = 200.0;
    const SCALE: f64 = 2.0;
    let mut wrong = Vec::new();
    for (name, words, text, end) in LAST_LINES {
        for text_scale in [1.0, 1.5, 2.0] {
            let head = format!("size=16 height=24 width={WIDE} {words}");
            let whole = TextCase { text: text.into(), text_scale, ..TextCase::parse(&format!("{head} | ")).unwrap() };
            let size = measure_texts(std::slice::from_ref(&whole)).unwrap()[0];
            let mut expect = |holds: bool, what: String| {
                if !holds {
                    wrong.push(format!("{name} at {text_scale}: {what}, and says {}", size.line_end));
                }
            };

            let backwards = whole.right_to_left;
            let align = ["leading", "center", "trailing", "natural"][whole.align as usize];
            let direction = if backwards { "rightToLeft" } else { "leftToRight" };
            let limit = if whole.max_lines > 0 { format!(".lineLimit({})", whole.max_lines) } else { String::new() };
            let truncation = ["end", "middle", "start"][whole.truncation as usize];
            let source = format!(
                r#"component Page {{
    Text("{}")
        .truncation(.{truncation})
        .font(size: 16)
        .lineHeight(24)
        .foreground(#000000)
        .textAlign(.{align}){limit}
        .frame(width: {WIDE}, height: {HIGH})
        .background(#ffffff)
        .direction(.{direction})
}}"#,
                text.replace('\n', "\\n")
            );
            let mut session = open(&source, WIDE, HIGH, SCALE);
            session.enlarge(text_scale).unwrap();
            session.update(NOW).unwrap();
            let line = size.height / f64::from(size.lines);
            let bottom = ((HIGH - size.height) / 2.0).round() + size.height;
            let rows = ((bottom - line) * SCALE).round() as u32..(bottom * SCALE).round() as u32;
            let ink = ink_across(&session.capture().unwrap(), rows).map(|(left, right)| {
                if backwards { WIDE - f64::from(left) / SCALE } else { f64::from(right + 1) / SCALE }
            });

            match end {
                End::Elsewhere => expect(size.line_end == f64::INFINITY, "nothing can follow it".into()),
                End::Empty => {
                    expect(size.line_end == 0.0 && ink.is_none(), format!("it is empty, with ink to {ink:?}"))
                }
                End::After(_) | End::Cut => {
                    let ink = ink.unwrap_or(f64::NAN);
                    expect((ink - size.line_end).abs() < 1.0 + 1.5 * text_scale, format!("its ink ends at {ink}"));
                }
            }
            if let End::After(last) = end {
                let alone = TextCase { text: last.into(), max_width: f64::INFINITY, ..whole.clone() };
                let width = widths(&[alone])[0];
                if text_scale == 1.0 {
                    expect((width - size.line_end).abs() < 0.1, format!("{last:?} is {width} wide"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let unbounded = TextCase { text: "Notifications\nSounds".into(), ..case("", "", 16.0, 1.0) };
    let sizes = measure_texts(&[unbounded, case("", "Sounds", 16.0, 1.0)]).unwrap();
    assert!((sizes[0].line_end - sizes[1].width).abs() < 0.01, "without a limit {}", sizes[0].line_end);
}

#[test]
fn what_has_no_text_has_no_lines() {
    let string = |s: &'static str| LoomString { data: s.as_ptr().cast(), size: s.len() };
    let titles = [string("One"), string("Two")];
    let mut switch = unsafe { std::mem::zeroed::<LoomControl>() };
    switch.kind = LOOM_CONTROL_SWITCH;
    let segments = LoomControl { kind: LOOM_CONTROL_SEGMENTS, titles: titles.as_ptr(), title_count: 2, ..switch };
    let mut image = unsafe { std::mem::zeroed::<LoomImage>() };
    image.name = string("glyph-e003");

    let texts = Texts::open().unwrap();
    let app = texts.app();
    for (name, kind, as_) in [
        ("a switch", LOOM_ITEM_CONTROL, LoomMeasureAs { control: &switch }),
        ("segments", LOOM_ITEM_CONTROL, LoomMeasureAs { control: &segments }),
        ("an image", LOOM_ITEM_IMAGE, LoomMeasureAs { image: &image }),
    ] {
        let what = LoomMeasure { kind, as_, max_width: 300.0, max_height: f64::INFINITY };
        let mut size =
            LoomTextSize { width: 0.0, height: 0.0, baseline: 5.0, last_baseline: 5.0, lines: 5, line_end: 5.0 };
        assert!(unsafe { app.measure.unwrap()(app.context, std::ptr::null(), &what, &mut size) }, "{name} has no size");
        assert!(size.width > 0.0 && size.height > 0.0, "{name} is empty");
        assert_eq!(size.lines, 0, "{name}");
    }
}

#[test]
fn a_line_limit_holds_wherever_the_text_stands() {
    const WIDE: f64 = 240.0;
    const CELL: f64 = 100.0;
    let texts = [
        ("short", "leftToRight", "Hx\\nHx\\nHx"),
        ("wider below", "leftToRight", "Hx\\nHx Hx\\nHx Hx Hx"),
        ("too wide", "leftToRight", "Hx\\nHx Hx Hx Hx Hx Hx Hx Hx Hx Hx Hx Hx Hx Hx\\nHx"),
        ("right to left", "rightToLeft", "הדר\\nהדר הדר\\nהדר הדר הדר"),
        ("too wide, right to left", "rightToLeft", "הדר\\nהדר הדר הדר הדר הדר הדר הדר הדר הדר הדר הדר הדר\\nהדר"),
    ];
    let mut wrong = Vec::new();
    for (name, direction, text) in texts {
        for limit in [1, 2] {
            let mut pictures = |container: &str| {
                let cells: String = ["end", "middle", "start"]
                    .map(|cut| {
                        format!(
                            "    {container} {{ Text(\"{text}\").lineLimit({limit}).truncation(.{cut}).font(size: 16)\
                             .frame(height: {CELL}) }}.frame(width: {WIDE}, height: {CELL})\n"
                        )
                    })
                    .concat();
                let page = format!(
                    "component Page {{ VStack {{\n{cells}}}.foreground(#000000).background(#ffffff).direction(.{direction}) }}"
                );
                let mut session = open(&page, WIDE, 3.0 * CELL, 1.0);
                [1.0, 1.5].map(|text_scale| {
                    session.enlarge(text_scale).unwrap();
                    session.update(NOW).unwrap();
                    let picture = session.capture().unwrap();
                    let reference = session.reference().unwrap();
                    if compare_near(&picture, &reference, TOLERANCE).is_some() {
                        wrong
                            .push(format!("{name}, {limit} lines, {container} at {text_scale}: the reference differs"));
                    }
                    let rows: Vec<u32> =
                        (0..picture.height()).filter(|&y| ink_across(&picture, y..y + 1).is_some()).collect();
                    let lines = rows.chunk_by(|a, b| b - a < 4).count();
                    if lines != 3 * limit {
                        wrong.push(format!(
                            "{name}, {limit} lines, {container} at {text_scale}: {lines} in three texts"
                        ));
                    }
                    picture
                })
            };
            let below = pictures("VStack");
            let beside = pictures("HStack");
            pictures("ScrollView(.horizontal)");
            for (i, (a, b)) in below.iter().zip(&beside).enumerate() {
                if a.pixels() != b.pixels() {
                    wrong
                        .push(format!("{name}, {limit} lines, size {i}: an HStack draws it another way than a VStack"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_title_of_several_lines_shows_its_whole_first_line() {
    let words = ["הדר הדר הדר", "הגדרות", "וצלילים של", "שלום עולם", "התראות", "כל הצאטים"];
    let mut sessions = ["", "\\nx"].map(|below| {
        let titles: String =
            (0..).zip(words).map(|(i, word)| format!("Option({i}) {{ Text(\"{word}{below}\") }}\n")).collect();
        let page = format!(
            r"component Page {{
    VStack(alignment: .center) {{ Segments(0) {{ {titles} }}.frame(width: 780) }}
        .justify(.center)
        .frame(width: 800, height: 50)
        .background(#ffffff)
        .direction(.rightToLeft)
}}"
        );
        let mut session = open(&page, 800.0, 50.0, 1.0);
        session.set_controls(Controls::default()).unwrap();
        session.update(NOW).unwrap();
        session
    });
    let mut wrong = Vec::new();
    for step in 0..24 {
        let size = 12.0 + f64::from(step) * 0.25;
        let [one, several] = sessions.each_mut().map(|session| {
            session.set_body_font("", size).unwrap();
            session.update(NOW).unwrap();
            session.capture().unwrap()
        });
        assert!(ink_across(&one, 0..50).is_some(), "no title is drawn");
        if one.pixels() != several.pixels() {
            wrong.push(size);
        }
    }
    assert!(wrong.is_empty(), "a first line is cut at {wrong:?}");
}

const CUTS: [&str; 3] = ["end", "middle", "start"];

fn cut_cells(direction: &str, limit: usize, wide: f64, high: f64, rows: &[Vec<String>]) -> Session {
    use_fonts(&root().join("tests/fonts"), &["icons.ttf"]).unwrap();
    let rows_of_cells: String = CUTS
        .iter()
        .zip(rows)
        .map(|(cut, spans)| {
            let cells: String = spans
                .iter()
                .enumerate()
                .map(|(i, spans)| {
                    format!(
                        "Text {{ {spans} }}.lineLimit({limit}).truncation(.{cut}).font(size: 16).lineHeight(24)\
                         .frame(width: {wide}, height: {high}).id(\"{cut}{i}\")\n"
                    )
                })
                .collect();
            format!("HStack {{\n{cells}}}\n")
        })
        .collect();
    let page = format!(
        "component Page {{ VStack {{\n{rows_of_cells}}}.foreground(#000000).background(#ffffff).direction(.{direction}) }}"
    );
    let columns = rows.iter().map(Vec::len).max().unwrap() as f64;
    let mut session = open(&page, wide * columns, high * rows.len() as f64, 1.0);
    session.update(NOW).unwrap();
    session
}

fn cell(picture: &loom_windows::Picture, left: f64, top: f64, wide: f64, high: f64) -> Vec<u32> {
    (top as u32..(top + high) as u32)
        .flat_map(|y| {
            let row = (y * picture.width()) as usize;
            picture.pixels()[row + left as usize..row + (left + wide) as usize].iter().copied()
        })
        .collect()
}

#[test]
fn an_image_that_is_cut_away_leaves_the_ellipsis() {
    const WIDE: f64 = 80.0;
    const HIGH: f64 = 72.0;
    let texts = [
        ("leftToRight", "Settings and sounds of all chats "),
        ("leftToRight", "Settings\nand sounds of all the chats "),
        ("rightToLeft", "הגדרות התראות וצלילים של הצאטים "),
        ("rightToLeft", "הגדרות\nהתראות וצלילים של הצאטים "),
    ];
    let mut wrong = Vec::new();
    for (direction, text) in texts {
        for limit in [1, 2] {
            let letters: Vec<char> = text.chars().collect();
            let between_words = |at: &usize| *at == 0 || letters[at - 1].is_whitespace();
            let places: Vec<usize> = (0..=letters.len()).filter(|at| limit == 1 || between_words(at)).collect();
            let last = places.len() - 1;
            let with = |middle: &str| -> Vec<Vec<String>> {
                let row: Vec<String> = places
                    .iter()
                    .map(|&at| {
                        let [before, after] =
                            [&letters[..at], &letters[at..]].map(|s| s.iter().collect::<String>().replace('\n', "\\n"));
                        format!("Span(\"{before}\"); {middle}; Span(\" {after}\")")
                    })
                    .collect();
                vec![row; CUTS.len()]
            };
            let image = with("Span(image: \"glyph-e003\").font(size: 8).foreground(#ff0000)");
            let letter = with("Span(\"W\")");
            let mut sessions = [&image, &letter].map(|rows| cut_cells(direction, limit, WIDE, HIGH, rows));
            for text_scale in [1.0, 1.5] {
                let [drawn, plain] = sessions.each_mut().map(|session| {
                    session.enlarge(text_scale).unwrap();
                    session.update(NOW).unwrap();
                    session.capture().unwrap()
                });
                for (row, cut) in CUTS.iter().enumerate() {
                    let shown: Vec<bool> = (0..places.len())
                        .map(|at| {
                            let column = if direction == "leftToRight" { at } else { last - at };
                            let [drawn, plain] = [&drawn, &plain]
                                .map(|p| cell(p, column as f64 * WIDE, row as f64 * HIGH, WIDE, HIGH));
                            let red = drawn.iter().any(|p| (p >> 16 & 0xff).saturating_sub(p >> 8 & 0xff) > 0x80);
                            if !red && drawn != plain {
                                wrong.push(format!(
                                    "{text:?} {limit} {cut} at {text_scale}: without its image, place {at} isn't as with a letter"
                                ));
                            }
                            red
                        })
                        .collect();
                    let runs: Vec<bool> = shown.chunk_by(|a, b| a == b).map(|run| run[0]).collect();
                    let expected: &[bool] = match *cut {
                        "end" => &[true, false],
                        "middle" => &[true, false, true],
                        _ => &[false, true],
                    };
                    if runs != expected {
                        let marks: String = shown.iter().map(|&s| if s { 'x' } else { '.' }).collect();
                        wrong.push(format!("{text:?} {limit} {cut} at {text_scale}: images at {marks}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_part_that_is_cut_away_leaves_no_mark() {
    const WIDE: f64 = 110.0;
    const HIGH: f64 = 72.0;
    let texts = [
        ("leftToRight", "Notifications and all ", "Chats", " of the sounds we have here"),
        ("rightToLeft", "הגדרות התראות וצלילים ", "שלום", " של כל הצאטים שלך עכשיו"),
    ];
    let looks = [
        ".link(\"https://a.b\")",
        ".underline()",
        ".strikethrough()",
        ".spoiler()",
        ".foreground(#ff0000)",
        ".font(size: 24)",
    ];
    let mut wrong = Vec::new();
    for (direction, before, word, after) in texts {
        for limit in [1, 2] {
            let with = |look: &str| -> Vec<Vec<String>> {
                let part = format!("Span(\"{word}\"){look}");
                let long = format!("{before}{after}").repeat(limit);
                [
                    format!("Span(\"{long}\"); {part}"),
                    format!("Span(\"{before}{before}\"); {part}; Span(\"{after}{after}\")"),
                    format!("Span(\"\"); {part}; Span(\"{long}\")"),
                ]
                .map(|spans| vec![spans])
                .to_vec()
            };
            let plain = cut_cells(direction, limit, WIDE, HIGH, &with("")).capture().unwrap();
            for look in looks {
                let mut session = cut_cells(direction, limit, WIDE, HIGH, &with(look));
                let drawn = session.capture().unwrap();
                for (row, cut) in CUTS.iter().enumerate() {
                    let [drawn, plain] = [&drawn, &plain].map(|p| cell(p, 0.0, row as f64 * HIGH, WIDE, HIGH));
                    if drawn != plain {
                        wrong.push(format!("{word} {limit} {cut} {look} is still seen"));
                    }
                    let hit = (0..HIGH as u32).step_by(4).any(|y| {
                        (0..WIDE as u32)
                            .any(|x| session.text_at(&format!("{cut}0"), f64::from(x) + 0.5, f64::from(y)) == Some(1))
                    });
                    if hit {
                        wrong.push(format!("{word} {limit} {cut} {look} is still hit"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_link_is_hit_only_where_it_is_seen() {
    const HIGH: f64 = 40.0;
    let link = "Span(\"Chats\").link(\"https://a.b\").foreground(#ff0000)";
    let rows = [
        format!("Span(\"Notifications \"); {link}"),
        format!("Span(\"All \"); {link}; Span(\" and sounds\")"),
        format!("Span(\"\"); {link}; Span(\" and notifications\")"),
    ]
    .map(|spans| vec![spans]);
    let mut wrong = Vec::new();
    let mut seen = [[false; 2]; 3];
    for wide in (24..160).map(f64::from) {
        let mut session = cut_cells("leftToRight", 1, wide, HIGH, &rows);
        let picture = session.capture().unwrap();
        for (row, cut) in CUTS.iter().enumerate() {
            let is_seen = cell(&picture, 0.0, row as f64 * HIGH, wide, HIGH)
                .iter()
                .any(|p| (p >> 16 & 0xff).saturating_sub(p >> 8 & 0xff) > 0x80);
            let is_hit = (0..wide as u32 * 2)
                .any(|x| session.text_at(&format!("{cut}0"), f64::from(x) * 0.5, HIGH / 2.0) == Some(1));
            seen[row][usize::from(is_seen)] = true;
            if is_seen != is_hit {
                wrong.push(format!("{cut} at {wide}: seen {is_seen}, hit {is_hit}"));
            }
        }
    }
    assert_eq!(seen, [[true; 2]; 3], "each is cut away at some widths only");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn eastern_letters_take_the_users_first_eastern_language() {
    let words = "\u{76f4}\u{9aa8}\u{89d2}";
    let locale = |languages: &[&str], words: &str| text_font(languages, words).unwrap().0;
    for (languages, eastern, other) in [
        (&["en-US"][..], "en-us", "en-us"),
        (&["en-US", "zh-Hans-CN"][..], "zh-hans-cn", "en-us"),
        (&["zh-Hans-CN", "en-US"][..], "zh-hans-cn", "zh-hans-cn"),
        (&["ja", "zh-Hans-CN"][..], "ja", "ja"),
        (&["en-US", "it-IT", "ko-KR", "ja"][..], "ko-kr", "en-us"),
    ] {
        assert_eq!(locale(languages, words), eastern, "eastern letters for {languages:?}");
        assert_eq!(locale(languages, "Hello"), other, "other letters for {languages:?}");
    }
    let both = ["en-US", "zh-Hans-CN"];
    for words in ["Ann \u{76f4}", "\u{304b}", "\u{d55c}", "\u{1100}", "\u{ff76}", "\u{20bb7}"] {
        assert_eq!(locale(&both, words), "zh-hans-cn", "{words}");
    }
    for words in ["\u{201c}Ann\u{201d}", "\u{0416}", "\u{0627}", "\u{1f600}"] {
        assert_eq!(locale(&both, words), "en-us", "{words}");
    }
    assert!(!locale(&[], "Hello").is_empty(), "without a list there is the regional format");

    let font = |languages: &[&str]| text_font(languages, words).unwrap().1;
    let (chinese, japanese) = (font(&["zh-Hans-CN"]), font(&["ja"]));
    println!("Chinese in {chinese}, Japanese in {japanese}, English only in {}", font(&["en-US"]));
    assert_eq!(font(&["en-US", "zh-Hans-CN"]), chinese);
    assert_eq!(font(&["zh-Hans-CN", "en-US"]), chinese);
    assert_eq!(font(&["ja", "zh-Hans-CN"]), japanese);
}
