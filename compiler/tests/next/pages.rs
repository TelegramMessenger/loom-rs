use std::path::{Path, PathBuf};

use loom_compiler::next::mistake::Mistake;
use loom_compiler::next::parser::parse;
use loom_compiler::next::print::print;
use loom_compiler::next::syntax::File;
use loom_compiler::next::{CONVERTED, is_converted};

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/language")
}

pub fn all() -> Vec<(String, String)> {
    let files = std::fs::read_dir(folder()).unwrap().map(|entry| entry.unwrap().path());
    let mut pages: Vec<(String, String)> = files
        .filter(|path| path.extension().is_some_and(|kind| kind == "loom"))
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n"))
        })
        .collect();
    pages.sort();
    pages
}

pub fn read(name: &str, text: &str) -> File {
    let (file, mistakes) = parse(text, 0);
    assert!(mistakes.is_empty(), "{name}: {}", told(text, &mistakes));
    file
}

pub fn told(text: &str, mistakes: &[Mistake]) -> String {
    let told = mistakes.iter().map(|mistake| {
        let before = &text[..mistake.place.start as usize];
        let line = before.matches('\n').count() + 1;
        format!("{line}: {}\n{}", mistake.message, text.lines().nth(line - 1).unwrap_or(""))
    });
    told.collect::<Vec<_>>().join("\n")
}

pub fn without_places(file: &File) -> String {
    let written = format!("{file:?}");
    let mut parts = written.split('@');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let place = part.find(|c: char| !c.is_ascii_digit() && c != ':' && c != '.').unwrap_or(part.len());
        out += &part[place..];
    }
    out
}

#[test]
fn every_page_reads_the_same_after_it_is_written() {
    for (name, text) in all() {
        let file = read(&name, &text);
        let written = print(&file);
        let again = read(&format!("{name}, written\n{written}"), &written);
        assert!(without_places(&file) == without_places(&again), "{name} changed:\n{written}");
        assert_eq!(print(&again), written, "{name} is written in two ways");
    }
}

#[test]
fn the_comment_of_a_converted_file_stays_its_first_line() {
    for (name, text) in all() {
        let written = print(&read(&name, &format!("{CONVERTED}\n{text}")));
        assert!(is_converted(&written), "{name} is written as:\n{written}");
    }
}

#[test]
fn what_only_the_parser_takes_reads_the_same_after_it_is_written() {
    let text = "environment gap: number = 4\n\n\
                extern effect grain(amount: number)\n\
                extern drawing Wave(peaks: [int])\n\
                extern layout Rows(gap: number = 4)\n\n\
                look Row.wide(name: string) {\n    event share()\n\n    content\n}\n\n\
                layout Flow(gap: number = 8) {\n    slot body\n    let least = gap * 2\n\n    \
                size(proposal) {\n        let text = body.size(proposal)\n        \
                return Size(width: max(text.width, least), height: text.height)\n    }\n\n    \
                place(size) {\n        body.place(x: 0, y: size.height, anchor: .bottomTrailing)\n    }\n}\n\n\
                component Page {\n    extern component Map(ids: [int])\n    kept state isOver = false\n    \
                driven shade = env.gap / 2\n    on start() { isOver = true }\n    on stop() { isOver = false }\n\n    \
                Text(\"\")\n}\n";
    let file = read("forms", text);
    let written = print(&file);
    assert_eq!(written, text);
    let forms = ["Layout(", "Look(", "Environment(", "Driven(", "kept: true", "kind: Effect", "kind: Drawing"];
    let kinds = format!("{file:?}");
    for form in forms.iter().chain(&["kind: Layout", "kind: Component", "hears: Start", "hears: Stop"]) {
        assert!(kinds.contains(form), "{form}");
    }
}

#[test]
fn every_page_is_written_as_the_printer_writes_it() {
    for (name, text) in all() {
        let written = print(&read(&name, &text));
        if std::env::var_os("LOOM_LANGUAGE_WRITE").is_some() {
            std::fs::write(folder().join(&name), &written).unwrap();
            continue;
        }
        assert!(written == text, "{name} is written as:\n{written}");
    }
}

#[test]
fn a_page_reads_the_same_with_other_line_breaks() {
    for (name, text) in all() {
        let file = read(&name, &text);
        let other = read(&name, &text.replace('\n', "\r\n"));
        assert!(without_places(&file) == without_places(&other), "{name}");
    }
}

#[test]
fn the_pages_use_every_form_of_the_language() {
    let pages: Vec<File> = all().iter().map(|(name, text)| read(name, text)).collect();
    let written = format!("{pages:?}");
    let forms = [
        "Import { alias: Some, Import { alias: None, Record(, Enum(, Constant(, Function(, Component(",
        "Extern(, Test(, State(, Let(, Event(, On(, kept: false, source: Some",
        "overlap: Together, overlap: Exclusive, overlap: Latest, Change { of, waits: true, waits: false, Value(",
        "Actions(, generics: [Name, binding: true, default: Some, Item(, Library {, Names {, kind: Function",
        "kind: Async, kind: Source, kind: Action, kind: Modifier",
        "kind: Color, kind: Font, kind: Image, kind: Material, kind: String, library: Some, List(",
        "Dictionary(, Optional(, Function([, Call(, If(, For(, Switch(, Slot(, Content(, Views(, index: Some, key: Some",
        "key: None, otherwise: Some, otherwise: None, Is(, Has {, once: true, public: true, Start, Stop, Fill(, Binding(, Field(, At(, Var(, Change { target",
        "Do(, Emit {, Animate {, Try {, error: Some, error: None, Return {, value: None, Set, Add, Subtract",
        "Nil, Bool(true), Bool(false), Int(, Number(, Percent(, Pixels(, Color(, Text(, Raw(, Copy {, Name(, Dot(",
        "Member {, optional: true, Index {, Call {, Unary(Not, Unary(Neg, Binary(Add, Binary(Sub, Binary(Mul",
        "Binary(Div, Binary(Mod, Binary(Eq, Binary(Ne, Binary(Lt, Binary(Le, Binary(Gt, Binary(Ge, Binary(And",
        "Binary(Or, Binary(Coalesce, Choose {, Lambda {, Await { timeout: None, Await { timeout: Some, Timer { kind: After",
        "Timer { kind: Every, Timer { kind: Debounce, Timer { kind: Throttle, stands: Above, stands: After, how: Multiply",
    ];
    let forms = forms.iter().flat_map(|line| line.split(", "));
    let missing: Vec<&str> = forms.filter(|form| !written.contains(form)).collect();
    assert!(missing.is_empty(), "no page uses {missing:?}");
}
