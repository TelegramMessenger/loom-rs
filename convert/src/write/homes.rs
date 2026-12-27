use std::collections::BTreeSet;

use loom_compiler::next::syntax::Declaration;

use super::types::own_type;
use crate::know::ty::Ty;
use crate::know::{DeclaredShape, Know};
use crate::old::tree::Item;
use crate::project::Project;

pub struct Homes {
    files: Vec<usize>,
    names: Vec<String>,
    moved: BTreeSet<usize>,
}

impl Homes {
    pub fn new(know: &Know) -> Homes {
        let mut homes = Homes {
            files: know.declared.iter().map(|declared| declared.file).collect(),
            names: know.declared.iter().map(|declared| declared.name.clone()).collect(),
            moved: BTreeSet::new(),
        };
        homes.join_what_is_seen(know);
        homes.move_what_is_not(know);
        homes.name(know);
        homes
    }

    fn join_what_is_seen(&mut self, know: &Know) {
        for id in 0..know.declared.len() {
            let file = know.declared[id].file;
            if is_converted(know.project(), file) {
                continue;
            }
            let twins = (0..know.declared.len()).filter(|other| *other != id && know.twins[*other] == know.twins[id]);
            let seen =
                twins.map(|other| know.declared[other].file).find(|at| *at != file && shares_names(know, file, *at));
            self.files[id] = seen.unwrap_or(file);
        }
    }

    fn move_what_is_not(&mut self, know: &Know) {
        let project = know.project();
        let shared = (0..project.sources.len()).find(|at| project.sources[*at].is_shared);
        let slots = know.slots.iter().map(|slot| (slot.file, &slot.ty));
        let events = know.events.iter().flat_map(|((file, _), given)| given.iter().map(|(_, ty)| (*file, ty)));
        let fills = know.fills.iter().flat_map(|((file, ..), given)| given.iter().map(|(_, ty)| (*file, ty)));
        let mut left = Vec::new();
        for (file, ty) in slots.chain(events).chain(fills) {
            each_declared(ty, &mut |id| left.push((file, id)));
        }
        left.sort_unstable();
        left.dedup();
        while let Some((file, id)) = left.pop() {
            let is_old = !is_converted(project, know.declared[id].file) && !is_converted(project, file);
            if know.spans.contains(&id) || !is_old || self.seen(know, file, id).is_some() {
                continue;
            }
            let home = shared.filter(|at| !is_converted(project, *at)).unwrap_or(file);
            self.moved.insert(id);
            for twin in (0..know.declared.len()).filter(|twin| know.twins[*twin] == id) {
                if twin == id || sees(know, know.declared[twin].file, home) {
                    self.files[twin] = home;
                }
            }
            let mut nested = |ty: &Ty| each_declared(ty, &mut |id| left.push((home, id)));
            match &know.declared[id].shape {
                DeclaredShape::Record(fields) => fields.iter().for_each(|(_, ty)| nested(ty)),
                DeclaredShape::Enum(cases) => cases.iter().filter_map(|(_, ty)| ty.as_ref()).for_each(nested),
            }
        }
    }

    fn name(&mut self, know: &Know) {
        let project = know.project();
        let is_new = |id: &usize| is_converted(project, know.declared[*id].file);
        let (mut named, mut left): (Vec<usize>, Vec<usize>) = (0..know.declared.len()).partition(is_new);
        left.retain(|id| self.is_written(know, *id));
        left.sort_by_key(|id| (!project.sources[self.files[*id]].is_shared, *id));
        for id in left {
            let home = self.files[id];
            let is_near = |at: usize| shares_names(know, home, at) || shares_names(know, at, home);
            let is_taken = |name: &str| {
                let is_other = |other: &&usize| know.twins[**other] != know.twins[id] || self.files[**other] == home;
                named.iter().filter(is_other).any(|other| self.names[*other] == name && is_near(self.files[*other]))
                    || (0..project.sources.len()).any(|at| is_near(at) && has_component(project, at, name))
            };
            let base = own_type(&know.declared[id].name);
            let name = free(&base, is_taken);
            self.names[id] = name;
            named.push(id);
        }
    }

    pub fn is_written(&self, know: &Know, id: usize) -> bool {
        self.files[id] == know.declared[id].file || self.moved.contains(&id)
    }

    pub fn moved_to(&self, file: usize) -> impl Iterator<Item = usize> {
        self.moved.iter().copied().filter(move |id| self.files[*id] == file)
    }

    pub fn file(&self, id: usize) -> usize {
        self.files[id]
    }

    pub fn own_name(&self, id: usize) -> &str {
        &self.names[id]
    }

    pub fn seen(&self, know: &Know, file: usize, id: usize) -> Option<usize> {
        let written = || {
            (0..know.declared.len()).filter(|twin| know.twins[*twin] == know.twins[id] && self.is_written(know, *twin))
        };
        let own = written().find(|twin| self.files[*twin] == file);
        own.or_else(|| written().find(|twin| sees(know, file, self.files[*twin])))
    }

    pub fn is_name_of(&self, know: &Know, file: usize, name: &str) -> bool {
        (0..know.declared.len()).any(|id| {
            let home = self.files[id];
            let is_near = shares_names(know, file, home) || shares_names(know, home, file);
            self.names[id] == name && self.is_written(know, id) && is_near
        })
    }
}

pub fn free(base: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let first = format!("{base}Data");
    let more = (2..).map(|i| format!("{first}{i}"));
    let mut all = [base.to_owned(), first.clone()].into_iter().chain(more);
    all.find(|name| !is_taken(name)).expect("one is free")
}

pub fn has_component(project: &Project, file: usize, name: &str) -> bool {
    let source = &project.sources[file];
    let is_old = |item: &Item| matches!(item, Item::Component(component) if component.name.text == name);
    let is_new = |item: &Declaration| matches!(item, Declaration::Component(component) if component.name.text == name);
    source.tree.items.iter().any(is_old) || source.converted.iter().flat_map(|tree| &tree.declarations).any(is_new)
}

pub fn sees(know: &Know, file: usize, at: usize) -> bool {
    let sources = &know.project().sources;
    sources[at].is_shared || sources[file].imports.iter().any(|(_, to)| *to == at)
}

pub fn shares_names(know: &Know, file: usize, at: usize) -> bool {
    let sources = &know.project().sources;
    let has_import = || sources[file].imports.iter().any(|(alias, to)| alias.is_none() && *to == at);
    at == file || sources[at].is_shared || has_import()
}

fn is_converted(project: &Project, file: usize) -> bool {
    project.sources[file].converted.is_some()
}

fn each_declared(ty: &Ty, found: &mut dyn FnMut(usize)) {
    match ty {
        Ty::List(of) | Ty::Map(of) | Ty::Optional(of) => each_declared(of, found),
        Ty::Shape(fields) => fields.iter().for_each(|field| each_declared(&field.ty, found)),
        Ty::Declared(id) => found(*id),
        _ => {}
    }
}
