use std::rc::Rc;

use loom_page::Value;
use loom_page::look::{Surroundings, Theme, Wording};

use crate::shown::Shown;
use crate::written::{document, whole};

fn surrounded(change: impl FnOnce(&mut Theme, &mut Surroundings)) -> Theme {
    let (mut theme, mut around) = (Theme::default(), Surroundings::default());
    change(&mut theme, &mut around);
    Theme { around: Some(Rc::new(around)), ..theme }
}

fn surround(page: &mut Shown, change: impl FnOnce(&mut Theme, &mut Surroundings)) {
    page.view.set_theme(surrounded(change));
    page.update();
}

type Change = fn(&mut Theme, &mut Surroundings);

const OWN: [(&str, &str, &str, Change); 6] = [
    ("dark", "false", "true", |theme, _| theme.dark = true),
    ("rightToLeft", "false", "true", |theme, _| theme.right_to_left = true),
    ("highContrast", "false", "true", |_, around| around.high_contrast = true),
    ("powerSaving", "false", "true", |_, around| around.power_saving = true),
    ("active", "false", "true", |_, around| around.active = true),
    ("textScale", "1", "1.5", |_, around| around.wording = Wording::new(1.5, "")),
];

#[test]
fn a_page_reads_each_value_of_the_engine_and_follows_it() {
    for (name, before, after, change) in OWN {
        let mut page = whole(&format!("component Main {{ Text(\"\\(env.{name})\") }}"));
        page.place_of(before);
        surround(&mut page, change);
        page.place_of(after);
        surround(&mut page, |_, _| {});
        page.place_of(before);
    }
}

#[test]
fn a_first_value_reads_each_value_of_the_engine_once() {
    for (name, before, after, change) in OWN {
        let page =
            document(&format!("component Main {{ state was = once(env.{name}) Text(\"\\(was) \\(env.{name})\") }}"));
        let mut page = Shown::surrounded(page, &[], surrounded(change));
        page.place_of(&format!("{after} {after}"));
        surround(&mut page, |_, _| {});
        page.place_of(&format!("{after} {before}"));
    }
}

#[test]
fn a_page_reads_the_pixels_in_a_point() {
    let mut page =
        whole("component Main { state was = once(env.scale) state n = 0 Text(\"\\(was) \\(env.scale) \\(n)\") }");
    page.place_of("1 1 0");
    page.view.resize(400.0, 600.0, 1.5);
    page.update();
    page.place_of("1 1.5 0");
    page.set("n", Value::Int(4));
    page.place_of("1 1.5 4");
}

#[test]
fn a_page_keeps_only_the_values_that_it_reads() {
    let kept = |body: &str| {
        let page = document(&format!("component Main {{ {body} }}"));
        page.state.iter().map(|slot| slot.name.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(kept("Text(\"a\")"), [""; 0]);
    let twice = "VStack { Text(env.dark ? \"a\" : \"b\") Text(\"\\(env.dark) \\(env.textScale)\") }";
    assert_eq!(kept(twice), ["env.dark", "env.textScale"]);
}
