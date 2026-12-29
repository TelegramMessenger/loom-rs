#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::thread::sleep;
use std::time::{Duration, Instant};

use loom_engine::ffi::{LOOM_VALUE_BOOL, LOOM_VALUE_INT, LoomValue, LoomValueAs};
use loom_windows::{
    Controls, Given, Material, MaterialShape, Picture, Replaces, Session, ThemeColor, compare, compare_near,
    set_given_device, set_removable_device, set_shared_device,
};

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 640.0;
const NOW: f64 = 1_750_000_000.0;
const TOLERANCE: u8 = 2;
const MOTION_TOLERANCE: u8 = 3;
const HAIRLINE_TOLERANCE: u8 = 24;
const CUT_EDGE_TOLERANCE: u8 = 3;

static THE_ONE_REMOVABLE_DEVICE_OF_A_PROCESS: Mutex<()> = Mutex::new(());

fn removable_device() -> MutexGuard<'static, ()> {
    let turn = THE_ONE_REMOVABLE_DEVICE_OF_A_PROCESS.lock().unwrap_or_else(|failed| failed.into_inner());
    set_removable_device(true);
    turn
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn pages(folders: &[&str]) -> Vec<PathBuf> {
    let mut pages = Vec::new();
    for folder in folders {
        let mut found: Vec<PathBuf> = fs::read_dir(root().join("tests/drawing").join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "loom"))
            .collect();
        found.sort();
        pages.extend(found);
    }
    pages
}

fn open(page: &str, scale: f64) -> Session {
    open_source(&format!("// converted\n{page}"), scale)
}

fn open_file(page: &Path, scale: f64) -> Session {
    open_source(&fs::read_to_string(page).unwrap(), scale)
}

fn open_source(source: &str, scale: f64) -> Session {
    loom_windows::image_folder(&root().join("tests/drawing/images"));
    Session::open(source, WIDTH, HEIGHT, scale).unwrap()
}

fn boolean(value: bool) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: value } }
}

fn integer(value: i64) -> LoomValue {
    LoomValue { kind: LOOM_VALUE_INT, as_: LoomValueAs { integer: value } }
}

fn differs(session: &mut Session, name: &str, tolerance: u8) -> Option<String> {
    let drawn = session.capture().unwrap_or_else(|e| panic!("{name}: the capture failed: {e}"));
    let reference = session.reference().unwrap_or_else(|e| panic!("{name}: the reference failed: {e}"));
    let difference = compare_near(&drawn, &reference, tolerance)?;
    let folder = root().join("target/loom-windows");
    fs::create_dir_all(&folder).unwrap();
    let save = |picture: &Picture, kind: &str| picture.save_png(&folder.join(format!("{name}.{kind}.png"))).unwrap();
    save(&drawn, "drawn");
    save(&reference, "reference");
    Some(format!("{name}: {} pixels differ, by up to {}", difference.pixels, difference.largest))
}

fn stem(path: &Path) -> String {
    path.file_stem().unwrap().to_string_lossy().into_owned()
}

fn page_tolerance(page: &Path) -> u8 {
    let folder = page.parent().and_then(Path::file_name).unwrap().to_string_lossy();
    match (&*folder, stem(page).as_str()) {
        ("hairlines", _) => HAIRLINE_TOLERANCE,
        ("edges", "clipped" | "shadows") => CUT_EDGE_TOLERANCE,
        _ => TOLERANCE,
    }
}

#[test]
fn a_lost_device_draws_every_surface_again() {
    let _turn = removable_device();
    draws_every_surface_again("lost");
}

#[test]
fn a_lost_device_of_the_app_draws_every_surface_again() {
    let _turn = removable_device();
    set_given_device(Given::Device);
    draws_every_surface_again("lost by the app");
    set_given_device(Given::NoFunction);
}

fn draws_every_surface_again(how: &str) {
    let mut failures = Vec::new();
    for page in pages(&["pages", "edges", "text"]) {
        let name = format!("{how} {}", stem(&page));
        let mut session = open_file(&page, 1.5);
        let repaints = session.repaint_count();
        assert!(session.lose_device(), "{name}: the device was not removed");
        session.recover().unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(session.repaint_count(), repaints + 1, "{name}: the renderer did not draw again");
        session.check_against_fresh().unwrap_or_else(|e| panic!("{name}: {e}"));
        failures.extend(differs(&mut session, &name, page_tolerance(&page)));
    }

    let mut session = open_file(&root().join("tests/drawing/pages/rectangles.loom"), 1.25);
    let repaints = session.repaint_count();
    assert!(session.lose_device());
    session.set("rows", &integer(5)).unwrap();
    session.set("flip", &boolean(true)).unwrap();
    session.update(NOW).unwrap();
    session.recover().unwrap();
    assert!(session.repaint_count() > repaints, "a change after the loss did not draw again");
    session.check_against_fresh().unwrap();
    failures.extend(differs(&mut session, &format!("{how} while changing"), TOLERANCE));

    let mut session = open(
        r#"component Page {
    Segments(1) {
        Option(0) { Text("One") }
        Option(1) { Text("Two") }
    }.frame(width: 200)
}"#,
        1.5,
    );
    session.set_controls(Controls::default()).unwrap();
    let before = session.capture().unwrap();
    assert!(session.lose_device());
    session.recover().unwrap();
    assert!(compare_near(&session.capture().unwrap(), &before, 0).is_none(), "the titles of a control are not back");
    set_removable_device(false);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_page_that_changes_while_its_device_is_lost_draws_all_of_it() {
    let source = r#"extern image photo

component Page(n: int = 0) {
    VStack(spacing: 8, alignment: .center) {
        Text("First \(n)")
        Text("Second \(n)")
        Rectangle().frame(width: 40, height: 40).fill(n > 0 ? #c00000 : #0000c0)
        if n > 0 {
            Rectangle().frame(width: 60, height: 20).fill(#00a000)
            Rectangle().frame(width: 60, height: 60).fill(.conic([#e53935, #1e88e5, #e53935]))
            Text { Span("Hidden").spoiler() }
            Image(.photo).frame(width: 40, height: 40)
        }
    }.justify(.center).frame(width: 360, height: 400)
}"#;
    let _turn = removable_device();
    let mut session = open(source, 1.5);
    session.update(NOW).unwrap();
    assert!(session.lose_device());
    session.set("n", &integer(1)).unwrap();
    session.update(NOW + 1.0).unwrap();
    session.recover().unwrap();
    session.check_against_fresh().unwrap();
    session.set("n", &integer(2)).unwrap();
    session.update(NOW + 2.0).unwrap();
    session.check_against_fresh().unwrap();
    set_removable_device(false);
}

#[test]
fn a_page_leaves_its_lost_device_to_whoever_replaces_it() {
    let source = r#"component Page(n: int = 0) {
    VStack(spacing: 8, alignment: .center) {
        Text("First \(n)")
        Text { Span("Hidden").spoiler() }
    }.justify(.center).frame(width: 360, height: 400)
}"#;
    let _turn = removable_device();
    let mut session = open(source, 1.5);
    session.update(NOW).unwrap();
    assert!(session.lose_device());
    session.set("n", &integer(1)).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert!(session.device_is_lost(), "the page replaced its device at the end of an update");
    session.shake();
    assert!(session.device_is_lost(), "the page replaced its device to move the dots of a spoiler");
    session.recover().unwrap();
    session.check_against_fresh().unwrap();
    set_removable_device(false);
}

#[test]
fn the_dots_of_a_spoiler_move_again_after_a_lost_device() {
    let source = r#"component Page(n: int = 0) {
    VStack(spacing: 8, alignment: .center) { Text { Span("Hidden \(n)").spoiler() } }
        .justify(.center)
        .frame(width: 360, height: 400)
}"#;
    let _turn = removable_device();
    let mut session = open(source, 1.5);
    session.update(NOW).unwrap();
    assert!(session.shake());
    assert!(session.lose_device());
    session.set("n", &integer(1)).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert!(!session.shake(), "there are dots to move without a device");
    session.recover().unwrap();
    assert!(session.sparkles(), "nobody heard that the dots are back");
    assert!(session.shake());
    set_removable_device(false);
}

const PICTURES: &str = r#"extern image photo

component Page(n: int = 0) {
    state chosen = 0

    VStack(spacing: 6, alignment: .center) {
        Text("First \(n)")
        Rectangle().frame(width: 40, height: 20).fill(n > 0 ? #c00000 : #0000c0)
        if n > 0 {
            Rectangle()
                .frame(width: 60, height: 20)
                .fill(#00a000)
                .shadow(#000.opacity(0.18), radius: 4, y: 2)
            Rectangle().frame(width: 60, height: 60).fill(.conic([#e53935, #1e88e5, #e53935]))
            Rectangle().frame(width: 60, height: 30).fill(.linear([#e53935, #1e88e5]))
            Image(.photo).frame(width: 40, height: 40)
            Text("Some \(n) more")
            Segments(1) {
                Option(0) { Text("One") }
                Option(1) { Text("Two") }
            }.frame(width: 200)
            ComboBox(chosen) {
                Option(0) { Text("Left") }
                Option(1) { Text("Right") }
            }.frame(width: 200)
        }
    }.justify(.center).frame(width: 360, height: 640)
}"#;

fn pictures(n: i64) -> Session {
    let mut session = open(PICTURES, 1.5);
    session.set_controls(Controls::default()).unwrap();
    session.set("n", &integer(n)).unwrap();
    session.update(NOW).unwrap();
    session
}

fn has_every_picture(name: &str, session: &mut Session, n: i64) {
    set_removable_device(false);
    let expected = pictures(n).capture().unwrap();
    let drawn = session.capture().unwrap();
    if let Some(difference) = compare(&drawn, &expected, TOLERANCE) {
        let folder = root().join("target/loom-windows");
        fs::create_dir_all(&folder).unwrap();
        drawn.save_png(&folder.join(format!("{name}.drawn.png"))).unwrap();
        expected.save_png(&folder.join(format!("{name}.expected.png"))).unwrap();
        panic!("{name}: {} pixels differ, by up to {}", difference.pixels, difference.largest);
    }
}

#[test]
fn what_a_page_first_draws_on_a_lost_device_is_there_with_the_next_one() {
    let _turn = removable_device();
    let mut session = pictures(0);
    assert!(session.lose_device());
    session.set("n", &integer(1)).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert!(session.fail_to_recover());
    session.set("n", &integer(2)).unwrap();
    session.update(NOW + 2.0).unwrap();
    session.recover().unwrap();
    has_every_picture("first drawn on a lost device", &mut session, 2);
}

#[test]
fn a_device_that_the_compositor_refused_counts_as_lost() {
    let _turn = removable_device();
    let mut session = pictures(1);
    assert!(session.lose_device());
    assert!(session.refuse_device());
    assert!(session.device_is_lost(), "nobody tries again");
    session.recover().unwrap();
    has_every_picture("refused by the compositor", &mut session, 1);
}

fn on_the_shared_device(n: i64) -> Session {
    set_shared_device(true);
    let mut session = pictures(n);
    set_shared_device(false);
    session.recover().unwrap();
    session
}

fn has_a_device_within(session: &Session, seconds: f64) -> bool {
    let begun = Instant::now();
    while session.device_is_lost() && begun.elapsed().as_secs_f64() < seconds {
        loom_windows::pump();
        sleep(Duration::from_millis(5));
    }
    !session.device_is_lost()
}

#[test]
fn a_loss_that_only_a_drawing_notices_is_repaired_too() {
    let _turn = removable_device();
    let mut session = on_the_shared_device(0);
    session.hear_no_loss();
    assert!(session.lose_device());
    assert!(!has_a_device_within(&session, 1.0), "Windows told of the loss");
    session.set("n", &integer(1)).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert!(has_a_device_within(&session, 10.0), "the drawing told nobody");
    session.recover().unwrap();
    has_every_picture("after a loss that a drawing noticed", &mut session, 1);
}

#[test]
fn the_app_is_asked_after_a_loss_that_only_a_drawing_notices() {
    let _turn = removable_device();
    let mut session = on_the_device_of_the_app(0);
    session.hear_no_loss();
    assert!(session.lose_device());
    pump_for(1.0);
    assert_eq!(session.app_was_asked(), 1, "Windows told of the loss");
    session.set("n", &integer(1)).unwrap();
    session.update(NOW + 1.0).unwrap();
    pump_for(0.8);
    assert_eq!(session.app_was_asked(), 2);
    assert!(session.app_replaces(Replaces::Now));
    session.recover().unwrap();
    has_every_picture("the app's, after a loss that a drawing noticed", &mut session, 1);
}

#[test]
fn the_shared_device_is_tried_again_until_there_is_one() {
    let _turn = removable_device();
    let mut session = on_the_shared_device(0);
    session.devices_fail(true);
    assert!(session.lose_device());
    assert!(!has_a_device_within(&session, 1.2));
    session.set("n", &integer(1)).unwrap();
    session.update(NOW + 1.0).unwrap();
    session.devices_fail(false);
    assert!(has_a_device_within(&session, 10.0), "nobody tried again");
    session.recover().unwrap();
    has_every_picture("on the next shared device", &mut session, 1);
}

#[test]
fn the_shared_device_is_replaced_when_only_drawing_on_it_fails() {
    let _turn = removable_device();
    let mut session = on_the_shared_device(1);
    let repaints = session.repaint_count();
    session.doubt_device();
    assert!(session.device_is_lost());
    assert!(has_a_device_within(&session, 10.0), "nobody heard of it");
    session.recover().unwrap();
    assert_eq!(session.repaint_count(), repaints + 1);
    has_every_picture("after a drawing that failed", &mut session, 1);
}

#[test]
fn a_lost_shared_device_has_half_a_second_before_the_next_one_is_made() {
    let _turn = removable_device();
    let mut session = on_the_shared_device(0);
    for lost in 1..=2 {
        let begun = Instant::now();
        session.doubt_device();
        assert!(has_a_device_within(&session, 10.0));
        let seconds = begun.elapsed().as_secs_f64();
        assert!(seconds >= 0.45, "the device after loss {lost} came after {seconds} s");
    }
    set_removable_device(false);
}

#[test]
fn the_shared_device_stays_when_its_last_page_closes() {
    set_shared_device(true);
    let session = pictures(0);
    set_shared_device(false);
    assert!(session.device_outlives_its_page());
}

fn on_the_device_of_the_app(n: i64) -> Session {
    set_given_device(Given::Device);
    let session = pictures(n);
    set_given_device(Given::NoFunction);
    session
}

fn pump_for(seconds: f64) {
    let begun = Instant::now();
    while begun.elapsed().as_secs_f64() < seconds {
        loom_windows::pump();
        sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_page_waits_for_the_app_to_have_a_device_again() {
    let _turn = removable_device();
    let mut session = on_the_device_of_the_app(0);
    session.app_has_device(false);
    assert!(session.lose_device());
    assert!(!has_a_device_within(&session, 1.3), "a device from nowhere");
    let asked = session.app_was_asked();
    assert!((3..=4).contains(&asked), "asked {asked} times: once at first, then every half second");
    session.set("n", &integer(1)).unwrap();
    session.update(NOW + 1.0).unwrap();
    session.app_has_device(true);
    assert!(!has_a_device_within(&session, 0.7), "a lost device counts as one");
    let repaints = session.repaint_count();
    assert!(session.app_replaces(Replaces::Now));
    assert!(has_a_device_within(&session, 5.0), "nobody heard of the new device");
    session.recover().unwrap();
    assert_eq!(session.repaint_count(), repaints + 1);
    has_every_picture("after the app had no device", &mut session, 1);
}

#[test]
fn a_page_opens_on_a_lost_device_of_the_app_and_waits() {
    let _turn = removable_device();
    set_given_device(Given::LostDevice);
    let mut session = pictures(1);
    set_given_device(Given::NoFunction);
    assert!(!has_a_device_within(&session, 0.7), "a lost device counts as one");
    assert!(session.app_replaces(Replaces::Now));
    assert!(has_a_device_within(&session, 5.0), "nobody heard of the new device");
    session.recover().unwrap();
    has_every_picture("opened on a lost device", &mut session, 1);
}

#[test]
fn an_app_without_a_device_leaves_it_to_the_pages() {
    set_given_device(Given::Nothing);
    let mut session = pictures(1);
    set_given_device(Given::NoFunction);
    has_every_picture("without a device of the app", &mut session, 1);
    session.app_has_device(true);
    session.doubt_device();
    assert!(has_a_device_within(&session, 10.0));
    session.recover().unwrap();
    assert_eq!(session.app_was_asked(), 1, "asked again after it had none");
    has_every_picture("on the next device of the pages", &mut session, 1);
}

#[test]
fn the_app_can_replace_its_device_on_a_worker() {
    let mut session = on_the_device_of_the_app(1);
    let repaints = session.repaint_count();
    assert!(session.app_replaces(Replaces::OnAWorker));
    session.recover().unwrap();
    assert_eq!(session.repaint_count(), repaints + 1);
    has_every_picture("replaced on a worker", &mut session, 1);
}

#[test]
fn the_app_can_replace_its_device_while_a_page_draws() {
    let mut session = on_the_device_of_the_app(0);
    let repaints = session.repaint_count();
    assert!(session.app_replaces(Replaces::InAPicture));
    session.set("n", &integer(1)).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert_eq!(session.repaint_count(), repaints, "drawn again in the middle of an update");
    session.recover().unwrap();
    assert!(session.repaint_count() > repaints, "the picture replaced no device");
    has_every_picture("replaced while drawing", &mut session, 1);
}

#[test]
fn the_app_can_replace_its_device_while_a_text_with_a_picture_is_drawn() {
    let source = r#"extern image photo

component Page(n: int = 0) {
    VStack(spacing: 8, alignment: .center) {
        Text("First \(n)")
        if n > 0 {
            Text { Span("Before ") Span(image: .photo) Span(" after") }
            Text("Last \(n)")
        }
    }.justify(.center).frame(width: 360, height: 400)
}"#;
    let shown = |given: Given, replaces: bool| {
        set_given_device(given);
        let mut session = open(source, 1.5);
        set_given_device(Given::NoFunction);
        session.update(NOW).unwrap();
        let repaints = session.repaint_count();
        assert!(!replaces || session.app_replaces(Replaces::InAPicture));
        session.set("n", &integer(1)).unwrap();
        session.update(NOW + 1.0).unwrap();
        assert_eq!(session.repaint_count(), repaints, "drawn again in the middle of an update");
        session.recover().unwrap();
        assert_eq!(session.repaint_count() > repaints, replaces);
        assert!(!session.device_is_lost());
        session.capture().unwrap()
    };
    let expected = shown(Given::NoFunction, false);
    let drawn = shown(Given::Device, true);
    assert!(compare(&drawn, &expected, TOLERANCE).is_none(), "a text is wrong after its picture replaced the device");
}

#[test]
fn a_device_that_the_pages_cannot_draw_on_is_refused_with_the_reason() {
    for (given, why) in
        [(Given::NoDirect2D, "Direct2D on Direct3D 11"), (Given::AnotherCompositors, "another compositor")]
    {
        set_given_device(given);
        let opened = Session::open(&format!("// converted\n{PICTURES}"), WIDTH, HEIGHT, 1.5);
        set_given_device(Given::NoFunction);
        let error = opened.err().unwrap_or_else(|| panic!("{given:?} was accepted"));
        assert!(error.contains(why), "{given:?}: {error}");
    }
}

#[test]
fn a_context_that_opens_later_is_asked_when_the_first_is_gone() {
    let _turn = removable_device();
    let mut session = on_the_device_of_the_app(1);
    assert!(session.app_opens_another_context());
    session.app_closes_its_first_context();
    assert_eq!(session.app_was_asked(), 1);
    session.app_has_device(false);
    assert!(session.lose_device());
    pump_for(0.8);
    assert_eq!(session.app_was_asked(), 2);
    assert!(session.app_replaces(Replaces::Now));
    session.recover().unwrap();
    has_every_picture("asked through another context", &mut session, 1);
}

#[test]
fn a_context_that_opens_on_a_lost_device_starts_the_search_for_the_next_one() {
    let _turn = removable_device();
    let mut session = on_the_device_of_the_app(1);
    session.app_closes_its_first_context();
    assert!(session.lose_device());
    pump_for(1.2);
    assert_eq!(session.app_was_asked(), 1);
    assert!(!session.waits_for_a_device(), "there is nobody to ask");
    assert!(session.app_opens_another_context());
    pump_for(0.8);
    assert_eq!(session.app_was_asked(), 2);
}

#[test]
fn nobody_is_asked_for_ever_when_the_device_is_no_longer_one_for_pages() {
    let mut session = on_the_device_of_the_app(1);
    assert!(session.app_replaces(Replaces::WithNoDirect2D));
    pump_for(0.8);
    assert_eq!(session.app_was_asked(), 2);
    session.app_closes_its_first_context();
    pump_for(1.2);
    assert!(!session.waits_for_a_device(), "still waiting without anybody to ask");
}

#[test]
fn a_page_draws_again_when_only_drawing_on_the_device_of_the_app_fails() {
    let mut session = on_the_device_of_the_app(1);
    let repaints = session.repaint_count();
    session.doubt_device();
    assert!(session.device_is_lost());
    assert!(has_a_device_within(&session, 5.0));
    assert_eq!(session.app_was_asked(), 2);
    session.recover().unwrap();
    assert_eq!(session.repaint_count(), repaints + 1);
    has_every_picture("after a drawing that failed", &mut session, 1);
}

#[test]
fn an_acrylic_has_its_noise_again_on_the_next_device() {
    let source = r#"extern color header

component Page {
    ZStack {
        Rectangle().fill(.linear([#e53935, #1e88e5]))
        Rectangle().frame(width: 200, height: 200).fill(.header)
    }.frame(width: 360, height: 640)
}"#;
    let acrylic = |given: Given| {
        set_given_device(given);
        let mut session = open(source, 1.5);
        set_given_device(Given::NoFunction);
        let shape = MaterialShape::Acrylic { opacity: 0.2, luminosity: 0.3 };
        session.set_materials(&[Material { name: "test", shape, color: 0xff808080, blur: 0.0 }]).unwrap();
        session.set_theme(&[ThemeColor { name: "header", color: 0xff808080, material: "test" }]).unwrap();
        session.update(NOW).unwrap();
        session
    };
    let expected = acrylic(Given::NoFunction).capture().unwrap();
    let _turn = removable_device();
    for given in [Given::NoFunction, Given::Device] {
        set_removable_device(true);
        let mut session = acrylic(given);
        assert!(session.lose_device());
        session.recover().unwrap();
        let drawn = session.capture().unwrap();
        assert!(compare(&drawn, &expected, TOLERANCE).is_none(), "the noise is gone, with {given:?}");
    }
    set_removable_device(false);
}

#[test]
fn a_page_and_a_worker_of_the_app_draw_on_one_device() {
    let mut session = on_the_device_of_the_app(1);
    assert!(session.app_draws(true).is_some());
    for step in 0..60 {
        session.rescale(if step % 2 == 0 { 2.0 } else { 1.5 }).unwrap();
    }
    pump_for(0.1);
    let drawn = session.app_draws(false).expect("a drawing of the worker failed");
    assert!(drawn > 0, "the worker drew nothing");
    assert!(!session.device_is_lost());
    has_every_picture("beside a worker", &mut session, 1);
}

#[test]
fn a_device_that_could_not_be_replaced_is_tried_again() {
    let source = r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        Text("First")
        Rectangle().frame(width: 40, height: 40).cornerRadius(8).fill(#0000c0)
    }.justify(.center).frame(width: 360, height: 400)
}"#;
    let _turn = removable_device();
    let mut session = open(source, 1.5);
    session.update(NOW).unwrap();
    assert!(session.lose_device());
    assert!(session.fail_to_recover());
    session.recover().unwrap();
    session.check_against_fresh().unwrap();
    set_removable_device(false);
}

#[test]
fn a_page_draws_nothing_on_a_device_that_was_replaced_and_is_gone_again() {
    let source = r#"extern image photo

component Page(n: int = 0) {
    VStack(spacing: 8, alignment: .center) {
        Text("First \(n)")
        if n > 0 {
            Rectangle().frame(width: 60, height: 60).fill(.conic([#e53935, #1e88e5, #e53935]))
            Image(.photo).frame(width: 40, height: 40)
        }
    }.justify(.center).frame(width: 360, height: 400)
}"#;
    let _turn = removable_device();
    let mut session = open(source, 1.5);
    session.update(NOW).unwrap();
    assert!(session.lose_device());
    session.set("n", &integer(1)).unwrap();
    session.update(NOW + 1.0).unwrap();
    assert!(session.replace_device());
    assert!(session.fail_to_recover());
    loom_windows::pump();
    session.recover().unwrap();
    session.check_against_fresh().unwrap();
    let wrong = differs(&mut session, "lost twice", TOLERANCE);
    assert!(wrong.is_none(), "{}", wrong.unwrap());
    set_removable_device(false);
}

#[test]
fn a_new_scale_draws_what_a_view_opened_at_it_draws() {
    let mut failures = Vec::new();
    for page in pages(&["pages", "edges", "hairlines", "text"]) {
        let tolerance = page_tolerance(&page);
        let mut session = open_file(&page, 1.0);
        for scale in [1.5, 2.0, 1.25, 1.0] {
            let name = format!("rescaled {}@{scale}", stem(&page));
            session.rescale(scale).unwrap_or_else(|e| panic!("{name}: {e}"));
            session.check_against_fresh().unwrap_or_else(|e| panic!("{name}: {e}"));
            failures.extend(differs(&mut session, &name, tolerance));
        }
    }
    for page in pages(&["motion"]) {
        let mut session = open_file(&page, 1.0);
        session.update(NOW).unwrap();
        session.set("on", &boolean(true)).unwrap();
        session.update(NOW + 1.0).unwrap();
        for (moment, scale) in [(0.06, 1.5), (0.2, 2.0), (0.45, 1.25)] {
            let name = format!("rescaled {}@{scale}+{moment}", stem(&page));
            session.seek(NOW + 1.0 + moment).unwrap();
            session.rescale(scale).unwrap_or_else(|e| panic!("{name}: {e}"));
            session.check_against_fresh().unwrap_or_else(|e| panic!("{name}: {e}"));
            failures.extend(differs(&mut session, &name, MOTION_TOLERANCE));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn items_that_moved_together_stay_where_they_are_after_the_clock_starts_again() {
    let source = r"component Page(on: bool = false) {
    VStack(spacing: 8) {
        Rectangle()
            .frame(width: 40, height: 40)
            .fill(#c00000)
            .offset(x: on ? 200 : 0)
            .animation(.ease(0.5), for: .all)
        Rectangle()
            .frame(width: 40, height: 40)
            .fill(#0000c0)
            .offset(x: on ? 200 : 0)
            .animation(.ease(0.5), for: .all)
    }.justify(.center).frame(width: 320, height: 200)
}";
    let mut session = open(source, 1.0);
    session.update(NOW).unwrap();
    session.set("on", &boolean(true)).unwrap();
    session.update(NOW + 1.0).unwrap();
    for later in [1.2, 3.0, 70.0, 70.2, 140.0] {
        session.update(NOW + later).unwrap();
        let wrong = differs(&mut session, "clock-again", MOTION_TOLERANCE);
        assert!(wrong.is_none(), "{later} s: {}", wrong.unwrap());
    }
}

#[test]
fn a_moving_item_that_changes_does_not_show_its_start_again() {
    let source = r"component Page(on: bool = false, dim: bool = false) {
    VStack(spacing: 8) {
        Rectangle()
            .frame(width: 40, height: 40)
            .fill(#c00000)
            .opacity(dim ? 0.5 : 1)
            .offset(x: on ? 200 : 0)
            .animation(.linear(1), for: .all)
        Rectangle()
            .frame(width: 40, height: 40)
            .fill(#0000c0)
            .cornerRadius(dim ? 10 : 0)
            .offset(x: on ? 200 : 0)
            .animation(.linear(2), for: .all)
    }.justify(.center).frame(width: 320, height: 200)
}";
    let mut session = open(source, 1.0);
    session.update(NOW).unwrap();
    session.set("on", &boolean(true)).unwrap();
    session.update(NOW + 1.0).unwrap();
    session.update(NOW + 1.5).unwrap();
    session.set("dim", &boolean(true)).unwrap();
    session.update(NOW + 1.6).unwrap();
    let wrong = differs(&mut session, "change", MOTION_TOLERANCE);
    assert!(wrong.is_none(), "{}", wrong.unwrap());
}
