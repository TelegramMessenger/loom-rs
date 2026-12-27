use std::collections::{HashMap, HashSet};

use loom_compiler::next::syntax as new;

use crate::old::tree::{self, Argument, Component, ExprKind, Item, View, ViewCall};
use crate::project::Project;

const DEPTH: usize = 32;

#[derive(Clone, Copy)]
pub enum Views<'c> {
    Old(&'c [View]),
    New(&'c [new::View]),
}

#[derive(Clone, Copy)]
enum Given<'c> {
    ByUses(Option<(usize, &'c str)>),
    Views(&'c Shown<'c>),
}

#[derive(Clone, Copy)]
pub struct Shown<'c> {
    pub views: Views<'c>,
    file: usize,
    given: Given<'c>,
    depth: usize,
}

#[derive(Clone, Copy)]
pub enum Call<'c> {
    Old(&'c ViewCall),
    New(&'c new::ViewCall),
}

#[derive(Clone, Copy)]
enum One<'c> {
    Nothing,
    Cases(&'c new::Switch<Vec<new::View>>),
    Content,
    Slot(&'c str, Views<'c>),
    Branches(Views<'c>, Option<Views<'c>>),
    Rows(Views<'c>),
    Call(Call<'c>),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Aside {
    Never,
    Unknown,
    Surely,
}

#[derive(Clone, Copy)]
pub enum Holder<'a> {
    Call(&'a ViewCall),
    Root(usize, &'a str),
    Page,
    Other,
}

#[derive(Clone, Copy)]
pub struct Use<'a> {
    pub file: usize,
    pub call: &'a ViewCall,
    pub holder: Holder<'a>,
    pub within: Option<(usize, &'a str)>,
}

#[derive(Default)]
pub struct Uses<'a> {
    all: HashMap<*const ViewCall, Use<'a>>,
    of: HashMap<(usize, &'a str), Vec<Use<'a>>>,
    open: HashSet<usize>,
}

fn in_block(block: Option<&new::Block>) -> Views<'_> {
    match block {
        Some(new::Block { body: new::BlockBody::Views(views), .. }) => Views::New(views),
        _ => Views::New(&[]),
    }
}

fn root(item: &Item) -> Option<&View> {
    match item {
        Item::View(View::Let(_)) => None,
        Item::View(view) => Some(view),
        _ => None,
    }
}

fn cases<'c>(it: &'c new::Switch<Vec<new::View>>) -> impl Iterator<Item = Views<'c>> {
    let other = it.otherwise.iter().map(|other| &other.body);
    it.cases.iter().map(|case| &case.body).chain(other).map(|views| Views::New(views))
}

impl<'c> Views<'c> {
    fn each(self, is_filling: bool) -> Vec<One<'c>> {
        let old = |view: &'c View| match view {
            View::Let(_) => One::Nothing,
            View::Slot(_) if is_filling => One::Nothing,
            View::Content(_) => One::Content,
            View::Slot(slot) => One::Slot(&slot.name.text, Views::Old(slot.views.as_deref().unwrap_or_default())),
            View::For(it) => One::Rows(Views::Old(&it.views)),
            View::If(it) => {
                One::Branches(Views::Old(&it.then), it.otherwise.as_ref().map(|other| Views::Old(&other.body)))
            }
            View::Call(call) => One::Call(Call::Old(call)),
        };
        let new = |view: &'c new::View| match view {
            new::View::Let(_) | new::View::Fill(_) => One::Nothing,
            new::View::Content(_) => One::Content,
            new::View::Slot(slot) => One::Slot(&slot.name.text, in_block(slot.block.as_ref())),
            new::View::For(it) => One::Rows(Views::New(&it.body)),
            new::View::If(it) => {
                One::Branches(Views::New(&it.then), it.otherwise.as_ref().map(|other| Views::New(&other.body)))
            }
            new::View::Switch(it) => One::Cases(it),
            new::View::Call(call) => One::Call(Call::New(call)),
        };
        let all: Vec<One> = match self {
            Views::Old(views) => views.iter().map(old).collect(),
            Views::New(views) => views.iter().map(new).collect(),
        };
        all.into_iter().filter(|one| !matches!(one, One::Nothing)).collect()
    }

    fn filling(self, name: &str) -> Option<Views<'c>> {
        match self {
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
        }
    }
}

impl<'c> Call<'c> {
    pub fn name(self) -> &'c str {
        match self {
            Call::Old(call) => &call.name.text,
            Call::New(call) => &call.name.text,
        }
    }

    pub fn views(self) -> Views<'c> {
        match self {
            Call::Old(call) => Views::Old(call.views.as_deref().unwrap_or_default()),
            Call::New(call) => in_block(call.block.as_ref()),
        }
    }

    fn is_dressed(self) -> bool {
        match self {
            Call::Old(call) => !call.modifiers.is_empty() || call.action.is_some(),
            Call::New(call) => !call.modifiers.is_empty(),
        }
    }

    fn component(self, project: &'c Project, file: usize) -> Option<(usize, &'c str, Views<'c>)> {
        match self {
            Call::Old(call) => {
                let at = call.file.as_ref().map_or(Some(file), |alias| project.alias(file, &alias.text));
                match at.and_then(|at| project.component(at, &call.name.text)) {
                    Some((at, component)) => Some((at, &component.name.text, Views::Old(&component.views))),
                    None => {
                        let (at, component) = project.converted_view(file, call)?;
                        Some((at, &component.name.text, Views::New(&component.views)))
                    }
                }
            }
            Call::New(call) => {
                let at = call.library.as_ref().map_or(Some(file), |alias| project.alias(file, &alias.text));
                let (at, component) = project.converted_component(at?, &call.name.text)?;
                Some((at, &component.name.text, Views::New(&component.views)))
            }
        }
    }

    fn side(self) -> Option<bool> {
        match self {
            Call::Old(call) => {
                let own = call.modifiers.iter().rfind(|modifier| modifier.name.text == "alignSelf")?;
                own.arguments.first().and_then(Argument::expr).map(moves_aside)
            }
            Call::New(call) => {
                let own = call.modifiers.iter().rfind(|modifier| modifier.name.text == "alignSelf")?;
                match &own.arguments.first()?.value {
                    new::ArgumentValue::Value(e) => Some(moves_aside_new(e)),
                    new::ArgumentValue::Binding(_) => Some(true),
                }
            }
        }
    }
}

const NO_SIDES: [&str; 9] =
    ["center", "middle", "leading", "trailing", "left", "right", "baseline", "firstBaseline", "lastBaseline"];

fn moves_aside(side: &tree::Expr) -> bool {
    match &side.kind {
        ExprKind::Nil => false,
        ExprKind::Choose(_, then, otherwise) => moves_aside(then) || moves_aside(otherwise),
        ExprKind::Text(side) | ExprKind::Case(new::Name { text: side, .. }, None) => !NO_SIDES.contains(&side.as_str()),
        _ => true,
    }
}

fn moves_aside_new(side: &new::Expr) -> bool {
    match &side.kind {
        new::ExprKind::Nil => false,
        new::ExprKind::Choose { then, otherwise, .. } => moves_aside_new(then) || moves_aside_new(otherwise),
        new::ExprKind::Dot(side) => !NO_SIDES.contains(&side.as_str()),
        _ => true,
    }
}

pub fn may_stretch(side: &tree::Expr) -> bool {
    match &side.kind {
        ExprKind::Choose(_, then, otherwise) => may_stretch(then) || may_stretch(otherwise),
        ExprKind::Text(side) | ExprKind::Case(new::Name { text: side, .. }, None) => {
            matches!(side.as_str(), "stretch" | "fill")
        }
        _ => false,
    }
}

impl<'c> Shown<'c> {
    pub fn new(views: Views<'c>, file: usize) -> Shown<'c> {
        Shown { views, file, given: Given::ByUses(None), depth: DEPTH }
    }

    pub fn within(self, component: Option<(usize, &'c str)>) -> Shown<'c> {
        Shown { given: Given::ByUses(component), ..self }
    }

    pub fn given(self, given: &'c Shown<'c>) -> Shown<'c> {
        Shown { given: Given::Views(given), ..self }
    }

    fn with(self, views: Views<'c>) -> Shown<'c> {
        Shown { views, ..self }
    }

    fn deeper(self) -> Option<Shown<'c>> {
        Some(Shown { depth: self.depth.checked_sub(1)?, ..self })
    }

    fn each(self, is_filling: bool) -> Vec<One<'c>> {
        self.views.each(is_filling)
    }

    fn slot(self, name: &str, usual: Views<'c>) -> Option<Shown<'c>> {
        match self.given {
            Given::ByUses(_) => None,
            Given::Views(given) => Some(given.views.filling(name).map_or(self.with(usual), |views| given.with(views))),
        }
    }

    pub fn count(self, project: &'c Project) -> usize {
        self.count_in(project, false)
    }

    fn count_in(self, project: &'c Project, is_filling: bool) -> usize {
        let one = |one: One<'c>| match one {
            One::Nothing => 0,
            One::Rows(_) => 2,
            One::Cases(it) => cases(it).map(|views| self.with(views).count(project)).max().unwrap_or_default().max(1),
            One::Content => match self.given {
                Given::ByUses(_) => 2,
                Given::Views(given) => given.count_in(project, true),
            },
            One::Slot(name, usual) => self.slot(name, usual).map_or(2, |shown| shown.count(project)),
            One::Branches(then, other) => {
                self.with(then).count(project).max(other.map_or(1, |other| self.with(other).count(project))).max(1)
            }
            One::Call(call) if call.is_dressed() => 1,
            One::Call(call) => match (call.component(project, self.file), self.deeper()) {
                (Some((file, _, views)), Some(deeper)) => {
                    let given = deeper.with(call.views());
                    Shown { views, file, given: Given::Views(&given), depth: deeper.depth }.count(project)
                }
                _ => 1,
            },
        };
        self.each(is_filling).into_iter().map(one).sum()
    }

    pub fn root<T>(self, project: &'c Project, found: &mut dyn FnMut(Call) -> T) -> Option<T> {
        self.root_in(project, false, found)
    }

    fn root_in<T>(self, project: &'c Project, is_filling: bool, found: &mut dyn FnMut(Call) -> T) -> Option<T> {
        match self.each(is_filling)[..] {
            [One::Content] => match self.given {
                Given::ByUses(_) => None,
                Given::Views(given) => given.root_in(project, true, found),
            },
            [One::Slot(name, usual)] => self.slot(name, usual)?.root(project, found),
            [One::Call(call)] => match call.component(project, self.file) {
                Some((file, _, views)) => {
                    let deeper = self.deeper()?;
                    let given = deeper.with(call.views());
                    Shown { views, file, given: Given::Views(&given), depth: deeper.depth }.root(project, found)
                }
                None => Some(found(call)),
            },
            _ => None,
        }
    }

    pub fn is_found(self, project: &'c Project) -> bool {
        match self.each(false)[..] {
            [One::Branches(..) | One::Cases(_)] => true,
            [One::Call(call)] => match (call.component(project, self.file), self.deeper()) {
                (Some((file, _, views)), Some(deeper)) => Shown { views, file, ..deeper }.is_found(project),
                _ => true,
            },
            _ => false,
        }
    }

    pub fn is_only_the_given(self, project: &'c Project) -> bool {
        match self.each(false)[..] {
            [One::Content] => true,
            [One::Call(call)] if !call.is_dressed() => match (call.component(project, self.file), self.deeper()) {
                (Some((file, _, views)), Some(deeper)) => {
                    deeper.with(call.views()).is_only_the_given(project)
                        && Shown { views, file, ..deeper }.is_only_the_given(project)
                }
                _ => false,
            },
            _ => false,
        }
    }

    pub fn aside(self, project: &'c Project, uses: &'c Uses<'c>) -> Aside {
        self.aside_in(project, uses, false)
    }

    fn aside_in(self, project: &'c Project, uses: &'c Uses<'c>, is_filling: bool) -> Aside {
        let one = |one: One<'c>| match one {
            One::Nothing => Aside::Never,
            One::Cases(it) => {
                cases(it).map(|views| self.with(views).aside(project, uses)).max().unwrap_or(Aside::Never)
            }
            One::Content => match self.given {
                Given::ByUses(component) => self.given_aside(project, uses, component, None),
                Given::Views(given) => given.aside_in(project, uses, true),
            },
            One::Slot(name, usual) => match (self.slot(name, usual), self.given) {
                (Some(shown), _) => shown.aside(project, uses),
                (None, Given::ByUses(component)) => {
                    let usual = self.with(usual).aside(project, uses);
                    self.given_aside(project, uses, component, Some(name)).max(usual)
                }
                (None, Given::Views(_)) => Aside::Unknown,
            },
            One::Branches(then, other) => {
                let other = other.map_or(Aside::Never, |other| self.with(other).aside(project, uses));
                self.with(then).aside(project, uses).max(other)
            }
            One::Rows(views) => self.with(views).aside(project, uses),
            One::Call(call) => self.call_aside(project, uses, call),
        };
        self.each(is_filling).into_iter().map(one).max().unwrap_or(Aside::Never)
    }

    fn call_aside(self, project: &'c Project, uses: &'c Uses<'c>, call: Call<'c>) -> Aside {
        if let Some(moves) = call.side() {
            return if moves { Aside::Surely } else { Aside::Never };
        }
        if call.name() == "Group" {
            return self.with(call.views()).aside(project, uses);
        }
        let Some((file, _, views)) = call.component(project, self.file) else { return Aside::Never };
        let Some(deeper) = self.deeper() else { return Aside::Unknown };
        let given = deeper.with(call.views());
        let shown = Shown { views, file, given: Given::Views(&given), depth: deeper.depth };
        if call.is_dressed() && shown.count(project) != 1 { Aside::Never } else { shown.aside(project, uses) }
    }

    fn given_aside(
        self,
        project: &'c Project,
        uses: &'c Uses<'c>,
        component: Option<(usize, &'c str)>,
        slot: Option<&str>,
    ) -> Aside {
        let (Some(component), Some(deeper)) = (component, self.deeper()) else { return Aside::Unknown };
        if uses.open.contains(&component.0) {
            return Aside::Unknown;
        }
        let one = |used: &Use<'c>| {
            let views = Call::Old(used.call).views();
            let shown = Shown { views, file: used.file, given: Given::ByUses(used.within), depth: deeper.depth };
            match slot {
                None => shown.aside_in(project, uses, true),
                Some(name) => views.filling(name).map_or(Aside::Never, |views| shown.with(views).aside(project, uses)),
            }
        };
        uses.of(component).iter().map(one).max().unwrap_or(Aside::Unknown)
    }
}

impl<'a> Uses<'a> {
    pub fn new(project: &'a Project) -> Uses<'a> {
        let mut uses = Uses::default();
        for (file, source) in project.sources.iter().enumerate() {
            if source.is_shared {
                uses.open.insert(file);
            }
            if source.converted.is_some() {
                uses.open.extend(source.imports.iter().map(|(_, imported)| *imported));
            }
            let roots: Vec<&View> = source.tree.items.iter().filter_map(root).collect();
            let holder = if matches!(roots[..], [View::Call(_) | View::If(_)]) { Holder::Page } else { Holder::Other };
            for item in &source.tree.items {
                match item {
                    Item::View(view) => uses.find(project, file, None, holder, std::slice::from_ref(view)),
                    Item::Component(Component { name, views, .. }) => {
                        let holder = Holder::Root(file, &name.text);
                        uses.find(project, file, Some((file, &name.text)), holder, views);
                    }
                    _ => {}
                }
            }
        }
        uses
    }

    pub fn used(&self, call: &ViewCall) -> Option<Use<'a>> {
        self.all.get(&std::ptr::from_ref(call)).copied()
    }

    pub fn of(&self, component: (usize, &'a str)) -> &[Use<'a>] {
        self.of.get(&component).map(Vec::as_slice).unwrap_or_default()
    }

    fn find(
        &mut self,
        project: &'a Project,
        file: usize,
        within: Option<(usize, &'a str)>,
        holder: Holder<'a>,
        views: &'a [View],
    ) {
        for view in views {
            match view {
                View::Let(_) | View::Content(_) => {}
                View::Slot(slot) => {
                    let views = slot.views.as_deref().unwrap_or_default();
                    self.find(project, file, within, Holder::Other, views);
                }
                View::If(it) => {
                    self.find(project, file, within, holder, &it.then);
                    let other = it.otherwise.iter().flat_map(|other| &other.body);
                    other.for_each(|view| self.find(project, file, within, holder, std::slice::from_ref(view)));
                }
                View::For(it) => self.find(project, file, within, holder, &it.views),
                View::Call(call) => {
                    let one = Use { file, call, holder, within };
                    self.all.insert(std::ptr::from_ref(call), one);
                    let component = match Call::Old(call).component(project, file) {
                        Some((at, name, Views::Old(_))) => Some((at, name)),
                        _ => None,
                    };
                    if let Some(component) = component {
                        self.of.entry(component).or_default().push(one);
                    }
                    let views = call.views.as_deref().unwrap_or_default();
                    self.find(project, file, within, Holder::Call(call), views);
                    for views in call.modifiers.iter().filter_map(|modifier| modifier.views.as_deref()) {
                        self.find(project, file, within, Holder::Other, views);
                    }
                }
            }
        }
    }
}
