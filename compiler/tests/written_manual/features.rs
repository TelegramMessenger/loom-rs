use std::fmt::Write;
use std::path::Path;

use loom_compiler::next::table::*;

use crate::is_writing;
use crate::pages::{read, write};
use crate::works::partly_works;

const SOURCE: &str = "../docs/FEATURES-next.md";

const BEFORE: &str = "\
# Features

Everything that is built into the language. The compiler has the same list: a page that uses something else doesn't compile, and the message names it.

This page is made from the compiler's own table by `LOOM_MANUAL_WRITE=1 cargo test -p loom-compiler --test written_manual`, and a test compares the two. So change the table, and not this page. Another test compiles a small page for every form and every parameter. Some things that work alone don't work together. Then the message says so, and \"But not\" has those that pages meet most. The [manual](../manual-next/README.md) says how to use each thing, and [what to write instead](../manual-next/instead.md).

An **instance** is a component where it stands on the page: two rows are two instances.
";

const SECTIONS: [(u8, &str); 11] = [
    (17, "Placing views"),
    (18, "Size and place"),
    (19, "Text"),
    (20, "Drawing"),
    (21, "Pictures and surfaces"),
    (22, "Scrolling and lists"),
    (23, "Controls"),
    (25, "Above the page"),
    (27, "Input"),
    (28, "Motion"),
    (29, "Screen readers"),
];

fn escaped(text: &str) -> String {
    text.replace('|', "\\|")
}

fn but_not(name: &str) -> String {
    partly_works(name).map(|partly| format!(" {}", escaped(partly.but))).unwrap_or_default()
}

pub const NOT_COMPILED: [&str; 2] = ["log", "format.compact"];

fn table<'a>(out: &mut String, title: &str, entries: impl Iterator<Item = &'a Entry>) {
    let rows: Vec<&Entry> = entries.filter(|entry| !NOT_COMPILED.contains(&entry.name)).collect();
    if rows.is_empty() {
        return;
    }
    writeln!(out, "\n| {title} | What it does | But not |\n| --- | --- | --- |").unwrap();
    for entry in rows {
        let dot = if entry.kind == Kind::Modifier { "." } else { "" };
        let name = format!("{dot}{}", entry.name);
        writeln!(out, "| `{name}` | {} |{} |", escaped(entry.says), but_not(&name)).unwrap();
    }
}

fn written() -> String {
    let mut out = BEFORE.to_owned();
    writeln!(out, "\n## The language\n\n| Word | What it does | But not |\n| --- | --- | --- |").unwrap();
    for word in WORDS {
        writeln!(out, "| {} | {} |{} |", word.name, word.says, but_not(word.name)).unwrap();
    }
    for (section, title) in SECTIONS {
        let is_here = |entry: &&Entry| entry.section == section;
        let mut rows = String::new();
        table(&mut rows, if section == 23 { "Control" } else { "View" }, VIEWS.iter().filter(is_here));
        table(&mut rows, "Modifier", MODIFIERS.iter().filter(is_here));
        if !rows.is_empty() {
            write!(out, "\n## {title}\n{rows}").unwrap();
        }
    }
    writeln!(out, "\n## Functions").unwrap();
    let kinds: [(&str, &[Kind]); 3] =
        [("Function", &[Kind::Function]), ("Source", &[Kind::Source]), ("Action", &[Kind::Action, Kind::Async])];
    for (title, kinds) in kinds {
        table(&mut out, title, FUNCTIONS.iter().filter(|entry| kinds.contains(&entry.kind)));
    }
    writeln!(out, "\n## Surroundings").unwrap();
    table(&mut out, "Modifier", MODIFIERS.iter().filter(|entry| entry.section == 10));
    writeln!(out, "\n| Value | What it says |\n| --- | --- |").unwrap();
    for value in ENVIRONMENT {
        writeln!(out, "| `env.{}` | {} |", value.name, value.says).unwrap();
    }
    out
}

#[test]
fn the_feature_list_is_the_table() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SOURCE);
    let written = written();
    if is_writing() {
        write(&path, &written);
    }
    assert!(read(&path) == written, "docs/FEATURES-next.md isn't the table: write it again with LOOM_MANUAL_WRITE=1");
}

#[test]
fn every_part_of_the_table_is_in_a_section() {
    let is_in = |entry: &Entry| entry.section == 10 || SECTIONS.iter().any(|(section, _)| *section == entry.section);
    let lost: Vec<&str> = VIEWS.iter().chain(MODIFIERS).filter(|entry| !is_in(entry)).map(|entry| entry.name).collect();
    assert!(lost.is_empty(), "{lost:?}");
}

#[test]
fn the_feature_list_names_only_what_works() {
    let rows = written();
    for name in NOT_COMPILED {
        assert!(function(name).is_some() && !rows.contains(&format!("| `{name}` |")), "{name}");
    }
}
