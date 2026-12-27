use std::fs;
use std::path::{Path, PathBuf};

use loom_compiler::ModuleSource;
use loom_compiler::next::check::check;
use loom_compiler::next::checked::Page;
use loom_compiler::next::files::Files;
use loom_compiler::next::mistake::Mistake;
use loom_compiler::next::{Options, show};

use crate::checked::valid;

pub struct Checked {
    pub files: Files,
    pub page: Option<Page>,
    pub mistakes: Vec<Mistake>,
}

pub fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/language")
}

pub fn example(name: &str) -> String {
    let text = fs::read_to_string(examples().join(name).with_extension("loom")).unwrap();
    text.replace("\r\n", "\n")
}

pub fn with(text: &str, component: Option<&str>, others: &[(&str, &str)]) -> Checked {
    let resolver = |path: &str, _: Option<&str>| {
        let name = path.trim_start_matches("./");
        let known = others.iter().find(|(other, _)| *other == name).map(|(_, text)| (*text).to_owned());
        let text = known.or_else(|| (name == "parts.loom").then(|| example("parts")));
        text.map(|text| ModuleSource { id: name.into(), text }).ok_or_else(|| format!("There is no {name}"))
    };
    let options = Options { component, resolver: Some(&resolver), id: Some("page.loom"), ..Options::default() };
    let mut mistakes = Vec::new();
    let files = Files::load(text, &options, &mut mistakes);
    assert_eq!(mistakes, [], "{text}");
    let page = check(&files, component, &mut mistakes);
    let checked = Checked { files, page, mistakes };
    checked.keeps_the_rules();
    checked
}

impl Checked {
    fn keeps_the_rules(&self) {
        let has_error = self.mistakes.iter().any(Mistake::is_error);
        assert_eq!(self.page.is_none(), has_error, "{}", self.told());
        for mistake in &self.mistakes {
            let notes = mistake.notes.iter().map(|note| &note.message);
            for told in [&mistake.message].into_iter().chain(&mistake.help).chain(notes) {
                assert!(!told.is_empty() && told.trim_end() == told, "{told:?} ends in nothing");
            }
            assert!(
                !mistake.message.contains('?')
                    || mistake.message.contains('`')
                    || mistake.message.starts_with("A percentage")
            );
        }
        if let Some(page) = &self.page {
            assert_eq!(valid::mistakes(page), Vec::<String>::new(), "{}", show::page(page));
        }
    }

    pub fn told(&self) -> String {
        let mut all = String::new();
        for mistake in &self.mistakes {
            let (line, column) = self.files.line_and_column(mistake.place);
            let file = if mistake.place.file == 0 { "" } else { self.files.id(mistake.place.file) };
            all += &format!("{file}{line}:{column} {:?}: {}", mistake.severity, mistake.message);
            if let Some(help) = &mistake.help {
                all += &format!(" / {help}");
            }
            for note in &mistake.notes {
                let (line, column) = self.files.line_and_column(note.place);
                all += &format!(" / {line}:{column} {}", note.message);
            }
            all.push('\n');
        }
        all
    }
}
