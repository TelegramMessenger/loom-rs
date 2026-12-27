use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile};
use loom_page::drawing::{CHANGE_CONTENT, Content, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::{Rect, TextSize};
use loom_page::look::{Surroundings, Theme, Wording};
use loom_page::view::{Logic, View};
use loom_page::{Document, PropKey, Value};

const NOW: f64 = 1_750_000_000.0;

struct App(Rc<RefCell<Vec<String>>>);

fn scaled(look: &Look) -> f64 {
    match &look.content {
        Content::Control(c) => c.wording.text_scale(),
        Content::Field(f) => f.wording.text_scale(),
        Content::Content { wording, .. } => wording.text_scale(),
        _ => 1.0,
    }
}

impl Host for App {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, _: &[Value]) -> Value {
        Value::Null
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn speak(&mut self, language: &str) {
        self.0.borrow_mut().push(language.into());
    }

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, text: &Text, max_width: f64) -> TextSize {
        let size = text.runs.first().map_or(16.0, |r| r.font.size) * text.wording.text_scale();
        let length: usize = text.runs.iter().map(|r| r.text.chars().count()).sum();
        let natural = (length + text.wording.language().len()) as f64 * size * 0.53;
        let width = natural.min(max_width.max(size / 2.0));
        let lines = (natural / width.max(1.0)).ceil().max(1.0) as u32;
        let lines = if text.max_lines > 0 { lines.min(text.max_lines) } else { lines };
        let height = f64::from(lines) * size * 1.23;
        TextSize { width, height, baseline: size, last_baseline: height - size * 0.2, lines }
    }

    fn measure(&mut self, look: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        match &look.content {
            Content::Image { name, .. } => Some((name.len() as f64 * 4.3, 20.7)),
            Content::Control(_) | Content::Field(_) | Content::Content { .. } => {
                Some((40.0 * scaled(look), 20.0 * scaled(look)))
            }
            _ => None,
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests")
}

fn loom_files(folder: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
    let mut files: Vec<_> = files.filter(|p| p.extension().is_some_and(|x| x == "loom")).collect();
    files.sort();
    files
}

fn documents() -> Vec<(PathBuf, Document)> {
    let mut libraries = Libraries::standard();
    for folder in ["compiler/libraries", "runtime/libraries"] {
        for entry in fs::read_dir(root().join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|x| x == "json") {
                libraries.declare(Library::from_json(&fs::read_to_string(path).unwrap()).unwrap());
            }
        }
    }
    let mut documents = Vec::new();
    for folder in ["runtime/pages", "benchmarks", "layout/pages", "drawing/pages", "drawing/edges"] {
        let folder = root().join(folder);
        let prelude = folder.join("prelude.loom");
        let prelude = prelude.exists().then(|| Prelude::parse(&fs::read_to_string(&prelude).unwrap()).unwrap());
        for path in loom_files(&folder) {
            let options = Options {
                prelude: prelude.as_ref(),
                libraries: &libraries,
                resolver: None,
                source_id: None,
                lints: false,
                pixels: false,
            };
            if let Ok(result) = compile(&fs::read_to_string(&path).unwrap(), &options) {
                documents.push((path, result.document));
            }
        }
    }
    documents
}

fn page(source: &str) -> Document {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let mut document = compile(&format!("title \"T\"\n{source}"), &options).unwrap_or_else(|e| panic!("{e}")).document;
    for state in &mut document.state {
        if let Some(name) = state.name.strip_prefix("env_") {
            state.name = format!("env.{name}").into();
        }
    }
    document
}

fn view(document: &Document, theme: Theme) -> (View, Rc<RefCell<Vec<String>>>) {
    let asked = Rc::default();
    let app = Box::new(App(Rc::clone(&asked)));
    let mut view = View::drawn(Arc::new(Logic::prepare(document)), document.clone(), app, theme);
    view.resize(400.0, 800.0, 1.0);
    view.update(NOW);
    (view, asked)
}

fn around(change: impl FnOnce(&mut Surroundings)) -> Theme {
    let mut around = Surroundings::default();
    change(&mut around);
    let mut theme = Theme { around: Some(around.into()), ..Theme::default() };
    theme.colors.insert("text".into(), 0xff10_1010);
    theme
}

fn worded(text_scale: f64, language: &str) -> Theme {
    around(|a| a.wording = Wording::new(text_scale, language))
}

fn shown(view: &View) -> Vec<(Look, Rect)> {
    let (drawing, layout) = (view.drawing().unwrap(), view.layout().unwrap());
    let entries = drawing.entries().iter();
    entries
        .map(|e| {
            let mut look = drawing.look(e).clone();
            if let Content::Text(text) = &mut look.content {
                text.layout = 0;
            }
            (look, layout.exact_frame(e.item))
        })
        .collect()
}

fn changed(view: &View) -> Vec<String> {
    let drawing = view.drawing().unwrap();
    let changes = drawing.changes().iter().filter(|c| c.1 & CHANGE_CONTENT != 0);
    let names = changes.map(|&(at, _)| {
        let id = view.items().value_of(view.document(), drawing.entries()[at as usize].item, PropKey::Id);
        id.map(|v| v.text()).unwrap_or_default()
    });
    let mut names: Vec<String> = names.collect();
    names.sort();
    names
}

fn state(view: &View, name: &str) -> Value {
    view.slots()[view.slot(name).unwrap()].clone()
}

#[test]
fn a_page_is_the_same_however_it_came_to_its_environment() {
    let mut dark = worded(1.5, "it");
    dark.dark = true;
    dark.colors.insert("text".into(), 0xffee_eeee);
    let steps = [worded(1.5, ""), worded(1.5, "it"), dark, around(|a| a.assets = 3), around(|_| {}), Theme::default()];
    let (mut moved, mut kept_rows) = (0, 0);
    for (path, document) in &documents() {
        let (mut changed, _) = view(document, Theme::default());
        let first = shown(&changed);
        for (step, theme) in steps.iter().enumerate() {
            changed.surround(theme.clone());
            changed.call_again();
            changed.update(NOW);
            let (now, fresh) = (shown(&changed), shown(&view(document, theme.clone()).0));
            if now.len() != fresh.len() {
                kept_rows += 1;
                continue;
            }
            for (now, fresh) in now.iter().zip(&fresh) {
                assert_eq!(now, fresh, "{} at step {step}", path.display());
            }
            moved += usize::from(step == 0 && now.iter().zip(&first).any(|(a, b)| a.1 != b.1));
        }
    }
    assert!(moved > 20, "only {moved} pages moved");
    assert!(kept_rows < 20, "{kept_rows} pages kept rows that a new view doesn't build");
}

const MIXED: &str = r#"state on = false
state typed = ""
VStack(spacing: 4) {
    Text("one").id("text")
    TextField(text: $typed).id("field")
    Toggle(isOn: $on).id("toggle")
    Image("cat").frame(width: 10, height: 10).id("image")
    Media("face").frame(width: 10, height: 10).id("media")
    for i in range(50) key i { Rect().frame(width: 5, height: 5).id("rect\(i)") }
}
"#;

#[test]
fn only_what_has_words_is_made_again_for_another_text_size_or_language() {
    let (mut view, asked) = view(&page(MIXED), worded(1.0, ""));
    assert!(asked.borrow().is_empty());
    for (theme, language) in [(worded(2.0, ""), ""), (worded(2.0, "ar"), "ar"), (worded(1.0, ""), "")] {
        let before = view.work();
        view.surround(theme);
        view.update(NOW);
        assert_eq!(changed(&view), ["field", "media", "text", "toggle"]);
        assert_eq!(view.work().described - before.described, 4);
        assert_eq!(view.work().texts - before.texts, 1);
        assert_eq!(view.theme().unwrap().language(), language);
    }
    assert_eq!(*asked.borrow(), ["ar", ""]);
}

#[test]
fn with_other_assets_all_images_and_texts_change() {
    let (mut view, _) = view(&page(MIXED), worded(1.0, ""));
    let layout = |view: &View| {
        let drawing = view.drawing().unwrap();
        drawing.entries().iter().find_map(|e| match &drawing.look(e).content {
            Content::Text(t) => Some(t.layout),
            _ => None,
        })
    };
    let before = layout(&view);
    view.surround(around(|a| a.assets = 1));
    view.update(NOW);
    assert_eq!(changed(&view), ["field", "image", "media", "text", "toggle"]);
    assert_ne!(layout(&view), before);
    view.surround(around(|a| a.assets = 1));
    assert!(!view.needs_update());
}

const PARTING: &str = r#"state away = false
state typed = ""
VStack(spacing: 4) {
    VStack(spacing: 4) {
        Text("one").id("text")
        TextField(text: $typed).id("field")
        Image("cat").frame(width: 10, height: 10).id("image")
        Media("face").frame(width: 10, height: 10).id("media")
    }.hidden(away).transition(.fade)
    Text("stays").id("stays")
}
"#;

#[test]
fn what_leaves_when_the_environment_changes_has_the_new_one_when_it_comes_back() {
    let document = page(PARTING);
    let theme = around(|a| {
        a.wording = Wording::new(2.0, "it");
        a.assets = 5;
    });
    let fresh = shown(&view(&document, theme.clone()).0);
    for back in [1.2, 9.0] {
        let (mut view, _) = view(&document, around(|_| {}));
        let away = view.slot("away").unwrap();
        view.set(away, Value::Bool(true));
        view.update(NOW + 1.0);
        view.update(NOW + 1.1);
        assert!(view.drawing().unwrap().has_leaving());
        view.surround(theme.clone());
        view.update(NOW + 1.1);
        assert!(view.drawing().unwrap().has_leaving());
        assert_eq!(changed(&view), ["field", "image", "media", "stays", "text"]);
        view.update(NOW + back);
        view.set(away, Value::Bool(false));
        view.update(NOW + back);
        view.update(NOW + back + 5.0);
        assert_eq!(shown(&view), fresh, "back after {back} s");
    }
}

const READER: &str = r#"state env_dark = false
state env_highContrast = false
state env_textScale = 1.0
state env_powerSaving = false
state env_active = false
state env_radius = 12
state kept = 1
VStack(spacing: 0) {
    Text("\(env_dark) \(env_highContrast) \(env_powerSaving) \(env_textScale)").id("words")
    Rect().frame(width: env_radius, height: 5).id("rect")
    Rect().frame(width: env_active ? 100 : 50, height: 5).animation(.linear(1)).id("moving")
    for i in range(50) key i { Rect().frame(width: 5, height: 5) }
}
"#;

#[test]
fn a_page_reads_what_is_around_it() {
    let (mut view, _) = view(&page(READER), around(|_| {}));
    let words = |view: &View| match &shown(view)[1].0.content {
        Content::Text(t) => t.runs[0].text.to_string(),
        other => panic!("{other:?}"),
    };
    assert_eq!(words(&view), "false false false 1");
    let mut theme = around(|a| {
        a.high_contrast = true;
        a.wording = Wording::new(1.25, "");
        a.values = vec![("radius".into(), Value::Double(20.5)), ("unread".into(), Value::Int(1))];
    });
    theme.dark = true;
    view.surround(theme);
    view.update(NOW);
    assert_eq!(words(&view), "true true false 1.25");
    assert_eq!(state(&view, "env.radius"), Value::Double(20.5));
    view.surround(around(|_| {}));
    view.update(NOW);
    assert_eq!(words(&view), "false false false 1");
    assert_eq!(state(&view, "env.radius"), Value::Int(12));
}

#[test]
fn one_value_describes_only_what_reads_it() {
    let (mut view, _) = view(&page(READER), around(|_| {}));
    let before = view.work();
    view.surround(around(|a| a.values = vec![("radius".into(), Value::Int(30))]));
    view.update(NOW);
    assert_eq!(view.work().described - before.described, 1);
    assert_eq!(view.work().texts, before.texts);
    view.surround(around(|a| a.values = vec![("radius".into(), Value::Int(30)), ("other".into(), Value::Int(1))]));
    assert!(!view.needs_update());
}

#[test]
fn a_window_that_comes_to_the_front_animates_what_reads_it() {
    let (mut view, _) = view(&page(READER), around(|_| {}));
    view.surround(around(|a| a.active = true));
    view.update(NOW + 1.0);
    assert_eq!(state(&view, "env.active"), Value::Bool(true));
    assert!(!view.animations().changed().is_empty(), "it jumped");
}

#[test]
fn a_reloaded_page_takes_the_environment_and_not_the_old_values() {
    let document = page(READER);
    let theme = around(|a| {
        a.wording = Wording::new(1.0, "it");
        a.values = vec![("radius".into(), Value::Int(30))];
    });
    let (mut view, _) = view(&document, theme);
    let kept = document.state.iter().position(|s| &*s.name == "kept").unwrap();
    view.set(kept, Value::Int(5));
    view.update(NOW);
    let mut document = document;
    for state in &mut document.state {
        if &*state.name == "env.radius" {
            state.name = "env.width".into();
        }
    }
    let asked = Rc::default();
    view.reload(Arc::new(Logic::prepare(&document)), document, Box::new(App(Rc::clone(&asked))));
    view.update(NOW);
    assert_eq!(state(&view, "env.width"), Value::Int(12));
    assert_eq!(state(&view, "kept"), Value::Int(5));
    assert_eq!(*asked.borrow(), ["it"]);
}

#[test]
fn a_value_of_another_kind_is_named_with_both_kinds() {
    let document = page(READER);
    let given = |value: Value| around(|a| a.values = vec![("radius".into(), value)]).misfit(&document);
    assert_eq!(given(Value::Double(1.5)), None);
    assert_eq!(
        given(Value::string("wide")).unwrap(),
        "the environment gives a string for `radius`, which is a number in the page"
    );
    assert!(given(Value::Null).unwrap().contains("none"));
    assert_eq!(around(|a| a.values = vec![("unread".into(), Value::Null)]).misfit(&document), None);
}
