use std::collections::HashMap;

use loom_compiler::ModuleSource;
use loom_compiler::next::{Options, compile};
use loom_page::Document;

use crate::is_writing;
use crate::pages::{fences, files, manual, pages, read, turn};
use crate::run::run;

const DECLARED: [&str; 5] = ["type ", "enum ", "extern ", "import ", "// "];
const FENCES: [&str; 10] = ["loom", "loom error", "text", "powershell", "sh", "json", "csharp", "xml", "c", "rust"];
const WITHOUT_STEPS: usize = 30;
const SHOWN: [&str; 4] = ["if ", "for ", "switch ", "content"];

pub struct Sample<'a> {
    pub at: String,
    pub text: &'a str,
    pub steps: Vec<(&'a str, &'a str)>,
}

fn steps(text: &str, block: usize) -> Vec<(&str, &str)> {
    let before = text[..block].trim_end();
    let Some(before) = before.rfind('\n').map(|fence| before[..fence].trim_end()) else { return Vec::new() };
    let Some(comment) = before.strip_suffix("-->") else { return Vec::new() };
    let Some((_, steps)) = comment.rsplit_once("<!--") else { return Vec::new() };
    listed(steps)
}

fn steps_of_example<'a>(list: &'a str, name: &str) -> Vec<(&'a str, &'a str)> {
    let (_, steps) = list.split_once(&format!("<!-- {name}\n")).unwrap_or_else(|| panic!("no steps for {name}"));
    listed(steps.split_once("-->").unwrap().0)
}

fn listed(steps: &str) -> Vec<(&str, &str)> {
    let steps = steps.lines().map(str::trim).filter(|step| !step.is_empty());
    steps.map(|step| step.split_once(' ').unwrap_or((step, ""))).collect()
}

fn open_brackets(line: &str) -> isize {
    line.chars().map(|c| if "{([".contains(c) { 1 } else { -isize::from("})]".contains(c)) }).sum()
}

fn whole(text: &str) -> String {
    let starts = |words: &[&str], line: &str| words.iter().any(|word| line.starts_with(word));
    if text.lines().any(|line| starts(&["component "], line)) {
        return text.to_owned();
    }
    let (mut declared, mut inside) = (String::new(), String::new());
    let (mut depth, mut is_declared, mut is_shown) = (0, false, false);
    for line in text.lines() {
        if depth == 0 && !line.starts_with(['}', ')', ']', ' ']) {
            is_declared = starts(&DECLARED, line);
            is_shown |= starts(&SHOWN, line) || !is_declared && line.starts_with(char::is_uppercase);
        }
        depth += open_brackets(line);
        let into = if is_declared { &mut declared } else { &mut inside };
        *into += &format!("{line}\n");
    }
    let empty = if is_shown { "" } else { "Spacer()\n" };
    format!("{declared}component Sample {{\n{inside}{empty}}}\n")
}

fn last_component(text: &str) -> Option<&str> {
    let mut names = text.lines().filter_map(|line| line.strip_prefix("component "));
    names.next_back().map(|rest| rest.split(|c: char| !c.is_alphanumeric()).next().unwrap())
}

pub fn compiled(sample: &Sample, others: &HashMap<String, String>) -> Result<Document, String> {
    let text = whole(sample.text);
    let resolver = |path: &str, _: Option<&str>| {
        let text = others.get(path).ok_or_else(|| format!("There is no {path}"))?;
        Ok(ModuleSource { id: path.into(), text: text.clone() })
    };
    let shared = ModuleSource { id: "app.loom".into(), text: read(&manual().join("app.loom")) };
    let named = sample.steps.iter().find(|(step, _)| *step == "page").map(|(_, name)| *name);
    let options = Options {
        component: named.or_else(|| last_component(&text)),
        shared: Some(&shared),
        resolver: Some(&resolver),
        id: Some("page.loom"),
        root: None,
        lints: true,
    };
    let compiled = compile(&text, &options).map_err(|error| error.message)?;
    match compiled.warnings.first() {
        Some(warning) => Err(format!("warning: {}", warning.message)),
        None => Ok(compiled.document),
    }
}

fn wrapped(message: &str) -> String {
    let mut lines = vec![String::new()];
    for word in message.split(' ') {
        let last = lines.last_mut().unwrap();
        if !last.is_empty() && last.chars().count() + word.chars().count() >= 100 {
            lines.push(word.to_owned());
        } else {
            *last += if last.is_empty() { "" } else { " " };
            *last += word;
        }
    }
    lines.join("\n") + "\n"
}

#[test]
fn every_sample_compiles_and_works() {
    let mut failures = Vec::new();
    let mut count = 0;
    let mut without_steps = Vec::new();
    for page in pages() {
        let mut others = HashMap::new();
        for fence in fences(&page.text).iter().filter(|fence| fence.kind == "loom") {
            let text = &page.text[fence.body.clone()];
            let at = format!("{}:{}", page.name(), fence.line);
            let sample = Sample { at, text, steps: steps(&page.text, fence.body.start) };
            count += 1;
            if sample.steps.iter().all(|(step, _)| ["file", "page", "given"].contains(step)) {
                without_steps.push(sample.at.clone());
            }
            let file = sample.steps.iter().find(|(step, _)| *step == "file");
            match compiled(&sample, &others) {
                Ok(document) => failures.extend(run(&sample, document)),
                Err(error) => failures.push(format!("{}: {error}\n{}", sample.at, sample.text)),
            }
            if let Some((_, name)) = file {
                others.insert(format!("./{name}"), text.to_owned());
            }
        }
    }
    let examples = files("loom");
    let list = read(&manual().join("examples/README.md"));
    for path in examples.iter().filter(|path| !path.ends_with("app.loom")) {
        let text = read(path);
        let at = path.file_name().unwrap().to_string_lossy().into_owned();
        let steps = steps_of_example(&list, &at);
        let sample = Sample { at, text: &text, steps };
        match compiled(&sample, &HashMap::new()) {
            Ok(document) => failures.extend(run(&sample, document)),
            Err(error) => failures.push(format!("{}: {error}", sample.at)),
        }
    }
    assert!(failures.is_empty(), "{} of {count}\n{}", failures.len(), failures.join("\n"));
    let left = without_steps.len();
    assert!(left == WITHOUT_STEPS, "{left} of {count} samples have no steps: {}", without_steps.join(", "));
}

#[test]
fn every_block_says_what_it_is() {
    let pages = pages();
    let unknown = pages.iter().flat_map(|page| {
        let fences = fences(&page.text);
        let unknown = fences.into_iter().filter(|fence| !FENCES.contains(&fence.kind));
        unknown.map(|fence| format!("{}:{}: {:?}", page.name(), fence.line, fence.kind)).collect::<Vec<_>>()
    });
    let unknown: Vec<String> = unknown.collect();
    assert!(unknown.is_empty(), "{}", unknown.join("\n"));
}

#[test]
fn every_mistake_gets_the_message_that_the_manual_gives() {
    let _turn = turn();
    let mut failures = Vec::new();
    for mut page in pages() {
        let mut changes = Vec::new();
        let all = fences(&page.text);
        for (n, fence) in all.iter().enumerate().filter(|(_, fence)| fence.kind == "loom error") {
            let at = format!("{}:{}", page.name(), fence.line);
            let sample = Sample { at, text: &page.text[fence.body.clone()], steps: Vec::new() };
            let Err(message) = compiled(&sample, &HashMap::new()) else {
                failures.push(format!("{} has no mistake", sample.at));
                continue;
            };
            let Some(answer) = all.get(n + 1).filter(|answer| answer.kind == "text") else {
                failures.push(format!("{} has no message after it: {message}", sample.at));
                continue;
            };
            let message = wrapped(&message);
            if page.text[answer.body.clone()] != message {
                failures.push(format!("{}: {message}", sample.at));
                changes.push((answer.body.clone(), message));
            }
        }
        for (place, message) in changes.into_iter().rev() {
            page.text.replace_range(place, &message);
        }
        if is_writing() {
            page.save();
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
