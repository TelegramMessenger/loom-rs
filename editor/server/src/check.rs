use std::path::{Path, PathBuf};

use loom_compiler::next::check::look;
use loom_compiler::next::files::{File, Files as Loaded};
use loom_compiler::next::place::Place;
use loom_compiler::next::{self, is_converted};
use loom_compiler::{CompileError, ModuleSource, Options, Prelude, compile, parse, syntax_errors, utf16_column};

use crate::names::Names;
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

fn mistake(path: &Path, source: &str, error: &CompileError, warning: bool) -> Mistake {
    let line = error.line.saturating_sub(1) as usize;
    let text = source.split('\n').nth(line).unwrap_or_default().trim_end_matches('\r');
    let start = utf16_column(text, error.column);
    let rest: Vec<char> = text.chars().skip(text.encode_utf16().take(start).filter(|u| !is_low(*u)).count()).collect();
    let word = rest.iter().take_while(|c| c.is_alphanumeric() || **c == '_').map(|c| c.len_utf16()).sum::<usize>();
    let end = start + if word == 0 { rest.first().map_or(1, |c| c.len_utf16()) } else { word };
    let (start, end) = ((line, start), (line, end));
    Mistake { path: path.to_path_buf(), start, end, warning, message: error.message.clone(), notes: Vec::new() }
}

fn is_low(unit: u16) -> bool {
    (0xdc00..0xe000).contains(&unit)
}

pub fn check(files: &Files, project: &Project, page: &Path, source: &str) -> Vec<Mistake> {
    let is_prelude = project.prelude.as_deref().is_some_and(|p| key(p) == key(page));
    if is_converted(source) {
        return check_converted(files, project, page, source, !is_prelude);
    }
    let errors = syntax_errors(source, is_prelude);
    if !errors.is_empty() {
        return errors.iter().map(|e| mistake(page, source, e, false)).collect();
    }
    if is_prelude || is_module(source) {
        return Vec::new();
    }
    let prelude = project.prelude.as_ref().and_then(|path| files.read(path).map(|text| (path, text)));
    let mut parsed = None;
    if let Some((path, text)) = &prelude {
        match Prelude::parse(text) {
            Ok(prelude) => parsed = Some(prelude),
            Err(error) => return vec![mistake(path, text, &error, false)],
        }
    }
    let libraries = project.libraries();
    let resolver = |path: &str, importer: Option<&str>| imported(files, project, page, path, importer);
    let id = page.to_string_lossy();
    let options = Options {
        prelude: parsed.as_ref(),
        libraries: &libraries,
        resolver: Some(&resolver),
        source_id: Some(&id),
        lints: true,
        pixels: project.pixels,
    };
    let located = |error: &CompileError, warning: bool| {
        if let Some((path, text)) = prelude.as_ref().filter(|_| error.in_prelude) {
            return mistake(path, text, error, warning);
        }
        let file = error.file.as_ref().map(PathBuf::from).filter(|f| key(f) != key(page));
        match file.and_then(|path| files.read(&path).map(|text| (path, text))) {
            Some((path, text)) => mistake(&path, &text, error, warning),
            None => mistake(page, source, error, warning),
        }
    };
    match compile(source, &options) {
        Ok(compiled) => compiled.warnings.iter().map(|w| located(w, true)).collect(),
        Err(error) if error.line == 0 => Vec::new(),
        Err(error) => vec![located(&error, false)],
    }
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

pub fn with_options<T>(files: &Files, project: &Project, page: &Path, f: impl FnOnce(&next::Options) -> T) -> T {
    let resolver = |path: &str, importer: Option<&str>| imported(files, project, page, path, importer);
    let prelude = project.prelude.as_ref().filter(|path| key(path) != key(page));
    let shared = prelude
        .and_then(|path| files.read(path).map(|text| ModuleSource { id: path.to_string_lossy().into_owned(), text }));
    let id = page.to_string_lossy();
    f(&next::Options { shared: shared.as_ref(), resolver: Some(&resolver), id: Some(&id), ..Default::default() })
}

fn check_converted(files: &Files, project: &Project, page: &Path, source: &str, may_be_page: bool) -> Vec<Mistake> {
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

fn is_module(source: &str) -> bool {
    let exports = Names::read(source).names.iter().any(|n| n.exported);
    exports && parse(source).is_ok_and(|file| file.roots.is_empty())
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
    fn mistakes_are_placed() {
        for right in ["Text(\"a\")", "", "state a = 1", "export func len(v) = v"] {
            assert!(checked(right, None).is_empty(), "{right}");
        }
        let page = "page.loom".to_owned();
        assert_eq!(checked("VStack {\r\n    Text(\"😀\", nothing)\r\n}", None), [(page.clone(), 1, 15, 22, false)]);
        let both = checked("state a = = 1\nText(\"a\" 1)", None);
        assert_eq!(both, [(page.clone(), 0, 10, 11, false), (page, 1, 9, 10, false)]);
    }

    #[test]
    fn mistakes_in_other_files_are_placed_there() {
        let prelude = "component Row() {\n    Text(nothing)\n}";
        assert_eq!(checked("Row()", Some(prelude)), [("prelude.loom".to_owned(), 1, 9, 16, false)]);
        assert!(checked("Text(\"a\")", Some(prelude)).is_empty());
        assert_eq!(checked("Text(\"a\")", Some("component {"))[0].0, "prelude.loom");
    }

    #[test]
    fn every_mistake_of_a_converted_page_is_placed() {
        let page = "page.loom".to_owned();
        let source = "// converted\r\ncomponent Page {\r\n    Text(\"😀\", nothing)\r\n    Txt(\"a\")\r\n}";
        let found = checked(source, None);
        assert!(found.contains(&(page.clone(), 2, 15, 22, false)), "{found:?}");
        assert!(found.contains(&(page, 3, 4, 7, false)), "{found:?}");
    }

    #[test]
    fn a_converted_page_uses_the_shared_file() {
        let shared = "// converted\ncomponent Row {\n    Text(\"a\")\n}";
        let page = "// converted\ncomponent Page {\n    Row()\n}";
        assert_eq!(checked(page, Some(shared)), []);
        let broken = checked(page, Some("// converted\ncomponent Row {\n    Txt(\"a\")\n}"));
        assert_eq!(broken, [("prelude.loom".to_owned(), 2, 4, 7, false)]);
        assert_eq!(checked(page, Some("component Row() {\n    Text(\"a\")\n}"))[0].0, "page.loom");
    }

    #[test]
    fn a_mistake_of_a_converted_page_has_its_help_and_notes() {
        let source = "// converted\ncomponent Page {\n    Text(\"a\").opacity(1).opacity(0.5)\n}";
        let found = check(&Files::default(), &Project::default(), Path::new("page.loom"), source);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].message.ends_with("\nLeave one out"), "{found:?}");
        assert_eq!((found[0].notes[0].start.0, found[0].notes[0].message.as_str()), (2, "It is set here first"));
    }
}
