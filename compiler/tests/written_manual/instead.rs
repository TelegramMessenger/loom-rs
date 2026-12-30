use std::collections::HashMap;

use crate::pages::pages;
use crate::samples::{Sample, compiled};

const HOST: &str = "component Page {
    state isOn = false
    state text = \"\"
    state part = 0.5
    state page = 0
    state rows = [1, 2]

    ";

const REFUSED: [&str; 8] = [
    "can't be compiled",
    "in `.alignSelf` doesn't work",
    "can't call `add`, which is an action",
    "builds every row at once",
    "makes a Pager build every page at once",
    "can show nothing",
    "takes work and shows nothing",
    "scrolls down inside what scrolls down",
];

fn written(text: &str) -> impl Iterator<Item = (usize, String)> {
    let rows = text.lines().enumerate().filter_map(|(n, line)| Some((n + 1, line.strip_prefix("| `")?)));
    rows.map(|(line, row)| (line, row.split_once("` |").unwrap_or((row, "")).0.replace("\\|", "|")))
}

fn whole(code: &str) -> String {
    if code.contains("component ") { code.replace("; ", "\n") } else { format!("{HOST}{code}\n}}\n") }
}

pub fn messages() -> Vec<String> {
    let page = pages().into_iter().find(|page| page.name() == "instead.md").expect("instead.md");
    let answer = |(_, code): (usize, String)| {
        let text = whole(&code);
        compiled(&Sample { at: String::new(), text: &text, steps: Vec::new() }, &HashMap::new()).err()
    };
    let messages = written(&page.text).filter_map(answer);
    messages.map(|message| message.lines().next().unwrap().to_owned()).collect()
}

#[test]
fn what_the_manual_says_is_not_compiled_is_refused() {
    let pages = pages();
    let page = pages.iter().find(|page| page.name() == "instead.md").expect("instead.md");
    let mut failures = Vec::new();
    let mut count = 0;
    for (line, code) in written(&page.text) {
        count += 1;
        let text = whole(&code);
        let sample = Sample { at: format!("instead.md:{line}"), text: &text, steps: Vec::new() };
        match compiled(&sample, &HashMap::new()) {
            Err(message) if REFUSED.iter().any(|text| message.contains(text)) => {}
            Err(message) => failures.push(format!("{}: {code}\n    is wrong for another reason: {message}", sample.at)),
            Ok(_) => failures.push(format!("{}: {code}\n    works now", sample.at)),
        }
    }
    assert!(count > 0 && failures.is_empty(), "{} of {count}\n{}", failures.len(), failures.join("\n"));
}
