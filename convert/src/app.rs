use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub struct App {
    texts: BTreeSet<String>,
    files: Vec<BTreeSet<String>>,
    pages: Vec<(String, usize)>,
    classes: BTreeMap<String, Class>,
}

#[derive(Clone, Debug, Default)]
struct Class {
    files: BTreeSet<usize>,
    bases: BTreeSet<String>,
}

fn words(code: &str) -> impl Iterator<Item = &str> {
    code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|word| !word.is_empty())
}

fn is_a_type(before: &str, after: &str) -> bool {
    let next = after.trim_start();
    let has_a_name_after = next.len() < after.len() && next.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    let word = words(next).next().unwrap_or_default();
    let is_keyword = matches!(word, "is" | "as" | "in" | "and" | "or" | "switch" | "when" | "with");
    let is_made = before.trim_end().ends_with("new") && before.ends_with(' ');
    (has_a_name_after && !is_keyword) || is_made || before.ends_with('<') || after.starts_with('<')
}

fn members(code: &str) -> BTreeSet<String> {
    let start = code.as_ptr() as usize;
    let names = words(code).filter(|word| word.starts_with(|c: char| c.is_ascii_uppercase()));
    let is_member = |name: &&str| {
        let at = name.as_ptr() as usize - start;
        !is_a_type(&code[..at], &code[at + name.len()..])
    };
    names.filter(is_member).map(str::to_owned).collect()
}

fn classes(code: &str) -> Vec<(String, BTreeSet<String>)> {
    let is_after_a_word = |before: &str| !before.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let starts = code.match_indices("class ").filter(|(at, _)| is_after_a_word(&code[..*at]));
    let one = |(at, word): (usize, &str)| {
        let head = code[at + word.len()..].split(['{', ';', '"']).next().unwrap_or_default();
        let (name, bases) = head.split_once(':').unwrap_or((head, ""));
        let name = words(name).next().filter(|name| is_name(name))?;
        Some((name.to_owned(), words(bases).map(str::to_owned).collect()))
    };
    starts.filter_map(one).collect()
}

fn is_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn capital(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map(|first| first.to_ascii_uppercase().to_string() + letters.as_str()).unwrap_or_default()
}

impl App {
    pub fn read(&mut self, code: &str) {
        for line in code.lines() {
            self.texts.extend(line.split('"').skip(1).step_by(2).filter(|text| is_name(text)).map(str::to_owned));
        }
        let file = self.files.len();
        self.files.push(members(code));
        for (name, bases) in classes(code) {
            let class = self.classes.entry(name).or_default();
            class.files.insert(file);
            class.bases.extend(bases);
        }
        let named = code.split("LoomPage(\"").skip(1).filter_map(|rest| rest.split('"').next());
        self.pages.extend(named.map(|page| (page.replace('\\', "/"), file)));
    }

    pub fn has(&self, page: &str, name: &str) -> bool {
        let is_of = |path: &str| page.strip_suffix(path).is_some_and(|rest| rest.is_empty() || rest.ends_with('/'));
        let in_a_text = self.texts.contains(name);
        let name = &capital(name);
        in_a_text
            || self.pages.iter().filter(|(path, _)| is_of(path)).any(|(_, file)| self.is_in_a_class_of(*file, name))
    }

    fn is_in_a_class_of(&self, file: usize, name: &str) -> bool {
        let mut waiting = vec![file];
        let mut seen = BTreeSet::new();
        while let Some(file) = waiting.pop() {
            if !seen.insert(file) {
                continue;
            }
            if self.files[file].contains(name) {
                return true;
            }
            for class in self.classes.values().filter(|class| class.files.contains(&file)) {
                let bases = class.bases.iter().filter_map(|base| self.classes.get(base));
                waiting.extend(class.files.iter().chain(bases.flat_map(|base| &base.files)));
            }
        }
        false
    }
}
