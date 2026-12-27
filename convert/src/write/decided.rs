use std::collections::{HashMap, HashSet};

use loom_compiler::next::syntax as new;

use crate::know::{Know, SlotKind, Use, matched, matched_by};
use crate::old::tree::{Argument, Component, Entry, Expr, ExprKind, Item, Modifier, Piece, View, ViewCall, Word};
use crate::project::Project;

const DEPTH: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Loose {
    No,
    Yes,
    Maybe,
}

type Varies<K> = HashMap<K, bool>;

#[derive(Default)]
pub struct Decided<'a> {
    named: HashMap<usize, &'a Expr>,
    fixed: HashSet<usize>,
}

impl<'a> Decided<'a> {
    pub fn new(project: &'a Project, know: &Know) -> Decided<'a> {
        let mut decided = Decided::default();
        let mut calls = Vec::new();
        let is_seen_elsewhere = project.sources.iter().any(|source| source.converted.is_some());
        for (file, source) in project.sources.iter().enumerate() {
            for item in &source.tree.items {
                match item {
                    Item::View(view) => decided.find(know, file, std::slice::from_ref(view), &mut calls),
                    Item::Component(component) => {
                        decided.find(know, file, &component.views, &mut calls);
                        if source.is_shared || is_seen_elsewhere {
                            let slots = component.parameters.iter().filter_map(|it| know.slot_at(&it.name));
                            decided.fixed.extend(slots);
                        }
                    }
                    Item::State(state) if state.word == Word::Let && state.source.is_none() => {
                        decided.named.extend(know.slot_at(&state.name).map(|at| (at, &state.first)));
                    }
                    _ => {}
                }
            }
        }
        loop {
            let before = decided.fixed.len();
            for (file, call) in &calls {
                let Some((_, component)) = called(project, *file, call) else { continue };
                let given = decided.given(project, know, component, call, &HashMap::new());
                decided.fixed.extend(given.into_iter().filter(|(_, varies)| !varies).map(|(at, _)| at));
            }
            if decided.fixed.len() == before {
                return decided;
            }
        }
    }

    fn find(&mut self, know: &Know, file: usize, views: &'a [View], calls: &mut Vec<(usize, &'a ViewCall)>) {
        for view in views {
            match view {
                View::Call(call) => {
                    calls.push((file, call));
                    self.find(know, file, call.views.as_deref().unwrap_or_default(), calls);
                    self.find_in_modifiers(know, file, &call.modifiers, calls);
                }
                View::If(it) => {
                    self.find(know, file, &it.then, calls);
                    it.otherwise.iter().for_each(|other| self.find(know, file, &other.body, calls));
                }
                View::For(it) => {
                    self.find(know, file, &it.views, calls);
                    self.find_in_modifiers(know, file, &it.modifiers, calls);
                }
                View::Let(local) if local.word == Word::Let => {
                    self.named.extend(know.slot_at(&local.name).map(|at| (at, &local.value)));
                }
                View::Slot(slot) => self.find(know, file, slot.views.as_deref().unwrap_or_default(), calls),
                View::Let(_) | View::Content(_) => {}
            }
        }
    }

    fn find_in_modifiers(
        &mut self,
        know: &Know,
        file: usize,
        modifiers: &'a [Modifier],
        calls: &mut Vec<(usize, &'a ViewCall)>,
    ) {
        for views in modifiers.iter().filter_map(|modifier| modifier.views.as_deref()) {
            self.find(know, file, views, calls);
        }
    }

    fn given(
        &self,
        project: &Project,
        know: &Know,
        component: &Component,
        call: &ViewCall,
        around: &Varies<usize>,
    ) -> Varies<usize> {
        let arguments = matched(component, &call.arguments);
        let given = component.parameters.iter().zip(arguments).filter_map(|(parameter, argument)| {
            let e = argument.and_then(Argument::expr).or(parameter.default.as_ref());
            Some((know.slot_at(&parameter.name)?, e.is_some_and(|e| self.varies(project, know, e, around, DEPTH))))
        });
        given.collect()
    }

    fn varies(&self, project: &Project, know: &Know, e: &Expr, around: &Varies<usize>, depth: usize) -> bool {
        if depth == 0 {
            return false;
        }
        let one = |e: &Expr| self.varies(project, know, e, around, depth - 1);
        let any = |arguments: &[Argument]| arguments.iter().filter_map(Argument::expr).any(one);
        match &e.kind {
            ExprKind::Binding(_) | ExprKind::Await { .. } => true,
            ExprKind::Name(name) => match know.used(e) {
                Some(Use::Slot(at)) => match (know.slots[*at].kind, self.named.get(at)) {
                    (SlotKind::State(_) | SlotKind::Value | SlotKind::Local, Some(value)) => one(value),
                    (SlotKind::Parameter, _) => around.get(at).copied().unwrap_or(!self.fixed.contains(at)),
                    (SlotKind::State(_) | SlotKind::Item | SlotKind::Index | SlotKind::Fill, _) => true,
                    (SlotKind::Value | SlotKind::Local | SlotKind::Lambda, _) => false,
                },
                Some(Use::Event(..)) => true,
                Some(Use::Type(_) | Use::File(_)) => false,
                None => name == "env",
            },
            ExprKind::Field { of, .. } | ExprKind::Unary(_, of) => one(of),
            ExprKind::Index(a, b) | ExprKind::Binary(_, a, b) => one(a) || one(b),
            ExprKind::Choose(a, b, c) => one(a) || one(b) || one(c),
            ExprKind::Case(_, arguments) => arguments.as_deref().is_some_and(any),
            ExprKind::Call { path, arguments } => {
                let name = path.last().map(|name| name.text.as_str()).unwrap_or_default();
                any(arguments) || is_answered_later(project, name) || path[0].text == "env"
            }
            ExprKind::Method { of, arguments, .. } => one(of) || any(arguments),
            ExprKind::Joined(pieces) => pieces.iter().any(|piece| matches!(piece, Piece::Value(e) if one(e))),
            ExprKind::List(items) => !items.is_empty() && items.iter().all(one),
            ExprKind::Record(entries) => {
                let each = |entry: &Entry| match entry {
                    Entry::Field { value, .. } | Entry::Spread(value) => one(value),
                };
                !entries.is_empty() && entries.iter().all(each)
            }
            ExprKind::Lambda(_, body) => one(body),
            _ => false,
        }
    }

    pub fn given_in(&self, project: &Project, know: &Know, file: usize, call: &ViewCall) -> Varies<usize> {
        let component = called(project, file, call).map(|(_, component)| component);
        component.map(|component| self.given(project, know, component, call, &HashMap::new())).unwrap_or_default()
    }

    pub fn loose(&self, project: &Project, know: &Know, file: usize, views: &[View], given: &Varies<usize>) -> Loose {
        self.loose_in(project, know, file, views, given, DEPTH)
    }

    fn loose_in(
        &self,
        project: &Project,
        know: &Know,
        file: usize,
        views: &[View],
        given: &Varies<usize>,
        depth: usize,
    ) -> Loose {
        match super::views::roots(views)[..] {
            [View::If(it)] => told(self.varies(project, know, &it.condition, given, DEPTH)),
            [View::For(_)] => Loose::Yes,
            [View::Call(call)] => match called(project, file, call) {
                Some((at, component)) if depth > 0 => {
                    let given = self.given(project, know, component, call, given);
                    self.loose_in(project, know, at, &component.views, &given, depth - 1)
                }
                Some(_) => Loose::No,
                None if call.name.text == "Group" => Loose::Yes,
                None => Loose::No,
            },
            _ => Loose::No,
        }
    }

    pub fn loose_converted(
        &self,
        project: &Project,
        know: &Know,
        file: usize,
        component: &new::Component,
        call: &ViewCall,
    ) -> Loose {
        let names = component.parameters.iter().map(|parameter| &*parameter.name.text);
        let arguments = matched_by(names, &call.arguments);
        let given = component.parameters.iter().zip(arguments).map(|(parameter, argument)| {
            let varies = match argument.and_then(Argument::expr) {
                Some(e) => self.varies(project, know, e, &HashMap::new(), DEPTH),
                None => parameter.default.as_ref().is_some_and(|e| varies(project, e, &HashMap::new())),
            };
            (parameter.name.text.clone(), varies)
        });
        loose_new(project, file, component, given.collect(), DEPTH)
    }
}

fn is_answered_later(project: &Project, function: &str) -> bool {
    matches!(function, "l10n" | "l10nPlural") || project.libraries.function(function).is_some()
}

fn told(varies: bool) -> Loose {
    if varies { Loose::Yes } else { Loose::Maybe }
}

fn called<'p>(project: &'p Project, file: usize, call: &ViewCall) -> Option<(usize, &'p Component)> {
    let at = call.file.as_ref().map_or(Some(file), |alias| project.alias(file, &alias.text))?;
    project.component(at, &call.name.text)
}

fn loose_new(
    project: &Project,
    file: usize,
    component: &new::Component,
    mut given: Varies<String>,
    depth: usize,
) -> Loose {
    for member in &component.members {
        let (name, varies) = match member {
            new::Member::State(state) => (&state.name.text, true),
            new::Member::Let(local) => (&local.name.text, varies(project, &local.value, &given)),
            _ => continue,
        };
        given.insert(name.clone(), varies);
    }
    let mut root = None;
    for view in &component.views {
        match view {
            new::View::Let(local) => {
                let varies = varies(project, &local.value, &given);
                given.insert(local.name.text.clone(), varies);
            }
            _ if root.is_some() => return Loose::No,
            view => root = Some(view),
        }
    }
    match root {
        Some(new::View::If(it)) => told(it.conditions.iter().any(|condition| match condition {
            new::Condition::Is(e) => varies(project, e, &given),
            new::Condition::Has { name, value } => match value {
                Some(e) => varies(project, e, &given),
                None => given.get(&name.text).copied().unwrap_or_default(),
            },
        })),
        Some(new::View::For(_)) => Loose::Yes,
        Some(new::View::Switch(it)) => told(varies(project, &it.value, &given)),
        Some(new::View::Call(call)) => {
            let at = call.library.as_ref().map_or(Some(file), |alias| project.alias(file, &alias.text));
            match at.and_then(|at| project.converted_component(at, &call.name.text)) {
                Some((at, component)) if depth > 0 => {
                    let parameters = component.parameters.iter().map(|parameter| {
                        let name = &parameter.name.text;
                        let argument =
                            call.arguments.iter().find(|a| a.label.as_ref().is_some_and(|l| l.text == *name));
                        let varies = match argument.map(|argument| &argument.value) {
                            Some(new::ArgumentValue::Value(e)) => varies(project, e, &given),
                            Some(new::ArgumentValue::Binding(_)) => true,
                            None => false,
                        };
                        (name.clone(), varies)
                    });
                    loose_new(project, at, component, parameters.collect(), depth - 1)
                }
                Some(_) => Loose::No,
                None if call.name.text == "Group" => Loose::Yes,
                None => Loose::No,
            }
        }
        _ => Loose::No,
    }
}

fn varies(project: &Project, e: &new::Expr, given: &Varies<String>) -> bool {
    use new::ExprKind::*;
    let one = |e: &new::Expr| varies(project, e, given);
    match &e.kind {
        Name(name) => given.get(name).copied().unwrap_or(name == "env"),
        Member { of, .. } | Unary(_, of) => one(of),
        Index { of, at } => one(of) || one(at),
        Binary(_, a, b) => one(a) || one(b),
        Choose { condition, then, otherwise } => one(condition) || one(then) || one(otherwise),
        Call { of, arguments } => {
            let is_apps = matches!(&of.kind, Name(name) if is_answered_later(project, name));
            let given = |argument: &new::Argument| match &argument.value {
                new::ArgumentValue::Value(e) => one(e),
                new::ArgumentValue::Binding(_) => true,
            };
            is_apps || one(of) || arguments.iter().any(given)
        }
        Text(pieces) => pieces.iter().any(|piece| matches!(piece, new::Piece::Value(e) if one(e))),
        List(items) => !items.is_empty() && items.iter().all(one),
        Await { .. } | Timer { .. } => true,
        _ => false,
    }
}
