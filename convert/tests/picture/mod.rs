pub mod given;
pub mod script;
pub mod shown;

use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::next::parser::parse;
use loom_compiler::next::syntax::Declaration;
use loom_compiler::{CompileError, ModuleSource, Options, Prelude, compile, next};
use loom_convert::app::App;
use loom_convert::project::{Page, Project, beside};
use loom_convert::write::{Converted, SCROLLS, convert};
use loom_page::{Document, Value};

use given::Given;
use script::Script;
use shown::Shown;

pub struct Pages {
    pub old: BTreeMap<String, String>,
    pub new: Converted,
    pub shared: Option<String>,
    pub libraries: Libraries,
}

#[derive(Debug)]
pub enum Outcome {
    Same,
    NotOld(String),
    NotNew(String),
    Stopped(String),
    Differs(String),
}

type Step<'a> = (String, Box<dyn Fn(&mut Shown) -> Result<(), String> + 'a>);

impl Pages {
    pub fn new(pages: Vec<(String, String)>, shared: Option<&str>, manifests: &[String], app: Option<App>) -> Pages {
        let mut libraries = Libraries::standard();
        for manifest in manifests {
            libraries.declare(Library::from_json(manifest).unwrap());
        }
        let old: BTreeMap<_, _> = pages.iter().cloned().collect();
        let page = |(name, text): (String, String)| Page { is_shared: shared == Some(&name), name, text };
        let project = Project::new(pages.into_iter().map(page).collect(), manifests, app).unwrap();
        Pages { old, new: convert(&project, None), shared: shared.map(str::to_owned), libraries }
    }

    pub fn finish(&mut self, name: &str, text: String) {
        self.new.pages.retain(|(known, _)| known != name);
        self.new.pages.push((name.to_owned(), text));
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        let is_shared = |name: &&str| self.shared.as_deref() == Some(*name);
        self.old.keys().map(String::as_str).filter(move |name| !is_shared(name))
    }

    fn old(&self, name: &str) -> Result<Document, CompileError> {
        let resolver = |path: &str, from: Option<&str>| {
            let id = beside(from.unwrap_or(name), path);
            let text = self.old.get(&id).cloned().ok_or_else(|| format!("There is no {id}"))?;
            Ok(ModuleSource { id, text })
        };
        let prelude = self.shared.as_ref().map(|name| Prelude::parse(&self.old[name])).transpose()?;
        let options = Options {
            prelude: prelude.as_ref(),
            libraries: &self.libraries,
            resolver: Some(&resolver),
            source_id: Some(name),
            lints: false,
            pixels: false,
        };
        Ok(compile(&self.old[name], &options)?.document)
    }

    fn new_text(&self, name: &str) -> Option<ModuleSource> {
        let (id, text) = self.new.pages.iter().find(|(known, _)| known == name)?;
        Some(ModuleSource { id: id.clone(), text: text.clone() })
    }

    fn converted(&self, name: &str) -> Result<Document, CompileError> {
        let resolver = |path: &str, from: Option<&str>| {
            let id = beside(from.unwrap_or(name), path);
            self.new_text(&id).ok_or_else(|| format!("There is no {id}"))
        };
        let shared = self.shared.as_ref().and_then(|name| self.new_text(name));
        let options = next::Options {
            component: self.new.components.get(name).map(String::as_str),
            shared: shared.as_ref(),
            resolver: Some(&resolver),
            id: Some(name),
            ..Default::default()
        };
        let Some(page) = self.new_text(name) else { return Err(CompileError::new("It isn't converted", 1, 1)) };
        Ok(next::compile(&page.text, &options)?.document)
    }

    fn filled(&self, name: &str) -> Vec<Vec<(String, Value)>> {
        let texts = [Some(name), self.shared.as_deref()].into_iter().flatten().filter_map(|name| self.new_text(name));
        let files: Vec<_> = texts.map(|page| parse(&page.text, 0).0).collect();
        let named = self.new.components.get(name);
        let component = files.first().and_then(|file| {
            file.declarations.iter().find_map(|declaration| match declaration {
                Declaration::Component(it) if Some(&it.name.text) == named => Some(it),
                _ => None,
            })
        });
        let parameters = component.map(|it| it.parameters.as_slice()).unwrap_or_default();
        let round = |round| {
            let given = Given { files: files.iter().collect(), round };
            parameters.iter().filter_map(|it| Some((it.name.text.clone(), given.value(it)?))).collect()
        };
        (0..3).map(round).filter(|states: &Vec<_>| !states.is_empty()).collect()
    }

    pub fn compare(&self, name: &str, script: Option<&Script>) -> Outcome {
        let old = match self.old(name) {
            Ok(document) => document,
            Err(error) => return Outcome::NotOld(error.to_string()),
        };
        let new = match catch_unwind(AssertUnwindSafe(|| self.converted(name))) {
            Ok(Ok(document)) => document,
            Ok(Err(error)) => return Outcome::NotNew(error.to_string()),
            Err(_) => return Outcome::Stopped("the new compiler stops".into()),
        };
        let is_near = |file: &str| file == name || self.shared.as_deref() == Some(file);
        let has_scrolling = !self.new.notes.iter().any(|note| note.reason == SCROLLS && is_near(&note.file));
        let both = Opened { old, new, has_scrolling, filled: self.filled(name) };
        let shown = catch_unwind(AssertUnwindSafe(|| match script {
            Some(script) => played(both, script),
            None => tried(both),
        }));
        match shown {
            Ok(Ok(())) => Outcome::Same,
            Ok(Err(difference)) => Outcome::Differs(difference),
            Err(_) => Outcome::Stopped("the engine stops".into()),
        }
    }
}

struct Opened {
    new: Document,
    old: Document,
    has_scrolling: bool,
    filled: Vec<Vec<(String, Value)>>,
}

struct Both {
    new: Shown,
    old: Shown,
    has_scrolling: bool,
}

impl Both {
    fn open(pages: Opened, returns: &HashMap<String, Value>, size: (f64, f64)) -> Both {
        let Opened { old, new, has_scrolling, .. } = pages;
        let needed = new.extra.iter().flat_map(|extra| &extra.needed);
        let first = needed.filter_map(|slot| {
            let name = &new.state[*slot as usize].name;
            let was = old.state.iter().find(|state| state.name == *name)?;
            Some((name.to_string(), was.initial.clone()))
        });
        let first: Vec<_> = first.collect();
        let (new, old) = (Shown::open(new, &first, returns, size), Shown::open(old, &[], returns, size));
        Both { new, old, has_scrolling }
    }

    fn compare(&mut self, after: &str) -> Result<(), String> {
        let shown = [self.new.told(self.has_scrolling), self.old.told(self.has_scrolling)];
        same("entry", after, shown)?;
        same("what a screen reader hears", after, [self.new.spoken(), self.old.spoken()])?;
        same("a stop of the Tab key", after, [self.new.stops(), self.old.stops()])?;
        let (new, old) = (self.new.did(), self.old.did());
        if new == old { Ok(()) } else { Err(format!("{after}: the app hears\n  new {new:?}\n  old {old:?}")) }
    }

    fn step(&mut self, (what, run): &Step) -> Result<(), String> {
        match (run(&mut self.new), run(&mut self.old)) {
            (Err(new), Ok(())) => return Err(format!("{what}: the new page has {new}")),
            (Ok(()), Err(old)) => return Err(format!("{what}: only the old page has {old}")),
            _ => {}
        }
        self.compare(what)
    }
}

fn same(what: &str, after: &str, [new, old]: [Vec<String>; 2]) -> Result<(), String> {
    let Some(at) = (0..new.len().max(old.len())).find(|&at| new.get(at) != old.get(at)) else { return Ok(()) };
    let (new, old) = (new.get(at).map_or("nothing", |s| s), old.get(at).map_or("nothing", |s| s));
    Err(format!("{after}: {what} {at} is\n{}", unlike(new, old)))
}

fn unlike(new: &str, old: &str) -> String {
    let (new, old): (Vec<char>, Vec<char>) = (new.chars().collect(), old.chars().collect());
    let at = new.iter().zip(&old).take_while(|(a, b)| a == b).count().saturating_sub(60);
    let part = |text: &[char]| text.iter().skip(at).take(260).collect::<String>();
    format!("  new …{}\n  old …{}", part(&new), part(&old))
}

fn tried(mut pages: Opened) -> Result<(), String> {
    let filled = std::mem::take(&mut pages.filled);
    let mut both = Both::open(pages, &HashMap::new(), (400.0, 600.0));
    both.compare("opened")?;
    clicked(&mut both, 60)?;
    for (round, states) in filled.into_iter().enumerate() {
        let states: Vec<_> = states.into_iter().filter(|(name, _)| both.old.has(name)).collect();
        both.step(&(
            format!("round {round} of the app's values"),
            Box::new(move |page| states.iter().try_for_each(|(name, value)| page.set(name, value.clone()))),
        ))?;
        clicked(&mut both, 20)?;
    }
    for seconds in [0.1, 1.0, 5.0] {
        both.step(&(
            format!("{seconds} seconds"),
            Box::new(move |page| {
                page.wait(seconds);
                Ok(())
            }),
        ))?;
    }
    both.step(&(
        "a narrow window".into(),
        Box::new(|page| {
            page.resize(250.0, 300.0);
            Ok(())
        }),
    ))
}

fn clicked(both: &mut Both, most: usize) -> Result<(), String> {
    let mut places = both.old.places();
    places.truncate(most);
    for (x, y) in places {
        both.step(&(
            format!("a click at {x}, {y}"),
            Box::new(move |page| {
                page.click((x, y));
                Ok(())
            }),
        ))?;
        both.step(&(
            format!("a right click at {x}, {y}"),
            Box::new(move |page| {
                page.ask_for_menu((x, y));
                Ok(())
            }),
        ))?;
    }
    Ok(())
}

fn played(pages: Opened, script: &Script) -> Result<(), String> {
    let mut both = Both::open(pages, &script.returns, script.size);
    both.compare("opened")?;
    for line in &script.steps {
        both.step(&(line.text.clone(), Box::new(move |page| line.play(page))))?;
    }
    Ok(())
}
