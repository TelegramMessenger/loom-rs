use std::rc::Rc;

use loom_page::Value;
use loom_page::look::{Surroundings, Theme, Wording};

use crate::shown::Shown;
use crate::written::{document, whole, why_not_whole};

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

fn given(values: &[(&str, Value)]) -> Vec<(Box<str>, Value)> {
    values.iter().map(|(name, value)| ((*name).into(), value.clone())).collect()
}

fn give(page: &mut Shown, values: &[(&str, Value)]) {
    surround(page, |_, around| around.values = given(values));
}

const GAPS: &str = "
    environment gap: number = 3 * 4
    environment name: string? = nil
    environment steps: [int] = [1, 2]
    environment tint: color = .accent
";

#[test]
fn a_page_reads_the_app_s_values_and_their_defaults() {
    let page = "component Main {
        state was = once(env.gap)
        Text(\"\\(env.gap) \\(env.name ?? \"none\") \\(env.steps.sum()) \\(was)\").foreground(env.tint)
    }";
    let mut page = whole(&format!("{GAPS}{page}"));
    page.place_of("12 none 3 12");
    give(&mut page, &[("gap", Value::Double(2.5)), ("other", Value::Int(1))]);
    page.place_of("2.5 none 3 12");
    give(&mut page, &[("name", Value::string("Tea")), ("steps", Value::list(vec![Value::Int(7)]))]);
    page.place_of("12 Tea 7 12");
    give(&mut page, &[]);
    page.place_of("12 none 3 12");
}

#[test]
fn a_page_keeps_only_the_declared_values_that_it_reads() {
    let page = document(&format!("{GAPS}component Main {{ Text(\"\\(env.gap + env.gap)\") }}"));
    let kept: Vec<_> = page.state.iter().map(|slot| (slot.name.to_string(), slot.initial.clone())).collect();
    assert_eq!(kept, [("env.gap".to_owned(), Value::Int(12))]);
}

#[test]
fn a_default_that_is_not_known_before_the_page_opens_is_refused() {
    for (default, text) in [
        ("number = [1][4]", "Text(\"\\(env.gap)\")"),
        ("px = 2px", "Text(\"a\").padding(env.gap)"),
        ("string = format.number(2)", "Text(env.gap)"),
    ] {
        let page = format!("environment gap: {default} component Main {{ {text} }}");
        let why = why_not_whole(&page);
        assert!(why.contains("The default of `env.gap` isn't known before the page opens"), "{default}: {why}");
    }
}

#[test]
fn a_function_a_constant_and_a_component_read_the_environment() {
    let page = "
        environment gap: number = 4
        let twice = env.gap * 2
        func wider(by: number) -> number = twice + by
        component Inner(size: number = env.gap) { Text(\"inner \\(size) \\(wider(size))\") }
        component Main { VStack { Inner() Inner(1).onTap { save(wider(1)) } } }";
    let mut page = whole(page);
    page.place_of("inner 4 12");
    give(&mut page, &[("gap", Value::Int(10))]);
    page.place_of("inner 10 30");
    page.click("inner 1 21");
    assert_eq!(page.did(), "save[Double(21.0)]\n");
}
