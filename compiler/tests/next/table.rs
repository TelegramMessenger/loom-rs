use std::fmt::Write;

use loom_compiler::next::table::*;

fn argument(argument: &Argument) -> String {
    let sign = match argument.binding {
        Binding::Always => "$",
        Binding::Either => "$?",
        Binding::Never => "",
    };
    let name = if argument.labelled { format!("{}: ", argument.name) } else { format!("[{}] ", argument.name) };
    let mut out = format!("{name}{sign}{}", argument.types);
    match argument.default {
        Default::Needed => out += " needed",
        Default::None => {}
        Default::Value(value) => out += &format!(" = {value}"),
    }
    out + if argument.many { " many" } else { "" }
}

fn arguments(all: &[Argument]) -> String {
    all.iter().map(argument).collect::<Vec<_>>().join(", ")
}

fn block(block: &Block) -> String {
    let holds = if block.holds == Holds::Views { "views" } else { "actions" };
    let gives: Vec<String> = block.gives.iter().map(|(name, ty)| format!("{name}: {ty}")).collect();
    let mut out = format!(" {{ {}{holds}", gives.join(", ") + if gives.is_empty() { "" } else { " => " });
    if !block.only.is_empty() {
        out += &format!(" only {}", block.only.join(" "));
    }
    out + if block.needed { " needed }" } else { " }" }
}

fn entry(out: &mut String, entry: &Entry) {
    let states = if entry.states.is_empty() { String::new() } else { format!(" states {}", entry.states.join(" ")) };
    let inherits = if entry.inherits { " inherited" } else { "" };
    for form in entry.forms {
        let on = if form.on == ANY { String::new() } else { format!(" on {}", form.on.join(" ")) };
        let block = form.block.as_ref().map(block).unwrap_or_default();
        let result = if form.result.is_empty() { String::new() } else { format!(" -> {}", form.result) };
        let result = result + if form.at_once { " at once" } else { "" };
        let arguments = arguments(form.arguments);
        let (section, kind, name) = (entry.section, entry.kind, entry.name);
        writeln!(out, "{section} {kind:?} {name}({arguments}){block}{result}{on}{states}{inherits}").unwrap();
    }
}

fn set_by(out: &mut String, entry: &Entry) {
    let is_labelled = |name| entry.forms.iter().filter_map(|form| form.argument(name)).all(|a| a.labelled);
    let mut names: Vec<&str> = entry.forms.iter().flat_map(|form| form.arguments).map(|a| a.name).collect();
    let mut seen = std::collections::HashSet::new();
    names.retain(|name| seen.insert(*name));
    let mut all = Vec::new();
    for name in std::iter::once("").chain(names) {
        let written: &[&str] = if name.is_empty() { &[] } else { &[name] };
        let set = sets(entry.name, written);
        let part = if !name.is_empty() && is_labelled(name) { name } else { "" };
        let is_plain = set.len() == 1 && set[0].property == Property { of: entry.name, part };
        if !is_plain {
            let set: Vec<String> = set.iter().map(|set| format!("{}.{}", set.property.of, set.property.part)).collect();
            all.push(format!(" ({name}) {}", set.join(" ")));
        }
    }
    let repeats = match repeats(entry.name) {
        Repeats::Never => String::new(),
        Repeats::Always => " repeats".into(),
        Repeats::With(label) => format!(" repeats with {label}"),
    };
    if !all.is_empty() || !repeats.is_empty() {
        writeln!(out, "sets {}{}{repeats}", entry.name, all.join(",")).unwrap();
    }
}

fn written() -> String {
    let mut out = String::new();
    [VIEWS, MODIFIERS, FUNCTIONS].into_iter().flatten().for_each(|one| entry(&mut out, one));
    MODIFIERS.iter().for_each(|one| set_by(&mut out, one));
    for shape in SHAPES {
        let plain = shape.plain.map(|name| format!(" plain .{name}")).unwrap_or_default();
        match shape.kind {
            ShapeKind::Record(fields) => {
                writeln!(out, "{} type {}({}){plain}", shape.section, shape.name, arguments(fields))
            }
            ShapeKind::Handle => writeln!(out, "{} handle {}{plain}", shape.section, shape.name),
            ShapeKind::Choice(choices) => {
                let all: Vec<String> = choices
                    .iter()
                    .map(|choice| {
                        let given = arguments(choice.arguments);
                        let given = if given.is_empty() { given } else { format!("({given})") };
                        format!(".{}{given}", choice.name)
                    })
                    .collect();
                writeln!(out, "{} choice {}: {}{plain}", shape.section, shape.name, all.join(" "))
            }
        }
        .unwrap();
    }
    for Preset { of, modifier, argument, value } in TITLED_BUTTON {
        writeln!(out, "titled button {of}.{modifier} {argument}: {value}").unwrap();
    }
    for value in ENVIRONMENT {
        writeln!(out, "10 env.{}: {}", value.name, value.ty).unwrap();
    }
    for word in WORDS {
        writeln!(out, "word {}", word.name).unwrap();
    }
    out
}

#[test]
fn the_table_says_what_it_said() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/next/table.txt");
    let written = written();
    if std::env::var_os("LOOM_LANGUAGE_WRITE").is_some() {
        std::fs::write(&path, &written).unwrap();
        return;
    }
    let before = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    let changed: Vec<String> = [(&before, &written, '-'), (&written, &before, '+')]
        .iter()
        .flat_map(|(all, others, sign)| {
            let others: Vec<&str> = others.lines().collect();
            all.lines().filter(move |line| !others.contains(line)).map(move |line| format!("{sign} {line}"))
        })
        .collect();
    assert!(before == written, "{}", changed.join("\n"));
}

#[test]
fn the_table_has_what_the_facts_say() {
    let written = written();
    let facts = include_str!("facts.txt").lines().map(|line| line.split_once(" | ").unwrap());
    let absent: Vec<&str> = facts
        .filter(|(_, form)| !written.lines().any(|line| format!(" {line}").contains(&format!(" {form}"))))
        .map(|(_, form)| form)
        .collect();
    assert!(absent.is_empty(), "{}", absent.join("\n"));
}

#[test]
fn a_span_can_be_given_what_its_modifiers_set() {
    let span = shape("Span").unwrap();
    for entry in MODIFIERS.iter().filter(|entry| entry.fits("Span")) {
        for argument in entry.forms.iter().filter(|form| form.fits("Span")).flat_map(|form| form.arguments) {
            let name = if argument.labelled || entry.name == "font" && argument.name == "size" {
                argument.name
            } else {
                entry.name
            };
            let field = span.fields().iter().find(|field| field.name == name);
            let Some(field) = field else { panic!("{}: {name}", entry.name) };
            let wanted =
                argument.types.split(" | ").all(|ty| field.types.split(" | ").any(|f| f.trim_end_matches('?') == ty));
            assert!(wanted, "{}: {name} is {} and {}", entry.name, argument.types, field.types);
        }
    }
}

#[test]
fn whatever_changes_under_the_pointer_changes_when_pressed_too() {
    for entry in MODIFIERS.iter().filter(|entry| !entry.states.is_empty()) {
        assert_eq!(entry.states, ["hover", "press"], "{}", entry.name);
    }
}
