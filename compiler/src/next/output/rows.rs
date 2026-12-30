use std::collections::{HashMap, HashSet};
use std::ptr;

use super::checked::{
    BuiltIn, Called, ComponentId, Expr, ExprKind, For, Given, If, Let, LocalId, LocalKind, Modifier, Page, Shape,
    Switch, Type, UnaryOp, Use, Value, View,
};
use super::views::place;
use crate::next::mistake::Mistake;
use crate::next::place::Place;

const MOST_ROWS_IN_ONE: u64 = 50;
const PAGE: usize = 0;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Axis {
    Down,
    Across,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Scroller {
    name: &'static str,
    place: Place,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Listed {
    Nowhere,
    InList(Place),
    InRow,
    InOneRow { list: Place, name: &'static str, stack: Place, rows: u64 },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Around {
    down: Option<Scroller>,
    across: Option<Scroller>,
    nearest: Option<Axis>,
    listed: Listed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flaw {
    Empty,
    IfWithoutElse,
    EmptyCase,
    Hidden,
    Several,
    LoopInside,
    LoopBeside,
    LoopInBranch,
    Movable,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum One {
    Row,
    Page,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Looped {
    Alone,
    Beside,
    InBranch,
    InLoop,
}

struct Frame<'a> {
    used: &'a Use,
    of: usize,
}

struct Rows<'a, 'm> {
    page: &'a Page,
    frames: Vec<Option<Frame<'a>>>,
    known_frames: HashMap<(*const Use, usize), usize>,
    seen: HashSet<(*const View, usize, Around)>,
    given: Option<HashMap<LocalId, Vec<&'a Expr>>>,
    seen_in_pagers: HashSet<(*const View, usize, Looped, u64)>,
    flaws: HashMap<(ComponentId, usize, One), Option<(Flaw, Place)>>,
    axes: HashMap<*const Expr, Option<Axis>>,
    lengths: HashMap<*const Expr, Option<u64>>,
    mistakes: &'m mut Vec<Mistake>,
}

pub(super) fn are_built_as_they_show(page: &Page, mistakes: &mut Vec<Mistake>) -> bool {
    let before = mistakes.len();
    let around = Around { down: None, across: None, nearest: None, listed: Listed::Nowhere };
    let mut rows = Rows {
        page,
        frames: vec![None],
        known_frames: HashMap::new(),
        seen: HashSet::new(),
        given: None,
        seen_in_pagers: HashSet::new(),
        flaws: HashMap::new(),
        axes: HashMap::new(),
        lengths: HashMap::new(),
        mistakes,
    };
    rows.views(&page.component(page.opened).views, PAGE, around);
    mistakes.len() == before
}

impl<'a> Rows<'a, '_> {
    fn views(&mut self, views: &'a [View], frame: usize, around: Around) {
        if !views.is_empty() && self.seen.insert((views.as_ptr(), frame, around)) {
            views.iter().for_each(|view| self.view(view, frame, around));
        }
    }

    fn view(&mut self, view: &'a View, frame: usize, around: Around) {
        match view {
            View::BuiltIn(view) => self.built_in(view, frame, around),
            View::Component(used) => {
                let inside = self.frame(used, frame);
                self.views(&self.page.component(used.component).views, inside, sized(&used.modifiers, around));
            }
            View::If(branch) => {
                self.views(&branch.then, frame, around);
                self.views(&branch.otherwise, frame, around);
            }
            View::Switch(switch) => {
                let bodies = switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise);
                bodies.for_each(|views| self.views(views, frame, around));
            }
            View::For { each, .. } => self.each(each, frame, around),
            View::Let(_) => {}
            View::Slot { slot, otherwise, .. } => {
                let (views, of) = self.in_slot(*slot, frame).unwrap_or((otherwise, frame));
                self.views(views, of, around);
            }
            View::Content(_) => {
                if let Some((views, of)) = self.content(frame) {
                    self.views(views, of, around);
                }
            }
        }
    }

    fn in_slot(&self, slot: usize, frame: usize) -> Option<(&'a [View], usize)> {
        let Frame { used, of } = self.frames[frame].as_ref()?;
        Some((&used.slots.get(slot)?.as_ref()?.views, *of))
    }

    fn content(&self, frame: usize) -> Option<(&'a [View], usize)> {
        let Frame { used, of } = self.frames[frame].as_ref()?;
        Some((&used.content, *of))
    }

    fn frame(&mut self, used: &'a Use, of: usize) -> usize {
        if used.content.is_empty() && used.slots.iter().all(Option::is_none) {
            return PAGE;
        }
        *self.known_frames.entry((ptr::from_ref(used), of)).or_insert_with(|| {
            self.frames.push(Some(Frame { used, of }));
            self.frames.len() - 1
        })
    }

    fn built_in(&mut self, view: &'a BuiltIn, frame: usize, around: Around) {
        let views = view.block.as_ref().map_or(&[][..], |block| &block.views);
        let around = sized(&view.modifiers, around);
        let axis = if view.name == "Pager" { Some(Axis::Across) } else { self.axis(view) };
        let inside = match (view.name, axis) {
            ("Pager", _) => {
                self.scrolls_alone(view, Axis::Across, around);
                self.pages(view.place, views, frame, Looped::Alone, 1);
                Around { across: None, nearest: None, listed: Listed::Nowhere, ..around }
            }
            ("ScrollView" | "List", Some(axis)) => {
                let is_list = view.name == "List";
                let own = Some(Scroller { name: view.name, place: view.place });
                let mut inside = Around { nearest: Some(axis), ..around };
                if !is_list || around.nearest != Some(axis) {
                    self.scrolls_alone(view, axis, around);
                    match axis {
                        Axis::Down => inside.down = own,
                        Axis::Across => inside.across = own,
                    }
                }
                inside.listed = if is_list { Listed::InList(view.place) } else { Listed::Nowhere };
                inside
            }
            ("Group", _) => around,
            ("ComboBox" | "Segments" | "Text", _) => Around { listed: Listed::Nowhere, ..around },
            _ => match around.listed {
                Listed::InList(list) => {
                    let listed = Listed::InOneRow { list, name: view.name, stack: view.place, rows: 1 };
                    Around { listed, ..around }
                }
                Listed::InRow => Around { listed: Listed::Nowhere, ..around },
                _ => around,
            },
        };
        self.views(views, frame, inside);
    }

    fn axis(&mut self, view: &'a BuiltIn) -> Option<Axis> {
        given(&view.given, "axis").map_or(Some(Axis::Down), |axis| self.axis_of(axis))
    }

    fn axis_of(&mut self, value: &'a Expr) -> Option<Axis> {
        if let Some(known) = self.axes.get(&ptr::from_ref(value)) {
            return *known;
        }
        let axis = self.find_axis(value);
        self.axes.insert(value, axis);
        axis
    }

    fn find_axis(&mut self, value: &'a Expr) -> Option<Axis> {
        match &value.kind {
            ExprKind::Make { choice: Some("vertical"), .. } => Some(Axis::Down),
            ExprKind::Make { choice: Some("horizontal"), .. } => Some(Axis::Across),
            ExprKind::Widen(of) => self.axis_of(of),
            ExprKind::Constant(id) => self.axis_of(&self.page.constant(*id).value),
            ExprKind::Local(id) => {
                let given = self.given(*id)?;
                let first = self.axis_of(given.first()?)?;
                given.into_iter().all(|one| self.axis_of(one) == Some(first)).then_some(first)
            }
            _ => None,
        }
    }

    fn scrolls_alone(&mut self, view: &BuiltIn, axis: Axis, around: Around) {
        let (outer, size, way) = match axis {
            Axis::Down => (around.down, "height", "down"),
            Axis::Across => (around.across, "width", "sideways"),
        };
        let Some(outer) = outer else { return };
        let message = format!("This {} scrolls {way} inside what scrolls {way} too", view.name);
        let help = format!("Give it a {size}, as `.frame({size}: 200)`, or let only one of the two scroll");
        let mistake = Mistake::error(view.place, message).help(help);
        self.tell(mistake.note(outer.place, format!("This is the {} around it", outer.name)));
    }

    fn each(&mut self, each: &'a For<View>, frame: usize, around: Around) {
        let listed = match around.listed {
            Listed::Nowhere => Listed::Nowhere,
            Listed::InList(_) | Listed::InRow => {
                self.shows_something(each, frame);
                Listed::InRow
            }
            Listed::InOneRow { list, name, stack, rows } => {
                let rows = self.most(&each.list).map_or(u64::MAX, |most| most.saturating_mul(rows));
                if rows > MOST_ROWS_IN_ONE {
                    let message = format!("This {name} between a List and its `for` builds every row at once");
                    let help = format!(
                        "Put the `for` directly in the List. A loop of at most {MOST_ROWS_IN_ONE} can stay, \
                         as over `items.slice(0, 20)`"
                    );
                    let mistake = Mistake::error(stack, message).help(help).note(each.place, "This is the `for`");
                    self.tell(mistake.note(list, "This is the List"));
                    Listed::Nowhere
                } else {
                    Listed::InOneRow { list, name, stack, rows }
                }
            }
        };
        self.views(&each.body, frame, Around { listed, ..around });
    }

    fn shows_something(&mut self, each: &'a For<View>, frame: usize) {
        let Some((flaw, place)) = self.flaw(&each.body, each.place, frame, One::Row) else { return };
        let what = match flaw {
            Flaw::Empty => "A row of a List that has no view takes work and shows nothing",
            Flaw::EmptyCase => "A row of a List that is only a `switch` with an empty case can show nothing",
            Flaw::Hidden => "A row of a List that can be hidden takes work and shows nothing",
            _ => "A row of a List that is only an `if` without `else` can show nothing",
        };
        let item = &self.page.local(each.item).name;
        let help = format!("Leave such rows out of the list, as `for {item} in items.filter({item} => …)`");
        self.tell(Mistake::error(place, what).help(help).note(each.place, "These are the rows"));
    }

    fn pages(&mut self, pager: Place, views: &'a [View], frame: usize, looped: Looped, rounds: u64) {
        if views.is_empty() || !self.seen_in_pagers.insert((views.as_ptr(), frame, looped, rounds)) {
            return;
        }
        let is_one = views.iter().filter(|view| !matches!(view, View::Let(_))).count() == 1;
        let looped = if looped == Looped::Alone && !is_one { Looped::Beside } else { looped };
        let in_branch = if looped == Looped::InLoop { looped } else { Looped::InBranch };
        for view in views {
            match view {
                View::For { each, on_move } => {
                    let flaw = match looped {
                        Looped::Alone if on_move.is_some() => Some((Flaw::Movable, each.place)),
                        Looped::Alone => self.flaw(&each.body, each.place, frame, One::Page),
                        Looped::Beside => Some((Flaw::LoopBeside, each.place)),
                        Looped::InBranch => Some((Flaw::LoopInBranch, each.place)),
                        Looped::InLoop => Some((Flaw::LoopInside, each.place)),
                    };
                    let Some((flaw, place)) = flaw else { continue };
                    let rounds = self.most(&each.list).map_or(u64::MAX, |most| most.saturating_mul(rounds));
                    if rounds > MOST_ROWS_IN_ONE {
                        self.builds_every_page(pager, each, flaw, place);
                    } else {
                        self.pages(pager, &each.body, frame, Looped::InLoop, rounds);
                    }
                }
                View::BuiltIn(BuiltIn { name: "Group", block: Some(block), .. }) => {
                    self.pages(pager, &block.views, frame, looped, rounds);
                }
                View::BuiltIn(_) | View::Let(_) => {}
                View::Component(used) => {
                    let inside = self.frame(used, frame);
                    self.pages(pager, &self.page.component(used.component).views, inside, looped, rounds);
                }
                View::If(branch) => {
                    self.pages(pager, &branch.then, frame, in_branch, rounds);
                    self.pages(pager, &branch.otherwise, frame, in_branch, rounds);
                }
                View::Switch(switch) => {
                    let bodies = switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise);
                    bodies.for_each(|body| self.pages(pager, body, frame, in_branch, rounds));
                }
                View::Slot { slot, otherwise, .. } => {
                    let (views, of) = self.in_slot(*slot, frame).unwrap_or((otherwise, frame));
                    self.pages(pager, views, of, looped, rounds);
                }
                View::Content(_) => {
                    if let Some((views, of)) = self.content(frame) {
                        self.pages(pager, views, of, looped, rounds);
                    }
                }
            }
        }
    }

    fn builds_every_page(&mut self, pager: Place, each: &For<View>, flaw: Flaw, place: Place) {
        let item = &self.page.local(each.item).name;
        let left_out = format!("Leave such pages out of the list, as `for {item} in items.filter({item} => …)`");
        let (what, help) = match flaw {
            Flaw::Empty => ("A page without a view", &*left_out),
            Flaw::IfWithoutElse => ("A page that is only an `if` without `else`", &*left_out),
            Flaw::EmptyCase => ("A page that is only a `switch` with an empty case", &*left_out),
            Flaw::Hidden => ("A page that can be hidden", &*left_out),
            Flaw::Several => ("A page of several views", "Put them in a `VStack`"),
            Flaw::LoopInside => {
                ("A `for` in the `for` of the pages", "Put it in a `VStack`, or go through one list of all the pages")
            }
            Flaw::LoopBeside => ("A `for` beside other pages", "Go through one list of all the pages"),
            Flaw::LoopInBranch => ("A `for` in an `if` or a `switch`", "Put that around the Pager"),
            Flaw::Movable => ("A `for` with `.onMove`", "Leave the `.onMove` out"),
        };
        let mistake = Mistake::error(place, format!("{what} makes a Pager build every page at once")).help(help);
        self.tell(mistake.note(pager, "This is the Pager"));
    }

    fn flaw(&mut self, views: &'a [View], at: Place, frame: usize, one: One) -> Option<(Flaw, Place)> {
        let mut views = views.iter().filter(|view| !matches!(view, View::Let(_)));
        let Some(only) = views.next() else { return Some((Flaw::Empty, at)) };
        if let Some(second) = views.next() {
            return (one == One::Page).then(|| (Flaw::Several, place(second)));
        }
        let hidden = |modifiers: &[Modifier]| {
            modifiers.iter().find_map(|modifier| match modifier {
                Modifier::BuiltIn { name: "hidden", place, .. } => Some((Flaw::Hidden, *place)),
                _ => None,
            })
        };
        match only {
            View::If(If { then, otherwise, place, .. }) => {
                if then.is_empty() || otherwise.is_empty() {
                    return Some((Flaw::IfWithoutElse, *place));
                }
                self.flaw(then, *place, frame, one).or_else(|| self.flaw(otherwise, *place, frame, one))
            }
            View::Switch(Switch { cases, otherwise, place, .. }) => {
                let mut bodies = cases.iter().map(|case| &case.body).chain(otherwise);
                if bodies.clone().any(Vec::is_empty) {
                    return Some((Flaw::EmptyCase, *place));
                }
                bodies.find_map(|body| self.flaw(body, *place, frame, one))
            }
            View::BuiltIn(view) => hidden(&view.modifiers).or_else(|| {
                let block = view.block.as_ref().filter(|_| view.name == "Group")?;
                self.flaw(&block.views, view.place, frame, one)
            }),
            View::Component(used) => hidden(&used.modifiers).or_else(|| {
                let inside = self.frame(used, frame);
                let known = self.flaws.get(&(used.component, inside, one)).copied();
                let found = known.unwrap_or_else(|| {
                    let found = self.flaw(&self.page.component(used.component).views, used.place, inside, one);
                    self.flaws.insert((used.component, inside, one), found);
                    found
                });
                found.map(|(flaw, place)| (flaw, if flaw == Flaw::Empty { used.place } else { place }))
            }),
            View::Slot { slot, otherwise, .. } => {
                let (views, of) = self.in_slot(*slot, frame).unwrap_or((otherwise, frame));
                self.flaw(views, at, of, one)
            }
            View::Content(_) => {
                let (views, of) = self.content(frame).unwrap_or((&[], frame));
                self.flaw(views, at, of, one)
            }
            View::For { each, .. } => (one == One::Page).then_some((Flaw::LoopInside, each.place)),
            View::Let(_) => None,
        }
    }

    fn most(&mut self, list: &'a Expr) -> Option<u64> {
        if let Some(known) = self.lengths.get(&ptr::from_ref(list)) {
            return *known;
        }
        let most = self.find_most(list);
        self.lengths.insert(list, most);
        most
    }

    fn find_most(&mut self, list: &'a Expr) -> Option<u64> {
        match &list.kind {
            ExprKind::List(items) => Some(items.len() as u64),
            ExprKind::Cases => match &list.ty {
                Type::List(of) => match &**of {
                    Type::Declared(id) => match &self.page.declared(*id).shape {
                        Shape::Enum(cases) => Some(cases.len() as u64),
                        Shape::Record(_) => None,
                    },
                    _ => None,
                },
                _ => None,
            },
            ExprKind::Widen(of) => self.most(of),
            ExprKind::Constant(id) => self.most(&self.page.constant(*id).value),
            ExprKind::Choose { then, otherwise, .. } => Some(self.most(then)?.max(self.most(otherwise)?)),
            ExprKind::Local(id) => {
                let given = self.given(*id)?;
                given.into_iter().try_fold(0, |most, one| Some(self.most(one)?.max(most)))
            }
            ExprKind::Call { what: Called::BuiltIn { name, .. }, given } => {
                let mut given = given.iter().map(Option::as_ref);
                let first = given.next()??;
                let second = given.next().flatten();
                match *name {
                    "range" => {
                        let first = self.number(first)?;
                        let count =
                            second.map_or(Some(first), |high| Some(self.number(high)?.saturating_sub(first)))?;
                        Some(count.max(0) as u64)
                    }
                    "slice" => {
                        let from = self.number(second?)?;
                        let to = given.next().flatten().map(|to| self.number(to));
                        let within = match to {
                            Some(to) => to.filter(|to| (*to < 0) == (from < 0)).map(|to| to.saturating_sub(from)),
                            None => (from < 0).then(|| from.saturating_neg()),
                        };
                        let within = within.map(|count| count.max(0) as u64);
                        let all = self.most(first);
                        within.into_iter().chain(all).min()
                    }
                    "filter" | "map" | "sort" | "sortBy" | "unique" | "reverse" => self.most(first),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn number(&mut self, value: &'a Expr) -> Option<i64> {
        match &value.kind {
            ExprKind::Int(value) => Some(*value),
            ExprKind::Unary(UnaryOp::Neg, of) => self.number(of)?.checked_neg(),
            ExprKind::Constant(id) => self.number(&self.page.constant(*id).value),
            ExprKind::Local(id) => match self.given(*id)?[..] {
                [one] => self.number(one),
                _ => None,
            },
            _ => None,
        }
    }

    fn given(&mut self, local: LocalId) -> Option<Vec<&'a Expr>> {
        if !matches!(self.page.local(local).kind, LocalKind::Parameter | LocalKind::Let) {
            return None;
        }
        let page = self.page;
        self.given.get_or_insert_with(|| all_given(page)).get(&local).cloned()
    }

    fn tell(&mut self, mistake: Mistake) {
        if !self.mistakes.contains(&mistake) {
            self.mistakes.push(mistake);
        }
    }
}

fn given<'g>(given: &'g [Given], name: &str) -> Option<&'g Expr> {
    given.iter().find(|one| one.name == name).and_then(|one| match &one.value {
        Value::Expr(value) => Some(value),
        Value::Binding(_) => None,
    })
}

fn sized(modifiers: &[Modifier], mut around: Around) -> Around {
    let mut is_wide = false;
    let mut is_shaped = false;
    for modifier in modifiers {
        let Modifier::BuiltIn { name, given: sizes, .. } = modifier else { continue };
        is_shaped |= *name == "aspect";
        is_wide |= *name == "fillWidth";
        if *name != "frame" {
            continue;
        }
        let has = |name: &str| {
            given(sizes, name).is_some_and(|size| !matches!(size.kind, ExprKind::Percent(_) | ExprKind::Nil))
        };
        if has("height") || has("maxHeight") {
            around.down = None;
        }
        if has("width") || has("maxWidth") {
            around.across = None;
        }
        is_wide |= has("width");
    }
    if is_wide && is_shaped {
        around.down = None;
    }
    around
}

fn all_given(page: &Page) -> HashMap<LocalId, Vec<&Expr>> {
    let mut found: HashMap<LocalId, Vec<&Expr>> = HashMap::new();
    let mut unknown = HashSet::new();
    for component in &page.components {
        component.lets.iter().for_each(|one| found.entry(one.local).or_default().push(&one.value));
        let mut open: Vec<&View> = component.views.iter().collect();
        while let Some(view) = open.pop() {
            match view {
                View::BuiltIn(view) => open.extend(view.block.iter().flat_map(|block| &block.views)),
                View::Component(used) => {
                    for (parameter, given) in page.component(used.component).parameters.iter().zip(&used.given) {
                        match (given, &parameter.default) {
                            (Some(Value::Expr(value)), _) | (None, Some(value)) => {
                                found.entry(parameter.local).or_default().push(value);
                            }
                            _ => drop(unknown.insert(parameter.local)),
                        }
                    }
                    open.extend(&used.content);
                    open.extend(used.slots.iter().flatten().flat_map(|block| &block.views));
                }
                View::If(branch) => open.extend(branch.then.iter().chain(&branch.otherwise)),
                View::Switch(switch) => {
                    open.extend(switch.cases.iter().flat_map(|case| &case.body));
                    open.extend(switch.otherwise.iter().flatten());
                }
                View::For { each, .. } => open.extend(&each.body),
                View::Let(Let { local, value }) => found.entry(*local).or_default().push(value),
                View::Slot { otherwise, .. } => open.extend(otherwise),
                View::Content(_) => {}
            }
        }
    }
    let opened = &page.component(page.opened).parameters;
    opened.iter().map(|parameter| parameter.local).chain(unknown).for_each(|local| drop(found.remove(&local)));
    found
}
