#![cfg(windows)]

use std::collections::HashSet;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use loom_engine::ffi::{LOOM_VALUE_BOOL, LoomValue, LoomValueAs};
use loom_windows::{Material, MaterialShape, Picture, Session, ThemeColor, compare, compare_near};

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 480.0;
const NOW: f64 = 1_750_000_000.0;
const TOLERANCE: u8 = 2;
const FALLBACK: u32 = 0xff2080f0;
const RED: u32 = 0xffe53935;
const GREEN: u32 = 0xff43a047;
const CLEARER: u32 = 0x80e53935;

const PAGE: &str = r#"extern color header

component Page(shown: bool = true, round: bool = false) {
    VStack(spacing: 8) {
        if shown {
            Rectangle().frame(width: 120, height: 40).fill(.header)
            Rectangle().frame(width: 120, height: 40).fill(.header).cornerRadius(12)
            Rectangle()
                .frame(width: 120, height: 40)
                .fill(.header)
                .border(#000, 3, background: .inner)
            Rectangle().frame(width: 120, height: 40).fill(.header).cornerRadius(10).border(#000, 2)
            Rectangle().frame(width: 60, height: 60).fill(.header)
            Circle().frame(width: 40, height: 40).fill(.header)
            HStack(spacing: 8) { Text("Row") }
                .padding(8)
                .background(.header)
                .cornerRadius(round ? 4 : 16)
                .animation(.spring(duration: 0.5), for: .all)
        }
        Rectangle().frame(width: 120, height: 20).fill(#43a047)
    }.justify(.center)
}"#;

const SQUARE: &str = r#"extern color header, other

component Page {
    VStack(spacing: 8) {
        Rectangle().frame(width: 120, height: 40).fill(.header)
        Rectangle().frame(width: 60, height: 60).fill(.header)
        HStack(spacing: 8) { Text("Row") }.padding(8).background(.header)
        Rectangle().frame(width: 120, height: 20).fill(.other)
    }.justify(.center)
}"#;

const STRIPES: &str = r"extern color header

component Page {
    ZStack(alignment: .top) {
        VStack(alignment: .center) {
            for n in range(12) {
                Rectangle().frame(width: 360, height: 40).fill(n % 2 == 0 ? #e53935 : #1e88e5)
            }
        }
        Rectangle().frame(width: 300, height: 120).fill(.header)
    }
}";

const TWO_COLORS: &str = r"extern color header

component Page {
    ZStack(alignment: .topLeading) {
        HStack {
            Rectangle().frame(width: 180, height: 200).fill(#000)
            Rectangle().frame(width: 180, height: 200).fill(#fff)
        }
        Rectangle().frame(width: 360, height: 200).fill(.header)
    }
}";

const NARROW_STRIPES: &str = r"extern color header

component Page {
    ZStack(alignment: .topLeading) {
        HStack {
            for n in range(6) {
                Rectangle().frame(width: 60, height: 200).fill(n % 2 == 0 ? #000 : #fff)
            }
        }
        Rectangle().frame(width: 360, height: 200).fill(.header)
    }
}";

static ONE_REMOVABLE_DEVICE_IN_A_PROCESS: Mutex<()> = Mutex::new(());

fn removable_device() -> MutexGuard<'static, ()> {
    let alone = ONE_REMOVABLE_DEVICE_IN_A_PROCESS.lock().unwrap_or_else(PoisonError::into_inner);
    loom_windows::set_removable_device(true);
    alone
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn boolean(value: bool) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: value } }
}

fn header(color: u32, material: &str) -> [ThemeColor<'_>; 2] {
    [ThemeColor { name: "header", color, material }, ThemeColor { name: "other", color: GREEN, material: "" }]
}

fn wear_until(session: &mut Session, theme: &[ThemeColor], settled: f64) {
    session.set_theme(theme).unwrap();
    session.update(settled).unwrap();
}

fn open(page: &str, theme: &[ThemeColor], materials: &[Material]) -> Session {
    loom_windows::image_folder(&root().join("tests/drawing/images"));
    let mut session = Session::open(&format!("// converted\n{page}"), WIDTH, HEIGHT, 1.5).unwrap();
    session.set_materials(materials).unwrap();
    wear_until(&mut session, theme, NOW - 2.0);
    session
}

fn flat(color: u32) -> Material<'static> {
    Material { name: "test", shape: MaterialShape::Flat, color, blur: 0.0 }
}

fn fading(color: u32) -> Material<'static> {
    Material { name: "test", shape: MaterialShape::Fading, color, blur: 0.0 }
}

fn acrylic(tint: u32, opacity: f64, luminosity: f64) -> Material<'static> {
    Material { name: "test", shape: MaterialShape::Acrylic { opacity, luminosity }, color: tint, blur: 0.0 }
}

fn presenter_blur(tint: u32, saturation: f64) -> Material<'static> {
    Material { name: "test", shape: MaterialShape::PresenterBlur { saturation }, color: tint, blur: 0.0 }
}

fn plain(behind: &str) -> String {
    format!(
        "extern color header\ncomponent Page {{\n    ZStack(alignment: .topLeading) {{\n        Rectangle().frame(width: 360, height: 200).fill({behind})\n        Rectangle().frame(width: 300, height: 160).fill(.header)\n    }}\n}}\n"
    )
}

fn mean(picture: &Picture, across: Range<usize>, down: Range<usize>) -> [f64; 3] {
    let count = (across.len() * down.len()) as f64;
    let rows = down.map(|y| &picture.pixels()[y * picture.width() as usize..][across.clone()]);
    let sums = rows.flatten().fold([0; 3], |sums: [u32; 3], pixel| {
        let [blue, green, red, _] = pixel.to_le_bytes();
        [sums[0] + u32::from(red), sums[1] + u32::from(green), sums[2] + u32::from(blue)]
    });
    sums.map(|sum| f64::from(sum) / count)
}

fn same(name: &str, drawn: &Picture, expected: &Picture) {
    if let Some(difference) = compare_near(drawn, expected, TOLERANCE) {
        let folder = root().join("target/loom-windows");
        fs::create_dir_all(&folder).unwrap();
        drawn.save_png(&folder.join(format!("{name}.drawn.png"))).unwrap();
        expected.save_png(&folder.join(format!("{name}.expected.png"))).unwrap();
        panic!("{name}: {} pixels differ, by up to {}", difference.pixels, difference.largest);
    }
}

fn picture_of(source: &str, theme: &[ThemeColor], materials: &[Material]) -> Picture {
    open(source, theme, materials).capture().unwrap()
}

#[test]
fn a_material_is_drawn_in_place_of_its_color() {
    let worn = picture_of(SQUARE, &header(FALLBACK, "test"), &[flat(CLEARER)]);
    let plain = picture_of(SQUARE, &header(CLEARER, ""), &[]);
    same("material in place", &worn, &plain);

    let mut session = open(PAGE, &header(FALLBACK, "test"), &[flat(FALLBACK)]);
    let fallback = picture_of(PAGE, &header(FALLBACK, ""), &[]);
    same("material of the fallback's color", &session.capture().unwrap(), &fallback);
    session.check_against_fresh().unwrap();
}

#[test]
fn a_name_the_renderer_does_not_know_draws_its_color() {
    let mut session = open(PAGE, &header(FALLBACK, "unknown"), &[flat(RED)]);
    assert_eq!(session.material_count(), 0);
    same("unknown material", &session.capture().unwrap(), &picture_of(PAGE, &header(FALLBACK, ""), &[]));
    session.check_against_fresh().unwrap();
}

#[test]
fn every_item_of_a_material_shares_one_brush() {
    let mut session = open(PAGE, &header(FALLBACK, "test"), &[flat(RED)]);
    assert_eq!(session.material_count(), 1);
    let plain = open(PAGE, &header(FALLBACK, ""), &[]);
    assert_eq!(session.brush_count(), plain.brush_count());

    session.set("shown", &boolean(false)).unwrap();
    session.update(NOW).unwrap();
    assert_eq!(session.material_count(), 0, "the material outlived its last item");
    session.check_against_fresh().unwrap();
    session.set("shown", &boolean(true)).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert_eq!(session.material_count(), 1);
    session.check_against_fresh().unwrap();
}

#[test]
fn a_new_color_of_a_material_changes_its_brush_in_place() {
    let mut session = open(PAGE, &header(FALLBACK, "test"), &[flat(RED)]);
    let (created, repaints) = (session.created_count(), session.repaint_count());
    session.set_materials(&[flat(GREEN)]).unwrap();
    assert_eq!(session.created_count(), created, "a new color made something");
    assert_eq!(session.repaint_count(), repaints);
    session.check_against_fresh().unwrap();
    same("recolored", &session.capture().unwrap(), &picture_of(PAGE, &header(FALLBACK, "test"), &[flat(GREEN)]));

    session.set_materials(&[fading(GREEN)]).unwrap();
    assert_eq!(session.created_count(), created + 1, "a new shape of material made more than its brush");
    assert_eq!(session.material_count(), 1);
    session.check_against_fresh().unwrap();
    same("reshaped", &session.capture().unwrap(), &picture_of(PAGE, &header(FALLBACK, "test"), &[fading(GREEN)]));

    session.set_materials(&[fading(RED)]).unwrap();
    session.check_against_fresh().unwrap();
    let expected = picture_of(PAGE, &header(FALLBACK, "test"), &[fading(RED)]);
    same("faded and recolored", &session.capture().unwrap(), &expected);
}

#[test]
fn a_material_taken_away_or_given_draws_what_a_fresh_view_draws() {
    let mut session = open(PAGE, &header(FALLBACK, "test"), &[flat(RED)]);
    session.set_materials(&[]).unwrap();
    assert_eq!(session.material_count(), 0);
    session.check_against_fresh().unwrap();
    same("taken away", &session.capture().unwrap(), &picture_of(PAGE, &header(FALLBACK, ""), &[]));

    session.set_materials(&[flat(RED)]).unwrap();
    assert_eq!(session.material_count(), 1);
    session.check_against_fresh().unwrap();
    same("given", &session.capture().unwrap(), &picture_of(PAGE, &header(FALLBACK, "test"), &[flat(RED)]));
}

#[test]
fn a_new_theme_moves_items_into_and_out_of_a_material() {
    let mut session = open(PAGE, &header(FALLBACK, ""), &[flat(RED)]);
    assert_eq!(session.material_count(), 0);
    wear_until(&mut session, &header(FALLBACK, "test"), NOW);
    assert_eq!(session.material_count(), 1);
    session.check_against_fresh().unwrap();
    same("into", &session.capture().unwrap(), &picture_of(PAGE, &header(FALLBACK, "test"), &[flat(RED)]));

    wear_until(&mut session, &header(GREEN, ""), NOW + 2.0);
    assert_eq!(session.material_count(), 0);
    session.check_against_fresh().unwrap();
    same("out of", &session.capture().unwrap(), &picture_of(PAGE, &header(GREEN, ""), &[]));
}

#[test]
fn a_moving_item_keeps_its_material() {
    let mut session = open(PAGE, &header(FALLBACK, "test"), &[flat(RED)]);
    session.update(NOW).unwrap();
    session.set("round", &boolean(true)).unwrap();
    session.update(NOW + 1.0).unwrap();
    session.seek(NOW + 1.1).unwrap();
    session.check_against_fresh().unwrap();
    session.set_materials(&[fading(GREEN)]).unwrap();
    session.check_against_fresh().unwrap();
    session.seek(NOW + 3.0).unwrap();
    assert_eq!(session.material_count(), 1);
    session.check_against_fresh().unwrap();
}

#[test]
fn acrylic_over_a_plain_color_has_the_numbers_of_its_recipe() {
    let mut failures = Vec::new();
    for (behind, tint, opacity, luminosity, expected) in [
        ("#f3f3f3", 0xfffcfcfc, 0.0, 1.0, [249.5, 249.5, 249.5]),
        ("#f3f3f3", 0xff3080ff, 0.4, 0.5, [164.5, 181.6, 208.7]),
        ("#f3f3f3", 0xff2c2c2c, 0.15, -1.0, [185.7, 185.7, 185.7]),
        ("#e53935", 0xff3080ff, 0.4, 0.5, [157.0, 87.2, 134.7]),
        ("#43a047", 0xff3080ff, 0.4, 0.5, [60.8, 146.3, 143.0]),
        ("#1e88e5", 0xfffcfcfc, 0.0, 1.0, [247.4, 250.1, 252.5]),
    ] {
        let drawn = picture_of(&plain(behind), &header(FALLBACK, "test"), &[acrylic(tint, opacity, luminosity)]);
        let mean = mean(&drawn, 100..350, 50..190);
        if mean.iter().zip(expected).any(|(drawn, expected)| (drawn - expected).abs() > 1.0) {
            failures
                .push(format!("{tint:08x} at {opacity} and {luminosity} over {behind}: {mean:.1?}, not {expected:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn acrylic_and_blur_take_in_30_points_of_what_is_behind_them() {
    for material in [acrylic(FALLBACK, 0.0, 0.0), presenter_blur(0, 1.0)] {
        let drawn = picture_of(TWO_COLORS, &header(FALLBACK, "test"), &[material]);
        let across: Vec<f64> = [-60, -30, -15, 0, 15, 30, 60]
            .map(|x: i32| (270 + x * 3 / 2) as usize)
            .map(|x| mean(&drawn, x - 1..x + 1, 60..240)[0])
            .to_vec();
        let expected = [8.3, 42.2, 79.7, 127.5, 175.3, 212.8, 246.8];
        let furthest =
            across.iter().zip(expected).map(|(drawn, expected)| (drawn - expected).abs()).fold(0.0, f64::max);
        assert!(furthest <= 6.0, "{:?}: {across:.1?}, not {expected:?}", material.shape);
    }
}

#[test]
fn acrylic_and_blur_leave_of_narrow_stripes_what_30_points_leave() {
    let mut failures = Vec::new();
    for material in [acrylic(FALLBACK, 0.0, 0.0), presenter_blur(0, 1.0)] {
        let drawn = picture_of(NARROW_STRIPES, &header(FALLBACK, "test"), &[material]);
        let [dark, light] = [225, 315].map(|x: usize| mean(&drawn, x - 1..x + 1, 60..240)[0]);
        if (dark - 80.3).abs() > 6.0 || (light - 174.7).abs() > 6.0 {
            failures.push(format!("{:?}: {dark:.1} and {light:.1}, not 80.3 and 174.7", material.shape));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn blur_over_a_plain_color_has_the_numbers_of_its_recipe_and_no_noise() {
    let mut failures = Vec::new();
    for (behind, saturation, tint, expected) in [
        ("#f3f3f3", 1.7, 0x3400_0000, [193.4, 193.4, 193.4]),
        ("#8090a0", 1.7, 0x3400_0000, [94.2, 115.9, 137.5]),
        ("#8090a0", 1.7, 0x7878_7878, [119.1, 133.5, 147.9]),
        ("#e53935", 1.7, 0x3400_0000, [255.0, 25.1, 19.7]),
        ("#1e88e5", 1.7, 0x7878_7878, [39.0, 134.4, 218.1]),
        ("#1e88e5", 0.0, 0x3400_0000, [95.6, 95.6, 95.6]),
        ("#8090a0", 1.7, 0x7820_a060, [77.7, 152.4, 136.6]),
        ("#e53935", 1.7, 0x7820_a060, [186.6, 92.0, 58.3]),
        ("#1e88e5", 0.4, 0x7820_a060, [59.6, 142.2, 131.8]),
    ] {
        let drawn = picture_of(&plain(behind), &header(FALLBACK, "test"), &[presenter_blur(tint, saturation)]);
        let row = drawn.width() as usize * 120;
        let shades: HashSet<_> = drawn.pixels()[row + 100..row + 350].iter().collect();
        let mean = mean(&drawn, 100..350, 50..190);
        if shades.len() > 1 || mean.iter().zip(expected).any(|(drawn, expected)| (drawn - expected).abs() > 1.0) {
            failures.push(format!(
                "{tint:08x} and {saturation} over {behind}: {mean:.1?} in {} shades, not {expected:?}",
                shades.len()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn saturated_and_tinted(pixel: u32, saturation: f64, tint: u32) -> [f64; 3] {
    let [blue, green, red, _] = pixel.to_le_bytes().map(f64::from);
    let [tint_blue, tint_green, tint_red, covers] = tint.to_le_bytes().map(f64::from);
    let light = 0.213 * red + 0.715 * green + 0.072 * blue;
    [(red, tint_red), (green, tint_green), (blue, tint_blue)].map(|(channel, tint)| {
        let saturated = light + (channel - light) * saturation;
        (saturated * (1.0 - covers / 255.0) + tint * covers / 255.0).clamp(0.0, 255.0)
    })
}

#[test]
fn a_blur_with_its_recipe_is_the_plain_blur_saturated_and_then_tinted() {
    let blurred = picture_of(STRIPES, &header(FALLBACK, "test"), &[presenter_blur(0, 1.0)]);
    for (tint, saturation) in
        [(0x3400_0000, 1.7), (0x7878_7878, 1.7), (0x3400_0000, 0.4), (0x7820_a060, 1.7), (0x7820_a060, 0.4)]
    {
        let drawn = picture_of(STRIPES, &header(FALLBACK, "test"), &[presenter_blur(tint, saturation)]);
        let mut furthest: f64 = 0.0;
        for y in 4..176 {
            for at in (y * drawn.width() as usize..).skip(50).take(440) {
                let [blue, green, red, _] = drawn.pixels()[at].to_le_bytes().map(f64::from);
                let expected = saturated_and_tinted(blurred.pixels()[at], saturation, tint);
                for (drawn, expected) in [red, green, blue].into_iter().zip(expected) {
                    furthest = furthest.max((drawn - expected).abs());
                }
            }
        }
        assert!(furthest <= 2.0, "{tint:08x} at {saturation}: {furthest:.1} from its recipe");
    }
}

#[test]
fn a_new_tint_or_saturation_changes_a_blur_in_place() {
    let mut session = open(PAGE, &header(FALLBACK, "test"), &[presenter_blur(0x3400_0000, 1.7)]);
    let (created, repaints) = (session.created_count(), session.repaint_count());
    for (tint, saturation) in [(0x7878_7878, 1.7), (0x7878_7878, 0.0)] {
        session.set_materials(&[presenter_blur(tint, saturation)]).unwrap();
        assert_eq!((session.created_count(), session.repaint_count()), (created, repaints));
        session.check_against_fresh().unwrap();
        let expected = picture_of(PAGE, &header(FALLBACK, "test"), &[presenter_blur(tint, saturation)]);
        same("blur recolored", &session.capture().unwrap(), &expected);
    }
    session.set_materials(&[acrylic(FALLBACK, 0.4, 0.5)]).unwrap();
    assert_eq!(session.created_count(), created + 1, "an acrylic for a blur made more than its brush");
    session.check_against_fresh().unwrap();
}

#[test]
fn a_kind_or_a_saturation_that_means_nothing_is_refused() {
    let mut session = open(STRIPES, &header(FALLBACK, "test"), &[presenter_blur(0x3400_0000, 1.7)]);
    let before = session.capture().unwrap();
    let unknown = Material { shape: MaterialShape::PresenterUnknown, ..presenter_blur(0x3400_0000, 1.0) };
    for refused in [unknown, presenter_blur(0, f64::NAN), presenter_blur(0, f64::INFINITY)] {
        assert!(session.set_materials(&[refused]).is_err(), "{:?} was taken", refused.shape);
    }
    same("after a refusal", &session.capture().unwrap(), &before);
    let picture = |saturation| picture_of(STRIPES, &header(FALLBACK, "test"), &[presenter_blur(0, saturation)]);
    for (given, held) in [(-1.0, 0.0), (5.0, 2.0)] {
        same("held", &picture(given), &picture(held));
    }
}

#[test]
fn a_blur_costs_what_an_acrylic_does_in_a_thousand_rows() {
    for (corners, objects, visuals) in [("", 1002, 1001), (".cornerRadius(6)", 4002, 2001)] {
        let row = format!("Rectangle().frame(width: 300, height: 20).fill(.header){corners}");
        let page = format!("extern color header\ncomponent Page {{ VStack {{ for n in range(1000) {{ {row} }} }} }}\n");
        let counts = |name, materials: &[Material]| {
            let session = open(&page, &header(FALLBACK, name), materials);
            (session.created_count(), session.visual_count())
        };
        let color = counts("", &[]);
        let acrylic = counts("test", &[acrylic(FALLBACK, 0.4, 0.5)]);
        let blur = counts("test", &[presenter_blur(0x3400_0000, 1.7)]);
        assert_eq!([color, acrylic, blur], [(objects, visuals); 3], "color, acrylic and blur");
    }
}

#[test]
fn a_translucent_fallback_stays_translucent() {
    for corners in ["", ".cornerRadius(12)"] {
        let page = STRIPES.replace(".fill(.header)", &format!(".fill(.header){corners}"));
        let mut session = open(&page, &header(0x667a_8a96, "test"), &[presenter_blur(0x3400_0000, 1.7)]);
        session.set_materials(&[]).unwrap();
        let drawn = session.capture().unwrap();
        same("translucent fallback", &drawn, &picture_of(&page, &header(0x667a_8a96, ""), &[]));
        let stripes = [20..40, 80..100].map(|down| mean(&drawn, 200..340, down));
        assert_ne!(stripes[0], stripes[1], "the stripes don't show through");
    }
}

#[test]
fn a_blur_comes_back_after_a_lost_device() {
    let _alone = removable_device();
    let mut session = open(STRIPES, &header(FALLBACK, "test"), &[presenter_blur(0x3400_0000, 1.7)]);
    let before = session.capture().unwrap();
    let down: HashSet<_> = (5..175).map(|y| before.pixels()[before.width() as usize * y + 270]).collect();
    assert!(down.len() > 2, "the blur is flat: {down:x?}");
    assert!(session.lose_device());
    session.recover().unwrap();
    assert!(compare(&session.capture().unwrap(), &before, 1).is_none(), "the blur changed with the device");
    session.check_against_fresh().unwrap();
    loom_windows::set_removable_device(false);
}

#[test]
fn acrylic_and_its_noise_come_back_after_a_lost_device() {
    let _alone = removable_device();
    for opacity in [0.4, 1.0] {
        let mut session = open(STRIPES, &header(FALLBACK, "test"), &[acrylic(FALLBACK, opacity, 0.5)]);
        let before = session.capture().unwrap();
        let row = before.width() as usize * 90;
        let shades: HashSet<_> = before.pixels()[row + 200..row + 340].iter().collect();
        assert!(shades.len() > 2, "the acrylic at {opacity} is its fallback or has no noise: {shades:x?}");
        assert!(session.lose_device());
        session.recover().unwrap();
        let changed = compare(&session.capture().unwrap(), &before, 1);
        assert!(changed.is_none(), "the acrylic at {opacity} changed with the device");
        session.check_against_fresh().unwrap();
    }
    loom_windows::set_removable_device(false);
}

#[test]
fn acrylic_first_drawn_on_a_lost_device_gets_its_noise_with_the_next_one() {
    let _alone = removable_device();
    for opacity in [0.4, 1.0] {
        let given = [acrylic(FALLBACK, opacity, 0.5)];
        let expected = picture_of(STRIPES, &header(FALLBACK, "test"), &given);
        let mut session = open(STRIPES, &header(FALLBACK, "test"), &[flat(RED)]);
        assert!(session.lose_device());
        session.set_materials(&given).unwrap();
        session.recover().unwrap();
        let changed = compare(&session.capture().unwrap(), &expected, 1);
        assert!(changed.is_none(), "the acrylic at {opacity} is not what it is on a device");
        session.check_against_fresh().unwrap();
    }
    loom_windows::set_removable_device(false);
}

#[test]
fn a_material_comes_back_after_a_lost_device_and_a_new_scale() {
    let _alone = removable_device();
    let mut session = open(PAGE, &header(FALLBACK, "test"), &[flat(RED)]);
    assert!(session.lose_device());
    session.recover().unwrap();
    assert_eq!(session.material_count(), 1);
    session.check_against_fresh().unwrap();
    loom_windows::set_removable_device(false);
    session.rescale(2.0).unwrap();
    assert_eq!(session.material_count(), 1);
    session.check_against_fresh().unwrap();
    session.reopen().unwrap();
    assert_eq!(session.material_count(), 1);
    session.check_against_fresh().unwrap();
}
