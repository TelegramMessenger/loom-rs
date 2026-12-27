use loom_compiler::next::syntax as new;

use super::lists::{Axis, axis, new_axis};
use super::shown::{self, Shown};
use super::views::is_list;
use crate::old::tree::{Expr, ExprKind, View, ViewCall};
use crate::project::Project;

const DEEPEST: usize = 32;
const LONGEST: usize = 100_000;

pub struct Growing<'a> {
    project: &'a Project,
    pub list: Option<*const ViewCall>,
    pub count: usize,
    steps: usize,
}

#[derive(Clone, Copy)]
enum Views<'c> {
    Old(&'c [View]),
    New(&'c [new::View]),
}

#[derive(Clone, Copy)]
struct Given<'c> {
    views: Views<'c>,
    around: Around<'c>,
}

#[derive(Clone, Copy)]
struct Around<'c> {
    file: usize,
    is_here: bool,
    is_down: bool,
    is_dressed: bool,
    given: Option<&'c Given<'c>>,
    depth: usize,
}

pub fn growing<'a>(project: &'a Project, file: usize, call: &ViewCall) -> Growing<'a> {
    let mut found = Growing { project, list: None, count: 0, steps: 0 };
    if axis(call) != Some(Axis::Across) && call.name.text != "Pager" {
        let around = Around { file, is_here: true, is_down: true, is_dressed: false, given: None, depth: 0 };
        let around = around.inside(&call.name.text);
        found.views(Views::Old(call.views.as_deref().unwrap_or_default()), around);
    }
    found
}

impl Around<'_> {
    fn inside(self, name: &str) -> Self {
        let is_down = if name == "Group" { self.is_down } else { !matches!(name, "HStack" | "ZStack") };
        Around { is_down, is_dressed: false, ..self }
    }

    fn dressed(self, is_dressed: bool) -> Self {
        Around { is_dressed: self.is_dressed || is_dressed, ..self }
    }

    fn at(self, place: Around) -> Self {
        Around { depth: place.depth, is_down: place.is_down, is_dressed: place.is_dressed, ..self }
    }
}

impl Growing<'_> {
    fn views(&mut self, views: Views, around: Around) {
        match views {
            Views::Old(views) => views.iter().for_each(|view| self.old_view(view, around)),
            Views::New(views) => views.iter().for_each(|view| self.new_view(view, around)),
        }
    }

    fn is_over(&mut self) -> bool {
        self.steps += 1;
        if self.steps == LONGEST {
            self.count += 2;
        }
        self.steps >= LONGEST || (self.count > 1 && self.list.is_some())
    }

    fn old_view(&mut self, view: &View, around: Around) {
        if self.is_over() {
            return;
        }
        match view {
            View::Let(_) => {}
            View::Content(_) => self.content(around),
            View::Slot(slot) => {
                self.slot(&slot.name.text, Views::Old(slot.views.as_deref().unwrap_or_default()), around);
            }
            View::For(it) => self.repeated(is_fixed(&it.list), Views::Old(&it.views), around),
            View::If(it) => {
                self.views(Views::Old(&it.then), around);
                it.otherwise.iter().for_each(|other| self.views(Views::Old(&other.body), around));
            }
            View::Call(call) => self.old_call(call, around),
        }
    }

    fn old_call(&mut self, call: &ViewCall, around: Around) {
        if call.modifiers.iter().any(|modifier| modifier.name.text == "loadMore") {
            return;
        }
        let project = self.project;
        let views = Views::Old(call.views.as_deref().unwrap_or_default());
        let used = call.file.as_ref().map_or(Some(around.file), |alias| project.alias(around.file, &alias.text));
        if let Some((at, component)) = used.and_then(|from| project.component(from, &call.name.text)) {
            let is_dressed = !call.modifiers.is_empty() || call.action.is_some();
            self.component(at, Views::Old(&component.views), views, around.dressed(is_dressed));
        } else if let Some((at, component)) = project.converted_view(around.file, call) {
            let is_dressed = !call.modifiers.is_empty() || call.action.is_some();
            self.component(at, Views::New(&component.views), views, around.dressed(is_dressed));
        } else if is_list(&call.name.text) {
            if axis(call) == Some(Axis::Down) {
                self.count += 1;
                if around.is_here && self.list.is_none() {
                    self.list = Some(call);
                }
            }
        } else if axis(call).is_none() && call.name.text != "Pager" {
            self.views(views, around.inside(&call.name.text));
        }
    }

    fn new_view(&mut self, view: &new::View, around: Around) {
        if self.is_over() {
            return;
        }
        match view {
            new::View::Let(_) | new::View::Fill(_) => {}
            new::View::Content(_) => self.content(around),
            new::View::Slot(slot) => self.slot(&slot.name.text, in_block(slot.block.as_ref()), around),
            new::View::For(it) => self.repeated(is_fixed_new(&it.list), Views::New(&it.body), around),
            new::View::If(it) => {
                self.views(Views::New(&it.then), around);
                it.otherwise.iter().for_each(|other| self.views(Views::New(&other.body), around));
            }
            new::View::Switch(it) => {
                it.cases.iter().for_each(|case| self.views(Views::New(&case.body), around));
                it.otherwise.iter().for_each(|other| self.views(Views::New(&other.body), around));
            }
            new::View::Call(call) => self.new_call(call, around),
        }
    }

    fn new_call(&mut self, call: &new::ViewCall, around: Around) {
        if call.modifiers.iter().any(|modifier| modifier.name.text == "onLoadMore") {
            return;
        }
        let project = self.project;
        let views = in_block(call.block.as_ref());
        let used = call.library.as_ref().map_or(Some(around.file), |alias| project.alias(around.file, &alias.text));
        if let Some((at, component)) = used.and_then(|from| project.converted_component(from, &call.name.text)) {
            let around = around.dressed(!call.modifiers.is_empty());
            return self.component(at, Views::New(&component.views), views, around);
        }
        match call.name.text.as_str() {
            "List" => self.count += usize::from(new_axis(call, None) == Some(Axis::Down)),
            "ScrollView" | "Pager" => {}
            name => self.views(views, around.inside(name)),
        }
    }

    fn component(&mut self, file: usize, own: Views, given: Views, around: Around) {
        if around.depth == DEEPEST {
            self.count += 1;
            return;
        }
        let given = Given { views: given, around };
        let shown = match own {
            Views::Old(views) => shown::Views::Old(views),
            Views::New(views) => shown::Views::New(views),
        };
        let is_many = Shown::new(shown, file).count(self.project) != 1;
        let (is_down, is_dressed) = (around.is_down || is_many && around.is_dressed, around.is_dressed && !is_many);
        let depth = around.depth + 1;
        self.views(own, Around { file, is_here: false, is_down, is_dressed, given: Some(&given), depth });
    }

    fn repeated(&mut self, is_fixed: bool, views: Views, around: Around) {
        let before = self.count;
        self.views(views, around);
        if self.count > before || (around.is_down && !is_fixed) {
            self.count += 1;
        }
    }

    fn content(&mut self, around: Around) {
        let Some(given) = around.given else {
            self.count += 1;
            return;
        };
        let inside = given.around.at(around);
        match given.views {
            Views::Old(views) => {
                let content = views.iter().filter(|view| !matches!(view, View::Slot(_)));
                content.for_each(|view| self.old_view(view, inside));
            }
            Views::New(views) => views.iter().for_each(|view| self.new_view(view, inside)),
        }
    }

    fn slot(&mut self, name: &str, own: Views, around: Around) {
        let Some(given) = around.given else {
            self.count += 1;
            return;
        };
        let filled = match given.views {
            Views::Old(views) => views.iter().find_map(|view| match view {
                View::Slot(slot) if slot.name.text == name => {
                    Some(Views::Old(slot.views.as_deref().unwrap_or_default()))
                }
                _ => None,
            }),
            Views::New(views) => views.iter().find_map(|view| match view {
                new::View::Fill(fill) if fill.name.text == name => Some(in_block(Some(&fill.block))),
                _ => None,
            }),
        };
        match filled {
            Some(views) => self.views(views, given.around.at(around)),
            None => self.views(own, around),
        }
    }
}

fn in_block(block: Option<&new::Block>) -> Views<'_> {
    match block {
        Some(new::Block { body: new::BlockBody::Views(views), .. }) => Views::New(views),
        _ => Views::New(&[]),
    }
}

fn is_fixed(list: &Expr) -> bool {
    match &list.kind {
        ExprKind::List(_) | ExprKind::Number(..) => true,
        ExprKind::Choose(_, then, otherwise) => is_fixed(then) && is_fixed(otherwise),
        _ => false,
    }
}

fn is_fixed_new(list: &new::Expr) -> bool {
    match &list.kind {
        new::ExprKind::List(_) => true,
        new::ExprKind::Choose { then, otherwise, .. } => is_fixed_new(then) && is_fixed_new(otherwise),
        new::ExprKind::Call { of, arguments, .. } => {
            let is_number = |argument: &new::Argument| matches!(&argument.value, new::ArgumentValue::Value(e) if matches!(e.kind, new::ExprKind::Int(_)));
            of.kind == new::ExprKind::Name("range".into()) && arguments.iter().all(is_number)
        }
        _ => false,
    }
}
