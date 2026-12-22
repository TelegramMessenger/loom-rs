#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};

use loom_engine::ffi::{LOOM_VALUE_BOOL, LoomValue, LoomValueAs};
use loom_windows::{Material, MaterialShape, Picture, Session, ThemeColor, compare_near};

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 480.0;
const NOW: f64 = 1_750_000_000.0;
const TOLERANCE: u8 = 2;
const FALLBACK: u32 = 0xff2080f0;
const RED: u32 = 0xffe53935;
const GREEN: u32 = 0xff43a047;
const CLEARER: u32 = 0x80e53935;

const PAGE: &str = r##"title "Materials"
state shown = true
state round = false
VStack(spacing: 8, alignment: .leading) {
    if shown {
        Rect().frame(width: 120, height: 40).background(.header)
        Rect().frame(width: 120, height: 40).background(.header).cornerRadius(12)
        Rect().frame(width: 120, height: 40).background(.header).border("#000000", width: 3, background: .inner)
        Rect().frame(width: 120, height: 40).background(.header).cornerRadius(10).border("#000000", width: 2)
        Rect().frame(width: 60, height: 60).fill(.header)
        Circle().frame(width: 40, height: 40).fill(.header)
        HStack { Text("Row") }.padding(8).background(.header).cornerRadius(round ? 4 : 16).animation(.smooth)
    }
    Rect().frame(width: 120, height: 20).background("#43a047")
}
"##;

const SQUARE: &str = r##"title "Square"
VStack(spacing: 8, alignment: .leading) {
    Rect().frame(width: 120, height: 40).background(.header)
    Rect().frame(width: 60, height: 60).fill(.header)
    HStack { Text("Row") }.padding(8).background(.header)
    Rect().frame(width: 120, height: 20).background(.other)
}
"##;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn boolean(value: bool) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: value } }
}

fn header(color: u32, material: &str) -> [ThemeColor<'_>; 2] {
    [ThemeColor { name: "header", color, material }, ThemeColor { name: "other", color: GREEN, material: "" }]
}

fn open(source: &str, theme: &[ThemeColor], materials: &[Material]) -> Session {
    loom_windows::image_folder(&root().join("tests/drawing/images"));
    let mut session = Session::open(source, WIDTH, HEIGHT, 1.5).unwrap();
    session.set_materials(materials).unwrap();
    session.set_theme(theme).unwrap();
    session
}

fn flat(color: u32) -> Material<'static> {
    Material { name: "test", shape: MaterialShape::Flat, color, blur: 0.0 }
}

fn fading(color: u32) -> Material<'static> {
    Material { name: "test", shape: MaterialShape::Fading, color, blur: 0.0 }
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
    session.set_theme(&header(FALLBACK, "test")).unwrap();
    assert_eq!(session.material_count(), 1);
    session.check_against_fresh().unwrap();
    same("into", &session.capture().unwrap(), &picture_of(PAGE, &header(FALLBACK, "test"), &[flat(RED)]));

    session.set_theme(&header(GREEN, "")).unwrap();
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
fn a_material_comes_back_after_a_lost_device_and_a_new_scale() {
    loom_windows::set_removable_device(true);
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
