use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile, next};
use loom_page::drawing::{Content, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::{Rect, TextSize};
use loom_page::look::{Font, NamedFont, Theme};
use loom_page::view::{Logic, View};
use loom_page::{Document, NodeKind, PropKey, Value, file};

const SCALES: [f64; 7] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests")
}

fn libraries() -> Libraries {
    let mut libraries = Libraries::standard();
    for folder in ["compiler/libraries", "runtime/libraries"] {
        let mut manifests: Vec<PathBuf> = fs::read_dir(root().join(folder))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        manifests.sort();
        for path in manifests {
            libraries.declare(Library::from_json(&fs::read_to_string(&path).unwrap()).unwrap());
        }
    }
    libraries
}

fn loom_files(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "loom") && !p.ends_with("prelude.loom"))
        .collect();
    files.sort();
    files
}

fn documents() -> Vec<(PathBuf, Document)> {
    let libraries = libraries();
    let mut folders: Vec<PathBuf> =
        fs::read_dir(root().join("compiler/pages")).unwrap().map(|e| e.unwrap().path()).collect();
    folders.sort();
    folders.extend(
        ["interpreter/pages", "runtime/pages", "benchmarks", "layout/pages", "drawing/pages", "drawing/edges"]
            .map(|f| root().join(f)),
    );
    let mut documents = Vec::new();
    for folder in folders {
        let prelude_path = folder.join("prelude.loom");
        let prelude =
            prelude_path.exists().then(|| Prelude::parse(&fs::read_to_string(&prelude_path).unwrap()).unwrap());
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

fn theme() -> Theme {
    let mut theme = Theme::default();
    for (name, color) in
        [("text", 0xff10_1010), ("accent", 0xff20_80f0), ("separator", 0xffc0_c0c0), ("surface", 0xfff0_f0f0)]
    {
        theme.colors.insert(name.into(), color);
    }
    let font = |size: f64, weight: u32| NamedFont {
        font: Font { family: "".into(), size, weight, flags: 0 },
        line_height: 0.0,
    };
    theme.fonts.insert("body".into(), font(14.0, 400));
    theme.fonts.insert("headline".into(), font(16.0, 600));
    theme
}

struct Measurer;

impl Host for Measurer {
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

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, text: &Text, max_width: f64) -> TextSize {
        let size = text.runs.first().map_or(16.0, |r| r.font.size);
        let length: usize = text.runs.iter().map(|r| r.text.chars().count()).sum();
        let natural = length as f64 * size * 0.53;
        let width = natural.min(max_width.max(size / 2.0));
        let mut lines = (natural / width.max(1.0)).ceil().max(1.0) as u32;
        if text.max_lines > 0 {
            lines = lines.min(text.max_lines);
        }
        let height = f64::from(lines) * size * 1.23;
        TextSize { width, height, baseline: size, last_baseline: height - size * 0.2, lines }
    }

    fn measure(&mut self, look: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        match &look.content {
            Content::Image { name, .. } => Some((name.len() as f64 * 4.3, 20.7)),
            _ => None,
        }
    }
}

fn rule(points: f64, scale: f64) -> f64 {
    if points == 0.0 { 0.0 } else { (points.abs() * scale - 0.01).round().max(1.0).copysign(points) }
}

fn whole(v: f64) -> bool {
    !v.is_finite() || (v - v.round()).abs() < 1e-6
}

fn view(document: &Document, width: f64, scale: f64) -> View {
    let mut view = View::with_host(Arc::new(Logic::prepare(document)), document.clone(), Box::new(Measurer));
    view.set_theme(theme());
    view.resize(width, 800.0, scale);
    view.update(1_750_000_000.0);
    view
}

fn number(view: &View, item: u32, key: PropKey) -> Option<f64> {
    match view.items().value_of(view.document(), item, key)? {
        Value::Int(i) => Some(i as f64),
        Value::Double(d) if d.is_finite() => Some(d),
        _ => None,
    }
}

fn has(view: &View, item: u32, keys: &[PropKey]) -> bool {
    keys.iter().any(|&k| view.items().value_of(view.document(), item, k).is_some())
}

fn margin(view: &View, item: u32, side: PropKey, axis: PropKey) -> f64 {
    [side, axis, PropKey::Margin].iter().find_map(|&k| number(view, item, k)).unwrap_or(0.0)
}

fn kind(view: &View, item: u32) -> NodeKind {
    view.document().nodes[view.items().node(item) as usize].kind
}

fn check(name: &str, view: &View, scale: f64, failures: &mut Vec<String>) {
    let layout = view.layout().unwrap();
    let entries = view.drawing().unwrap().entries();
    let px = |v: f64| v * scale;
    for (k, e) in entries.iter().enumerate() {
        if !layout.shown(e.item) {
            continue;
        }
        let shown = layout.frame(e.item);
        let laid = layout.exact_frame(e.item);
        let at = |what: &str| format!("{name} at {scale}: {what} of item {k} ({:?}) {laid:?}", kind(view, e.item));
        if ![laid.x, laid.y, laid.width, laid.height].map(px).into_iter().all(whole) {
            failures.push(at("an edge off the pixels"));
        }
        if shown.width != laid.width || shown.height != laid.height {
            failures.push(at(&format!("moved to {shown:?}, a size")));
        }
        for (key, size, limits) in [
            (PropKey::Width, laid.width, [PropKey::MinWidth, PropKey::MaxWidth, PropKey::Aspect]),
            (PropKey::Height, laid.height, [PropKey::MinHeight, PropKey::MaxHeight, PropKey::Aspect]),
        ] {
            if let Some(v) = number(view, e.item, key)
                && v >= 0.0
                && !has(view, e.item, &limits)
                && (px(size) - rule(v, scale)).abs() > 1e-6
            {
                failures.push(at(&format!("{key:?} {v} as {} pixels", px(size))));
            }
        }
        let vertical = match kind(view, e.item) {
            NodeKind::Vstack => true,
            NodeKind::Hstack => false,
            _ => continue,
        };
        if view.items().value_of(view.document(), e.item, PropKey::Justify).is_some() {
            continue;
        }
        let spacing = number(view, e.item, PropKey::Spacing).unwrap_or(8.0);
        let kids: Vec<(u32, Rect)> = entries
            .iter()
            .filter(|c| c.parent == k as u32 && layout.shown(c.item))
            .map(|c| (c.item, layout.exact_frame(c.item)))
            .collect();
        if kids.len() != view.items().children(e.item).len() {
            continue;
        }
        for pair in kids.windows(2) {
            let ((a, fa), (b, fb)) = (pair[0], pair[1]);
            let (gap, after, before) = if vertical {
                (
                    fb.y - fa.y - fa.height,
                    margin(view, a, PropKey::MarginBottom, PropKey::MarginV),
                    margin(view, b, PropKey::MarginTop, PropKey::MarginV),
                )
            } else {
                (
                    fb.x - fa.x - fa.width,
                    margin(view, a, PropKey::MarginTrailing, PropKey::MarginH),
                    margin(view, b, PropKey::MarginLeading, PropKey::MarginH),
                )
            };
            let expected = rule(spacing, scale) + rule(after, scale) + rule(before, scale);
            if (px(gap) - expected).abs() > 1e-6 {
                failures.push(at(&format!("a step of {} pixels, not {expected}", px(gap))));
            }
        }
    }
}

#[test]
fn every_page_is_on_whole_pixels_at_every_scale() {
    let mut failures = Vec::new();
    let documents = documents();
    for (path, document) in &documents {
        let name = path.strip_prefix(root()).unwrap().display().to_string();
        for scale in SCALES {
            check(&name, &view(document, 400.0, scale), scale, &mut failures);
        }
    }
    assert!(documents.len() > 60, "{} pages", documents.len());
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures[..failures.len().min(400)].join("\n"));
}

fn page(source: &str) -> Document {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).unwrap().document
}

fn named(view: &View, id: &str) -> Rect {
    let entry =
        view.drawing().unwrap().entries().iter().find(|e| {
            view.items().value_of(view.document(), e.item, PropKey::Id).is_some_and(|v| v.as_str() == Some(id))
        });
    view.layout().unwrap().frame(entry.unwrap_or_else(|| panic!("no {id}")).item)
}

fn view_with_halves_up(document: &Document, scale: f64) -> View {
    let mut view = View::with_host(Arc::new(Logic::prepare(document)), document.clone(), Box::new(Measurer));
    view.set_theme(Theme { halves_up: true, ..theme() });
    view.resize(400.0, 800.0, scale);
    view.update(1_750_000_000.0);
    view
}

#[test]
fn halves_round_up_when_the_app_asks() {
    let document = page(
        r#"extern color accent

component Page {
    VStack(spacing: 3) {
        Rectangle().frame(width: 34, height: 47).border(.accent).id("a")
        Rectangle().frame(width: 21, height: 1px).id("b")
        Rectangle().frame(width: 5, height: 5).margin(leading: 7).id("c")
    }.fillWidth().fillHeight()
}"#,
    );
    for scale in SCALES {
        let view = view_with_halves_up(&document, scale);
        let px = |v: f64| (v * scale * 1e6).round() / 1e6;
        let up = |points: f64| (points * scale + 0.5).floor();
        let [a, b, c] = ["a", "b", "c"].map(|id| named(&view, id));
        assert_eq!((px(a.width), px(a.height)), (up(34.0), up(47.0)), "at {scale}");
        assert_eq!((px(b.width), px(b.height)), (up(21.0), up(1.0)), "at {scale}");
        assert_eq!((px(b.y - a.y - a.height), px(c.x)), (up(3.0), up(7.0)), "at {scale}");
        let drawing = view.drawing().unwrap();
        let widths =
            drawing.entries().iter().find_map(|e| drawing.look(e).style.as_ref()?.border.as_ref().map(|b| b.widths));
        assert_eq!(widths.unwrap().map(px), [up(1.0); 4], "the border at {scale}");
    }
}

fn all_frames(view: &View) -> Vec<Rect> {
    let entries = view.drawing().unwrap().entries();
    entries.iter().map(|e| view.layout().unwrap().exact_frame(e.item)).collect()
}

#[test]
fn a_page_is_the_same_however_it_came_to_round_halves_up() {
    let (mut moved, mut kept_rows) = (0, 0);
    for (path, document) in &documents() {
        for scale in [1.0, 1.25, 1.5] {
            let mut same = |now: Vec<Rect>, fresh: &Vec<Rect>| {
                if now.len() == fresh.len() {
                    assert!(now == *fresh, "{} at {scale}", path.display());
                } else {
                    kept_rows += 1;
                }
            };
            let up = all_frames(&view_with_halves_up(document, scale));
            let mut changed = view(document, 400.0, scale);
            let down = all_frames(&changed);
            changed.set_theme(Theme { halves_up: true, ..theme() });
            changed.update(1_750_000_000.0);
            same(all_frames(&changed), &up);
            moved += usize::from(down != up);
            changed.set_theme(theme());
            changed.update(1_750_000_000.0);
            same(all_frames(&changed), &down);
        }
    }
    assert!(moved > 10, "only {moved} pages moved");
    assert!(kept_rows < 10, "{kept_rows} pages kept rows that a new view doesn't build");
}

#[test]
fn a_page_is_the_same_however_it_came_to_its_scale() {
    let (mut moved, mut kept_rows) = (0, 0);
    for (path, document) in &documents() {
        for halves_up in [false, true] {
            let fresh = if halves_up { view_with_halves_up(document, 1.5) } else { view(document, 400.0, 1.5) };
            let mut changed = view(document, 400.0, 1.0);
            let before = all_frames(&changed);
            changed.resize(400.0, 800.0, 1.5);
            changed.set_theme(Theme { halves_up, ..theme() });
            changed.update(1_750_000_000.0);
            let (now, fresh) = (all_frames(&changed), all_frames(&fresh));
            if now.len() == fresh.len() {
                assert!(now == fresh, "{}, halves up: {halves_up}", path.display());
                moved += usize::from(before != now);
            } else {
                kept_rows += 1;
            }
        }
    }
    assert!(moved > 50, "only {moved} pages moved");
    assert!(kept_rows < 10, "{kept_rows} pages kept rows that a new view doesn't build");
}

#[test]
fn a_page_that_showed_nothing_while_its_scale_changed_is_laid_out_at_the_new_one() {
    let document = page(
        r#"component Page(shown: bool = false) {
    if shown {
        VStack(spacing: 3) {
            Text("A text of some length").id("text")
            Rectangle().frame(width: 34, height: 47).id("box")
        }
    }
}"#,
    );
    let show = |view: &mut View, shown: bool| {
        let slot = view.slot("shown").unwrap();
        view.set(slot, Value::Bool(shown));
    };
    let at = 1_750_000_000.0;
    let mut fresh = view(&document, 400.0, 1.5);
    show(&mut fresh, true);
    fresh.update(at);
    for shown_before in [false, true] {
        for with_theme in [false, true] {
            let mut view = view(&document, 400.0, 1.0);
            show(&mut view, shown_before);
            view.update(at);
            show(&mut view, false);
            view.resize(400.0, 800.0, 1.5);
            if with_theme {
                view.set_theme(theme());
            }
            view.update(at);
            show(&mut view, true);
            view.update(at);
            for id in ["text", "box"] {
                assert_eq!(named(&view, id), named(&fresh, id), "{id}, before: {shown_before}, theme: {with_theme}");
            }
        }
    }
}

fn in_32_bits(v: f64) -> f64 {
    f64::from(v as f32)
}

#[test]
fn a_page_is_the_same_when_its_size_comes_in_32_bits() {
    let mut rounded = 0;
    for (path, document) in &documents() {
        for scale in [1.25, 1.5, 1.75] {
            for (wide, high) in [(901.0, 1201.0), (1003.0, f64::INFINITY)] {
                let (width, height) = (wide / scale, high / scale);
                let open = |width: f64, height: f64| {
                    let mut view = view(document, 400.0, scale);
                    view.resize(width, height, scale);
                    let size = view.measure(1_750_000_000.0);
                    view.update(1_750_000_000.0);
                    (size, all_frames(&view))
                };
                assert!(
                    open(in_32_bits(width), in_32_bits(height)) == open(width, height),
                    "{} at {scale}, {wide} by {high} pixels",
                    path.display()
                );
                rounded += usize::from(in_32_bits(width) != width);
            }
        }
    }
    assert!(rounded > 300, "only {rounded} widths differ in 32 bits");
}

fn filled() -> Document {
    page("component Page { Rectangle().fillWidth().fillHeight() }")
}

fn size_of(view: &View) -> (f64, f64) {
    let root = view.layout().unwrap().exact_frame(view.items().root());
    (root.width, root.height)
}

#[test]
fn a_size_near_a_pixel_is_that_pixel_and_any_other_stays() {
    let document = filled();
    let given = |width: f64, height: f64, scale: f64| {
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document.clone(), Box::new(Measurer));
        view.set_theme(theme());
        view.resize(width, height, scale);
        view.update(1_750_000_000.0);
        size_of(&view)
    };
    for scale in [1.25, 1.5, 1.75, 2.25, 2.5, 3.0, 3.5, 4.5, 5.0] {
        for back in 1..10 {
            let largest = ((8192.0 * scale) as i64 - back) as f64 / scale;
            let high = 901.0 / scale;
            assert_eq!(given(in_32_bits(largest), in_32_bits(high), scale), (largest, high), "at {scale}");
        }
    }
    for (width, height, scale) in
        [(600.5, 300.25, 1.0), (601.0, 300.5, 1.5), (600.002, 300.0, 1.0), (0.0, 0.0, 1.5), (400.0, 300.0, 0.0)]
    {
        assert_eq!(given(width, height, scale), (width, height), "at {scale}");
    }
}

#[test]
fn the_same_pixels_in_32_bits_are_no_other_size() {
    let mut view = view(&filled(), 901.0 / 1.5, 1.5);
    assert!(!view.needs_update());
    view.resize(in_32_bits(901.0 / 1.5), 800.0, 1.5);
    assert!(!view.needs_update());
    view.resize(902.0 / 1.5, 800.0, 1.5);
    assert!(view.needs_update());
}

#[test]
fn cells_placed_by_margins_are_equal() {
    let document = page(
        r#"extern color accent

component Page {
    ZStack(alignment: .topLeading) {
        for i in range(9) {
            Surface("e").frame(width: 34, height: 32).margin(leading: 9 + i * 37).id("c\(i)")
        }
        Rectangle().fill(.accent).frame(height: 1).fillWidth().margin(top: 42).id("line")
    }.fillWidth().fillHeight()
}"#,
    );
    for scale in SCALES {
        let view = view(&document, 345.0, scale);
        for i in 0..9 {
            let cell = named(&view, &format!("c{i}"));
            let at = format!("cell {i} at {scale}: {cell:?}");
            assert_eq!(cell.width * scale, rule(34.0, scale), "{at}");
            assert_eq!(cell.height * scale, rule(32.0, scale), "{at}");
            assert_eq!((cell.x * scale).round(), rule(9.0 + 37.0 * i as f64, scale), "{at}");
        }
        let line = named(&view, "line");
        assert_eq!(line.height * scale, rule(1.0, scale), "the line at {scale}: {line:?}");
        assert_eq!((line.y * scale).round(), rule(42.0, scale), "the line at {scale}: {line:?}");
    }
}

#[test]
fn equal_lengths_are_equal_in_every_layout() {
    let document = page(
        r#"extern color accent
extern image i

component Page {
    VStack {
        HStack(spacing: 3) {
            for i in range(9) { Surface("e").frame(width: 34, height: 32).id("s\(i)") }
        }
        HStack(spacing: 3) {
            for i in range(9) { Surface("e").frame(width: 34, height: 32).margin(leading: 1).id("m\(i)") }
        }
        VStack(spacing: 10) {
            for i in range(6) { Rectangle().fill(.accent).frame(height: 1).fillWidth().id("l\(i)") }
        }
        VStack {
            for i in range(6) { Rectangle().fill(.accent).frame(height: 1).fillWidth().margin(top: 10).id("n\(i)") }
        }
        Rectangle().fill(.accent).frame(width: 21, height: 21).id("rect")
        Image(.i).frame(width: 21, height: 21).id("image")
        Surface("e").frame(width: 21, height: 21).id("media")
    }.fillWidth().fillHeight()
}"#,
    );
    for scale in SCALES {
        let view = view(&document, 400.0, scale);
        let px = |v: f64| (v * scale * 1e6).round() / 1e6;
        for (cells, step) in [("s", rule(3.0, scale)), ("m", rule(3.0, scale) + rule(1.0, scale))] {
            let frames: Vec<Rect> = (0..9).map(|i| named(&view, &format!("{cells}{i}"))).collect();
            for (i, f) in frames.iter().enumerate() {
                assert_eq!(px(f.width), rule(34.0, scale), "{cells}{i} at {scale}: {f:?}");
                assert_eq!(px(f.height), rule(32.0, scale), "{cells}{i} at {scale}: {f:?}");
            }
            for (i, pair) in frames.windows(2).enumerate() {
                assert_eq!(px(pair[1].x - pair[0].x), rule(34.0, scale) + step, "{cells}{i} at {scale}");
            }
        }
        for line in (0..6).flat_map(|i| [format!("l{i}"), format!("n{i}")]) {
            assert_eq!(px(named(&view, &line).height), rule(1.0, scale), "{line} at {scale}");
        }
        for square in ["rect", "image", "media"] {
            let f = named(&view, square);
            assert_eq!((px(f.width), px(f.height)), (rule(21.0, scale), rule(21.0, scale)), "{square} at {scale}");
        }
    }
    let at = |scale: f64| view(&document, 400.0, scale);
    assert_eq!(named(&at(1.5), "l0").height * 1.5, 1.0, "half a pixel rounds down");
    assert_eq!(named(&at(1.25), "s0").width * 1.25, 42.0);
    assert_eq!(named(&at(1.25), "rect").width * 1.25, 26.0);
}
