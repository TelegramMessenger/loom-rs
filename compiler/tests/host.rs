use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_page::drawing::{Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::view::{Logic, View};
use loom_page::{PropKey, Value};

#[derive(Default)]
struct Asked {
    calls: Vec<String>,
    strings: Vec<String>,
    counts: Vec<bool>,
    formats: Vec<String>,
    language: u32,
}

struct App(Rc<RefCell<Asked>>);

impl Host for App {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, args: &[Value]) -> Value {
        let mut asked = self.0.borrow_mut();
        let n = args.first().and_then(Value::as_int).unwrap_or(0);
        asked.calls.push(n.to_string());
        Value::Int(n * 10)
    }

    fn string(&mut self, key: &str, args: &[Value]) -> Option<Rc<str>> {
        let mut asked = self.0.borrow_mut();
        let shown: Vec<String> = args.iter().map(Value::text).collect();
        asked.counts.push(matches!(args, [Value::Int(_)]));
        asked.strings.push(format!("{key} {}", shown.join(" ")));
        (key != "missing %@").then(|| format!("{} {key} {}", asked.language, shown.join(" ")).into())
    }

    fn format(&mut self, format: Format, args: &[Value]) -> Option<Value> {
        let shown: Vec<String> = args.iter().map(|a| format!("{a:?}")).collect();
        let line = format!("{format:?} {}", shown.join(" "));
        self.0.borrow_mut().formats.push(line.clone());
        Some(if format == Format::UtcOffset { Value::Int(3600) } else { Value::string(&line) })
    }

    fn locale(&mut self) {
        self.0.borrow_mut().language += 1;
    }

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, _: &Text, _: f64) -> TextSize {
        TextSize::default()
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }
}

fn view(body: &str) -> (View, Rc<RefCell<Asked>>) {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let source = format!("title \"Host\"\nimport api\n{body}\n");
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    let asked = Rc::new(RefCell::new(Asked::default()));
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(App(asked.clone())));
    view.update(1.0);
    (view, asked)
}

fn texts(view: &View) -> Vec<String> {
    let items = view.items();
    items
        .children(items.root())
        .iter()
        .map(|&i| view.items().value_of(view.document(), i, PropKey::Text).map(|v| v.text()).unwrap_or_default())
        .collect()
}

const LOOK: &str =
    r#"{"name": "look", "functions": [], "modifiers": [{"name": "sheen", "parameters": ["color"], "optional": 1}]}"#;

fn with_look(source: &str) -> Result<loom_page::Document, String> {
    let mut libraries = Libraries::standard();
    libraries.declare(Library::from_json(LOOK).unwrap());
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(source, &options).map(|c| c.document).map_err(|e| e.to_string())
}

#[test]
fn the_app_s_own_modifiers_are_checked() {
    let rect = |m: &str| format!("import look\nRect().frame(width: 10, height: 10){m}\n");
    for fine in [".sheen()", ".sheen(.windowBgOver)", ".sheen(color: \"windowBgOver\")"] {
        assert!(with_look(&rect(fine)).is_ok(), "{fine}: {:?}", with_look(&rect(fine)).err());
    }
    for (wrong, what) in [
        (".sheen(\"a\", \"b\")", "sheen(color?)"),
        (".sheen(size: 1)", "sheen(color?)"),
        (".sheen { }", "values, not actions"),
    ] {
        let e = with_look(&rect(wrong)).unwrap_err();
        assert!(e.contains(what), "{wrong}: {e}");
    }
    let e = with_look("Rect().sheen()\n").unwrap_err();
    assert!(e.contains("unknown modifier .sheen"), "{e}");
}

#[test]
fn the_app_s_own_modifiers_reach_the_look() {
    let document =
        with_look("import look\nRect().frame(width: 10, height: 10).sheen(.windowBgOver).sheen()\n").unwrap();
    let asked = Rc::new(RefCell::new(Asked::default()));
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(App(asked)));
    view.set_theme(loom_page::look::Theme::default());
    view.resize(100.0, 100.0, 1.0);
    view.update(1.0);
    let drawing = view.drawing().unwrap();
    let apps: Vec<_> = drawing.entries().iter().filter_map(|e| drawing.look(e).app.as_deref().cloned()).collect();
    let list = |names: &[&str]| Value::List(Rc::new(names.iter().map(|n| Value::string(n)).collect()));
    assert_eq!(apps, [vec![list(&["sheen", "windowBgOver"]), list(&["sheen"])]]);
}

#[test]
fn the_view_calls_the_app() {
    let (mut view, asked) = view("state n = 1\non bump() { n += 1 }\nVStack {\n    Text(\"\\(api.lookup(n))\")\n}");
    assert_eq!(texts(&view), ["10"]);
    view.send("bump", &[]);
    view.update(1.0);
    assert_eq!(texts(&view), ["20"]);
    assert_eq!(asked.borrow().calls, ["1", "2"]);
}

#[test]
fn lists_and_records_compare_their_numbers_as_numbers() {
    let (page, _) = view(
        "state n = 2.0\nVStack {\n    Text(\"\\([2] == [n]) \\([\"x\": [1]] == [\"x\": [n - 1]]) \\([1] != [n]) \\(contains([[2]], [n])) \\([\"x\": 2] == [\"y\": n])\")\n}",
    );
    assert_eq!(texts(&page), ["true true true true false"]);
    let (page, _) = view(
        "state n = 2.0\nVStack { Text(\"\\(unique([[2], [n], [n + 0.5], [\"x\": [2]], [\"x\": [n]], 2, n]).count)\") }",
    );
    assert_eq!(texts(&page), ["4"]);
}

#[test]
fn strings_are_asked_once_until_the_language_changes() {
    let (mut view, asked) = view(
        "state n = 1\nstate other = 0\non bump() { other += 1 }\nVStack {\n    \
         Text(l10n(\"hi %@\", n))\n    Text(l10n(\"missing %@\", n))\n    Text(\"\\(other) \\(l10n(\"hi %@\", n))\")\n    \
         Text(l10nPlural(\"apples\", n))\n}",
    );
    assert_eq!(texts(&view), ["0 hi %@ 1", "missing 1", "0 0 hi %@ 1", "0 apples_other 1"]);
    view.send("bump", &[]);
    view.update(1.0);
    assert_eq!(asked.borrow().strings, ["hi %@ 1", "missing %@ 1", "hi %@ 1", "apples_other 1", "hi %@ 1"]);
    asked.borrow_mut().strings.clear();
    assert!(!view.needs_update());
    view.locale();
    assert!(view.needs_update());
    view.update(1.0);
    assert_eq!(texts(&view), ["1 hi %@ 1", "missing 1", "1 1 hi %@ 1", "1 apples_other 1"]);
    assert_eq!(asked.borrow().strings.len(), 4, "every text that asks is asked again");
}

#[test]
fn formats_reach_the_app_checked() {
    let (view, asked) = view(
        "import time\nimport format\nVStack {\n    Text(format.number(1234.5, 1))\n    Text(format.number(7, 20))\n    \
         Text(format.number(7))\n    Text(format.percent(0.25))\n    Text(format.currency(199, \"usd\"))\n    \
         Text(format.currency(1.5, \"USD\"))\n    Text(format.currency(5, \"EURO\"))\n    Text(format.date(0))\n    \
         Text(format.date(0, \"relative\"))\n    Text(format.date(0, \"bogus\"))\n    Text(format.date(1000000000000))\n    \
         Text(format.relativeDate(10, 0))\n    Text(format.fileSize(-1))\n    Text(format.fileSize(1536))\n    \
         Text(format.duration(90))\n    Text(format.duration(3725.9, \"clock\"))\n    Text(format.duration(65, \"clock\"))\n    \
         Text(format.duration(-1, \"clock\"))\n    Text(\"\\(time.tzOffset())\")\n    Text(format.currency(5, \"US$\"))\n    \
         Text(format.currency(5, \"X\"))\n}",
    );
    assert_eq!(
        asked.borrow().formats,
        [
            "Number Double(1234.5) Int(1)",
            "Number Int(7) Null",
            "Percent Double(0.25) Null",
            "Currency Int(199) String(\"USD\")",
            "Currency Int(5) String(\"EURO\")",
            "Date Double(0.0) Int(1)",
            "Date Double(0.0) Int(5)",
            "RelativeDate Double(10.0) Double(0.0)",
            "FileSize Int(1536)",
            "Duration Double(90.0) Int(0)",
            "Duration Double(3725.9) Int(1)",
            "Duration Double(65.0) Int(1)",
            "UtcOffset Null",
            "UtcOffset Null",
        ]
    );
    let shown = texts(&view);
    assert_eq!(shown[1], "", "at most 12 digits");
    assert_eq!(shown[5], "", "a fraction of a cent");
    assert_eq!(shown[6], "Currency Int(5) String(\"EURO\")", "a currency code is 2 to 8 letters or digits");
    assert_eq!(shown[9], "", "an unknown date style");
    assert_eq!(shown[10], "", "past the year 9999");
    assert_eq!(shown[12], "", "a negative size");
    assert_eq!(shown[15..18], ["Duration Double(3725.9) Int(1)", "Duration Double(65.0) Int(1)", ""]);
    assert_eq!(shown[18], "3600");
    assert_eq!(shown[19..], ["", ""]);
}

#[test]
fn text_reads_digits_in_every_script() {
    let (view, _) = view(
        "import text\nVStack {\n    Text(text.digits(\"\u{661}\u{662}\u{663}45\"))\n    \
         Text(\"\\(text.number(\"\u{FF17}\u{FF10}\"))\")\n    Text(\"\\(text.number(\"9223372036854775807\"))\")\n    \
         Text(\"\\(text.number(\"9223372036854775808\"))\")\n    Text(text.withoutEmoji(\"a \u{1FAE9}\"))\n}",
    );
    assert_eq!(texts(&view), ["12345", "70", "9223372036854775807", "", "a "]);
}

#[test]
fn the_old_formatters_name_their_replacements() {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let refused = |body: &str| match compile(&format!("title \"Old\"\nimport format\n{body}\n"), &options) {
        Ok(_) => panic!("{body} compiled"),
        Err(e) => e.to_string(),
    };
    assert!(refused("Text(formatDate(0))").contains("format.date(seconds, style)"));
    assert!(refused("Text(formatCurrency(5, \"USD\"))").contains("smallest unit"));
    assert!(refused("Text(format.bytes(1))").contains("format.fileSize(bytes)"));
    assert!(refused("Text(format.dateTime(0))").contains("\"relative\""));
}

#[test]
fn date_parts_use_the_app_s_offset() {
    let (view, _) = view(
        "import time\nVStack {\n    Text(\"\\(time.dateParts(1750000000))\")\n    \
         Text(\"\\(time.dateParts(1750000000, true))\")\n    Text(\"\\(time.dateParts(-0.5, true))\")\n    \
         Text(\"\\(time.dateParts(951782400, true))\")\n    Text(\"\\(time.dateParts(-62135596800, true))\")\n}",
    );
    assert_eq!(
        texts(&view),
        [
            "{day: 15, hour: 16, minute: 6, month: 6, second: 40, tzOffset: 3600, weekday: 1, year: 2025}",
            "{day: 15, hour: 15, minute: 6, month: 6, second: 40, tzOffset: 0, weekday: 1, year: 2025}",
            "{day: 31, hour: 23, minute: 59, month: 12, second: 59, tzOffset: 0, weekday: 4, year: 1969}",
            "{day: 29, hour: 0, minute: 0, month: 2, second: 0, tzOffset: 0, weekday: 3, year: 2000}",
            "{day: 1, hour: 0, minute: 0, month: 1, second: 0, tzOffset: 0, weekday: 2, year: 1}",
        ]
    );
}

#[test]
fn a_string_is_asked_again_when_its_number_becomes_a_whole_one() {
    let (mut view, asked) = view("state n = 0\nText(l10n(\"members %@\", n))");
    let slot = view.slot("n").unwrap();
    for value in [Value::Double(3.0), Value::Int(3)] {
        asked.borrow_mut().strings.clear();
        view.set(slot, value.clone());
        view.update(1.0);
        assert_eq!(asked.borrow().strings, ["members %@ 3"], "{value:?}");
        assert_eq!(asked.borrow().counts.last(), Some(&(value == Value::Int(3))), "{value:?}");
    }
}
