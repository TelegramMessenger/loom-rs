use std::path::PathBuf;

use loom_page::Document;

use crate::told::{difference, sizes};

const CASE: &str = "== ";
const AT_MOST: &str = "at most ";
const HOW: &str = "Write the answers with LOOM_OUTPUT_WRITE=1, on 64 and on 32 bits, and read the difference";

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/output/answers")
}

fn case(name: &str) -> String {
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

fn file_of(cases: &[(String, String)]) -> String {
    let told = |(case, answer): &(String, String)| {
        assert!(!answer.lines().any(|line| line.is_empty() || line.starts_with(CASE)), "{case}\n{answer}");
        assert!(answer.ends_with('\n'), "{case}\n{answer}");
        assert!(!answer.contains("Shape { id: "), "a number that each run gives anew in {case}\n{answer}");
        format!("{CASE}{case}\n{answer}")
    };
    cases.iter().map(told).collect::<Vec<_>>().join("\n")
}

fn at_most(document: &Document) -> String {
    let all: Vec<String> = sizes(document).iter().map(|(what, count)| format!("{count} {what}")).collect();
    format!("{AT_MOST}{}", all.join(", "))
}

fn larger(document: &Document, most: &str) -> Option<String> {
    let mut parts = most.strip_prefix(AT_MOST).unwrap().split(", ");
    let larger = sizes(document).into_iter().find_map(|(what, count)| {
        let (most, of) = parts.next().unwrap().split_once(' ').unwrap();
        assert_eq!(of, what);
        (count > most.parse().unwrap()).then(|| format!("it has {count} {what}, where its answer has {most}"))
    });
    assert!(parts.next().is_none(), "{most}");
    larger
}

fn path_of(test: &str) -> PathBuf {
    folder().join(test).with_extension("txt")
}

pub struct Kept {
    test: String,
    left: Vec<(String, String)>,
    written: Option<Vec<(String, String)>>,
}

impl Kept {
    pub fn of(test: &str) -> Kept {
        let written = std::env::var_os("LOOM_OUTPUT_WRITE").map(|_| Vec::new());
        let file = std::fs::read_to_string(path_of(test));
        let file =
            if written.is_some() { file.unwrap_or_default() } else { file.unwrap_or_else(|e| panic!("{test}: {e}")) };
        Kept { test: test.to_owned(), left: cases_of(&file), written }
    }

    pub fn answer(&mut self, name: &str, new: impl FnOnce(Option<&str>) -> String) -> Option<String> {
        let name = case(name);
        let at = self.left.iter().position(|(case, _)| *case == name);
        let kept = at.map(|at| self.left.remove(at).1);
        let Some(written) = &mut self.written else { return kept };
        assert!(written.iter().all(|(other, _)| *other != name), "{name} is there twice");
        let new = new(kept.as_deref());
        written.push((name, new.clone()));
        Some(new)
    }

    pub fn unlike(&mut self, case: &str, found: &str) -> Option<String> {
        match self.answer(case, |_| found.to_owned()) {
            Some(answer) => difference(case, found, &answer),
            None => Some(format!("{}.txt has no answer for {case}, which gives\n{found}", self.test)),
        }
    }

    pub fn unlike_or_larger(&mut self, case: &str, document: &Document, found: &str) -> Option<String> {
        let new = |kept: Option<&str>| {
            let most = kept.and_then(|kept| kept.lines().next()).filter(|most| larger(document, most).is_none());
            format!("{}\n{found}", most.map_or_else(|| at_most(document), str::to_owned))
        };
        let Some(answer) = self.answer(case, new) else {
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
        if std::thread::panicking() {
            return;
        }
        if let Some(written) = &self.written {
            std::fs::write(path_of(&self.test), file_of(written)).unwrap();
        } else {
            let left: Vec<&str> = self.left.iter().map(|(case, _)| &**case).collect();
            assert!(left.is_empty(), "{}.txt has answers that no page asks for: {left:#?}", self.test);
        }
    }
}

pub fn none_of(differences: impl IntoIterator<Item = Option<String>>) {
    let found: Vec<String> = differences.into_iter().flatten().collect();
    assert!(found.is_empty(), "{} differ. {HOW}\n{}", found.len(), found.join("\n"));
}

#[test]
fn every_file_of_answers_belongs_to_a_test() {
    let tests: String = std::fs::read_dir(folder().parent().unwrap())
        .unwrap()
        .map(|file| file.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect();
    let files = std::fs::read_dir(folder()).unwrap().map(|file| file.unwrap().path());
    let names = files.map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned());
    let of_none: Vec<String> = names
        .filter(|name| {
            !tests.contains(&format!("fn {}()", name.trim_end_matches("_on_32_bits").trim_end_matches("_on_64_bits")))
        })
        .collect();
    assert!(of_none.is_empty(), "answers of no test: {of_none:?}");
}
