#![cfg(windows)]

use loom_engine::ffi::{
    LOOM_ALIGN_CENTER, LOOM_ALIGN_END, LOOM_ALIGN_NATURAL, LOOM_ALIGN_START, LoomAlign, LoomFont, LoomRun, LoomString,
    LoomText, LoomTextSize,
};
use loom_windows::{Session, Texts, compare_near};

const NOW: f64 = 1_750_000_000.0;

const TEXTS: [&str; 10] = [
    r#"Text("W")"#,
    r#"Text("Settings")"#,
    r#"Text("הגדרות")"#,
    r#"Text("12345")"#,
    r#"Text("Save all   ")"#,
    r#"Text("הגדרות   ")"#,
    r#"Text("Notifications and sounds").lineLimit(1)"#,
    r#"Text("Notifications and sounds").lineLimit(1).truncation(.middle)"#,
    r#"Text("Notifications and sounds of all chats").lineLimit(2)"#,
    r#"Text { Span("go to "); Span("site").link("https://a.b"); Span(" now") }"#,
];

fn resized(page: &str, height: f64, widths: &[f64], scale: f64) -> Session {
    let mut session = Session::open(page, widths[0], height, scale).unwrap();
    session.update(NOW).unwrap();
    for &width in &widths[1..] {
        session.resize(width, height).unwrap();
        session.update(NOW).unwrap();
    }
    session
}

#[test]
fn texts_that_were_resized_look_as_those_that_open_at_their_width() {
    let mut texts = String::new();
    let mut names = Vec::new();
    for text in TEXTS {
        for align in ["leading", "center", "trailing", "natural"] {
            let name = format!("text {}", names.len());
            let look = format!(".font(size: 14).foreground(#000000).textAlign(.{align}).fillWidth().frame(height: 60)");
            texts += &format!("{text}{look}.id(\"{name}\")\n");
            names.push(name);
        }
    }
    let runs = |session: &Session, width: f64| -> Vec<(usize, f64, Option<u32>)> {
        let places = (0..names.len()).flat_map(|i| (0..width as u32 / 2).map(move |x| (i, f64::from(x) * 2.0)));
        places.map(|(i, x)| (i, x, session.text_at(&names[i], x, 25.0))).collect()
    };
    for direction in ["leftToRight", "rightToLeft"] {
        let page = format!(
            "// converted\ncomponent Page {{\nVStack(spacing: 0) {{\n{texts}}}.background(#ffffff).direction(.{direction})\n}}"
        );
        for scale in [1.0, 1.5] {
            for widths in [&[5.0, 70.0, 131.0, 240.0][..], &[240.0, 131.0, 96.0, 70.0]] {
                let [mut changed, mut fresh] =
                    [widths, &widths[3..]].map(|widths| resized(&page, 2400.0, widths, scale));
                let place = format!("{direction} at {scale}, {widths:?}");
                let [found, expected] = [&changed, &fresh].map(|session| runs(session, widths[3]));
                assert!(expected.iter().any(|run| run.2 == Some(1)), "no link, {place}");
                assert_eq!(found.iter().zip(&expected).find(|(a, b)| a != b), None, "{place}");
                let other = compare_near(&changed.capture().unwrap(), &fresh.capture().unwrap(), 0).map(|d| d.pixels);
                assert_eq!(other, None, "{place}");
            }
        }
    }
}

fn size_of(texts: &Texts, layout: u64, text: &str, width: f64, max_lines: u32, side: (LoomAlign, bool)) -> [f64; 6] {
    let string = |text: &str| LoomString { data: text.as_ptr().cast(), size: text.len() };
    let mut run = unsafe { std::mem::zeroed::<LoomRun>() };
    run.text = string(text);
    run.font = LoomFont { family: string(""), size: 14.0, weight: 400, flags: 0 };
    let mut asked = unsafe { std::mem::zeroed::<LoomText>() };
    asked.layout = layout;
    asked.max_width = width;
    asked.runs = &raw const run;
    asked.run_count = 1;
    asked.max_lines = max_lines;
    (asked.align, asked.right_to_left) = side;
    let mut size = LoomTextSize { width: 0.0, height: 0.0, baseline: 0.0, last_baseline: 0.0, lines: 0, line_end: 0.0 };
    let app = texts.app();
    unsafe { app.measure_text.unwrap()(app.context, &raw const asked, &raw mut size) };
    [size.width, size.height, size.baseline, size.last_baseline, f64::from(size.lines), size.line_end]
}

#[test]
fn a_text_that_was_resized_measures_as_one_that_opens_at_its_width() {
    let texts = Texts::open().unwrap();
    let mut layout = 0;
    for text in
        ["W", "Settings", "הגדרות", "Save all   ", "Notifications and sounds of all chats", "One\nTwo", "Settings\n"]
    {
        for align in [LOOM_ALIGN_START, LOOM_ALIGN_CENTER, LOOM_ALIGN_END, LOOM_ALIGN_NATURAL] {
            for right_to_left in [false, true] {
                for max_lines in [0, 1, 2] {
                    for widths in [
                        &[5.0, 40.0, 70.0, 131.0, 400.0, f64::INFINITY][..],
                        &[f64::INFINITY, 400.0, 131.0, 70.0, 40.0, 5.0],
                    ] {
                        layout += 1;
                        let resized = layout;
                        for &width in widths {
                            layout += 1;
                            let side = (align, right_to_left);
                            assert_eq!(
                                size_of(&texts, resized, text, width, max_lines, side),
                                size_of(&texts, layout, text, width, max_lines, side),
                                "{text:?} at {width}, {max_lines} lines, aligned {align}, {right_to_left}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_window_that_grows_makes_no_layout_for_a_line_that_has_room() {
    let page = r#"// converted
component Page {
    VStack(spacing: 2) {
        for i in range(20) { Text("Setting \(i)").fillWidth() }
        Text("A text that is too long for one line at any of these widths, and wraps at each of them anew")
    }
}"#;
    for scale in [1.0, 1.5] {
        assert_eq!(resized(page, 600.0, &[200.0], scale).text_count(), 21);
        assert_eq!(resized(page, 600.0, &[200.0, 210.0, 220.0, 230.0], scale).text_count(), 24, "growing at {scale}");
    }
}
