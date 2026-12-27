use std::collections::HashMap;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::next::syntax::{Declaration, Name};
use loom_compiler::next::{self, is_converted, table};

use crate::app::App;
use crate::old::read::read;
use crate::old::tree::{Component, Expr, ExprKind, File, Function, Item, State, ViewCall, Word};
use crate::write::names::is_name;
use crate::write::types::{capital, own_view};

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub name: String,
    pub text: String,
    pub is_shared: bool,
}

impl Page {
    pub fn imports(&self) -> Vec<String> {
        if is_converted(&self.text) {
            let imports = next::parser::parse(&self.text, 0).0.imports;
            return imports.into_iter().map(|import| import.path).collect();
        }
        let items = read(&self.text, 0).map(|tree| tree.items).unwrap_or_default();
        let imports = items.into_iter().filter_map(|item| match item {
            Item::Import { path, .. } => Some(path.text),
            _ => None,
        });
        imports.collect()
    }
}

pub struct Source {
    pub name: String,
    pub text: String,
    pub tree: File,
    pub is_shared: bool,
    pub converted: Option<next::syntax::File>,
    pub mistake: Option<(u32, String)>,
    pub imports: Vec<(Option<String>, usize)>,
    pub missing: Vec<String>,
}

pub struct Project {
    pub sources: Vec<Source>,
    pub libraries: Libraries,
    pub app: Option<App>,
}

impl Project {
    pub fn new(pages: Vec<Page>, libraries: &[String], app: Option<App>) -> Result<Project, String> {
        let mut all = Libraries::standard();
        for text in libraries {
            all.declare(Library::from_json(text)?);
        }
        let places: HashMap<String, usize> = pages.iter().enumerate().map(|(i, page)| (page.name.clone(), i)).collect();
        let sources = pages.into_iter().enumerate().map(|(i, page)| {
            let converted = is_converted(&page.text).then(|| next::parser::parse(&page.text, i as u32).0);
            let read = if converted.is_some() { Ok(File::default()) } else { read(&page.text, i as u32) };
            let (mut tree, mistake) = match read {
                Ok(tree) => (tree, None),
                Err(e) => (File::default(), Some((e.line.max(1), e.message))),
            };
            let constants = converted.iter().flat_map(|tree| &tree.declarations).filter_map(|declaration| {
                let Declaration::Constant(constant) = declaration else { return None };
                let first = Expr { kind: ExprKind::Nil, place: constant.place };
                let (name, place) = (constant.name.clone(), constant.place);
                Some(Item::State(State { word: Word::Let, name, ty: None, first, source: None, place }))
            });
            tree.items.extend(constants);
            let mut source = Source {
                name: page.name,
                text: page.text,
                tree,
                is_shared: page.is_shared,
                converted,
                mistake,
                imports: Vec::new(),
                missing: Vec::new(),
            };
            let old = source.tree.items.iter().filter_map(|item| match item {
                Item::Import { path, alias, .. } => Some((path.text.clone(), alias)),
                _ => None,
            });
            let new = source.converted.iter().flat_map(|tree| &tree.imports);
            for (path, alias) in old.chain(new.map(|import| (import.path.clone(), &import.alias))) {
                match places.get(&beside(&source.name, &path)) {
                    Some(file) => source.imports.push((alias.as_ref().map(|name| name.text.clone()), *file)),
                    None => source.missing.push(path),
                }
            }
            source
        });
        Ok(Project { sources: sources.collect(), libraries: all, app })
    }

    pub fn is_apps(&self, file: usize, name: &str) -> Option<bool> {
        self.app.as_ref().map(|app| app.has(&self.sources[file].name, name))
    }

    pub fn seen(&self, file: usize) -> impl Iterator<Item = usize> {
        let source = &self.sources[file];
        let plain = source.imports.iter().filter(|(alias, _)| alias.is_none()).map(|(_, file)| *file);
        let shared = self.sources.iter().enumerate().filter(|(_, other)| other.is_shared).map(|(i, _)| i);
        std::iter::once(file).chain(plain).chain(shared)
    }

    pub fn reached(&self, file: usize) -> Vec<usize> {
        let shared = self.sources.iter().enumerate().filter(|(_, other)| other.is_shared).map(|(i, _)| i);
        let mut found: Vec<usize> = std::iter::once(file).chain(shared).collect();
        let mut next = 0;
        while let Some(&at) = found.get(next) {
            for (_, imported) in &self.sources[at].imports {
                if !found.contains(imported) {
                    found.push(*imported);
                }
            }
            next += 1;
        }
        found
    }

    pub fn alias(&self, file: usize, name: &str) -> Option<usize> {
        let found = self.sources[file].imports.iter().find(|(alias, _)| alias.as_deref() == Some(name));
        found.map(|(_, file)| *file)
    }

    pub fn component(&self, file: usize, name: &str) -> Option<(usize, &Component)> {
        self.seen(file).find_map(|at| {
            self.sources[at].tree.items.iter().find_map(|item| match item {
                Item::Component(component) if component.name.text == name => Some((at, component)),
                _ => None,
            })
        })
    }

    pub fn function(&self, file: usize, name: &str) -> Option<(usize, &Function)> {
        self.seen(file).find_map(|at| {
            self.sources[at].tree.items.iter().find_map(|item| match item {
                Item::Function(function) if function.name.text == name => Some((at, function)),
                _ => None,
            })
        })
    }

    pub fn state(&self, file: usize, name: &str) -> Option<(usize, &State)> {
        self.seen(file).find_map(|at| {
            self.sources[at].tree.items.iter().find_map(|item| match item {
                Item::State(state) if state.name.text == name => Some((at, state)),
                _ => None,
            })
        })
    }

    fn converted(&self, file: usize) -> impl Iterator<Item = (usize, &Declaration)> {
        self.seen(file).flat_map(|at| {
            let declarations = self.sources[at].converted.iter().flat_map(|tree| &tree.declarations);
            declarations.map(move |declaration| (at, declaration))
        })
    }

    pub fn converted_component(&self, file: usize, name: &str) -> Option<(usize, &next::syntax::Component)> {
        self.converted(file).find_map(|(at, declaration)| match declaration {
            Declaration::Component(component) if component.name.text == name => Some((at, component)),
            _ => None,
        })
    }

    pub fn converted_view(&self, file: usize, call: &ViewCall) -> Option<(usize, &next::syntax::Component)> {
        let name = call.name.text.as_str();
        let own = own_view(name);
        if let Some(alias) = &call.file {
            return self.converted_component(self.alias(file, &alias.text)?, &own);
        }
        if own == name {
            return self.converted_component(file, name);
        }
        let is_language = |label: &str| {
            let forms = table::view(name).into_iter().flat_map(|view| view.forms);
            forms.flat_map(|form| form.arguments).any(|argument| argument.name == label)
        };
        self.converted_component(file, &own).filter(|(_, component)| {
            let has = |label: &str| component.parameters.iter().any(|parameter| parameter.name.text == label);
            let mut labels = call.arguments.iter().filter_map(|argument| argument.label.as_ref());
            labels.clone().all(|label| has(&label.text)) && labels.any(|label| !is_language(&label.text))
        })
    }

    pub fn converted_function(&self, file: usize, name: &str) -> Option<(usize, &next::syntax::Function)> {
        let own = format!("own{}", capital(name));
        let kept = format!("{name}Value");
        let found = |name: &str| {
            self.converted(file).find_map(|(at, declaration)| match declaration {
                Declaration::Function(function) if function.name.text == name => Some((at, function)),
                _ => None,
            })
        };
        found(name).or_else(|| found(&own)).or_else(|| found(&kept).filter(|_| !is_name(name)))
    }

    pub fn converted_from(&self, file: usize, path: &[Name]) -> Option<(usize, &next::syntax::Function)> {
        match path {
            [name] => self.converted_function(file, &name.text),
            [alias, name] => self.converted_function(self.alias(file, &alias.text)?, &name.text),
            _ => None,
        }
    }

    pub fn pages_state(&self, name: &str) -> Option<(usize, &State)> {
        let pages = self.sources.iter().enumerate().filter(|(_, source)| !source.is_shared);
        pages.flat_map(|(at, source)| source.tree.items.iter().map(move |item| (at, item))).find_map(|(at, item)| {
            match item {
                Item::State(state) if state.name.text == name => Some((at, state)),
                _ => None,
            }
        })
    }

    pub fn line(&self, file: usize, at: u32) -> u32 {
        self.sources[file].line(at)
    }
}

impl Source {
    pub fn line(&self, at: u32) -> u32 {
        let end = (at as usize).min(self.text.len());
        1 + self.text.as_bytes()[..end].iter().filter(|b| **b == b'\n').count() as u32
    }
}

pub fn beside(from: &str, path: &str) -> String {
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name),
        }
    }
    parts.join("/")
}
