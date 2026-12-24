#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};

use loom_engine::ffi::{LOOM_VALUE_BOOL, LOOM_VALUE_INT, LoomRect, LoomValue, LoomValueAs};
use loom_windows::{
    Controls, Difference, Material, MaterialShape, Picture, Restyle, Session, ThemeColor, compare_near,
    software_adapter,
};

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 640.0;
const SCALES: [f64; 4] = [1.0, 1.25, 1.5, 2.0];
const NOW: f64 = 1_750_000_000.0;
const TOLERANCE: u8 = 2;
const SOFTWARE_EDGE_TOLERANCE: u8 = 12;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn pages(folder: &str) -> Vec<PathBuf> {
    let mut pages: Vec<PathBuf> = fs::read_dir(root().join("tests/drawing").join(folder))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "loom"))
        .collect();
    pages.sort();
    pages
}

fn open(source: &str, width: f64, height: f64, scale: f64) -> Result<Session, String> {
    loom_windows::image_folder(&root().join("tests/drawing/images"));
    Session::open(source, width, height, scale)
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

type Compare = fn(&Picture, &Picture, u8) -> Option<Difference>;

const ROTATED_GRADIENT_TOLERANCE: u8 = 4;
const HAIRLINE_TOLERANCE: u8 = 24;

fn check(session: &mut Session, name: &str, failures: &mut Vec<String>) {
    check_with(session, name, compare_near, TOLERANCE, failures);
}

fn check_with(session: &mut Session, name: &str, compare: Compare, tolerance: u8, failures: &mut Vec<String>) {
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
    if let Some(difference) = compare(&drawn, &reference, tolerance) {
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

fn draw_pages(folder: &str, compare: Compare, tolerance: u8) {
    draw_prepared_pages(folder, "", compare, tolerance, |_| {});
}

fn draw_prepared_pages(folder: &str, suffix: &str, compare: Compare, tolerance: u8, prepare: fn(&mut Session)) {
    let mut failures = Vec::new();
    for page in pages(folder) {
        let source = fs::read_to_string(&page).unwrap();
        let stem = page.file_stem().unwrap().to_string_lossy().into_owned();
        for scale in SCALES {
            let name = format!("{stem}{suffix}@{scale}");
            let mut session = open(&source, WIDTH, HEIGHT, scale).unwrap_or_else(|e| panic!("{name}: {e}"));
            prepare(&mut session);
            check_with(&mut session, &name, compare, tolerance, &mut failures);
            session.check_against_fresh().unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn pictures_match_the_reference_within_a_pixel() {
    draw_pages("pages", compare_near, TOLERANCE);
}

#[test]
fn edges_the_compositor_draws_match_the_reference_within_a_pixel() {
    draw_pages("edges", compare_near, TOLERANCE);
}

#[test]
fn a_dashed_border_leaves_gaps_from_where_its_phase_says() {
    let source = r##"ZStack(alignment: .topLeading) {
    Rect().fill("#ffffff").frame(width: 100, height: 40)
    Rect().frame(width: 100, height: 40).border("#000000", width: 4).dash(DASH)
}
"##;
    for (dash, starts) in [("[10, 6]", [2, 18, 34, 50]), (r#"["pattern": [10, 6], "phase": 5]"#, [13, 29, 45, 61])] {
        let mut session = open(&source.replace("DASH", dash), 100.0, 40.0, 1.0).unwrap();
        for (picture, name) in [(session.capture().unwrap(), "compositor"), (session.reference().unwrap(), "reference")]
        {
            let dark = |x: usize| picture.pixels()[2 * picture.width() as usize + x].to_le_bytes()[0] < 128;
            for start in starts {
                assert!(dark(start + 1) && dark(start + 8), "the {name} draws no dash of {dash} at {start}");
                assert!(!dark(start + 11) && !dark(start + 14), "the {name} leaves no gap of {dash} after {start}");
            }
        }
    }
}

#[test]
fn dashes_start_after_the_top_left_corner_from_right_to_left_too() {
    let source = r##"Rect().frame(width: 100, height: 40).fill("#eeeeee").cornerRadius(CORNERS).border("#5c6bc0", width: 4).dash(["pattern": [10, 6], "phase": 5]).layoutDirection(.DIRECTION)"##;
    let page = |corners: &str, direction: &str| source.replace("CORNERS", corners).replace("DIRECTION", direction);
    let mut failures = Vec::new();
    for scale in SCALES {
        let corners = "topLeading: 16, topTrailing: 4, bottomLeading: 10, bottomTrailing: 0";
        let mut right_to_left = open(&page(corners, "rightToLeft"), 100.0, 40.0, scale).unwrap();
        let name = format!("dashes-right-to-left@{scale}");
        check_with(&mut right_to_left, &name, compare_near, edge_tolerance(TOLERANCE), &mut failures);
        let swapped = "topLeading: 4, topTrailing: 16, bottomLeading: 0, bottomTrailing: 10";
        let mut left_to_right = open(&page(swapped, "leftToRight"), 100.0, 40.0, scale).unwrap();
        assert!(right_to_left.capture().unwrap().pixels() == left_to_right.capture().unwrap().pixels(), "{name}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn hairlines_the_compositor_draws_are_within_24_of_the_reference() {
    draw_pages("hairlines", compare_near, HAIRLINE_TOLERANCE);
}

const MATERIAL_TOLERANCE: u8 = 8;
const GLASS: u32 = 0xff2080f0;
const FROST: Material = Material { name: "frost", shape: MaterialShape::Blurred, color: 0x66ffffff, blur: 6.0 };

fn glass(session: &mut Session) {
    session.set_theme(&[ThemeColor { name: "glass", color: GLASS, material: FROST.name }]).unwrap();
    if let Some(scroll) = session.scroll_index(0) {
        session.scroll_to(scroll, 100.0).unwrap();
    }
}

#[test]
fn materials_the_compositor_draws_are_within_8_of_the_reference() {
    draw_prepared_pages("materials", "", compare_near, edge_tolerance(MATERIAL_TOLERANCE), |session| {
        session.set_materials(&[FROST]).unwrap();
        glass(session);
    });
}

#[test]
fn materials_off_draw_their_fallback_within_a_pixel() {
    draw_prepared_pages("materials", ".fallback", compare_near, TOLERANCE, glass);
}

#[test]
fn a_moving_shadow_stays_out_from_under_its_material() {
    let source = r##"state on = false
ZStack(alignment: .topLeading) {
    VStack(spacing: 0) { for n in range(14) key n { Rect().frame(width: 320, height: 16).fill(n % 2 == 0 ? "#e53935" : "#ffffff") } }
    VStack(spacing: 28, alignment: .leading) {
        Rect().frame(width: on ? 240 : 120, height: 52).background(.glass).cornerRadius(on ? 4 : 24).shadow(radius: on ? 16 : 4, y: on ? 8 : 2).animation(duration: 1, curve: "linear")
        Rect().frame(width: 120, height: 52).background(.glass).cornerRadius(topLeading: on ? 24 : 0, topTrailing: 4, bottomLeading: 4, bottomTrailing: 4).shadow(radius: on ? 3 : 16, opacity: 0.5).animation(duration: 1, curve: "linear")
    }.padding(20)
}.padding(8)
"##;
    let mut failures = Vec::new();
    for scale in [1.0, 1.5] {
        let mut session = open(source, WIDTH, HEIGHT, scale).unwrap();
        session.set_materials(&[FROST]).unwrap();
        glass(&mut session);
        session.update(NOW).unwrap();
        session.set("on", &boolean(true)).unwrap();
        session.update(NOW + 1.0).unwrap();
        for moment in [0.0, 0.25, 0.5, 0.9, 1.5] {
            if moment > 1.0 {
                session.update(NOW + 1.0 + moment).unwrap();
            }
            session.seek(NOW + 1.0 + moment).unwrap();
            session.check_against_fresh().unwrap_or_else(|e| panic!("moving shadow@{scale}+{moment}: {e}"));
            let name = format!("moving shadow@{scale}+{moment}");
            check_with(&mut session, &name, compare_near, edge_tolerance(MATERIAL_TOLERANCE), &mut failures);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const MOTION_TOLERANCE: u8 = 3;
const FUZZED_MOTION_TOLERANCE: u8 = 4;
const MOMENTS: [f64; 9] = [0.0, 0.02, 0.06, 0.12, 0.2, 0.3, 0.45, 0.7, 3.0];

#[test]
fn animations_play_as_the_reference_draws_them_at_each_moment() {
    let mut failures = Vec::new();
    for page in pages("motion") {
        let source = fs::read_to_string(&page).unwrap();
        let stem = page.file_stem().unwrap().to_string_lossy().into_owned();
        for scale in [1.0, 1.5] {
            let mut session = open(&source, WIDTH, HEIGHT, scale).unwrap_or_else(|e| panic!("{stem}@{scale}: {e}"));
            session.update(NOW).unwrap();
            session.set("on", &boolean(true)).unwrap();
            session.update(NOW + 1.0).unwrap();
            session.check_against_fresh().unwrap_or_else(|e| panic!("{stem}@{scale}: {e}"));
            for moment in MOMENTS {
                if moment == MOMENTS[MOMENTS.len() - 1] {
                    session.update(NOW + 1.0 + moment).unwrap();
                }
                session.seek(NOW + 1.0 + moment).unwrap();
                check_with(
                    &mut session,
                    &format!("{stem}@{scale}+{moment}"),
                    compare_near,
                    MOTION_TOLERANCE,
                    &mut failures,
                );
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn turned_and_blurred_items_match_the_reference() {
    let source = fs::read_to_string(root().join("tests/drawing/edges/turned.loom")).unwrap();
    let turns: [(u32, Restyle); 4] = [
        (1, Restyle { tilt_y: 40.0, perspective: 200.0, ..Restyle::default() }),
        (2, Restyle { tilt_x: 30.0, perspective: 150.0, ..Restyle::default() }),
        (3, Restyle { blur: 3.0, ..Restyle::default() }),
        (6, Restyle { tilt_y: 120.0, perspective: 300.0, hides_back: true, ..Restyle::default() }),
    ];
    let mut failures = Vec::new();
    for scale in SCALES {
        let mut session = open(&source, WIDTH, HEIGHT, scale).unwrap();
        assert_eq!(session.item_count(), 7);
        for (index, restyle) in &turns {
            session.restyle(*index, restyle).unwrap();
            session.check_against_fresh().unwrap_or_else(|e| panic!("turned@{scale}: {e}"));
        }
        check_with(&mut session, &format!("turned@{scale}"), compare_near, edge_tolerance(TOLERANCE), &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn mirrored_items_match_the_reference_and_their_own_mirror() {
    let source = fs::read_to_string(root().join("tests/drawing/edges/mirrored.loom")).unwrap();
    let mut failures = Vec::new();
    for scale in SCALES {
        let mut session = open(&source, WIDTH, HEIGHT, scale).unwrap();
        assert_eq!(session.item_count(), 6);
        let before = session.capture().unwrap();
        session.restyle(1, &Restyle { mirrored: true, ..Restyle::default() }).unwrap();
        session.check_against_fresh().unwrap_or_else(|e| panic!("mirrored@{scale}: {e}"));
        let name = format!("mirrored@{scale}");
        check_with(&mut session, &name, compare_near, edge_tolerance(TOLERANCE), &mut failures);
        let after = session.capture().unwrap();
        let (left, top, size) = ((40.0 * scale) as usize, (40.0 * scale) as usize, (60.0 * scale) as usize);
        let width = before.width() as usize;
        let near = |a: u32, b: u32| (0..4).all(|c| ((a >> (8 * c)) & 255).abs_diff((b >> (8 * c)) & 255) <= 2);
        let unlike = (top..top + (40.0 * scale) as usize)
            .flat_map(|y| (0..size).map(move |x| (y, x)))
            .filter(|&(y, x)| {
                !near(after.pixels()[y * width + left + x], before.pixels()[y * width + left + size - 1 - x])
            })
            .count();
        if unlike > 0 {
            failures.push(format!("{name}: {unlike} pixels aren't the mirror of the unmirrored item"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn edge_tolerance(tolerance: u8) -> u8 {
    if software_adapter() { tolerance.max(SOFTWARE_EDGE_TOLERANCE) } else { tolerance }
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

#[test]
fn fuzzed_changes_leave_the_tree_a_fresh_renderer_builds() {
    let source = fs::read_to_string(root().join("tests/drawing/fuzz/fuzz.loom")).unwrap();
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let mut failures = Vec::new();
    for scale in [1.0, 1.5] {
        let mut session = open(&source, WIDTH, HEIGHT, scale).unwrap();
        for step in 0..300 {
            let (name, value) = match random.below(5) {
                0 => ("a", boolean(random.below(2) == 1)),
                1 => ("b", boolean(random.below(2) == 1)),
                2 => ("c", boolean(random.below(2) == 1)),
                3 => ("n", integer(random.below(6) as i64)),
                _ => ("k", integer(random.below(4) as i64)),
            };
            session.set(name, &value).unwrap();
            session.update(NOW + step as f64 + 1.0).unwrap();
            session.check_against_fresh().unwrap_or_else(|e| panic!("fuzz@{scale}, step {step}, {name}: {e}"));
            if step % 60 == 59 {
                check_with(
                    &mut session,
                    &format!("fuzz@{scale}.{step}"),
                    compare_near,
                    edge_tolerance(ROTATED_GRADIENT_TOLERANCE),
                    &mut failures,
                );
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn fuzzed_changes_to_moving_items_leave_the_tree_a_fresh_renderer_builds() {
    let source = fs::read_to_string(root().join("tests/drawing/fuzz/moving.loom")).unwrap();
    let mut failures = Vec::new();
    fuzz_moving_items(&source, |session, name| {
        check_with(session, name, compare_near, FUZZED_MOTION_TOLERANCE, &mut failures);
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn fuzzed_changes_to_moving_texts_from_right_to_left_leave_the_tree_a_fresh_renderer_builds() {
    let source = fs::read_to_string(root().join("tests/drawing/fuzz/moving.loom")).unwrap();
    let texts = r##"
    Text(a ? "On" : "Switched off").background(b ? "#ffcc80" : "#00000000").animation(0.3)
    Text { Span(c ? "Hidden for a while" : "Hidden").spoiler() }.animation(0.4)
}.padding(8).layoutDirection(.rightToLeft)
"##;
    let page = source.trim_end().strip_suffix("\n}.padding(8)").unwrap().to_owned() + texts;
    fuzz_moving_items(&page, |_, _| {});
}

fn fuzz_moving_items(source: &str, mut look: impl FnMut(&mut Session, &str)) {
    let mut random = Random(0x2545_f491_4f6c_dd1d);
    for scale in [1.0, 1.5] {
        let mut session = open(source, WIDTH, HEIGHT, scale).unwrap();
        let mut now = NOW;
        for step in 0..200 {
            let (name, value) = match random.below(5) {
                0 => ("a", boolean(random.below(2) == 1)),
                1 => ("b", boolean(random.below(2) == 1)),
                2 => ("c", boolean(random.below(2) == 1)),
                3 => ("n", integer(random.below(5) as i64)),
                _ => ("k", integer(random.below(4) as i64)),
            };
            session.set(name, &value).unwrap();
            now += [0.0, 0.016, 0.05, 0.12, 0.3, 0.8][random.below(6) as usize];
            session.update(now).unwrap();
            session.check_against_fresh().unwrap_or_else(|e| panic!("moving@{scale}, step {step}, {name}: {e}"));
            if step % 25 == 24 {
                look(&mut session, &format!("moving@{scale}.{step}"));
            }
        }
    }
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
        let mut session = open(&source, WIDTH, HEIGHT, scale).unwrap();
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
    let mut session = open(&source, WIDTH, HEIGHT, 1.0).unwrap();
    let visuals = session.visual_count();
    let brushes = session.brush_count();
    assert!(visuals > 10 && brushes > 5, "{visuals} visuals and {brushes} brushes");
    session.set("rows", &integer(0)).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert!(session.visual_count() < visuals);
    assert!(session.brush_count() < brushes);
}

#[test]
fn groups_that_draw_nothing_get_no_visual() {
    let source = fs::read_to_string(root().join("tests/drawing/pages/rectangles.loom")).unwrap();
    let session = open(&source, WIDTH, HEIGHT, 1.0).unwrap();
    let items = session.item_count();
    let visuals = session.visual_count();
    assert!(visuals + 3 <= items, "{visuals} visuals for {items} items");
}

#[test]
fn each_image_is_one_surface_whatever_its_fit_and_tint() {
    let source = r##"
title "Shared"
VStack {
    HStack {
        Image("photo").frame(width: 30, height: 30)
        Image("photo").frame(width: 30, height: 30).contentMode("fill")
        Image("photo").frame(width: 40, height: 20).contentMode("fill")
        Image("icon").foreground("#e53935")
        Image("icon").foreground("#1e88e5")
        Image("icon").foreground("#e53935")
    }
    if !gone {
        Image("glass")
    }
}
state gone = false
"##;
    let mut session = open(source, WIDTH, HEIGHT, 1.0).unwrap();
    assert_eq!(session.surface_count(), 3);
    let brushes = session.brush_count();
    session.set("gone", &boolean(true)).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert_eq!(session.surface_count(), 2);
    assert!(session.brush_count() < brushes);
}

#[test]
fn texts_match_the_reference_within_a_pixel() {
    draw_pages("text", compare_near, TOLERANCE);
}

#[test]
fn texts_in_color_surfaces_match_the_reference_within_a_pixel() {
    loom_windows::set_text_way(loom_windows::TextWay::Color);
    draw_pages("text", compare_near, TOLERANCE);
}

#[test]
fn natural_texts_go_to_the_side_they_start_from() {
    let draw = |text: &str, align: &str| {
        let source = format!("Text(\"{text}\").textAlign(.{align}).frame(width: 200, height: 60)");
        open(&source, 200.0, 60.0, 1.0).unwrap().capture().unwrap()
    };
    for (text, side) in [("English", "leading"), ("12:30", "leading"), ("עברית", "trailing"), ("12 עברית", "trailing")]
    {
        let same = draw(text, "natural").pixels() == draw(text, side).pixels();
        assert!(same, "{text} isn't drawn as {side}");
    }
    let wrapped = draw("הודעות חדשות יופיעו גם כאשר היישום סגור", "natural");
    let inked = |rows: std::ops::Range<usize>| {
        let blank = wrapped.pixels()[0];
        let row = |y: usize| wrapped.pixels()[y * 200..(y + 1) * 200].iter().rposition(|&pixel| pixel != blank);
        rows.filter_map(row).max().unwrap()
    };
    assert!(inked(0..30) > 194 && inked(30..60) > 194, "a line starts at {} or {}", inked(0..30), inked(30..60));
}

#[test]
fn a_color_fading_in_from_clear_is_never_darker_than_itself() {
    let page = "state on = false\nZStack {\n    Rect().fill(\"#ffffff\").frame(width: 100, height: 100)\n    Rect().frame(width: 50, height: 50).background(on ? \"#336699\" : .clear).colorAnimation(duration: 1)\n}\n";
    let mut session = open(page, 100.0, 100.0, 1.0).unwrap();
    session.update(NOW).unwrap();
    session.set("on", &boolean(true)).unwrap();
    session.update(NOW + 1.0).unwrap();
    session.seek(NOW + 1.5).unwrap();
    for (picture, name) in [(session.capture().unwrap(), "compositor"), (session.reference().unwrap(), "reference")] {
        let [blue, green, red, _] = picture.pixels()[50 * picture.width() as usize + 50].to_le_bytes();
        let share = |drawn: u8, shade: u8| f64::from(255 - drawn) / f64::from(255 - shade);
        let shares = [share(red, 0x33), share(green, 0x66), share(blue, 0x99)];
        assert!(shares[0] > 0.1 && shares[0] < 0.9, "the {name} is not halfway: {shares:?}");
        assert!(shares.iter().all(|s| (s - shares[0]).abs() < 0.04), "the {name} mixes in another color: {shares:?}");
    }
}

#[test]
fn a_leaving_item_stays_gone_between_the_end_of_its_animation_and_the_next_update() {
    let page = |on: bool| {
        format!(
            "state on = {on}\nZStack {{\n    Rect().fill(\"#ffffff\").frame(width: 100, height: 100)\n    if !on {{\n        Rect().fill(\"#ff0000\").frame(width: 50, height: 50).transition(\"slideTopFade@20/0.2/easeOut|slideTopFade@20/0.2/easeOut\")\n    }}\n}}\n"
        )
    };
    let mut gone = open(&page(true), 100.0, 100.0, 1.0).unwrap();
    gone.update(NOW).unwrap();
    let empty = gone.capture().unwrap();
    let mut session = open(&page(false), 100.0, 100.0, 1.0).unwrap();
    session.update(NOW).unwrap();
    session.set("on", &boolean(true)).unwrap();
    session.update(NOW + 1.0).unwrap();
    session.seek(NOW + 1.5).unwrap();
    let drawn = session.capture().unwrap();
    let reference = session.reference().unwrap();
    assert!(compare_near(&drawn, &empty, TOLERANCE).is_none(), "the compositor shows the item again");
    assert!(compare_near(&reference, &empty, TOLERANCE).is_none(), "the reference shows the item again");
}

const REORDERED: &str = r##"state rows = range(40)
ScrollView {
    VStack(spacing: 0) {
        for r in rows key r {
            HStack {
                Rect().fill(r % 2 == 0 ? "#3366cc" : "#cc6633").frame(width: 40, height: 40)
                Text("row \(r)")
                Spacer()
            }.frame(height: 60).padding(h: 10, v: 0)
        }.onMove { rows.move(from: from, to: to) }
    }.background("#ffffff")
}.background("#eeeeee")
"##;

fn press(session: &mut Session, action: u32, y: f64, time: f64) {
    use loom_engine::ffi::{LOOM_BUTTON_LEFT, LOOM_POINTER_MOUSE, LoomPoint, LoomPointer};
    let pointer = LoomPointer {
        action,
        kind: LOOM_POINTER_MOUSE,
        id: 1,
        button: LOOM_BUTTON_LEFT,
        modifiers: 0,
        clicks: 1,
        position: LoomPoint { x: 120.0, y },
        wheel: LoomPoint { x: 0.0, y: 0.0 },
        phase: 0,
        momentum: false,
        precise: false,
        taken: false,
        amount: 0.0,
        time,
    };
    session.point(&pointer).unwrap();
    session.update(time).unwrap();
}

struct Reordered {
    name: &'static str,
    source: String,
    from: f64,
    to: f64,
    scrolls: bool,
}

fn reordered() -> [Reordered; 3] {
    let still = REORDERED.replace("range(40)", "range(8)").replace("ScrollView {", "VStack {");
    let headed = REORDERED.replace(
        "        for r in rows",
        "        Rect().fill(\"#33aa55\").frame(width: 300, height: 100).sticky()\n        for r in rows",
    );
    [
        Reordered { name: "lifted", source: REORDERED.to_string(), from: 90.0, to: 155.0, scrolls: true },
        Reordered { name: "lifted-still", source: still, from: 90.0, to: 155.0, scrolls: false },
        Reordered { name: "lifted-headed", source: headed, from: 190.0, to: 70.0, scrolls: true },
    ]
}

#[test]
fn a_lifted_row_is_drawn_where_the_reference_draws_it() {
    use loom_engine::ffi::{LOOM_POINTER_DOWN, LOOM_POINTER_MOVE, LOOM_POINTER_UP};
    let mut failures = Vec::new();
    for Reordered { name, source, from, to, scrolls } in reordered() {
        for scale in [1.0, 1.5] {
            let name = format!("{name}@{scale}");
            let mut session = open(&source, WIDTH, HEIGHT, scale).unwrap();
            let mut unlifted = open(&source, WIDTH, HEIGHT, scale).unwrap();
            let mut look = |session: &mut Session, name: &str, lifted: bool, now: f64| {
                for session in [&mut *session, &mut unlifted] {
                    if scrolls && now > NOW + 2.0 {
                        let list = session.scroll_index(0).unwrap();
                        session.scroll_to(list, 100.0).unwrap();
                    }
                    session.update(now).unwrap();
                    session.seek(now).unwrap();
                }
                check(session, name, &mut failures);
                session.check_against_fresh().unwrap_or_else(|e| panic!("{name}: {e}"));
                if lifted {
                    let (lifted, unlifted) = (session.reference().unwrap(), unlifted.reference().unwrap());
                    assert!(compare_near(&lifted, &unlifted, TOLERANCE).is_some(), "{name}: no row is lifted");
                }
            };
            session.update(NOW).unwrap();
            press(&mut session, LOOM_POINTER_DOWN, from, NOW + 0.1);
            press(&mut session, LOOM_POINTER_MOVE, from + (to - from).signum() * 10.0, NOW + 0.2);
            press(&mut session, LOOM_POINTER_MOVE, to, NOW + 0.3);
            look(&mut session, &name, true, NOW + 2.0);
            look(&mut session, &format!("{name}+scrolled"), true, NOW + 2.1);
            press(&mut session, LOOM_POINTER_UP, to, NOW + 2.2);
            look(&mut session, &format!("{name}+dropped"), false, NOW + 4.0);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_lifted_row_takes_its_material_and_shadow_along() {
    use loom_engine::ffi::{LOOM_POINTER_DOWN, LOOM_POINTER_MOVE, LOOM_POINTER_UP};
    let source = r##"state rows = range(12)
ZStack(alignment: .topLeading) {
    VStack(spacing: 0) { for n in range(30) key n { Rect().frame(width: 320, height: 16).fill(n % 2 == 0 ? "#e58880" : "#ffffff") } }
    ScrollView {
        VStack(spacing: 12) {
            for r in rows key r {
                Rect().frame(width: 200, height: 48).background(r == 2 ? "#f0c040" : .glass).cornerRadius(r % 3 * 8)
            }.onMove { rows.move(from: from, to: to) }
        }.padding(20)
    }
}
"##;
    let mut failures = Vec::new();
    for scale in [1.0, 1.5] {
        let mut session = open(source, WIDTH, HEIGHT, scale).unwrap();
        session.set_materials(&[FROST]).unwrap();
        session.set_theme(&[ThemeColor { name: "glass", color: GLASS, material: FROST.name }]).unwrap();
        session.update(NOW).unwrap();
        let still = session.reference().unwrap();
        let mut look = |session: &mut Session, name: &str, now: f64| {
            session.update(now).unwrap();
            session.seek(now).unwrap();
            let name = format!("lifted material {name}@{scale}");
            check_with(session, &name, compare_near, edge_tolerance(MATERIAL_TOLERANCE), &mut failures);
            session.check_against_fresh().unwrap_or_else(|e| panic!("{name}: {e}"));
        };
        press(&mut session, LOOM_POINTER_DOWN, 100.0, NOW + 0.1);
        press(&mut session, LOOM_POINTER_MOVE, 110.0, NOW + 0.2);
        press(&mut session, LOOM_POINTER_MOVE, 135.0, NOW + 0.3);
        look(&mut session, "over a color", NOW + 2.0);
        assert!(compare_near(&session.reference().unwrap(), &still, 60).is_some(), "no row is lifted");
        press(&mut session, LOOM_POINTER_MOVE, 195.0, NOW + 2.1);
        look(&mut session, "over a material", NOW + 4.0);
        press(&mut session, LOOM_POINTER_UP, 195.0, NOW + 4.1);
        look(&mut session, "landing", NOW + 4.2);
        look(&mut session, "dropped", NOW + 6.0);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const GLIDING_TEXTS: &str = r##"state step = 0
let words = ["OHO", "HOHOHOHOHOHOHOHOHOH", "HOOOOOOH"]
VStack(alignment: .leading, spacing: 0) {
    Text(words[step]).animation(duration: 1, curve: "linear").frame(height: 40)
    Text(words[step]).padding(8).background("#ddeeff").cornerRadius(6).animation(duration: 1, curve: "linear").frame(height: 40)
    Text("HOH").textAlign(.center).frame(width: [100, 280, 160][step], height: 40).animation(duration: 1, curve: "linear")
    VStack { Text(words[step]).animation(duration: 1, curve: "linear") }.frame(width: 340, height: 40)
}.frame(width: 340, height: 160, alignment: .topLeading).background("#ffffff").layoutDirection(.leftToRight)
"##;

const GLIDING_CONTROLS: &str = r##"state step = 0
state level = 0.5
state on = true
VStack(alignment: .leading, spacing: 0) {
    Slider(value: $level).frame(width: [100, 280, 160][step], height: 40).animation(duration: 1, curve: "linear")
    Toggle(isOn: $on).frame(width: [100, 280, 160][step], height: 40).animation(duration: 1, curve: "linear")
}.frame(width: 340, height: 80, alignment: .topLeading).background("#ffffff").layoutDirection(.leftToRight)
"##;

fn dark_across(picture: &Picture, rows: std::ops::Range<u32>) -> (u32, u32) {
    let dark =
        |x: &u32| rows.clone().any(|y| (picture.pixels()[(y * picture.width() + x) as usize] >> 16) as u8 <= 150);
    (0..picture.width()).find(dark).zip((0..picture.width()).rev().find(dark)).expect("nothing is drawn")
}

fn glide_both_ways(source: &str, rows: u32, prepare: fn(&mut Session), check: fn(&mut Session)) {
    for scale in [1.0, 1.5] {
        let mut sessions = [".leftToRight", ".rightToLeft"].map(|direction| {
            let mut session =
                open(&source.replace(".leftToRight", direction), 340.0, f64::from(rows) * 40.0, scale).unwrap();
            prepare(&mut session);
            session.update(NOW).unwrap();
            session
        });
        for (step, since) in [(1, 1.0), (2, 1.6)] {
            for session in &mut sessions {
                session.set("step", &integer(step)).unwrap();
                session.update(NOW + since).unwrap();
                check(session);
            }
            for moment in if step == 1 { vec![0.0, 0.25, 0.5, 0.59] } else { vec![0.0, 0.3, 0.8, 1.5] } {
                let pictures = sessions.each_mut().map(|session| {
                    if moment > 1.0 {
                        session.update(NOW + since + moment).unwrap();
                        check(session);
                    }
                    session.seek(NOW + since + moment).unwrap();
                    session.capture().unwrap()
                });
                for row in 0..rows {
                    let at = |row: u32| (f64::from(row) * 40.0 * scale) as u32;
                    let [(left, right), (turned_left, turned_right)] =
                        pictures.each_ref().map(|picture| dark_across(picture, at(row)..at(row + 1)));
                    let last = pictures[0].width() - 1;
                    assert!(
                        left.abs_diff(last - turned_right) <= 1 && right.abs_diff(last - turned_left) <= 1,
                        "row {row} at {moment} s of step {step}, scale {scale}: \
                         {left} to {right}, but {turned_left} to {turned_right} from right to left"
                    );
                }
            }
        }
    }
}

#[test]
fn texts_keep_to_their_leading_edge_while_their_width_glides() {
    glide_both_ways(GLIDING_TEXTS, 4, |_| {}, |session| session.check_against_fresh().unwrap());
}

#[test]
fn controls_keep_to_their_leading_edge_while_their_width_glides() {
    glide_both_ways(GLIDING_CONTROLS, 2, |session| session.set_controls(Controls::default()).unwrap(), |_| {});
}

#[test]
fn a_path_stays_where_it_is_while_its_width_glides() {
    let source = r##"state step = 0
VStack(alignment: .leading, spacing: 0) {
    Rect("M0 0 L40 0 L20 30 Z").frame(width: [100, 280][step], height: 30).fill("#000000").animation(duration: 1, curve: "linear")
}.frame(width: 340, height: 40, alignment: .topLeading).background("#ffffff").layoutDirection(.leftToRight)
"##;
    let flipped = source.replace(".animation", ".flipsForRightToLeft().animation");
    for (page, direction) in [(source, ".leftToRight"), (source, ".rightToLeft"), (&flipped, ".rightToLeft")] {
        let mut session = open(&page.replace(".leftToRight", direction), 340.0, 40.0, 1.5).unwrap();
        session.update(NOW).unwrap();
        session.set("step", &integer(1)).unwrap();
        session.update(NOW + 1.0).unwrap();
        session.check_against_fresh().unwrap();
        let places = [0.0, 0.3, 0.7, 1.5].map(|moment| {
            if moment > 1.0 {
                session.update(NOW + 1.0 + moment).unwrap();
            }
            session.seek(NOW + 1.0 + moment).unwrap();
            dark_across(&session.capture().unwrap(), 0..45)
        });
        assert!(
            places.iter().all(|place| place.0.abs_diff(places[3].0) <= 1 && place.1.abs_diff(places[3].1) <= 1),
            "{direction}, flipped {}: {places:?}",
            page == flipped
        );
    }
}

#[test]
fn a_part_with_its_own_direction_stands_still_while_its_width_glides() {
    let source = r##"state step = 0
let words = ["OHO", "HOHOHOHOHOHOHOHOHOH", "HOOOOOOH"]
VStack(alignment: .leading, spacing: 0) {
    Text(words[step]).layoutDirection(.PART).animation(duration: 1, curve: "linear").frame(height: 40)
    Text(words[step]).padding(8).background("#ddeeff").layoutDirection(.PART).animation(duration: 1, curve: "linear").frame(height: 40)
}.frame(width: 340, height: 80, alignment: .topLeading).background("#ffffff").layoutDirection(.PAGE)
"##;
    for (page, part) in [("leftToRight", "rightToLeft"), ("rightToLeft", "leftToRight")] {
        let mut session = open(&source.replace("PAGE", page).replace("PART", part), 340.0, 80.0, 1.0).unwrap();
        session.update(NOW).unwrap();
        for step in [1, 2] {
            let since = NOW + 3.0 * step as f64;
            session.set("step", &integer(step)).unwrap();
            session.update(since).unwrap();
            session.check_against_fresh().unwrap();
            let places = [0.0, 0.3, 0.7, 1.5].map(|moment| {
                if moment > 1.0 {
                    session.update(since + moment).unwrap();
                }
                session.seek(since + moment).unwrap();
                let picture = session.capture().unwrap();
                [0..40, 40..80].map(|rows| dark_across(&picture, rows))
            });
            assert!(places.iter().all(|place| place == &places[3]), "{part} in {page}, step {step}: {places:?}");
        }
    }
}

#[test]
fn a_visual_of_the_app_keeps_its_place_while_a_width_glides() {
    let source = r##"state wide = false
VStack(alignment: .leading, spacing: 0) {
    Rect().frame(width: wide ? 280 : 100, height: 40).background("#eeeeee").animation(duration: 1, curve: "linear")
    Rect().frame(width: 100, height: 40).background("#eeeeee")
}.frame(width: 340, height: 80, alignment: .topLeading).background("#ffffff").layoutDirection(.leftToRight)
"##;
    for (direction, place) in [(".leftToRight", (10, 29)), (".rightToLeft", (310, 329))] {
        let turned = direction == ".rightToLeft";
        let at = |width: f64| {
            Some(LoomRect { x: if turned { width - 30.0 } else { 10.0 }, y: 5.0, width: 20.0, height: 30.0 })
        };
        let mut session = open(&source.replace(".leftToRight", direction), 340.0, 80.0, 1.0).unwrap();
        session.update(NOW).unwrap();
        session.give(1, at(100.0)).unwrap();
        session.set("wide", &boolean(true)).unwrap();
        session.update(NOW + 1.0).unwrap();
        session.give(1, at(280.0)).unwrap();
        let look = |session: &mut Session, moment: f64, rows: std::ops::Range<u32>, what: &str| {
            session.seek(NOW + 1.0 + moment).unwrap();
            assert_eq!(dark_across(&session.capture().unwrap(), rows), place, "{direction}, {what}");
        };
        look(&mut session, 0.0, 0..40, "at the start");
        look(&mut session, 0.5, 0..40, "halfway");
        session.give(1, None).unwrap();
        session.give(1, at(280.0)).unwrap();
        look(&mut session, 0.6, 0..40, "given again");
        session.give(1, None).unwrap();
        session.give(2, at(100.0)).unwrap();
        look(&mut session, 0.7, 40..80, "given to another");
        session.give(2, None).unwrap();
        session.give(1, at(280.0)).unwrap();
        session.update(NOW + 3.0).unwrap();
        look(&mut session, 2.0, 0..40, "at rest");
    }
}
