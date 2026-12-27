use std::collections::HashMap;

use loom_compiler::next::syntax as new;
use loom_page::PropKey;

use super::justified::each_call;
use super::props::{Part, label_key, parts};
use crate::old::tree::{Component, Item, Modifier, View, ViewCall};
use crate::project::Project;

pub const COLOR: u8 = 1;
pub const SIZE: u8 = 2;
pub const WEIGHT: u8 = 4;
pub const DESIGN: u8 = 8;
pub const DIRECTION: u8 = 16;
pub const OWN_FONT: u8 = 32;
pub const FONT: u8 = SIZE | WEIGHT | DESIGN;

pub type Around = HashMap<*const ViewCall, u8>;

struct Walk<'a> {
    project: &'a Project,
    around: Around,
    shown_in: HashMap<*const Component, u8>,
    given_to_content: HashMap<*const Component, u8>,
}

#[derive(Clone, Copy)]
struct Place<'a> {
    file: usize,
    component: Option<&'a Component>,
}

fn set_by(key: PropKey) -> u8 {
    match key {
        PropKey::Foreground => COLOR,
        PropKey::FontSize => SIZE,
        PropKey::FontWeight => WEIGHT,
        PropKey::FontDesign => DESIGN,
        PropKey::Font => FONT,
        PropKey::LayoutDirection => DIRECTION,
        _ => 0,
    }
}

fn set_by_all(keys: impl Iterator<Item = PropKey>) -> u8 {
    keys.fold(0, |set, key| set | set_by(key))
}

fn keys_of(call: &ViewCall, is_component: bool) -> impl Iterator<Item = PropKey> {
    let name = call.name.text.as_str();
    let own = if is_component { &[][..] } else { &call.arguments };
    let arguments = own.iter().filter_map(move |argument| label_key(name, &argument.label.as_ref()?.text));
    let is_known = |name: &str| PropKey::named(name).is_some();
    let parts = call.modifiers.iter().flat_map(move |modifier| parts(modifier, is_known));
    arguments.chain(parts.filter_map(|part| match part {
        Part::Prop(prop) => Some(prop.key),
        _ => None,
    }))
}

fn set_in_converted(views: &[new::View]) -> u8 {
    let mut set = 0;
    each_call(views, &mut |call| {
        for modifier in &call.modifiers {
            set |= set_by_new(modifier);
        }
    });
    set
}

fn set_by_new(modifier: &new::Modifier) -> u8 {
    match modifier.name.text.as_str() {
        "foreground" => COLOR,
        "font" => FONT,
        "layoutDirection" => DIRECTION,
        _ => 0,
    }
}

fn has_own(e: &new::Expr) -> bool {
    matches!(e.kind, new::ExprKind::Binary(new::BinaryOp::Coalesce, ..))
}

fn is_faded(e: &new::Expr) -> bool {
    let new::ExprKind::Call { of, .. } = &e.kind else { return false };
    matches!(&of.kind, new::ExprKind::Member { of, name, .. } if name.text == "opacity" && has_own(of))
}

pub fn falls_back(project: &Project, file: usize, views: &[new::View], around: u8, depth: usize) -> bool {
    let mut found = false;
    each_call(views, &mut |call| {
        found |= call.modifiers.iter().any(|modifier| {
            let set = set_by_new(modifier);
            modifier.arguments.iter().any(|argument| match &argument.value {
                new::ArgumentValue::Value(e) => set & around != 0 && has_own(e) || set == COLOR && is_faded(e),
                new::ArgumentValue::Binding(_) => false,
            })
        });
        let at = call.library.as_ref().map_or(Some(file), |alias| project.alias(file, &alias.text));
        if depth > 0
            && let Some((at, component)) = at.and_then(|at| project.converted_component(at, &call.name.text))
        {
            found |= falls_back(project, at, &component.views, around, depth - 1);
        }
    });
    found
}

pub fn around(project: &Project) -> Around {
    let mut walk = Walk { project, around: HashMap::new(), shown_in: HashMap::new(), given_to_content: HashMap::new() };
    loop {
        let before = walk.size();
        walk.walk();
        if walk.size() == before {
            return walk.around;
        }
    }
}

impl<'a> Walk<'a> {
    fn size(&self) -> (u32, u32) {
        let bits = |sets: &HashMap<*const Component, u8>| sets.values().map(|set| set.count_ones()).sum();
        (bits(&self.shown_in), bits(&self.given_to_content))
    }

    fn walk(&mut self) {
        for (file, source) in self.project.sources.iter().enumerate() {
            for item in &source.tree.items {
                match item {
                    Item::View(view) => self.view(view, 0, Place { file, component: None }),
                    Item::Component(component) => {
                        let set = self.shown_in.get(&std::ptr::from_ref(component)).copied().unwrap_or_default();
                        self.views(&component.views, set, Place { file, component: Some(component) });
                    }
                    _ => {}
                }
            }
        }
    }

    fn views(&mut self, views: &'a [View], set: u8, at: Place<'a>) {
        views.iter().for_each(|view| self.view(view, set, at));
    }

    fn view(&mut self, view: &'a View, set: u8, at: Place<'a>) {
        match view {
            View::Call(call) => self.call(call, set, at),
            View::If(it) => {
                self.views(&it.then, set, at);
                it.otherwise.iter().for_each(|other| self.views(&other.body, set, at));
            }
            View::For(it) => {
                self.views(&it.views, set, at);
                self.covers(&it.modifiers, set, at);
            }
            View::Let(_) => {}
            View::Content(_) => self.content(set, at),
            View::Slot(slot) => {
                self.content(set, at);
                self.views(slot.views.as_deref().unwrap_or_default(), set, at);
            }
        }
    }

    fn content(&mut self, set: u8, at: Place<'a>) {
        if let Some(component) = at.component {
            *self.given_to_content.entry(component).or_default() |= set;
        }
    }

    fn covers(&mut self, modifiers: &'a [Modifier], set: u8, at: Place<'a>) {
        for views in modifiers.iter().filter_map(|modifier| modifier.views.as_deref()) {
            self.views(views, set, at);
        }
    }

    fn call(&mut self, call: &'a ViewCall, set: u8, at: Place<'a>) {
        let from = call.file.as_ref().map_or(Some(at.file), |alias| self.project.alias(at.file, &alias.text));
        let shown = from.and_then(|from| self.project.component(from, &call.name.text));
        let converted = self.project.converted_view(at.file, call);
        let is_component = shown.is_some() || converted.is_some();
        let has_font = keys_of(call, is_component).any(|key| key == PropKey::Font);
        *self.around.entry(call).or_default() |= set | if has_font { OWN_FONT } else { 0 };
        let mut set = set | set_by_all(keys_of(call, is_component));
        self.covers(&call.modifiers, set, at);
        if let Some((_, component)) = shown {
            *self.shown_in.entry(component).or_default() |= set;
            set |= self.given_to_content.get(&std::ptr::from_ref(component)).copied().unwrap_or_default();
        } else if let Some((_, component)) = converted {
            set |= set_in_converted(&component.views);
        }
        self.views(call.views.as_deref().unwrap_or_default(), set, at);
    }
}
