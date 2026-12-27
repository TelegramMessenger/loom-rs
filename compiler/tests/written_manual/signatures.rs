use std::collections::BTreeMap;

use loom_compiler::next::table::*;

use crate::features::NOT_COMPILED;
use crate::is_writing;
use crate::pages::{fences, pages, turn};
use crate::works::partly_works;

const NAMES: [(&str, &str); 9] = [
    ("[numeric]", "[number]"),
    ("[ordered]", "[T]"),
    ("numeric", "number"),
    ("ordered", "T"),
    ("extent", "length | percentage"),
    ("number | percent", "number | percentage"),
    ("px | pxPart", "px"),
    ("string | number", "string | number"),
    ("Move<T>", "Move"),
];

pub fn types(written: &str) -> String {
    let exact = NAMES.iter().find(|(name, _)| *name == written);
    exact.map_or_else(|| written.replace("ordered", "T").replace("numeric", "number"), |(_, shown)| (*shown).to_owned())
}

pub fn argument(argument: &Argument) -> String {
    let types = types(argument.types);
    let types = match argument.binding {
        Binding::Never => types,
        Binding::Always => format!("${types}"),
        Binding::Either => format!("${types} | {types}"),
    };
    let more = if argument.many { ", …" } else { "" };
    let (before, optional) = match (argument.labelled, argument.default) {
        (true, Default::None) => (format!("{}?: ", argument.name), ""),
        (true, _) => (format!("{}: ", argument.name), ""),
        (false, Default::None) => (String::new(), "?"),
        (false, _) => (String::new(), ""),
    };
    let default = if let Default::Value(value) = argument.default { format!(" = {value}") } else { String::new() };
    format!("{before}{types}{optional}{more}{default}")
}

fn block(block: &Block) -> String {
    let gives: Vec<&str> = block.gives.iter().map(|(name, _)| *name).collect();
    let gives = if gives.is_empty() { String::new() } else { format!("{} => ", gives.join(", ")) };
    let holds = if block.only.is_empty() { String::new() } else { format!("{} ", block.only.join(", ")) };
    format!(" {{ {gives}{holds}… }}")
}

pub fn form(entry: &Entry, form: &Form) -> String {
    let mut arguments: Vec<String> = form.arguments.iter().map(argument).collect();
    arguments.extend(entry.states.iter().map(|name| format!("{name}?: {}", types(form.arguments[0].types))));
    let dot = if entry.kind == Kind::Modifier { "." } else { "" };
    let block = form.block.as_ref().map(block).unwrap_or_default();
    let is_bare = arguments.is_empty() && !block.is_empty();
    let arguments = if is_bare { String::new() } else { format!("({})", arguments.join(", ")) };
    let result = if form.result.is_empty() { String::new() } else { format!(" -> {}", types(form.result)) };
    format!("{dot}{}{arguments}{block}{result}", entry.name)
}

pub fn forms(entry: &Entry) -> Vec<String> {
    entry.forms.iter().map(|one| form(entry, one)).collect()
}

pub fn choices(shape: &Shape) -> Vec<String> {
    let one = |choice: &Choice| {
        let given: Vec<String> = choice.arguments.iter().map(argument).collect();
        let given = if given.is_empty() { String::new() } else { format!("({})", given.join(", ")) };
        format!(".{}{given}", choice.name)
    };
    shape.choices().iter().map(one).collect()
}

pub fn fields(shape: &Shape) -> Vec<String> {
    shape.fields().iter().map(argument).collect()
}

fn quoted(all: &[String], between: &str) -> String {
    let all: Vec<String> = all.iter().map(|one| format!("`{}`", one.replace('|', "\\|"))).collect();
    all.join(between)
}

fn documented() -> BTreeMap<String, Vec<String>> {
    let mut all = BTreeMap::new();
    for entry in entries() {
        let dot = if entry.kind == Kind::Modifier { "." } else { "" };
        all.insert(format!("{dot}{}", entry.name), forms(entry));
    }
    all
}

fn is_named(name: &str, written: &str) -> bool {
    written.split(|c: char| !c.is_alphanumeric()).any(|word| word == name)
}

fn shapes_in_use() -> BTreeMap<&'static str, String> {
    let mut written: Vec<String> = entries().flat_map(forms).collect();
    let blocks = entries().flat_map(|entry| entry.forms.iter().filter_map(|form| form.block.as_ref()));
    written.extend(blocks.flat_map(|block| block.gives.iter().map(|(_, ty)| (*ty).to_owned())));
    let mut found = BTreeMap::new();
    let mut at = 0;
    while let Some(one) = written.get(at).cloned() {
        for shape in SHAPES.iter().filter(|shape| is_named(shape.name, &one)) {
            let parts = if shape.fields().is_empty() { choices(shape) } else { fields(shape) };
            if !parts.is_empty() && found.insert(shape.name, quoted(&parts, ", ")).is_none() {
                written.extend(parts);
            }
        }
        at += 1;
    }
    found
}

fn first_name(cell: &str) -> Option<&str> {
    let code = cell.strip_prefix('`')?;
    Some(code.split(['(', ' ', '`']).next().unwrap())
}

fn split_row(line: &str) -> Option<(&str, &str)> {
    let row = line.strip_prefix("| ")?;
    let mut at = 0;
    while let Some(found) = row[at..].find('|') {
        at += found;
        if !row[..at].ends_with('\\') {
            return Some((row[..at].trim_end(), &row[at..]));
        }
        at += 1;
    }
    None
}

fn section(text: &str, at: usize) -> &str {
    let start = text[..at].rfind("\n#").unwrap_or(0);
    let end = text[at..].find("\n#").map_or(text.len(), |next| at + next);
    &text[start..end]
}

struct Read {
    unlinked: Vec<String>,
    failures: Vec<String>,
    twice: Vec<String>,
    missing: Vec<String>,
}

fn read() -> Read {
    let _turn = turn();
    let mut left = documented();
    let known = documented();
    let shapes = shapes_in_use();
    let mut shapes_left = shapes.clone();
    let mut failures = Vec::new();
    let mut twice = Vec::new();
    let mut unlinked = Vec::new();
    let mut must_link = |name: &str, text: &str, at: usize| {
        if partly_works(name).is_some() && !section(text, at).contains("instead.md") {
            unlinked.push(name.to_owned());
        }
    };
    for mut page in pages().into_iter().filter(|page| page.name().starts_with("reference/")) {
        let mut changes = Vec::new();
        let all = fences(&page.text);
        let is_code = |at: usize| all.iter().any(|fence| fence.body.contains(&at));
        let mut at = 0;
        for line in page.text.split_inclusive('\n') {
            let start = at;
            at += line.len();
            if is_code(start) {
                continue;
            }
            if let Some(name) = line.strip_prefix("### ").and_then(first_name) {
                let Some(forms) = known.get(name) else { continue };
                must_link(name, &page.text, at);
                if left.remove(name).is_none() {
                    twice.push(name.to_owned());
                }
                let end = page.text[at..].find("\n#").map_or(page.text.len(), |next| at + next);
                let block = all.iter().find(|fence| fence.body.start > start && fence.body.start < end);
                let wanted = forms.join("\n") + "\n";
                match block.filter(|fence| fence.kind == "text") {
                    Some(fence) if page.text[fence.body.clone()] == wanted => {}
                    Some(fence) => changes.push((fence.body.clone(), wanted)),
                    None => changes.push((at..at, format!("\n```text\n{wanted}```\n"))),
                }
            } else if let Some((cell, rest)) = split_row(line) {
                let Some(name) = first_name(cell) else { continue };
                let first = start + 2;
                let is_call = cell.starts_with('`') && cell[1 + name.len()..].starts_with('(') || name.starts_with('.');
                if let Some(forms) = known.get(name).filter(|_| is_call) {
                    must_link(name, &page.text, start);
                    if left.remove(name).is_none() {
                        twice.push(name.to_owned());
                    }
                    let wanted = quoted(forms, "<br>");
                    if cell != wanted {
                        changes.push((first..first + cell.len(), wanted));
                    }
                } else if let Some(wanted) = shapes.get(name).filter(|_| cell[1..].len() == name.len() + 1) {
                    if shapes_left.remove(name).is_none() {
                        twice.push(name.to_owned());
                    }
                    let second = start + line.len() - rest.len() + 2;
                    let Some((written, _)) = split_row(&line[line.len() - rest.len()..]) else { continue };
                    if written != wanted {
                        changes.push((second..second + written.len(), wanted.clone()));
                    }
                }
            }
        }
        for (place, wanted) in changes.into_iter().rev() {
            failures.push(format!("{}: {:?} should be {wanted:?}", page.name(), &page.text[place.clone()]));
            page.text.replace_range(place, &wanted);
        }
        if is_writing() {
            page.save();
        }
    }
    let missing = left.into_keys().chain(shapes_left.into_keys().map(str::to_owned)).collect();
    Read { unlinked, failures, twice, missing }
}

#[test]
fn what_the_manual_explains_is_as_the_table_has_it() {
    let read = read();
    assert!(read.failures.is_empty(), "{}", read.failures.join("\n"));
    assert!(read.twice.is_empty(), "explained twice: {:?}", read.twice);
    assert!(read.unlinked.is_empty(), "work partly, without a link to instead.md: {:?}", read.unlinked);
}

#[test]
fn the_manual_explains_everything_that_works_now() {
    let mut missing = read().missing;
    missing.retain(|name| !NOT_COMPILED.contains(&name.as_str()));
    assert!(missing.is_empty(), "not explained: {missing:?}");
}
