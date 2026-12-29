#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};

use loom_engine::ffi::{LOOM_VALUE_BOOL, LOOM_VALUE_INT, LoomRect, LoomValue, LoomValueAs};
use loom_windows::{
    Controls, Difference, Material, MaterialShape, Picture, Restyle, Session, SpringWay, ThemeColor, compare_near,
    set_spring_way, software_adapter,
};

mod older;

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
    if ["edges", "materials", "motion"].contains(&folder) {
        pages.extend(older::pages(&format!("drawing_{folder}")));
    }
    pages
}

fn page_to_change(name: &str) -> PathBuf {
    let older = name.strip_prefix("older_").map(|name| format!("tests/compiler/older/drawing_fuzz/{name}.page"));
    root().join(older.unwrap_or_else(|| format!("tests/drawing/fuzz/{name}.loom")))
}

fn open(page: &str, width: f64, height: f64, scale: f64) -> Result<Session, String> {
    open_source(&format!("// converted\n{page}"), width, height, scale)
}

fn open_source(source: &str, width: f64, height: f64, scale: f64) -> Result<Session, String> {
    loom_windows::image_folder(&root().join("tests/drawing/images"));
    Session::open(source, width, height, scale)
}

fn open_older(source: &str, width: f64, height: f64, scale: f64) -> Result<Session, String> {
    loom_windows::image_folder(&root().join("tests/drawing/images"));
    older::open("drawing", source, [width, height], scale)
}

fn open_file(page: &Path, scale: f64) -> Result<Session, String> {
    if page.extension().is_some_and(|e| e == "page") {
        loom_windows::image_folder(&root().join("tests/drawing/images"));
        return Session::load(&fs::read(page).unwrap(), WIDTH, HEIGHT, scale);
    }
    open_source(&fs::read_to_string(page).unwrap(), WIDTH, HEIGHT, scale)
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
const EDGES_WITH_A_CUT: [&str; 2] = ["clipped", "shadows"];
const CUT_EDGE_TOLERANCE: u8 = 3;
const HOLLOW_TOLERANCE: u8 = 8;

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
        let stem = page.file_stem().unwrap().to_string_lossy().into_owned();
        let has_a_cut = folder == "edges" && EDGES_WITH_A_CUT.contains(&stem.as_str());
        let tolerance = if has_a_cut { CUT_EDGE_TOLERANCE } else { tolerance };
        for scale in SCALES {
            let name = format!("{stem}{suffix}@{scale}");
            let mut session = open_file(&page, scale).unwrap_or_else(|e| panic!("{name}: {e}"));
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
fn shadows_around_views_that_show_what_is_behind_match_the_reference_within_8() {
    draw_pages("hollow", compare_near, edge_tolerance(HOLLOW_TOLERANCE));
}

fn leaves_gaps(mut session: Session, starts: [usize; 4]) {
    for (picture, name) in [(session.capture().unwrap(), "compositor"), (session.reference().unwrap(), "reference")] {
        let dark = |x: usize| picture.pixels()[2 * picture.width() as usize + x].to_le_bytes()[0] < 128;
        for start in starts {
            assert!(dark(start + 1) && dark(start + 8), "the {name} draws no dash at {start}");
            assert!(!dark(start + 11) && !dark(start + 14), "the {name} leaves no gap after {start}");
        }
    }
}

#[test]
fn a_dashed_border_leaves_gaps() {
    let page = "component Page {
    ZStack(alignment: .topLeading) {
        Rectangle().fill(#ffffff).frame(width: 100, height: 40)
        Rectangle().frame(width: 100, height: 40).stroke(#000000, width: 4, dash: [10, 6])
    }
}";
    leaves_gaps(open(page, 100.0, 40.0, 1.0).unwrap(), [2, 18, 34, 50]);
}

#[test]
fn the_dashes_of_an_old_page_start_where_their_phase_says() {
    let source = r##"ZStack(alignment: .topLeading) {
    Rect().fill("#ffffff").frame(width: 100, height: 40)
    Rect().frame(width: 100, height: 40).border("#000000", width: 4).dash(["pattern": [10, 6], "phase": 5])
}
"##;
    leaves_gaps(open_older(source, 100.0, 40.0, 1.0).unwrap(), [13, 29, 45, 61]);
}

fn dashes_from_right_to_left(name: &str, page: impl Fn(&str, &str, f64) -> Session) {
    let mut failures = Vec::new();
    for scale in SCALES {
        let corners = "topLeading: 16, topTrailing: 4, bottomLeading: 10, bottomTrailing: 0";
        let mut right_to_left = page(corners, "rightToLeft", scale);
        let name = format!("{name}@{scale}");
        check_with(&mut right_to_left, &name, compare_near, edge_tolerance(TOLERANCE), &mut failures);
        let swapped = "topLeading: 4, topTrailing: 16, bottomLeading: 0, bottomTrailing: 10";
        let mut left_to_right = page(swapped, "leftToRight", scale);
        assert!(right_to_left.capture().unwrap().pixels() == left_to_right.capture().unwrap().pixels(), "{name}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn dashes_start_after_the_top_left_corner_from_right_to_left_too() {
    dashes_from_right_to_left("dashes-right-to-left", |corners, direction, scale| {
        let page = format!(
            "component Page {{
    Rectangle()
        .frame(width: 100, height: 40)
        .fill(#eeeeee)
        .cornerRadius({corners})
        .stroke(#5c6bc0, width: 4, dash: [10, 6])
        .direction(.{direction})
}}"
        );
        open(&page, 100.0, 40.0, scale).unwrap()
    });
}

#[test]
fn dashes_with_a_phase_on_an_old_page_do_so_too() {
    dashes_from_right_to_left("old-dashes-right-to-left", |corners, direction, scale| {
        let source = format!(
            r##"Rect().frame(width: 100, height: 40).fill("#eeeeee").cornerRadius({corners}).border("#5c6bc0", width: 4).dash(["pattern": [10, 6], "phase": 5]).layoutDirection(.{direction})"##
        );
        open_older(&source, 100.0, 40.0, scale).unwrap()
    });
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
    let source = "extern color glass
component Page(on: bool = false) {
    ZStack(alignment: .topLeading) {
        VStack {
            for n in range(14) {
                Rectangle().frame(width: 320, height: 16).fill(n % 2 == 0 ? #e53935 : #ffffff)
            }
        }
        VStack(spacing: 28) {
            Rectangle()
                .frame(width: on ? 240 : 120, height: 52)
                .fill(.glass)
                .cornerRadius(on ? 4 : 24)
                .shadow(.black.opacity(0.18), radius: on ? 16 : 4, y: on ? 8 : 2)
                .animation(.linear(1), for: .all)
            Rectangle()
                .frame(width: 120, height: 52)
                .fill(.glass)
                .cornerRadius(topLeading: on ? 24 : 0, topTrailing: 4, bottomLeading: 4, bottomTrailing: 4)
                .shadow(.black.opacity(0.5), radius: on ? 3 : 16, y: (on ? 3 : 16) / 3)
                .animation(.linear(1), for: .all)
        }.padding(20)
    }.padding(8)
}";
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
        let stem = page.file_stem().unwrap().to_string_lossy().into_owned();
        for scale in [1.0, 1.5] {
            let mut session = open_file(&page, scale).unwrap_or_else(|e| panic!("{stem}@{scale}: {e}"));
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
        let mut session = open_source(&source, WIDTH, HEIGHT, scale).unwrap();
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
        let mut session = open_source(&source, WIDTH, HEIGHT, scale).unwrap();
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
    let mut failures = Vec::new();
    for page in ["fuzz", "older_changes"] {
        fuzz_items(page, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn fuzz_items(page: &str, failures: &mut Vec<String>) {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for scale in [1.0, 1.5] {
        let mut session = open_file(&page_to_change(page), scale).unwrap();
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
            session.check_against_fresh().unwrap_or_else(|e| panic!("{page}@{scale}, step {step}, {name}: {e}"));
            if step % 60 == 59 {
                check_with(
                    &mut session,
                    &format!("{page}@{scale}.{step}"),
                    compare_near,
                    edge_tolerance(ROTATED_GRADIENT_TOLERANCE),
                    failures,
                );
            }
        }
    }
}

#[test]
fn fuzzed_changes_to_moving_items_leave_the_tree_a_fresh_renderer_builds() {
    let mut failures = Vec::new();
    for page in ["moving", "older_moving"] {
        fuzz_moving_items(
            page,
            |scale| open_file(&page_to_change(page), scale),
            |session, name| {
                check_with(session, name, compare_near, FUZZED_MOTION_TOLERANCE, &mut failures);
            },
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn fuzzed_changes_to_moving_texts_from_right_to_left_leave_the_tree_a_fresh_renderer_builds() {
    let texts = r##"
        Text(a ? "On" : "Switched off").background(b ? #ffcc80 : #00000000).animation(.ease(0.3), for: .all)
        Text { Span(c ? "Hidden for a while" : "Hidden").spoiler() }.animation(.ease(0.4), for: .all)
    }.justify(.center).padding(8).direction(.rightToLeft)
}
"##;
    let source = fs::read_to_string(page_to_change("moving")).unwrap().replace("\r\n", "\n");
    let source = source.trim_end().strip_suffix("\n    }.justify(.center).padding(8)\n}").unwrap().to_owned() + texts;
    fuzz_moving_items("moving", |scale| open_source(&source, WIDTH, HEIGHT, scale), |_, _| {});
    let older = "older_moving_texts_from_right_to_left";
    fuzz_moving_items(older, |scale| open_file(&page_to_change(older), scale), |_, _| {});
}

fn fuzz_moving_items(
    page: &str,
    open: impl Fn(f64) -> Result<Session, String>,
    mut look: impl FnMut(&mut Session, &str),
) {
    let mut random = Random(0x2545_f491_4f6c_dd1d);
    for scale in [1.0, 1.5] {
        let mut session = open(scale).unwrap();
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
            session.check_against_fresh().unwrap_or_else(|e| panic!("{page}@{scale}, step {step}, {name}: {e}"));
            if step % 25 == 24 {
                look(&mut session, &format!("{page}@{scale}.{step}"));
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
        let mut session = open_source(&source, WIDTH, HEIGHT, scale).unwrap();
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
    let mut session = open_source(&source, WIDTH, HEIGHT, 1.0).unwrap();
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
    let session = open_source(&source, WIDTH, HEIGHT, 1.0).unwrap();
    let items = session.item_count();
    let visuals = session.visual_count();
    assert!(visuals + 3 <= items, "{visuals} visuals for {items} items");
}

#[test]
fn each_image_is_one_surface_whatever_its_fit_and_tint() {
    let source = "extern image glass, icon, photo
component Page(gone: bool = false) {
    HStack(spacing: 8) {
        Image(.photo).frame(width: 30, height: 30)
        Image(.photo).frame(width: 30, height: 30).fit(.cover)
        Image(.photo).frame(width: 40, height: 20).fit(.cover)
        Image(.icon).foreground(#e53935)
        Image(.icon).foreground(#1e88e5)
        Image(.icon).foreground(#e53935)
    }
    if !gone {
        Image(.glass)
    }
}";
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
        let source = format!("component Page {{ Text(\"{text}\").textAlign(.{align}).frame(width: 200, height: 60) }}");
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
    let page = "component Page(on: bool = false) {
    ZStack {
        Rectangle().fill(#ffffff).frame(width: 100, height: 100)
        Rectangle().frame(width: 50, height: 50).fill(on ? #336699 : .clear).animation(.easeInOut(1), for: .color)
    }
}";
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
            "component Page(on: bool = {on}) {{
    ZStack {{
        Rectangle().fill(#ffffff).frame(width: 100, height: 100)
        if !on {{
            Rectangle()
                .fill(#ff0000)
                .frame(width: 50, height: 50)
                .transition(.slide(.top, by: 20) + .fade, .easeOut(0.2))
        }}
    }}
}}"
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

const REORDERED: &str = r#"component Page {
    state rows = range(40)
    func move(key: int, next: int?) {
        rows.move(
            from: rows.findIndex(r => r == key),
            before: next == nil ? rows.count() : rows.findIndex(r => r == next)
        )
    }
    ScrollView {
        VStack(alignment: .center) {
            for r in rows {
                HStack(spacing: 8) {
                    Rectangle().fill(r % 2 == 0 ? #3366cc : #cc6633).frame(width: 40, height: 40)
                    Text("row \(r)")
                    Spacer()
                }.frame(height: 60).padding(h: 10, v: 0)
            }.onMove { e => move(e.key, e.before) }
        }.background(#ffffff)
    }.background(#eeeeee)
}"#;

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

fn reordered() -> [Reordered; 4] {
    let still = REORDERED.replace("range(40)", "range(8)").replace("ScrollView {", "VStack {");
    let headed = REORDERED.replace(
        "            for r in rows",
        "            Rectangle().fill(#33aa55).frame(width: 300, height: 100).sticky()\n            for r in rows",
    );
    let translucent =
        REORDERED.replace(".padding(h: 10, v: 0)", ".padding(h: 10, v: 0).background(#1e88e540).cornerRadius(8)");
    [
        Reordered { name: "lifted", source: REORDERED.to_string(), from: 90.0, to: 155.0, scrolls: true },
        Reordered { name: "lifted-still", source: still, from: 90.0, to: 155.0, scrolls: false },
        Reordered { name: "lifted-headed", source: headed, from: 190.0, to: 70.0, scrolls: true },
        Reordered { name: "lifted-translucent", source: translucent, from: 90.0, to: 155.0, scrolls: true },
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
                check_with(session, name, compare_near, edge_tolerance(4), &mut failures);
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
            look(&mut session, &format!("{name}+landing"), false, NOW + 2.3);
            look(&mut session, &format!("{name}+dropped"), false, NOW + 4.0);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_lifted_row_takes_its_material_and_shadow_along() {
    use loom_engine::ffi::{LOOM_POINTER_DOWN, LOOM_POINTER_MOVE, LOOM_POINTER_UP};
    let source = "extern color glass
component Page {
    state rows = range(12)
    func move(key: int, next: int?) {
        rows.move(
            from: rows.findIndex(r => r == key),
            before: next == nil ? rows.count() : rows.findIndex(r => r == next)
        )
    }
    ZStack(alignment: .topLeading) {
        VStack {
            for n in range(30) {
                Rectangle().frame(width: 320, height: 16).fill(n % 2 == 0 ? #e58880 : #ffffff)
            }
        }
        ScrollView {
            VStack(spacing: 12, alignment: .center) {
                for r in rows {
                    Rectangle()
                        .frame(width: 200, height: 48)
                        .fill(r == 2 ? #f0c040 : .glass)
                        .cornerRadius(r % 3 * 8)
                }.onMove { e => move(e.key, e.before) }
            }.padding(20)
        }
    }
}";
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

#[test]
fn only_a_size_or_corners_that_move_animate_the_path_around_a_shadow() {
    let animations = |width: &str, look: &str| {
        path_animations_of(&format!(
            ".frame(width: {width}, height: 40).fill(#ffffff80).shadow(.black.opacity(0.18), radius: 6, y: 2){look}"
        ))
    };
    assert_eq!(animations("on ? 60 : 110", ".cornerRadius(8)"), 1);
    assert_eq!(animations("60", ".cornerRadius(on ? 20 : 4)"), 1);
    assert_eq!(animations("60", ".cornerRadius(8).border(#80808040, on ? 4 : 1)"), 0);
    assert_eq!(animations("60", ".cornerRadius(8).opacity(on ? 0.5 : 1)"), 0);
    assert_eq!(animations("60", ".cornerRadius(8)"), 0);
}

#[test]
fn a_shadow_lies_only_outside_its_view() {
    const SHADOW: &str = ".shadow(.black.opacity(0.5), radius: 12, y: 4)";
    let mut failures = Vec::new();
    for (look, is_opaque) in [
        ("", false),
        (".background(#ffffff80)", false),
        (".background(#ffffff80).cornerRadius(topLeading: 16, bottomTrailing: 4)", false),
        (".background(#ffffff).cornerRadius(8).border(#80808060, 3, background: .inner)", false),
        (".background(.linear([#1e88e5, #1e88e500]))", false),
        (".background(.glass).cornerRadius(8).border(#80808060, 3, background: .inner)", false),
        (".background(.linear([#1e88e5, #43a047])).cornerRadius(8)", true),
        (".background(#ffffff).cornerRadius(8).border(#808080, 3, background: .inner)", true),
        (".background(#ffffff)", true),
    ] {
        for scale in [1.0, 1.25, 1.5] {
            let mut sessions = [SHADOW, ""].map(|shadow| {
                let source = format!(
                    r#"extern color glass
component Page {{
    ZStack(alignment: .topLeading) {{
        Rectangle().fill(#f3c040).frame(width: 200, height: 120)
        VStack {{
            HStack {{ Text("Text") }}.justify(.center).frame(width: 120, height: 48){look}{shadow}
        }}.padding(leading: 40, top: 32)
    }}
}}"#
                );
                let mut session = open(&source, 200.0, 120.0, scale).unwrap_or_else(|e| panic!("{look}: {e}"));
                session.set_materials(&[FROST]).unwrap();
                session.set_theme(&[ThemeColor { name: "glass", color: GLASS, material: FROST.name }]).unwrap();
                session.update(NOW).unwrap();
                session
            });
            let size = |points: f64| (points * scale).round() as usize;
            let (left, top) = (size(40.0), size(32.0));
            let near = |at: usize, length: f64| at.min(size(length) - at) < size(16.0);
            let [shaded, plain] = sessions.each_mut().map(|s| [s.capture().unwrap(), s.reference().unwrap()]);
            for ((shaded, plain), by) in shaded.iter().zip(&plain).zip(["compositor", "reference"]) {
                let apart = |x: usize, y: usize| {
                    let at = |p: &Picture| p.pixels()[y * p.width() as usize + x].to_le_bytes();
                    at(shaded).iter().zip(at(plain)).map(|(a, b)| a.abs_diff(b)).max().unwrap()
                };
                let worst = (1..size(48.0) - 1)
                    .flat_map(|y| (1..size(120.0) - 1).map(move |x| (x, y)))
                    .filter(|&(x, y)| !(near(x, 120.0) && near(y, 48.0)))
                    .map(|(x, y)| apart(left + x, top + y))
                    .max();
                if worst > Some(1) {
                    failures.push(format!("{look} at {scale}, {by}: up to {} inside", worst.unwrap()));
                }
                if apart(left + size(60.0), top + size(52.0)) < 10 {
                    failures.push(format!("{look} at {scale}, {by}: no shadow below"));
                }
            }
            let [shaded, plain] = sessions.map(|s| s.visual_count());
            let more = if is_opaque { 0..=0 } else { 1..=2 };
            assert!(
                more.contains(&(shaded - plain)),
                "{look} at {scale}: {plain} visuals without a shadow, {shaded} with"
            );
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_lifted_row_keeps_its_own_colors() {
    use loom_engine::ffi::{LOOM_POINTER_DOWN, LOOM_POINTER_MOVE, LOOM_POINTER_UP};
    const SHAPES: [(&str, f64); 4] = [
        ("", 1.5),
        (".cornerRadius(8)", 1.0),
        (".cornerRadius(topLeading: 16, bottomTrailing: 4)", 1.5),
        (".cornerRadius(8).clip().border(#80808060, 3, background: .inner)", 1.25),
    ];
    const MOVED: f64 = 12.0;
    let apart = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).map(|(a, b)| a.abs_diff(b)).max().unwrap();
    let pixel =
        |picture: &Picture, x: usize, y: usize| picture.pixels()[y * picture.width() as usize + x].to_le_bytes();
    let mut failures = Vec::new();
    for (page, row, direction) in [
        ("#f3f3f3", "#ffffffb3", "leftToRight"),
        ("#f3f3f3", "#ffffffb3", "rightToLeft"),
        ("#202020", "#ffffff0d", "leftToRight"),
        ("#f3f3f3", ".glass", "leftToRight"),
    ] {
        for (shape, scale) in SHAPES {
            let name = format!("{row}{shape} on {page} at {scale}, {direction}");
            let source = format!(
                "extern color glass
component Page {{
    state rows = range(3)
    func move(key: int, next: int?) {{
        rows.move(
            from: rows.findIndex(r => r == key),
            before: next == nil ? rows.count() : rows.findIndex(r => r == next)
        )
    }}
    ZStack(alignment: .topLeading) {{
        Rectangle().fill({page}).frame(width: 360, height: 640)
        VStack(spacing: 40) {{
            for r in rows {{
                HStack {{ Rectangle().fill(#3366cc).frame(width: 24, height: 24); Spacer() }}
                    .padding(h: 12)
                    .frame(width: 240, height: 48)
                    .background({row}){shape}
            }}.onMove {{ e => move(e.key, e.before) }}
        }}.padding(h: 60, top: 40).direction(.{direction})
    }}
}}"
            );
            let mut session = open(&source, WIDTH, HEIGHT, scale).unwrap_or_else(|e| panic!("{name}: {e}"));
            session.set_materials(&[FROST]).unwrap();
            session.set_theme(&[ThemeColor { name: "glass", color: GLASS, material: FROST.name }]).unwrap();
            session.update(NOW).unwrap();
            let size = |points: f64| (points * scale).round() as usize;
            let (left, top, moved) = (size(60.0), size(40.0), size(MOVED));
            let stills = [session.capture().unwrap(), session.reference().unwrap()];
            let [row, page] = [left + size(200.0), left - size(20.0)].map(|x| pixel(&stills[1], x, top + size(24.0)));
            assert!(apart(row, page) > 3, "{name}: no row at the pointer");
            let visuals = session.visual_count();
            let mut look = |session: &mut Session, now: f64, when: &str| {
                session.update(now).unwrap();
                session.seek(now).unwrap();
                let drawn = [session.capture().unwrap(), session.reference().unwrap()];
                let (x, y) = (left + size(200.0), top + size(24.0 + MOVED / 2.0));
                for ((drawn, still), by) in drawn.iter().zip(&stills).zip(["compositor", "reference"]) {
                    let (is, was) = (pixel(drawn, x, y), pixel(still, x, y));
                    if apart(is, was) > 1 {
                        failures.push(format!("{name}, {when}, {by}: the middle went from {was:?} to {is:?}"));
                    }
                }
                drawn
            };
            press(&mut session, LOOM_POINTER_DOWN, 64.0, NOW + 0.1);
            press(&mut session, LOOM_POINTER_MOVE, 64.0 + MOVED / 2.0, NOW + 0.15);
            press(&mut session, LOOM_POINTER_MOVE, 64.0 + MOVED, NOW + 0.2);
            look(&mut session, NOW + 0.25, "lifting");
            let lifted = look(&mut session, NOW + 2.0, "lifted");
            press(&mut session, LOOM_POINTER_UP, 64.0 + MOVED, NOW + 2.1);
            look(&mut session, NOW + 2.15, "landing");
            look(&mut session, NOW + 4.0, "dropped");
            assert_eq!(session.visual_count(), visuals, "{name}: a visual stays after the drop");

            for ((lifted, still), by) in lifted.iter().zip(&stills).zip(["compositor", "reference"]) {
                let (x, y) = (left + size(120.0), top + moved + size(52.0));
                let (shaded, plain) = (pixel(lifted, x, y), pixel(still, x, y));
                if shaded[0] + 1 >= plain[0] {
                    failures.push(format!("{name}, {by}: no shadow below the row, {plain:?} and {shaded:?}"));
                }
                let near = |at: usize, length: f64| at.min(size(length) - at) < size(16.0);
                let worst = (1..size(48.0) - 1)
                    .flat_map(|y| (1..size(240.0) - 1).map(move |x| (x, y)))
                    .filter(|&(x, y)| !(near(x, 240.0) && near(y, 48.0)))
                    .map(|(x, y)| apart(pixel(lifted, left + x, top + moved + y), pixel(still, left + x, top + y)))
                    .max();
                if worst > Some(1) {
                    failures.push(format!("{name}, {by}: its own colors differ by up to {}", worst.unwrap()));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn path_animations_of(view: &str) -> usize {
    let source = format!(
        "component Page(on: bool = false) {{
    HStack {{
        Rectangle().frame(width: on ? 60 : 20, height: 10)
        Rectangle(){view}.animation(.easeOut(1), for: .all)
    }}.frame(width: 300, height: 100)
}}"
    );
    let mut session = open(&source, 300.0, 100.0, 1.5).unwrap_or_else(|e| panic!("{view}: {e}"));
    session.update(NOW).unwrap();
    session.set("on", &boolean(true)).unwrap();
    session.update(NOW + 1.0).unwrap();
    session.path_animation_count()
}

#[test]
fn a_view_that_moves_without_changing_its_size_animates_no_path() {
    let dashed = ".cornerRadius(8).stroke(#808080, width: 2, dash: [4, 2])";
    assert_eq!(path_animations_of(&format!(".frame(width: 60, height: 40){dashed}")), 0);
    assert_eq!(path_animations_of(&format!(".frame(width: on ? 60 : 110, height: 40){dashed}")), 1);
}

fn list_of_rows(list: &str, row: &str) -> String {
    format!(
        "component Page {{
    state rows = range(4)
    func move(key: int, next: int?) {{
        rows.move(
            from: rows.findIndex(r => r == key),
            before: next == nil ? rows.count() : rows.findIndex(r => r == next)
        )
    }}
    ZStack(alignment: .topLeading) {{
        Rectangle().fill(#f3f3f3).frame(width: 360, height: 640)
        VStack {{
            VStack(spacing: 4) {{
                for r in rows {{
                    HStack {{ Rectangle().fill(#3366cc).frame(width: 24, height: 24); Spacer() }}
                        .padding(h: 12)
                        .frame(width: 240, height: 48){row}
                }}.onMove {{ e => move(e.key, e.before) }}
            }}{list}
        }}.padding(h: 60, top: 40)
    }}
}}"
    )
}

#[test]
fn a_lift_animates_no_path() {
    use loom_engine::ffi::{LOOM_POINTER_DOWN, LOOM_POINTER_MOVE};
    let mut failures = Vec::new();
    for (list, row) in [
        (".background(#ffffff).cornerRadius(12).clip()", ""),
        (".background(#ffffff80).cornerRadius(12).clip()", ""),
        (".cornerRadius(12).clip()", ".background(#ffffff80)"),
        ("", ".background(#ffffff80).cornerRadius(8).border(#80808040, 1, background: .inner)"),
    ] {
        let name = format!("row{row} in list{list}");
        let mut session = open(&list_of_rows(list, row), WIDTH, HEIGHT, 1.5).unwrap_or_else(|e| panic!("{name}: {e}"));
        session.update(NOW).unwrap();
        let created = session.created_count();
        press(&mut session, LOOM_POINTER_DOWN, 64.0, NOW + 0.1);
        for step in 1..=12 {
            press(&mut session, LOOM_POINTER_MOVE, 64.0 + 2.0 * f64::from(step), NOW + 0.1 + 0.016 * f64::from(step));
        }
        session.update(NOW + 2.0).unwrap();
        assert!(session.created_count() > created, "{name}: no row is lifted");
        let animations = session.path_animation_count();
        if animations != 0 {
            failures.push(format!("{name}: {animations}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn only_a_row_that_shows_what_is_behind_it_costs_a_visual_for_the_cut() {
    use loom_engine::ffi::{LOOM_POINTER_DOWN, LOOM_POINTER_MOVE};
    let visuals_of_a_lift = |row: &str| {
        let mut session = open(&list_of_rows("", row), WIDTH, HEIGHT, 1.0).unwrap_or_else(|e| panic!("{row}: {e}"));
        session.update(NOW).unwrap();
        let still = session.visual_count();
        press(&mut session, LOOM_POINTER_DOWN, 64.0, NOW + 0.1);
        press(&mut session, LOOM_POINTER_MOVE, 74.0, NOW + 0.2);
        session.update(NOW + 2.0).unwrap();
        session.visual_count() - still
    };
    let pin = 1;
    assert_eq!(visuals_of_a_lift(".background(#ffffff).cornerRadius(8)"), pin);
    assert_eq!(visuals_of_a_lift(".background(.linear([#ffffff, #1e88e5])).cornerRadius(8)"), pin);
    assert_eq!(visuals_of_a_lift(".background(#ffffff80).cornerRadius(8)"), pin + 1);
}

fn darkness(session: &mut Session, at: (f64, f64), scale: f64) -> [i32; 2] {
    let pixel = |p: Picture| {
        let (x, y) = ((at.0 * scale).round() as usize, (at.1 * scale).round() as usize);
        255 - i32::from(p.pixels()[y * p.width() as usize + x].to_le_bytes()[0])
    };
    [session.capture().unwrap(), session.reference().unwrap()].map(pixel)
}

const BELOW: (f64, f64) = (100.0, 81.0);

fn fade_out(session: &mut Session, name: &str, scale: f64, failures: &mut Vec<String>) {
    let inside = (100.0, 74.0);
    session.update(NOW).unwrap();
    check_with(session, name, compare_near, edge_tolerance(4), failures);
    let (mut last, still) = (darkness(session, BELOW, scale), darkness(session, inside, scale));
    session.set("on", &boolean(true)).unwrap();
    session.update(NOW + 1.0).unwrap();
    for moment in [0.25, 0.5, 0.75] {
        session.seek(NOW + 1.0 + moment).unwrap();
        session.check_against_fresh().unwrap_or_else(|e| panic!("{name}, {moment}: {e}"));
        check_with(session, name, compare_near, edge_tolerance(4), failures);
        let now = darkness(session, BELOW, scale);
        if (0..2).any(|k| now[k] >= last[k] || now[k] == 0) {
            failures.push(format!("{name}, {moment}: the shadow went from {last:?} to {now:?}"));
        }
        let within = darkness(session, inside, scale);
        if (0..2).any(|k| within[k].abs_diff(still[k]) > 1) {
            failures.push(format!("{name}, {moment}: the inside went from {still:?} to {within:?}"));
        }
        last = now;
    }
}

fn is_gone(session: &mut Session, name: &str, scale: f64) {
    session.update(NOW + 2.0).unwrap();
    session.seek(NOW + 2.0).unwrap();
    assert_eq!(session.next(), f64::INFINITY, "{name}");
    assert_eq!(darkness(session, BELOW, scale), [0, 0], "{name}");
    session.check_against_fresh().unwrap_or_else(|e| panic!("{name}, faded: {e}"));
}

fn leaves_no_visual(mut session: Session, mut plain: Session, name: &str, scale: f64, failures: &mut Vec<String>) {
    fade_out(&mut session, name, scale, failures);
    assert_eq!(session.next(), NOW + 2.0, "{name}");
    is_gone(&mut session, name, scale);
    plain.update(NOW).unwrap();
    assert_eq!(session.visual_count(), plain.visual_count(), "{name}: a visual stays");
}

fn page_with_a_shadow(look: &str, shadow: &str) -> String {
    format!(
        r#"component Page(on: bool = false) {{
    ZStack(alignment: .topLeading) {{
        Rectangle().fill(#ffffff).frame(width: 200, height: 120)
        VStack {{
            HStack {{ Text("Text") }}
                .justify(.center)
                .frame(width: 120, height: 48){look}
                .cornerRadius(8){shadow}
                .animation(.linear(1), for: .all)
        }}.padding(leading: 40, top: 32)
    }}
}}"#
    )
}

const SHADED_LOOKS: [&str; 3] = ["", ".background(#e5393540)", ".background(#e53935)"];

#[test]
fn a_shadow_whose_radius_goes_to_0_is_not_seen_any_more() {
    let mut failures = Vec::new();
    for (kind, look) in SHADED_LOOKS.into_iter().enumerate() {
        for scale in [1.0, 1.25, 1.5] {
            let name = format!("shrinking shadow {kind}@{scale}");
            let shadow = ".shadow(.black.opacity(0.18), radius: on ? 0 : 12, y: (on ? 0 : 12) / 3)";
            let mut session = open(&page_with_a_shadow(look, shadow), 200.0, 120.0, scale).unwrap();
            fade_out(&mut session, &name, scale, &mut failures);
            is_gone(&mut session, &name, scale);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_shadow_of_an_old_page_fades_out_and_leaves_no_visual() {
    const LOOKS: [&str; 3] = ["", ".background(\"#e5393540\")", ".background(\"#e53935\")"];
    let mut failures = Vec::new();
    for (kind, look) in LOOKS.into_iter().enumerate() {
        for (way, shadow) in
            [".shadow(on ? 0 : 12)", ".shadow(color: \"#000000\", radius: 12, y: 4, opacity: on ? 0 : 0.25)"]
                .into_iter()
                .enumerate()
        {
            for scale in [1.0, 1.25, 1.5] {
                let name = format!("old fading shadow {kind}.{way}@{scale}");
                let [session, plain] = [shadow, ""].map(|shadow| {
                    let source = format!(
                        r##"state on = false
ZStack(alignment: .topLeading) {{
    Rect().fill("#ffffff").frame(width: 200, height: 120)
    VStack {{ HStack {{ Text("Text") }}.frame(width: 120, height: 48){look}.cornerRadius(8){shadow}.animation(duration: 1, curve: "linear") }}.padding(leading: 40, top: 32)
}}
"##
                    );
                    open_older(&source, 200.0, 120.0, scale).unwrap()
                });
                leaves_no_visual(session, plain, &name, scale, &mut failures);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_drop_of_a_row_that_keeps_its_corners_animates_no_path() {
    use loom_engine::ffi::{LOOM_POINTER_DOWN, LOOM_POINTER_MOVE, LOOM_POINTER_UP};
    for row in ["", ".background(#ffffff80)", ".background(#ffffff80).cornerRadius(8)"] {
        let mut session = open(&list_of_rows("", row), WIDTH, HEIGHT, 1.5).unwrap_or_else(|e| panic!("{row}: {e}"));
        session.update(NOW).unwrap();
        press(&mut session, LOOM_POINTER_DOWN, 64.0, NOW + 0.1);
        press(&mut session, LOOM_POINTER_MOVE, 74.0, NOW + 0.2);
        press(&mut session, LOOM_POINTER_MOVE, 88.0, NOW + 0.3);
        session.update(NOW + 2.0).unwrap();
        let created = session.created_count();
        press(&mut session, LOOM_POINTER_UP, 88.0, NOW + 2.1);
        session.update(NOW + 2.2).unwrap();
        session.update(NOW + 4.0).unwrap();
        assert!(session.created_count() > created, "{row}: the row doesn't land");
        assert_eq!(session.path_animation_count(), 0, "{row}");
    }
}

#[test]
fn the_shadow_of_a_dropped_row_fades_while_it_lands() {
    use loom_engine::ffi::{LOOM_POINTER_DOWN, LOOM_POINTER_MOVE, LOOM_POINTER_UP};
    let mut failures = Vec::new();
    for row in ["#ffffff80", "#ffffff"] {
        for scale in [1.0, 1.25, 1.5] {
            let name = format!("landing row {}@{scale}", &row[1..]);
            let source = format!(
                "component Page {{
    state rows = range(3)
    func move(key: int, next: int?) {{
        rows.move(
            from: rows.findIndex(r => r == key),
            before: next == nil ? rows.count() : rows.findIndex(r => r == next)
        )
    }}
    ZStack(alignment: .topLeading) {{
        Rectangle().fill(#ffffff).frame(width: 360, height: 640)
        VStack(spacing: 40) {{
            for r in rows {{
                HStack {{ Spacer() }}.frame(width: 240, height: 48).background({row}).cornerRadius(8)
            }}.onMove {{ e => move(e.key, e.before) }}
        }}.padding(h: 60, top: 40)
    }}
}}"
            );
            let mut session = open(&source, WIDTH, HEIGHT, scale).unwrap_or_else(|e| panic!("{name}: {e}"));
            session.update(NOW).unwrap();
            let visuals = session.visual_count();
            press(&mut session, LOOM_POINTER_DOWN, 64.0, NOW + 0.1);
            press(&mut session, LOOM_POINTER_MOVE, 72.0, NOW + 0.15);
            press(&mut session, LOOM_POINTER_MOVE, 64.0, NOW + 0.2);
            session.update(NOW + 2.0).unwrap();
            session.seek(NOW + 2.0).unwrap();
            let mut last = darkness(&mut session, (180.0, 92.0), scale);
            press(&mut session, LOOM_POINTER_UP, 64.0, NOW + 2.1);
            for moment in [0.05, 0.1] {
                session.seek(NOW + 2.1 + moment).unwrap();
                session.check_against_fresh().unwrap_or_else(|e| panic!("{name}, {moment}: {e}"));
                check_with(&mut session, &name, compare_near, edge_tolerance(4), &mut failures);
                let now = darkness(&mut session, (180.0, 92.0), scale);
                if (0..2).any(|k| now[k] >= last[k] || now[k] == 0) {
                    failures.push(format!("{name}, {moment}: the shadow went from {last:?} to {now:?}"));
                }
                let within = darkness(&mut session, (180.0, 70.0), scale);
                if within.iter().any(|&w| w > 1) {
                    failures.push(format!("{name}, {moment}: the shadow shows through by {within:?}"));
                }
                last = now;
            }
            let due = session.next();
            assert!((due - NOW - 2.35).abs() < 1e-6, "{name}: due {}", due - NOW);
            session.update(due).unwrap();
            assert_eq!(session.visual_count(), visuals, "{name}: a visual stays after the landing");
            session.check_against_fresh().unwrap_or_else(|e| panic!("{name}, landed: {e}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_lifted_row_is_solid_over_the_rows_it_passes_and_looks_as_it_does_at_rest() {
    use loom_engine::ffi::{LOOM_POINTER_DOWN, LOOM_POINTER_MOVE, LOOM_POINTER_UP};
    let mut failures = Vec::new();
    for (page, color) in [(0xfff3_f3f3, "#ffffffb3"), (0xff20_2020, "#ffffff0d")] {
        for (row, list) in [
            (format!(".background({color}).cornerRadius(8).border(#80808040, 1, background: .inner)"), ""),
            (format!(".background(.linear([{color}, #1e88e520]))"), ""),
            (String::new(), color),
        ] {
            for (scale, (top, by)) in
                [1.0, 1.25, 1.5].into_iter().flat_map(|s| [(s, (144.0, -20.0)), (s, (40.0, 20.0))])
            {
                let name = format!("solid row{row} in {list} on {page:08x} at {scale} moved by {by}");
                let list = if list.is_empty() { String::new() } else { format!(".background({list})") };
                let source = format!(
                    "component Page {{
    state rows = range(3)
    func move(key: int, next: int?) {{
        rows.move(
            from: rows.findIndex(r => r == key),
            before: next == nil ? rows.count() : rows.findIndex(r => r == next)
        )
    }}
    ZStack(alignment: .topLeading) {{
        Rectangle().fill(#{:06x}).frame(width: 360, height: 640)
        VStack {{
            VStack(spacing: 4) {{
                for r in rows {{
                    HStack {{ Rectangle().fill(r == 1 ? #3366cc : #cc3333).frame(width: 24, height: 24); Spacer() }}
                        .padding(h: 12)
                        .frame(width: 240, height: 48){row}
                }}.onMove {{ e => move(e.key, e.before) }}
            }}{list}
        }}.padding(h: 60, top: 40)
    }}
}}",
                    page & 0xff_ffff
                );
                let mut session = open(&source, WIDTH, HEIGHT, scale).unwrap_or_else(|e| panic!("{name}: {e}"));
                session.set_theme(&[ThemeColor { name: "background", color: page, material: "" }]).unwrap();
                session.update(NOW).unwrap();
                let size = |points: f64| (points * scale).round() as usize;
                let still = [session.capture().unwrap(), session.reference().unwrap()];
                let visuals = session.visual_count();
                let mut look = |session: &mut Session, now: f64, moved: f64, when: &str| {
                    session.seek(now).unwrap();
                    session.check_against_fresh().unwrap_or_else(|e| panic!("{name}, {when}: {e}"));
                    let drawn = [session.capture().unwrap(), session.reference().unwrap()];
                    for ((drawn, still), by) in drawn.iter().zip(&still).zip(["compositor", "reference"]) {
                        let at = |p: &Picture, x: usize, y: usize| {
                            p.pixels()[y * p.width() as usize + size(60.0) + x].to_le_bytes()
                        };
                        let worst = (size(10.0)..size(38.0))
                            .flat_map(|y| (size(10.0)..size(230.0)).map(move |x| (x, y)))
                            .flat_map(|(x, y)| {
                                let (is, was) = (at(drawn, x, size(top + moved) + y), at(still, x, size(top) + y));
                                is.into_iter().zip(was).map(|(a, b)| a.abs_diff(b))
                            })
                            .max();
                        if worst > Some(1) {
                            failures
                                .push(format!("{name}, {when}, {by}: up to {} from its look at rest", worst.unwrap()));
                        }
                    }
                };
                press(&mut session, LOOM_POINTER_DOWN, top + 24.0, NOW + 0.1);
                press(&mut session, LOOM_POINTER_MOVE, top + 24.0 + by / 2.0, NOW + 0.15);
                press(&mut session, LOOM_POINTER_MOVE, top + 24.0 + by, NOW + 0.2);
                session.update(NOW + 2.0).unwrap();
                look(&mut session, NOW + 2.0, by, "held");
                assert!(session.visual_count() <= visuals + 2, "{name}: {visuals} and {}", session.visual_count());
                press(&mut session, LOOM_POINTER_UP, top + 24.0 + by, NOW + 2.1);
                look(&mut session, NOW + 2.1, by, "dropped");
                look(&mut session, NOW + 2.349, 0.0, "about to land");
                session.update(NOW + 2.35).unwrap();
                look(&mut session, NOW + 2.35, 0.0, "landed");
                assert_eq!(session.visual_count(), visuals, "{name}: a visual stays");
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const GLIDING_TEXTS: &str = r#"let words = ["OHO", "HOHOHOHOHOHOHOHOHOH", "HOOOOOOH"]
component Page(step: int = 0) {
    VStack {
        Text(words[step]).animation(.linear(1), for: .all).frame(height: 40)
        Text(words[step])
            .padding(8)
            .background(#ddeeff)
            .cornerRadius(6)
            .animation(.linear(1), for: .all)
            .frame(height: 40)
        Text("HOH")
            .textAlign(.center)
            .frame(width: [100, 280, 160][step], height: 40)
            .animation(.linear(1), for: .all)
        VStack(alignment: .center) { Text(words[step]).animation(.linear(1), for: .all) }
            .justify(.center)
            .frame(width: 340, height: 40)
    }.frame(width: 340, height: 160).background(#ffffff).direction(.leftToRight)
}"#;

const GLIDING_CONTROLS: &str = "component Page(step: int = 0) {
    state level = 0.5
    state on = true
    VStack {
        Slider($level).frame(width: [100, 280, 160][step], height: 40).animation(.linear(1), for: .all)
        Toggle($on).frame(width: [100, 280, 160][step], height: 40).animation(.linear(1), for: .all)
    }.frame(width: 340, height: 80).background(#ffffff).direction(.leftToRight)
}";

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

fn a_path_stays_where_it_is(name: &str, open: impl Fn(f64) -> Session) {
    let mut session = open(1.5);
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
        "{name}: {places:?}"
    );
}

#[test]
fn a_path_stays_where_it_is_while_its_width_glides() {
    for direction in ["leftToRight", "rightToLeft"] {
        let page = format!(
            r#"component Page(step: int = 0) {{
    VStack {{
        Path("M0 0 L40 0 L20 30 Z")
            .frame(width: [100, 280][step], height: 30)
            .fill(#000000)
            .animation(.linear(1), for: .all)
    }}.frame(width: 340, height: 40).background(#ffffff).direction(.{direction})
}}"#
        );
        a_path_stays_where_it_is(direction, |scale| open(&page, 340.0, 40.0, scale).unwrap());
    }
}

#[test]
fn a_flipped_path_of_an_old_page_does_so_too() {
    let source = r##"state step = 0
VStack(alignment: .leading, spacing: 0) {
    Rect("M0 0 L40 0 L20 30 Z").frame(width: [100, 280][step], height: 30).fill("#000000").flipsForRightToLeft().animation(duration: 1, curve: "linear")
}.frame(width: 340, height: 40, alignment: .topLeading).background("#ffffff").layoutDirection(.rightToLeft)
"##;
    a_path_stays_where_it_is("flipped", |scale| open_older(source, 340.0, 40.0, scale).unwrap());
}

#[test]
fn a_page_ends_where_its_window_does_when_xaml_gives_its_size_in_32_bits() {
    let page = "component Page {
    ScrollView {
        VStack(spacing: 0, alignment: .trailing) {
            Progress(0.5)
            Rectangle().frame(width: 40, height: 40).fill(#000000)
        }
    }.background(#ffffff)
}";
    let width = 901.0 / 1.5;
    for given in [width, f64::from(width as f32)] {
        let mut session = open(page, given, 60.0, 1.5).unwrap();
        session.update(NOW).unwrap();
        let picture = session.capture().unwrap();
        assert_eq!((picture.width(), dark_across(&picture, 30..60)), (901, (841, 900)), "{given}");
    }
}

#[test]
fn a_part_with_its_own_direction_stands_still_while_its_width_glides() {
    let source = r#"let words = ["OHO", "HOHOHOHOHOHOHOHOHOH", "HOOOOOOH"]
component Page(step: int = 0) {
    VStack {
        Text(words[step]).direction(.PART).animation(.linear(1), for: .all).frame(height: 40)
        Text(words[step])
            .padding(8)
            .background(#ddeeff)
            .direction(.PART)
            .animation(.linear(1), for: .all)
            .frame(height: 40)
    }.frame(width: 340, height: 80).background(#ffffff).direction(.TURNED)
}"#;
    for (page, part) in [("leftToRight", "rightToLeft"), ("rightToLeft", "leftToRight")] {
        let mut session = open(&source.replace("TURNED", page).replace("PART", part), 340.0, 80.0, 1.0).unwrap();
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
    let source = "component Page(wide: bool = false) {
    VStack {
        Rectangle().frame(width: wide ? 280 : 100, height: 40).fill(#eeeeee).animation(.linear(1), for: .all)
        Rectangle().frame(width: 100, height: 40).fill(#eeeeee)
    }.frame(width: 340, height: 80).background(#ffffff).direction(.leftToRight)
}";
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

const BEYOND: &str = "duration: 0.3, curve: cubicBezier(0.3, -0.4, 0.7, 1.4)";
const BELOW_FIRST: &str = "duration: 0.3, curve: cubicBezier(0.3, -0.4, 0.7, 1)";
const ABOVE_LAST: &str = "duration: 0.3, curve: cubicBezier(0.3, 0, 0.7, 1.4)";
const BOUNCY: &str = "spring: 0.3, bounce: 0.6";

fn bouncing_shadow(opacity: &str, animation: &str) -> Session {
    let source = format!(
        r##"state on = false
ZStack(alignment: .topLeading) {{
    Rect().fill("#ffffff").frame(width: 200, height: 120)
    VStack {{
        HStack {{ }}.frame(width: 120, height: 48).background("#e53935").shadow(color: "#000000", radius: 12, y: 4, opacity: {opacity}).animation({animation})
    }}.padding(leading: 40, top: 32)
}}
"##
    );
    let mut session = open_older(&source, 200.0, 120.0, 1.0).unwrap_or_else(|e| panic!("{source}: {e}"));
    session.update(NOW).unwrap();
    session
}

fn turn(session: &mut Session, on: bool, now: f64) {
    session.set("on", &boolean(on)).unwrap();
    session.update(now).unwrap();
}

fn darkness_over(session: &mut Session, from: f64, seconds: f64) -> Vec<[i32; 2]> {
    let looks = (seconds / 0.025).round() as usize;
    let look = |k| {
        session.seek(from + 0.025 * k as f64).unwrap();
        darkness(session, BELOW, 1.0)
    };
    (0..looks).map(look).collect()
}

fn is_another_shadow(seen: &[[i32; 2]]) -> bool {
    seen.iter().any(|now| now[0].abs_diff(now[1]) > 3 + now[1].unsigned_abs() / 10)
}

#[test]
fn a_shadow_that_overshoots_stays_between_nothing_and_its_whole_strength() {
    let mut failures = Vec::new();
    let (out, into) = ("on ? 0 : 0.25", "on ? 1 : 0");
    for (opacity, curve, way) in [
        (out, "spring: 0.3, bounce: 0.2", SpringWay::Expression),
        (out, "spring: 0.3, bounce: 0.2", SpringWay::Keys),
        (out, BOUNCY, SpringWay::Expression),
        (out, BEYOND, SpringWay::Expression),
        (out, ABOVE_LAST, SpringWay::Expression),
        (into, BOUNCY, SpringWay::Expression),
        (into, BOUNCY, SpringWay::Keys),
        (into, BEYOND, SpringWay::Expression),
        (into, BELOW_FIRST, SpringWay::Expression),
    ] {
        set_spring_way(way, 0);
        let name = format!("shadow {opacity}, {curve}, {way:?}");
        let mut session = bouncing_shadow(opacity, curve);
        turn(&mut session, true, NOW + 1.0);
        let seen = darkness_over(&mut session, NOW + 1.0, 0.7);
        if is_another_shadow(&seen) {
            failures.push(format!("{name}: {seen:?}"));
        }
        if opacity == out {
            is_gone(&mut session, &name, 1.0);
        }
    }
    set_spring_way(SpringWay::Expression, 0);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_shadow_turned_back_below_nothing_waits_unseen() {
    let mut failures = Vec::new();
    for way in [SpringWay::Expression, SpringWay::Keys] {
        set_spring_way(way, 0);
        for turned in [0.2, 0.25] {
            let name = format!("shadow turned back after {turned}, {way:?}");
            let mut session = bouncing_shadow("on ? 0 : 0.25", &format!("{BOUNCY}, delay: on ? 0 : 0.4"));
            turn(&mut session, true, NOW + 1.0);
            let back = NOW + 1.0 + turned;
            turn(&mut session, false, back);
            let seen = darkness_over(&mut session, back, 0.9);
            if is_another_shadow(&seen) || seen[..15].iter().any(|now| now[1] != 0) || seen.last().unwrap()[0] < 30 {
                failures.push(format!("{name}: {seen:?}"));
            }
        }
    }
    set_spring_way(SpringWay::Expression, 0);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const CURVE_BEYOND: &str = ".bezier(0.3, -0.4, 0.7, 1.4, 0.3)";
const CURVE_BOUNCY: &str = ".spring(duration: 0.3, bounce: 0.6)";
const INSIDE: (f64, f64) = (100.0, 56.0);

fn on_white(view: &str) -> Session {
    let source = format!(
        "component Page(on: bool = false) {{
    state shown = false
    public func show(to: bool) {{ withAnimation({CURVE_BOUNCY}) {{ shown = to }} }}
    public func reach(to: bool) {{ withAnimation({CURVE_BEYOND}) {{ shown = to }} }}
    ZStack(alignment: .topLeading) {{
        Rectangle().fill(#ffffff).frame(width: 200, height: 120)
        {view}
    }}
}}"
    );
    let mut session = open(&source, 200.0, 120.0, 1.0).unwrap_or_else(|e| panic!("{source}: {e}"));
    session.update(NOW).unwrap();
    session
}

fn inside_over(session: &mut Session, from: f64, seconds: f64) -> Vec<[i32; 2]> {
    let looks = (seconds / 0.05).round() as usize;
    let look = |k| {
        session.seek(from + 0.05 * k as f64).unwrap();
        darkness(session, INSIDE, 1.0)
    };
    (0..looks).map(look).collect()
}

fn is_apart(seen: &[[i32; 2]]) -> bool {
    seen.iter().any(|now| now[0].abs_diff(now[1]) > 2)
}

const BLACK_BOX: &str = "Rectangle().fill(#000000).frame(width: 120, height: 48)";

fn faded(opacity: &str, curve: &str) -> String {
    format!("VStack {{ {BLACK_BOX}.opacity({opacity}).animation({curve}, for: .all) }}.padding(leading: 40, top: 32)")
}

#[test]
fn a_view_whose_opacity_starts_below_nothing_comes_back() {
    let mut failures = Vec::new();
    for way in [SpringWay::Expression, SpringWay::Keys] {
        set_spring_way(way, 0);
        for opacity in ["on ? 1 : 0", "on ? 1 : 0.02"] {
            let name = format!("opacity {opacity}, {way:?}");
            let mut session = on_white(&faded(opacity, CURVE_BEYOND));
            turn(&mut session, true, NOW + 1.0);
            let seen = inside_over(&mut session, NOW + 1.0, 0.5);
            if is_apart(&seen) || seen.last() != Some(&[255, 255]) {
                failures.push(format!("{name}: {seen:?}"));
            }
        }
        for turned in [0.2, 0.25] {
            let name = format!("opacity turned back after {turned}, {way:?}");
            let curve = format!("on ? {CURVE_BOUNCY} : {CURVE_BOUNCY}.delay(0.4)");
            let mut session = on_white(&faded("on ? 0 : 1", &curve));
            turn(&mut session, true, NOW + 1.0);
            let back = NOW + 1.0 + turned;
            session.seek(back).unwrap();
            turn(&mut session, false, back);
            let seen = inside_over(&mut session, back, 1.0);
            if is_apart(&seen) || seen.last().unwrap()[1] < 250 {
                failures.push(format!("{name}: {seen:?}"));
            }
        }
    }
    set_spring_way(SpringWay::Expression, 0);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_view_that_comes_and_leaves_with_a_bounce_is_drawn_like_the_reference() {
    let mut failures = Vec::new();
    for way in [SpringWay::Expression, SpringWay::Keys] {
        set_spring_way(way, 0);
        for curve in ["show", "reach"] {
            for own in [None, Some(("on ? 1 : 0.6", CURVE_BOUNCY)), Some(("on ? 1 : 0", CURVE_BEYOND))] {
                let opacity =
                    own.map_or(String::new(), |(own, curve)| format!(".opacity({own}).animation({curve}, for: .all)"));
                let name = format!("transition by {curve}{opacity}, {way:?}");
                let view = format!(
                    "if shown {{ VStack {{ {BLACK_BOX} }}.padding(leading: 40, top: 32){opacity}.transition(.fade) }}"
                );
                let mut session = on_white(&view);
                for (k, comes) in [true, false].into_iter().enumerate() {
                    let from = NOW + 1.0 + 2.0 * k as f64;
                    session.send(curve, &[boolean(comes)]).unwrap();
                    session.update(from).unwrap();
                    let mut seen = inside_over(&mut session, from, 0.1);
                    turn(&mut session, comes, from + 0.1);
                    seen.extend(inside_over(&mut session, from + 0.1, 0.8));
                    let end = seen.last().unwrap()[1];
                    if is_apart(&seen) || if comes { end < 250 } else { end > 0 } {
                        failures.push(format!("{name}, comes {comes}: {seen:?}"));
                    }
                }
            }
        }
    }
    set_spring_way(SpringWay::Expression, 0);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_shadow_whose_color_goes_fades_out_and_leaves_no_visual() {
    let mut failures = Vec::new();
    for (kind, look) in SHADED_LOOKS.into_iter().enumerate() {
        for (way, color) in [".black.opacity(on ? 0 : 0.25)", "on ? .clear : #1e88e580"].into_iter().enumerate() {
            for scale in [1.0, 1.25, 1.5] {
                let name = format!("fading shadow {kind}.{way}@{scale}");
                let shadow = format!(".shadow({color}, radius: 12, y: 4)");
                let [session, plain] =
                    [&*shadow, ""].map(|shadow| open(&page_with_a_shadow(look, shadow), 200.0, 120.0, scale).unwrap());
                leaves_no_visual(session, plain, &name, scale, &mut failures);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_shadow_that_cannot_be_seen_gets_no_visual_while_its_radius_moves() {
    for look in SHADED_LOOKS {
        let shadow = ".shadow(.clear, radius: on ? 12 : 4, y: 4)";
        let mut session = open(&page_with_a_shadow(look, shadow), 200.0, 120.0, 1.0).unwrap();
        session.update(NOW).unwrap();
        let before = (session.visual_count(), session.created_count());
        session.set("on", &boolean(true)).unwrap();
        session.update(NOW + 1.0).unwrap();
        session.seek(NOW + 1.5).unwrap();
        assert_eq!((session.visual_count(), session.created_count()), before, "{look}");
        assert_eq!(session.next(), f64::INFINITY, "{look}");
    }
}
