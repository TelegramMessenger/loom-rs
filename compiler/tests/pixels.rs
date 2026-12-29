use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile, next};
use loom_page::drawing::{Content, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::{Rect, TextSize};
use loom_page::look::Theme;
use loom_page::view::{Logic, View};
use loom_page::{Document, PropKey, Value, file};

const API: &str = r#"{"name": "api", "functions": [{"name": "api.lookup", "parameters": ["n"], "kind": "pure"}]}"#;

struct Measurer {
    calls: Rc<Cell<u32>>,
}

impl Host for Measurer {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, args: &[Value]) -> Value {
        self.calls.set(self.calls.get() + 1);
        Value::Int(args.first().and_then(Value::as_int).unwrap_or(0) * 10)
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

    fn measure_text(&mut self, text: &Text, _: f64) -> TextSize {
        let length: usize = text.runs.iter().map(|r| r.text.chars().count()).sum();
        TextSize { width: length as f64 * 8.0, height: 19.0, baseline: 16.0, last_baseline: 16.0, lines: 1 }
    }

    fn measure(&mut self, look: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        matches!(look.content, Content::Image { .. }).then_some((20.0, 20.0))
    }

    fn text_at(&mut self, _: &Text, _: Rect, _: (f64, f64), _: (f64, f64)) -> Option<u32> {
        None
    }
}

fn libraries() -> Libraries {
    let mut libraries = Libraries::standard();
    libraries.declare(Library::from_json(API).unwrap());
    libraries
}

fn compiled(source: &str) -> Result<Document, String> {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).map(|c| c.document).map_err(|e| e.message)
}

fn old_compiled(source: &str, pixels: bool) -> Result<Document, String> {
    let libraries = libraries();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels };
    compile(source, &options).map(|c| c.document).map_err(|e| e.to_string())
}

struct Page {
    view: View,
    calls: Rc<Cell<u32>>,
    scale: f64,
}

impl Page {
    fn new(source: &str) -> Page {
        let document = compiled(source).unwrap_or_else(|e| panic!("{e}\n{source}"));
        let calls = Rc::new(Cell::new(0));
        let host = Box::new(Measurer { calls: calls.clone() });
        let view = View::with_host(Arc::new(Logic::prepare(&document)), document, host);
        Page { view, calls, scale: 1.0 }
    }

    fn open(source: &str, scale: f64) -> Page {
        let mut page = Page::new(source);
        let mut theme = Theme::default();
        theme.colors.insert("text".into(), 0xff00_0000);
        page.view.set_theme(theme);
        page.resize(scale);
        page
    }

    fn resize(&mut self, scale: f64) {
        self.scale = scale;
        self.view.resize(400.0, 600.0, scale);
        self.update();
    }

    fn update(&mut self) {
        for _ in 0..4 {
            self.view.update(1.0);
            if !self.view.needs_update() {
                break;
            }
        }
        while self.view.next_event().is_some() {}
    }

    fn set(&mut self, name: &str, value: Value) {
        let slot = self.view.slot(name).unwrap_or_else(|| panic!("no state {name}"));
        self.view.set(slot, value);
        self.update();
    }

    fn item(&self, name: &str) -> u32 {
        let drawing = self.view.drawing().unwrap();
        let entry = drawing.entries().iter().find(|e| &*drawing.look(e).name == name);
        entry.unwrap_or_else(|| panic!("no {name}")).item
    }

    fn pixels(&self, name: &str) -> (f64, f64) {
        let frame = self.view.layout().unwrap().frame(self.item(name));
        ((frame.width * self.scale).round(), (frame.height * self.scale).round())
    }

    fn text(&self, name: &str) -> String {
        let item = self.item(name);
        self.view.items().value_of(self.view.document(), item, PropKey::Text).map(|v| v.text()).unwrap_or_default()
    }
}

const SCALES: [f64; 7] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

#[test]
fn lengths_need_the_switch() {
    let e = old_compiled("Rect().frame(width: 12px, height: 1)", false).unwrap_err();
    assert!(e.contains("pixel switch"), "{e}");
    assert!(old_compiled("Rect().frame(width: 12px, height: 1)", true).is_ok());
}

#[test]
fn a_length_is_whole_pixels_and_sums_stay_whole() {
    let source = r#"component Page {
    VStack {
        Rectangle().frame(width: 10, height: 3px + 3px).id("sum")
        Rectangle().frame(width: 10, height: 6px).id("six")
        Rectangle().frame(width: 10, height: 3 + 3).id("points")
    }
}"#;
    let page = Page::open(source, 1.5);
    assert_eq!(page.pixels("sum").1, 8.0, "3px + 3px at 150% is 4 + 4 pixels");
    assert_eq!(page.pixels("six").1, 9.0);
    assert_eq!(page.pixels("points").1, 9.0, "without px a page adds points");
    for scale in SCALES {
        let page = Page::open(source, scale);
        let one = (3.0 * scale - 0.01).round().max(1.0);
        assert_eq!(page.pixels("sum").1, 2.0 * one, "at {scale}");
    }
}

#[test]
fn rounding_follows_the_scale_when_it_changes() {
    let source = r#"component Page(width: px = 0) {
    VStack {
        Rectangle().frame(width: floor((width - 12px) / 7), height: 1).id("cell")
    }
}"#;
    let mut page = Page::open(source, 1.0);
    page.set("width", Value::Double(312.0));
    assert_eq!(page.pixels("cell").0, 42.0);
    page.set("width", Value::Double(390.0 / 1.25));
    page.resize(1.25);
    assert_eq!(page.pixels("cell").0, 53.0, "(390 - 15) / 7 pixels at 125%");
}

#[test]
fn lengths_divide_and_compare_in_whole_pixels() {
    let source = r#"component Page {
    VStack {
        Text("\(floor(93.3333px / 13.3333px))").id("cells")
        Text("\(2.4px + 4px == 6.4px) \(2.4px + 4px < 6.4px) \(2.4px + 4px > 6.4px)").id("equal")
    }
}"#;
    let page = Page::open(source, 1.5);
    assert_eq!(page.text("cells"), "7", "140 pixels hold 7 cells of 20 at 150%");
    let page = Page::open(source, 1.25);
    assert_eq!(page.text("equal"), "true false false", "3 + 5 pixels are 8 at 125%");
}

#[test]
fn whole_cells_fit_a_width_that_holds_them_exactly() {
    let source = r#"component Page(width: px = 0, cell: px = 0) {
    Text("\(floor(width / cell)) \(width >= cell * 1)").id("count")
}"#;
    let mut page = Page::open(source, 1.0);
    let mut checked = 0;
    for scale in [1.25, 1.5, 1.75, 2.5, 3.0] {
        page.resize(scale);
        for size in (1..200).step_by(3) {
            for cells in (1..60).step_by(4) {
                let width = f64::from(cells * size);
                page.set("width", Value::Double(width / scale));
                page.set("cell", Value::Double(f64::from(size) / scale));
                assert_eq!(page.text("count"), format!("{cells} true"), "{cells} cells of {size} at {scale}");
                checked += 1;
            }
        }
    }
    assert!(checked > 1000);
}

#[test]
fn a_view_that_changes_scale_matches_one_opened_at_it() {
    let source = r#"component Page(width: px = 0) {
    func inner() -> px = width - 12px
    func columns() -> int = max(1, floor(inner() / 37px))
    func cell() -> px = floor(inner() / columns())

    VStack {
        for i in range(0, 3) {
            Rectangle().frame(width: cell(), height: cell() - 2px).id("cell\(i)")
        }
        Rectangle().frame(width: 8px + floor((inner() - columns() * cell()) / 2), height: 3px + 3px).id("left")
    }
}"#;
    for from in SCALES {
        for to in SCALES {
            let mut moved = Page::open(source, from);
            moved.set("width", Value::Double(345.0));
            moved.resize(to);
            let mut fresh = Page::open(source, to);
            fresh.set("width", Value::Double(345.0));
            for name in ["cell0", "cell2", "left"] {
                assert_eq!(moved.pixels(name), fresh.pixels(name), "{name} from {from} to {to}");
            }
        }
    }
}

#[test]
fn names_for_lengths_are_read_where_they_are_used() {
    let source = r#"let gap = 12px
let double = gap + gap

component Page {
    VStack {
        Rectangle().frame(width: 10, height: double).id("double")
        Rectangle().frame(width: 10, height: gap * 3).id("triple")
    }
}"#;
    let page = Page::open(source, 1.5);
    assert_eq!(page.pixels("double").1, 36.0);
    assert_eq!(page.pixels("triple").1, 54.0);
}

#[test]
fn a_page_with_lengths_runs_once_when_it_opens() {
    let source = r#"extern func lookup(n: int) -> int

component Page {
    VStack { Text("\(lookup(1)) \(12px > 3px)").frame(width: 12px).id("label") }
}"#;
    let page = Page::open(source, 1.5);
    assert_eq!(page.calls.get(), 1, "built when the scale is known, not before");
    assert_eq!((page.text("label").as_str(), page.pixels("label").0), ("10 true", 18.0));
    let page = Page::new(source);
    assert_eq!(page.calls.get(), 0, "nothing runs before the scale");
}

#[test]
fn units_are_checked() {
    let page = |width: &str| {
        format!(
            "type Cell {{ w: int }}

component Page(data: Cell = Cell(w: 1), w: px = -1px) {{
    state wide = 12px
    func f(x: px, n: int) -> px = n == 0 ? x + 1px : f(x, n - 1)

    Rectangle().frame(width: {width}, height: 1)
}}"
        )
    };
    let part = |w: &str| {
        format!(
            "`width` takes a length or a percentage, not a part of a pixel. Write `round({w})`, `floor({w})` or `ceil({w})`"
        )
    };
    for width in ["12px / 2", "12px * 0.5"] {
        assert_eq!(compiled(&page(width)).unwrap_err(), part(width));
    }
    for (width, message) in [
        ("12px + 3", "`+` can't take a px and an int. A length in `px` adds up with other lengths in `px` only"),
        ("12px < 3 ? 1 : 0", "`<` can't compare a px with an int. It takes two numbers, two texts or two dates"),
        ("3 / 12px", "`/` can't take an int and a px. A length in `px` adds up with other lengths in `px` only"),
        ("12px * 12px", "`*` can't take a px and a px. It takes two numbers"),
        ("12px % 5px", "`%` can't take a px and a px. It takes two numbers"),
        ("data.w + 12px", "`+` can't take an int and a px. A length in `px` adds up with other lengths in `px` only"),
    ] {
        assert_eq!(compiled(&page(width)).unwrap_err(), message, "{width}");
    }
    for width in [
        "floor(12px / 2)",
        "12px * 3 - 1px",
        "-12px + 24px",
        "max(w, 10px)",
        "clamp(w, 1px, 20px)",
        "w < 0px ? 1px : w",
        "f(2px, 2)",
        "round(12px * 0.5)",
        "ceil(7px / 2)",
        "floor(w * (1 - 0.3))",
        "wide",
    ] {
        if let Err(e) = compiled(&page(width)) {
            panic!("{width}: {e}");
        }
    }
}

#[test]
fn units_are_checked_on_an_old_page() {
    let fails = [
        ("Rect().frame(width: 12px + 3, height: 1)", "adds only to a length"),
        ("Rect().frame(width: 12px, height: 1).opacity(12px < 3 ? 1 : 0)", "compares only with a length"),
        ("Rect().frame(width: 3 / 12px, height: 1)", "doesn't divide by a length"),
        ("Rect().frame(width: 12px * 12px, height: 1)", "multiplies only by a number"),
        ("Rect().frame(width: 12px / 2, height: 1)", "round it with floor, round or ceil"),
        ("Rect().frame(width: 12px * 0.5, height: 1)", "round it with floor, round or ceil"),
        ("Rect().frame(width: 12px % 5px, height: 1)", "doesn't take lengths"),
        ("state w = 12px\nRect().frame(width: w, height: 1)", "starts from a length"),
        ("state data = [\"w\": 1]\nRect().frame(width: data.w + 12px, height: 1)", "declare it"),
        ("func f(x, n) = n == 0 ? x + 1px : f(x, n - 1)\nRect().frame(width: f(2px, 2), height: 1)", "declare it"),
    ];
    for (source, message) in fails {
        let e = old_compiled(source, true).unwrap_err();
        assert!(e.contains(message), "{source}: {e}");
    }
    let fine = [
        "Rect().frame(width: floor(12px / 2), height: 1)",
        "Rect().frame(width: 12px * 3 - 1px, height: -12px + 24px)",
        "state w: px = 0\nRect().frame(width: max(w, 10px), height: clamp(w, 1px, 20px))",
        "state w: px = -1\nRect().frame(width: w < 0px ? 1px : w, height: 1)",
        "func f(x: px, n) = n == 0 ? x + 1px : f(x, n - 1)\nRect().frame(width: f(2px, 2), height: 1)",
        "Rect().frame(width: round(12px * 0.5), height: ceil(7px / 2))",
        "let share = 0.3\nstate w: px = 0\nRect().frame(width: floor(w * (1 - share)), height: 1)",
    ];
    for source in fine {
        if let Err(e) = old_compiled(source, true) {
            panic!("{source}: {e}");
        }
    }
}

fn corpus() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests");
    let mut out = Vec::new();
    let compiled = ["benchmarks", "pages", "edge", "swift"].map(|folder| format!("interpreter/compiled/{folder}"));
    for folder in [String::from("compiler/pages/swift")].into_iter().chain(compiled) {
        for entry in fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "loom") {
                let source = fs::read_to_string(&path).unwrap();
                out.push((path, source));
            }
        }
    }
    out
}

#[test]
fn pages_without_lengths_compile_to_the_same_bytes() {
    let mut libraries = libraries();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/compiler/libraries");
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            libraries.declare(Library::from_json(&fs::read_to_string(&path).unwrap()).unwrap());
        }
    }
    let mut compared = 0;
    for (path, source) in corpus() {
        let build = |pixels| {
            let options =
                Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels };
            compile(&source, &options).map(|c| file::write(&c.document)).map_err(|e| e.to_string())
        };
        let Ok(off) = build(false) else { continue };
        let on = build(true).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(off == on, "{} compiles to other bytes with pixel lengths on", path.display());
        compared += 1;
    }
    assert!(compared >= 25, "{compared}");
}

fn grid(pixels: bool) -> String {
    let unit = if pixels { "px" } else { "" };
    let declared = if pixels { "px = 345px" } else { "number = 345" };
    format!(
        r#"component Page(width: {declared}) {{
    func inner() = width - 12{unit}
    func columns() = max(1, floor(inner() / 37{unit}))
    func cell() = floor(inner() / columns())

    VStack {{
        for i in range(0, 180) {{
            Rectangle().frame(width: cell() - 2{unit}, height: cell() - 2{unit})
                .margin(leading: 8{unit} + cell() * (i % columns()))
        }}
    }}
}}"#
    )
}

#[test]
#[ignore]
fn a_grid_with_lengths_costs_what_one_in_points_costs() {
    let time = |pixels: bool| {
        let source = grid(pixels);
        let document = compiled(&source).unwrap_or_else(|e| panic!("{e}\n{source}"));
        let host = Box::new(Measurer { calls: Rc::new(Cell::new(0)) });
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, host);
        let mut theme = Theme::default();
        theme.colors.insert("text".into(), 0xff00_0000);
        view.set_theme(theme);
        view.resize(400.0, 600.0, 1.25);
        view.update(1.0);
        let slot = view.slot("width").unwrap();
        let runs = 3000;
        let mut best = f64::INFINITY;
        for _ in 0..5 {
            let start = std::time::Instant::now();
            for k in 0..runs {
                view.set(slot, Value::Double(if k % 2 == 0 { 300.0 } else { 345.0 }));
                view.update(1.0);
            }
            best = best.min(start.elapsed().as_secs_f64() / f64::from(runs) * 1e6);
        }
        best
    };
    let points = time(false);
    let lengths = time(true);
    println!("180 cells after a width change: {points:.1} us in points, {lengths:.1} us with px lengths");
    assert!(lengths < points * 1.5, "{lengths} against {points}");
}

fn time_page(source: &str) -> f64 {
    let document = compiled(source).unwrap_or_else(|e| panic!("{e}\n{source}"));
    let host = Box::new(Measurer { calls: Rc::new(Cell::new(0)) });
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, host);
    let mut theme = Theme::default();
    theme.colors.insert("text".into(), 0xff00_0000);
    view.set_theme(theme);
    view.resize(400.0, 600.0, 1.25);
    view.update(1.0);
    let slot = view.slot("width").unwrap();
    let runs = 3000;
    let mut best = f64::INFINITY;
    for _ in 0..5 {
        let start = std::time::Instant::now();
        for k in 0..runs {
            view.set(slot, Value::Double(if k % 2 == 0 { 300.0 } else { 345.0 }));
            view.update(1.0);
        }
        best = best.min(start.elapsed().as_secs_f64() / f64::from(runs) * 1e6);
    }
    best
}

#[test]
#[ignore]
fn where_a_grid_with_lengths_spends() {
    let body = |columns: &str, cell: &str| {
        format!(
            r#"component Page(width: px = 345px) {{
    func inner() = width - 12px
    func columns() = {columns}
    func cell() = {cell}

    VStack {{
        for i in range(0, 180) {{
            Rectangle().frame(width: cell() - 2px, height: cell() - 2px)
                .margin(leading: 8px + cell() * (i % columns()))
        }}
    }}
}}"#
        )
    };
    let variants = [
        ("full", body("max(1, floor(inner() / 37px))", "floor(inner() / columns())")),
        ("no px divide", body("9", "floor(inner() / columns())")),
        ("no px floor", body("max(1, floor(inner() / 37px))", "37px")),
        ("neither", body("9", "37px")),
    ];
    for (name, source) in variants {
        let points = source.replace(": px", ": number").replace("px", "");
        println!("{name}: {:.1} us with px, {:.1} us in points", time_page(&source), time_page(&points));
    }
}
