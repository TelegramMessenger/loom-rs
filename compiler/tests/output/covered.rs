use std::fs;
use std::path::Path;

use loom_compiler::next::table::{self, Kind};

fn tests() -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/output");
    let files = fs::read_dir(folder).unwrap().map(|file| file.unwrap().path());
    let files = files.filter(|path| path.extension().is_some_and(|kind| kind == "rs") && !path.ends_with(file!()));
    files.map(|path| fs::read_to_string(path).unwrap()).collect()
}

fn has(text: &str, before: &str, name: &str) -> bool {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(&format!("{before}{name}")).any(|(at, found)| {
        let starts = !before.is_empty() || !text[..at].ends_with(is_word);
        starts && !text[at + found.len()..].starts_with(is_word)
    })
}

#[test]
fn everything_of_the_table_is_in_a_test() {
    let tests = tests();
    let mut missing = Vec::new();
    for entry in table::entries() {
        let before = if entry.kind == Kind::Modifier { "." } else { "" };
        if !has(&tests, before, entry.name) {
            missing.push(entry.name.to_owned());
        }
        for argument in entry.forms.iter().flat_map(|form| form.arguments).filter(|argument| argument.labelled) {
            if !has(&tests, "", &format!("{}:", argument.name)) {
                missing.push(format!("{}({}:)", entry.name, argument.name));
            }
        }
    }
    for shape in table::SHAPES {
        let missed = shape.choices().iter().filter(|choice| !has(&tests, "", choice.name));
        missing.extend(missed.map(|choice| format!("{}.{}", shape.name, choice.name)));
    }
    assert!(missing.is_empty(), "{missing:#?}");
}
