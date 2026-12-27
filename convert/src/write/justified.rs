use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

use loom_compiler::next::syntax::{
    Argument, ArgumentValue, BinaryOp, Block, BlockBody, Component, Declaration, Expr, ExprKind, Modifier, View,
    ViewCall,
};

use super::Draft;
use super::make::{dot, name, plain};
use crate::project::Project;
use crate::report::{Level, Note};

const CONTENT: &str = "";
const DEEPEST: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Room {
    is_wider: bool,
    is_higher: bool,
    is_down: bool,
    is_across: bool,
}

type Part = (usize, String, Option<String>);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Along {
    is_down: bool,
    is_framed: bool,
}

#[derive(Clone, Copy)]
struct Within<'t> {
    file: usize,
    component: &'t str,
}

struct Rooms<'t> {
    project: &'t Project,
    files: Vec<&'t [Declaration]>,
    parts: BTreeMap<Part, Room>,
    called: BTreeMap<(usize, String), Vec<(Within<'t>, &'t ViewCall)>>,
    grown: RefCell<HashMap<(Part, Along), bool>>,
    centered: HashSet<*const ViewCall>,
    started: HashSet<*const ViewCall>,
    uncalled: Room,
    is_settled: bool,
}

pub fn justify(project: &Project, drafts: &mut BTreeMap<usize, Draft>) -> Vec<Note> {
    let files = project.sources.iter().enumerate().map(|(at, source)| match (drafts.get(&at), &source.converted) {
        (Some(draft), _) => &draft.declarations[..],
        (None, Some(tree)) => &tree.declarations[..],
        (None, None) => &[],
    });
    let files: Vec<&[Declaration]> = files.collect();
    let notes = noted(project, &settled(project, files.clone(), Room::NONE).centered);
    let Rooms { centered, started, .. } = settled(project, files, Room::ANY);
    for declaration in drafts.values_mut().flat_map(|draft| &mut draft.declarations) {
        if let Declaration::Component(component) = declaration {
            spread(&mut component.views, &centered, &started);
        }
    }
    notes
}

fn settled<'t>(project: &'t Project, files: Vec<&'t [Declaration]>, uncalled: Room) -> Rooms<'t> {
    let mut rooms = Rooms {
        project,
        files,
        parts: BTreeMap::new(),
        called: BTreeMap::new(),
        grown: RefCell::default(),
        centered: HashSet::new(),
        started: HashSet::new(),
        uncalled,
        is_settled: false,
    };
    rooms.settle();
    rooms
}

fn noted(project: &Project, now: &HashSet<*const ViewCall>) -> Vec<Note> {
    let converted =
        || project.sources.iter().map(|source| source.converted.as_ref().map_or(&[][..], |it| &it.declarations));
    let mut stacks = Vec::new();
    for (source, declarations) in project.sources.iter().zip(converted()) {
        for declaration in declarations {
            if let Declaration::Component(component) = declaration {
                each_call(&component.views, &mut |call| {
                    if now.contains(&std::ptr::from_ref(call)) {
                        stacks.push((source, call));
                    }
                });
            }
        }
    }
    if stacks.is_empty() {
        return Vec::new();
    }
    let before = settled(project, converted().collect(), Room::NONE).centered;
    stacks.retain(|(_, call)| !before.contains(&std::ptr::from_ref(*call)));
    let notes = stacks.into_iter().map(|(source, call)| {
        let what = format!(
            "a page that is converted now gives this {} more room than its children take, and the old one centered \
             them: write .justify(.center) if they moved",
            call.name.text
        );
        let line = source.line(call.place.start);
        Note { file: source.name.clone(), line, level: Level::Check, reason: "a stack in a converted file", what }
    });
    notes.collect()
}

impl Room {
    const ANY: Room = Room { is_wider: true, is_higher: true, is_down: true, is_across: true };
    const NONE: Room = Room { is_wider: false, is_higher: false, is_down: false, is_across: false };
    const DOWN: Room = Room { is_down: true, ..Room::NONE };
    const ACROSS: Room = Room { is_across: true, ..Room::NONE };

    fn or(self, other: Room) -> Room {
        Room {
            is_wider: self.is_wider || other.is_wider,
            is_higher: self.is_higher || other.is_higher,
            is_down: self.is_down || other.is_down,
            is_across: self.is_across || other.is_across,
        }
    }

    fn with(self, modifiers: &[Modifier]) -> Room {
        let has = |name: &str| modifiers.iter().any(|modifier| modifier.name.text == name);
        let is_sized = |least: &[&str], most: &str| {
            let frames = modifiers.iter().filter(|modifier| modifier.name.text == "frame");
            frames.flat_map(|modifier| &modifier.arguments).any(|argument| {
                let label = argument.label.as_ref().map_or("", |label| &label.text);
                least.contains(&label) || (label == most && !is_number(argument))
            })
        };
        let is_stretched = modifiers.iter().any(|modifier| {
            modifier.name.text == "alignSelf" && modifier.arguments.iter().any(|argument| may_be(argument, "stretch"))
        });
        let is_wider = is_sized(&["width", "minWidth"], "maxWidth") || has("fillWidth") || has("aspect");
        let is_higher = is_sized(&["height", "minHeight"], "maxHeight") || has("fillHeight") || has("aspect");
        Room {
            is_wider: self.is_wider || is_wider || (self.is_across && has("grow")) || (self.is_down && is_stretched),
            is_higher: self.is_higher || is_higher || (self.is_down && has("grow")) || (self.is_across && is_stretched),
            ..self
        }
    }
}

impl<'t> Rooms<'t> {
    fn settle(&mut self) {
        let components: Vec<(usize, &'t Component)> = self.components().collect();
        for (file, component) in &components {
            self.find_calls(Within { file: *file, component: &component.name.text }, &component.views);
        }
        while !self.is_settled {
            self.is_settled = true;
            for (file, component) in &components {
                let name = &component.name.text;
                let is_page = !self.project.sources[*file].is_shared && self.last(*file) == Some(name);
                let known = self.parts.get(&(*file, name.clone(), None)).copied().unwrap_or_default();
                let is_called = self.called.contains_key(&(*file, name.clone()));
                let room = match (is_page, is_called) {
                    (true, _) => Room::ANY,
                    (false, true) => known,
                    (false, false) => self.uncalled,
                };
                self.views(&component.views, room, Within { file: *file, component: name });
            }
        }
    }

    fn components(&self) -> impl Iterator<Item = (usize, &'t Component)> + use<'t> {
        let files: Vec<(usize, &'t [Declaration])> = self.files.iter().copied().enumerate().collect();
        files.into_iter().flat_map(|(file, declarations)| {
            declarations.iter().filter_map(move |declaration| match declaration {
                Declaration::Component(component) => Some((file, component)),
                _ => None,
            })
        })
    }

    fn last(&self, file: usize) -> Option<&'t String> {
        self.files[file].iter().rev().find_map(|declaration| match declaration {
            Declaration::Component(component) => Some(&component.name.text),
            _ => None,
        })
    }

    fn component(&self, file: usize, call: &ViewCall) -> Option<(usize, &'t Component)> {
        let from = call.library.as_ref().map_or(Some(file), |alias| self.project.alias(file, &alias.text))?;
        self.project.seen(from).find_map(|at| {
            self.files[at].iter().find_map(|declaration| match declaration {
                Declaration::Component(component) if component.name.text == call.name.text => Some((at, component)),
                _ => None,
            })
        })
    }

    fn find_calls(&mut self, within: Within<'t>, views: &'t [View]) {
        each_call(views, &mut |call| {
            if let Some((at, component)) = self.component(within.file, call) {
                self.called.entry((at, component.name.text.clone())).or_default().push((within, call));
            }
        });
    }

    fn join(&mut self, part: Part, room: Room) {
        let known = self.parts.entry(part).or_default();
        let joined = known.or(room);
        if joined != *known {
            *known = joined;
            self.is_settled = false;
        }
    }

    fn part(&self, file: usize, component: &str, slot: &str) -> Room {
        self.parts.get(&(file, component.to_owned(), Some(slot.to_owned()))).copied().unwrap_or_default()
    }

    fn views(&mut self, views: &'t [View], room: Room, within: Within<'t>) {
        for view in views {
            match view {
                View::Let(_) => {}
                View::Content(_) => {
                    self.join((within.file, within.component.to_owned(), Some(CONTENT.to_owned())), room);
                }
                View::Slot(slot) => {
                    self.join((within.file, within.component.to_owned(), Some(slot.name.text.clone())), room);
                    self.views(in_block(slot.block.as_ref()), room, within);
                }
                View::Fill(fill) => self.views(in_block(Some(&fill.block)), room, within),
                View::For(it) => self.views(&it.body, room, within),
                View::If(it) => {
                    self.views(&it.then, room, within);
                    it.otherwise.iter().for_each(|other| self.views(&other.body, room, within));
                }
                View::Switch(it) => {
                    it.cases.iter().for_each(|case| self.views(&case.body, room, within));
                    it.otherwise.iter().for_each(|other| self.views(&other.body, room, within));
                }
                View::Call(call) => self.call(call, room, within),
            }
        }
    }

    fn call(&mut self, call: &'t ViewCall, room: Room, within: Within<'t>) {
        for modifier in &call.modifiers {
            self.views(in_block(modifier.block.as_ref()), Room::ANY, within);
        }
        let frame = room.with(&call.modifiers);
        let inside = in_block(call.block.as_ref());
        if let Some((file, component)) = self.component(within.file, call) {
            let name = &component.name.text;
            self.join((file, name.clone(), None), frame);
            for view in inside {
                let (slot, views) = match view {
                    View::Fill(fill) => (fill.name.text.as_str(), in_block(Some(&fill.block))),
                    _ => (CONTENT, std::slice::from_ref(view)),
                };
                self.views(views, self.part(file, name, slot), within);
            }
            return;
        }
        let kind = call.name.text.as_str();
        let along = Along { is_down: kind == "VStack", is_framed: false };
        let takes_a_part = |side: &str| self.takes_a_part(inside, side, within, &mut HashSet::new());
        let is_free = match kind {
            "VStack" => {
                let wraps_anew = !frame.is_wider && takes_a_part("width");
                frame.is_higher || wraps_anew || takes_a_part("height")
            }
            "HStack" => frame.is_wider || takes_a_part("width"),
            _ => false,
        };
        if is_free && !inside.is_empty() && !self.grows(inside, along, within) {
            match call.modifiers.iter().find(|modifier| modifier.name.text == "justify") {
                None => self.centered.insert(call),
                Some(justify) => is_start(justify) && self.started.insert(call),
            };
        }
        let is_across =
            call.arguments.iter().any(|argument| argument.label.is_none() && is_dot(argument, "horizontal"));
        let is_stretched = call.arguments.iter().any(|argument| {
            argument.label.as_ref().is_some_and(|label| label.text == "alignment") && may_be(argument, "stretch")
        });
        let is_many = is_stretched && self.is_many(inside, within, 0);
        let children = match kind {
            "VStack" => Room { is_wider: is_stretched && (frame.is_wider || is_many), ..Room::DOWN },
            "HStack" => Room { is_higher: is_stretched && (frame.is_higher || is_many), ..Room::ACROSS },
            "List" if is_across => Room { is_higher: true, ..Room::ACROSS },
            "List" => Room { is_wider: true, ..Room::DOWN },
            "ScrollView" if is_across => Room::ACROSS,
            "ScrollView" => Room::DOWN,
            "Group" => frame,
            "ViewThatFits" => Room { is_down: room.is_down, ..Room::NONE },
            "Button" => Room::ACROSS,
            "ZStack" | "Wrap" => Room::NONE,
            _ => Room::ANY,
        };
        self.views(inside, children, within);
    }

    fn takes_a_part(&self, views: &[View], side: &str, within: Within, seen: &mut HashSet<(usize, String)>) -> bool {
        each_shown(views).any(|view| match view {
            View::Call(call) => {
                let frames = call.modifiers.iter().filter(|modifier| modifier.name.text == "frame");
                let is_part = frames.clone().flat_map(|frame| &frame.arguments).any(|argument| {
                    argument.label.as_ref().is_some_and(|label| label.text == side) && !is_length(argument)
                });
                let has_own = frames.flat_map(|frame| &frame.arguments).any(|argument| {
                    argument.label.as_ref().is_some_and(|label| label.text == side) && is_length(argument)
                });
                if is_part || has_own {
                    return is_part;
                }
                let component = self.component(within.file, call);
                self.takes_a_part(in_block(call.block.as_ref()), side, within, seen)
                    || component.is_some_and(|(file, component)| {
                        let inside = Within { file, component: &component.name.text };
                        seen.insert((file, component.name.text.clone()))
                            && self.takes_a_part(&component.views, side, inside, seen)
                    })
            }
            View::Content(_) | View::Slot(_) => {
                let calls = self.called.get(&(within.file, within.component.to_owned()));
                seen.insert((within.file, format!("{} {CONTENT}", within.component)))
                    && calls
                        .into_iter()
                        .flatten()
                        .any(|(from, call)| self.takes_a_part(in_block(call.block.as_ref()), side, *from, seen))
            }
            _ => false,
        })
    }

    fn is_many(&self, views: &[View], within: Within, depth: usize) -> bool {
        let mut shown = views.iter().filter(|view| !matches!(view, View::Let(_)));
        let (first, second) = (shown.next(), shown.next());
        second.is_some()
            || depth > DEEPEST
            || first.is_some_and(|view| match view {
                View::Call(call) => match self.component(within.file, call) {
                    Some((file, component)) => {
                        let inside = Within { file, component: &component.name.text };
                        self.is_many(&component.views, inside, depth + 1)
                    }
                    None => call.name.text == "Group" && self.is_many(in_block(call.block.as_ref()), within, depth + 1),
                },
                _ => true,
            })
    }

    fn grows(&self, views: &[View], along: Along, within: Within) -> bool {
        views.iter().any(|view| match view {
            View::If(it) => it
                .otherwise
                .as_ref()
                .is_some_and(|other| self.grows(&it.then, along, within) && self.grows(&other.body, along, within)),
            View::Switch(it) => {
                let mut all = it.cases.iter().map(|case| &case.body).chain(it.otherwise.iter().map(|o| &o.body));
                all.all(|body| self.grows(body, along, within))
            }
            View::Call(call) => self.call_grows(call, along, within),
            View::Content(_) => self.part_grows(CONTENT, &[], along, within),
            View::Slot(slot) => self.part_grows(&slot.name.text, in_block(slot.block.as_ref()), along, within),
            View::Let(_) | View::Fill(_) | View::For(_) => false,
        })
    }

    fn part_grows(&self, slot: &str, own: &[View], along: Along, within: Within) -> bool {
        let part = (within.file, within.component.to_owned(), Some(slot.to_owned()));
        self.once((part, along), || self.given_grows(slot, own, along, within))
    }

    fn once(&self, part: (Part, Along), grows: impl FnOnce() -> bool) -> bool {
        if let Some(known) = self.grown.borrow().get(&part) {
            return *known;
        }
        self.grown.borrow_mut().insert(part.clone(), false);
        let grows = grows();
        self.grown.borrow_mut().insert(part, grows);
        grows
    }

    fn given_grows(&self, slot: &str, own: &[View], along: Along, within: Within) -> bool {
        let calls = self.called.get(&(within.file, within.component.to_owned()));
        calls.is_some_and(|calls| {
            calls.iter().all(|(from, call)| {
                let given = in_block(call.block.as_ref());
                let filled = given.iter().find_map(|view| match view {
                    View::Fill(fill) if fill.name.text == slot => Some(in_block(Some(&fill.block))),
                    _ => None,
                });
                match filled {
                    Some(views) => self.grows(views, along, *from),
                    None if slot == CONTENT => self.grows(given, along, *from),
                    None => self.grows(own, along, within),
                }
            })
        })
    }

    fn call_grows(&self, call: &ViewCall, along: Along, within: Within) -> bool {
        let given = |name: &'static str| call.modifiers.iter().filter(move |modifier| modifier.name.text == name);
        let most = if along.is_down { "maxHeight" } else { "maxWidth" };
        let mut frames = given("frame").flat_map(|frame| &frame.arguments);
        let has_most = frames.any(|argument| argument.label.as_ref().is_some_and(|label| label.text == most));
        if given("hidden").next().is_some() || has_most {
            return false;
        }
        if let Some(grow) = given("grow").next() {
            return grow.arguments.first().is_none_or(is_above_zero);
        }
        if given(if along.is_down { "fillHeight" } else { "fillWidth" }).next().is_some() {
            return true;
        }
        let along = Along { is_framed: along.is_framed || given("frame").next().is_some(), ..along };
        match self.component(within.file, call) {
            Some((file, component)) => {
                let inside = Within { file, component: &component.name.text };
                let part = (file, component.name.text.clone(), None);
                self.once((part, along), || self.grows(&component.views, along, inside))
            }
            None => match call.name.text.as_str() {
                "Spacer" => !along.is_framed,
                "Group" => self.grows(in_block(call.block.as_ref()), along, within),
                _ => false,
            },
        }
    }
}

fn is_start(modifier: &Modifier) -> bool {
    modifier.name.text == "justify" && matches!(&modifier.arguments[..], [how] if is_dot(how, "start"))
}

fn spread(views: &mut [View], centered: &HashSet<*const ViewCall>, started: &HashSet<*const ViewCall>) {
    let block = |block: Option<&mut Block>| {
        if let Some(Block { body: BlockBody::Views(views), .. }) = block {
            spread(views, centered, started);
        }
    };
    for view in views {
        match view {
            View::Let(_) | View::Content(_) => {}
            View::Slot(slot) => block(slot.block.as_mut()),
            View::Fill(fill) => block(Some(&mut fill.block)),
            View::For(it) => spread(&mut it.body, centered, started),
            View::If(it) => {
                spread(&mut it.then, centered, started);
                it.otherwise.iter_mut().for_each(|other| spread(&mut other.body, centered, started));
            }
            View::Switch(it) => {
                it.cases.iter_mut().for_each(|case| spread(&mut case.body, centered, started));
                it.otherwise.iter_mut().for_each(|other| spread(&mut other.body, centered, started));
            }
            View::Call(call) => {
                let is_centered = centered.contains(&std::ptr::from_ref(call));
                let is_a_stack = matches!(&*call.name.text, "VStack" | "HStack");
                let starts_anyway = is_a_stack && !started.contains(&std::ptr::from_ref(call));
                block(call.block.as_mut());
                call.modifiers.iter_mut().for_each(|modifier| block(modifier.block.as_mut()));
                if starts_anyway {
                    call.modifiers.retain(|modifier| !is_start(modifier));
                }
                if is_centered {
                    let arguments = vec![plain(dot("center"))];
                    let modifier = Modifier { name: name("justify"), arguments, block: None, place: call.place };
                    call.modifiers.insert(0, modifier);
                }
            }
        }
    }
}

pub(super) fn each_call<'t>(views: &'t [View], found: &mut dyn FnMut(&'t ViewCall)) {
    for view in views {
        match view {
            View::Let(_) | View::Content(_) => {}
            View::Slot(slot) => each_call(in_block(slot.block.as_ref()), found),
            View::Fill(fill) => each_call(in_block(Some(&fill.block)), found),
            View::For(it) => each_call(&it.body, found),
            View::If(it) => {
                each_call(&it.then, found);
                it.otherwise.iter().for_each(|other| each_call(&other.body, found));
            }
            View::Switch(it) => {
                it.cases.iter().for_each(|case| each_call(&case.body, found));
                it.otherwise.iter().for_each(|other| each_call(&other.body, found));
            }
            View::Call(call) => {
                found(call);
                each_call(in_block(call.block.as_ref()), found);
                call.modifiers.iter().for_each(|modifier| each_call(in_block(modifier.block.as_ref()), found));
            }
        }
    }
}

fn in_block(block: Option<&Block>) -> &[View] {
    match block {
        Some(Block { body: BlockBody::Views(views), .. }) => views,
        _ => &[],
    }
}

fn each_shown(views: &[View]) -> impl Iterator<Item = &View> {
    let mut waiting: Vec<&View> = views.iter().rev().collect();
    std::iter::from_fn(move || {
        let view = waiting.pop()?;
        match view {
            View::For(it) => waiting.extend(&it.body),
            View::If(it) => waiting.extend(it.then.iter().chain(it.otherwise.iter().flat_map(|other| &other.body))),
            View::Switch(it) => {
                waiting.extend(it.cases.iter().flat_map(|case| &case.body));
                waiting.extend(it.otherwise.iter().flat_map(|other| &other.body));
            }
            View::Slot(slot) => waiting.extend(in_block(slot.block.as_ref())),
            View::Fill(fill) => waiting.extend(in_block(Some(&fill.block))),
            View::Let(_) | View::Content(_) | View::Call(_) => {}
        }
        Some(view)
    })
}

fn may_be(argument: &Argument, word: &str) -> bool {
    fn may(e: &Expr, word: &str) -> bool {
        match &e.kind {
            ExprKind::Dot(known) => known == word,
            ExprKind::Choose { then, otherwise, .. } => may(then, word) || may(otherwise, word),
            _ => true,
        }
    }
    !matches!(&argument.value, ArgumentValue::Value(e) if !may(e, word))
}

fn is_length(argument: &Argument) -> bool {
    fn is(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Percent(_) => false,
            ExprKind::Choose { then, otherwise, .. } => is(then) && is(otherwise),
            ExprKind::Binary(BinaryOp::Coalesce, a, b) => is(a) && is(b),
            _ => true,
        }
    }
    matches!(&argument.value, ArgumentValue::Value(e) if is(e))
}

fn is_above_zero(argument: &Argument) -> bool {
    let ArgumentValue::Value(e) = &argument.value else { return false };
    match e.kind {
        ExprKind::Int(n) => n > 0,
        ExprKind::Number(n) => n > 0.0,
        _ => false,
    }
}

fn is_dot(argument: &Argument, word: &str) -> bool {
    matches!(&argument.value, ArgumentValue::Value(Expr { kind: ExprKind::Dot(known), .. }) if known == word)
}

fn is_number(argument: &Argument) -> bool {
    matches!(&argument.value, ArgumentValue::Value(e) if matches!(e.kind, ExprKind::Int(_) | ExprKind::Number(_)))
}
