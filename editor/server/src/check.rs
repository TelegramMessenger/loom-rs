use std::path::{Path, PathBuf};

use loom_compiler::ModuleSource;
use loom_compiler::next::Options;
use loom_compiler::next::check::look;
use loom_compiler::next::files::{File, Files as Loaded};
use loom_compiler::next::place::Place;

use crate::project::{Files, Project, key};

#[derive(Clone, Debug, PartialEq)]
pub struct Mistake {
    pub path: PathBuf,
    pub start: (usize, usize),
    pub end: (usize, usize),
    pub warning: bool,
    pub message: String,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub path: PathBuf,
    pub start: (usize, usize),
    pub end: (usize, usize),
    pub message: String,
}

fn imported(
    files: &Files,
    project: &Project,
    page: &Path,
    path: &str,
    importer: Option<&str>,
) -> Result<ModuleSource, String> {
    let file = files.module(project, importer.map_or(page, Path::new), path)?;
    let text = files.read(&file).ok_or_else(|| format!("{} can't be read", file.display()))?;
    Ok(ModuleSource { id: file.to_string_lossy().into_owned(), text })
}

pub fn with_options<T>(files: &Files, project: &Project, page: &Path, f: impl FnOnce(&Options) -> T) -> T {
    let resolver = |path: &str, importer: Option<&str>| imported(files, project, page, path, importer);
    let prelude = project.prelude.as_ref().filter(|path| key(path) != key(page));
    let shared = prelude
        .and_then(|path| files.read(path).map(|text| ModuleSource { id: path.to_string_lossy().into_owned(), text }));
    let id = page.to_string_lossy();
    f(&Options { shared: shared.as_ref(), resolver: Some(&resolver), id: Some(&id), ..Default::default() })
}

pub fn check(files: &Files, project: &Project, page: &Path, source: &str) -> Vec<Mistake> {
    let may_be_page = project.prelude.as_deref().is_none_or(|prelude| key(prelude) != key(page));
    let (loaded, mistakes) = with_options(files, project, page, |options| look(source, options, may_be_page));
    let shown = mistakes.into_iter().map(|mistake| {
        let (path, start, end) = located(&loaded, mistake.place);
        let message = match &mistake.help {
            Some(help) => format!("{}\n{help}", mistake.message),
            None => mistake.message.clone(),
        };
        let notes = mistake.notes.iter().map(|note| {
            let (path, start, end) = located(&loaded, note.place);
            Note { path, start, end, message: note.message.clone() }
        });
        Mistake { path, start, end, warning: !mistake.is_error(), message, notes: notes.collect() }
    });
    shown.collect()
}

fn located(files: &Loaded, place: Place) -> (PathBuf, (usize, usize), (usize, usize)) {
    let Some(file) = files.get(place.file) else { return Default::default() };
    let start = position(file, place.start);
    let end = position(file, place.end.max(place.start));
    let end = if start == end { (end.0, end.1 + 1) } else { end };
    (PathBuf::from(&file.id), start, end)
}

fn position(file: &File, offset: u32) -> (usize, usize) {
    let before = file.text.get(..offset as usize).unwrap_or(&file.text);
    let line = before.rfind('\n').map_or(0, |end| end + 1);
    (before.matches('\n').count(), before[line..].encode_utf16().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(source: &str, prelude: Option<&str>) -> Vec<(String, usize, usize, usize, bool)> {
        let mut files = Files::default();
        let path = PathBuf::from("prelude.loom");
        files.open.insert(path.clone(), prelude.unwrap_or_default().to_owned());
        let project = Project { prelude: prelude.map(|_| path), ..Project::default() };
        let found = check(&files, &project, Path::new("page.loom"), source);
        found.into_iter().map(|m| (m.path.display().to_string(), m.start.0, m.start.1, m.end.1, m.warning)).collect()
    }

    #[test]
    fn every_mistake_is_placed() {
        let page = "page.loom".to_owned();
        let source = "// converted\r\ncomponent Page {\r\n    Text(\"😀\", nothing)\r\n    Txt(\"a\")\r\n}";
        let found = checked(source, None);
        assert!(found.contains(&(page.clone(), 2, 15, 22, false)), "{found:?}");
        assert!(found.contains(&(page, 3, 4, 7, false)), "{found:?}");
    }

    #[test]
    fn a_page_needs_no_first_line_of_its_own() {
        let page = "component Page {\n    Txt(\"a\")\n}";
        assert_eq!(checked(page, None), [("page.loom".to_owned(), 1, 4, 7, false)]);
        assert_eq!(checked(&format!("// converted\n{page}"), None), [("page.loom".to_owned(), 2, 4, 7, false)]);
        assert_eq!(checked("Text(\"a\")", None)[0].1, 0);
    }

    #[test]
    fn a_page_uses_the_shared_file() {
        let shared = "// converted\ncomponent Row {\n    Text(\"a\")\n}";
        let page = "// converted\ncomponent Page {\n    Row()\n}";
        assert_eq!(checked(page, Some(shared)), []);
        let broken = checked(page, Some("// converted\ncomponent Row {\n    Txt(\"a\")\n}"));
        assert_eq!(broken, [("prelude.loom".to_owned(), 2, 4, 7, false)]);
        assert_eq!(checked(page, Some("component Row() {\n    Text(\"a\")\n}"))[0].0, "page.loom");
    }

    #[test]
    fn a_mistake_has_its_help_and_notes() {
        let source = "// converted\ncomponent Page {\n    Text(\"a\").opacity(1).opacity(0.5)\n}";
        let found = check(&Files::default(), &Project::default(), Path::new("page.loom"), source);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].message.ends_with("\nLeave one out"), "{found:?}");
        assert_eq!((found[0].notes[0].start.0, found[0].notes[0].message.as_str()), (2, "It is set here first"));
    }
}
