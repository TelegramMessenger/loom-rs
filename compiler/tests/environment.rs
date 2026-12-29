use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile, next};
use loom_page::drawing::{CHANGE_CONTENT, Content, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::{Rect, TextSize};
use loom_page::look::{Surroundings, Theme, Wording};
use loom_page::motion::{BACKGROUND, FRAME, OPACITY, Running};
use loom_page::transition::FADE;
use loom_page::view::{Logic, View};
use loom_page::{Document, PropKey, Value, file};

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
                source_id: path.to_str(),
                lints: false,
                pixels: false,
            };
            let source = fs::read_to_string(&path).unwrap();
            match compile(&source, &options) {
                Ok(result) => documents.push((path, result.document)),
                Err(error) => assert!(!next::is_converted(&source), "{}: {error}", path.display()),
            }
        }
    }
    for folder in ["runtime", "drawing_edges"] {
        for path in loom_files(&root().join("compiler/older").join(folder)) {
            let document = file::read(&fs::read(path.with_extension("page")).unwrap()).unwrap();
            documents.push((path, document));
        }
    }
    documents
}

fn page(source: &str) -> Document {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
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

const MIXED: &str = r#"extern image cat

component Page {
    state on = false
    state typed = ""

    VStack(spacing: 4, alignment: .center) {
        Text("one").id("text")
        TextField($typed).id("field")
        Toggle($on).id("toggle")
        Image(.cat).frame(width: 10, height: 10).id("image")
        Surface("face").frame(width: 10, height: 10).id("media")
        for i in range(50) {
            Rectangle().frame(width: 5, height: 5).id("rect\(i)")
        }
    }.justify(.center)
}"#;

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

const PARTING: &str = r#"extern image cat

component Page(away: bool = false) {
    state typed = ""

    VStack(spacing: 4, alignment: .center) {
        VStack(spacing: 4, alignment: .center) {
            Text("one").id("text")
            TextField($typed).id("field")
            Image(.cat).frame(width: 10, height: 10).id("image")
            Surface("face").frame(width: 10, height: 10).id("media")
        }.hidden(away).transition(.fade)
        Text("stays").id("stays")
    }.justify(.center)
}"#;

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

const READER: &str = r#"environment radius: number = 12

component Page(kept: int = 1) {
    VStack(alignment: .center) {
        Text("\(env.dark) \(env.highContrast) \(env.powerSaving) \(env.textScale)").id("words")
        Rectangle().frame(width: env.radius, height: 5).id("rect")
        Rectangle()
            .frame(width: env.active ? 100 : 50, height: 5)
            .animation(.linear(1), for: .all)
            .id("moving")
        for i in range(50) {
            Rectangle().frame(width: 5, height: 5)
        }
    }.justify(.center)
}"#;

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
    assert_eq!(state(&view, "env.radius"), Value::Double(12.0));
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
    assert_eq!(state(&view, "env.width"), Value::Double(12.0));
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

const MOVING: &str = r#"extern color card, text

environment radius: number = 12

component Page {
    state wide = false
    state shown = false
    state word = "one"
    public func widen() { withAnimation(.ease(1)) { wide = !wide } }
    public func show() { withAnimation(.ease(1)) { shown = !shown } }
    public func say() { word = "two" }

    VStack(alignment: .center) {
        Rectangle().frame(width: 300, height: 1)
        Rectangle()
            .fill(.card)
            .frame(width: 10, height: 5)
            .animation(.linear(1), for: .all)
            .id("own")
        Rectangle()
            .fill(.card)
            .frame(width: env.radius, height: 5)
            .animation(.linear(1), for: .color)
            .id("colored")
        Rectangle().fill(.card).frame(width: env.radius, height: 5).id("plain")
        Text("four").animation(.linear(1), for: .all).id("text")
        Text("four").id("jumps")
        Rectangle().fill(.card).frame(width: wide ? 100 : 50, height: 5).id("widened")
        Rectangle()
            .frame(width: 5, height: 5)
            .keyframes(opacity: [1, 0], background: [.card, .text], duration: 2, repeat: .forever)
            .id("pulse")
        if shown { Rectangle().fill(.card).frame(width: 5, height: 5).id("shown") }
        if env.radius > 20 {
            Rectangle()
                .frame(width: 5, height: 5)
                .transition(.fade)
                .animation(.linear(1), for: .all)
                .id("comes")
            Rectangle()
                .frame(width: 7, height: 5)
                .animation(.linear(1), for: .all)
                .matchedGeometry("flies")
                .id("flies")
        } else {
            Rectangle().frame(width: 5, height: 5).transition(.fade).id("goes")
            Rectangle()
                .frame(width: 9, height: 5)
                .animation(.linear(1), for: .all)
                .matchedGeometry("flies")
        }
        Text(env.radius > 20 ? "large" : word).textTransition(.fade).id("swapped")
        Spacer()
    }PAGE
}"#;

fn moving(structural: &str) -> Document {
    page(&MOVING.replace("PAGE", structural))
}

const LIGHT: u32 = 0xffff_ffff;
const DARK: u32 = 0xff33_3333;

fn carded(card: u32, radius: i64) -> Theme {
    let mut theme = around(|a| {
        a.wording = Wording::new(if radius > 20 { 2.0 } else { 1.0 }, "");
        a.values = vec![("radius".into(), Value::Int(radius))];
    });
    theme.colors.insert("card".into(), card);
    theme
}

fn surrounded(view: &mut View, theme: Theme) {
    view.surround(theme);
    view.call_again();
}

fn item(view: &View, id: &str) -> Option<u32> {
    let entries = view.drawing().unwrap().entries().iter();
    let name = |item: u32| view.items().value_of(view.document(), item, PropKey::Id).map(|v| v.text().to_string());
    entries.map(|e| e.item).find(|&item| view.items().has(item) && name(item).as_deref() == Some(id))
}

fn runs(view: &View, id: &str) -> Vec<Running> {
    view.animations().runs(item(view, id).unwrap_or_else(|| panic!("no {id}"))).to_vec()
}

fn played(view: &View, id: &str) -> Vec<u32> {
    runs(view, id).iter().map(|r| r.property).collect()
}

fn grey(color: u32) -> f64 {
    f64::from(color & 255) / 255.0
}

#[test]
fn what_has_an_animation_moves_to_the_new_environment_and_the_rest_jumps() {
    let (mut view, _) = view(&moving(""), carded(LIGHT, 12));
    surrounded(&mut view, carded(DARK, 30));
    view.update(NOW + 1.0);
    let own = runs(&view, "own");
    assert_eq!(own.iter().map(|r| r.property).collect::<Vec<_>>(), [BACKGROUND]);
    assert_eq!((own[0].from[1], own[0].to[1]), (grey(LIGHT), grey(DARK)));
    assert_eq!((own[0].start, own[0].end()), (NOW + 1.0, NOW + 2.0));
    assert_eq!(played(&view, "colored"), [BACKGROUND], "its width has no animation");
    assert_eq!(played(&view, "text"), [FRAME]);
    for still in ["plain", "jumps", "widened"] {
        assert!(runs(&view, still).is_empty(), "{still}");
    }
    assert_eq!(view.animations().moving_until(), f64::INFINITY, "the pulse goes on");
}

#[test]
fn nothing_comes_or_goes_with_an_animation_when_the_environment_changes() {
    for structural in ["", ".contentAnimation(.easeOut(0.5))"] {
        for (first, second) in [(12, 30), (30, 12)] {
            let (mut view, _) = view(&moving(structural), carded(LIGHT, first));
            surrounded(&mut view, carded(LIGHT, second));
            view.send("widen", &[]);
            view.send("show", &[]);
            view.update(NOW + 1.0);
            assert!(!view.drawing().unwrap().has_leaving());
            assert!(view.animations().leaving().is_empty());
            let news: &[&str] = if second == 30 { &["comes", "flies", "swapped"] } else { &["goes", "swapped"] };
            for new in news.iter().chain(&["shown", "widened"]) {
                assert!(runs(&view, new).is_empty(), "{new}");
            }
            surrounded(&mut view, carded(DARK, second));
            view.update(NOW + 2.0);
            assert!(news.iter().all(|new| !played(&view, new).contains(&FADE)), "nor in the next one");
            view.send("show", &[]);
            view.update(NOW + 3.0);
            assert!(view.drawing().unwrap().has_leaving(), "an ordinary update plays all again");
        }
    }
}

#[test]
fn a_text_that_was_measured_before_the_environment_changed_does_not_play() {
    let (mut view, _) = view(&moving(""), carded(LIGHT, 12));
    view.send("say", &[]);
    view.measure(NOW + 1.0);
    surrounded(&mut view, carded(DARK, 12));
    view.update(NOW + 1.0);
    assert!(!view.drawing().unwrap().has_leaving() && runs(&view, "swapped").is_empty());
    let before = shown(&view);
    view.update(NOW + 9.0);
    assert_eq!(shown(&view), before);
}

#[test]
fn what_was_moving_coming_or_going_goes_on_to_the_new_values() {
    let (mut view, _) = view(&moving(""), carded(LIGHT, 12));
    view.send("widen", &[]);
    view.send("show", &[]);
    view.update(NOW + 1.0);
    let (widened, coming) = (runs(&view, "widened"), runs(&view, "shown"));
    assert_eq!(widened.len(), 1);
    assert!(coming.iter().any(|r| r.property == FADE));
    surrounded(&mut view, carded(DARK, 12));
    view.update(NOW + 1.5);
    assert_eq!((runs(&view, "widened"), runs(&view, "shown")), (widened, coming));

    view.update(NOW + 3.0);
    view.send("show", &[]);
    view.update(NOW + 3.0);
    let until = view.animations().leaving()[0].1;
    assert_eq!(until, NOW + 4.0);
    surrounded(&mut view, carded(LIGHT, 12));
    view.update(NOW + 3.5);
    assert!(view.drawing().unwrap().has_leaving());
    assert_eq!(view.next(), until);
    view.update(until);
    assert!(!view.drawing().unwrap().has_leaving());

    surrounded(&mut view, carded(DARK, 12));
    view.update(NOW + 5.0);
    surrounded(&mut view, carded(LIGHT, 12));
    view.update(NOW + 5.5);
    let back = runs(&view, "own")[0];
    let middle = f64::midpoint(grey(LIGHT), grey(DARK));
    assert!((back.from[1] - middle).abs() < 1e-9 && back.to[1] == grey(LIGHT), "{back:?}");
    assert_eq!((back.start, back.end()), (NOW + 5.5, NOW + 6.5));
}

const RETURNING: &str = r#"environment radius: number = 12

component Page {
    state away = false
    public func leave() { away = true }

    VStack(spacing: 8, alignment: .center) {
        Rectangle()
            .frame(width: 5, height: 5)
            .hidden(away && env.radius <= 20)
            .transition(.fade)
            .animation(.linear(1), for: .all)
            .id("back")
    }.justify(.center)
}"#;

#[test]
fn what_the_environment_brings_back_turns_around_where_it_is() {
    let (mut view, _) = view(&page(RETURNING), carded(LIGHT, 12));
    view.send("leave", &[]);
    view.update(NOW + 1.0);
    surrounded(&mut view, carded(LIGHT, 30));
    view.update(NOW + 1.25);
    let back = runs(&view, "back").into_iter().find(|r| r.property == FADE).unwrap();
    assert!((back.from[0] - 0.75).abs() < 1e-9 && back.to[0] == 1.0, "{back:?}");
    assert!(!view.drawing().unwrap().has_leaving());
}

#[test]
fn key_frames_that_play_take_the_new_colors_and_keep_their_time() {
    let (mut view, _) = view(&moving(""), carded(LIGHT, 12));
    let tracks = |view: &View| view.animations().tracks(item(view, "pulse").unwrap()).to_vec();
    let before = tracks(&view);
    assert_eq!(before.iter().map(|t| t.property).collect::<Vec<_>>(), [OPACITY, BACKGROUND]);
    surrounded(&mut view, carded(DARK, 12));
    view.update(NOW + 0.5);
    let after = tracks(&view);
    assert_eq!(after[0], before[0]);
    assert_eq!((after[1].start, after[1].duration), (before[1].start, before[1].duration));
    assert_ne!(after[1].id, before[1].id);
    assert_eq!((before[1].keys[0].value[1], after[1].keys[0].value[1]), (grey(LIGHT), grey(DARK)));
    surrounded(&mut view, around(|a| a.assets = 9));
    let mut same = carded(DARK, 12);
    same.colors.insert("other".into(), LIGHT);
    surrounded(&mut view, same);
    view.update(NOW + 0.6);
    assert_eq!(tracks(&view), after);
}

#[test]
fn a_theme_of_a_view_a_new_size_and_a_reload_play_nothing() {
    let document = moving("");
    let is_still =
        |view: &View| view.drawing().unwrap().entries().iter().all(|e| view.animations().runs(e.item).is_empty());
    let (mut view, _) = view(&document, carded(LIGHT, 12));
    view.set_theme(carded(DARK, 30));
    view.update(NOW + 1.0);
    assert!(is_still(&view), "set_theme");
    surrounded(&mut view, carded(LIGHT, 12));
    view.resize(300.0, 800.0, 1.0);
    view.update(NOW + 2.0);
    assert!(is_still(&view), "resize");
    view.locale();
    surrounded(&mut view, carded(DARK, 30));
    view.update(NOW + 3.0);
    assert!(is_still(&view), "locale");
    for before in [true, false] {
        if before {
            surrounded(&mut view, carded(LIGHT, 12));
        }
        view.reload(Arc::new(Logic::prepare(&document)), document.clone(), Box::new(App(Rc::default())));
        if !before {
            surrounded(&mut view, carded(DARK, 30));
        }
        view.update(NOW + 4.0);
        assert!(is_still(&view), "reload");
    }
}
