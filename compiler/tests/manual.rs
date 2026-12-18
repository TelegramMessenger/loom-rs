use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};

const FRAGMENT: &str = "<!-- fragment -->";

fn manual() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../manual")
}

fn files(folder: &Path, extension: &str, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            files(&path, extension, found);
        } else if path.extension().is_some_and(|e| e == extension) {
            found.push(path);
        }
    }
}

fn pages() -> Vec<PathBuf> {
    let mut found = Vec::new();
    files(&manual(), "md", &mut found);
    found
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

fn name(path: &Path) -> String {
    path.strip_prefix(manual()).unwrap_or(path).display().to_string()
}

fn compile_errors(source: &str) -> Vec<String> {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: true, pixels: false };
    match compile(source, &options) {
        Ok(compiled) => {
            compiled.warnings.iter().map(|w| format!("warning {}:{}: {}", w.line, w.column, w.message)).collect()
        }
        Err(error) => vec![format!("error {}:{}: {}", error.line, error.column, error.message)],
    }
}

fn samples(page: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = page.lines().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i] != "```loom" {
            i += 1;
            continue;
        }
        let fragment = lines[..i].iter().rev().find(|l| !l.trim().is_empty()) == Some(&FRAGMENT);
        let mut end = i + 1;
        while end < lines.len() && !lines[end].starts_with("```") {
            end += 1;
        }
        if !fragment {
            found.push((i + 1, lines[i + 1..end].join("\n")));
        }
        i = end + 1;
    }
    found
}

#[test]
fn every_sample_compiles_without_warnings() {
    let mut failures = Vec::new();
    let mut count = 0;
    for path in pages() {
        for (line, source) in samples(&text(&path)) {
            count += 1;
            for error in compile_errors(&source) {
                failures.push(format!("{}:{line}: {error}", name(&path)));
            }
        }
    }
    let mut examples = Vec::new();
    files(&manual().join("examples"), "loom", &mut examples);
    for path in &examples {
        count += 1;
        for error in compile_errors(&text(path)) {
            failures.push(format!("{}: {error}", name(path)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(count > 100, "only {count} samples");
    assert!(examples.len() >= 5, "only {} examples", examples.len());
}

fn frontmatter_pin(page: &str) -> Option<(&str, &str)> {
    let header = page.strip_prefix("---\n")?.split("\n---\n").next()?;
    let field = |name: &str| header.lines().find_map(|l| l.trim().strip_prefix(name)).map(str::trim);
    Some((field("verified:")?, field("sources:")?))
}

fn comment_pin(page: &str) -> Option<(&str, &str)> {
    let inner = page.lines().next()?.strip_prefix("<!-- verified=")?.strip_suffix(" -->")?;
    inner.split_once(" sources=")
}

fn pin(page: &str) -> Option<(&str, Vec<&str>)> {
    let (commit, sources) = comment_pin(page).or_else(|| frontmatter_pin(page))?;
    let hex = commit.len() >= 7 && commit.chars().all(|c| c.is_ascii_hexdigit());
    hex.then(|| (commit, sources.split(' ').collect()))
}

#[test]
fn every_page_names_the_commit_and_the_sources_it_was_checked_against() {
    let root = manual().join("..");
    let mut failures = Vec::new();
    for path in pages() {
        match pin(&text(&path)) {
            None => failures.push(format!("{}: no pin on the first line", name(&path))),
            Some((_, sources)) => {
                for source in sources {
                    if !root.join(source).exists() {
                        failures.push(format!("{}: {source} doesn't exist", name(&path)));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

fn anchors(page: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut fenced = false;
    for line in page.lines() {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if !fenced && line.starts_with('#') {
            found.insert(slug(line.trim_start_matches('#')));
        }
    }
    found
}

fn without_code(page: &str) -> String {
    let mut kept = String::new();
    let mut fenced = false;
    for line in page.lines() {
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let mut quoted = false;
        for c in line.chars() {
            if c == '`' {
                quoted = !quoted;
            } else if !quoted {
                kept.push(c);
            }
        }
        kept.push('\n');
    }
    kept
}

fn links(page: &str) -> Vec<String> {
    let text = without_code(page);
    let mut found = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("](") {
        rest = &rest[start + 2..];
        if let Some(end) = rest.find(')') {
            found.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
    }
    found
}

#[test]
fn every_link_in_the_manual_resolves() {
    let mut failures = Vec::new();
    for path in pages() {
        let page = text(&path);
        for link in links(&page) {
            if link.starts_with("http://") || link.starts_with("https://") {
                continue;
            }
            let (file, anchor) = link.split_once('#').unwrap_or((&link, ""));
            let target = if file.is_empty() { path.clone() } else { path.parent().unwrap().join(file) };
            if !target.exists() {
                failures.push(format!("{}: {link}", name(&path)));
                continue;
            }
            if !anchor.is_empty()
                && target.extension().is_some_and(|e| e == "md")
                && !anchors(&text(&target)).contains(anchor)
            {
                failures.push(format!("{}: {link}", name(&path)));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
