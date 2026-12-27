use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

use loom_compiler::ModuleSource;
use loom_compiler::next::check::check;
use loom_compiler::next::files::Files;
use loom_compiler::next::mistake::Mistake;
use loom_compiler::next::{Options, compile_or_tell_all};

use crate::report::{Level, Note};

pub struct Page<'a> {
    pub name: &'a str,
    pub text: &'a str,
    pub component: Option<&'a str>,
}

pub const UNSAID: &str = "a type that nothing says";
pub const SENDS_ITSELF: &str = "an event that sends itself";
const REASON: &str = "something the new compiler refuses";

pub fn verify(pages: &[Page], shared: Option<&str>, known: &[Note]) -> Vec<Note> {
    let source = |name: &str| {
        let page = pages.iter().find(|page| page.name == name)?;
        Some(ModuleSource { id: name.into(), text: page.text.into() })
    };
    let common = shared.and_then(source);
    let mut found = BTreeSet::new();
    for page in pages {
        let Some(component) = page.component else { continue };
        let resolver = |path: &str, from: Option<&str>| {
            let id = crate::project::beside(from.unwrap_or(page.name), path);
            source(&id).ok_or_else(|| format!("There is no {id}"))
        };
        let shared = common.as_ref().filter(|_| shared != Some(page.name));
        let options = Options {
            component: Some(component),
            shared,
            resolver: Some(&resolver),
            id: Some(page.name),
            root: None,
            lints: false,
        };
        let told = catch_unwind(AssertUnwindSafe(|| {
            let mut mistakes = Vec::new();
            let files = Files::load(page.text, &options, &mut mistakes);
            if mistakes.is_empty() {
                check(&files, Some(component), &mut mistakes);
            }
            if !mistakes.iter().any(Mistake::is_error) {
                return refused(page, &options);
            }
            mistakes.iter().filter(|mistake| is_told(mistake)).map(|mistake| told(&files, mistake)).collect::<Vec<_>>()
        }));
        match told {
            Ok(told) => found.extend(told),
            Err(_) => {
                found.insert((page.name.to_owned(), 0, "the new compiler stops while it checks this page".to_owned()));
            }
        }
    }
    let note = |(file, line, what): (String, u32, String)| {
        let what = if line == 0 { what } else { format!("line {line} of the new page: {what}") };
        Note { file, line: 1, level: Level::Ask, reason: REASON, what }
    };
    found.into_iter().filter(|(file, _, what)| !is_known(known, file, what)).map(note).collect()
}

fn is_known(notes: &[Note], file: &str, what: &str) -> bool {
    let of_file = |note: &&Note| note.file == file && note.level == Level::Ask;
    let is_unsure = ["[?]", "something unknown", "Nothing says which type", "doesn't say here which type"];
    if is_unsure.iter().any(|text| what.contains(text))
        && notes.iter().filter(of_file).any(|note| note.reason == UNSAID)
    {
        return true;
    }
    if let Some((modifier, _)) =
        what.split_once("` takes ").and_then(|(before, rest)| Some((before.rsplit_once('`')?.1, rest)))
        && modifier.starts_with('.')
        && notes.iter().filter(of_file).any(|note| note.what.starts_with(modifier))
    {
        return true;
    }
    if let Some((modifier, _)) = what.split_once("` doesn't go on `")
        && notes.iter().filter(of_file).any(|note| note.what.contains(modifier.trim_start_matches('`')))
    {
        return true;
    }
    if what.contains("too much for one place") && notes.iter().filter(of_file).any(|note| note.reason == SENDS_ITSELF) {
        return true;
    }
    if what.contains("takes a paint, not a string")
        && notes.iter().filter(of_file).any(|note| note.reason == "a color made from a text")
    {
        return true;
    }
    let is_missing = ["There is no `", "` has no `", "isn't in the language"].iter().any(|text| what.contains(text));
    let main = what.split(" (").next().unwrap_or(what);
    let Some(name) = main.split('`').skip(1).step_by(2).last() else { return false };
    let name = name.trim_matches(['.', ':']);
    let name = name.rsplit('.').next().unwrap_or(name);
    let is_word = |text: &str| text.split(|c: char| !c.is_alphanumeric()).any(|word| word == name);
    is_missing && notes.iter().filter(of_file).any(|note| is_word(&note.what))
}

pub fn is_checked() -> bool {
    let page = "component One { Text(\"One\") }\n";
    let mut mistakes = Vec::new();
    let files = Files::load(page, &Options { component: Some("One"), ..Options::default() }, &mut mistakes);
    check(&files, Some("One"), &mut mistakes);
    mistakes.is_empty()
}

fn refused(page: &Page, options: &Options) -> Vec<(String, u32, String)> {
    let errors = compile_or_tell_all(page.text, options).err().unwrap_or_default();
    let is_for_now = |text: &str| text.contains("can't be compiled");
    let mut told = Vec::new();
    for error in errors.into_iter().filter(|error| !is_for_now(&error.message)) {
        told.push((error.file.unwrap_or_else(|| page.name.to_owned()), error.line, error.message));
    }
    told
}

fn is_told(mistake: &Mistake) -> bool {
    let is_named = mistake.message.contains("`unknown`")
        || mistake.message.contains("can't be checked yet")
        || mistake.message.starts_with("Nobody can fill");
    mistake.is_error() && !is_named
}

fn told(files: &Files, mistake: &Mistake) -> (String, u32, String) {
    let (line, _) = files.line_and_column(mistake.place);
    let mut what = mistake.message.clone();
    if let Some(help) = &mistake.help {
        what += &format!(" ({help})");
    }
    (files.id(mistake.place.file).to_owned(), line, what)
}
