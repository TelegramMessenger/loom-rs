use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::{fs, mem};

use loom_compiler::dump::value;
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_page::drawing::{Content, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::keys::Key;
use loom_page::layout::TextSize;
use loom_page::look::Theme;
use loom_page::pointer::{ALT, COMMAND, CONTROL, SHIFT};
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, LongList, Value, json};

const PLAYED: [&str; 2] = ["keys", "shortcuts"];
const DIFFERENCES: [(&str, &str, &[&str], &[&str]); 3] = [
    ("keys", "key tab", &[], &["unused key"]),
    ("keys", "key ctrl+k", &["unused key"], &[r#"state log += "k" ["ctrl"]"#]),
    ("shortcuts", "key tab", &[r#"state log += "tab" []"#], &["unused key"]),
];

struct Rows;

impl Host for Rows {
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

    fn read_rows(&mut self, _: u64, first: u64, count: u64) -> Vec<Value> {
        (first..first + count).map(|r| Value::Int(r as i64)).collect()
    }

    fn measure_text(&mut self, text: &Text, _: f64) -> TextSize {
        let length: usize = text.runs.iter().map(|r| r.text.chars().count()).sum();
        TextSize { width: length as f64 * 8.0, height: 19.2, baseline: 16.0, last_baseline: 16.0, lines: 1 }
    }

    fn measure(&mut self, look: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        matches!(look.content, Content::Field(_)).then_some((100.0, 22.0))
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

struct Page {
    view: View,
    now: f64,
    log: Vec<String>,
}

impl Page {
    fn open(source: &str, size: (f64, f64)) -> Page {
        let mut libraries = Libraries::standard();
        let ui = fs::read_to_string(root().join("tests/compiler/libraries/ui.json")).unwrap();
        libraries.declare(Library::from_json(&ui).unwrap());
        let options = Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false };
        let document: Document = compile(source, &options).unwrap_or_else(|e| panic!("{e:?}")).document;
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(Rows));
        view.set_theme(Theme::default());
        view.resize(size.0, size.1, 1.0);
        let mut page = Page { view, now: 10.0, log: Vec::new() };
        page.update();
        page
    }

    fn update(&mut self) {
        for _ in 0..8 {
            self.events();
            self.view.update(self.now);
            self.events();
            if !self.view.needs_update() {
                return;
            }
        }
        panic!("the page never rests");
    }

    fn events(&mut self) {
        while let Some(event) = self.view.next_event() {
            match event {
                Event::Call { function, args } => {
                    let name = self.view.document().functions[function as usize].clone();
                    self.log.push(format!("call {name} {}", value(&Value::list(args))));
                }
                Event::Scroll { id, to, .. } => {
                    let drawing = self.view.drawing().unwrap();
                    let name = drawing.entries().iter().find(|e| e.id == id).map(|e| drawing.look(e).name.clone());
                    self.log.push(format!("scroll #{} {to}", name.unwrap()));
                    self.view.scrolled(id, to, to);
                }
                event => self.log.push(format!("{event:?}")),
            }
        }
    }

    fn press_with(&mut self, name: &str, field: u64, down: bool, repeats: bool) -> bool {
        let mut parts: Vec<&str> = name.split('+').collect();
        let name = parts.pop().unwrap();
        let modifiers = parts.iter().fold(0, |m, p| {
            m | match *p {
                "shift" => SHIFT,
                "ctrl" => CONTROL,
                "cmd" => COMMAND,
                "option" => ALT,
                _ => panic!("no modifier {p}"),
            }
        });
        self.view.key(&Key { name, modifiers, field, down, repeats }).unwrap()
    }

    fn press(&mut self, name: &str) -> bool {
        let used = self.press_with(name, 0, true, false);
        self.update();
        used
    }

    fn release(&mut self, name: &str) -> bool {
        let used = self.press_with(name, 0, false, false);
        self.update();
        used
    }

    fn id(&self, name: &str) -> u64 {
        let drawing = self.view.drawing().unwrap();
        drawing.entries().iter().find(|e| &*drawing.look(e).name == name).unwrap_or_else(|| panic!("no {name}")).id
    }

    fn get(&self, name: &str) -> String {
        value(&self.view.slots()[self.view.slot(name).unwrap()])
    }

    fn took(&mut self) -> Vec<String> {
        mem::take(&mut self.log)
    }
}

type Step = (String, Vec<String>);

fn swift(name: &str) -> Vec<Step> {
    let answers = fs::read_to_string(root().join(format!("tests/access/answers/{name}.txt"))).unwrap();
    let mut steps: Vec<Step> = Vec::new();
    for line in answers.lines() {
        if let Some(step) = line.strip_prefix("-- ") {
            steps.push((step.into(), Vec::new()));
        } else if ["call ", "state ", "scroll ", "unused "].iter().any(|p| line.starts_with(p))
            && line != "call ui.pass []"
        {
            steps.last_mut().unwrap().1.push(line.into());
        }
    }
    steps
}

fn play(name: &str) -> Vec<Step> {
    let script = fs::read_to_string(root().join(format!("tests/access/{name}.scenario"))).unwrap();
    let mut size = (400.0, 600.0);
    let mut page = None;
    let mut source = String::new();
    let mut last: Vec<Value> = Vec::new();
    let mut steps = Vec::new();
    let mut record = |page: &mut Page, step: &str, unused: bool| {
        page.update();
        let mut lines = page.took();
        let slots = page.view.slots().to_vec();
        for (i, v) in slots.iter().enumerate().filter(|(i, v)| last.get(*i) != Some(*v)) {
            lines.push(format!("state {} = {}", page.view.document().state[i].name, value(v)));
        }
        last = slots;
        lines.sort_by_key(|l| l.starts_with("scroll "));
        if unused {
            lines.push("unused key".into());
        }
        steps.push((step.to_owned(), lines));
    };
    for line in script.lines().map(str::trim).filter(|l| !l.is_empty() && *l != "shortcuts") {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "page" => {
                source = fs::read_to_string(root().join(words[1])).unwrap();
                continue;
            }
            "size" => {
                size = (words[1].parse().unwrap(), words[2].parse().unwrap());
                continue;
            }
            _ => {}
        }
        let page = page.get_or_insert_with(|| {
            let mut page = Page::open(&source, size);
            record(&mut page, "load", false);
            page
        });
        let mut unused = false;
        match words[0] {
            "key" => unused = !page.press_with(words[1], 0, true, words.contains(&"held")),
            "up" => _ = page.press_with(words[1], 0, false, false),
            "wait" => page.now += words[1].parse::<f64>().unwrap(),
            "set" => {
                let slot = page.view.slot(words[1]).unwrap();
                page.view.set(slot, json::read(words[2].as_bytes(), 1 << 16, 8, false).unwrap());
            }
            verb => panic!("can't {verb}: {line}"),
        }
        record(page, line, unused);
    }
    steps
}

fn added(steps: &mut [Step]) {
    let mut last = String::new();
    for line in steps.iter_mut().flat_map(|s| &mut s.1) {
        if let Some(log) = line.strip_prefix("state log = ") {
            let log = log.to_owned();
            if let Some(more) = last.strip_suffix(']').and_then(|l| log.strip_prefix(l)) {
                let more = more.trim_start().strip_suffix(']').unwrap();
                let more = more.strip_prefix('[').and_then(|m| m.strip_suffix(']')).unwrap_or(more);
                *line = format!("state log += {more}");
            }
            last = log;
        }
    }
}

#[test]
fn keys_give_swift_s_answers() {
    let mut failures = Vec::new();
    let mut differed = 0;
    for name in PLAYED {
        let (mut swift, mut engine) = (swift(name), play(name));
        added(&mut swift);
        added(&mut engine);
        assert_eq!(swift.len(), engine.len(), "{name}");
        for ((step, theirs), (mine, ours)) in swift.iter().zip(&engine) {
            assert_eq!(step, mine, "{name}");
            let known = DIFFERENCES.iter().find(|d| d.0 == name && d.1 == step);
            let same = match known {
                Some(d) => {
                    differed += 1;
                    d.2 == theirs && d.3 == ours
                }
                None => theirs == ours,
            };
            if !same {
                failures.push(format!("{name}, {step}: Swift {theirs:?}, the engine {ours:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(differed, DIFFERENCES.len());
}

const FIELDS: &str = r#"
import ui
state log = []
state code = ""
VStack {
    TextField("Code", text: $code).id("code")
    HStack { TextField("Other", text: $code) }.id("row")
    Text("Not a field").id("text")
}
on key(name) { log.append("key " + name) }
on keyUp(name) { log.append("up " + name) }
on fieldKey(name, id, send, mods) {
    log.append([name, id, send, mods])
    if name == "tab" { ui.pass() }
}
"#;

#[test]
fn a_field_s_keys_go_to_field_key_and_the_rest_to_the_field() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    let code = page.id("code");
    let mut key = |name| page.press_with(name, code, true, false);
    let used = ["up", "down", "escape", "pageUp", "pageDown", "ctrl+l", "cmd+1", "ctrl+option+5"];
    assert!(used.into_iter().all(&mut key));
    let unused =
        ["tab", "shift+tab", "return", "space", "left", "right", "home", "end", "delete", "forwardDelete", "menu"];
    assert!(!unused.into_iter().chain(["a", "7", "shift+a", "option+a"]).any(&mut key));
    let log = page.get("log");
    assert!(log.starts_with(r#"[["up" "code" false []] ["down" "code" false []]"#), "{log}");
    let end = r#"["l" "code" false ["ctrl"]] ["1" "code" false ["cmd"]] ["5" "code" false ["option" "ctrl"]] ["tab" "code" false []] ["tab" "code" false ["shift"]]]"#;
    assert!(log.ends_with(end), "{log}");
    assert!(page.took().is_empty(), "ui.pass isn't the app's");
}

#[test]
fn a_field_without_an_id_takes_the_one_around_it() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    let drawing = page.view.drawing().unwrap();
    let fields: Vec<u64> = drawing
        .entries()
        .iter()
        .filter(|e| matches!(drawing.look(e).content, Content::Field(_)))
        .map(|e| e.id)
        .collect();
    assert!(page.press_with("down", fields[1], true, false));
    assert_eq!(page.get("log"), r#"[["down" "row" false []]]"#);
    let text = page.id("text");
    assert!(!page.press_with("down", text, true, false), "not a field");
    assert!(!page.press_with("down", u64::MAX, true, false), "gone");
    assert_eq!(page.get("log"), r#"[["down" "row" false []]]"#);
}

#[test]
fn a_key_let_go_is_told_once_to_the_page_that_heard_it_pressed() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    assert!(!page.release("down"));
    assert!(page.press("ctrl+k"));
    assert!(page.release("k"), "Control went up first");
    assert!(!page.release("k"));
    assert!(!page.press("k"));
    assert!(!page.release("k"));
    let code = page.id("code");
    page.press_with("escape", code, true, false);
    assert!(!page.release("escape"), "the field had it");
    assert!(page.press("escape"));
    assert!(page.press_with("escape", code, false, false), "the page heard it pressed");
    assert_eq!(page.get("log"), r#"["key k" "up k" ["escape" "code" false []] "key escape" "up escape"]"#);
}

#[test]
fn a_key_with_no_name_of_loom_s_is_refused() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    for name in ["", "backspace", "A", "é", "Return", "f1", "ab", "["] {
        assert!(page.view.key(&Key { name, modifiers: 0, field: 0, down: true, repeats: false }).is_err(), "{name}");
    }
    assert_eq!(page.get("log"), "[]");
}

#[test]
fn passing_lasts_for_one_key() {
    let source = r#"
import ui
state n = 0
Text("\(n)")
on late() { ui.pass() }
on key(name) {
    n += 1
    if name == "down" { ui.pass(); n += 10 }
    if name == "up" { emit("late") }
}
"#;
    let mut page = Page::open(source, (100.0, 100.0));
    assert!(!page.press("down"));
    assert_eq!(page.get("n"), "11", "the handler goes on after ui.pass");
    assert!(page.press("left"));
    assert!(!page.press("up"), "a handler it emits to can pass");
    page.view.send("late", &[]);
    assert!(page.press("left"));
}

fn scroll_page(content: &str) -> String {
    format!("import ui\nstate rows = []\n{content}\non key(name) {{ ui.pass() }}\n")
}

#[test]
fn keys_scroll_the_first_list_that_can() {
    let source = scroll_page(
        r#"VStack(spacing: 0) {
    ScrollView(.horizontal) { HStack(spacing: 0) { for i in range(20) { Rect().frame(width: 60, height: 40) } } }.frame(height: 40).id("strip")
    ScrollView { Rect().frame(width: 40, height: 10) }.frame(height: 100).id("short")
    ScrollView { VStack(spacing: 0) { for i in range(20) { Rect().frame(width: 40, height: 60) } } }.frame(height: 200).id("long")
}"#,
    );
    let mut page = Page::open(&source, (300.0, 400.0));
    assert!(page.press("pageDown"));
    assert_eq!(page.took(), ["scroll #long 176"]);
    assert!(page.press("shift+space"));
    assert_eq!(page.took(), ["scroll #long 0"]);
    assert!(page.press("home") && page.press("pageUp"), "at the top already, and still the list's");
    assert!(page.took().is_empty());
    assert!(!page.press("down") && !page.press("return") && !page.press("tab"));
    assert!(page.press("end"));
    assert_eq!(page.took(), ["scroll #long 1000"]);

    let short = scroll_page(r#"ScrollView { Rect().frame(width: 40, height: 10) }.id("short")"#);
    assert!(!Page::open(&short, (300.0, 400.0)).press("pageDown"));
}

#[test]
fn keys_before_an_update_add_up() {
    let source = scroll_page(
        r#"ScrollView { VStack(spacing: 0) { for i in range(20) { Rect().frame(width: 40, height: 60) } } }.id("long")"#,
    );
    let mut page = Page::open(&source, (300.0, 224.0));
    for _ in 0..3 {
        assert!(page.press_with("pageDown", 0, true, true));
    }
    assert!(page.view.needs_update());
    page.update();
    assert_eq!(page.took(), ["scroll #long 600"]);
}

#[test]
fn a_page_is_what_shows_between_the_insets() {
    let source = scroll_page(
        r#"ScrollView { VStack(spacing: 0) { for i in range(20) { Rect().frame(width: 40, height: 60) } } }.contentInsets(top: 50, bottom: 26).id("long")"#,
    );
    let mut page = Page::open(&source, (300.0, 300.0));
    assert!(page.press("pageDown"));
    assert_eq!(page.took(), ["scroll #long 200"]);
}

#[test]
fn keys_reach_both_ends_of_a_long_list() {
    let source = scroll_page(
        r#"ScrollView { List { for row in rows key row { Text("row \(row)").frame(height: 40) } } }.id("long")"#,
    );
    let mut page = Page::open(&source, (300.0, 400.0));
    let slot = page.view.slot("rows").unwrap();
    page.view.set(slot, Value::LongList(Rc::new(LongList { id: 1, len: 1000, version: 0 })));
    page.update();
    let shows = |page: &Page, row: usize| {
        let drawing = page.view.drawing().unwrap();
        let text = format!("row {row}");
        drawing.entries().iter().any(
            |e| matches!(&drawing.look(e).content, Content::Text(t) if t.runs.first().is_some_and(|r| *r.text == *text)),
        )
    };
    assert!(shows(&page, 0) && !shows(&page, 999));
    assert!(page.press("end"));
    assert!(shows(&page, 999) && !shows(&page, 0));
    assert!(page.press("home"));
    assert!(shows(&page, 0) && !shows(&page, 999));
}
