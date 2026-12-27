use std::collections::BTreeSet;

use crate::pages::{Page, fences, pages, read};

fn slug(heading: &str) -> String {
    let kept = heading.trim().to_lowercase();
    let kept = kept.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '));
    kept.map(|c| if c == ' ' { '-' } else { c }).collect()
}

fn without_code(text: &str) -> String {
    let mut kept = text.to_owned();
    for fence in fences(text).into_iter().rev() {
        kept.replace_range(fence.body, "");
    }
    kept
}

fn anchors(text: &str) -> BTreeSet<String> {
    let text = without_code(text);
    text.lines().filter(|line| line.starts_with('#')).map(|line| slug(line.trim_start_matches('#'))).collect()
}

fn links(text: &str) -> Vec<String> {
    let text = without_code(text);
    let plain: Vec<&str> = text.split('`').step_by(2).collect();
    let plain = plain.join("`");
    plain.split("](").skip(1).filter_map(|rest| rest.split_once(')')).map(|(link, _)| link.to_owned()).collect()
}

fn broken(page: &Page, link: &str) -> bool {
    if link.starts_with("https://") {
        return false;
    }
    let (file, anchor) = link.split_once('#').unwrap_or((link, ""));
    let target = if file.is_empty() { page.path.clone() } else { page.path.parent().unwrap().join(file) };
    !target.exists() || !anchor.is_empty() && !anchors(&read(&target)).contains(anchor)
}

#[test]
fn every_link_leads_somewhere() {
    let mut failures = Vec::new();
    for page in pages() {
        let wrong = links(&page.text).into_iter().filter(|link| broken(&page, link));
        failures.extend(wrong.map(|link| format!("{}: {link}", page.name())));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_page_can_be_reached_from_the_first() {
    let all = pages();
    let first = all.iter().find(|page| page.name() == "README.md").unwrap();
    let mut reached = BTreeSet::from([first.path.canonicalize().unwrap()]);
    let mut open = vec![first];
    while let Some(page) = open.pop() {
        for link in links(&page.text) {
            let file = link.split('#').next().unwrap();
            let Ok(target) = page.path.parent().unwrap().join(file).canonicalize() else { continue };
            let Some(next) = all.iter().find(|page| page.path.canonicalize().unwrap() == target) else { continue };
            if reached.insert(target) {
                open.push(next);
            }
        }
    }
    let lost: Vec<String> =
        all.iter().filter(|page| !reached.contains(&page.path.canonicalize().unwrap())).map(Page::name).collect();
    assert!(lost.is_empty(), "no link leads to {lost:?}");
}
