mod pages;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use loom_compiler::next::parser::parse;
use loom_compiler::next::print::print;
use loom_convert::app::App;
use loom_convert::project::{Page, Project};
use loom_convert::report::{Level, Note};
use loom_convert::verify::UNSAID;
use loom_convert::write::{Converted, convert};

fn small(folder: &str) -> PathBuf {
    pages::top().join("convert/tests/small").join(folder)
}

fn read(folder: &Path, shared: &[&str]) -> Vec<Page> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    let page = |path: PathBuf| {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let is_shared = shared.contains(&&*name);
        Page { text: std::fs::read_to_string(&path).unwrap().replace('\r', ""), name, is_shared }
    };
    paths.into_iter().map(page).collect()
}

fn converted(pages: Vec<Page>, code: Option<&str>) -> Converted {
    let app = code.map(|code| {
        let mut app = App::default();
        app.read(code);
        app
    });
    convert(&Project::new(pages, &[], app).unwrap(), None)
}

fn told(notes: &[Note]) -> String {
    let line = |note: &Note| format!("{:?} {}:{} [{}] {}\n", note.level, note.file, note.line, note.reason, note.what);
    notes.iter().map(line).collect()
}

fn are_as_written(folder: &str, shared: &[&str], code: Option<&str>) {
    is_as_written(folder, converted(read(&small(folder).join("old"), shared), code));
}

fn is_as_written(folder: &str, done: Converted) {
    let new = small(folder).join("new");
    let notes = ("notes.txt".to_owned(), told(&done.notes));
    let all: Vec<(String, String)> = done.pages.into_iter().chain([notes]).collect();
    if std::env::var_os("LOOM_CONVERT_WRITE").is_some() {
        std::fs::create_dir_all(&new).unwrap();
        for (name, text) in &all {
            std::fs::write(new.join(name), text).unwrap();
        }
    }
    for (name, text) in &all {
        let known = std::fs::read_to_string(new.join(name)).unwrap_or_default().replace('\r', "");
        let differs = text.lines().zip(known.lines()).position(|(a, b)| a != b);
        let line = differs.unwrap_or(text.lines().count().min(known.lines().count()));
        let at = |text: &str| text.lines().nth(line).unwrap_or("the end").to_owned();
        assert!(*text == known, "{folder}/{name}:{}\nnow {}\nwas {}", line + 1, at(text), at(&known));
    }
}

#[test]
fn small_pages_are_as_a_person_would_write_them() {
    are_as_written("pages", &[], None);
}

#[test]
fn the_shared_file_gets_the_names_of_the_app() {
    are_as_written("app", &["shared.loom"], None);
}

#[test]
fn what_the_app_sets_becomes_a_parameter() {
    let code = "view.set(\"draft\", text);\nview.set(\"people\", people);";
    are_as_written("told", &[], Some(code));
}

#[test]
fn what_the_app_gives_and_hears_in_another_way_is_asked_about() {
    are_as_written("changed", &[], None);
}

#[test]
fn a_page_that_comes_later_shares_only_a_type_of_the_same_fields() {
    let first = converted(read(&small("later/first"), &["shared.loom"]), None);
    let done = first.pages.into_iter().map(|(name, text)| Page { is_shared: name == "shared.loom", name, text });
    let pages = done.chain(read(&small("later/then"), &[])).collect();
    is_as_written("later", converted(pages, None));
}

fn all() -> Converted {
    let pages = pages::old().into_iter().map(|(name, text)| Page { name, text, is_shared: false });
    converted(pages.collect(), None)
}

#[test]
fn every_old_page_is_converted_or_named() {
    let old = pages::old();
    let done = all();
    let named: BTreeSet<&str> =
        done.notes.iter().filter(|note| note.level == Level::Ask).map(|note| note.file.as_str()).collect();
    let faults: Vec<&Note> = done.notes.iter().filter(|note| note.reason == "a fault of the converter").collect();
    assert!(faults.is_empty(), "{}", told(&faults.into_iter().cloned().collect::<Vec<_>>()));
    for (name, text) in &old {
        let Some((_, new)) = done.pages.iter().find(|(page, _)| page == name) else {
            assert!(named.contains(name.as_str()), "{name} is neither converted nor named");
            continue;
        };
        assert!(new.starts_with("// converted\n"), "{name}");
        let (tree, mistakes) = parse(new, 0);
        assert!(mistakes.is_empty(), "{name}: {mistakes:?}");
        assert!(print(&tree) == *new, "{name} changes when it is printed again");
        let was = loom_convert::old::read::read(text, 0).unwrap_or_else(|_| panic!("{name}"));
        assert_eq!(tree.comments.len(), was.comments.len() + 1, "{name}");
        let is_word = |text: &str| text.split(|c: char| !c.is_alphanumeric()).any(|word| word == "unknown");
        let is_told = |note: &Note| note.file == *name && note.level == Level::Ask && note.reason == UNSAID;
        assert!(!is_word(new) || is_word(text) || done.notes.iter().any(is_told), "{name} has an unknown type");
    }
    assert!(done.pages.len() > 100, "{}", done.pages.len());
}

#[test]
fn a_converted_page_is_left_alone() {
    let text = "// converted\ncomponent Done { Text(\"Done\") }\n";
    let done = converted(vec![Page { name: "done.loom".into(), text: text.into(), is_shared: false }], None);
    assert!(done.pages.is_empty() && done.notes.is_empty(), "{}", told(&done.notes));
}

#[test]
fn a_class_names_the_states_of_its_page() {
    let mut app = App::default();
    app.read("[LoomPage(\"Pages/list.loom\")]\nclass ListView { bool IsOpen => true; void Send() => Set(\"draft\"); }");
    assert!(app.has("Views/Pages/list.loom", "isOpen") && app.has("Pages/list.loom", "isOpen"));
    assert!(!app.has("Pages/other.loom", "isOpen") && !app.has("Pages/mylist.loom", "isOpen"));
    assert!(app.has("Pages/other.loom", "draft") && !app.has("Pages/list.loom", "isClosed"));
}

#[test]
fn an_old_page_uses_what_is_converted_already() {
    are_as_written("second", &["shared.loom"], None);
}

#[test]
fn pages_know_what_their_shared_file_does() {
    are_as_written("parts", &["shared.loom"], None);
}

#[test]
fn a_type_has_one_home_and_a_name_of_its_own() {
    are_as_written("types", &["shared.loom"], None);
}

#[test]
fn a_page_is_the_same_when_its_imports_are_converted_first() {
    let folders = ["pages", "app", "second", "told", "parts", "types", "changed"]
        .map(|folder| read(&small(folder).join("old"), &["shared.loom"]));
    let ours = pages::old().into_iter().map(|(name, text)| Page { name, text, is_shared: false }).collect();
    let mut compared = 0;
    for old in folders.into_iter().chain([ours]) {
        let once = converted(old.clone(), None);
        let imported: BTreeSet<String> = old
            .iter()
            .flat_map(|page| page.imports().into_iter().map(|path| loom_convert::project::beside(&page.name, &path)))
            .chain(old.iter().filter(|page| page.is_shared).map(|page| page.name.clone()))
            .collect();
        let mut mixed = old;
        for page in mixed.iter_mut().filter(|page| imported.contains(&page.name)) {
            if let Some((_, text)) = once.pages.iter().find(|(name, _)| *name == page.name) {
                page.text = text.clone();
            }
        }
        let later = converted(mixed, None);
        let of_others = |notes: &[Note]| {
            let others = notes.iter().filter(|note| !imported.contains(&note.file)).cloned();
            told(&others.collect::<Vec<_>>())
        };
        assert_eq!(of_others(&later.notes), of_others(&once.notes));
        for (name, text) in later.pages {
            let (_, first) = once.pages.iter().find(|(known, _)| *known == name).unwrap();
            assert!(text == *first, "{name}\n--- in one run\n{first}\n--- after its imports\n{text}");
            compared += 1;
        }
    }
    assert!(compared > 100, "{compared}");
}
