use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile, next};
use loom_page::drawing::{Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::view::{Logic, View};
use loom_page::{Document, PropKey, Value};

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

fn compiled(source: &str) -> Result<Document, String> {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).map(|c| c.document).map_err(|e| e.message)
}

fn view(source: &str, given: &[(&str, Value)]) -> (View, Rc<RefCell<Asked>>) {
    shown(compiled(source).unwrap_or_else(|e| panic!("{e}\n{source}")), given)
}

fn old_view(body: &str) -> (View, Rc<RefCell<Asked>>) {
    let mut libraries = Libraries::standard();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/runtime/libraries/api.json");
    libraries.declare(Library::from_json(&fs::read_to_string(manifest).unwrap()).unwrap());
    let source = format!("title \"Host\"\nimport api\n{body}\n");
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    shown(compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document, &[])
}

fn shown(document: Document, given: &[(&str, Value)]) -> (View, Rc<RefCell<Asked>>) {
    let asked = Rc::new(RefCell::new(Asked::default()));
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(App(asked.clone())));
    for (name, value) in given {
        let slot = view.slot(name).unwrap();
        view.give(slot, value.clone());
    }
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

fn with_look(source: &str) -> Result<Document, String> {
    let mut libraries = Libraries::standard();
    libraries.declare(Library::from_json(LOOK).unwrap());
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(source, &options).map(|c| c.document).map_err(|e| e.to_string())
}

#[test]
fn the_app_s_own_modifiers_are_checked() {
    let rect = |m: &str| format!("{SHEEN}\ncomponent Page {{ Rectangle().frame(width: 10, height: 10){m} }}");
    for fine in ["", ".sheen()", ".sheen(.windowBgOver)", ".sheen(color: .windowBgOver)"] {
        assert!(compiled(&rect(fine)).is_ok(), "{fine}: {:?}", compiled(&rect(fine)).err());
    }
    for (wrong, what) in [
        (".sheen(.windowBgOver, .windowBgOver)", "`.sheen` takes one value, and this is one more. Leave it out"),
        (".sheen(size: 1)", "`.sheen` has no `size:`. It has `color:`"),
        (".sheen { }", "`.sheen` takes no block. Write `.sheen(…)`"),
        (".sheen().sheen()", "`sheen` is set twice on this view. Leave one out"),
        (".gloss()", "There is no `.gloss`"),
    ] {
        assert_eq!(compiled(&rect(wrong)).unwrap_err(), what, "{wrong}");
    }
}

const SHEEN: &str = "extern color windowBgOver\nextern modifier sheen(color: color? = nil)";

#[test]
fn the_modifiers_of_a_library_are_checked() {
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
    let list = |values: &[Value]| Value::list(values.to_vec());
    let page = format!(
        "{SHEEN}\nextern modifier gloss()\n\n\
         component Page {{ Rectangle().frame(width: 10, height: 10).sheen(.windowBgOver).gloss() }}"
    );
    let color = list(&[Value::string("sheen"), Value::string("windowBgOver")]);
    assert_eq!(app_modifiers(compiled(&page).unwrap()), [vec![color.clone(), list(&[Value::string("gloss")])]]);
    let page = format!("{SHEEN}\n\ncomponent Page {{ Rectangle().frame(width: 10, height: 10).sheen() }}");
    let none = list(&[Value::string("sheen"), Value::Null]);
    assert_eq!(app_modifiers(compiled(&page).unwrap()), [vec![none]]);
    let old = with_look("import look\nRect().frame(width: 10, height: 10).sheen(.windowBgOver).sheen()\n").unwrap();
    assert_eq!(app_modifiers(old), [vec![color, list(&[Value::string("sheen")])]]);
}

fn app_modifiers(document: Document) -> Vec<Vec<Value>> {
    let (mut view, _) = shown(document, &[]);
    view.set_theme(loom_page::look::Theme::default());
    view.resize(100.0, 100.0, 1.0);
    view.update(1.0);
    let drawing = view.drawing().unwrap();
    drawing.entries().iter().filter_map(|e| drawing.look(e).app.as_deref().cloned()).collect()
}

#[test]
fn the_view_calls_the_app() {
    let (mut view, asked) = view(
        r#"extern func lookup(n: int) -> int

component Page {
    state n = 1
    public func bump() { n += 1 }

    VStack {
        Text("\(lookup(n))")
    }
}"#,
        &[],
    );
    assert_eq!(texts(&view), ["10"]);
    view.send("bump", &[]);
    view.update(1.0);
    assert_eq!(texts(&view), ["20"]);
    assert_eq!(asked.borrow().calls, ["1", "2"]);
}

#[test]
fn lists_and_records_compare_their_numbers_as_numbers() {
    let list = |n: Value| Value::list(vec![n]);
    let given = [("one", list(Value::Int(1))), ("two", list(Value::Int(2))), ("n", Value::Double(2.0))];
    let (page, _) = view(
        r#"type Box { x: [number] }

component Page(one: [number], two: [number], n: number) {
    VStack {
        Text("\(two == [n]) \(Box(x: one) == Box(x: [n - 1])) \(one != [n]) \([two].contains([n])) \(["x": two] == ["y": [n]])")
        Text("\([two, [n], [n + 0.5]].unique().count())")
        Text("\([Box(x: two), Box(x: [n])].unique().count())")
        Text("\([two[0], n].unique().count())")
    }
}"#,
        &given,
    );
    assert_eq!(texts(&page), ["true true true true false", "2", "1", "1"]);
}

#[test]
fn a_list_a_record_and_a_number_with_the_same_number_are_three_values() {
    let list = r#"[[2], [n], [n + 0.5], ["x": [2]], ["x": [n]], 2, n]"#;
    let (page, _) = old_view(&format!("state n = 2.0\nVStack {{ Text(\"\\(unique({list}).count)\") }}"));
    assert_eq!(texts(&page), ["4"]);
}

#[test]
fn strings_are_asked_once_until_the_language_changes() {
    let (mut view, asked) = view(
        r#"component Page(n: int = 1) {
    state other = 0
    public func bump() { other += 1 }

    VStack {
        Text(l10n("hi %@", n))
        Text(l10n("missing %@", n))
        Text("\(other) \(l10n("hi %@", n))")
        Text(l10n("apples", count: n))
    }
}"#,
        &[],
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
    let given = [
        ("seven", Value::Int(7)),
        ("start", Value::Int(0)),
        ("later", Value::Int(10)),
        ("never", Value::Int(1_000_000_000_000)),
        ("cents", Value::Double(1.5)),
        ("style", Value::string("bogus")),
    ];
    let (view, asked) = view(
        r#"component Page(seven: number, start: date, later: date, never: date, cents: int, style: DateStyle) {
    VStack {
        Text(format.number(1234.5, 1))
        Text(format.number(7, 20))
        Text(format.number(seven))
        Text(format.percent(0.25))
        Text(format.currency(199, "usd"))
        Text(format.currency(cents, "USD"))
        Text(format.currency(5, "EURO"))
        Text(format.date(start))
        Text(format.date(start, .relative))
        Text(format.date(start, style))
        Text(format.date(never))
        Text(format.relativeDate(later, start))
        Text(format.fileSize(-1))
        Text(format.fileSize(1536))
        Text(format.duration(90))
        Text(format.duration(3725.9, .clock))
        Text(format.duration(65, .clock))
        Text(format.duration(-1, .clock))
        Text("\(time.parts(start).offset)")
        Text(format.currency(5, "US$"))
        Text(format.currency(5, "X"))
    }
}"#,
        &given,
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
            "UtcOffset Double(0.0)",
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
fn the_offset_without_a_date_asks_the_app_for_the_one_of_now() {
    let (view, asked) = old_view("import time\nVStack { Text(\"\\(time.tzOffset())\") }");
    assert_eq!(asked.borrow().formats, ["UtcOffset Null"]);
    assert_eq!(texts(&view), ["3600"]);
}

#[test]
fn text_reads_digits_in_every_script() {
    let (page, _) = view(
        "component Page {
    func shown(n: int?) -> string = n == nil ? \"\" : \"\\(n ?? 0)\"

    VStack {
        Text(text.digits(\"\u{661}\u{662}\u{663}45\"))
        Text(shown(text.number(\"\u{FF17}\u{FF10}\")))
        Text(shown(text.number(\"9223372036854775807\")))
        Text(shown(text.number(\"9223372036854775808\")))
    }
}",
        &[],
    );
    assert_eq!(texts(&page), ["12345", "70", "9223372036854775807", ""]);
    let (page, _) = old_view("import text\nVStack { Text(text.withoutEmoji(\"a \u{1FAE9}\")) }");
    assert_eq!(texts(&page), ["a "]);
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
    let days = [
        ("summer", Value::Int(1_750_000_000)),
        ("before", Value::Double(-0.5)),
        ("leap", Value::Int(951_782_400)),
        ("first", Value::Int(-62_135_596_800)),
    ];
    let (view, _) = view(
        r#"component Page(summer: date, before: date, leap: date, first: date) {
    func shown(p: DateParts) -> string {
        let time = "hour: \(p.hour), minute: \(p.minute), month: \(p.month), second: \(p.second)"
        return "{day: \(p.day), \(time), tzOffset: \(p.offset), weekday: \(p.weekday), year: \(p.year)}"
    }

    VStack {
        Text(shown(time.parts(summer)))
        Text(shown(time.parts(summer, utc: true)))
        Text(shown(time.parts(before, utc: true)))
        Text(shown(time.parts(leap, utc: true)))
        Text(shown(time.parts(first, utc: true)))
    }
}"#,
        &days,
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
    let (mut view, asked) = old_view("state n = 0\nText(l10n(\"members %@\", n))");
    let slot = view.slot("n").unwrap();
    for value in [Value::Double(3.0), Value::Int(3)] {
        asked.borrow_mut().strings.clear();
        view.set(slot, value.clone());
        view.update(1.0);
        assert_eq!(asked.borrow().strings, ["members %@ 3"], "{value:?}");
        assert_eq!(asked.borrow().counts.last(), Some(&(value == Value::Int(3))), "{value:?}");
    }
}

#[test]
fn a_string_gets_a_whole_number_as_one_however_it_came() {
    let source = r#"component Page(n: number = 0) {
    VStack { Text(l10n("members %@", n)) }
}"#;
    for (value, shown, is_whole) in
        [(Value::Double(3.0), "3", true), (Value::Int(3), "3", true), (Value::Double(3.5), "3.5", false)]
    {
        let (view, asked) = view(source, &[("n", value.clone())]);
        assert_eq!(asked.borrow().strings.last(), Some(&format!("members %@ {shown}")), "{value:?}");
        assert_eq!(asked.borrow().counts.last(), Some(&is_whole), "{value:?}");
        assert_eq!(texts(&view), [format!("0 members %@ {shown}")]);
    }
    let (mut view, asked) = view(source, &[("n", Value::Double(3.0))]);
    view.set(view.slot("n").unwrap(), Value::Int(3));
    view.update(1.0);
    assert_eq!(texts(&view), ["0 members %@ 3"]);
    assert_eq!(asked.borrow().counts.last(), Some(&true));
}
