use std::fs;
use std::path::Path;

use loom_compiler::ModuleSource;
use loom_compiler::next::{Options, compile};
use loom_page::Document;

use crate::shown::Shown;

fn sample(name: &str) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/language");
    fs::read_to_string(folder.join(name).with_extension("loom")).unwrap().replace("\r\n", "\n")
}

fn compiled(name: &str, component: &str, text: &str) -> Result<Document, String> {
    let resolver = |path: &str, _: Option<&str>| {
        assert_eq!(path, "./parts.loom");
        Ok(ModuleSource { id: "parts.loom".into(), text: sample("parts") })
    };
    let options =
        Options { component: Some(component), resolver: Some(&resolver), id: Some(name), ..Options::default() };
    let compiled = compile(text, &options);
    compiled.map(|compiled| compiled.document).map_err(|e| format!("{name}:{}:{} {}", e.line, e.column, e.message))
}

fn opened(name: &str, component: &str) -> Shown {
    Shown::open(compiled(name, component, &sample(name)).unwrap_or_else(|error| panic!("{error}")), &[])
}

fn opened_but_for(name: &str, component: &str, waits: &[(&str, &str, &str)]) -> Shown {
    let mut text = sample(name);
    for (what, waits_for, instead) in waits {
        let error = compiled(name, component, &text).err().unwrap_or_else(|| panic!("{name} needs no {what}"));
        assert!(error.contains(what), "{what}: {error}");
        text = text.replace(waits_for, instead);
    }
    Shown::open(compiled(name, component, &text).unwrap_or_else(|error| panic!("{error}")), &[])
}

#[test]
fn the_people_open() {
    opened("people", "People");
}

#[test]
fn the_album_opens() {
    opened("album", "Album");
}

#[test]
fn the_settings_open() {
    opened("settings", "Settings");
}

#[test]
fn the_recipes_open_but_for_their_columns_and_a_part_of_a_circle() {
    let waits =
        [("Columns of different widths", "[.fill, .auto]", "2"), ("A part of the line", ", to: part, cap: .round", "")];
    opened_but_for("recipes", "Cook", &waits);
}

#[test]
fn the_weather_opens_but_for_a_mixed_color_and_a_drag_along_an_axis() {
    let waits = [
        ("mix", "mix(base, #ffffff80, 0.4)", "#ffffff80"),
        (".onDrag(axis:)", ".onDrag(axis: .horizontal)", ".onDrag"),
    ];
    opened_but_for("weather", "Weather", &waits);
}
