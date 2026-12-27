use std::collections::HashSet;

use loom_compiler::next::syntax as new;

use crate::old::tree::{Argument, Component, ExprKind, Item, Modifier, View, ViewCall};
use crate::project::Project;

const DEEPEST: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Axis {
    Down,
    Across,
}

type Content<'c, 'a> = &'c dyn Fn(&mut Lists<'a>, Option<Axis>, usize);

struct Lists<'a> {
    project: &'a Project,
    seen: HashSet<(*const Component, Option<Axis>)>,
    alone: HashSet<*const ViewCall>,
}

pub fn alone(project: &Project) -> HashSet<*const ViewCall> {
    let mut lists = Lists { project, seen: HashSet::new(), alone: HashSet::new() };
    let nothing: Content = &|_, _, _| {};
    for (file, source) in project.sources.iter().enumerate() {
        for item in &source.tree.items {
            if let Item::View(view) = item {
                lists.view(file, view, None, nothing, 0);
            }
        }
    }
    let used: HashSet<_> = lists.seen.iter().map(|(component, _)| *component).collect();
    for (file, source) in project.sources.iter().enumerate() {
        for item in &source.tree.items {
            if let Item::Component(component) = item
                && !used.contains(&std::ptr::from_ref(component))
            {
                lists.views(file, &component.views, None, nothing, 0);
            }
        }
    }
    lists.alone
}

impl<'a> Lists<'a> {
    fn views(&mut self, file: usize, views: &'a [View], around: Option<Axis>, content: Content<'_, 'a>, depth: usize) {
        for view in views {
            self.view(file, view, around, content, depth);
        }
    }

    fn view(&mut self, file: usize, view: &'a View, around: Option<Axis>, content: Content<'_, 'a>, depth: usize) {
        match view {
            View::Call(call) => self.call(file, call, around, content, depth),
            View::If(branch) => {
                self.views(file, &branch.then, around, content, depth);
                if let Some(other) = &branch.otherwise {
                    self.views(file, &other.body, around, content, depth);
                }
            }
            View::For(each) => {
                self.views(file, &each.views, around, content, depth);
                self.covers(file, &each.modifiers, around, content, depth);
            }
            View::Let(_) => {}
            View::Content(_) => content(self, around, depth),
            View::Slot(slot) => {
                content(self, around, depth);
                self.views(file, slot.views.as_deref().unwrap_or_default(), around, content, depth);
            }
        }
    }

    fn covers(
        &mut self,
        file: usize,
        modifiers: &'a [Modifier],
        around: Option<Axis>,
        content: Content<'_, 'a>,
        depth: usize,
    ) {
        for views in modifiers.iter().filter_map(|modifier| modifier.views.as_deref()) {
            self.views(file, views, around, content, depth);
        }
    }

    fn call(&mut self, file: usize, call: &'a ViewCall, around: Option<Axis>, content: Content<'_, 'a>, depth: usize) {
        self.covers(file, &call.modifiers, around, content, depth);
        let inside = call.views.as_deref().unwrap_or_default();
        let own = axis(call);
        if own.is_some() && super::views::is_list(&call.name.text) && own != around {
            self.alone.insert(call);
        }
        let used = call.file.as_ref().map_or(Some(file), |alias| self.project.alias(file, &alias.text));
        let converted = self.project.converted_view(file, call);
        if let Some((at, component)) = converted {
            let mut inner = Vec::new();
            self.places(at, &component.views, around, 0, &mut inner);
            for around in inner {
                self.views(file, inside, around, content, depth);
            }
            return;
        }
        let Some((at, component)) = used.and_then(|from| self.project.component(from, &call.name.text)) else {
            let around = if call.name.text == "Pager" { None } else { own.or(around) };
            return self.views(file, inside, around, content, depth);
        };
        if depth == DEEPEST || (!self.seen.insert((component, around)) && inside.is_empty()) {
            return;
        }
        let given = |lists: &mut Lists<'a>, around: Option<Axis>, _: usize| {
            lists.views(file, inside, around, content, depth + 1);
        };
        self.views(at, &component.views, around, &given, depth + 1);
    }
}

impl Lists<'_> {
    fn places(
        &self,
        file: usize,
        views: &[new::View],
        around: Option<Axis>,
        depth: usize,
        out: &mut Vec<Option<Axis>>,
    ) {
        for view in views {
            match view {
                new::View::Content(_) => add(around, out),
                new::View::Slot(slot) => {
                    add(around, out);
                    self.places_in(file, slot.block.as_ref(), around, depth, out);
                }
                new::View::Fill(fill) => self.places_in(file, Some(&fill.block), around, depth, out),
                new::View::Let(_) => {}
                new::View::For(it) => self.places(file, &it.body, around, depth, out),
                new::View::If(it) => {
                    self.places(file, &it.then, around, depth, out);
                    it.otherwise.iter().for_each(|other| self.places(file, &other.body, around, depth, out));
                }
                new::View::Switch(it) => {
                    it.cases.iter().for_each(|case| self.places(file, &case.body, around, depth, out));
                    it.otherwise.iter().for_each(|other| self.places(file, &other.body, around, depth, out));
                }
                new::View::Call(call) => {
                    let used = call.library.as_ref().map_or(Some(file), |alias| self.project.alias(file, &alias.text));
                    let found = used.and_then(|from| self.project.converted_component(from, &call.name.text));
                    let mut inner = Vec::new();
                    match found {
                        Some((at, component)) if depth < DEEPEST => {
                            self.places(at, &component.views, around, depth + 1, &mut inner);
                        }
                        Some(_) => {}
                        None => inner.push(new_axis(call, around)),
                    }
                    for around in inner {
                        self.places_in(file, call.block.as_ref(), around, depth, out);
                    }
                    for modifier in &call.modifiers {
                        self.places_in(file, modifier.block.as_ref(), around, depth, out);
                    }
                }
            }
        }
    }

    fn places_in(
        &self,
        file: usize,
        block: Option<&new::Block>,
        around: Option<Axis>,
        depth: usize,
        out: &mut Vec<Option<Axis>>,
    ) {
        if let Some(new::Block { body: new::BlockBody::Views(views), .. }) = block {
            self.places(file, views, around, depth, out);
        }
    }
}

fn add(place: Option<Axis>, out: &mut Vec<Option<Axis>>) {
    if !out.contains(&place) {
        out.push(place);
    }
}

pub(super) fn new_axis(call: &new::ViewCall, around: Option<Axis>) -> Option<Axis> {
    let is_across = |argument: &new::Argument| matches!(&argument.value, new::ArgumentValue::Value(e) if e.kind == new::ExprKind::Dot("horizontal".into()));
    match call.name.text.as_str() {
        "ScrollView" | "List" if call.arguments.iter().any(is_across) => Some(Axis::Across),
        "ScrollView" | "List" => Some(Axis::Down),
        "Pager" => None,
        _ => around,
    }
}

pub(super) fn axis(call: &ViewCall) -> Option<Axis> {
    let name = call.name.text.as_str();
    let is_across = |argument: &Argument| {
        argument.label.as_ref().is_none_or(|label| label.text == "axis")
            && argument.expr().is_some_and(|e| match &e.kind {
                ExprKind::Case(name, _) => name.text == "horizontal",
                _ => e.text() == Some("horizontal"),
            })
    };
    match name {
        "HScrollView" | "HList" | "LazyHStack" => Some(Axis::Across),
        "ScrollView" | "Scroll" => Some(if call.arguments.iter().any(is_across) { Axis::Across } else { Axis::Down }),
        _ if super::views::is_list(name) => {
            Some(if call.arguments.iter().any(is_across) { Axis::Across } else { Axis::Down })
        }
        _ => None,
    }
}
