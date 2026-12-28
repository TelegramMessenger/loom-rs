use std::collections::HashSet;

use super::super::files::Files;
use super::super::mistake::Mistake;
use super::super::syntax::{self as tree, View};
use super::super::{Options, output};
use super::page::Reached;
use super::view::for_every_view;
use super::world::World;
use super::{Checker, named_like};

pub fn look(source: &str, options: &Options, may_be_page: bool) -> (Files, Vec<Mistake>) {
    let mut mistakes = Vec::new();
    let files = Files::load(source, options, &mut mistakes);
    if mistakes.iter().any(Mistake::is_error) {
        return (files, mistakes);
    }
    let world = World::of(&files, &mut mistakes);
    let mut checker = Checker::new(&files, &world, mistakes, None);
    checker.opened = if may_be_page { checker.likely_page() } else { None };
    checker.everything();
    checker.told_capitals();
    let page = checker.opened.and_then(|opened| checker.reached(opened)).map(Reached::page);
    let mut mistakes = checker.told();
    if let Some(page) = page.filter(|_| !mistakes.iter().any(Mistake::is_error)) {
        output::document(&page, &files, &mut mistakes);
    }
    (files, mistakes)
}

impl Checker<'_> {
    fn likely_page(&self) -> Option<usize> {
        let components = self.world.components.iter().enumerate();
        let own: Vec<usize> = components.filter(|(_, item)| item.tree.name.place.file == 0).map(|(id, _)| id).collect();
        let name = |id: &usize| self.world.components[*id].tree.name.text.as_str();
        let named = named_like(self.files.id(0), own.iter().map(name));
        if let Some(id) = own.iter().find(|id| named == Some(name(id))) {
            return Some(*id).filter(|id| !shows_what_it_gets(self.world.components[*id].tree));
        }
        let used: HashSet<usize> =
            own.iter().flat_map(|by| self.uses(*by).into_iter().map(|(id, _)| id).filter(move |id| id != by)).collect();
        let mut unused = own.into_iter().filter(|id| !used.contains(id));
        match (unused.next(), unused.next()) {
            (Some(id), None) if !shows_what_it_gets(self.world.components[id].tree) => Some(id),
            _ => None,
        }
    }
}

fn shows_what_it_gets(component: &tree::Component) -> bool {
    let mut found = false;
    for_every_view(&component.views, |view| {
        found |= matches!(view, View::Content(_) | View::Slot(tree::Slot { block: None, .. }));
    });
    found
}
