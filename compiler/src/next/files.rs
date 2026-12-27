use super::mistake::Mistake;
use super::parser::parse;
use super::place::Place;
use super::{CONVERTED, Options, is_converted, syntax};
use crate::CompileError;
use crate::text::clusters;

const MOST_FILES: usize = 64;
const LARGEST_FILE: usize = 1 << 20;
const LARGEST_PAGE: usize = 4 << 20;

#[derive(Clone, Debug, Default)]
pub struct Files {
    pub all: Vec<File>,
    pub shared: Option<u32>,
    pub root: String,
}

#[derive(Clone, Debug, Default)]
pub struct File {
    pub id: String,
    pub text: String,
    pub tree: syntax::File,
    pub imports: Vec<Imported>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imported {
    pub alias: Option<String>,
    pub file: u32,
}

struct Loader<'a> {
    options: &'a Options<'a>,
    files: Files,
    open: Vec<u32>,
    size: usize,
}

impl Files {
    pub fn load(text: &str, options: &Options, mistakes: &mut Vec<Mistake>) -> Files {
        let id = options.id.unwrap_or_default();
        let root = options.root.map_or_else(|| folder(id).to_owned(), str::to_owned);
        let mut loader = Loader { options, files: Files { root, ..Files::default() }, open: Vec::new(), size: 0 };
        loader.read(id, text, Place::default(), mistakes);
        if let Some(shared) = options.shared {
            loader.files.shared = loader.read(&shared.id, &shared.text, Place::default(), mistakes);
        }
        loader.files
    }

    pub fn get(&self, file: u32) -> Option<&File> {
        self.all.get(file as usize)
    }

    pub fn id(&self, file: u32) -> &str {
        self.get(file).map_or("", |file| &file.id)
    }

    pub fn name(&self, file: u32) -> String {
        let parts = |path: &str| -> Vec<String> {
            path.split(['/', '\\']).filter(|part| !matches!(*part, "" | ".")).map(str::to_owned).collect()
        };
        let (all, root) = (parts(self.id(file)), parts(&self.root));
        let last = all.len().saturating_sub(1);
        let is_inside = all.starts_with(&root) && (!root.is_empty() || !is_whole(self.id(file)));
        all[if is_inside { root.len().min(last) } else { last }..].join("/")
    }

    pub fn written(&self, place: Place) -> &str {
        self.get(place.file).and_then(|f| f.text.get(place.start as usize..place.end as usize)).unwrap_or("")
    }

    pub fn line_and_column(&self, place: Place) -> (u32, u32) {
        let Some(file) = self.get(place.file) else { return (0, 0) };
        let Some(before) = file.text.get(..place.start as usize) else { return (0, 0) };
        let line = before.bytes().filter(|b| *b == b'\n').count();
        let start = before.rfind('\n').map_or(0, |n| n + 1);
        (line as u32 + 1, clusters(&before[start..]).len() as u32 + 1)
    }

    pub fn error(&self, mistake: &Mistake) -> CompileError {
        let (line, column) = self.line_and_column(mistake.place);
        let message = match &mistake.help {
            Some(help) => format!("{}. {help}", mistake.message),
            None => mistake.message.clone(),
        };
        let mut error = CompileError::new(message, line, column);
        let file = mistake.place.file;
        error.in_prelude = file != 0 && self.shared == Some(file);
        error.file = (file != 0 && !error.in_prelude).then(|| self.id(file).to_owned());
        error
    }
}

fn folder(path: &str) -> &str {
    path.rfind(['/', '\\']).map_or("", |at| &path[..at])
}

fn is_whole(path: &str) -> bool {
    path.starts_with(['/', '\\']) || path.get(1..2) == Some(":")
}

impl Loader<'_> {
    fn read(&mut self, id: &str, text: &str, from: Place, mistakes: &mut Vec<Mistake>) -> Option<u32> {
        if let Some(known) = self.files.all.iter().position(|file| file.id == id && !id.is_empty()) {
            return Some(known as u32);
        }
        self.size += text.len();
        let is_page_converted = self.files.all.first().is_some_and(|page| is_converted(&page.text));
        let problem = if is_page_converted && !is_converted(text) {
            Some(format!("`{id}` isn't converted: its first line isn't `{CONVERTED}`"))
        } else if self.files.all.len() == MOST_FILES {
            Some(format!("A page can have no more than {MOST_FILES} files"))
        } else if text.len() > LARGEST_FILE || self.size > LARGEST_PAGE {
            Some("A file can have 1 MiB, and all files of a page 4 MiB".to_owned())
        } else {
            None
        };
        if let Some(problem) = problem {
            mistakes.push(Mistake::error(from, problem));
            return None;
        }
        let number = self.files.all.len() as u32;
        let (tree, mut found) = parse(text, number);
        mistakes.append(&mut found);
        self.files.all.push(File { id: id.to_owned(), text: text.to_owned(), tree, imports: Vec::new() });
        self.open.push(number);
        self.imports(number, mistakes);
        self.open.pop();
        Some(number)
    }

    fn imports(&mut self, number: u32, mistakes: &mut Vec<Mistake>) {
        let imports = self.files.all[number as usize].tree.imports.clone();
        let id = self.files.id(number).to_owned();
        for import in imports {
            let Some(file) = self.import(&import.path, &id, import.place, mistakes) else { continue };
            if self.open.contains(&file) {
                let message = format!("`{id}` and `{}` import each other in a circle", self.files.id(file));
                mistakes.push(Mistake::error(import.place, message));
                continue;
            }
            let alias = import.alias.map(|name| name.text);
            self.files.all[number as usize].imports.push(Imported { alias, file });
        }
    }

    fn import(&mut self, path: &str, id: &str, place: Place, mistakes: &mut Vec<Mistake>) -> Option<u32> {
        let is_relative = path.starts_with("./") || path.starts_with("../");
        if !is_relative || path.contains('\\') {
            mistakes.push(Mistake::error(place, "A path starts with `./` or `../`, and uses `/`"));
            return None;
        }
        let Some(resolver) = self.options.resolver else {
            mistakes.push(Mistake::error(place, "Files can't be imported here"));
            return None;
        };
        match resolver(path, Some(id).filter(|id| !id.is_empty())) {
            Ok(source) => self.read(&source.id, &source.text, place, mistakes),
            Err(message) => {
                mistakes.push(Mistake::error(place, message));
                None
            }
        }
    }
}
