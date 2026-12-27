use std::path::PathBuf;

use loom_page::Document;

use crate::told::{difference, sizes};

pub const CASE: &str = "== ";
pub const AT_MOST: &str = "at most ";

pub fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/output/answers")
}

pub fn case(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cases_of(file: &str) -> Vec<(String, String)> {
    let mut cases: Vec<(String, String)> = Vec::new();
    for line in file.lines().filter(|line| !line.is_empty()) {
        match (line.strip_prefix(CASE), cases.last_mut()) {
            (Some(case), _) => cases.push((case.to_owned(), String::new())),
            (None, Some((_, answer))) => *answer += &format!("{line}\n"),
            (None, None) => panic!("{line} is the answer of no case"),
        }
    }
    cases
}

fn larger(document: &Document, most: &str) -> Option<String> {
    let mut parts = most.strip_prefix(AT_MOST).unwrap().split(", ");
    let larger = sizes(document).into_iter().find_map(|(what, count)| {
        let (most, of) = parts.next().unwrap().split_once(' ').unwrap();
        assert_eq!(of, what);
        (count > most.parse().unwrap()).then(|| format!("it has {count} {what}, where the old page has {most}"))
    });
    assert!(parts.next().is_none(), "{most}");
    larger
}

pub struct Kept {
    test: String,
    left: Vec<(String, String)>,
}

impl Kept {
    pub fn of(test: &str) -> Kept {
        let path = folder().join(test).with_extension("txt");
        let file = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Kept { test: test.to_owned(), left: cases_of(&file) }
    }

    pub fn answer(&mut self, name: &str) -> Option<String> {
        let name = case(name);
        let at = self.left.iter().position(|(case, _)| *case == name)?;
        Some(self.left.remove(at).1)
    }

    pub fn unlike(&mut self, case: &str, found: &str) -> Option<String> {
        match self.answer(case) {
            Some(answer) => difference(case, found, &answer),
            None => Some(format!("{}.txt has no answer for {case}, which gives\n{found}", self.test)),
        }
    }

    pub fn unlike_or_larger(&mut self, case: &str, document: &Document, found: &str) -> Option<String> {
        let Some(answer) = self.answer(case) else {
            return Some(format!("{}.txt has no answer for {case}, which gives\n{found}", self.test));
        };
        let (most, answer) = answer.split_once('\n').unwrap();
        let larger = || larger(document, most).map(|larger| format!("{case}: {larger}"));
        difference(case, found, answer).or_else(larger)
    }

    pub fn same(&mut self, case: &str, found: &str) {
        none_of([self.unlike(case, found)]);
    }

    pub fn same_and_no_larger(&mut self, case: &str, document: &Document, found: &str) {
        none_of([self.unlike_or_larger(case, document, found)]);
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let left: Vec<&str> = self.left.iter().map(|(case, _)| &**case).collect();
            assert!(left.is_empty(), "{}.txt has answers that no page asks for: {left:#?}", self.test);
        }
    }
}

pub fn none_of(differences: impl IntoIterator<Item = Option<String>>) {
    let found: Vec<String> = differences.into_iter().flatten().collect();
    assert!(found.is_empty(), "{} differ\n{}", found.len(), found.join("\n"));
}
