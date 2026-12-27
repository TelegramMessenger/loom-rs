mod pages;
mod picture;

use std::collections::BTreeMap;
use std::path::Path;

use loom_convert::app::App;
use loom_convert::project::{Page, Project};
use loom_convert::report::Level;
use loom_convert::write::convert;
use picture::script::Script;
use picture::{Outcome, Pages};

const LEAST: usize = 60;
const COSTS_FEWER_STEPS: &str = "tests/runtime/limit.scenario";
const PLACES_WIDER_THAN_IT_MEASURES: (&str, &str, &str, &str) = (
    "tests/benchmarks/settings.loom",
    "a narrow window: entry 1 is",
    "new …0 Rect { x: 24.0, y: 16.0, width: 49.0, height: 25.0 }",
    "old …0 Rect { x: 24.0, y: 88.0, width: 49.0, height: 25.0 }",
);
const NAMED: &[(&str, &str)] = &[
    ("manual/examples/search.loom", "a search field"),
    ("tests/benchmarks/debounce.scenario", "a timer with a key"),
    ("tests/drawing/edges/dashes.loom", "dashes that start later"),
    ("tests/drawing/edges/paths.loom", "dashes that start later"),
    ("tests/drawing/materials/dashes.loom", "a dashed line with its color inside"),
    ("tests/drawing/motion/dashes.loom", "dashes that start later"),
    ("tests/drawing/pages/fills.loom", "a gradient over a color"),
    ("tests/layout/scrolled.scenario", "a scroll view that follows a value"),
];

fn libraries() -> Vec<String> {
    let mut all = Vec::new();
    for folder in ["tests/compiler/libraries", "tests/runtime/libraries"] {
        for entry in std::fs::read_dir(pages::top().join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|kind| kind == "json") {
                all.push(std::fs::read_to_string(path).unwrap());
            }
        }
    }
    all
}

fn all() -> Pages {
    let is_apps = |name: &str| name.starts_with("windows/presenter/app/");
    let pages = pages::old().into_iter().filter(|(name, _)| !is_apps(name));
    Pages::new(pages.collect(), None, &libraries(), None)
}

fn is_expected(pages: &Pages, name: &str, page: &str) -> bool {
    let is_named = |(known, reason): &(&str, &str)| *known == name && names_a(pages, reason, page);
    name == COSTS_FEWER_STEPS || NAMED.iter().any(is_named)
}

fn expect_same(pages: &Pages, tried: impl Iterator<Item = (String, String, Option<Script>)>, least: usize) {
    let mut same = 0;
    let mut others = Vec::new();
    let mut wrong = BTreeMap::new();
    for (name, page, script) in tried {
        match pages.compare(&page, script.as_ref()) {
            Outcome::Same => same += 1,
            Outcome::NotOld(why) | Outcome::NotNew(why) => others.push(format!("{name}: {why}")),
            Outcome::Stopped(why) | Outcome::Differs(why) => {
                let (wide, at, new, old) = PLACES_WIDER_THAN_IT_MEASURES;
                let mut shown = why.lines();
                let has_no_gap = name == wide
                    && shown.next() == Some(at)
                    && [new, old].iter().all(|y| shown.next().is_some_and(|line| line.contains(y)));
                if !has_no_gap && !is_expected(pages, &name, &page) {
                    wrong.insert(name, why);
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(same >= least, "only {same} are the same: {others:#?}");
}

fn names_a(pages: &Pages, reason: &str, page: &str) -> bool {
    pages.new.notes.iter().any(|note| note.reason == reason && note.file == page)
}

#[test]
fn a_converted_page_shows_and_tells_what_the_old_one_did() {
    let pages = all();
    let names: Vec<String> = pages.names().map(str::to_owned).collect();
    expect_same(&pages, names.into_iter().map(|name| (name.clone(), name, None)), LEAST);
}

#[test]
fn a_converted_page_plays_its_scenario_as_the_old_one_did() {
    let pages = all();
    let mut scripts = Vec::new();
    collect(&pages::top().join("tests"), "tests", &mut scripts);
    expect_same(&pages, scripts.into_iter().map(|(name, script)| (name, script.page.clone(), Some(script))), 10);
}

#[test]
fn a_small_page_shows_and_tells_what_the_old_one_did() {
    let mut pages = Vec::new();
    for part in include_str!("picture/alike.txt").split("=== ").skip(1) {
        let (name, text) = part.split_once('\n').unwrap();
        pages.push((format!("{}.loom", name.trim().replace(' ', "-")), text.replace("\r\n", "\n")));
    }
    let small = [
        ("room.loom", include_str!("small/pages/old/room.loom")),
        ("unspoken.loom", include_str!("small/pages/old/unspoken.loom")),
    ];
    pages.extend(small.map(|(name, text)| (name.to_owned(), text.replace("\r\n", "\n"))));
    let names: Vec<String> = pages.iter().map(|(name, _)| name.clone()).collect();
    let pages = Pages::new(pages, None, &[], None);
    let least = names.len();
    expect_same(&pages, names.into_iter().map(|name| (name.clone(), name, None)), least);
}

#[test]
fn a_small_page_that_shows_something_else_is_asked_about() {
    let mut pages = Vec::new();
    let mut reasons = Vec::new();
    for part in include_str!("picture/asked.txt").split("=== ").skip(1) {
        let (head, text) = part.split_once('\n').unwrap();
        let (_, reason) = head.trim().rsplit_once(": ").unwrap();
        pages.push((format!("{}.loom", pages.len()), text.replace("\r\n", "\n")));
        reasons.push((head.trim(), reason));
    }
    let names: Vec<String> = pages.iter().map(|(name, _)| name.clone()).collect();
    let pages = Pages::new(pages, None, &[], None);
    let mut silent = Vec::new();
    for (name, (head, reason)) in names.iter().zip(reasons) {
        if let Outcome::NotOld(why) = pages.compare(name, None) {
            silent.push(format!("{head}: not old: {why}"));
        }
        let mut asked = pages.new.notes.iter().filter(|note| note.file == *name && note.level == Level::Ask);
        if !asked.any(|note| note.reason == reason) {
            silent.push(format!("{head}: nobody is asked"));
        }
    }
    assert!(silent.is_empty(), "{}", silent.join("\n"));
}

const LEFT_OUT: &[(&str, &str)] = &[
    (".font(size: _)", "30"),
    (".font(weight: _)", "\"light\""),
    (".font(design: _)", "\"monospaced\""),
    (".font(_)", "\"title\""),
    (".color(_)", "\"#ff0000\""),
    (".color(\"#0000ff\", opacity: _)", "0.5"),
    (".color(_, opacity: 0.5)", "\"#ff0000\""),
    (".background(_, opacity: 0.5)", "\"#ff0000\""),
    (".color(light: _, dark: \"#0000ff\")", "\"#ff0000\""),
    (".layoutDirection(_)", "\"ltr\""),
    (".frame(width: _)", "90"),
    (".frame(maxWidth: _)", "30"),
    (".frame(maxHeight: _)", "30"),
    (".frame(minHeight: _)", "30"),
    (".padding(_)", "9"),
    (".opacity(_)", "0.5"),
    (".background(_)", "\"#ff0000\""),
    (".cornerRadius(_)", "4"),
    (".lineLimit(_)", "1"),
    (".accessibility(role: _)", "\"link\""),
];

#[test]
fn a_nil_shows_the_same_or_is_asked_about() {
    let views = [
        "Text(\"some words\")",
        "Button(\"a\")",
        "HStack { Text(\"a\") Text(\"b\") }",
        "ScrollView { Text(\"a\") Text(\"b\") }",
        "TextField(\"a\", text: $words)",
        "Text { Span(\"a\") Span(\"b\") }",
    ];
    let parents =
        ["", ".color(\"#00ff00\")", ".font(size: 22)", ".font(\"title\")", ".bold()", ".layoutDirection(\"rtl\")"];
    let mut pages = Vec::new();
    for (modifier, value) in LEFT_OUT {
        let modifier = modifier.replace('_', &format!("on ? {value} : nil"));
        let views = views.iter().filter(|view| !(view.starts_with("TextField") && modifier.starts_with(".lineLimit")));
        for (view, parent) in views.flat_map(|view| parents.map(|parent| (view, parent))) {
            let text = format!("state on = false\nstate words = \"\"\nVStack {{ {view}{modifier} }}{parent}\n");
            pages.push((format!("{}.loom", pages.len()), text));
        }
    }
    let given = pages.clone();
    let pages = Pages::new(pages, None, &[], None);
    let mut silent = Vec::new();
    let mut compared = 0;
    for (name, text) in &given {
        let found = pages.compare(name, None);
        if matches!(found, Outcome::NotOld(_)) {
            continue;
        }
        compared += 1;
        let is_asked = pages.new.notes.iter().any(|note| note.file == *name && note.level == Level::Ask);
        if !matches!(found, Outcome::Same) && !is_asked {
            silent.push(text.clone());
        }
    }
    assert!(silent.is_empty(), "{} of {compared}:\n{}", silent.len(), silent.join("\n"));
    assert!(compared > 400, "{compared}");
}

#[test]
fn a_state_that_only_a_geometry_fills_stays_the_pages_own() {
    let page = "Views/Page.loom";
    let text = "component Head(place: any) { Text(\"a\").geometry(place) }\n\
                state title = [\"height\": 38.0]\n\
                VStack { Head(place: $title) Text(\"b\").frame(height: title.height) }";
    let mut app = App::default();
    app.read("[LoomPage(\"Page.loom\")] class Page { string Title => \"\"; }");
    let pages = Pages::new(vec![(page.into(), text.into())], None, &[], Some(app));
    assert!(pages.new.pages[0].1.contains("state title"), "{}", pages.new.pages[0].1);
    assert!(names_a(&pages, "a state that a view's place fills", page));
}

fn small(folder: &str) -> Vec<(String, String)> {
    let folder = pages::top().join("convert/tests/small").join(folder);
    let mut all: Vec<(String, String)> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            (path.file_name().unwrap().to_string_lossy().into_owned(), text)
        })
        .collect();
    all.sort();
    all
}

fn in_two_runs(first: Vec<(String, String)>, then: Vec<(String, String)>, shared: &str) -> Pages {
    let mut pages = Pages::new(first, Some(shared), &[], None);
    let page = |(name, text): (String, String)| Page { is_shared: name == shared, name, text };
    let mixed = pages.new.pages.iter().chain(&then).cloned().map(page).collect();
    let later = convert(&Project::new(mixed, &[], None).unwrap(), None);
    let before = std::mem::replace(&mut pages.new, later);
    pages.new.pages.extend(before.pages);
    pages.old.extend(then);
    pages
}

fn expect_asked(pages: &Pages, then: &[(String, String)], expected: &[(&str, &str, &str)]) {
    let names: Vec<&str> = expected.iter().map(|(name, _, _)| *name).collect();
    assert_eq!(names, then.iter().map(|(name, _)| &**name).collect::<Vec<_>>());
    for (name, what, reason) in expected {
        let found = match pages.compare(name, None) {
            Outcome::Same => "same".into(),
            Outcome::NotOld(why) => format!("not old: {why}"),
            Outcome::NotNew(why) => format!("refused: {why}"),
            Outcome::Stopped(why) => format!("stopped: {why}"),
            Outcome::Differs(why) => why,
        };
        assert!(found.contains(what), "{name}: {found}");
        let mut asked = pages.new.notes.iter().filter(|note| note.file == *name && note.level == Level::Ask);
        assert!(asked.any(|note| note.reason == *reason), "{name} differs, and nobody is asked: {found}");
    }
}

#[test]
fn a_page_that_differs_from_the_old_one_or_from_what_the_app_knows_is_asked_about() {
    let old = small("changed/old");
    let pages = Pages::new(old.clone(), None, &[], None);
    let expected = [
        ("blank.loom", "opened: entry 1 is", "a blank that may be nil"),
        ("colors.loom", "same", "a text that is a color now"),
        ("fonts.loom", "opened: entry 1 is", "a blank that may be nil"),
        ("frame.loom", "refused", "the x or y of a geometry"),
        ("held.loom", "same", "a text that is a color now"),
        ("images.loom", "opened: entry 6 is", "a blank that may be nil"),
        ("itself.loom", "refused", "an event that sends itself"),
        ("roles.loom", "refused", "a role with a value"),
        ("scrolled.loom", "entry 1 is", "the x or y of a geometry"),
        ("taken.loom", "new \"emit menupicked2 [Int(1)]\\n\"", "an event with a new name"),
        ("twice.loom", "opened: entry 1 is", "a modifier that its component sets too"),
        ("unset.loom", "opened: entry 1 is", "a value that nil left out"),
    ];
    expect_asked(&pages, &old, &expected);
}

#[test]
fn a_page_that_comes_later_is_asked_about_what_the_shared_file_changed() {
    let (first, then) = (small("later/first"), small("later/then"));
    let pages = in_two_runs(first, then.clone(), "shared.loom");
    let expected = [
        ("hears.loom", "same", "a text that is a color now"),
        ("other.loom", "`Row` takes `Item`, not `ItemData`", "something the new compiler refuses"),
        ("owns.loom", "a click at", "an event with a new name"),
        ("same.loom", "new \"emit menupicked", "an event with a new name"),
    ];
    expect_asked(&pages, &then, &expected);
}

#[test]
fn a_later_page_is_asked_about_a_color_that_a_shared_component_leaves_out_or_sends() {
    let shared = "component Label(tint: string? = nil) { Text(\"a\").color(tint) }\n\
                  component Dot(tint) { Rect().fill(tint).onTap { emit(\"picked\", tint) } }\n\
                  component Faint(tint: string? = nil) { Text(\"a\").color(tint, opacity: 0.5) }\n";
    let first =
        vec![("shared.loom".into(), shared.into()), ("a.loom".into(), "VStack { Label() Dot(tint: \"red\") }".into())];
    let then = vec![
        ("colored.loom".into(), "VStack { Label() }.color(\"#00ff00\")".into()),
        ("sends.loom".into(), "VStack { Dot(tint: \"#ff0000\") }".into()),
        ("plain.loom".into(), "VStack { Label() }".into()),
        ("faded.loom".into(), "VStack { Faint() }".into()),
    ];
    let pages = in_two_runs(first, then, "shared.loom");
    assert!(names_a(&pages, "a value that nil left out", "colored.loom"), "{:?}", pages.new.notes);
    assert!(names_a(&pages, "a value that nil left out", "faded.loom"), "{:?}", pages.new.notes);
    assert!(names_a(&pages, "a text that is a color now", "sends.loom"), "{:?}", pages.new.notes);
    assert!(!pages.new.notes.iter().any(|note| note.file == "plain.loom" && note.level == Level::Ask));
}

#[test]
fn a_name_in_a_base_class_of_the_page_is_the_apps() {
    let page = "Views/Page.loom";
    let text = "state title = \"One\"\nstate other = 1\nText(\"{title} {other}\")";
    let mut app = App::default();
    app.read("[LoomPage(\"Page.loom\")] partial class Page : Middle<Page>, IShown { }");
    app.read("abstract class Middle<T> : Base where T : class { }");
    app.read("class Base { string Title => \"\"; }");
    app.read("class Unknown { int Other => 1; }");
    app.read("partial class Page { readonly Other _one = new Other(); List<Other> _more; }");
    let pages = Pages::new(vec![(page.into(), text.into())], None, &[], Some(app));
    let asked = pages.new.notes.iter().filter(|note| note.reason == "a state that nobody sets");
    let asked: Vec<&str> = asked.map(|note| note.what.as_str()).collect();
    assert!(matches!(asked[..], [one] if one.contains("`other`")), "{asked:?}");
}

fn collect(folder: &Path, name: &str, scripts: &mut Vec<(String, Script)>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = format!("{name}/{}", path.file_name().unwrap().to_string_lossy());
        if path.is_dir() {
            collect(&path, &name, scripts);
        } else if path.extension().is_some_and(|kind| kind == "scenario") {
            scripts.extend(Script::read(&std::fs::read_to_string(&path).unwrap()).map(|script| (name, script)));
        }
    }
}

#[test]
fn a_page_that_a_person_finished_is_the_one_compared() {
    let page = "page.loom";
    let mut pages = Pages::new(vec![(page.into(), "Text(\"One\")".into())], None, &[], None);
    assert!(matches!(pages.compare(page, None), Outcome::Same));
    pages.finish(page, "// converted\ncomponent Page { Text(\"Two\") }\n".into());
    assert!(matches!(pages.compare(page, None), Outcome::Differs(_)));
}

#[test]
fn a_page_gets_the_first_values_that_the_app_gives() {
    let page = "Views/Page.loom";
    let text = "state title = \"One\"\nText(title).onTap { title = \"Two\" }";
    let mut app = App::default();
    app.read("[LoomPage(\"Page.loom\")] class Page { string Title => \"\"; }");
    let pages = Pages::new(vec![(page.into(), text.into())], None, &[], Some(app));
    assert!(names_a(&pages, "a state that may come from the app", page));
    assert!(matches!(pages.compare(page, None), Outcome::Same));
}
