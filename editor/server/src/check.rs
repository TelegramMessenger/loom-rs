use std::path::{Path, PathBuf};

use loom_compiler::{CompileError, ModuleSource, Options, Prelude, compile, parse, syntax_errors, utf16_column};

use crate::names::Names;
use crate::project::{Files, Project, key};

#[derive(Clone, Debug, PartialEq)]
pub struct Mistake {
    pub path: PathBuf,
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub warning: bool,
    pub message: String,
}

fn mistake(path: &Path, source: &str, error: &CompileError, warning: bool) -> Mistake {
    let line = error.line.saturating_sub(1) as usize;
    let text = source.split('\n').nth(line).unwrap_or_default().trim_end_matches('\r');
    let start = utf16_column(text, error.column);
    let rest: Vec<char> = text.chars().skip(text.encode_utf16().take(start).filter(|u| !is_low(*u)).count()).collect();
    let word = rest.iter().take_while(|c| c.is_alphanumeric() || **c == '_').map(|c| c.len_utf16()).sum::<usize>();
    let end = start + if word == 0 { rest.first().map_or(1, |c| c.len_utf16()) } else { word };
    Mistake { path: path.to_path_buf(), line, start, end, warning, message: error.message.clone() }
}

fn is_low(unit: u16) -> bool {
    (0xdc00..0xe000).contains(&unit)
}

pub fn check(files: &Files, project: &Project, page: &Path, source: &str) -> Vec<Mistake> {
    let is_prelude = project.prelude.as_deref().is_some_and(|p| key(p) == key(page));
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
    let resolver = |path: &str, importer: Option<&str>| {
        let file = files.module(project, importer.map_or(page, Path::new), path)?;
        let text = files.read(&file).ok_or_else(|| format!("{} can't be read", file.display()))?;
        Ok(ModuleSource { id: file.to_string_lossy().into_owned(), text })
    };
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
        found.into_iter().map(|m| (m.path.display().to_string(), m.line, m.start, m.end, m.warning)).collect()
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
}
